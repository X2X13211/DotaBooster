pub mod build;
pub mod draft;
pub mod heroes;
pub mod wards;

use crate::audio::CueTone;
use crate::coach::heroes::find_catalog_hero;
use crate::gsi::types::{
    format_ability_name, format_hero_name, GsiAbility, GsiHero, GsiItem, GsiMap, GsiPlayer,
    MatchPhase, NormalizedDraft, NormalizedGameState,
};
use crate::meta::normalize_hero_key;
use crate::vision::TrackedEnemySnapshot;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Carry,
    Mid,
    Offlane,
    Support4,
    Support5,
}

impl Role {
    pub const ALL: [Role; 5] = [
        Role::Carry,
        Role::Mid,
        Role::Offlane,
        Role::Support4,
        Role::Support5,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Carry => "Керри",
            Self::Mid => "Мид",
            Self::Offlane => "Оффлейн",
            Self::Support4 => "Поз. 4",
            Self::Support5 => "Поз. 5",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Carry => "Поз 1",
            Self::Mid => "Поз 2",
            Self::Offlane => "Поз 3",
            Self::Support4 => "Поз 4",
            Self::Support5 => "Поз 5",
        }
    }

    pub fn is_support(self) -> bool {
        matches!(self, Self::Support4 | Self::Support5)
    }

    /// Typical 10-minute last-hit benchmark for core roles.
    pub fn cs_target_at_10m(self) -> i32 {
        match self {
            Self::Carry => 60,
            Self::Mid => 65,
            Self::Offlane => 48,
            Self::Support4 => 15,
            Self::Support5 => 10,
        }
    }

    /// Expected additional last-hits per minute after 10:00.
    pub fn cs_per_min_after_10m(self) -> f32 {
        match self {
            Self::Carry => 7.5,
            Self::Mid => 7.0,
            Self::Offlane => 5.5,
            Self::Support4 => 2.2,
            Self::Support5 => 1.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipSeverity {
    Neutral,
    Timing,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertCategory {
    Rune,
    Lotus,
    Wisdom,
    Roshan,
    Tormentor,
    Stack,
    Ward,
    Hero,
    Draft,
}

impl AlertCategory {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Rune => "РУНЫ",
            Self::Lotus => "ЛОТОС",
            Self::Wisdom => "МУДРОСТЬ",
            Self::Roshan => "РОШАН",
            Self::Tormentor => "ТЕРЗАТЕЛЬ",
            Self::Stack => "СТАК",
            Self::Ward => "ВАРДЫ",
            Self::Hero => "ГЕРОЙ",
            Self::Draft => "ДРАФТ",
        }
    }
}

pub fn format_seconds_ru(seconds: i32) -> String {
    let abs = seconds.abs();
    let m100 = abs % 100;
    let m10 = abs % 10;
    let word = if (11..=14).contains(&m100) {
        "секунд"
    } else if m10 == 1 {
        "секунду"
    } else if (2..=4).contains(&m10) {
        "секунды"
    } else {
        "секунд"
    };
    format!("{seconds} {word}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleAlertPolicy {
    pub water_runes: bool,
    pub power_runes: bool,
    pub bounty_runes: bool,
    pub lotus: bool,
    pub wisdom: bool,
    pub stacks: bool,
    pub support_ward: bool,
    pub mid_ward: bool,
}

impl RoleAlertPolicy {
    /// Returns role-accurate objective notifications & timers:
    /// - Mid tracks mid Water runes (2:00, 4:00) and Power runes (6:00+), plus mid-gaming wards, NOT side-lane Lotuses.
    /// - Carry / Supports / Offlane track side-lane Lotuses (3:00+), Wisdom (7:00+),
    ///   without mid Water/Power runes or Bounty gold-rune spam.
    pub fn for_role(role: Role) -> Self {
        match role {
            Role::Mid => Self {
                water_runes: true,
                power_runes: true,
                bounty_runes: false,
                lotus: false,
                wisdom: true,
                stacks: false,
                support_ward: false,
                mid_ward: true,
            },
            Role::Carry => Self {
                water_runes: false,
                power_runes: false,
                bounty_runes: false,
                lotus: true,
                wisdom: true,
                stacks: false,
                support_ward: false,
                mid_ward: false,
            },
            Role::Offlane => Self {
                water_runes: false,
                power_runes: false,
                bounty_runes: false,
                lotus: true,
                wisdom: true,
                stacks: true,
                support_ward: false,
                mid_ward: false,
            },
            Role::Support4 | Role::Support5 => Self {
                water_runes: false,
                power_runes: false,
                bounty_runes: false,
                lotus: true,
                wisdom: true,
                stacks: true,
                support_ward: true,
                mid_ward: false,
            },
        }
    }

    pub fn any_rune(self) -> bool {
        self.water_runes || self.power_runes || self.bounty_runes
    }
}

#[derive(Debug, Clone)]
pub struct AlertPrefs {
    pub runes: bool,
    pub lotus: bool,
    pub wisdom: bool,
    pub tormentor: bool,
    pub roshan: bool,
    pub stacks: bool,
    pub hero_alerts: bool,
    pub draft_alerts: bool,
}

impl Default for AlertPrefs {
    fn default() -> Self {
        Self {
            runes: true,
            lotus: true,
            wisdom: true,
            tormentor: true,
            roshan: true,
            stacks: true,
            hero_alerts: true,
            draft_alerts: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutgoingAlert {
    pub category: AlertCategory,
    pub title: String,
    #[allow(dead_code)]
    pub detail: String,
    pub severity: TipSeverity,
    pub tone: CueTone,
    pub duration: Duration,
}

#[derive(Debug, Clone, Default)]
pub struct NotificationDispatch {
    last_match_id: String,
    fired_cycles: HashMap<String, i32>,
    low_hp_warned: bool,
    press_bkb_warned: bool,
    low_mana_warned: bool,
    last_low_mana_clock: i32,
}

impl NotificationDispatch {
    pub fn reset(&mut self) {
        self.fired_cycles.clear();
        self.low_hp_warned = false;
        self.press_bkb_warned = false;
        self.low_mana_warned = false;
        self.last_low_mana_clock = 0;
    }

    fn try_fire(&mut self, key: &str, cycle: i32) -> bool {
        if self.fired_cycles.get(key) == Some(&cycle) {
            return false;
        }
        self.fired_cycles.insert(key.to_string(), cycle);
        true
    }

    /// Evaluates independent per-objective notification triggers for runes, lotuses, Roshan, etc.
    pub fn collect_alerts(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        roshan: &RoshanTracker,
        prefs: &AlertPrefs,
    ) -> Vec<OutgoingAlert> {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }

        let mut alerts = Vec::new();
        let phase = state.phase();
        let clock = state.map.clock_time;
        let policy = RoleAlertPolicy::for_role(role);

        // Draft stage notifications (only once player actually picked a hero)
        if phase == MatchPhase::Drafting && prefs.draft_alerts {
            if !state.hero.name.is_empty() && self.try_fire("draft_hero_picked", 1) {
                let hero_title = format_hero_name(&state.hero.name);
                let tip = draft::find_profile(&state.hero.name)
                    .map(|p| p.starter_tip)
                    .unwrap_or("Купи достаточно регена и проверь обзор до выхода на 0:00.");
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Draft,
                    title: format!("Пик: {hero_title}"),
                    detail: tip.to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(6),
                });
            }
            return alerts;
        }

        if phase == MatchPhase::PostGame {
            return alerts;
        }

        // Pre-game 0:00 bounty rune reminder (only when role allows bounty runes)
        if clock < 0 && prefs.runes && policy.bounty_runes && (-25..=-1).contains(&clock) {
            if self.try_fire("bounty_pregame", 0) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Rune,
                    title: format!("Руны богатства через {}", format_seconds_ru(-clock)),
                    detail: "Сместитесь командой к руне и не отдайтесь до рога.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(6),
                });
            }
            return alerts;
        }

        if clock < 0 {
            return alerts;
        }

        let hero_key_norm = crate::meta::normalize_hero_key(&state.hero.name);
        let uses_bottle =
            build::hero_uses_bottle(&hero_key_norm, state.hero.id, role, Some(state));

        // 1. Runes: Water (2:00, 4:00) & Power (6:00+ every 2m) — Mid only; Bounty suppressed for Carry/Support
        if prefs.runes {
            if clock < 250 && policy.water_runes {
                let target = if clock <= 125 { 120 } else { 240 };
                let left = target - clock;
                if (14..=22).contains(&left) && self.try_fire("water_soon", target) {
                    let (title, detail) = if uses_bottle {
                        (
                            format!("Руны воды (под Bottle) через {}", format_seconds_ru(left)),
                            "Толкни пачку в миде, забери руну воды и наполни Bottle.".to_string(),
                        )
                    } else {
                        (
                            format!("Руны воды через {}", format_seconds_ru(left)),
                            "Толкни пачку в миде и забери руну воды, чтобы не отдать врагу."
                                .to_string(),
                        )
                    };
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title,
                        detail,
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                } else if (0..=2).contains(&(-left)) && self.try_fire("water_spawn", target) {
                    let (title, detail) = if uses_bottle {
                        (
                            "Руны воды — наполни Bottle!".to_string(),
                            "Обе речные руны на миду появились — забирай Bottle.".to_string(),
                        )
                    } else {
                        (
                            "Руны воды на реке!".to_string(),
                            "Обе речные руны на миду появились — забери, чтобы не отдать врагу."
                                .to_string(),
                        )
                    };
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title,
                        detail,
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                }
            } else if clock >= 250 && policy.power_runes {
                let next_power = next_event_timestamp(clock, 360, 120);
                let left = next_power - clock;
                if (14..=22).contains(&left) && self.try_fire("power_soon", next_power) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: format!("Руна усиления через {}", format_seconds_ru(left)),
                        detail: "Подготовь вижн на миду и толкни линию под речную руну.".to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                } else if clock >= 360
                    && (clock - 360) % 120 <= 2
                    && self.try_fire("power_spawn", clock - ((clock - 360) % 120))
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: "Руна усиления появилась!".to_string(),
                        detail: "Проверь реку — активная руна даёт преимущество в драке."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                }
            }

            if policy.bounty_runes {
                let next_bounty = next_event_timestamp(clock, 240, 240);
                let bounty_left = next_bounty - clock;
                if (14..=22).contains(&bounty_left) && self.try_fire("bounty_soon", next_bounty) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: format!("Руны богатства через {}", format_seconds_ru(bounty_left)),
                        detail: "Подбери лесные руны золота по пути между линиями.".to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                }
            }
        }

        // 2. Lotus Pools (every 3:00 -> 180s) — side lanes only; useless from 15:00 onward
        if prefs.lotus && policy.lotus && clock < 900 {
            let next_lotus = next_event_timestamp(clock, 180, 180);
            let lotus_left = next_lotus - clock;
            if next_lotus < 900
                && (14..=22).contains(&lotus_left)
                && self.try_fire("lotus_soon", next_lotus)
            {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Lotus,
                    title: format!("Лотосы созреют через {}", format_seconds_ru(lotus_left)),
                    detail: "Зайди к пруду на краю линии за бесплатным хилом и маной."
                        .to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(5),
                });
            } else if (180..900).contains(&clock)
                && (clock - 180) % 180 <= 2
                && self.try_fire("lotus_spawn", clock - ((clock - 180) % 180))
            {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Lotus,
                    title: "Лотосы готовы в пруду!".to_string(),
                    detail: "Забери лотос с края линии, пока его не украли враги.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(5),
                });
            }
        }

        // 3. Wisdom Shrines (every 7:00 -> 420s)
        if prefs.wisdom {
            let next_wisdom = next_event_timestamp(clock, 420, 420);
            let wisdom_left = next_wisdom - clock;
            if (14..=28).contains(&wisdom_left) && self.try_fire("wisdom_soon", next_wisdom) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Wisdom,
                    title: format!("Руна мудрости через {}", format_seconds_ru(wisdom_left)),
                    detail: "Сместись к краю карты и забери опыт ровно по таймеру.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(6),
                });
            } else if clock >= 420
                && (clock - 420) % 420 <= 2
                && self.try_fire("wisdom_spawn", clock - ((clock - 420) % 420))
            {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Wisdom,
                    title: "Руна мудрости появилась!".to_string(),
                    detail: "Забери опыт на краю карты.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(5),
                });
            }
        }

        // 4. Tormentor (15:00 -> 900s)
        if prefs.tormentor {
            let left = 900 - clock;
            if (14..=30).contains(&left) && self.try_fire("tormentor_soon", 900) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Tormentor,
                    title: format!("Терзатель через {}", format_seconds_ru(left)),
                    detail: "Соберите команду на 15:00 и заберите первый дроп.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(6),
                });
            } else if (0..=3).contains(&(-left)) && self.try_fire("tormentor_spawn", 900) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Tormentor,
                    title: "Терзатель появился (15:00)!".to_string(),
                    detail: "Готовьте выход командой после выигранной стычки.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(5),
                });
            }
        }

        // 5. Roshan & Aegis milestones
        if prefs.roshan {
            if let Some(killed_at) = roshan.killed_at_clock {
                let elapsed = clock - killed_at;
                let max_respawn = (480 - (roshan.kill_count - 1).max(0) * 60).max(300);
                if (268..=275).contains(&elapsed) && self.try_fire("aegis_30s", killed_at) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Аегис закончится через 30 секунд!".to_string(),
                        detail: "Не затягивай заход под вражеский ХГ — скоро нет второй жизни."
                            .to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(6),
                    });
                } else if (300..=304).contains(&elapsed)
                    && self.try_fire("roshan_window_open", killed_at)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Окно Рошана открыто (5–8 мин)".to_string(),
                        detail: "Аегис исчез, Рошан может появиться в любую минуту — проверь вижн."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(6),
                    });
                } else if elapsed >= max_respawn
                    && elapsed <= max_respawn + 4
                    && self.try_fire("roshan_guaranteed", killed_at)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Рошан гарантированно возродился!".to_string(),
                        detail: "Проверь логово смоком и готовь контроль под Рошана.".to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(6),
                    });
                }
            } else if (900..=905).contains(&clock) && self.try_fire("roshan_control", 900) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Roshan,
                    title: "Контроль Рошана (Alt+R после килла)".to_string(),
                    detail: "Поставь вижн у логова; при убийстве нажми Alt+R для таймера."
                        .to_string(),
                    severity: TipSeverity::Neutral,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(6),
                });
            }
        }

        // 6. Jungle Stack Window (first stack 1:55 -> notify at 1:45..1:50; subsequent stacks at :53)
        if prefs.stacks && (104..=960).contains(&clock) && (role.is_support() || role == Role::Offlane)
        {
            let sec = clock % 60;
            if clock < 120 {
                if (45..=50).contains(&sec) && self.try_fire("stack_window", 1) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Stack,
                        title: "Первый стак — ударь на :55".to_string(),
                        detail: "Первый спавн нейтралов в 1:00 — ударь на 1:55 и отбеги от кемпа."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Info,
                        duration: Duration::from_secs(5),
                    });
                }
            } else if (43..=47).contains(&sec) && self.try_fire("stack_window", clock / 60) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Stack,
                    title: "Окно стака — ударь на :53".to_string(),
                    detail: "Отведи лесных крипов от границы кемпа за 7 секунд до минуты (:53)."
                        .to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(5),
                });
            }
        }

        // 7. Hero survival / mana sustain / items / wards
        if prefs.hero_alerts {
            // Single-shot low HP warning (no repeated spam while staying low HP; resets only on heal >= 65% or death/respawn)
            if !state.hero.alive || state.hero.health_percent >= 65 {
                self.low_hp_warned = false;
                self.press_bkb_warned = false;
            }
            if state.hero.alive && state.hero.health_percent > 0 && state.hero.health_percent <= 35
            {
                if let Some(bkb) = state.find_item_containing("black_king_bar") {
                    if bkb.cooldown == 0
                        && bkb.can_cast
                        && !state.hero.magicimmune
                        && !self.press_bkb_warned
                    {
                        self.press_bkb_warned = true;
                        alerts.push(OutgoingAlert {
                            category: AlertCategory::Hero,
                            title: "Прожми BKB или выходи!".to_string(),
                            detail: format!("Осталось {}% HP, BKB готово.", state.hero.health_percent),
                            severity: TipSeverity::Warning,
                            tone: CueTone::Warning,
                            duration: Duration::from_secs(5),
                        });
                    }
                } else if !self.low_hp_warned {
                    self.low_hp_warned = true;
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: "Критически мало HP!".to_string(),
                        detail: format!(
                            "Здоровье {}% — отойди в безопасную позицию.",
                            state.hero.health_percent
                        ),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(5),
                    });
                }
            }

            // Mana-hungry Carry / Mid warning + Q casts calculation (e.g. Viper Poison Attack)
            if matches!(role, Role::Carry | Role::Mid) && state.phase() == MatchPhase::InProgress {
                if !state.hero.alive || state.hero.mana_percent >= 62 {
                    self.low_mana_warned = false;
                }
                if state.hero.alive && state.hero.max_mana > 0 && clock >= 45 {
                    if let Some(ms) = evaluate_hero_mana_status(state, role) {
                        let few_casts = ms.q_casts_left.map(|c| c <= 5).unwrap_or(false);
                        let low_trigger = ms.mana_hungry
                            && !ms.has_regen_item
                            && (state.hero.mana_percent <= 35
                                || (few_casts && state.hero.mana_percent <= 48));
                        if low_trigger
                            && !self.low_mana_warned
                            && (self.last_low_mana_clock == 0
                                || clock - self.last_low_mana_clock >= 90)
                        {
                            self.low_mana_warned = true;
                            self.last_low_mana_clock = clock;
                            let norm_key = normalize_hero_key(&state.hero.name);
                            let msg = if norm_key == "viper" {
                                match ms.q_casts_left {
                                    Some(0) => "Мана на нуле! Первый скилл Вайпера не стреляет — срочно докупи мана-реген!".to_string(),
                                    Some(c) => format!(
                                        "Мало маны! Вайпер, на первый скилл осталось {c} {} — докупи мана-реген!",
                                        plural_shot_ru(c)
                                    ),
                                    None => "Мана заканчивается — Вайпер, докупи мана-реген!".to_string(),
                                }
                            } else if let Some(c) = ms.q_casts_left.filter(|&c| c <= 6) {
                                format!(
                                    "Заканчивается мана — на первый скилл осталось {c} {}, докупи мана-реген!",
                                    plural_cast_ru(c)
                                )
                            } else {
                                "Герой тратит много маны — докупи кларити или мана-реген!".to_string()
                            };
                            alerts.push(OutgoingAlert {
                                category: AlertCategory::Hero,
                                title: msg,
                                detail: format!(
                                    "Остаток маны {} / {} ({}%).",
                                    state.hero.mana, state.hero.max_mana, state.hero.mana_percent
                                ),
                                severity: TipSeverity::Warning,
                                tone: CueTone::Timing,
                                duration: Duration::from_secs(6),
                            });
                        }
                    }
                }
            }

            if role.is_support()
                && state.map.ward_purchase_cooldown == 0
                && !state.has_item_containing("ward_observer")
                && !state.has_item_containing("ward_dispenser")
                && clock >= 120
                && self.try_fire("obs_stock", clock / 90)
            {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Hero,
                    title: "В лавке есть Observer Ward".to_string(),
                    detail: "Забери бесплатный вард и обнови обзор вокруг линии.".to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(5),
                });
            }

            let has_tp = state.tp_scroll.is_some() || state.has_item_containing("travel_boots");
            if clock >= 180 && !has_tp && self.try_fire("no_tp", clock / 75) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Hero,
                    title: "Нет свитка телепорта!".to_string(),
                    detail: "Купи TP — иначе не успеешь на защиту вышки или контр-ганг."
                        .to_string(),
                    severity: TipSeverity::Warning,
                    tone: CueTone::Warning,
                    duration: Duration::from_secs(5),
                });
            }
        }

        alerts
    }

    /// Evaluates vision-driven tactical voice alerts:
    /// 1) Mid warning at 5:00-6:00 when enemy support is MIA > 30s
    /// 2) Enemy support spotted inside our Triangle or Main Jungle (possible ward)
    /// 3) Support smoke-gank callout when 3+ enemies show on one lane and an enemy core is exposed
    pub fn collect_tactical_vision_alerts(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        prefs: &AlertPrefs,
        tracked_enemies: &[TrackedEnemySnapshot],
        cluster_uvs: &[(Option<String>, f32, f32)],
    ) -> Vec<OutgoingAlert> {
        let mut alerts = Vec::new();
        if !prefs.hero_alerts
            || state.phase() != MatchPhase::InProgress
            || !state.hero.alive
            || state.hero.name.is_empty()
        {
            return alerts;
        }
        let clock = state.map.clock_time;

        // 1. Mid role BEFORE 6:00 (strictly clock < 360): enemy missing >= 30s on Enemy Strip Panel -> warn about mid rune gank.
        // Never fires at or after 6:00 (`clock >= 360`).
        if role == Role::Mid && (285..360).contains(&clock) {
            let named_sup = tracked_enemies
                .iter()
                .filter(|e| {
                    !e.hero_key.starts_with("__mm_")
                        && !e.is_dead
                        && !e.is_visible
                        && e.missing_secs >= 30
                        && is_enemy_support_key(&e.hero_key)
                })
                .max_by_key(|e| e.missing_secs);
            let named_sup_count = tracked_enemies
                .iter()
                .filter(|e| !e.hero_key.starts_with("__mm_") && is_enemy_support_key(&e.hero_key))
                .count();
            let side_lane_fallback = if named_sup.is_none() && named_sup_count < 2 {
                tracked_enemies
                    .iter()
                    .filter(|e| {
                        e.hero_key.starts_with("__mm_")
                            && !e.is_dead
                            && !e.is_visible
                            && e.missing_secs >= 30
                            && !e.hero_name.contains("Мид")
                            && ((e.u + e.v) - 1.0).abs() >= 0.14
                    })
                    .max_by_key(|e| e.missing_secs)
            } else {
                None
            };

            if let Some(sup) = named_sup.or(side_lane_fallback) {
                let fire_key = format!("mid_sup_mia_{}", sup.hero_key);
                if self.try_fire(&fire_key, 1) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!(
                            "Аккуратно! {} пропал на {}с — возможно, уже идёт на мид под руну!",
                            sup.hero_name, sup.missing_secs
                        ),
                        detail: "Данные взяты с панельки вражеских героев — присмотри за подходами до 6:00.".to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(7),
                    });
                }
            }
        }

        // 2. Enemy support entered our Triangle ("тройка") or Main Jungle ("лес") -> possible ward
        if clock >= 75 {
            let team_is_radiant = if state.player.team_name.eq_ignore_ascii_case("radiant") {
                true
            } else if state.player.team_name.eq_ignore_ascii_case("dire") {
                false
            } else {
                state.hero.xpos <= 0 || state.hero.ypos <= 0
            };
            for sup in tracked_enemies
                .iter()
                .filter(|e| e.is_visible && !e.is_dead && is_enemy_support_key(&e.hero_key))
            {
                if let Some(zone) = classify_our_jungle_or_triangle(team_is_radiant, sup.u, sup.v) {
                    let fire_key = format!("sup_ward_zone_{}", sup.hero_key);
                    if self.try_fire(&fire_key, clock / 80) {
                        alerts.push(OutgoingAlert {
                            category: AlertCategory::Hero,
                            title: format!(
                                "Внимание! {} зашёл в {zone} — возможно, поставил вард!",
                                sup.hero_name
                            ),
                            detail: "Запомни точку и проверь сентрём при возможности.".to_string(),
                            severity: TipSeverity::Warning,
                            tone: CueTone::Warning,
                            duration: Duration::from_secs(7),
                        });
                    }
                }
            }
        }

        // 3. Support Smoke-Gank timing: ONLY when 3–4 enemies are grouped on a single lane
        // AND the enemy Mid or Carry is completely isolated on another lane (NEVER fire during standard 2-1-2!).
        if role.is_support() && clock >= 240 && !cluster_uvs.is_empty() {
            let mut top_pts = Vec::new();
            let mut mid_pts = Vec::new();
            let mut bot_pts = Vec::new();
            for &(ref opt_k, u, v) in cluster_uvs {
                if (u < 0.24 && v < 0.72) || (v < 0.22 && u < 0.74) {
                    top_pts.push((opt_k.as_deref(), u, v));
                } else if (u > 0.76 && v > 0.28) || (v > 0.78 && u > 0.26) {
                    bot_pts.push((opt_k.as_deref(), u, v));
                } else if ((u + v) - 1.0).abs() < 0.14 {
                    mid_pts.push((opt_k.as_deref(), u, v));
                }
            }

            let lanes = [
                ("топе", &top_pts),
                ("миде", &mid_pts),
                ("боте", &bot_pts),
            ];
            if let Some(&(best_lane, best_list)) = lanes.iter().max_by_key(|(_, l)| l.len()) {
                // Strictly require 3 or 4 enemies spotted together on ONE lane (never standard 2-1-2!)
                if best_list.len() >= 3 {
                    let cx = best_list.iter().map(|p| p.1).sum::<f32>() / best_list.len() as f32;
                    let cy = best_list.iter().map(|p| p.2).sum::<f32>() / best_list.len() as f32;

                    let target = tracked_enemies
                        .iter()
                        .filter(|e| {
                            !e.hero_key.starts_with("__mm_")
                                && !e.is_dead
                                && is_enemy_carry_or_mid(&e.hero_key)
                        })
                        .map(|e| {
                            let dist_cluster = (e.u - cx).hypot(e.v - cy);
                            let in_cluster = best_list
                                .iter()
                                .any(|(k, _, _)| *k == Some(e.hero_key.as_str()));
                            let nearby_enemies = cluster_uvs
                                .iter()
                                .filter(|(k, ou, ov)| {
                                    k.as_deref() != Some(e.hero_key.as_str())
                                        && (ou - e.u).hypot(ov - e.v) < 0.30
                                })
                                .count();
                            let iso_score =
                                if in_cluster || !e.is_visible || nearby_enemies > 0 || dist_cluster < 0.36 {
                                    -100
                                } else {
                                    100
                                };
                            (e, iso_score)
                        })
                        .filter(|(_, sc)| *sc > 0)
                        .max_by_key(|(_, sc)| *sc);

                    if let Some((best_target, _)) = target {
                        if self.try_fire("smoke_gank_window", clock / 120) {
                            alerts.push(OutgoingAlert {
                                category: AlertCategory::Hero,
                                title: format!(
                                    "Собери команду, разбей смок и выйди на {} — {} врагов на {best_lane}!",
                                    best_target.hero_name,
                                    best_list.len()
                                ),
                                detail: format!(
                                    "{} стоит совершенно один, пока большинство команды врага на {best_lane}.",
                                    best_target.hero_name
                                ),
                                severity: TipSeverity::Timing,
                                tone: CueTone::Timing,
                                duration: Duration::from_secs(7),
                            });
                        }
                    }
                }
            }
        }

        alerts
    }
}

