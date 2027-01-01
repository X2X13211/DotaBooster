pub mod build;
pub mod draft;
pub mod heroes;
pub mod wards;

use crate::audio::CueTone;
use crate::coach::heroes::find_catalog_hero;
use crate::gsi::types::{
    format_ability_name, format_hero_name, format_item_name, GsiAbility, GsiHero, GsiItem, GsiMap,
    GsiPlayer, MatchPhase, NormalizedDraft, NormalizedGameState,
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

/// Detects active teamfight/combat from GSI hero telemetry with 4-second hysteresis
/// so the overlay smoothly fades out during fights without flickering.
#[derive(Debug, Clone, Default)]
pub struct CombatTracker {
    last_match_id: String,
    prev_health: Option<i32>,
    prev_alive: Option<bool>,
    prev_ab_cds: HashMap<String, i32>,
    prev_item_cds: HashMap<String, i32>,
    hold_until: Option<std::time::Instant>,
}

impl CombatTracker {
    pub fn reset(&mut self) {
        self.prev_health = None;
        self.prev_alive = None;
        self.prev_ab_cds.clear();
        self.prev_item_cds.clear();
        self.hold_until = None;
    }

    pub fn update(
        &mut self,
        state: Option<&NormalizedGameState>,
        now: std::time::Instant,
    ) -> bool {
        let Some(st) = state else {
            self.reset();
            return false;
        };
        if !st.map.matchid.is_empty() && st.map.matchid != self.last_match_id {
            self.last_match_id = st.map.matchid.clone();
            self.reset();
        }
        if st.phase() != MatchPhase::InProgress || !st.hero.alive {
            self.prev_health = None;
            self.prev_alive = Some(st.hero.alive);
            self.prev_ab_cds.clear();
            self.prev_item_cds.clear();
            self.hold_until = None;
            return false;
        }

        let in_fountain = is_hero_in_own_fountain(st);
        let just_respawned = self.prev_alive == Some(false) && st.hero.alive;
        let mut triggered = false;

        if !just_respawned && !in_fountain {
            if let Some(prev_hp) = self.prev_health {
                let threshold = (st.hero.max_health.max(100) * 3 / 100).max(28);
                if prev_hp - st.hero.health >= threshold {
                    triggered = true;
                }
            }
            if st.hero.stunned
                || st.hero.silenced
                || st.hero.hexed
                || st.hero.disarmed
                || st.hero.magicimmune
            {
                triggered = true;
            }
            if st.hero.health_percent > 0 && st.hero.health_percent <= 38 {
                triggered = true;
            }
            for ab in &st.abilities {
                if ab.name.is_empty() || ab.passive {
                    continue;
                }
                let prev = self.prev_ab_cds.get(&ab.name).copied().unwrap_or(0);
                if prev == 0 && ab.cooldown >= 2 {
                    triggered = true;
                }
            }
            for (_, it) in &st.main_items {
                if it.name.is_empty() {
                    continue;
                }
                let lower = it.name.to_ascii_lowercase();
                if lower.contains("ward") || lower.contains("tpscroll") {
                    continue;
                }
                let prev = self.prev_item_cds.get(&it.name).copied().unwrap_or(0);
                if prev == 0 && it.cooldown >= 3 {
                    triggered = true;
                }
            }
        }

        self.prev_health = Some(st.hero.health);
        self.prev_alive = Some(st.hero.alive);
        self.prev_ab_cds.clear();
        for ab in &st.abilities {
            if !ab.name.is_empty() {
                self.prev_ab_cds.insert(ab.name.clone(), ab.cooldown);
            }
        }
        self.prev_item_cds.clear();
        for (_, it) in &st.main_items {
            if !it.name.is_empty() {
                self.prev_item_cds.insert(it.name.clone(), it.cooldown);
            }
        }

        if triggered {
            self.hold_until = Some(now + Duration::from_secs(4));
        }

        self.hold_until.map(|until| now < until).unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct PostGameSummary {
    pub hero_key: String,
    pub hero_name: String,
    pub role: Role,
    pub match_won: Option<bool>,
    pub grade: &'static str,
    pub score_total: u8,
    pub duration_secs: i32,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    pub gpm: i32,
    pub xpm: i32,
    pub cs: i32,
    pub denies: i32,
    pub cs_at_10m: Option<i32>,
    pub cs_at_20m: Option<i32>,
    pub cs_10m_target: i32,
    pub first_major_item: Option<(String, i32, i32)>,
    pub unspent_gold_secs: i32,
    pub deaths_no_buyback_late: i32,
    pub sub_scores: [(&'static str, u8); 4],
    pub badges: Vec<String>,
    pub takeaways: [String; 3],
    pub next_game_focus: String,
    pub overlay_title: String,
    pub voice_line: String,
}

#[derive(Debug, Clone)]
pub struct PostGameTracker {
    match_id: String,
    hero_key: String,
    hero_name: String,
    player_is_radiant: Option<bool>,
    win_team: String,
    role: Role,
    finalized: bool,
    peak_clock: i32,
    kills: i32,
    deaths: i32,
    assists: i32,
    gpm: i32,
    xpm: i32,
    cs: i32,
    denies: i32,
    cs_at_10m: Option<i32>,
    cs_at_20m: Option<i32>,
    first_major_item: Option<(String, i32, i32)>,
    unspent_gold_acc: f32,
    deaths_no_buyback_late: i32,
    prev_alive: Option<bool>,
}

impl Default for PostGameTracker {
    fn default() -> Self {
        Self {
            match_id: String::new(),
            hero_key: String::new(),
            hero_name: String::new(),
            player_is_radiant: None,
            win_team: String::new(),
            role: Role::Carry,
            finalized: false,
            peak_clock: 0,
            kills: 0,
            deaths: 0,
            assists: 0,
            gpm: 0,
            xpm: 0,
            cs: 0,
            denies: 0,
            cs_at_10m: None,
            cs_at_20m: None,
            first_major_item: None,
            unspent_gold_acc: 0.0,
            deaths_no_buyback_late: 0,
            prev_alive: None,
        }
    }
}

impl PostGameTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update(
        &mut self,
        state: Option<&NormalizedGameState>,
        role: Role,
        build: Option<&crate::coach::build::LiveBuildPlan>,
        dt: f32,
    ) -> Option<PostGameSummary> {
        let st = state?;
        let phase = st.phase();
        let incoming_id = st.map.matchid.as_str();

        if phase != MatchPhase::PostGame {
            let diff_real_id = !incoming_id.is_empty()
                && incoming_id != "0"
                && !self.match_id.is_empty()
                && self.match_id != "0"
                && incoming_id != self.match_id;
            let new_game_started = self.finalized
                && (matches!(phase, MatchPhase::Drafting | MatchPhase::PreGame)
                    || (phase == MatchPhase::InProgress
                        && st.map.clock_time < 30
                        && self.peak_clock >= 60));
            if diff_real_id || new_game_started {
                self.reset();
            }
        }

        if !incoming_id.is_empty() && incoming_id != "0" && self.match_id.is_empty() {
            self.match_id = incoming_id.to_string();
        }

        if phase == MatchPhase::InProgress {
            let clock = st.map.clock_time;
            if !st.hero.name.is_empty() {
                self.hero_key = crate::meta::normalize_hero_key(&st.hero.name);
                self.hero_name = format_hero_name(&st.hero.name);
            }
            let is_rad = match st.player.team_name.trim().to_ascii_lowercase().as_str() {
                "radiant" => Some(true),
                "dire" => Some(false),
                _ => st.draft.player_team_is_radiant,
            };
            if let Some(is_rad) = is_rad {
                self.player_is_radiant = Some(is_rad);
            }
            self.role = role;
            self.peak_clock = self.peak_clock.max(clock);
            self.kills = st.player.kills;
            self.deaths = st.player.deaths;
            self.assists = st.player.assists;
            self.gpm = st.player.gpm;
            self.xpm = st.player.xpm;
            self.cs = st.player.lasthits;
            self.denies = st.player.denies;

            if clock >= 600 && self.cs_at_10m.is_none() {
                self.cs_at_10m = Some(st.player.lasthits);
            }
            if clock >= 1200 && self.cs_at_20m.is_none() {
                self.cs_at_20m = Some(st.player.lasthits);
            }

            if self.first_major_item.is_none() {
                if let Some(plan) = build {
                    if let Some(item) = plan.core_path.iter().find(|it| {
                        it.owned
                            && it.cost >= 2100
                            && !matches!(
                                it.key.as_str(),
                                "power_treads"
                                    | "phase_boots"
                                    | "arcane_boots"
                                    | "tranquil_boots"
                                    | "boots_of_bearing"
                                    | "guardian_greaves"
                                    | "travel_boots"
                                    | "travel_boots_2"
                            )
                    }) {
                        let target_min = item
                            .target_time_label
                            .split(|c: char| !c.is_ascii_digit())
                            .find(|s| !s.is_empty())
                            .and_then(|s| s.parse::<i32>().ok())
                            .unwrap_or(18)
                            .max(10);
                        self.first_major_item = Some((
                            item.name.clone(),
                            clock.max(0),
                            target_min * 60,
                        ));
                    }
                }
            }

            if st.hero.alive && clock >= 300 && st.player.gold >= 1100 {
                self.unspent_gold_acc += dt.clamp(0.0, 1.0);
            }

            if self.prev_alive == Some(true)
                && !st.hero.alive
                && clock >= 1500
                && st.hero.buyback_cost > 0
                && st.player.gold < st.hero.buyback_cost
            {
                self.deaths_no_buyback_late += 1;
            }
            self.prev_alive = Some(st.hero.alive);
            return None;
        }

        if phase == MatchPhase::PostGame
            && !self.finalized
            && self.peak_clock >= 60
            && !self.hero_key.is_empty()
        {
            self.finalized = true;
            if !st.map.win_team.is_empty() {
                self.win_team = st.map.win_team.clone();
            }
            if st.player.gpm > 0 {
                self.gpm = st.player.gpm;
                self.xpm = st.player.xpm;
                self.kills = st.player.kills;
                self.deaths = st.player.deaths;
                self.assists = st.player.assists;
                self.cs = st.player.lasthits;
                self.denies = st.player.denies;
            }
            return Some(self.build_summary());
        }

        None
    }

    fn build_summary(&self) -> PostGameSummary {
        let target_10 = self.role.cs_target_at_10m();
        let mut score: i32 = 74;
        let farm_score: i32;
        let timing_score: i32;
        let discipline_score: i32;
        let mut badges: Vec<String> = Vec::new();

        let kda_ratio = (self.kills + self.assists) as f32 / (self.deaths.max(1) as f32);
        let fight_score: i32 = if kda_ratio >= 5.0 {
            95
        } else if kda_ratio >= 3.5 {
            86
        } else if kda_ratio >= 2.2 {
            74
        } else if kda_ratio >= 1.4 {
            60
        } else {
            46
        };

        let line1 = if !self.role.is_support() {
            if let Some(cs10) = self.cs_at_10m {
                let diff = cs10 - target_10;
                score += (diff / 2).clamp(-14, 14);
                farm_score = (76 + diff * 2).clamp(32, 98);
                if diff >= 6 {
                    badges.push("Топ ластхит 10:00".to_string());
                }
                format!(
                    "10:00 крипы: {cs10} (цель {target_10}) · {} GPM",
                    self.gpm
                )
            } else {
                let mins = (self.peak_clock.max(60) as f32 / 60.0).max(1.0);
                let exp = ((target_10 as f32) * (mins / 10.0).min(1.0)).round() as i32;
                let diff = self.cs - exp;
                score += (diff / 2).clamp(-12, 12);
                farm_score = (74 + diff * 2).clamp(32, 98);
                format!("Крипы: {} (цель ~{exp}) · {} GPM", self.cs, self.gpm)
            }
        } else {
            if kda_ratio >= 4.0 {
                score += 12;
                badges.push("Сильный вклад в драки".to_string());
            } else if kda_ratio >= 2.5 {
                score += 5;
            } else if kda_ratio < 1.3 {
                score -= 8;
            }
            farm_score = if self.gpm >= 380 {
                84
            } else if self.gpm >= 300 {
                72
            } else {
                56
            };
            format!(
                "Участие в драках: КДА {}/{}/{} · {} GPM",
                self.kills, self.deaths, self.assists, self.gpm
            )
        };

        let line2 = if let Some((ref name, got_clk, tgt_clk)) = self.first_major_item {
            let delta_min = (tgt_clk - got_clk) / 60;
            if got_clk <= tgt_clk + 60 {
                score += 9;
                timing_score = (88 + delta_min * 4).clamp(78, 98);
                badges.push("Снайпер тайминга".to_string());
                if delta_min >= 1 {
                    format!("{name} на {} — быстрее плана на {delta_min} м", format_clock(got_clk))
                } else {
                    format!("{name} на {} — точно по таймингу", format_clock(got_clk))
                }
            } else {
                let late_min = ((got_clk - tgt_clk) / 60).max(1);
                score -= (late_min * 2).clamp(2, 10);
                timing_score = (72 - late_min * 5).clamp(36, 70);
                format!("{name} собран на {} (+{late_min} м к плану)", format_clock(got_clk))
            }
        } else if !self.role.is_support() && self.peak_clock >= 900 {
            score -= 6;
            timing_score = 52;
            "Ключевой кор-слот не успел собраться вовремя".to_string()
        } else {
            timing_score = fight_score;
            format!("Добивания: {} крипов / {} денаев", self.cs, self.denies)
        };

        let idle_secs = self.unspent_gold_acc.round() as i32;
        let line3 = if self.deaths_no_buyback_late > 0 {
            score -= (self.deaths_no_buyback_late * 7).clamp(7, 15);
            discipline_score = (62 - self.deaths_no_buyback_late * 14).clamp(25, 65);
            badges.push("Риск без байбэка".to_string());
            format!(
                "Смертей без байбека после 25:00: {} — береги золото на выкуп",
                self.deaths_no_buyback_late
            )
        } else if idle_secs >= 75 {
            score -= if idle_secs >= 180 { 12 } else { 6 };
            discipline_score = if idle_secs >= 180 { 54 } else { 70 };
            badges.push("Застой золота".to_string());
            format!(
                "Держал 1100+ з. без покупки: {}с — быстрее заказывай предметы",
                idle_secs
            )
        } else {
            score += 5;
            discipline_score = 92;
            badges.push("Железный байбэк".to_string());
            "Отличная дисциплина золота и выкупа в драках".to_string()
        };

        let grade = if score >= 88 {
            "S"
        } else if score >= 74 {
            "A"
        } else if score >= 58 {
            "B"
        } else {
            "C"
        };

        let match_won = match (
            self.player_is_radiant,
            self.win_team.trim().to_ascii_lowercase().as_str(),
        ) {
            (Some(true), w) if w == "radiant" || w == "good_guys" => Some(true),
            (Some(false), w) if w == "dire" || w == "bad_guys" => Some(true),
            (Some(_), w) if !w.is_empty() && w != "none" => Some(false),
            _ => None,
        };

        let sub_scores = [
            ("Фарм", farm_score.clamp(25, 99) as u8),
            ("Драки", fight_score.clamp(25, 99) as u8),
            ("Тайминги", timing_score.clamp(25, 99) as u8),
            ("Дисциплина", discipline_score.clamp(25, 99) as u8),
        ];

        let min_pillar = sub_scores.iter().min_by_key(|(_, v)| *v).map(|(k, _)| *k);
        let next_game_focus = match min_pillar {
            Some("Фарм") if !self.role.is_support() => {
                "Цель на след. матч: не пропускай первые пачки до 10:00 и подфармливай лес между волнами.".to_string()
            }
            Some("Драки") => {
                "Цель на след. матч: играй вторым темпом вокруг вижена и не отдавай лишние смерти.".to_string()
            }
            Some("Тайминги") => {
                "Цель на след. матч: держи квикбай под ключевой слот и реализуй его сразу после доставки.".to_string()
            }
            _ if self.deaths_no_buyback_late > 0 => {
                "Цель на след. матч: после 25:00 оставляй золотой резерв под Стража выкупа.".to_string()
            }
            _ => {
                "Цель на след. матч: закрепляй темп — выходи в смок сразу после доставки ключевого предмета.".to_string()
            }
        };

        let compact_takeaway = format!("{line1} · {line3}");
        let overlay_title = format!(
            "Разбор {} · Оценка {grade} · КДА {}/{}/{} · {} GPM\n{compact_takeaway}",
            self.hero_name, self.kills, self.deaths, self.assists, self.gpm
        );
        let voice_line = match grade {
            "S" => "Матч завершён, отличная оценка Эс! Полная карточка разбора на экране.".to_string(),
            "A" => "Матч завершён, хорошая оценка А. Карточка разбора на экране.".to_string(),
            "B" => "Матч завершён, оценка Бэ. Посмотри точки роста на карточке матча.".to_string(),
            _ => "Матч завершён, оценка Цэ. Разбор за пять секунд открыт на экране.".to_string(),
        };

        PostGameSummary {
            hero_key: self.hero_key.clone(),
            hero_name: self.hero_name.clone(),
            role: self.role,
            match_won,
            grade,
            score_total: score.clamp(25, 99) as u8,
            duration_secs: self.peak_clock,
            kills: self.kills,
            deaths: self.deaths,
            assists: self.assists,
            gpm: self.gpm,
            xpm: self.xpm,
            cs: self.cs,
            denies: self.denies,
            cs_at_10m: self.cs_at_10m,
            cs_at_20m: self.cs_at_20m,
            cs_10m_target: target_10,
            first_major_item: self.first_major_item.clone(),
            unspent_gold_secs: idle_secs,
            deaths_no_buyback_late: self.deaths_no_buyback_late,
            sub_scores,
            badges,
            takeaways: [line1, line2, line3],
            next_game_focus,
            overlay_title,
            voice_line,
        }
    }
}

/// Builds a rich preview Post-Game Card for desktop testing before playing a full match.
pub fn build_sample_post_game_summary(role: Role, hero_key: &str) -> PostGameSummary {
    let norm = crate::meta::normalize_hero_key(if hero_key.is_empty() {
        "juggernaut"
    } else {
        hero_key
    });
    let name = format_hero_name(&norm);
    PostGameSummary {
        hero_key: norm,
        hero_name: name.clone(),
        role,
        match_won: Some(true),
        grade: "S",
        score_total: 91,
        duration_secs: 2145,
        kills: 11,
        deaths: 2,
        assists: 14,
        gpm: 675,
        xpm: 740,
        cs: 268,
        denies: 16,
        cs_at_10m: Some(74),
        cs_at_20m: Some(178),
        cs_10m_target: role.cs_target_at_10m(),
        first_major_item: Some(("Battle Fury".to_string(), 820, 900)),
        unspent_gold_secs: 18,
        deaths_no_buyback_late: 0,
        sub_scores: [("Фарм", 94), ("Драки", 92), ("Тайминги", 90), ("Дисциплина", 92)],
        badges: vec![
            "Топ ластхит 10:00".to_string(),
            "Снайпер тайминга".to_string(),
            "Железный байбэк".to_string(),
        ],
        takeaways: [
            format!("10:00 крипы: 74 (цель {}) · 675 GPM", role.cs_target_at_10m()),
            "Battle Fury на 13:40 — быстрее плана на 1 м".to_string(),
            "Отличная дисциплина золота и выкупа в драках".to_string(),
        ],
        next_game_focus: format!(
            "{name}: закрепляй темп — выходи под Рошана сразу после сборки ключевого слота."
        ),
        overlay_title: format!("Разбор {name} · Оценка S · КДА 11/2/14 · 675 GPM"),
        voice_line: "Тестовая карточка разбора матча открыта.".to_string(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct NotificationDispatch {
    last_match_id: String,
    fired_cycles: HashMap<String, i32>,
    low_hp_warned: bool,
    press_bkb_warned: bool,
    low_mana_warned: bool,
    last_low_mana_clock: i32,
    prev_hero_alive: Option<bool>,
    was_in_fountain: bool,
    fountain_no_tp_prompted: bool,
    last_fountain_tp_clock: i32,
    last_pull_clock: i32,
    had_ready_buyback: bool,
    last_buyback_guard_clock: i32,
}

impl NotificationDispatch {
    pub fn reset(&mut self) {
        self.fired_cycles.clear();
        self.low_hp_warned = false;
        self.press_bkb_warned = false;
        self.low_mana_warned = false;
        self.last_low_mana_clock = 0;
        self.prev_hero_alive = None;
        self.was_in_fountain = false;
        self.fountain_no_tp_prompted = false;
        self.last_fountain_tp_clock = 0;
        self.last_pull_clock = 0;
        self.had_ready_buyback = false;
        self.last_buyback_guard_clock = 0;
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
            } else if (250..2100).contains(&clock) && policy.power_runes {
                let next_power = next_event_timestamp(clock, 360, 120);
                let left = next_power - clock;
                if next_power < 2100
                    && (14..=22).contains(&left)
                    && self.try_fire("power_soon", next_power)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Rune,
                        title: format!("Руна усиления через {}", format_seconds_ru(left)),
                        detail: "Подготовь вижн на миду и толкни линию под речную руну.".to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                } else if (360..2100).contains(&clock)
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

        // 5. Roshan & Aegis milestones (8:00–11:00 modern respawn window)
        if prefs.roshan {
            if let Some(killed_at) = roshan.killed_at_clock {
                let elapsed = clock - killed_at;
                if (268..=275).contains(&elapsed)
                    && !roshan.aegis_consumed
                    && self.try_fire("aegis_30s", killed_at)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Аегис закончится через 30 секунд!".to_string(),
                        detail: "Не затягивай заход под вражеский ХГ — скоро нет второй жизни."
                            .to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(6),
                    });
                } else if (480..=485).contains(&elapsed)
                    && self.try_fire("roshan_window_open", killed_at)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Окно Рошана открыто (8–11 мин)".to_string(),
                        detail: "Рошан может возродиться в любой момент — обновите вижн и соберитесь к логову."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(6),
                    });
                } else if (660..=665).contains(&elapsed)
                    && self.try_fire("roshan_guaranteed", killed_at)
                {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Roshan,
                        title: "Рошан гарантированно возродился (11 мин)!".to_string(),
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

        // 5b. Nightfall vision warning & early Siege/Catapult push windows (5:00 & 10:00)
        if prefs.hero_alerts && state.phase() == MatchPhase::InProgress {
            if state.map.daytime && (250..1800).contains(&clock) {
                let next_night = next_event_timestamp(clock, 300, 600);
                let left = next_night - clock;
                if (12..=18).contains(&left) && self.try_fire("nightfall", next_night) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!("Через {} наступит ночь — держи обзор глубже", format_seconds_ru(left)),
                        detail: "Ночью радиус обзора падает, а враги быстрее смещаются по линиям."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Info,
                        duration: Duration::from_secs(5),
                    });
                }
            }
            if !role.is_support() && matches!(clock, 282..=287 | 582..=587) {
                let wave_t = if clock < 400 { 300 } else { 600 };
                if self.try_fire("catapult_wave", wave_t) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: "Скоро катапульта — можно давить вышку!".to_string(),
                        detail: "Осадный крип выходит каждые 5 минут — используй волну для сноса T1."
                            .to_string(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Info,
                        duration: Duration::from_secs(5),
                    });
                }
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

            // Holistic mana check across full leveled ability/item combo (plus Q-orb carries)
            if state.phase() == MatchPhase::InProgress {
                if !state.hero.alive || state.hero.mana_percent >= 64 {
                    self.low_mana_warned = false;
                }
                if state.hero.alive && state.hero.max_mana > 0 && clock >= 45 {
                    if let Some(ms) = evaluate_hero_mana_status(state, role) {
                        let out_of_combo = ms.mana_deficit > 0 && state.hero.mana_percent <= 46;
                        let few_q = ms.q_casts_left.map(|c| c <= 5).unwrap_or(false)
                            && state.hero.mana_percent <= 48;
                        let critical_low = if matches!(role, Role::Carry | Role::Mid) {
                            ms.mana_hungry
                                && !ms.has_regen_item
                                && (out_of_combo || few_q || state.hero.mana_percent <= 32)
                        } else {
                            !ms.has_regen_item && ms.mana_deficit > 0 && state.hero.mana_percent <= 24 && clock >= 150
                        };
                        if critical_low
                            && !self.low_mana_warned
                            && (self.last_low_mana_clock == 0
                                || clock - self.last_low_mana_clock >= 90)
                        {
                            self.low_mana_warned = true;
                            self.last_low_mana_clock = clock;
                            let norm_key = normalize_hero_key(&state.hero.name);
                            let msg = if norm_key == "viper" {
                                match (ms.mana_deficit > 0, ms.q_casts_left) {
                                    (_, Some(0)) => "Мана на нуле! Вайпер без скиллов и Q — срочно докупи мана-реген!".to_string(),
                                    (true, Some(c)) => format!(
                                        "Не хватает {} маны на прокаст (Q: {c} {}) — докупи мана-реген!",
                                        ms.mana_deficit,
                                        plural_shot_ru(c)
                                    ),
                                    (_, Some(c)) => format!(
                                        "Мало маны! Вайпер, на Q осталось {c} {} — докупи мана-реген!",
                                        plural_shot_ru(c)
                                    ),
                                    _ => "Мана заканчивается — Вайпер, докупи мана-реген!".to_string(),
                                }
                            } else if ms.mana_deficit > 0 {
                                format!(
                                    "Не хватает {} маны на полный прокаст (нужно {}) — докупи мана-реген!",
                                    ms.mana_deficit, ms.full_combo_cost
                                )
                            } else if let Some(c) = ms.combos_left.filter(|&c| c <= 1) {
                                format!(
                                    "Маны ровно на {c} полный прокаст — возьми Кларити/Манго под драку!"
                                )
                            } else {
                                "Мана заканчивается — докупи Кларити или мана-реген под следующий бой!".to_string()
                            };
                            alerts.push(OutgoingAlert {
                                category: AlertCategory::Hero,
                                title: msg,
                                detail: format!(
                                    "Мана {} / {} ({}%), стоимость прокаста ≈ {} маны.",
                                    state.hero.mana,
                                    state.hero.max_mana,
                                    state.hero.mana_percent,
                                    ms.full_combo_cost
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
            let in_fountain = state.phase() == MatchPhase::InProgress
                && is_hero_in_own_fountain(state);
            let just_respawned = self.prev_hero_alive == Some(false) && state.hero.alive;
            if !state.hero.alive || just_respawned || (!in_fountain && self.was_in_fountain) {
                self.fountain_no_tp_prompted = false;
            }
            self.was_in_fountain = in_fountain;
            self.prev_hero_alive = Some(state.hero.alive);

            if in_fountain && clock >= 120 {
                if has_tp {
                    self.fountain_no_tp_prompted = true;
                } else if !self.fountain_no_tp_prompted
                    && (self.last_fountain_tp_clock == 0 || clock - self.last_fountain_tp_clock >= 45)
                {
                    self.fountain_no_tp_prompted = true;
                    self.last_fountain_tp_clock = clock;
                    // Suppress redundant field TP alert during the same window.
                    self.fired_cycles.insert("no_tp".to_string(), clock / 150);
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: "Ты на базе без свитка ТП — купи перед выходом!".to_string(),
                        detail: if clock >= 600 {
                            "Мидгейм — без Town Portal Scroll не успеешь в драку или на защиту вышки."
                        } else {
                            "Купи Town Portal Scroll на фонтане, пока не ушёл с базы."
                        }
                        .to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(6),
                    });
                }
            } else if state.hero.alive
                && !in_fountain
                && clock >= 240
                && !has_tp
                && self.try_fire("no_tp", clock / 150)
            {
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

            // Buyback Guard: protect late-game buyback threshold from impulsive spending
            let bb = evaluate_buyback(state);
            if state.phase() == MatchPhase::InProgress && state.hero.alive && bb.cost > 0 {
                let guard_cd_ok = self.last_buyback_guard_clock == 0
                    || clock - self.last_buyback_guard_clock >= 120;
                if self.had_ready_buyback
                    && !bb.ready
                    && bb.cooldown == 0
                    && clock >= 1200
                    && bb.gold_needed > 0
                    && bb.gold_needed <= 550
                    && guard_cd_ok
                {
                    self.last_buyback_guard_clock = clock;
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!(
                            "Страж выкупа: ты спустил байбэк (-{} з.)!",
                            bb.gold_needed
                        ),
                        detail: format!(
                            "Цена выкупа {} з. — добери золото и не покупай компоненты перед дракой.",
                            bb.cost
                        ),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(6),
                    });
                } else if bb.risk_spending && clock >= 1320 && guard_cd_ok {
                    self.last_buyback_guard_clock = clock;
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!(
                            "Страж выкупа: запас всего {} з.",
                            bb.reserve_after_buyback
                        ),
                        detail: format!(
                            "Не трать на мелкие слоты — любая покупка закроет выкуп ({} з.).",
                            bb.cost
                        ),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(6),
                    });
                } else if bb.almost_ready && clock >= 1500 && guard_cd_ok {
                    self.last_buyback_guard_clock = clock;
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!("До выкупа не хватает {} з.", bb.gold_needed),
                        detail: format!(
                            "Страж выкупа: не скупай компоненты, нужно {} з. перед заходом на ХГ/Рошана.",
                            bb.cost
                        ),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Timing,
                        duration: Duration::from_secs(5),
                    });
                }
            }
            self.had_ready_buyback = bb.ready && bb.cooldown == 0 && state.hero.alive;
        }

        alerts
    }

    /// Evaluates one-shot matchup/itemization alerts driven by detected 5v5 enemies:
    /// neutral tier upgrades + enchantments and first midgame 3-second teamfight focus callout.
    pub fn collect_match_context_alerts(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        enemies: &[String],
        focus: Option<&crate::coach::build::FocusPriorityAdvice>,
        prefs: &AlertPrefs,
    ) -> Vec<OutgoingAlert> {
        let mut out = Vec::new();
        if !prefs.hero_alerts || state.phase() != MatchPhase::InProgress {
            return out;
        }
        let clock = state.map.clock_time;
        if clock < 0 || state.hero.name.is_empty() {
            return out;
        }

        let neutral = evaluate_neutral_advisor(state, role, enemies);
        if neutral.tier >= 2 && neutral.upgrade_due && clock >= 905 {
            if self.try_fire("neutral_tier_up", neutral.tier as i32) {
                let top_art = neutral
                    .top_artifacts
                    .first()
                    .copied()
                    .unwrap_or("нейтралку");
                out.push(OutgoingAlert {
                    category: AlertCategory::Hero,
                    title: format!(
                        "Открыт тир {} нейтралок: бери {top_art} + {}",
                        neutral.tier, neutral.enchant_label
                    ),
                    detail: format!("{} — {}.", neutral.archetype, neutral.enchant_reason),
                    severity: TipSeverity::Timing,
                    tone: CueTone::Info,
                    duration: Duration::from_secs(6),
                });
            }
        }

        if let Some(fp) = focus {
            if clock >= 600 && !fp.primary.is_empty() && enemies.len() >= 3 {
                if self.try_fire("midgame_focus_callout", 1) {
                    let target = &fp.primary[0];
                    let avoid_sfx = fp
                        .avoid
                        .first()
                        .map(|a| format!(" (не лезь в {})", a.hero_name))
                        .unwrap_or_default();
                    out.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: format!(
                            "Фокус в драке №1: {} — {}{avoid_sfx}",
                            target.hero_name, target.reason
                        ),
                        detail: fp.summary.clone(),
                        severity: TipSeverity::Timing,
                        tone: CueTone::Info,
                        duration: Duration::from_secs(6),
                    });
                }
            }
        }

        out
    }

    /// Evaluates vision-driven & lane-equilibrium tactical alerts:
    /// 1) Mid warning at 5:00-6:00 when enemy support is MIA > 30s
    /// 2) Enemy support spotted inside our Triangle or Main Jungle (possible ward)
    /// 3) Support smoke-gank callout when 3+ enemies show on one lane and an enemy core is exposed
    /// 4) Support pull timings (:15 and :45) when lane equilibrium is pushed away from our tower
    pub fn collect_tactical_vision_alerts(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        prefs: &AlertPrefs,
        tracked_enemies: &[TrackedEnemySnapshot],
        cluster_uvs: &[(Option<String>, f32, f32)],
    ) -> Vec<OutgoingAlert> {
        let mut alerts = Vec::new();
        if state.phase() != MatchPhase::InProgress
            || !state.hero.alive
            || state.hero.name.is_empty()
        {
            return alerts;
        }
        let clock = state.map.clock_time;

        // 4. Support Lane Pull Timings (:17 & :47) right as lane creeps pass T2->T1 (after 1:45, never collides with :53 stacks)
        if prefs.stacks && role.is_support() && (105..=660).contains(&clock) {
            let sec = clock % 60;
            let pull_window = if (13..=16).contains(&sec) {
                Some(":17")
            } else if (43..=46).contains(&sec) {
                Some(":47")
            } else {
                None
            };
            if let Some(window) = pull_window {
                let enough_gap =
                    self.last_pull_clock == 0 || clock - self.last_pull_clock >= 75;
                if enough_gap {
                    if let Some((camp_name, detail)) =
                        evaluate_support_pull_equilibrium(state, role, tracked_enemies)
                    {
                        if self.try_fire("lane_pull", clock / 30) {
                            self.last_pull_clock = clock;
                            if window == ":47" {
                                // Do not stack a competing :53 stack alert on the same wave when a pull is needed
                                self.fired_cycles.insert("stack_window".to_string(), clock / 60);
                            }
                            alerts.push(OutgoingAlert {
                                category: AlertCategory::Stack,
                                title: format!("Отвод на {window} — тяни {camp_name}"),
                                detail: detail.to_string(),
                                severity: TipSeverity::Timing,
                                tone: CueTone::Timing,
                                duration: Duration::from_secs(5),
                            });
                        }
                    }
                }
            }
        }

        if !prefs.hero_alerts {
            return alerts;
        }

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
        // Strictly active before 35:00 (`clock < 2100`), when macro warding stops being early/mid sneaky scouting.
        if (75..2100).contains(&clock) {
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
        // 3b. Late-midgame 4+ enemy MIA smoke danger alert (clock >= 12:00)
        if role.is_support() || clock >= 720 {
            let dead_count = tracked_enemies.iter().filter(|e| !e.hero_key.starts_with("__mm_") && e.is_dead).count();
            let mia_12s: Vec<&TrackedEnemySnapshot> = tracked_enemies
                .iter()
                .filter(|e| !e.hero_key.starts_with("__mm_") && !e.is_dead && !e.is_visible && e.missing_secs >= 12)
                .collect();
            let named_total = tracked_enemies.iter().filter(|e| !e.hero_key.starts_with("__mm_")).count();
            if named_total >= 5 && dead_count == 0 && mia_12s.len() >= 4 && !is_hero_in_own_fountain(state) {
                if self.try_fire("all_mia_smoke", clock / 90) {
                    alerts.push(OutgoingAlert {
                        category: AlertCategory::Hero,
                        title: "Осторожно: враги пропали с карты — возможен смок-ганг!".to_string(),
                        detail: "Четверо или пятеро врагов не видны на линиях — отступи от одиночного фарма.".to_string(),
                        severity: TipSeverity::Warning,
                        tone: CueTone::Warning,
                        duration: Duration::from_secs(6),
                    });
                }
            }
        }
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

fn state_team_is_radiant(state: &NormalizedGameState) -> bool {
    if state.player.team_name.eq_ignore_ascii_case("radiant") {
        true
    } else if state.player.team_name.eq_ignore_ascii_case("dire") {
        false
    } else {
        state.hero.xpos <= 0 || state.hero.ypos <= 0
    }
}

fn is_hero_in_own_fountain(state: &NormalizedGameState) -> bool {
    if !state.hero.alive || (state.hero.xpos == 0 && state.hero.ypos == 0) {
        return false;
    }
    let radiant = if state.player.team_name.eq_ignore_ascii_case("radiant") {
        true
    } else if state.player.team_name.eq_ignore_ascii_case("dire") {
        false
    } else if state.hero.xpos <= -5500 && state.hero.ypos <= -5500 {
        return true;
    } else if state.hero.xpos >= 5500 && state.hero.ypos >= 5500 {
        return true;
    } else {
        return false;
    };
    if radiant {
        state.hero.xpos <= -5500 && state.hero.ypos <= -5500
    } else {
        state.hero.xpos >= 5500 && state.hero.ypos >= 5500
    }
}

/// Evaluates whether a support's lane is pushed enough to justify pulling at :15 or :45.
/// All coordinates are normalized into the Radiant frame `(lu, lv)` via `mirror(u, v) = (1-u, 1-v)` for Dire.
fn evaluate_support_pull_equilibrium(
    state: &NormalizedGameState,
    role: Role,
    tracked_enemies: &[TrackedEnemySnapshot],
) -> Option<(&'static str, &'static str)> {
    if state.hero.xpos == 0 && state.hero.ypos == 0 {
        return None;
    }
    let radiant = state_team_is_radiant(state);
    let (pu, pv) = crate::vision::world_to_minimap_uv(state.hero.xpos, state.hero.ypos);
    let norm = |u: f32, v: f32| if radiant { (u, v) } else { (1.0 - u, 1.0 - v) };
    let (plu, plv) = norm(pu, pv);
    if plu <= 0.18 && plv >= 0.82 {
        // Still on own fountain
        return None;
    }

    let lane_enemies: Vec<(f32, f32)> = tracked_enemies
        .iter()
        .filter(|e| e.is_visible && !e.is_dead)
        .map(|e| norm(e.u, e.v))
        .collect();

    match role {
        Role::Support5 => {
            // Safe lane / bottom-right in Radiant-normalized coords
            if !(plu >= 0.56 && plv >= 0.44) {
                return None;
            }
            let safe_enemies: Vec<(f32, f32)> = lane_enemies
                .into_iter()
                .filter(|&(elu, elv)| elu >= 0.60 && elv >= 0.40)
                .collect();
            if safe_enemies
                .iter()
                .any(|&(elu, elv)| elu >= 0.62 && elv >= 0.78)
            {
                // Enemies pushing into our Safe T1 -> never abandon core to pull
                return None;
            }
            let pushed_forward = safe_enemies
                .iter()
                .any(|&(elu, elv)| elu >= 0.68 && elv <= 0.74);
            let player_pushed_deep = safe_enemies.is_empty() && plu >= 0.79 && plv <= 0.72;
            if pushed_forward || player_pushed_deep {
                Some((
                    "малый кемп",
                    "Волна подходит к вышке, линия запушена — тяни малый кемп на :17 / :47.",
                ))
            } else {
                None
            }
        }
        Role::Support4 => {
            // Offlane / top-left in Radiant-normalized coords
            if !(plu <= 0.46 && plv <= 0.48) {
                return None;
            }
            let off_enemies: Vec<(f32, f32)> = lane_enemies
                .into_iter()
                .filter(|&(elu, elv)| elu <= 0.48 && elv <= 0.50)
                .collect();
            if off_enemies
                .iter()
                .any(|&(elu, elv)| elu <= 0.25 && elv >= 0.30)
            {
                // Wave already under our Offlane T1
                return None;
            }
            let pushed_forward = off_enemies
                .iter()
                .any(|&(elu, elv)| elu >= 0.12 && elv <= 0.24);
            let player_pushed_deep = off_enemies.is_empty() && plv <= 0.22 && plu >= 0.22;
            if pushed_forward || player_pushed_deep {
                Some((
                    "большой кемп",
                    "Линия далеко у вражеской вышки — отведи большой кемп на :17 / :47.",
                ))
            } else {
                None
            }
        }
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct HeroManaStatus {
    pub q_casts_left: Option<i32>,
    pub full_combo_cost: i32,
    pub combos_left: Option<i32>,
    pub mana_deficit: i32,
    pub hud_badge: String,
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
        "invoker" => 90,
        "juggernaut" => [110, 110, 110, 110][idx],
        "sven" => [110, 115, 120, 125][idx],
        "axe" => [125, 125, 125, 125][idx],
        "earthshaker" => [120, 130, 140, 150][idx],
        "sand_king" => [110, 120, 130, 140][idx],
        _ => 80 + idx as i32 * 10,
    }
}

fn spell_mana_cost(hero_key: &str, ab: &crate::gsi::types::GsiAbility) -> i32 {
    if ab.passive || ab.level <= 0 || ab.name.starts_with("special_bonus_") {
        return 0;
    }
    let idx = (ab.level.clamp(1, 4) - 1) as usize;
    let uidx = (ab.level.clamp(1, 3) - 1) as usize;
    match (hero_key, ab.slot_index) {
        (_, 0) => q_ability_mana_cost(hero_key, ab.level),
        ("ember_spirit", 1) => 65,
        ("ember_spirit", 2) => [80, 90, 100, 110][idx],
        ("ember_spirit", _) if ab.ultimate => 150,
        ("storm_spirit", 1) => [60, 70, 80, 90][idx],
        ("storm_spirit", _) if ab.ultimate => 120,
        ("void_spirit", 1) => [105, 115, 125, 135][idx],
        ("void_spirit", 2) => [100, 110, 120, 130][idx],
        ("void_spirit", _) if ab.ultimate => 100,
        ("viper", 1) => [60, 70, 80, 90][idx],
        ("viper", _) if ab.ultimate => [100, 150, 200][uidx],
        ("puck", 1) => [100, 110, 120, 130][idx],
        ("puck", 2) => 0,
        ("puck", _) if ab.ultimate => [100, 150, 200][uidx],
        ("lina", 1) => [100, 105, 110, 115][idx],
        ("lina", _) if ab.ultimate => [250, 400, 550][uidx],
        ("zuus", 1) => [120, 125, 130, 135][idx],
        ("zuus", 2) => [70, 80, 90, 100][idx],
        ("zuus", _) if ab.ultimate => [300, 400, 500][uidx],
        ("queenofpain", 1) => 65,
        ("queenofpain", 2) => [85, 100, 115, 130][idx],
        ("queenofpain", _) if ab.ultimate => [250, 400, 550][uidx],
        ("dazzle", 1) => [90, 100, 110, 120][idx],
        ("dazzle", 2) => [80, 95, 110, 125][idx],
        ("dazzle", _) if ab.ultimate => [100, 125, 150][uidx],
        ("lion", 1) => [125, 150, 175, 200][idx],
        ("lion", _) if ab.ultimate => [600, 625, 650][uidx],
        ("juggernaut", 2) => [110, 120, 130, 140][idx],
        ("juggernaut", _) if ab.ultimate => [200, 275, 350][uidx],
        ("sven", 2) => 25,
        ("sven", _) if ab.ultimate => [100, 150, 200][uidx],
        ("axe", 1) => 65,
        ("axe", _) if ab.ultimate => [60, 90, 120][uidx],
        ("sand_king", 1) => 70,
        ("sand_king", _) if ab.ultimate => 175,
        ("earthshaker", 1) => 70,
        ("earthshaker", _) if ab.ultimate => [145, 205, 265][uidx],
        _ => {
            if ab.ultimate {
                [125, 175, 225][uidx]
            } else {
                75 + idx as i32 * 10
            }
        }
    }
}

fn active_item_mana_cost(item_name: &str) -> i32 {
    let clean = item_name.strip_prefix("item_").unwrap_or(item_name);
    if clean.contains("sheepstick") {
        250
    } else if clean.contains("refresher") {
        350
    } else if clean.contains("gleipnir") {
        200
    } else if clean.contains("cyclone") || clean.contains("wind_waker") || clean.contains("lotus_orb") {
        175
    } else if clean.contains("dagon") {
        140
    } else if clean.contains("manta") {
        125
    } else if clean.contains("force_staff") || clean.contains("ethereal_blade") {
        100
    } else if clean.contains("shivas_guard") || clean.contains("orchid") || clean.contains("bloodthorn") {
        75
    } else if clean.contains("black_king_bar") {
        50
    } else {
        0
    }
}

/// Evaluates holistic mana status across all leveled spells + active items,
/// as well as Q-orb charges when relevant.
pub fn evaluate_hero_mana_status(state: &NormalizedGameState, role: Role) -> Option<HeroManaStatus> {
    if state.hero.name.is_empty() || state.hero.max_mana <= 0 {
        return None;
    }
    let hero_key = normalize_hero_key(&state.hero.name);
    let q_lvl = state
        .abilities
        .iter()
        .find(|a| a.slot_index == 0)
        .map(|a| a.level)
        .unwrap_or(if state.hero.level > 0 { 1 } else { 0 });
    let is_q_orb = matches!(
        hero_key.as_str(),
        "viper" | "drow_ranger" | "silencer" | "clinkz" | "obsidian_destroyer"
    );
    let q_cost = if is_q_orb {
        q_ability_mana_cost(&hero_key, q_lvl)
    } else {
        0
    };
    let q_casts_left = (q_cost > 0).then(|| (state.hero.mana.max(0)) / q_cost);

    let mut full_combo_cost = 0_i32;
    for ab in &state.abilities {
        full_combo_cost += spell_mana_cost(&hero_key, ab);
    }
    if full_combo_cost == 0 && state.hero.level > 0 {
        full_combo_cost = 150 + state.hero.level.clamp(1, 18) * 18;
    }
    for (_, it) in &state.main_items {
        full_combo_cost += active_item_mana_cost(&it.name);
    }

    let mana = state.hero.mana.max(0);
    let combos_left = (full_combo_cost > 0).then(|| mana / full_combo_cost);
    let mana_deficit = (full_combo_cost - mana).max(0);

    let hud_badge = if full_combo_cost > 0 {
        if mana_deficit > 0 {
            format!("Мана -{mana_deficit}")
        } else if let Some(c) = combos_left {
            if is_q_orb {
                if let Some(q) = q_casts_left {
                    format!("Прокаст ×{c} · Q×{q}")
                } else {
                    format!("Прокаст ×{c}")
                }
            } else {
                format!("Прокаст ×{c}")
            }
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let mana_hungry = matches!(role, Role::Carry | Role::Mid)
        && (full_combo_cost >= 220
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
            ));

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
        full_combo_cost,
        combos_left,
        mana_deficit,
        hud_badge,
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
    pub cost: i32,
    pub current_gold: i32,
    pub reliable_gold: i32,
    pub reserve_after_buyback: i32,
    pub guard_active: bool,
    pub risk_spending: bool,
    pub almost_ready: bool,
    pub label: String,
    pub guard_hint: Option<String>,
}

impl BuybackStatus {
    /// Returns true when purchasing `item_cost` would drop an active late-game buyback below cost.
    pub fn purchase_breaks_buyback(&self, item_cost: i32) -> bool {
        self.guard_active
            && self.ready
            && item_cost > 0
            && (self.current_gold - item_cost) < self.cost
    }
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
    pub aegis_consumed: bool,
    last_gsi_alive: Option<bool>,
    last_event_time: Option<i32>,
    had_aegis_item: bool,
}

impl RoshanTracker {
    pub fn mark_killed(&mut self, clock_time: i32) {
        self.killed_at_clock = Some(clock_time);
        self.kill_count += 1;
        self.auto_detected = false;
        self.aegis_consumed = false;
    }

    pub fn mark_aegis_consumed(&mut self) {
        if self.killed_at_clock.is_some() {
            self.aegis_consumed = true;
        }
    }

    pub fn reset(&mut self) {
        self.killed_at_clock = None;
        self.kill_count = 0;
        self.auto_detected = false;
        self.aegis_consumed = false;
        self.last_gsi_alive = None;
        self.last_event_time = None;
        self.had_aegis_item = false;
    }

    /// Automatically starts/updates Roshan & Aegis countdown using GSI `roshan`,
    /// `map.roshan_state` / `roshan_state_end_seconds`, `events`, and `item_aegis`.
    pub fn sync_from_gsi(&mut self, state: &NormalizedGameState) -> Option<OutgoingAlert> {
        let clock = state.map.clock_time;
        let mut triggered_now = false;

        // 1. GSI `roshan` block (alive transitions to false, or back to true)
        if let Some(ref r) = state.roshan {
            if let Some(alive) = r.alive {
                if !alive && self.last_gsi_alive != Some(false) {
                    self.killed_at_clock = Some(clock);
                    self.kill_count += 1;
                    self.auto_detected = true;
                    self.aegis_consumed = false;
                    triggered_now = true;
                } else if alive
                    && (self.last_gsi_alive == Some(false)
                        || self.killed_at_clock.map(|k| clock - k >= 450).unwrap_or(false))
                {
                    self.killed_at_clock = None;
                    self.aegis_consumed = false;
                }
                self.last_gsi_alive = Some(alive);
            }
        }

        // 2. GSI `map.roshan_state` + `roshan_state_end_seconds` (Dota 2 modern 8:00–11:00 timer)
        if !triggered_now {
            if let Some(ref rs) = state.map.roshan_state {
                let rs_lc = rs.to_ascii_lowercase();
                if rs_lc == "alive" {
                    let past_min_spawn = self
                        .killed_at_clock
                        .map(|k| clock - k >= 450)
                        .unwrap_or(false);
                    if self.auto_detected || past_min_spawn {
                        self.killed_at_clock = None;
                        self.aegis_consumed = false;
                    }
                } else if rs_lc == "respawn_base" {
                    if let Some(end_s) = state.map.roshan_state_end_seconds {
                        let est_kill = clock + end_s - 480;
                        if self.killed_at_clock.is_none() {
                            self.killed_at_clock = Some(est_kill);
                            self.kill_count += 1;
                            self.auto_detected = true;
                            self.aegis_consumed = false;
                            triggered_now = true;
                        } else if self.auto_detected {
                            self.killed_at_clock = Some(est_kill);
                        }
                    } else if self.killed_at_clock.is_none() {
                        self.killed_at_clock = Some(clock);
                        self.kill_count += 1;
                        self.auto_detected = true;
                        self.aegis_consumed = false;
                        triggered_now = true;
                    }
                } else if rs_lc == "respawn_variable" {
                    if let Some(end_s) = state.map.roshan_state_end_seconds {
                        let est_kill = clock + end_s - 660;
                        self.aegis_consumed = true;
                        if self.killed_at_clock.is_none() || self.auto_detected {
                            self.killed_at_clock = Some(est_kill);
                        }
                    }
                } else if rs_lc == "respawning" && self.killed_at_clock.is_none() {
                    self.killed_at_clock = Some(clock);
                    self.kill_count += 1;
                    self.auto_detected = true;
                    self.aegis_consumed = false;
                    triggered_now = true;
                }
            }
        }

        // 3. GSI `events` (`roshan_killed`, `aegis_picked_up`, `aegis_denied` / `aegis_consumed`)
        for ev in &state.events {
            let et = ev.event_type.as_str();
            if (et == "roshan_killed" || et == "aegis_picked_up")
                && self.last_event_time != Some(ev.game_time)
            {
                self.last_event_time = Some(ev.game_time);
                let already_tracked = self
                    .killed_at_clock
                    .map(|k| (clock - k).abs() <= 20)
                    .unwrap_or(false);
                if !already_tracked && !triggered_now {
                    self.killed_at_clock = Some(clock);
                    self.kill_count += 1;
                    self.auto_detected = true;
                    self.aegis_consumed = false;
                    triggered_now = true;
                }
            } else if matches!(et, "aegis_denied" | "aegis_consumed" | "aegis_lost" | "roshan_reclaim") {
                self.aegis_consumed = true;
            }
        }

        // 4. Live match fallback: `item_aegis` appearing OR being lost early in player's own inventory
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
                self.aegis_consumed = false;
                triggered_now = true;
            }
        } else if self.had_aegis_item && !has_aegis {
            // Player held Aegis and lost/reincarnated before 5:00 expiry
            if let Some(k) = self.killed_at_clock {
                if (clock - k) < 292 {
                    self.aegis_consumed = true;
                }
            }
        }
        self.had_aegis_item = has_aegis;

        triggered_now.then(|| OutgoingAlert {
            category: AlertCategory::Roshan,
            title: "Рошан убит · Аегис 5:00".to_string(),
            detail: "Таймер запущен автоматически — Аегис 5 мин, окно Рошана 8–11 мин."
                .to_string(),
            severity: TipSeverity::Timing,
            tone: CueTone::Timing,
            duration: Duration::from_secs(6),
        })
    }

    pub fn status_text(&self, clock_time: i32, gsi_roshan_state: Option<&str>) -> Option<String> {
        if let Some(state_str) = gsi_roshan_state {
            if !state_str.is_empty()
                && !state_str.eq_ignore_ascii_case("alive")
                && self.killed_at_clock.is_none()
            {
                return Some(format!("Рошан: {state_str}"));
            }
        }
        let killed_at = self.killed_at_clock?;
        let elapsed = (clock_time - killed_at).max(0);
        const ROSHAN_MIN: i32 = 480;
        const ROSHAN_MAX: i32 = 660;

        if elapsed < 300 && !self.aegis_consumed {
            Some(format!("Аегис: {}", format_clock(300 - elapsed)))
        } else if elapsed < ROSHAN_MIN {
            Some(format!("Рошан через {}", format_clock(ROSHAN_MIN - elapsed)))
        } else if elapsed <= ROSHAN_MAX {
            Some(format!(
                "Окно Рошана (ещё {})",
                format_clock(ROSHAN_MAX - elapsed)
            ))
        } else {
            Some("Рошан возродился (11+ мин)".to_string())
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
pub struct NeutralAdvisorPlan {
    pub tier: u8,
    pub archetype: &'static str,
    pub top_artifacts: Vec<&'static str>,
    pub enchant_key: &'static str,
    pub enchant_label: &'static str,
    pub enchant_reason: &'static str,
    pub equipped_name: Option<String>,
    pub equipped_tier: Option<u8>,
    pub equipped_enchant: Option<String>,
    pub upgrade_due: bool,
    pub board_title: String,
    pub board_detail: String,
}

fn infer_equipped_neutral_tier(raw_key: &str) -> Option<u8> {
    let clean = raw_key
        .trim()
        .to_ascii_lowercase()
        .strip_prefix("item_")
        .unwrap_or(raw_key)
        .to_string();
    match clean.as_str() {
        "arcane_ring"
        | "lance_of_pursuit"
        | "occult_bracelet"
        | "seeds_of_serenity"
        | "spark_of_courage"
        | "sisters_shroud"
        | "rippers_lash"
        | "dormant_curio"
        | "kobold_cup"
        | "orb_of_destruction"
        | "pig_pole"
        | "safety_bubble"
        | "royal_jelly" => Some(1),
        "brigands_blade"
        | "essence_ring"
        | "gossamer_cape"
        | "grove_bow"
        | "iron_talon"
        | "mana_draught"
        | "pogo_stick"
        | "searing_signet"
        | "tumblers_toy"
        | "vambrace"
        | "dragon_scale"
        | "pupils_gift" => Some(2),
        "craggy_coat"
        | "dandelion_amulet"
        | "defiant_shell"
        | "doubloon"
        | "elven_tunic"
        | "enchanted_quiver"
        | "gale_guard"
        | "nemesis_curse"
        | "paladin_sword"
        | "psychic_headband"
        | "serrated_shiv"
        | "whisper_of_the_dread"
        | "jidi_pollen_bag" => Some(3),
        "ancient_guardian"
        | "avianas_feather"
        | "crippling_crossbow"
        | "dezun_bloodrite"
        | "giants_ring"
        | "havoc_hammer"
        | "magnifying_monocle"
        | "martyrs_plate"
        | "mind_breaker"
        | "ninja_gear"
        | "pyrrhic_cloak"
        | "rattlecage"
        | "stormcrafter"
        | "trickster_cloak" => Some(4),
        "apex" | "arcanists_armor" | "book_of_dead" | "fallen_sky" | "mirror_shield"
        | "pirate_hat" | "seers_stone" | "stygian_desolator" | "unrelenting_eye" => Some(5),
        _ => None,
    }
}

/// Recommends optimal neutral artifact archetype + enchantment ("чары") tailored to hero,
/// role, live resource needs, and enemy team damage/control profile.
pub fn evaluate_neutral_advisor(
    state: &NormalizedGameState,
    role: Role,
    enemies: &[String],
) -> NeutralAdvisorPlan {
    let tier = current_neutral_tier(state.map.clock_time);
    let hero_key = normalize_hero_key(&state.hero.name);
    let style = crate::coach::heroes::find_catalog_hero(&hero_key).map(|h| h.style);

    let mut enemy_magic = 0usize;
    let mut enemy_phys = 0usize;
    let mut enemy_control = 0usize;
    for raw in enemies {
        let ek = normalize_hero_key(raw);
        if matches!(
            ek.as_str(),
            "zuus"
                | "skywrath_mage"
                | "lina"
                | "leshrac"
                | "tinker"
                | "invoker"
                | "venomancer"
                | "necrolyte"
                | "earthshaker"
                | "sand_king"
                | "pugna"
                | "queenofpain"
        ) {
            enemy_magic += 1;
        }
        if matches!(
            ek.as_str(),
            "phantom_assassin"
                | "sven"
                | "drow_ranger"
                | "templar_assassin"
                | "sniper"
                | "slark"
                | "juggernaut"
                | "troll_warlord"
                | "clinkz"
                | "ursa"
                | "chaos_knight"
                | "luna"
        ) {
            enemy_phys += 1;
        }
        if matches!(
            ek.as_str(),
            "lion"
                | "shadow_shaman"
                | "bane"
                | "enigma"
                | "magnus"
                | "tidehunter"
                | "puck"
                | "disruptor"
                | "doom_bringer"
        ) {
            enemy_control += 1;
        }
    }

    let is_cast_range_user = role.is_support()
        || matches!(
            hero_key.as_str(),
            "pudge"
                | "rubick"
                | "lion"
                | "shadow_shaman"
                | "oracle"
                | "dazzle"
                | "bane"
                | "zuus"
                | "skywrath_mage"
                | "invoker"
                | "lina"
                | "puck"
                | "magnus"
                | "enigma"
        );
    let is_caster = matches!(
        style,
        Some(
            crate::coach::heroes::BuildStyle::SupportBackline5
                | crate::coach::heroes::BuildStyle::SupportRoam4
                | crate::coach::heroes::BuildStyle::MidMagicCast
                | crate::coach::heroes::BuildStyle::MidTempoBottle
        )
    ) || role.is_support();
    let is_tank = matches!(
        style,
        Some(
            crate::coach::heroes::BuildStyle::OfflaneInitiator
                | crate::coach::heroes::BuildStyle::OfflaneAuraTank
        )
    ) || role == Role::Offlane;
    let is_ranged_carry = matches!(
        style,
        Some(crate::coach::heroes::BuildStyle::CarryRanged)
    ) || matches!(
        hero_key.as_str(),
        "sniper" | "drow_ranger" | "medusa" | "luna" | "muerta" | "templar_assassin" | "clinkz"
    );

    let (archetype, top_artifacts): (&'static str, Vec<&'static str>) = match tier {
        1 => {
            if is_caster {
                (
                    "Мана-реген / Выживание",
                    vec!["Occult Bracelet", "Kobold Cup", "Sister's Shroud"],
                )
            } else if is_tank {
                (
                    "Выживание / Размен",
                    vec!["Sister's Shroud", "Dormant Curio", "Pig Pole"],
                )
            } else {
                (
                    "Урон / Темп фарма",
                    vec!["Spark of Courage", "Ripper's Lash", "Orb of Destruction"],
                )
            }
        }
        2 => {
            if is_caster {
                (
                    "Мана / Дальность / Сейв",
                    vec!["Mana Draught", "Essence Ring", "Searing Signet"],
                )
            } else if is_ranged_carry {
                (
                    "Атака / Уклонение",
                    vec!["Brigand's Blade", "Gossamer Cape", "Grove Bow"],
                )
            } else if is_tank {
                (
                    "Плотность / Инициация",
                    vec!["Essence Ring", "Tumbler's Toy", "Dragon Scale"],
                )
            } else {
                (
                    "Физ. урон / Мобильность",
                    vec!["Brigand's Blade", "Poor Man's Shield", "Orb of Destruction"],
                )
            }
        }
        3 => {
            if is_caster {
                (
                    "Каст-рейндж / Щит",
                    vec!["Psychic Headband", "Whisper of the Dread", "Gale Guard"],
                )
            } else if is_tank {
                (
                    "Барьер / Ауры",
                    vec!["Gale Guard", "Jidi Pollen Bag", "Defiant Shell"],
                )
            } else {
                (
                    "Пробитие / Крит / Щит",
                    vec!["Serrated Shiv", "Nemesis Curse", "Gale Guard"],
                )
            }
        }
        _ => {
            if is_caster {
                (
                    "Лейт каст-рейндж / Урон",
                    vec!["Magnifying Monocle", "Dezun Bloodrite", "Pyrrhic Cloak"],
                )
            } else if is_tank {
                (
                    "Максимум плотности / Анти-фокус",
                    vec!["Giant's Ring", "Pyrrhic Cloak", "Rattlecage"],
                )
            } else {
                (
                    "Сайленс / ДПС / Эвейд",
                    vec!["Crippling Crossbow", "Mind Breaker", "Giant's Ring"],
                )
            }
        }
    };

    let (enchant_key, enchant_label, enchant_reason) = if enemy_magic >= 2
        && (!matches!(role, Role::Carry) || state.map.clock_time >= 1500)
    {
        (
            "mystical",
            "Mystical (+маг. резист/мана)",
            "режет маг. прокаст врагов",
        )
    } else if is_cast_range_user && tier >= 2 {
        (
            "keen_eyed",
            "Keen-Eyed (+дальность)",
            "даёт безопасную дистанцию под скиллы",
        )
    } else if enemy_phys >= 2 && (is_tank || is_caster || enemy_control == 0) {
        (
            "tough",
            "Tough (+броня/урон)",
            "держит физ. урон вражеского кора",
        )
    } else if is_ranged_carry || (!is_caster && !is_tank) {
        if state.hero.mana_percent <= 45 && tier <= 2 {
            (
                "greedy",
                "Greedy (+GPM/мана)",
                "ускоряет ранний фарм слотов",
            )
        } else if tier >= 3 {
            (
                "vampiric",
                "Vampiric / Alert (+вампиризм/ДПС)",
                "даёт сустейн и скорость атаки в драке",
            )
        } else {
            (
                "alert",
                "Alert (+скорость атаки)",
                "ускоряет добивания и размен",
            )
        }
    } else if tier <= 2 {
        (
            "brawny",
            "Brawny (+HP)",
            "запас здоровья в ранних стычках",
        )
    } else {
        (
            "quickened",
            "Quickened (+КДР/мувспид)",
            "чаще нажимаешь ключевые кнопки",
        )
    };

    let equipped_name = state
        .neutral_item
        .as_ref()
        .map(|n| format_item_name(&n.name));
    let equipped_tier = state
        .neutral_item
        .as_ref()
        .and_then(|n| infer_equipped_neutral_tier(&n.name));
    let equipped_enchant = state.neutral_enhancement.as_ref().map(|e| {
        let clean = e.name.strip_prefix("item_enhancement_").unwrap_or(&e.name);
        format_item_name(clean)
    });

    let upgrade_due = match (&equipped_name, equipped_tier) {
        (None, _) => true,
        (Some(_), Some(eq_t)) => eq_t < tier,
        (Some(_), None) => false,
    };

    let board_title = if upgrade_due && tier >= 2 {
        format!("ОБНОВИ НЕЙТРАЛКУ · ТИР {tier} ({archetype})")
    } else {
        format!("НЕЙТРАЛКА · ТИР {tier} ({archetype})")
    };

    let top_joined = top_artifacts.iter().take(2).copied().collect::<Vec<_>>().join(" / ");
    let board_detail = if let Some(ref eq) = equipped_name {
        let enh_str = equipped_enchant
            .as_deref()
            .map(|e| format!(" (+{e})"))
            .unwrap_or_default();
        if upgrade_due {
            format!("Сейчас: {eq}{enh_str} · Цель Т{tier}: {top_joined} · Чары: {enchant_label}")
        } else {
            format!("Есть: {eq}{enh_str} · Лучшие чары: {enchant_label} ({enchant_reason})")
        }
    } else {
        format!("Бери Т{tier}: {top_joined} · Чары: {enchant_label} ({enchant_reason})")
    };

    NeutralAdvisorPlan {
        tier,
        archetype,
        top_artifacts,
        enchant_key,
        enchant_label,
        enchant_reason,
        equipped_name,
        equipped_tier,
        equipped_enchant,
        upgrade_due,
        board_title,
        board_detail,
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
    let reliable = state.player.gold_reliable;
    let clock = state.map.clock_time;

    if clock < 0 || cost <= 0 {
        return BuybackStatus {
            ready: false,
            gold_needed: 0,
            cooldown: cd,
            cost,
            current_gold: gold,
            reliable_gold: reliable,
            reserve_after_buyback: 0,
            guard_active: false,
            risk_spending: false,
            almost_ready: false,
            label: if clock < 0 {
                "До горна".to_string()
            } else {
                "Нет данных".to_string()
            },
            guard_hint: None,
        };
    }
    if cd > 0 {
        return BuybackStatus {
            ready: false,
            gold_needed: (cost - gold).max(0),
            cooldown: cd,
            cost,
            current_gold: gold,
            reliable_gold: reliable,
            reserve_after_buyback: 0,
            guard_active: false,
            risk_spending: false,
            almost_ready: false,
            label: format!("Выкуп КД {} ({cost}з)", format_clock(cd)),
            guard_hint: None,
        };
    }
    let guard_active = clock >= 1200;
    if gold >= cost {
        let reserve = gold - cost;
        let risk_spending = guard_active && reserve < 260;
        let guard_hint = if risk_spending {
            Some(format!("Страж выкупа: запас {reserve}з"))
        } else if guard_active {
            Some(format!("Выкуп цел (+{reserve}з)"))
        } else {
            None
        };
        BuybackStatus {
            ready: true,
            gold_needed: 0,
            cooldown: 0,
            cost,
            current_gold: gold,
            reliable_gold: reliable,
            reserve_after_buyback: reserve,
            guard_active,
            risk_spending,
            almost_ready: false,
            label: format!("Выкуп · {cost}з"),
            guard_hint,
        }
    } else {
        let needed = cost - gold;
        let almost_ready = guard_active && needed <= 380;
        let guard_hint = if almost_ready {
            Some(format!("До выкупа -{needed}з — не трать!"))
        } else {
            None
        };
        BuybackStatus {
            ready: false,
            gold_needed: needed,
            cooldown: 0,
            cost,
            current_gold: gold,
            reliable_gold: reliable,
            reserve_after_buyback: 0,
            guard_active,
            risk_spending: false,
            almost_ready,
            label: format!("Выкуп {cost}з (+{needed})"),
            guard_hint,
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
    } else if clock < 2100 && policy.power_runes {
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
        if (265..300).contains(&elapsed) && !roshan.aegis_consumed {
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
        && buyback.gold_needed <= 380
    {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: format!("Страж выкупа: не хватает {} з.", buyback.gold_needed),
            detail: "Не трать золото на мелкий компонент — добери сумму на байбэк перед дракой."
                .to_string(),
            severity: TipSeverity::Warning,
        };
    }

    if buyback.risk_spending && clock >= 1320 {
        return CoachTip {
            category: AlertCategory::Hero,
            headline: format!(
                "Страж выкупа: запас всего {} з.",
                buyback.reserve_after_buyback
            ),
            detail: format!(
                "Не покупай лишнее — потеряешь байбэк ({} з.) в ключевой момент.",
                buyback.cost
            ),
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
                    player_team_is_radiant: Some(true),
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
                player_team_is_radiant: Some(true),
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
        // Active Aegis 1200..1500
        assert_eq!(rosh.status_text(1300, None).as_deref(), Some("Аегис: 3:20"));
        // Modern Dota 2 respawn: 8:00..11:00 (480..660s -> 1680..1860)
        assert_eq!(
            rosh.status_text(1550, None).as_deref(),
            Some("Рошан через 2:10")
        );
        assert_eq!(
            rosh.status_text(1700, None).as_deref(),
            Some("Окно Рошана (ещё 2:40)")
        );
        assert_eq!(
            rosh.status_text(1900, None).as_deref(),
            Some("Рошан возродился (11+ мин)")
        );

        // Consuming/dropping Aegis early hides Aegis countdown and switches straight to Roshan timer
        rosh.mark_aegis_consumed();
        assert_eq!(
            rosh.status_text(1300, None).as_deref(),
            Some("Рошан через 6:20")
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

    #[test]
    fn support_pull_timings_respect_lane_equilibrium_and_no_stack_collision() {
        let mut dispatch = NotificationDispatch::default();
        let roshan = RoshanTracker::default();
        let prefs = AlertPrefs::default();

        // Radiant Pos 5 standing near small camp (3400, -5000 -> u ≈ 0.70, v ≈ 0.80)
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "pull_test".to_string(),
                clock_time: 74, // 1:14 (too early in match; lane creeps not settled yet)
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_dazzle".to_string(),
                alive: true,
                xpos: 3400,
                ypos: -5000,
                health: 700,
                max_health: 700,
                health_percent: 100,
                ..Default::default()
            },
            ..Default::default()
        };

        let enemies_pushed_forward = vec![TrackedEnemySnapshot {
            hero_key: "axe".to_string(),
            hero_name: "Axe".to_string(),
            is_visible: true,
            is_dead: false,
            u: 0.84,
            v: 0.62,
            missing_secs: 0,
            last_seen_secs_ago: 0,
        }];

        // 0. Never fire early at 1:14 (clock < 105) or when walking past small camp with no lane info
        let too_early_match = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Support5,
            &prefs,
            &enemies_pushed_forward,
            &[],
        );
        assert!(too_early_match.iter().all(|a| !a.title.contains("Отвод")));

        st.map.clock_time = 186; // 3:06 -> creeps nowhere near Safe T1 yet
        let too_early_wave = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Support5,
            &prefs,
            &enemies_pushed_forward,
            &[],
        );
        assert!(too_early_wave.iter().all(|a| !a.title.contains("Отвод")));

        // 1. Enemies crashing into Radiant bot T1 (lu=0.80, lv=0.86) at 3:14 -> must NOT pull
        st.map.clock_time = 194; // 3:14 (:17 window, sec=14)
        let enemies_diving_our_t1 = vec![TrackedEnemySnapshot {
            hero_key: "axe".to_string(),
            hero_name: "Axe".to_string(),
            is_visible: true,
            is_dead: false,
            u: 0.80,
            v: 0.86,
            missing_secs: 0,
            last_seen_secs_ago: 0,
        }];
        let none_when_diving = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Support5,
            &prefs,
            &enemies_diving_our_t1,
            &[],
        );
        assert!(
            !none_when_diving.iter().any(|a| a.title.contains("Отвод")),
            "Must NOT ask Pos 5 to pull when enemies push our T1: {none_when_diving:?}"
        );

        // 2. Carry must NEVER receive support pull alerts even when lane is pushed
        let carry_alerts = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Carry,
            &prefs,
            &enemies_pushed_forward,
            &[],
        );
        assert!(!carry_alerts.iter().any(|a| a.title.contains("Отвод")));

        // 3. Pushed forward wave + Pos 5 at :14..:16 window (`194s` = 3:14) -> fires "Отвод на :17 — тяни малый кемп"
        let pull_17 = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Support5,
            &prefs,
            &enemies_pushed_forward,
            &[],
        );
        assert!(
            pull_17
                .iter()
                .any(|a| a.title.contains("Отвод на :17") && a.title.contains("малый кемп")),
            "Expected :17 pull callout: {pull_17:?}"
        );

        // 4. At 4:45 (`285s`), no enemies visible so pull does NOT blindly fire -> normal :53 stack fires cleanly
        st.map.clock_time = 285;
        let tactical_no_push =
            dispatch.collect_tactical_vision_alerts(&st, Role::Support5, &prefs, &[], &[]);
        let stack_alerts = dispatch.collect_alerts(&st, Role::Support5, &roshan, &prefs);
        assert!(!tactical_no_push.iter().any(|a| a.title.contains("Отвод")));
        assert!(stack_alerts.iter().any(|a| a.title.contains(":53")));

        // 5. Past 75s spacing in :47 window (`344s` = 5:44) with pushed enemies -> fires :47 pull and suppresses :53 stack on same minute
        st.map.clock_time = 344;
        let pull_47 = dispatch.collect_tactical_vision_alerts(
            &st,
            Role::Support5,
            &prefs,
            &enemies_pushed_forward,
            &[],
        );
        let suppressed_stack = dispatch.collect_alerts(&st, Role::Support5, &roshan, &prefs);
        assert!(
            pull_47.iter().any(|a| a.title.contains("Отвод на :47")),
            "Expected :47 pull callout: {pull_47:?}"
        );
        assert!(!suppressed_stack.iter().any(|a| a.title.contains(":53")));

        // 6. Dire Pos 4 symmetry (`1 - u, 1 - v`): Dire offlane (bot) -> pulls big camp at :17 when pushed toward Radiant T1
        let st_dire = NormalizedGameState {
            map: GsiMap {
                matchid: "pull_dire_p4".to_string(),
                clock_time: 194, // 3:14 (:17 window)
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "dire".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_hoodwink".to_string(),
                alive: true,
                xpos: 4200,
                ypos: -3600, // u ≈ 0.75, v ≈ 0.72 -> Dire-norm (0.25, 0.28)
                health: 700,
                max_health: 700,
                health_percent: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut dispatch_dire = NotificationDispatch::default();
        let dire_enemies_pushed = vec![TrackedEnemySnapshot {
            hero_key: "crystal_maiden".to_string(),
            hero_name: "Crystal Maiden".to_string(),
            is_visible: true,
            is_dead: false,
            u: 0.76,
            v: 0.80, // Dire-norm (0.24, 0.20) <= 0.24 -> pushed toward Radiant safe T1
            missing_secs: 0,
            last_seen_secs_ago: 0,
        }];
        let p4_alerts = dispatch_dire.collect_tactical_vision_alerts(
            &st_dire,
            Role::Support4,
            &prefs,
            &dire_enemies_pushed,
            &[],
        );
        assert!(
            p4_alerts
                .iter()
                .any(|a| a.title.contains("Отвод на :17") && a.title.contains("большой кемп")),
            "Expected Dire Pos 4 big camp pull alert: {p4_alerts:?}"
        );
    }

    #[test]
    fn fountain_no_tp_fires_once_per_visit_and_respawn() {
        let mut dispatch = NotificationDispatch::default();
        let roshan = RoshanTracker::default();
        let prefs = AlertPrefs::default();

        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "tp_test".to_string(),
                clock_time: 650,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_lina".to_string(),
                alive: true,
                xpos: -6900,
                ypos: -6400, // Radiant fountain
                health: 900,
                max_health: 900,
                health_percent: 100,
                ..Default::default()
            },
            ..Default::default()
        };

        // 1. Standing on base without TP -> fires ONCE
        let a1 = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        assert!(
            a1.iter().any(|a| a.title.contains("без свитка ТП")),
            "Expected fountain no-TP alert: {a1:?}"
        );

        // 2. Staying on base 5s later -> MUST NOT spam
        st.map.clock_time = 655;
        let a2 = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        assert!(!a2.iter().any(|a| a.title.contains("без свитка ТП")));

        // 3. Leaves base -> dies -> respawns on fountain 60s later -> fires ONCE again
        st.hero.xpos = -500;
        st.hero.ypos = -500;
        st.map.clock_time = 680;
        let _ = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        st.hero.alive = false;
        st.map.clock_time = 700;
        let _ = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        st.hero.alive = true;
        st.hero.xpos = -6900;
        st.hero.ypos = -6400;
        st.map.clock_time = 720;
        let a3 = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        assert!(
            a3.iter().any(|a| a.title.contains("без свитка ТП")),
            "Expected no-TP alert on respawn without TP: {a3:?}"
        );

        // 4. Buying TP or Travel Boots prevents warning
        st.hero.alive = false;
        st.map.clock_time = 770;
        let _ = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        st.hero.alive = true;
        st.tp_scroll = Some(crate::gsi::types::GsiItem {
            name: "item_tpscroll".to_string(),
            charges: 1,
            ..Default::default()
        });
        st.map.clock_time = 790;
        let a4 = dispatch.collect_alerts(&st, Role::Mid, &roshan, &prefs);
        assert!(!a4.iter().any(|a| a.title.contains("без свитка ТП")));
    }

    #[test]
    fn combat_tracker_and_post_game_tracker_work_end_to_end() {
        let mut ct = CombatTracker::default();
        let t0 = std::time::Instant::now();
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "pg1".to_string(),
                clock_time: 610,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                kills: 8,
                deaths: 2,
                assists: 11,
                lasthits: 68,
                denies: 9,
                gpm: 625,
                gold: 600,
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_juggernaut".to_string(),
                alive: true,
                health: 1000,
                max_health: 1000,
                health_percent: 100,
                buyback_cost: 900,
                ..Default::default()
            },
            ..Default::default()
        };

        assert!(!ct.update(Some(&st), t0));
        st.hero.health = 720;
        st.hero.health_percent = 72;
        assert!(ct.update(Some(&st), t0 + Duration::from_secs(1)));
        assert!(ct.update(Some(&st), t0 + Duration::from_secs(3)));
        assert!(!ct.update(Some(&st), t0 + Duration::from_secs(6)));

        // PostGameTracker collects 10m CS and emits summary once on PostGame
        let mut pgt = PostGameTracker::default();
        assert!(pgt.update(Some(&st), Role::Carry, None, 1.0).is_none());
        st.map.clock_time = 1300;
        let _ = pgt.update(Some(&st), Role::Carry, None, 1.0);
        st.map.game_state = "DOTA_GAMERULES_STATE_POST_GAME".to_string();
        let summary = pgt
            .update(Some(&st), Role::Carry, None, 1.0)
            .expect("PostGame summary should finalize once");
        assert!(summary.overlay_title.contains("Оценка"));
        assert!(summary.overlay_title.contains('\n'));
        assert!(!summary.takeaways[0].is_empty());
        assert!(
            pgt.update(Some(&st), Role::Carry, None, 1.0).is_none(),
            "Must never re-fire summary on repeated PostGame packets"
        );
    }

    #[test]
    fn no_ward_guess_or_power_rune_alerts_after_35_minutes() {
        let rosh = RoshanTracker::default();
        let prefs = AlertPrefs::default();
        let mut disp = NotificationDispatch::default();

        // At 37:58 (clock = 2278 >= 2100), neither Power Rune timer nor "возможно, поставил вард" fires.
        let mut st = NormalizedGameState {
            map: GsiMap {
                clock_time: 2278,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 106,
                name: "npc_dota_hero_ember_spirit".to_string(),
                level: 23,
                alive: true,
                health: 1600,
                max_health: 1600,
                health_percent: 100,
                mana: 700,
                max_mana: 700,
                mana_percent: 100,
                ..Default::default()
            },
            ..Default::default()
        };

        let timers_mid = compute_map_timers_for_role(2278, true, Role::Mid);
        assert!(
            !timers_mid.iter().any(|t| t.label.contains("усиления")),
            "Power runes must disappear from HUD timers after 35:00"
        );

        let a = disp.collect_alerts(&st, Role::Mid, &rosh, &prefs);
        assert!(
            !a.iter().any(|x| x.title.contains("усиления")),
            "Power rune alert must not fire after 35:00"
        );

        let silencer_missing_in_triangle = TrackedEnemySnapshot {
            hero_key: "silencer".to_string(),
            hero_name: "Silencer".to_string(),
            is_visible: false,
            is_dead: false,
            missing_secs: 6,
            last_seen_secs_ago: 6,
            u: 0.28,
            v: 0.72,
        };
        let tact = disp.collect_tactical_vision_alerts(
            &st,
            Role::Mid,
            &prefs,
            &[silencer_missing_in_triangle],
            &[],
        );
        assert!(
            !tact.iter().any(|x| x.title.contains("поставил вард")),
            "Enemy ward guess must stop after 35:00"
        );

        // Before 35:00 (20:00), Power Rune timer is still shown for Mid
        st.map.clock_time = 1190;
        let timers_early = compute_map_timers_for_role(1190, true, Role::Mid);
        assert!(timers_early.iter().any(|t| t.label.contains("усиления")));
    }

    #[test]
    fn roshan_early_aegis_loss_and_alive_reset_work() {
        let mut rosh = RoshanTracker::default();
        rosh.mark_killed(1200);
        assert_eq!(rosh.killed_at_clock, Some(1200));

        // Ally/self picks up Aegis at 1205, then uses/drops it at 1290 (elapsed 90s < 292s -> early loss)
        let mut st = NormalizedGameState {
            map: GsiMap {
                clock_time: 1205,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                roshan_state: Some("respawn_base".to_string()),
                roshan_state_end_seconds: Some(475),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_sven".to_string(),
                alive: true,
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
        let _ = rosh.sync_from_gsi(&st);
        assert!(!rosh.aegis_consumed);

        st.map.clock_time = 1290;
        st.main_items.clear();
        let _ = rosh.sync_from_gsi(&st);
        assert!(rosh.aegis_consumed, "Dropping/popping item_aegis early must mark Aegis consumed");

        // At 1470 (30s before 5m mark), consumed Aegis must NEVER warn "Аегис закончится"
        st.map.clock_time = 1470;
        let a_30s = rosh.sync_from_gsi(&st);
        assert!(
            a_30s.is_none(),
            "Should not warn about Aegis expiry once Aegis was already lost/popped"
        );
        assert!(
            rosh.status_text(1470, st.map.roshan_state.as_deref())
                .is_some_and(|s| s.starts_with("Рошан через")),
            "Status text should immediately switch to Roshan countdown after Aegis is lost"
        );

        // Once roshan_state reports "alive" after respawn window (>=480s), tracker resets cleanly
        st.map.clock_time = 1750;
        st.map.roshan_state = Some("alive".to_string());
        st.map.roshan_state_end_seconds = Some(0);
        let _ = rosh.sync_from_gsi(&st);
        assert!(rosh.killed_at_clock.is_none());
    }

    #[test]
    fn holistic_mana_status_evaluates_full_combo_cost() {
        let mut st = NormalizedGameState {
            map: GsiMap {
                clock_time: 1400,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 106,
                name: "npc_dota_hero_ember_spirit".to_string(),
                level: 14,
                alive: true,
                mana: 140,
                max_mana: 720,
                mana_percent: 19,
                ..Default::default()
            },
            abilities: vec![
                GsiAbility {
                    slot_index: 0,
                    name: "ember_spirit_searing_chains".to_string(),
                    level: 4,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 1,
                    name: "ember_spirit_sleight_of_fist".to_string(),
                    level: 4,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 2,
                    name: "ember_spirit_flame_guard".to_string(),
                    level: 4,
                    ..Default::default()
                },
                GsiAbility {
                    slot_index: 3,
                    name: "ember_spirit_fire_remnant".to_string(),
                    level: 2,
                    ultimate: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let status = evaluate_hero_mana_status(&st, Role::Mid)
            .expect("Ember should have holistic mana status");
        assert!(
            status.full_combo_cost >= 300,
            "Full combo cost should sum Q+W+E+R, got {}",
            status.full_combo_cost
        );
        assert_eq!(status.combos_left, Some(0));
        assert!(status.mana_deficit > 0);
        assert!(
            status.hud_badge.contains("Прокаст") || status.hud_badge.contains("Мана"),
            "Unexpected HUD badge `{}`",
            status.hud_badge
        );

        st.hero.mana = 720;
        st.hero.mana_percent = 100;
        let full = evaluate_hero_mana_status(&st, Role::Mid).expect("Ember full mana status");
        assert!(full.combos_left >= Some(1));
        assert_eq!(full.mana_deficit, 0);
    }

    #[test]
    fn buyback_guard_warns_on_thin_margin_and_accidental_spend() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let rosh = RoshanTracker::default();

        // Late game: buyback cost 1600, current gold 1720 (thin margin 120 < 260)
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "bb_guard_1".to_string(),
                clock_time: 1560,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                gold: 1720,
                gold_reliable: 900,
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_juggernaut".to_string(),
                level: 19,
                alive: true,
                health_percent: 100,
                mana_percent: 90,
                buyback_cost: 1600,
                buyback_cooldown: 0,
                ..Default::default()
            },
            tp_scroll: Some(GsiItem {
                name: "item_tpscroll".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };

        let bb = evaluate_buyback(&st);
        assert!(bb.guard_active && bb.risk_spending);
        assert!(bb.purchase_breaks_buyback(450));
        assert!(!bb.purchase_breaks_buyback(100));

        let a1 = disp.collect_alerts(&st, Role::Carry, &rosh, &prefs);
        assert!(
            a1.iter().any(|a| a.title.contains("Страж выкупа") && a.title.contains("120")),
            "Expected thin reserve Buyback Guard alert, got {:?}",
            a1.iter().map(|a| &a.title).collect::<Vec<_>>()
        );

        // Next fight tick after cooldown: player accidentally spent gold and dropped below buyback
        st.map.clock_time = 1710;
        st.player.gold = 1350;
        let a2 = disp.collect_alerts(&st, Role::Carry, &rosh, &prefs);
        assert!(
            a2.iter().any(|a| a.title.contains("спустил байбэк")),
            "Expected spent-buyback alert, got {:?}",
            a2.iter().map(|a| &a.title).collect::<Vec<_>>()
        );
    }

    #[test]
    fn smart_neutral_advisor_and_match_context_alerts_work() {
        let mut disp = NotificationDispatch::default();
        let prefs = AlertPrefs::default();
        let enemies = vec![
            "zuus".to_string(),
            "skywrath_mage".to_string(),
            "oracle".to_string(),
            "bristleback".to_string(),
        ];

        // At 15:20 (clock 920 -> Tier 2), support Crystal Maiden still wearing Tier 1 Arcane Ring vs heavy magic burst
        let st = NormalizedGameState {
            map: GsiMap {
                matchid: "neut_1".to_string(),
                clock_time: 920,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_crystal_maiden".to_string(),
                level: 10,
                alive: true,
                mana_percent: 60,
                ..Default::default()
            },
            neutral_item: Some(GsiItem {
                name: "item_arcane_ring".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };

        let plan = evaluate_neutral_advisor(&st, Role::Support5, &enemies);
        assert_eq!(plan.tier, 2);
        assert!(plan.upgrade_due, "Stale Tier 1 neutral should trigger Tier 2 upgrade");
        assert_eq!(plan.enchant_key, "mystical");
        assert!(plan.board_title.contains("ОБНОВИ НЕЙТРАЛКУ"));

        let focus =
            build::build_focus_priority_advice_for("crystal_maiden", Role::Support5, &enemies);
        let ctx_alerts =
            disp.collect_match_context_alerts(&st, Role::Support5, &enemies, Some(&focus), &prefs);
        assert!(ctx_alerts.iter().any(|a| a.title.contains("Открыт тир 2 нейтралок")));
        assert!(ctx_alerts.iter().any(|a| a.title.contains("Фокус в драке №1")));

        // Repeat call same tier must NOT spam neutral or midgame focus again
        let repeat =
            disp.collect_match_context_alerts(&st, Role::Support5, &enemies, Some(&focus), &prefs);
        assert!(repeat.is_empty());
    }

    #[test]
    fn post_game_summary_populates_subscores_badges_and_sample() {
        let mut pgt = PostGameTracker::default();
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "pg_rich".to_string(),
                clock_time: 610,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                kills: 10,
                deaths: 1,
                assists: 12,
                lasthits: 76,
                denies: 14,
                gpm: 680,
                xpm: 720,
                gold: 800,
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_juggernaut".to_string(),
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(pgt.update(Some(&st), Role::Carry, None, 1.0).is_none());
        st.map.clock_time = 1500;
        let _ = pgt.update(Some(&st), Role::Carry, None, 1.0);
        st.map.game_state = "DOTA_GAMERULES_STATE_POST_GAME".to_string();
        st.map.win_team = "radiant".to_string();
        let pg = pgt
            .update(Some(&st), Role::Carry, None, 1.0)
            .expect("Rich post game summary expected");
        assert_eq!(pg.match_won, Some(true));
        assert_eq!(pg.xpm, 720);
        assert!(pg.score_total >= 70);
        assert_eq!(pg.sub_scores.len(), 4);
        assert!(!pg.badges.is_empty());
        assert!(!pg.next_game_focus.is_empty());

        let sample = build_sample_post_game_summary(Role::Mid, "ember_spirit");
        assert_eq!(sample.hero_name, "Ember Spirit");
        assert_eq!(sample.grade, "S");
    }
}
