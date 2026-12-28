pub mod build;
pub mod draft;
pub mod heroes;
pub mod wards;

use crate::audio::CueTone;
use crate::gsi::types::{
    format_ability_name, format_hero_name, GsiAbility, GsiHero, GsiItem, GsiMap, GsiPlayer,
    MatchPhase, NormalizedDraft, NormalizedGameState,
};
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
}

impl NotificationDispatch {
    pub fn reset(&mut self) {
        self.fired_cycles.clear();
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
            self.fired_cycles.clear();
        }

        let mut alerts = Vec::new();
        let phase = state.phase();
        let clock = state.map.clock_time;
        let policy = RoleAlertPolicy::for_role(role);

        // Draft stage notifications
        if phase == MatchPhase::Drafting && prefs.draft_alerts {
            if !state.hero.name.is_empty() {
                if self.try_fire("draft_hero_picked", 1) {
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
            } else if self.try_fire("draft_started", 1) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Draft,
                    title: format!("Драфт · {}", role.label()),
                    detail: "Выбери вражеских героев в окне DotaBooster для точного контрпика."
                        .to_string(),
                    severity: TipSeverity::Neutral,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(5),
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

        // 1. Runes: Water (2:00, 4:00) & Power (6:00+ every 2m) — Mid only; Bounty suppressed for Carry/Support
        if prefs.runes {
            if clock < 250 && policy.water_runes {
                let target = if clock <= 125 { 120 } else { 240 };
                let left = target - clock;
                if (1..=22).contains(&left) && self.try_fire("water_soon", target) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: format!("Руны воды через {}", format_seconds_ru(left)),
                        detail: "Толкни пачку в миде, забери руну воды и наполни Bottle.".to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                } else if (0..=2).contains(&(-left)) && self.try_fire("water_spawn", target) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: "Руны воды на реке!".to_string(),
                        detail: "Обе речные руны на миду появились — забирай Bottle.".to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                }
            } else if clock >= 250 && policy.power_runes {
                let next_power = next_event_timestamp(clock, 360, 120);
                let left = next_power - clock;
                if (1..=22).contains(&left) && self.try_fire("power_soon", next_power) {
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
                if (1..=22).contains(&bounty_left) && self.try_fire("bounty_soon", next_bounty) {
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

        // 2. Lotus Pools (every 3:00 -> 180s) — side lanes only (disabled for Mid)
        if prefs.lotus && policy.lotus {
            let next_lotus = next_event_timestamp(clock, 180, 180);
            let lotus_left = next_lotus - clock;
            if (1..=22).contains(&lotus_left) && self.try_fire("lotus_soon", next_lotus) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Lotus,
                    title: format!("Лотосы созреют через {}", format_seconds_ru(lotus_left)),
                    detail: "Зайди к пруду на краю линии за бесплатным хилом и маной."
                        .to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Timing,
                    duration: Duration::from_secs(5),
                });
            } else if clock >= 180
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
            if (1..=28).contains(&wisdom_left) && self.try_fire("wisdom_soon", next_wisdom) {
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
            if (1..=30).contains(&left) && self.try_fire("tormentor_soon", 900) {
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

        // 6. Jungle Stack Window (:43..:48)
        if prefs.stacks && (100..=960).contains(&clock) && (role.is_support() || role == Role::Offlane)
        {
            let sec = clock % 60;
            if (43..=47).contains(&sec) && self.try_fire("stack_window", clock / 60) {
                alerts.push(OutgoingAlert {
                    category: AlertCategory::Stack,
                    title: "Окно стака — ударь на :53".to_string(),
                    detail: "Отведи лесных крипов от границы кемпа за 7 секунд до минуты."
                        .to_string(),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(5),
                });
            }
        }

        // 7. Hero survival / items / wards
        if prefs.hero_alerts {
            if state.hero.alive && state.hero.health_percent > 0 && state.hero.health_percent <= 35
            {
                if let Some(bkb) = state.find_item_containing("black_king_bar") {
                    if bkb.cooldown == 0
                        && bkb.can_cast
                        && !state.hero.magicimmune
                        && self.try_fire("press_bkb", clock / 20)
                    {
                        alerts.push(OutgoingAlert {
                            category: AlertCategory::Hero,
                            title: "Прожми BKB или выходи!".to_string(),
                            detail: format!("Осталось {}% HP, BKB готово.", state.hero.health_percent),
                            severity: TipSeverity::Warning,
                            tone: CueTone::Warning,
                            duration: Duration::from_secs(5),
                        });
                    }
                } else if self.try_fire("low_hp", clock / 25) {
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

#[derive(Debug, Clone, Default)]
pub struct SkillAdvisor {
    last_level: i32,
    last_ability_points: i32,
    last_match_id: String,
    pub current_recommendation: Option<String>,
    pub current_ability_key: Option<String>,
}

impl SkillAdvisor {
    pub fn reset(&mut self) {
        self.last_level = 0;
        self.last_ability_points = 0;
        self.current_recommendation = None;
        self.current_ability_key = None;
    }

    /// Detects hero level-ups from GSI and picks the best next ability (`(label, ability_cdn_key)`).
    pub fn evaluate(&mut self, state: &NormalizedGameState) -> Option<(String, String)> {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }
        if state.hero.name.is_empty() || state.hero.level <= 0 {
            return None;
        }

        let rec = pick_skill_suggestion(state);
        let gained_point = state.hero.level > self.last_level
            || state.hero.ability_points > self.last_ability_points;
        self.last_level = state.hero.level;
        self.last_ability_points = state.hero.ability_points;
        self.current_recommendation = rec.as_ref().map(|(lbl, _)| lbl.clone());
        self.current_ability_key = rec.as_ref().map(|(_, k)| k.clone());

        gained_point.then_some(rec).flatten()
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
            label: format!("Выкуп ОК · {cost}з"),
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

    if policy.lotus {
        let lotus_left = next_interval_from(clock, 180, 180);
        items.push(MapTimerItem {
            label: "Лотосы".to_string(),
            seconds_left: lotus_left,
            highlight: lotus_left <= 25,
        });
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
                "Забери руну воды на реке и наполни Bottle.",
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
    if (100..=960).contains(&clock)
        && (43..=53).contains(&sec_in_min)
        && (role.is_support() || role == Role::Offlane)
    {
        let wait_s = 53 - sec_in_min;
        return CoachTip {
            category: AlertCategory::Stack,
            headline: if wait_s > 0 {
                format!("Стак кемпа на :53 (через {})", format_seconds_ru(wait_s))
            } else {
                "Отводи крипов из кемпа прямо сейчас".to_string()
            },
            detail: "Ударь нейтралов на :53–:55 и отбеги от границы лагеря.".to_string(),
            severity: TipSeverity::Timing,
        };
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
            tp_scroll: has_tp.then(|| GsiItem {
                name: "item_tpscroll".to_string(),
                charges: 1,
                ..Default::default()
            }),
            neutral_item: Some(GsiItem {
                name: "item_trusty_shovel".to_string(),
                ..Default::default()
            }),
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
}