#[derive(Debug, Clone)]
pub struct HeroManaStatus {
    pub q_casts_left: Option<i32>,
    pub mana_hungry: bool,
    pub has_regen_item: bool,
}

fn q_ability_mana_cost(hero_key: &str, q_level: i32) -> i32 {
    if q_level <= 0 {
        return 0;
    }
    let idx = (q_level.clamp(1, 4) - 1) as usize;
    match hero_key {
        "viper" => [18, 20, 22, 24][idx],
        "drow_ranger" => [9, 10, 11, 12][idx],
        "silencer" => 15,
        "clinkz" => [45, 50, 55, 60][idx],
        "storm_spirit" => [70, 80, 90, 100][idx],
        "zuus" => [65, 70, 75, 80][idx],
        "leshrac" => [80, 100, 120, 140][idx],
        "lina" => [100, 115, 130, 145][idx],
        "queenofpain" => [125, 135, 145, 155][idx],
        "puck" => [90, 100, 110, 120][idx],
        "skywrath_mage" => 95,
        "medusa" => [80, 100, 120, 140][idx],
        "morphling" => [115, 120, 125, 130][idx],
        "razor" => 125,
        "ember_spirit" => [80, 90, 100, 110][idx],
        "void_spirit" => [75, 80, 85, 90][idx],
        "tinker" => [95, 110, 125, 140][idx],
        "pugna" => [105, 125, 145, 165][idx],
        "necrolyte" => [100, 115, 130, 145][idx],
        "death_prophet" => [85, 100, 115, 130][idx],
        "phantom_assassin" => 30,
        "luna" => [90, 100, 110, 120][idx],
        "weaver" => 65,
        "arc_warden" => 75,
        "gyrocopter" => [105, 110, 115, 120][idx],
        _ => 0,
    }
}

/// Evaluates whether a Carry or Mid hero is heavily mana-reliant and computes how many Q casts remain.
pub fn evaluate_hero_mana_status(state: &NormalizedGameState, role: Role) -> Option<HeroManaStatus> {
    if !matches!(role, Role::Carry | Role::Mid) || state.hero.name.is_empty() {
        return None;
    }
    let hero_key = normalize_hero_key(&state.hero.name);
    let q_lvl = state
        .abilities
        .iter()
        .find(|a| a.slot_index == 0)
        .map(|a| a.level)
        .unwrap_or(if state.hero.level > 0 { 1 } else { 0 });
    let q_cost = q_ability_mana_cost(&hero_key, q_lvl);
    let q_casts_left = if q_cost > 0 {
        Some((state.hero.mana.max(0)) / q_cost)
    } else {
        None
    };

    let mana_hungry = q_cost > 0
        || matches!(
            hero_key.as_str(),
            "viper"
                | "storm_spirit"
                | "leshrac"
                | "zuus"
                | "tinker"
                | "skywrath_mage"
                | "lina"
                | "puck"
                | "queenofpain"
                | "pugna"
                | "death_prophet"
                | "obsidian_destroyer"
                | "invoker"
                | "ember_spirit"
                | "void_spirit"
                | "morphling"
                | "medusa"
                | "clinkz"
                | "weaver"
                | "razor"
                | "windrunner"
                | "necrolyte"
                | "arc_warden"
                | "luna"
                | "gyrocopter"
                | "drow_ranger"
                | "silencer"
        );

    let has_bottle_charges = state
        .main_items
        .iter()
        .any(|(_, it)| it.name.contains("bottle") && it.charges > 0);
    let has_regen_item = has_bottle_charges
        || state.has_item_containing("clarity")
        || state.has_item_containing("enchanted_mango")
        || state.has_item_containing("arcane_boots")
        || state.has_item_containing("soul_ring")
        || state.has_item_containing("falcon_blade")
        || state.has_item_containing("kaya")
        || state.has_item_containing("orchid")
        || state.has_item_containing("bloodthorn")
        || state.has_item_containing("cyclone")
        || state.has_item_containing("witch_blade")
        || state.has_item_containing("devastator")
        || state.has_item_containing("octarine_core")
        || state.has_item_containing("void_stone")
        || state.has_item_containing("cornucopia")
        || state.has_item_containing("phylactery");

    Some(HeroManaStatus {
        q_casts_left,
        mana_hungry,
        has_regen_item,
    })
}

fn plural_shot_ru(n: i32) -> &'static str {
    let m100 = n.abs() % 100;
    let m10 = m100 % 10;
    if (11..=14).contains(&m100) {
        "выстрелов"
    } else if m10 == 1 {
        "выстрел"
    } else if (2..=4).contains(&m10) {
        "выстрела"
    } else {
        "выстрелов"
    }
}

fn plural_cast_ru(n: i32) -> &'static str {
    let m100 = n.abs() % 100;
    let m10 = m100 % 10;
    if (11..=14).contains(&m100) {
        "кастов"
    } else if m10 == 1 {
        "каст"
    } else if (2..=4).contains(&m10) {
        "каста"
    } else {
        "кастов"
    }
}

fn is_enemy_support_key(hero_key: &str) -> bool {
    let norm = normalize_hero_key(hero_key);
    if matches!(
        norm.as_str(),
        "pudge"
            | "earthshaker"
            | "tiny"
            | "spirit_breaker"
            | "bounty_hunter"
            | "nyx_assassin"
            | "tusk"
            | "earth_spirit"
            | "mirana"
            | "hoodwink"
            | "rattletrap"
            | "vengefulspirit"
            | "marci"
            | "elder_titan"
    ) {
        return true;
    }
    if let Some(cat) = find_catalog_hero(&norm) {
        return cat.primary_role().is_support()
            || (cat.roles.contains(&Role::Support4) && cat.roles[0] == Role::Support4)
            || (cat.roles.contains(&Role::Support5) && cat.roles[0] == Role::Support5);
    }
    matches!(
        norm.as_str(),
        "lion"
            | "crystal_maiden"
            | "shadow_shaman"
            | "oracle"
            | "dazzle"
            | "lich"
            | "witch_doctor"
            | "jakiro"
            | "disruptor"
            | "warlock"
            | "bane"
            | "treant"
            | "rubick"
            | "hoodwink"
            | "nyx_assassin"
            | "spirit_breaker"
            | "bounty_hunter"
            | "tusk"
            | "earth_spirit"
            | "mirana"
            | "ancient_apparition"
            | "shadow_demon"
            | "skywrath_mage"
            | "dark_willow"
            | "grimstroke"
            | "undying"
            | "snapfire"
            | "wisp"
            | "phoenix"
            | "ringmaster"
            | "rattletrap"
            | "vengefulspirit"
            | "elder_titan"
            | "chen"
    )
}

fn is_enemy_carry_or_mid(hero_key: &str) -> bool {
    let norm = normalize_hero_key(hero_key);
    if let Some(cat) = find_catalog_hero(&norm) {
        return matches!(cat.primary_role(), Role::Carry | Role::Mid);
    }
    false
}

/// Classifies normalized minimap coordinates `(u, v)` into our side's Triangle ("нашу тройку")
/// or Main Jungle ("наш лес"), excluding Mid/Top/Bot lane paths.
fn classify_our_jungle_or_triangle(team_is_radiant: bool, u: f32, v: f32) -> Option<&'static str> {
    if ((u + v) - 1.0).abs() < 0.08 {
        return None;
    }
    if team_is_radiant {
        // Radiant Triangle (top-left above river/mid)
        if (0.16..=0.39).contains(&u) && (0.36..=0.56).contains(&v) {
            return Some("нашу тройку");
        }
        // Radiant Main Jungle (south of mid, west of bot river)
        if (0.37..=0.73).contains(&u) && (0.56..=0.81).contains(&v) {
            return Some("наш лес");
        }
    } else {
        // Dire Triangle (right side above bot lane)
        if (0.61..=0.84).contains(&u) && (0.44..=0.64).contains(&v) {
            return Some("нашу тройку");
        }
        // Dire Main Jungle (north of mid, south of top lane)
        if (0.27..=0.63).contains(&u) && (0.19..=0.44).contains(&v) {
            return Some("наш лес");
        }
    }
    None
}

fn next_event_timestamp(clock: i32, first: i32, period: i32) -> i32 {
    if clock <= first {
        first
    } else {
        let rem = (clock - first) % period;
        if rem == 0 {
            clock
        } else {
            clock + (period - rem)
        }
    }
}

#[derive(Debug, Clone)]
pub struct CoachTip {
    pub category: AlertCategory,
    pub headline: String,
    pub detail: String,
    pub severity: TipSeverity,
}

#[derive(Debug, Clone)]
pub struct MapTimerItem {
    pub label: String,
    pub seconds_left: i32,
    pub highlight: bool,
}

#[derive(Debug, Clone)]
pub struct BuybackStatus {
    pub ready: bool,
    pub gold_needed: i32,
    pub cooldown: i32,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct PaceComparison {
    pub actual_lh: i32,
    pub expected_lh: i32,
    pub delta_lh: i32,
    pub denies: i32,
    pub show_cs_benchmark: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RoshanTracker {
    pub killed_at_clock: Option<i32>,
    pub kill_count: i32,
    pub auto_detected: bool,
    last_gsi_alive: Option<bool>,
    last_event_time: Option<i32>,
    had_aegis_item: bool,
}

impl RoshanTracker {
    pub fn mark_killed(&mut self, clock_time: i32) {
        self.killed_at_clock = Some(clock_time);
        self.kill_count += 1;
        self.auto_detected = false;
    }

    pub fn reset(&mut self) {
        self.killed_at_clock = None;
        self.kill_count = 0;
        self.auto_detected = false;
        self.last_gsi_alive = None;
        self.last_event_time = None;
        self.had_aegis_item = false;
    }

    /// Automatically starts/updates Roshan & Aegis countdown using GSI `roshan`,
    /// `map.roshan_state`, `events`, and `item_aegis` appearing in the hero's inventory.
    pub fn sync_from_gsi(&mut self, state: &NormalizedGameState) -> Option<OutgoingAlert> {
        let clock = state.map.clock_time;
        let mut triggered_now = false;

        // 1. GSI `roshan` block (alive transitions to false, or phase_time_remaining active)
        if let Some(ref r) = state.roshan {
            if let Some(alive) = r.alive {
                if !alive && self.last_gsi_alive != Some(false) {
                    self.killed_at_clock = Some(clock);
                    self.kill_count += 1;
                    self.auto_detected = true;
                    triggered_now = true;
                } else if alive && self.last_gsi_alive == Some(false) {
                    self.killed_at_clock = None;
                }
                self.last_gsi_alive = Some(alive);
            }
        }

        // 2. GSI `map.roshan_state`
        if !triggered_now {
            if let Some(ref rs) = state.map.roshan_state {
                if rs == "respawning" && self.killed_at_clock.is_none() {
                    self.killed_at_clock = Some(clock);
                    self.kill_count += 1;
                    self.auto_detected = true;
                    triggered_now = true;
                } else if rs == "alive" && self.auto_detected {
                    self.killed_at_clock = None;
                }
            }
        }

        // 3. GSI `events` (`roshan_killed` / `aegis_picked_up`)
        if !triggered_now {
            for ev in &state.events {
                if (ev.event_type == "roshan_killed" || ev.event_type == "aegis_picked_up")
                    && self.last_event_time != Some(ev.game_time)
                {
                    self.last_event_time = Some(ev.game_time);
                    let already_tracked = self
                        .killed_at_clock
                        .map(|k| (clock - k).abs() <= 20)
                        .unwrap_or(false);
                    if !already_tracked {
                        self.killed_at_clock = Some(clock);
                        self.kill_count += 1;
                        self.auto_detected = true;
                        triggered_now = true;
                    }
                }
            }
        }

        // 4. Live match fallback: `item_aegis` appearing in your hero's GSI inventory
        let has_aegis = state.has_item_containing("aegis");
        if !triggered_now && has_aegis && !self.had_aegis_item {
            let already_tracked = self
                .killed_at_clock
                .map(|k| (clock - k).abs() <= 25)
                .unwrap_or(false);
            if !already_tracked {
                self.killed_at_clock = Some(clock);
                self.kill_count += 1;
                self.auto_detected = true;
                triggered_now = true;
            }
        }
        self.had_aegis_item = has_aegis;

        triggered_now.then(|| OutgoingAlert {
            category: AlertCategory::Roshan,
            title: "Рошан убит · Аегис 5:00".to_string(),
            detail: "Таймер запущен автоматически — следи за временем Аегиса и респавном 5–8 мин."
                .to_string(),
            severity: TipSeverity::Timing,
            tone: CueTone::Timing,
            duration: Duration::from_secs(6),
        })
    }

    pub fn status_text(&self, clock_time: i32, gsi_roshan_state: Option<&str>) -> Option<String> {
        if let Some(state_str) = gsi_roshan_state {
            if !state_str.is_empty() && state_str != "alive" && self.killed_at_clock.is_none() {
                return Some(format!("Рошан: {state_str}"));
            }
        }
        let killed_at = self.killed_at_clock?;
        let elapsed = (clock_time - killed_at).max(0);
        let max_respawn = (480 - (self.kill_count - 1).max(0) * 60).max(300);

        if elapsed < 300 {
            Some(format!("Аегис: {}", format_clock(300 - elapsed)))
        } else if elapsed <= max_respawn {
            Some(format!(
                "Окно Рошана (ещё {})",
                format_clock(max_respawn - elapsed)
            ))
        } else {
            Some("Рошан уже возродился".to_string())
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct TalentSkillInfo {
    pub slot: String,
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub ult: bool,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct TalentOption {
    #[serde(default)]
    pub id: i32,
    pub key: String,
    pub text: String,
    pub wr: Option<f32>,
    #[serde(default)]
    pub picks: u32,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct TalentTier {
    pub tier: i32,
    pub left: TalentOption,
    pub right: TalentOption,
    pub best: String,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct HeroTalentData {
    pub skills: Vec<TalentSkillInfo>,
    pub order: Vec<String>,
    pub talents: Vec<TalentTier>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TalentRecommendation {
    pub tier: i32,
    pub is_left: bool,
    pub best_side_label: String,
    pub best_short_side: String,
    pub best_text: String,
    pub best_wr: Option<f32>,
    pub alt_text: String,
    pub alt_wr: Option<f32>,
    pub best_picks: u32,
    pub alt_picks: u32,
    pub already_picked: bool,
}

static HERO_TALENT_DB: std::sync::OnceLock<std::collections::HashMap<String, HeroTalentData>> =
    std::sync::OnceLock::new();

static LIVE_TALENT_STATS: std::sync::OnceLock<
    std::sync::RwLock<std::collections::HashMap<String, (f32, u32)>>,
> = std::sync::OnceLock::new();

pub fn register_live_talent_stats<I>(entries: I)
where
    I: IntoIterator<Item = (String, f32, u32)>,
{
    let lock = LIVE_TALENT_STATS.get_or_init(|| std::sync::RwLock::new(Default::default()));
    if let Ok(mut guard) = lock.write() {
        for (key, wr, picks) in entries {
            guard.insert(key, (wr, picks));
        }
    }
}

fn live_talent_stat_for(key: &str) -> Option<(f32, u32)> {
    let lock = LIVE_TALENT_STATS.get()?;
    let guard = lock.read().ok()?;
    guard.get(key).copied()
}

pub fn hero_talent_db() -> &'static std::collections::HashMap<String, HeroTalentData> {
    HERO_TALENT_DB.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/hero_talents.json")).unwrap_or_default()
    })
}

fn compact_talent_snippet(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

fn talent_ability_status(
    tier: &TalentTier,
    abilities: &[crate::gsi::types::GsiAbility],
) -> (bool, bool) {
    let has_any_special = abilities
        .iter()
        .any(|a| a.name.starts_with("special_bonus_"));
    if !has_any_special {
        return (false, false);
    }
    let picked = abilities.iter().any(|a| {
        a.level > 0
            && ((a.name == tier.left.key && !tier.left.key.is_empty())
                || (a.name == tier.right.key && !tier.right.key.is_empty()))
    });
    (true, picked)
}

fn build_talent_recommendation(tier: &TalentTier, already_picked: bool) -> TalentRecommendation {
    let resolve_opt = |opt: &TalentOption| -> (Option<f32>, u32) {
        if let Some((live_wr, live_picks)) = live_talent_stat_for(&opt.key) {
            if live_picks >= 15 {
                return (Some(live_wr), live_picks);
            }
        }
        (opt.wr, opt.picks)
    };
    let (l_wr, l_picks) = resolve_opt(&tier.left);
    let (r_wr, r_picks) = resolve_opt(&tier.right);
    let is_left = match (l_wr, r_wr) {
        (Some(lw), Some(rw)) => {
            if l_picks >= 25 && r_picks >= 25 {
                lw >= rw
            } else {
                l_picks >= r_picks
            }
        }
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => {
            if l_picks != r_picks {
                l_picks >= r_picks
            } else {
                tier.best.eq_ignore_ascii_case("L")
            }
        }
    };
    let (best_opt, alt_opt, best_wr, best_picks, alt_wr, alt_picks) = if is_left {
        (&tier.left, &tier.right, l_wr, l_picks, r_wr, r_picks)
    } else {
        (&tier.right, &tier.left, r_wr, r_picks, l_wr, l_picks)
    };
    TalentRecommendation {
        tier: tier.tier,
        is_left,
        best_side_label: if is_left {
            "Левый".to_string()
        } else {
            "Правый".to_string()
        },
        best_short_side: if is_left {
            "Лев.".to_string()
        } else {
            "Прав.".to_string()
        },
        best_text: best_opt.text.clone(),
        best_wr,
        alt_text: alt_opt.text.clone(),
        alt_wr,
        best_picks,
        alt_picks,
        already_picked,
    }
}

/// Returns the active or next recommended talent tier for the player's hero with winrate comparison.
pub fn hero_talent_recommendation(
    hero_name: &str,
    hero_level: i32,
    abilities: &[crate::gsi::types::GsiAbility],
) -> Option<TalentRecommendation> {
    let hero_key = crate::meta::normalize_hero_key(hero_name);
    let data = hero_talent_db().get(&hero_key)?;
    if data.talents.is_empty() {
        return None;
    }

    let has_any_special = abilities
        .iter()
        .any(|a| a.name.starts_with("special_bonus_"));
    if has_any_special {
        // First priority: lowest unlocked tier that has not been picked yet.
        for tier in &data.talents {
            if hero_level >= tier.tier {
                let (_, picked) = talent_ability_status(tier, abilities);
                if !picked {
                    return Some(build_talent_recommendation(tier, false));
                }
            }
        }
        // Next upcoming tier not yet unlocked.
        for tier in &data.talents {
            if hero_level < tier.tier {
                return Some(build_talent_recommendation(tier, false));
            }
        }
        return data
            .talents
            .last()
            .map(|t| build_talent_recommendation(t, true));
    }

    // Fallback when GSI omits hidden special_bonus_* entries: pick current/upcoming tier by level.
    let target_tier = if hero_level <= 10 {
        10
    } else if hero_level <= 15 {
        15
    } else if hero_level <= 20 {
        20
    } else {
        25
    };
    data.talents
        .iter()
        .find(|t| t.tier == target_tier)
        .or_else(|| data.talents.last())
        .map(|t| build_talent_recommendation(t, false))
}

fn ability_max_allowed_rank(hero_key: &str, is_ult: bool, hero_level: i32) -> i32 {
    if is_ult {
        if hero_key == "meepo" {
            i32::from(hero_level >= 3) + i32::from(hero_level >= 10) + i32::from(hero_level >= 17)
        } else {
            i32::from(hero_level >= 6) + i32::from(hero_level >= 12) + i32::from(hero_level >= 18)
        }
    } else if hero_key == "invoker" {
        ((hero_level + 1) / 2 + 1).clamp(1, 7)
    } else {
        ((hero_level + 1) / 2).clamp(1, 4)
    }
}

/// Recommends the next ability upgrade across all 128 heroes using `assets/hero_talents.json`.
pub fn suggest_skill_from_db(state: &NormalizedGameState) -> Option<(String, String)> {
    let hero_key = crate::meta::normalize_hero_key(&state.hero.name);
    let data = hero_talent_db().get(&hero_key)?;
    if data.skills.is_empty() || state.hero.level <= 0 {
        return None;
    }

    let current_ranks: std::collections::HashMap<&str, i32> = state
        .abilities
        .iter()
        .filter(|a| !a.name.starts_with("special_bonus_"))
        .map(|a| (a.name.as_str(), a.level.max(0)))
        .collect();

    let mut needed: std::collections::HashMap<&str, i32> = std::collections::HashMap::new();
    for slot in &data.order {
        let Some(skill) = data.skills.iter().find(|s| s.slot == *slot) else {
            continue;
        };
        let count = needed.entry(slot.as_str()).or_insert(0);
        *count += 1;
        let cur = current_ranks.get(skill.key.as_str()).copied().unwrap_or(0);
        let max_cap = if skill.ult {
            3
        } else if hero_key == "invoker" {
            7
        } else {
            4
        };
        let allowed = ability_max_allowed_rank(&hero_key, skill.ult, state.hero.level);
        if cur < *count && cur < allowed && cur < max_cap {
            return Some((format!("[{}] {}", skill.slot, skill.name), skill.key.clone()));
        }
    }

    // Fallback pass if the player leveled an off-order spell earlier: pick any legal non-maxed skill.
    for prefer_ult in [true, false] {
        for skill in &data.skills {
            if skill.ult != prefer_ult {
                continue;
            }
            let cur = current_ranks.get(skill.key.as_str()).copied().unwrap_or(0);
            let max_cap = if skill.ult {
                3
            } else if hero_key == "invoker" {
                7
            } else {
                4
            };
            let allowed = ability_max_allowed_rank(&hero_key, skill.ult, state.hero.level);
            if cur < allowed && cur < max_cap {
                return Some((format!("[{}] {}", skill.slot, skill.name), skill.key.clone()));
            }
        }
    }

    None
}

fn format_talent_pill_label(rec: &TalentRecommendation) -> String {
    let snippet = compact_talent_snippet(&rec.best_text, 28);
    if let Some(wr) = rec.best_wr {
        format!("Талант {}: {} ({snippet} · {wr:.1}% WR)", rec.tier, rec.best_short_side)
    } else {
        format!("Талант {}: {} ({snippet})", rec.tier, rec.best_short_side)
    }
}

#[derive(Debug, Clone, Default)]
pub struct SkillAdvisor {
    last_level: i32,
    last_ability_points: i32,
    last_match_id: String,
    prompted_talent_tiers: [bool; 4],
    last_prompt_at: Option<std::time::Instant>,
    fountain_walkout_reprompted: bool,
    pub current_recommendation: Option<String>,
    pub current_ability_key: Option<String>,
    pub current_talent: Option<TalentRecommendation>,
}

impl SkillAdvisor {
    pub fn reset(&mut self) {
        self.last_level = 0;
        self.last_ability_points = 0;
        self.prompted_talent_tiers = [false; 4];
        self.last_prompt_at = None;
        self.fountain_walkout_reprompted = false;
        self.current_recommendation = None;
        self.current_ability_key = None;
        self.current_talent = None;
    }

    fn detect_new_talent_suggestion(&self, state: &NormalizedGameState) -> Option<(usize, String, String)> {
        let hero_key = crate::meta::normalize_hero_key(&state.hero.name);
        let data = hero_talent_db().get(&hero_key)?;
        for (idx, tier) in data.talents.iter().enumerate().take(4) {
            if state.hero.level < tier.tier {
                continue;
            }
            let (has_special, picked) = talent_ability_status(tier, &state.abilities);
            let should_prompt = if has_special {
                !picked && !self.prompted_talent_tiers[idx]
            } else {
                !self.prompted_talent_tiers[idx]
                    && (self.last_level < tier.tier
                        || (state.hero.ability_points > 0 && suggest_skill_from_db(state).is_none()))
            };
            if should_prompt {
                let rec = build_talent_recommendation(tier, false);
                return Some((
                    idx,
                    format_talent_pill_label(&rec),
                    format!("__talent__:{}", tier.tier),
                ));
            }
        }
        None
    }

    /// Detects hero level-ups (including PreGame fountain lvl 1) and picks the best skill or talent immediately.
    pub fn evaluate(&mut self, state: &NormalizedGameState) -> Option<(String, String)> {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }
        if state.hero.name.is_empty() || state.hero.level <= 0 {
            return None;
        }

        self.current_talent =
            hero_talent_recommendation(&state.hero.name, state.hero.level, &state.abilities);

        let talent_pick = self.detect_new_talent_suggestion(state);
        let skill_pick = pick_skill_suggestion(state).or_else(|| suggest_skill_from_db(state));

        let gained_point = state.hero.level > self.last_level
            || state.hero.ability_points > self.last_ability_points;
        let should_reassert_fountain = !gained_point
            && state.phase() == MatchPhase::PreGame
            && state.hero.level == 1
            && state.hero.ability_points > 0
            && !self.fountain_walkout_reprompted
            && state.map.clock_time >= -55
            && self
                .last_prompt_at
                .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(9));

        if let Some((tier_idx, label, ab_key)) = talent_pick {
            self.current_recommendation = Some(label.clone());
            self.current_ability_key = Some(ab_key.clone());
            if gained_point || state.hero.ability_points > 0 {
                self.last_level = state.hero.level;
                self.last_ability_points = state.hero.ability_points;
                self.prompted_talent_tiers[tier_idx] = true;
                self.last_prompt_at = Some(std::time::Instant::now());
                return Some((label, ab_key));
            }
            return None;
        }

        if let Some((lbl, k)) = skill_pick {
            self.current_recommendation = Some(lbl.clone());
            self.current_ability_key = Some(k.clone());
            self.last_level = state.hero.level;
            self.last_ability_points = state.hero.ability_points;
            if gained_point || should_reassert_fountain {
                if should_reassert_fountain {
                    self.fountain_walkout_reprompted = true;
                }
                self.last_prompt_at = Some(std::time::Instant::now());
                return Some((lbl, k));
            }
            return None;
        }

        // Only update levels once ability points stabilize; avoid dropping an initial level-up
        // if an ultra-early PreGame packet arrived without abilities populated yet.
        if !state.abilities.is_empty() && state.hero.ability_points == 0 {
            self.last_level = state.hero.level;
            self.last_ability_points = state.hero.ability_points;
        }
        None
    }
}

fn max_basic_rank_for_level(hero_level: i32) -> i32 {
    if hero_level <= 0 {
        return 0;
    }
    ((hero_level + 1) / 2).clamp(1, 4)
}

fn max_ult_rank_for_level(hero_level: i32) -> i32 {
    if hero_level >= 18 {
        3
    } else if hero_level >= 12 {
        2
    } else if hero_level >= 6 {
        1
    } else {
        0
    }
}

fn is_non_learnable_or_aux_ability(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("special_bonus")
        || lower.contains("empty")
        || lower.contains("innate")
        || lower.contains("aghanim")
        || lower.contains("shard")
        || lower.contains("scepter")
        || lower.contains("twin_gate")
        || lower.contains("portal")
        || lower.contains("ability_capture")
        || lower.contains("_jaunt")
        || lower.ends_with("_release")
        || lower.ends_with("_return")
        || lower.ends_with("_stop")
        || lower.ends_with("_cancel")
        || lower.ends_with("_end")
}

fn curated_ability_is_capped(
    state: &NormalizedGameState,
    curated: &str,
    max_basic: i32,
    max_ult: i32,
) -> bool {
    if state.abilities.is_empty() {
        return false;
    }
    let needle = match curated {
        "Фиссура" => "fissure",
        "Афтершок" => "aftershock",
        "Echo Slam" => "echo_slam",
        "Omnislash" => "omni_slash",
        "Blade Fury (крутилка)" => "blade_fury",
        "Крит (Blade Dance)" => "blade_dance",
        "God's Strength" => "gods_strength",
        "Storm Hammer" => "storm_bolt",
        "Great Cleave" => "great_cleave",
        "Mana Void" => "mana_void",
        "Blink" => "_blink",
        "Mana Break" => "mana_break",
        "Culling Blade" => "culling_blade",
        "Counter Helix" => "counter_helix",
        "Berserker's Call" => "berserkers_call",
        _ => return false,
    };
    if let Some(ab) = state
        .abilities
        .iter()
        .find(|a| a.name.to_ascii_lowercase().contains(needle))
    {
        let cap = if ab.ultimate { max_ult } else { max_basic };
        ab.level >= cap
    } else {
        false
    }
}

fn pick_skill_suggestion(state: &NormalizedGameState) -> Option<(String, String)> {
    let hero_key = crate::meta::normalize_hero_key(&state.hero.name);
    let lvl = state.hero.level;
    if lvl <= 0 {
        return None;
    }

    let basic_cap = max_basic_rank_for_level(lvl);
    let ult_cap = max_ult_rank_for_level(lvl);

    // 1. Prioritize Ultimate strictly at level 6+
    if ult_cap > 0 {
        if let Some(ult) = state
            .abilities
            .iter()
            .find(|a| a.ultimate && a.level < ult_cap && !is_non_learnable_or_aux_ability(&a.name))
        {
            return Some((format_ability_name(&state.hero.name, &ult.name), ult.name.clone()));
        }
    }

    // 2. Curated priority ability per well-known hero (respecting exact level caps + CDN key)
    let curated: Option<(&'static str, &'static str)> = match hero_key.as_str() {
        "earthshaker" => Some(if lvl == 1 {
            ("Фиссура", "earthshaker_fissure")
        } else if lvl == 6 || lvl == 12 || lvl == 18 {
            ("Echo Slam", "earthshaker_echo_slam")
        } else {
            ("Афтершок", "earthshaker_aftershock")
        }),
        "juggernaut" => Some(if lvl == 6 || lvl == 12 || lvl == 18 {
            ("Omnislash", "juggernaut_omni_slash")
        } else if lvl <= 7 && lvl % 2 == 1 {
            ("Blade Fury (крутилка)", "juggernaut_blade_fury")
        } else {
            ("Крит (Blade Dance)", "juggernaut_blade_dance")
        }),
        "sven" => Some(if lvl == 6 || lvl == 12 || lvl == 18 {
            ("God's Strength", "sven_gods_strength")
        } else if lvl == 1 {
            ("Storm Hammer", "sven_storm_bolt")
        } else {
            ("Great Cleave", "sven_great_cleave")
        }),
        "antimage" => Some(if lvl == 6 || lvl == 12 || lvl == 18 {
            ("Mana Void", "antimage_mana_void")
        } else if lvl == 2 || lvl == 4 {
            ("Blink", "antimage_blink")
        } else {
            ("Mana Break", "antimage_mana_break")
        }),
        "axe" => Some(if lvl == 6 || lvl == 12 || lvl == 18 {
            ("Culling Blade", "axe_culling_blade")
        } else if lvl % 2 == 1 {
            ("Counter Helix", "axe_counter_helix")
        } else {
            ("Berserker's Call", "axe_berserkers_call")
        }),
        _ => None,
    };

    if let Some((lbl, cdn_key)) = curated {
        if !curated_ability_is_capped(state, lbl, basic_cap, ult_cap) {
            return Some((lbl.to_string(), cdn_key.to_string()));
        }
    }

    // 3. Fallback from live GSI `abilities`
    let has_core_slots = state.abilities.iter().any(|a| a.slot_index < 3);
    let max_slot_for_basic = if has_core_slots { 2 } else { usize::MAX };

    state
        .abilities
        .iter()
        .filter(|a| {
            !a.ultimate
                && a.slot_index <= max_slot_for_basic
                && a.level < basic_cap
                && !is_non_learnable_or_aux_ability(&a.name)
        })
        .min_by_key(|a| (a.level, a.slot_index))
        .map(|a| (format_ability_name(&state.hero.name, &a.name), a.name.clone()))
}

/// Returns the default priority ability label and Steam CDN ability key for a hero preview/idle state.
pub fn hero_default_skill(hero_key: &str) -> (&'static str, &'static str) {
    let clean = crate::meta::normalize_hero_key(hero_key);
    match clean.as_str() {
        "juggernaut" => ("Blade Fury", "juggernaut_blade_fury"),
        "templar_assassin" => ("Refraction", "templar_assassin_refraction"),
        "sven" => ("Storm Hammer", "sven_storm_bolt"),
        "antimage" => ("Mana Break", "antimage_mana_break"),
        "drow_ranger" => ("Frost Arrows", "drow_ranger_frost_arrows"),
        "invoker" => ("Quas / Exort", "invoker_quas"),
        "puck" => ("Illusory Orb", "puck_illusory_orb"),
        "queenofpain" => ("Blink", "queenofpain_blink"),
        "storm_spirit" => ("Static Remnant", "storm_spirit_static_remnant"),
        "ember_spirit" => ("Sleight of Fist", "ember_spirit_sleight_of_fist"),
        "mars" => ("Spear of Mars", "mars_spear"),
        "axe" => ("Berserker's Call", "axe_berserkers_call"),
        "centaur" => ("Hoof Stomp", "centaur_hoof_stomp"),
        "tidehunter" => ("Gush", "tidehunter_gush"),
        "earthshaker" => ("Фиссура", "earthshaker_fissure"),
        "lion" => ("Earth Spike", "lion_impale"),
        "rubick" => ("Telekinesis", "rubick_telekinesis"),
        "spirit_breaker" => ("Charge of Darkness", "spirit_breaker_charge_of_darkness"),
        "pudge" => ("Meat Hook", "pudge_meat_hook"),
        "crystal_maiden" => ("Frostbite", "crystal_maiden_frostbite"),
        "witch_doctor" => ("Paralyzing Cask", "witch_doctor_paralyzing_cask"),
        "jakiro" => ("Dual Breath", "jakiro_dual_breath"),
        "dazzle" => ("Poison Touch", "dazzle_poison_touch"),
        "oracle" => ("Purifying Flames", "oracle_purifying_flames"),
        "abaddon" => ("Mist Coil", "abaddon_death_coil"),
        "lich" => ("Frost Blast", "lich_frost_nova"),
        _ => ("Начальная способность", "earthshaker_aftershock"),
    }
}

pub fn current_neutral_tier(clock_time: i32) -> u8 {
    if clock_time >= 3000 {
        4
    } else if clock_time >= 1800 {
        3
    } else if clock_time >= 900 {
        2
    } else {
        1
    }
}

#[derive(Debug, Clone)]
pub struct CoachSnapshot {
    pub tip: CoachTip,
    pub timers: Vec<MapTimerItem>,
    pub buyback: BuybackStatus,
    pub pace: PaceComparison,
    pub roshan_status: Option<String>,
}

pub fn evaluate_match(
    state: &NormalizedGameState,
    role: Role,
    roshan: &RoshanTracker,
) -> CoachSnapshot {
    let clock = state.map.clock_time;
    let buyback = evaluate_buyback(state);
    let pace = evaluate_pace(state, role);
    let timers = compute_map_timers_for_role(clock, state.map.daytime, role);
    let roshan_status = roshan.status_text(clock, state.map.roshan_state.as_deref());
    let tip = pick_primary_tip(state, role, &buyback, &pace, &timers, roshan);

    CoachSnapshot {
        tip,
        timers,
        buyback,
        pace,
        roshan_status,
    }
}

pub fn pace_rating_label(pace: &PaceComparison) -> (&'static str, TipSeverity) {
    if pace.delta_lh >= 5 {
        ("Топ фарм", TipSeverity::Neutral)
    } else if pace.delta_lh >= -5 {
        ("В норме", TipSeverity::Timing)
    } else {
        ("Отстаёшь", TipSeverity::Warning)
    }
}

fn evaluate_buyback(state: &NormalizedGameState) -> BuybackStatus {
    let cost = state.hero.buyback_cost;
    let cd = state.hero.buyback_cooldown;
    let gold = state.player.gold;

    if state.map.clock_time < 0 || cost <= 0 {
        return BuybackStatus {
            ready: false,
            gold_needed: 0,
            cooldown: cd,
            label: if state.map.clock_time < 0 {
                "До горна".to_string()
            } else {
                "Нет данных".to_string()
            },
        };
    }
    if cd > 0 {
        return BuybackStatus {
            ready: false,
            gold_needed: (cost - gold).max(0),
            cooldown: cd,
            label: format!("Выкуп КД {} ({cost}з)", format_clock(cd)),
        };
    }
    if gold >= cost {
        BuybackStatus {
            ready: true,
            gold_needed: 0,
            cooldown: 0,
            label: format!("Выкуп · {cost}з"),
        }
    } else {
        let needed = cost - gold;
        BuybackStatus {
            ready: false,
            gold_needed: needed,
            cooldown: 0,
            label: format!("Выкуп {cost}з (+{needed})"),
        }
    }
}

fn evaluate_pace(state: &NormalizedGameState, role: Role) -> PaceComparison {
    let minutes = (state.map.clock_time.max(0) as f32) / 60.0;
    let expected = if minutes < 0.5 {
        0
    } else if minutes <= 10.0 {
        ((role.cs_target_at_10m() as f32) * (minutes / 10.0)).round() as i32
    } else {
        let base = role.cs_target_at_10m() as f32;
        let extra = (minutes - 10.0) * role.cs_per_min_after_10m();
        (base + extra).round() as i32
    };
    let actual = state.player.lasthits;

    PaceComparison {
        actual_lh: actual,
        expected_lh: expected,
        delta_lh: actual - expected,
        denies: state.player.denies,
        show_cs_benchmark: !role.is_support() && minutes >= 0.5,
    }
}

pub fn compute_map_timers_for_role(
    clock: i32,
    currently_daytime: bool,
    role: Role,
) -> Vec<MapTimerItem> {
    let mut items = Vec::new();
    let policy = RoleAlertPolicy::for_role(role);

    if clock < 0 {
        if policy.bounty_runes {
            items.push(MapTimerItem {
                label: "Руны богатства".to_string(),
                seconds_left: -clock,
                highlight: clock >= -25,
            });
        }
        if policy.water_runes {
            items.push(MapTimerItem {
                label: "Руны воды".to_string(),
                seconds_left: 120 - clock,
                highlight: false,
            });
        }
        if policy.lotus {
            items.push(MapTimerItem {
                label: "Лотосы".to_string(),
                seconds_left: 180 - clock,
                highlight: false,
            });
        }
        items.push(MapTimerItem {
            label: "Мудрость".to_string(),
            seconds_left: 420 - clock,
            highlight: false,
        });
        return items;
    }

    if clock < 240 {
        if policy.water_runes {
            let next_water = if clock < 120 { 120 } else { 240 };
            let left = next_water - clock;
            items.push(MapTimerItem {
                label: "Руны воды".to_string(),
                seconds_left: left,
                highlight: left <= 22,
            });
        }
    } else if policy.power_runes {
        let left = next_interval_from(clock, 360, 120);
        items.push(MapTimerItem {
            label: "Руна усиления".to_string(),
            seconds_left: left,
            highlight: left <= 22,
        });
    }

    if policy.bounty_runes {
        let bounty_left = next_interval_from(clock, 240, 240);
        items.push(MapTimerItem {
            label: "Руны богатства".to_string(),
            seconds_left: bounty_left,
            highlight: bounty_left <= 25,
        });
    }

    if policy.lotus && clock < 900 {
        let lotus_left = next_interval_from(clock, 180, 180);
        if clock + lotus_left < 900 {
            items.push(MapTimerItem {
                label: "Лотосы".to_string(),
                seconds_left: lotus_left,
                highlight: lotus_left <= 25,
            });
        }
    }

    if policy.wisdom {
        let wisdom_left = next_interval_from(clock, 420, 420);
        items.push(MapTimerItem {
            label: "Мудрость".to_string(),
            seconds_left: wisdom_left,
            highlight: wisdom_left <= 30,
        });
    }

    if clock < 900 {
        let torm_left = 900 - clock;
        if torm_left <= 180 {
            items.push(MapTimerItem {
                label: "Терзатель".to_string(),
                seconds_left: torm_left,
                highlight: torm_left <= 30,
            });
        }
    }

    let cycle_left = next_interval_from(clock, 300, 300);
    if cycle_left <= 45 {
        items.push(MapTimerItem {
            label: if currently_daytime { "Ночь" } else { "День" }.to_string(),
            seconds_left: cycle_left,
            highlight: cycle_left <= 20,
        });
    }

    items.sort_by_key(|t| t.seconds_left);
    items.truncate(4);
    items
}

fn next_interval_from(clock: i32, first: i32, period: i32) -> i32 {
    if clock < first {
        first - clock
    } else {
        let rem = (clock - first) % period;
        if rem == 0 {
            0
        } else {
            period - rem
        }
    }
}

fn pick_primary_tip(
    state: &NormalizedGameState,
    role: Role,
    buyback: &BuybackStatus,
    pace: &PaceComparison,
    timers: &[MapTimerItem],
    roshan: &RoshanTracker,
) -> CoachTip {
    let clock = state.map.clock_time;
    let phase = state.phase();

    if phase == MatchPhase::Drafting {
        let advice = draft::build_draft_advice(
            role,
            &state.hero.name,
            &state.draft.allied_picks,
            &state.draft.enemy_picks,
            &state.draft.banned_heroes,
        );
        return CoachTip {
            category: AlertCategory::Draft,
            headline: advice.strategy_headline,
            detail: advice.strategy_detail,
            severity: TipSeverity::Timing,
        };
    }

    if phase == MatchPhase::PostGame {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: "Матч завершён".to_string(),
            detail: format!(
                "Итог: {} / {} / {} · Добито {} · GPM {}",
                state.player.kills,
                state.player.deaths,
                state.player.assists,
                state.player.lasthits,
                state.player.gpm
            ),
            severity: TipSeverity::Neutral,
        };
    }

    if clock < 0 {
        let policy = RoleAlertPolicy::for_role(role);
        if policy.bounty_runes && clock >= -35 {
            return CoachTip {
                category: AlertCategory::Rune,
                headline: format!("Через {} — руны богатства", format_seconds_ru(-clock)),
                detail: "Займи подход к руне вместе с командой и не отдайся до рога.".to_string(),
                severity: TipSeverity::Timing,
            };
        }
        return CoachTip {
            category: AlertCategory::Hero,
            headline: if clock >= -35 {
                format!("Выход крипов через {}", format_seconds_ru(-clock))
            } else {
                "Старт матча".to_string()
            },
            detail: "Купи стартовый закуп и займи позицию на линии до 0:00.".to_string(),
            severity: TipSeverity::Neutral,
        };
    }

    if !state.hero.alive && !state.hero.name.is_empty() {
        if clock >= 1500 && buyback.ready {
            return CoachTip {
                category: AlertCategory::Hero,
                headline: "Выкуп готов — оцени драку".to_string(),
                detail: "Не трать байбэк зря, если база и важные объекты не под угрозой."
                    .to_string(),
                severity: TipSeverity::Warning,
            };
        }
        return CoachTip {
            category: AlertCategory::Hero,
            headline: format!(
                "Возрождение через {}",
                format_seconds_ru(state.hero.respawn_seconds.max(0))
            ),
            detail: "Проверь предметы врагов на карте и наметь цель после респавна."
                .to_string(),
            severity: TipSeverity::Neutral,
        };
    }

    if state.hero.alive && state.hero.health_percent > 0 && state.hero.health_percent <= 35 {
        if let Some(bkb) = state.find_item_containing("black_king_bar") {
            if bkb.cooldown == 0 && bkb.can_cast && !state.hero.magicimmune {
                return CoachTip {
                    category: AlertCategory::Hero,
                    headline: "Прожми BKB или выходи из драки".to_string(),
                    detail: format!(
                        "Здоровье {}% — БКБ готово к нажатию.",
                        state.hero.health_percent
                    ),
                    severity: TipSeverity::Warning,
                };
            }
        }
        return CoachTip {
            category: AlertCategory::Hero,
            headline: "Мало здоровья — отойди в безопасную зону".to_string(),
            detail: format!(
                "Осталось {}% HP. Не подставляйся под фокус.",
                state.hero.health_percent
            ),
            severity: TipSeverity::Warning,
        };
    }

    if let Some(killed_at) = roshan.killed_at_clock {
        let elapsed = clock - killed_at;
        if (265..300).contains(&elapsed) {
            return CoachTip {
                category: AlertCategory::Roshan,
                headline: format!("Аегис закончится через {}", format_seconds_ru(300 - elapsed)),
                detail: "Не затягивай заход под вышки — скоро второй жизни не будет."
                    .to_string(),
                severity: TipSeverity::Warning,
            };
        }
    }

    if let Some(soonest) = timers.iter().find(|t| t.highlight && t.seconds_left <= 25) {
        let (cat, detail) = match soonest.label.as_str() {
            "Мудрость" => (
                AlertCategory::Wisdom,
                "Сместись к краю карты и забери руну мудрости ровно по таймеру.",
            ),
            "Терзатель" => (
                AlertCategory::Tormentor,
                "Собери команду за 15–20 секунд до появления Терзателя (15:00).",
            ),
            "Лотосы" => (
                AlertCategory::Lotus,
                "Проверь пруд лотосов на линии — бесплатный реген и мана.",
            ),
            "Руны воды" => (
                AlertCategory::Rune,
                if build::hero_uses_bottle(
                    &crate::meta::normalize_hero_key(&state.hero.name),
                    state.hero.id,
                    role,
                    Some(state),
                ) {
                    "Забери руну воды на реке и наполни Bottle."
                } else {
                    "Толкни пачку и забери руну воды на реке, чтобы не отдать врагу."
                },
            ),
            "Руна усиления" => (
                AlertCategory::Rune,
                "Подготовь вижн и смещение под речную руну усиления.",
            ),
            "Руны богатства" => (
                AlertCategory::Rune,
                "Забери руны богатства в лесу по пути между линиями.",
            ),
            _ => (
                AlertCategory::Rune,
                "Подготовься к смене цикла и обзору на карте.",
            ),
        };
        return CoachTip {
            category: cat,
            headline: format!("{} через {}", soonest.label, format_seconds_ru(soonest.seconds_left)),
            detail: detail.to_string(),
            severity: TipSeverity::Timing,
        };
    }

    let sec_in_min = clock % 60;
    if (104..=960).contains(&clock) && (role.is_support() || role == Role::Offlane) {
        if clock < 120 && (45..=55).contains(&sec_in_min) {
            let wait_s = 55 - sec_in_min;
            return CoachTip {
                category: AlertCategory::Stack,
                headline: if wait_s > 0 {
                    format!("Первый стак на :55 (через {})", format_seconds_ru(wait_s))
                } else {
                    "Первый стак — ударь крипов прямо сейчас (:55)".to_string()
                },
                detail: "На 1:55 ударь нейтралов и отбеги от границы кемпа — остальные стаки на :53."
                    .to_string(),
                severity: TipSeverity::Timing,
            };
        }
        if clock >= 120 && (43..=53).contains(&sec_in_min) {
            let wait_s = 53 - sec_in_min;
            return CoachTip {
                category: AlertCategory::Stack,
                headline: if wait_s > 0 {
                    format!("Стак кемпа на :53 (через {})", format_seconds_ru(wait_s))
                } else {
                    "Отводи крипов из кемпа прямо сейчас".to_string()
                },
                detail: "Ударь нейтралов на :53 и отбеги от границы лагеря.".to_string(),
                severity: TipSeverity::Timing,
            };
        }
    }

    if role.is_support()
        && state.map.ward_purchase_cooldown == 0
        && !state.has_item_containing("ward_observer")
        && !state.has_item_containing("ward_dispenser")
        && clock >= 120
    {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: "В лавке есть Observer Ward".to_string(),
            detail: "Возьми бесплатный вард и обнови обзор вокруг ключевой линии или леса."
                .to_string(),
            severity: TipSeverity::Timing,
        };
    }

    let has_tp = state.tp_scroll.is_some() || state.has_item_containing("travel_boots");
    if clock >= 180 && !has_tp {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: "Нет свитка телепорта".to_string(),
            detail: "Купи TP — без него не успеешь на контр-ганг или защиту вышки.".to_string(),
            severity: TipSeverity::Warning,
        };
    }

    if clock >= 1440
        && !buyback.ready
        && buyback.cooldown == 0
        && buyback.gold_needed > 0
        && buyback.gold_needed <= 350
    {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: format!("До выкупа не хватает {} з.", buyback.gold_needed),
            detail: "Не трать золото на мелкий компонент — добери сумму на байбэк перед дракой."
                .to_string(),
            severity: TipSeverity::Warning,
        };
    }

    if pace.show_cs_benchmark && pace.delta_lh <= -8 {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: format!(
                "Темп фарма: {} крипов (норма ~{})",
                pace.actual_lh, pace.expected_lh
            ),
            detail: "Фокус на добивании волн и ближайших лесных стаках, не гоняйся за трудными киллами."
                .to_string(),
            severity: TipSeverity::Neutral,
        };
    }

    if let Some(next_timer) = timers.first() {
        CoachTip {
            category: AlertCategory::Rune,
            headline: "Держи темп и следи за картой".to_string(),
            detail: format!(
                "Ближайший тайминг: {} через {}.",
                next_timer.label,
                format_clock(next_timer.seconds_left)
            ),
            severity: TipSeverity::Neutral,
        }
    } else {
        CoachTip {
            category: AlertCategory::Hero,
            headline: "Игра в процессе".to_string(),
            detail: "Фарми ключевые предметы и играй вокруг сильных таймингов команды."
                .to_string(),
            severity: TipSeverity::Neutral,
        }
    }
}

pub fn format_clock(seconds: i32) -> String {
    let neg = seconds < 0;
    let abs = seconds.abs();
    let mins = abs / 60;
    let secs = abs % 60;
    if neg {
        format!("-{mins}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimStage {
    Draft,
    Match,
}

/// Deterministic simulator for both Draft stage and Live Match events.
#[derive(Debug, Clone)]
pub struct MatchSimulator {
    pub active: bool,
    pub stage: SimStage,
    pub clock_time: i32,
    pub draft_secs: i32,
    accum_secs: f32,
}

impl Default for MatchSimulator {
    fn default() -> Self {
        Self {
            active: false,
            stage: SimStage::Match,
            clock_time: 158, // Start at 02:38 right before Lotus (3:00), Bounty (4:00), Water (4:00)
            draft_secs: 24,
            accum_secs: 0.0,
        }
    }
}

impl MatchSimulator {
    pub fn start_match(&mut self, start_clock: i32) {
        self.active = true;
        self.stage = SimStage::Match;
        self.clock_time = start_clock;
        self.accum_secs = 0.0;
    }

    pub fn start_draft(&mut self) {
        self.active = true;
        self.stage = SimStage::Draft;
        self.draft_secs = 24;
        self.accum_secs = 0.0;
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn tick(&mut self, dt_sec: f32) {
        if !self.active {
            return;
        }
        self.accum_secs += dt_sec;
        while self.accum_secs >= 1.0 {
            self.accum_secs -= 1.0;
            match self.stage {
                SimStage::Draft => {
                    if self.draft_secs > 1 {
                        self.draft_secs -= 1;
                    } else {
                        self.stage = SimStage::Match;
                        self.clock_time = -25;
                    }
                }
                SimStage::Match => {
                    self.clock_time += 1;
                }
            }
        }
    }

    pub fn build_state(&self, role: Role) -> NormalizedGameState {
        if self.stage == SimStage::Draft {
            let hero_picked = if self.draft_secs <= 12 {
                match role {
                    Role::Carry => "npc_dota_hero_sven",
                    Role::Mid => "npc_dota_hero_storm_spirit",
                    Role::Offlane => "npc_dota_hero_axe",
                    Role::Support4 => "npc_dota_hero_earthshaker",
                    Role::Support5 => "npc_dota_hero_lion",
                }
            } else {
                ""
            };
            return NormalizedGameState {
                is_simulated: true,
                map: GsiMap {
                    name: "draft".to_string(),
                    matchid: "TEST-DRAFT".to_string(),
                    game_state: if hero_picked.is_empty() {
                        "DOTA_GAMERULES_STATE_HERO_SELECTION".to_string()
                    } else {
                        "DOTA_GAMERULES_STATE_STRATEGY_TIME".to_string()
                    },
                    ..Default::default()
                },
                player: GsiPlayer {
                    name: "Тестовый игрок".to_string(),
                    team_name: "radiant".to_string(),
                    ..Default::default()
                },
                hero: GsiHero {
                    name: hero_picked.to_string(),
                    ..Default::default()
                },
                draft: NormalizedDraft {
                    active_team: 2,
                    time_remaining: self.draft_secs,
                    is_pick_turn: true,
                    allied_picks: vec!["npc_dota_hero_lion".to_string()],
                    enemy_picks: vec![
                        "npc_dota_hero_phantom_lancer".to_string(),
                        "npc_dota_hero_pudge".to_string(),
                    ],
                    banned_heroes: vec!["npc_dota_hero_viper".to_string()],
                },
                ..Default::default()
            };
        }

        let elapsed = (self.clock_time - 158).max(0);
        let lh = match role {
            Role::Carry => 18 + elapsed / 5,
            Role::Mid => 20 + elapsed / 5,
            Role::Offlane => 14 + elapsed / 6,
            Role::Support4 | Role::Support5 => 4 + elapsed / 15,
        };
        let hp_pct = if (435..=445).contains(&self.clock_time) {
            28
        } else {
            88
        };
        let has_tp = !(450..=462).contains(&self.clock_time);

        let main_items = vec![
            (
                "slot0".to_string(),
                GsiItem {
                    name: "item_phase_boots".to_string(),
                    ..Default::default()
                },
            ),
            (
                "slot1".to_string(),
                GsiItem {
                    name: "item_magic_wand".to_string(),
                    charges: 11,
                    ..Default::default()
                },
            ),
            (
                "slot2".to_string(),
                GsiItem {
                    name: "item_black_king_bar".to_string(),
                    can_cast: true,
                    cooldown: 0,
                    ..Default::default()
                },
            ),
        ];

        NormalizedGameState {
            is_simulated: true,
            last_packet_unix: 0,
            received_at: None,
            provider_timestamp: 0,
            packets_received: 1,
            is_spectating: false,
            map: GsiMap {
                name: "start".to_string(),
                matchid: "TEST-001".to_string(),
                game_time: self.clock_time + 75,
                clock_time: self.clock_time,
                daytime: (self.clock_time.max(0) / 300) % 2 == 0,
                nightstalker_night: false,
                game_state: if self.clock_time < 0 {
                    "DOTA_GAMERULES_STATE_PRE_GAME".to_string()
                } else {
                    "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string()
                },
                paused: false,
                win_team: "none".to_string(),
                customgamename: String::new(),
                radiant_score: 7,
                dire_score: 6,
                ward_purchase_cooldown: if role.is_support() { 0 } else { 45 },
                roshan_state: None,
                roshan_state_end_seconds: None,
            },
            player: GsiPlayer {
                name: "Тестовый игрок".to_string(),
                activity: "playing".to_string(),
                kills: 2,
                deaths: 1,
                assists: 4,
                lasthits: lh,
                denies: 6,
                team_name: "radiant".to_string(),
                gold: 1640 + elapsed * 6,
                gpm: if role.is_support() { 340 } else { 545 },
                xpm: 590,
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: if role.is_support() {
                    "npc_dota_hero_crystal_maiden".to_string()
                } else {
                    "npc_dota_hero_juggernaut".to_string()
                },
                level: 9,
                alive: true,
                buyback_cost: 420,
                buyback_cooldown: 0,
                health: (1250 * hp_pct) / 100,
                max_health: 1250,
                health_percent: hp_pct,
                mana: 340,
                max_mana: 460,
                mana_percent: 74,
                ..Default::default()
            },
            main_items,
            backpack_items: Vec::new(),
            stash_items: Vec::new(),
            tp_scroll: has_tp.then(|| GsiItem {
                name: "item_tpscroll".to_string(),
                charges: 1,
                ..Default::default()
            }),
            neutral_item: Some(GsiItem {
                name: "item_trusty_shovel".to_string(),
                ..Default::default()
            }),
            neutral_enhancement: None,
            abilities: vec![
                GsiAbility {
                    name: "juggernaut_blade_fury".to_string(),
                    level: 2,
                    ..Default::default()
                },
                GsiAbility {
                    name: "juggernaut_blade_dance".to_string(),
                    level: 1,
                    ..Default::default()
                },
                GsiAbility {
                    name: "juggernaut_omni_slash".to_string(),
                    level: 1,
                    ultimate: true,
                    ..Default::default()
                },
            ],
            draft: NormalizedDraft {
                active_team: 0,
                time_remaining: 0,
                is_pick_turn: false,
                allied_picks: vec![
                    if role.is_support() {
                        "npc_dota_hero_crystal_maiden".to_string()
                    } else {
                        "npc_dota_hero_juggernaut".to_string()
                    },
                    "npc_dota_hero_mars".to_string(),
                    "npc_dota_hero_invoker".to_string(),
                    "npc_dota_hero_rubick".to_string(),
                ],
                enemy_picks: vec![
                    "npc_dota_hero_nevermore".to_string(),
                    "npc_dota_hero_huskar".to_string(),
                    "npc_dota_hero_lion".to_string(),
                    "npc_dota_hero_axe".to_string(),
                    "npc_dota_hero_pudge".to_string(),
                ],
                banned_heroes: vec!["npc_dota_hero_viper".to_string()],
            },
            minimap_objects: Vec::new(),
            spectator_heroes: Vec::new(),
            roshan: None,
            events: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_modern_patch_timers_accurately() {
        let timers = compute_map_timers_for_role(400, true, Role::Carry);
        assert_eq!(timers[0].label, "Мудрость");
        assert_eq!(timers[0].seconds_left, 20);
        assert!(timers[0].highlight);
    }

    #[test]
    fn fires_independent_lotus_and_rune_notifications() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();
        let mut sim = MatchSimulator::default();
        sim.start_match(160); // 02:40 -> 20s before Lotus (3:00)

        let st1 = sim.build_state(Role::Carry);
        let a1 = disp.collect_alerts(&st1, Role::Carry, &rosh, &prefs);
        assert!(a1.iter().any(|a| a.category == AlertCategory::Lotus));

        // Same cycle shouldn't fire twice
        let a1_dup = disp.collect_alerts(&st1, Role::Carry, &rosh, &prefs);
        assert!(a1_dup.is_empty());

        // Jump to 01:57 (3s before 2:00) -> must NOT falsely fire "через 20 секунд" pre-warning
        let mut sim_late = MatchSimulator::default();
        sim_late.start_match(117);
        let st_late = sim_late.build_state(Role::Mid);
        let a_late = disp.collect_alerts(&st_late, Role::Mid, &rosh, &prefs);
        assert!(
            !a_late.iter().any(|a| a.title.contains("через")),
            "must not announce 20s pre-warning when only 3s remain"
        );

        // Jump to 03:40 -> 20s before Water runes on Mid
        sim.start_match(220);
        let st2 = sim.build_state(Role::Mid);
        let a2 = disp.collect_alerts(&st2, Role::Mid, &rosh, &prefs);
        assert!(a2.iter().any(|a| a.category == AlertCategory::Rune));
    }

    #[test]
    fn tracks_roshan_aegis_and_respawn_window() {
        let mut rosh = RoshanTracker::default();
        rosh.mark_killed(1200);
        assert_eq!(rosh.status_text(1300, None).as_deref(), Some("Аегис: 3:20"));
        assert_eq!(
            rosh.status_text(1550, None).as_deref(),
            Some("Окно Рошана (ещё 2:10)")
        );
        assert_eq!(
            rosh.status_text(1700, None).as_deref(),
            Some("Рошан уже возродился")
        );
    }

    #[test]
    fn auto_detects_roshan_from_aegis_and_events_and_suggests_skills() {
        let mut rosh = RoshanTracker::default();
        let mut state = NormalizedGameState {
            map: GsiMap {
                matchid: "m1".to_string(),
                clock_time: 1200,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_earthshaker".to_string(),
                level: 2,
                ..Default::default()
            },
            main_items: vec![(
                "slot0".to_string(),
                GsiItem {
                    name: "item_aegis".to_string(),
                    ..Default::default()
                },
            )],
            ..Default::default()
        };

        let alert = rosh.sync_from_gsi(&state);
        assert!(alert.is_some());
        assert_eq!(rosh.killed_at_clock, Some(1200));

        // Repeated frame should not double-count
        assert!(rosh.sync_from_gsi(&state).is_none());

        let mut skills = SkillAdvisor::default();
        let s1 = skills.evaluate(&state);
        assert_eq!(s1.as_ref().map(|(n, _)| n.as_str()), Some("Афтершок"));
        assert!(skills.evaluate(&state).is_none());
        state.hero.level = 6;
        let s2 = skills.evaluate(&state);
        assert_eq!(s2.as_ref().map(|(n, _)| n.as_str()), Some("Echo Slam"));
    }

    #[test]
    fn never_suggests_lvl6_ult_or_capped_skill_on_levels_4_and_5() {
        let state = NormalizedGameState {
            map: GsiMap {
                matchid: "m_sk".to_string(),
                clock_time: 240,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_lina".to_string(),
                level: 4,
                ..Default::default()
            },
            abilities: vec![
                GsiAbility {
                    slot_index: 0,
                    name: "lina_dragon_slave".to_string(),
                    level: 2,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 1,
                    name: "lina_light_strike_array".to_string(),
                    level: 1,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 2,
                    name: "lina_fiery_soul".to_string(),
                    level: 1,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 3,
                    name: "lina_laguna_blade".to_string(),
                    level: 0,
                    ultimate: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let mut adv = SkillAdvisor::default();
        let rec4 = adv.evaluate(&state);
        assert_eq!(rec4.as_ref().map(|(n, _)| n.as_str()), Some("Light Strike Array"));

        let mut st5 = state.clone();
        st5.hero.level = 5;
        st5.abilities[0].level = 3;
        let rec5 = adv.evaluate(&st5);
        assert_eq!(rec5.as_ref().map(|(n, _)| n.as_str()), Some("Light Strike Array"));
    }

    #[test]
    fn mid_role_disables_lotus_timers_and_alerts() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();
        let mut sim = MatchSimulator::default();
        sim.start_match(160);
        let st = sim.build_state(Role::Mid);

        let mid_alerts = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        assert!(!mid_alerts.iter().any(|a| a.category == AlertCategory::Lotus));

        let mid_timers = compute_map_timers_for_role(160, true, Role::Mid);
        assert!(!mid_timers.iter().any(|t| t.label == "Лотосы"));
    }

    #[test]
    fn carry_and_support_suppress_mid_water_and_bounty_runes() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();
        let mut sim = MatchSimulator::default();

        for role in [Role::Carry, Role::Support4, Role::Support5] {
            sim.start_match(102); // 01:42 (18s before Water Rune)
            let st_water = sim.build_state(role);
            let alerts_water = disp.collect_alerts(&st_water, role, &rosh, &prefs);
            assert!(
                !alerts_water.iter().any(|a| a.category == AlertCategory::Rune),
                "{role:?} should not receive mid water rune alerts"
            );

            sim.start_match(222); // 03:42 (18s before 4:00 Water & Bounty)
            let st_bounty = sim.build_state(role);
            let alerts_bounty = disp.collect_alerts(&st_bounty, role, &rosh, &prefs);
            assert!(
                !alerts_bounty.iter().any(|a| a.category == AlertCategory::Rune),
                "{role:?} should not receive bounty/water rune alerts"
            );

            let timers = compute_map_timers_for_role(160, true, role);
            assert!(!timers.iter().any(|t| t.label.contains("Руны") || t.label.contains("Руна")));
            assert!(timers.iter().any(|t| t.label == "Лотосы"));
        }
    }

    #[test]
    fn low_hp_warns_only_once_and_viper_counts_q_shots() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();

        let mut st = NormalizedGameState {
            map: GsiMap {
                clock_time: 180,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 47,
                name: "npc_dota_hero_viper".to_string(),
                level: 4,
                alive: true,
                health: 200,
                max_health: 800,
                health_percent: 25,
                mana: 72,
                max_mana: 400,
                mana_percent: 18,
                ..Default::default()
            },
            abilities: vec![GsiAbility {
                slot_index: 0,
                name: "viper_poison_attack".to_string(),
                level: 1,
                ..Default::default()
            }],
            ..Default::default()
        };

        let a1 = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        assert!(a1.iter().any(|a| a.title.contains("мало HP")));
        let mana_alert = a1
            .iter()
            .find(|a| a.title.contains("мана-реген"))
            .expect("Viper should get mana regen alert");
        assert!(
            mana_alert.title.contains("4 выстрела"),
            "Expected 72 / 18 = 4 shots in `{}`",
            mana_alert.title
        );

        // Next tick with still-low HP must NOT spam again
        st.map.clock_time = 215;
        let a2 = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        assert!(
            !a2.iter().any(|a| a.title.contains("мало HP")),
            "low HP alert spammed again while HP remained low!"
        );

        // After healing above 65%, another drop may trigger once
        st.hero.health_percent = 80;
        st.hero.mana_percent = 80;
        st.map.clock_time = 240;
        let _ = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        st.hero.health_percent = 20;
        st.map.clock_time = 250;
        let a3 = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        assert!(a3.iter().any(|a| a.title.contains("мало HP")));
    }

    #[test]
    fn tactical_vision_alerts_fire_for_mid_mia_jungle_ward_and_support_smoke() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();

        // 1. Mid role at 5:30 with enemy Lion missing >= 30s
        let mid_state = NormalizedGameState {
            map: GsiMap {
                clock_time: 330,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_storm_spirit".to_string(),
                alive: true,
                health_percent: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let snapshots_mia = vec![TrackedEnemySnapshot {
            hero_key: "lion".to_string(),
            hero_name: "Lion".to_string(),
            is_visible: false,
            missing_secs: 34,
            last_seen_secs_ago: 34,
            u: 0.72,
            v: 0.78,
            is_dead: false,
        }];
        let mid_alerts = disp.collect_tactical_vision_alerts(
            &mid_state,
            Role::Mid,
            &prefs,
            &snapshots_mia,
            &[],
        );
        assert!(
            mid_alerts.iter().any(|a| a.title.contains("Lion") && a.title.contains("под руну")),
            "Missing mid rune callout before 6:00: {mid_alerts:?}"
        );

        // Must NOT fire at or after 6:00 (clock >= 360)
        let mut post_six = mid_state.clone();
        post_six.map.clock_time = 360;
        let rubick_mia = vec![TrackedEnemySnapshot {
            hero_key: "rubick".to_string(),
            hero_name: "Rubick".to_string(),
            is_visible: false,
            missing_secs: 35,
            last_seen_secs_ago: 35,
            u: 0.25,
            v: 0.25,
            is_dead: false,
        }];
        let after_six_alerts = disp.collect_tactical_vision_alerts(
            &post_six,
            Role::Mid,
            &prefs,
            &rubick_mia,
            &[],
        );
        assert!(
            !after_six_alerts.iter().any(|a| a.title.contains("под руну")),
            "Mid rune MIA alert wrongly fired at/after 6:00: {after_six_alerts:?}"
        );

        // 2. Enemy support spotted in Radiant Main Jungle -> ward warning
        let sup_in_jungle = vec![TrackedEnemySnapshot {
            hero_key: "crystal_maiden".to_string(),
            hero_name: "Crystal Maiden".to_string(),
            is_visible: true,
            missing_secs: 0,
            last_seen_secs_ago: 0,
            u: 0.52,
            v: 0.68,
            is_dead: false,
        }];
        let jungle_alerts = disp.collect_tactical_vision_alerts(
            &mid_state,
            Role::Mid,
            &prefs,
            &sup_in_jungle,
            &[],
        );
        assert!(
            jungle_alerts
                .iter()
                .any(|a| a.title.contains("Crystal Maiden") && a.title.contains("наш лес") && a.title.contains("вард")),
            "Missing jungle ward warning: {jungle_alerts:?}"
        );

        // 3. Support role sees 3 enemies Top while enemy Anti-Mage farms solo Bot -> Smoke callout
        let sup_state = NormalizedGameState {
            hero: GsiHero {
                name: "npc_dota_hero_lion".to_string(),
                alive: true,
                health_percent: 100,
                ..Default::default()
            },
            ..mid_state
        };
        let smoke_snaps = vec![
            TrackedEnemySnapshot {
                hero_key: "antimage".to_string(),
                hero_name: "Anti-Mage".to_string(),
                is_visible: true,
                missing_secs: 0,
                last_seen_secs_ago: 0,
                u: 0.85,
                v: 0.88,
                is_dead: false,
            },
        ];
        let clusters = vec![
            (Some("axe".to_string()), 0.14, 0.22),
            (Some("lion".to_string()), 0.16, 0.20),
            (Some("zeus".to_string()), 0.13, 0.25),
            (Some("antimage".to_string()), 0.85, 0.88),
        ];
        let smoke_alerts = disp.collect_tactical_vision_alerts(
            &sup_state,
            Role::Support4,
            &prefs,
            &smoke_snaps,
            &clusters,
        );
        assert!(
            smoke_alerts
                .iter()
                .any(|a| a.title.contains("смок") && a.title.contains("Anti-Mage")),
            "Missing support smoke callout: {smoke_alerts:?}"
        );

        // 3b. Standard 2-1-2 laning must NEVER trigger a smoke gank alert!
        let mut disp_212 = NotificationDispatch::default();
        let clusters_212 = vec![
            (Some("axe".to_string()), 0.14, 0.22),
            (Some("lion".to_string()), 0.16, 0.20),
            (Some("zeus".to_string()), 0.50, 0.50),
            (Some("antimage".to_string()), 0.85, 0.88),
            (Some("crystal_maiden".to_string()), 0.83, 0.86),
        ];
        let snaps_212 = vec![
            TrackedEnemySnapshot {
                hero_key: "zeus".to_string(),
                hero_name: "Zeus".to_string(),
                is_visible: true,
                missing_secs: 0,
                last_seen_secs_ago: 0,
                u: 0.50,
                v: 0.50,
                is_dead: false,
            },
            TrackedEnemySnapshot {
                hero_key: "antimage".to_string(),
                hero_name: "Anti-Mage".to_string(),
                is_visible: true,
                missing_secs: 0,
                last_seen_secs_ago: 0,
                u: 0.85,
                v: 0.88,
                is_dead: false,
            },
        ];
        let no_smoke_212 = disp_212.collect_tactical_vision_alerts(
            &sup_state,
            Role::Support4,
            &prefs,
            &snaps_212,
            &clusters_212,
        );
        assert!(
            !no_smoke_212.iter().any(|a| a.title.contains("смок")),
            "2-1-2 laning falsely fired smoke alert: {no_smoke_212:?}"
        );
    }

    #[test]
    fn stack_timings_lotus_15m_cutoff_and_clean_buyback_label() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();
        let mut sim = MatchSimulator::default();

        // First stack timing (minute 1) prompts :55
        sim.start_match(107); // 1:47
        let st1 = sim.build_state(Role::Support5);
        let a1 = disp.collect_alerts(&st1, Role::Support5, &rosh, &prefs);
        assert!(
            a1.iter().any(|a| a.category == AlertCategory::Stack && a.title.contains(":55")),
            "First stack at 1:47 should target :55: {a1:?}"
        );

        // Subsequent stack timing (minute 3) prompts :53
        sim.start_match(225); // 3:45
        let st2 = sim.build_state(Role::Support5);
        let a2 = disp.collect_alerts(&st2, Role::Support5, &rosh, &prefs);
        assert!(
            a2.iter().any(|a| a.category == AlertCategory::Stack && a.title.contains(":53")),
            "Subsequent stack at 3:45 should target :53: {a2:?}"
        );

        // Lotuses disabled starting at/toward minute 15 (14:40 -> next lotus 15:00 and >= 15:00)
        sim.start_match(880); // 14:40 (20s before 15:00)
        let st1440 = sim.build_state(Role::Support5);
        assert!(
            !disp
                .collect_alerts(&st1440, Role::Support5, &rosh, &prefs)
                .iter()
                .any(|a| a.category == AlertCategory::Lotus),
            "Should not prompt 15:00 lotus pool"
        );
        sim.start_match(900); // 15:00
        let st1500 = sim.build_state(Role::Support5);
        assert!(
            !disp
                .collect_alerts(&st1500, Role::Support5, &rosh, &prefs)
                .iter()
                .any(|a| a.category == AlertCategory::Lotus),
            "Should not prompt lotus at 15:00"
        );
        assert!(
            !compute_map_timers_for_role(900, true, Role::Support5)
                .iter()
                .any(|t| t.label == "Лотосы"),
            "HUD timer should hide Lotuses at 15:00+"
        );

        // Buyback ready label must NOT contain "ОК"
        let snap = evaluate_match(&st1500, Role::Carry, &rosh);
        assert!(!snap.buyback.label.contains("ОК"), "Found ОК in `{}`", snap.buyback.label);
    }

    #[test]
    fn all_128_heroes_have_skills_and_4_talent_tiers() {
        let db = hero_talent_db();
        for h in heroes::ALL_HEROES {
            let entry = db
                .get(h.key)
                .unwrap_or_else(|| panic!("Missing hero {} in hero_talents.json", h.key));
            assert!(
                entry.skills.len() >= 3,
                "Hero {} has too few skills: {:?}",
                h.key,
                entry.skills
            );
            assert_eq!(
                entry.talents.len(),
                4,
                "Hero {} should have 4 talent tiers, got {}",
                h.key,
                entry.talents.len()
            );
            for (idx, tier) in entry.talents.iter().enumerate() {
                assert_eq!(tier.tier, [10, 15, 20, 25][idx]);
                assert!(tier.best == "L" || tier.best == "R");
                assert!(!tier.left.text.is_empty() || !tier.right.text.is_empty());
            }
        }
    }

    #[test]
    fn instant_pregame_fountain_skill_up_and_talent_winrate_advice() {
        let mut advisor = SkillAdvisor::default();

        // 1) PreGame fountain lvl 1 fires IMMEDIATELY on first packet (zero delay)
        let mut st = NormalizedGameState::default();
        st.map.matchid = "pregame_instant_test".to_string();
        st.map.game_state = "DOTA_GAMERULES_STATE_PRE_GAME".to_string();
        st.map.clock_time = -68;
        st.hero.name = "npc_dota_hero_antimage".to_string();
        st.hero.level = 1;
        st.hero.ability_points = 1;

        let first = advisor.evaluate(&st);
        assert!(
            first.is_some(),
            "PreGame fountain lvl 1 must trigger skill suggestion immediately"
        );
        let (lbl1, key1) = first.unwrap();
        assert!(!lbl1.is_empty(), "Expected non-empty PreGame lvl 1 skill, got {lbl1}");
        assert!(!key1.is_empty());

        // Also test any of the 123 DB-driven heroes (not hardcoded in pick_skill_suggestion)
        let mut st_db = st.clone();
        st_db.hero.name = "npc_dota_hero_dazzle".to_string();
        let mut db_advisor = SkillAdvisor::default();
        let (d_lbl, d_key) = db_advisor
            .evaluate(&st_db)
            .expect("Dazzle PreGame lvl 1 must fire immediately from hero_talents.json");
        assert!(d_lbl.starts_with('['), "Expected slot tag `[Q/W/E]`, got {d_lbl}");
        assert!(!d_key.is_empty());

        // Calling again right away returns None (no spam)
        assert!(advisor.evaluate(&st).is_none());

        // 2) Level 10 immediately recommends a Talent with winrate %
        st.map.game_state = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string();
        st.map.clock_time = 650;
        st.hero.level = 10;
        st.hero.ability_points = 1;
        let lvl10 = advisor.evaluate(&st);
        assert!(lvl10.is_some(), "Level 10 must trigger talent recommendation immediately");
        let (t_lbl, t_key) = lvl10.unwrap();
        assert!(t_lbl.starts_with("Талант 10:"), "Got `{t_lbl}`");
        assert!(t_key == "__talent__:10");

        // Embedded OpenDota stats check (e.g. Earthshaker tier 10 & Antimage tier 15)
        let rec_es = hero_talent_recommendation("earthshaker", 10, &[]).expect("es talent rec");
        assert_eq!(rec_es.tier, 10);
        assert!(rec_es.best_wr.is_some(), "Expected real OpenDota winrate on Earthshaker tier 10");
        assert!(
            rec_es.best_wr.unwrap() >= rec_es.alt_wr.unwrap_or(0.0),
            "Recommended talent should have highest winrate: {rec_es:?}"
        );

        let rec_am15 = hero_talent_recommendation("antimage", 15, &[]).expect("am 15 rec");
        assert_eq!(rec_am15.tier, 15);
        assert!(rec_am15.best_wr.is_some());
        assert!(rec_am15.best_wr.unwrap() >= rec_am15.alt_wr.unwrap_or(0.0));
    }
}
