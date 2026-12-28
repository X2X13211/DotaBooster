use super::{AlertCategory, OutgoingAlert, Role, TipSeverity};
use crate::audio::CueTone;
use crate::gsi::types::{MatchPhase, NormalizedGameState};
use crate::vision::TrackedEnemySnapshot;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Strict Mid-only minimap corridor bounds (`u, v` near center Mid & river rune approaches),
/// guaranteeing a Mid player is never shown wards for Top or Bot side lanes.
pub fn is_strict_mid_spot(u: f32, v: f32) -> bool {
    (0.40..=0.60).contains(&u) && (0.40..=0.60).contains(&v) && ((u + v) - 1.0).abs() <= 0.14
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WardKind {
    Observer,
    Sentry,
}

#[derive(Debug, Clone)]
pub struct ActiveWardSpot {
    pub spot_id: String,
    pub kind: WardKind,
    /// Normalized minimap coordinates [0..1] (u: left->right, v: top->bottom).
    pub u: f32,
    pub v: f32,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct WardAdvisor {
    last_match_id: String,
    fired_cycles: HashMap<String, i32>,
    completed_spots: HashSet<String>,
    prev_obs_charges: Option<i32>,
    prev_sen_charges: Option<i32>,
    pub active_spots: Vec<ActiveWardSpot>,
}

impl WardAdvisor {
    pub fn reset(&mut self) {
        self.fired_cycles.clear();
        self.completed_spots.clear();
        self.prev_obs_charges = None;
        self.prev_sen_charges = None;
        self.active_spots.clear();
    }

    fn try_fire(&mut self, key: &str, cycle: i32) -> bool {
        if self.fired_cycles.get(key) == Some(&cycle) {
            return false;
        }
        self.fired_cycles.insert(key.to_string(), cycle);
        true
    }

    /// Evaluates role-specific ward placement timings (Mid = strictly mid-gaming, Supports = team vision),
    /// skips spots already covered by allied wards or unnecessary for enemy draft, checks stash for purchased wards,
    /// and updates active minimap highlights (Yellow = Observer, Blue = Sentry).
    #[cfg(test)]
    pub fn evaluate(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        enabled: bool,
    ) -> Option<OutgoingAlert> {
        self.evaluate_with_context(state, role, enabled, &[])
    }

    #[cfg(test)]
    pub fn evaluate_with_context(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        enabled: bool,
        enemies: &[String],
    ) -> Option<OutgoingAlert> {
        self.evaluate_with_smart_context(state, role, enabled, enemies, &[])
    }

    pub fn evaluate_with_smart_context(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        enabled: bool,
        enemies: &[String],
        tracked_enemies: &[TrackedEnemySnapshot],
    ) -> Option<OutgoingAlert> {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }

        if !enabled || matches!(role, Role::Carry | Role::Offlane) {
            self.active_spots.clear();
            return None;
        }

        let phase = state.phase();
        if !matches!(phase, MatchPhase::PreGame | MatchPhase::InProgress) {
            self.active_spots.clear();
            self.prev_obs_charges = None;
            self.prev_sen_charges = None;
            return None;
        }

        let (obs_charges, sen_charges, stash_obs, stash_sen) = count_ward_charges(state);

        // Detect ward placement (inventory charge dropped while hero alive) and remove that marker.
        if state.hero.alive {
            if let Some(prev_obs) = self.prev_obs_charges {
                if obs_charges < prev_obs {
                    for s in &self.active_spots {
                        if s.kind == WardKind::Observer {
                            self.completed_spots.insert(s.spot_id.clone());
                        }
                    }
                }
            }
            if let Some(prev_sen) = self.prev_sen_charges {
                if sen_charges < prev_sen {
                    for s in &self.active_spots {
                        if s.kind == WardKind::Sentry {
                            self.completed_spots.insert(s.spot_id.clone());
                        }
                    }
                }
            }
        }
        self.prev_obs_charges = Some(obs_charges);
        self.prev_sen_charges = Some(sen_charges);

        let (friendly_obs, friendly_sen) = existing_friendly_wards_uv(state);
        let enemy_invis_threat = enemies.iter().any(|e| {
            matches!(
                crate::meta::normalize_hero_key(e).as_str(),
                "riki"
                    | "bounty_hunter"
                    | "clinkz"
                    | "nyx_assassin"
                    | "weaver"
                    | "mirana"
                    | "treant"
                    | "invoker"
                    | "slark"
                    | "sand_king"
            )
        });
        let is_night = !state.map.daytime;

        let is_radiant = !state.player.team_name.eq_ignore_ascii_case("dire");
        let clock = state.map.clock_time;

        let has_obs = obs_charges > 0;
        let has_sen = sen_charges > 0;
        let in_stash_obs = stash_obs > 0;
        let in_stash_sen = stash_sen > 0;
        let obs_in_stock = state.map.ward_purchase_cooldown == 0;

        let obs_already_covered = |u: f32, v: f32| -> bool {
            friendly_obs
                .iter()
                .any(|(fu, fv)| (fu - u).hypot(fv - v) < 0.145)
        };
        let sen_already_covered = |u: f32, v: f32| -> bool {
            friendly_sen
                .iter()
                .any(|(fu, fv)| (fu - u).hypot(fv - v) < 0.10)
        };

        let mid_gank_threats = tracked_enemies
            .iter()
            .filter(|e| {
                !e.is_dead
                    && !e.is_visible
                    && e.missing_secs >= 10
                    && matches!(
                        crate::meta::normalize_hero_key(&e.hero_key).as_str(),
                        "lion"
                            | "pudge"
                            | "spirit_breaker"
                            | "nyx_assassin"
                            | "bounty_hunter"
                            | "tusk"
                            | "tiny"
                            | "earthshaker"
                            | "earth_spirit"
                            | "hoodwink"
                            | "mirana"
                            | "crystal_maiden"
                            | "shadow_shaman"
                            | "rubick"
                            | "marci"
                            | "riki"
                    )
            })
            .collect::<Vec<_>>();
        let mia_top_flank = mid_gank_threats
            .iter()
            .find(|e| (e.u + e.v) < 0.96 || e.v < 0.44)
            .copied();
        let mia_bot_flank = mid_gank_threats
            .iter()
            .find(|e| (e.u + e.v) > 1.04 || e.u > 0.56)
            .copied();

        let mut spots: Vec<ActiveWardSpot> = Vec::new();
        let mut pending_trigger: Option<(&'static str, i32, WardKind, String, String)> = None;

        match role {
            Role::Mid => {
                // Mid ONLY receives wards strictly inside center Mid & river rune approaches.
                // After 16:00 (960s), Mid stops placing lane wards unless already holding a ward in bag/stash.
                let mid_covered = friendly_obs.iter().any(|&(fu, fv)| {
                    is_strict_mid_spot(fu, fv) && (fu - 0.50).hypot(fv - 0.50) < 0.155
                });
                if clock < 60 {
                    let (u, v) = if is_radiant { (0.43, 0.54) } else { (0.57, 0.46) };
                    let spot = ActiveWardSpot {
                        spot_id: "mid_hg_obs_0".to_string(),
                        kind: WardKind::Observer,
                        u,
                        v,
                        label: "Мид ХГ".to_string(),
                        detail: "Обзор на хайграунд мида покажет ганги и добивание дальника в тумане.".to_string(),
                    };
                    if !self.completed_spots.contains(&spot.spot_id) && !mid_covered && !obs_already_covered(u, v) {
                        spots.push(spot.clone());
                        if (-40..=30).contains(&clock) {
                            pending_trigger = Some(("mid_hg_obs", 0, WardKind::Observer, spot.label, spot.detail));
                        }
                    }
                } else if clock < 280 {
                    let cycle = if clock < 180 { 1 } else { 2 };
                    let top_mid = (0.43_f32, 0.46_f32);
                    let bot_mid = (0.57_f32, 0.54_f32);
                    let (u, v, side_txt) = if mia_bot_flank.is_some() && !obs_already_covered(bot_mid.0, bot_mid.1) {
                        (bot_mid.0, bot_mid.1, "нижний подход мида")
                    } else if is_radiant {
                        (top_mid.0, top_mid.1, "верхний подход мида")
                    } else {
                        (bot_mid.0, bot_mid.1, "нижний подход мида")
                    };
                    let spot = ActiveWardSpot {
                        spot_id: format!("mid_water_obs_{cycle}"),
                        kind: WardKind::Observer,
                        u,
                        v,
                        label: format!("Руна воды ({side_txt})"),
                        detail: "Обзор на руну воды и ближайший заход с реки строго вокруг мида.".to_string(),
                    };
                    if !self.completed_spots.contains(&spot.spot_id) && !mid_covered && !obs_already_covered(u, v) {
                        spots.push(spot.clone());
                        if (95..=125).contains(&clock) || (215..=245).contains(&clock) {
                            pending_trigger = Some(("mid_water_obs", cycle, WardKind::Observer, spot.label, spot.detail));
                        }
                    }
                } else if clock <= 960 || has_obs || has_sen {
                    let cycle = (clock - 330).max(0) / 240;
                    // Dynamically choose Top-Mid vs Bot-Mid approach based on where MIA gankers came from + existing allied vision.
                    let top_mid = (0.43_f32, 0.46_f32);
                    let bot_mid = (0.57_f32, 0.54_f32);
                    let (obs_u, obs_v, flank_lbl, threat_reason) = if let Some(m) = mia_top_flank {
                        (
                            top_mid.0,
                            top_mid.1,
                            "Верх мида (руна)",
                            format!("{} пропал в верхней части — прикрой заход на мид и руну.", m.hero_name),
                        )
                    } else if let Some(m) = mia_bot_flank {
                        (
                            bot_mid.0,
                            bot_mid.1,
                            "Низ мида (руна)",
                            format!("{} пропал в нижней части — прикрой заход на мид и руну.", m.hero_name),
                        )
                    } else if is_radiant {
                        (
                            top_mid.0,
                            top_mid.1,
                            "Река мида (руна)",
                            "Контроль речной руны усиления и ротаций через мид.".to_string(),
                        )
                    } else {
                        (
                            bot_mid.0,
                            bot_mid.1,
                            "Река мида (руна)",
                            "Контроль речной руны усиления и ротаций через мид.".to_string(),
                        )
                    };
                    let (sen_u, sen_v) = if is_radiant { (0.46, 0.50) } else { (0.54, 0.50) };
                    let obs_spot = ActiveWardSpot {
                        spot_id: format!("mid_power_obs_{cycle}"),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: flank_lbl.to_string(),
                        detail: threat_reason,
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: format!("mid_deward_sen_{cycle}"),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Девард мида".to_string(),
                        detail: if enemy_invis_threat {
                            "У врагов есть невидимость — сними их вижн прямо в миде.".to_string()
                        } else {
                            "Проверь центр мида и сними вражеский Observer перед руной.".to_string()
                        },
                    };
                    let obs_useful = clock <= 960
                        && !self.completed_spots.contains(&obs_spot.spot_id)
                        && !mid_covered
                        && !obs_already_covered(obs_u, obs_v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_u, sen_v)
                        && (enemy_invis_threat || has_sen || (is_night && clock <= 960 && cycle % 2 == 1));
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }

                    let rem = (clock - 330).rem_euclid(240);
                    let tactical_urgency = !mid_gank_threats.is_empty() || has_obs || rem <= 25;
                    if clock >= 330 && clock <= 960 && tactical_urgency && (rem <= 25 || !mid_gank_threats.is_empty()) {
                        if sen_useful && (enemy_invis_threat || !obs_useful) {
                            pending_trigger = Some(("mid_deward_sen", cycle, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                        } else if obs_useful {
                            pending_trigger = Some(("mid_power_obs", cycle, WardKind::Observer, obs_spot.label, obs_spot.detail));
                        }
                    }
                }
            }
            Role::Support4 | Role::Support5 => {
                // Supports receive team-wide vision spots filtered by existing allied vision & tactical need.
                if clock < 120 {
                    let (obs_u, obs_v, obs_lbl) = match (role, is_radiant) {
                        (Role::Support5, true) => (0.72, 0.67, "Кемп/подход бот".to_string()),
                        (Role::Support5, false) => (0.28, 0.34, "Кемп/подход топ".to_string()),
                        (_, true) => (0.23, 0.35, "Лес врага топ".to_string()),
                        (_, false) => (0.77, 0.65, "Лес врага бот".to_string()),
                    };
                    let (sen_u, sen_v, sen_lbl) = match (role, is_radiant) {
                        (Role::Support5, true) => (0.69, 0.80, "Блок отвода бот".to_string()),
                        (Role::Support5, false) => (0.31, 0.20, "Блок отвода топ".to_string()),
                        (_, true) => (0.26, 0.22, "Блок отвода врага".to_string()),
                        (_, false) => (0.74, 0.78, "Блок отвода врага".to_string()),
                    };
                    let obs_spot = ActiveWardSpot {
                        spot_id: "sup_start_obs_0".to_string(),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: obs_lbl.clone(),
                        detail: "Раскрывает заход вражеского саппорта в спину и контроль отводов.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_start_sen_0".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: sen_lbl.clone(),
                        detail: "Блокирует кемп врага от отводов, чтобы пачка крипов не ушла под их вышку.".to_string(),
                    };
                    let obs_useful = !self.completed_spots.contains(&obs_spot.spot_id)
                        && !obs_already_covered(obs_u, obs_v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_u, sen_v);
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }
                    if (-45..=15).contains(&clock) && sen_useful {
                        pending_trigger = Some(("sup_start_sen", 0, WardKind::Sentry, sen_lbl, sen_spot.detail));
                    } else if (20..=75).contains(&clock) && obs_useful {
                        pending_trigger = Some(("sup_start_obs", 0, WardKind::Observer, obs_lbl, obs_spot.detail));
                    }
                } else if clock < 480 {
                    let (obs_u, obs_v) = if is_radiant { (0.37, 0.40) } else { (0.63, 0.60) };
                    let (sen_u, sen_v) = if is_radiant { (0.41, 0.44) } else { (0.59, 0.56) };
                    let obs_spot = ActiveWardSpot {
                        spot_id: "sup_early_obs_1".to_string(),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: "Ганг-путь у реки".to_string(),
                        detail: "Перекрывает ночные ганги мидера и саппортов через реку.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_early_sen_1".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Утёс у реки".to_string(),
                        detail: if enemy_invis_threat {
                            "Защити коров от гангов из невидимости и проверь утёс.".to_string()
                        } else {
                            "Сними вражеский Observer с речного утёса, чтобы не отдавать руны и ганги.".to_string()
                        },
                    };
                    let obs_useful = !self.completed_spots.contains(&obs_spot.spot_id)
                        && !obs_already_covered(obs_u, obs_v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_u, sen_v)
                        && (enemy_invis_threat || has_sen || is_night);
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }
                    if (165..=210).contains(&clock) && obs_useful {
                        pending_trigger = Some(("sup_early_obs", 1, WardKind::Observer, obs_spot.label, obs_spot.detail));
                    } else if (320..=360).contains(&clock) && sen_useful {
                        pending_trigger = Some(("sup_early_sen", 1, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                    }
                } else if clock < 960 {
                    let (obs_u, obs_v) = if is_radiant { (0.28, 0.58) } else { (0.72, 0.42) };
                    let (sen_u, sen_v) = if is_radiant { (0.34, 0.63) } else { (0.66, 0.37) };
                    let obs_spot = ActiveWardSpot {
                        spot_id: "sup_mid_obs_1".to_string(),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: "Вход в лес / Мудрость".to_string(),
                        detail: "Показывает выход врагов в лес и подход к руне мудрости.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_mid_sen_1".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Лесной утёс".to_string(),
                        detail: "Проверь главный лесной утёс перед смоком или выходом команды.".to_string(),
                    };
                    let obs_useful = !self.completed_spots.contains(&obs_spot.spot_id)
                        && !obs_already_covered(obs_u, obs_v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_u, sen_v)
                        && (enemy_invis_threat || has_sen || is_night);
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }
                    if (480..=525).contains(&clock) && obs_useful {
                        pending_trigger = Some(("sup_mid_obs", 1, WardKind::Observer, obs_spot.label, obs_spot.detail));
                    } else if (720..=760).contains(&clock) && sen_useful {
                        pending_trigger = Some(("sup_mid_sen", 1, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                    }
                } else {
                    let cycle = (clock - 960).max(0) / 210;
                    let (obs_u, obs_v) = if is_radiant { (0.32, 0.32) } else { (0.68, 0.68) };
                    let (sen_u, sen_v) = if is_radiant { (0.35, 0.36) } else { (0.65, 0.64) };
                    let obs_spot = ActiveWardSpot {
                        spot_id: format!("sup_obj_obs_{cycle}"),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: "Утёс под Рошана/Т2".to_string(),
                        detail: "Контроль подхода к Рошану и тёмного леса перед файтом.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: format!("sup_obj_sen_{cycle}"),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Девард под объект".to_string(),
                        detail: "Убери вражеский вижн и пали инвизников до захода на объект.".to_string(),
                    };
                    let obs_useful = !self.completed_spots.contains(&obs_spot.spot_id)
                        && !obs_already_covered(obs_u, obs_v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_u, sen_v);
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }

                    let rem = (clock - 960).rem_euclid(210);
                    if rem <= 25 {
                        if cycle % 2 == 0 && obs_useful {
                            pending_trigger = Some(("sup_obj_obs", cycle, WardKind::Observer, obs_spot.label, obs_spot.detail));
                        } else if sen_useful {
                            pending_trigger = Some(("sup_obj_sen", cycle, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                        }
                    }
                }
            }
            Role::Carry | Role::Offlane => {
                self.active_spots.clear();
                return None;
            }
        }

        if role == Role::Mid {
            spots.retain(|s| is_strict_mid_spot(s.u, s.v));
        }
        self.active_spots = spots;

        let (key, cycle, kind, spot_label, detail) = pending_trigger?;
        if role == Role::Mid && !self.active_spots.iter().any(|s| s.kind == kind) {
            return None;
        }
        if !self.try_fire(key, cycle) {
            return None;
        }

        let has_needed = match kind {
            WardKind::Observer => has_obs,
            WardKind::Sentry => has_sen,
        };
        let in_stash_needed = match kind {
            WardKind::Observer => in_stash_obs,
            WardKind::Sentry => in_stash_sen,
        };

        let title = match (kind, has_needed, in_stash_needed) {
            (WardKind::Observer, true, _) => {
                format!("Поставь Observer Ward: {spot_label}")
            }
            (WardKind::Observer, false, true) => {
                format!("Забери Observer Ward из тайника: {spot_label}")
            }
            (WardKind::Observer, false, false) => {
                if obs_in_stock {
                    format!("Купи Observer Ward и поставь: {spot_label}")
                } else {
                    format!("Возьми Observer Ward и поставь: {spot_label}")
                }
            }
            (WardKind::Sentry, true, _) => {
                format!("Поставь Sentry Ward: {spot_label}")
            }
            (WardKind::Sentry, false, true) => {
                format!("Забери Sentry Ward из тайника: {spot_label}")
            }
            (WardKind::Sentry, false, false) => {
                format!("Купи Sentry Ward и поставь: {spot_label}")
            }
        };

        Some(OutgoingAlert {
            category: AlertCategory::Ward,
            title,
            detail,
            severity: TipSeverity::Timing,
            tone: CueTone::Timing,
            duration: Duration::from_secs(6),
        })
    }
}

fn existing_friendly_wards_uv(state: &NormalizedGameState) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let mut obs = Vec::new();
    let mut sen = Vec::new();
    let Some(my_team) = state.my_team_id() else {
        return (obs, sen);
    };
    for obj in &state.minimap_objects {
        if obj.team != my_team {
            continue;
        }
        let lu = obj.unitname.to_ascii_lowercase();
        let li = obj.image.to_ascii_lowercase();
        if !(lu.contains("ward") || li.contains("ward")) {
            continue;
        }
        let uv = crate::vision::world_to_minimap_uv(obj.xpos, obj.ypos);
        if lu.contains("truesight") || li.contains("sentry") {
            sen.push(uv);
        } else {
            obs.push(uv);
        }
    }
    (obs, sen)
}

fn count_ward_charges(state: &NormalizedGameState) -> (i32, i32, i32, i32) {
    let mut obs = 0_i32;
    let mut sen = 0_i32;
    let mut stash_obs = 0_i32;
    let mut stash_sen = 0_i32;
    for (_, item) in state.main_items.iter().chain(state.backpack_items.iter()) {
        let lower = item.name.to_ascii_lowercase();
        if lower.contains("ward_observer") {
            obs += item.charges.max(1);
        } else if lower.contains("ward_sentry") {
            sen += item.charges.max(1);
        } else if lower.contains("ward_dispenser") {
            obs += item.charges.max(0);
            sen += item.secondary_charges.max(0);
            if item.charges == 0 && item.secondary_charges == 0 {
                obs += 1;
            }
        }
    }
    for (_, item) in &state.stash_items {
        let lower = item.name.to_ascii_lowercase();
        if lower.contains("ward_observer") {
            stash_obs += item.charges.max(1);
        } else if lower.contains("ward_sentry") {
            stash_sen += item.charges.max(1);
        } else if lower.contains("ward_dispenser") {
            stash_obs += item.charges.max(0);
            stash_sen += item.secondary_charges.max(0);
            if item.charges == 0 && item.secondary_charges == 0 {
                stash_obs += 1;
            }
        }
    }
    (obs, sen, stash_obs, stash_sen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gsi::types::{GsiHero, GsiItem, GsiMap, GsiPlayer};

    #[test]
    fn mid_only_receives_mid_gaming_wards_and_prompts_purchase_when_missing() {
        let mut adv = WardAdvisor::default();
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "w1".to_string(),
                clock_time: 105,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ward_purchase_cooldown: 0,
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        };

        let alert = adv.evaluate(&st, Role::Mid, true).expect("mid ward timing");
        assert!(alert.title.contains("Купи Observer Ward"));
        assert!(alert.title.contains("мид") || alert.title.contains("Руна"));
        assert!(!adv.active_spots.is_empty());
        assert!(adv.active_spots.iter().all(|s| s.u > 0.35 && s.u < 0.65));

        // Now test when player HAS an Observer in inventory
        st.map.clock_time = 340;
        st.main_items.push((
            "slot0".to_string(),
            GsiItem {
                name: "item_ward_observer".to_string(),
                charges: 1,
                ..Default::default()
            },
        ));
        let alert2 = adv.evaluate(&st, Role::Mid, true).expect("mid power rune ward");
        assert!(alert2.title.starts_with("Поставь Observer Ward"));

        // Player places the Observer Ward -> marker disappears from minimap
        st.main_items.clear();
        let _ = adv.evaluate(&st, Role::Mid, true);
        assert!(!adv.active_spots.iter().any(|s| s.kind == WardKind::Observer));
    }

    #[test]
    fn support_receives_sentry_and_observer_color_spots_and_clears_when_placed() {
        let mut adv = WardAdvisor::default();
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "w2".to_string(),
                clock_time: -20,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                alive: true,
                ..Default::default()
            },
            main_items: vec![
                (
                    "slot0".to_string(),
                    GsiItem {
                        name: "item_ward_observer".to_string(),
                        charges: 1,
                        ..Default::default()
                    },
                ),
                (
                    "slot1".to_string(),
                    GsiItem {
                        name: "item_ward_sentry".to_string(),
                        charges: 1,
                        ..Default::default()
                    },
                ),
            ],
            ..Default::default()
        };

        let alert = adv.evaluate(&st, Role::Support5, true).expect("support pre-game ward");
        assert!(alert.title.contains("Sentry Ward"));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Observer));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Sentry));

        // Place sentry -> blue marker clears while yellow Observer remains
        st.main_items.remove(1);
        let _ = adv.evaluate(&st, Role::Support5, true);
        assert!(!adv.active_spots.iter().any(|s| s.kind == WardKind::Sentry));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Observer));

        // Carry gets no support/mid ward spots
        let carry_alert = adv.evaluate(&st, Role::Carry, true);
        assert!(carry_alert.is_none());
        assert!(adv.active_spots.is_empty());
    }

    #[test]
    fn ward_in_stash_does_not_say_buy_and_existing_friendly_ward_suppresses_duplicate() {
        use crate::gsi::types::GsiMinimapObject;

        // 1. Ward purchased into stash must say "Забери Observer Ward из тайника", NEVER "Купи Observer Ward"
        let mut adv = WardAdvisor::default();
        let st = NormalizedGameState {
            map: GsiMap {
                matchid: "w_stash".to_string(),
                clock_time: -25,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ward_purchase_cooldown: 0,
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                alive: true,
                ..Default::default()
            },
            stash_items: vec![(
                "stash0".to_string(),
                GsiItem {
                    name: "item_ward_observer".to_string(),
                    charges: 1,
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        let alert = adv.evaluate(&st, Role::Mid, true).expect("stash ward notice");
        assert!(
            alert.title.contains("из тайника") && !alert.title.contains("Купи"),
            "unexpected stash title: {}",
            alert.title
        );

        // 2. Existing friendly Observer Ward placed near Mid HG (~0.43, 0.54) suppresses duplicate spot
        let mut adv2 = WardAdvisor::default();
        let mut st2 = st.clone();
        st2.stash_items.clear();
        st2.map.matchid = "w_covered".to_string();
        // (-8288 + 0.44 * 16576, -8288 + (1 - 0.52) * 16576) -> (-994, -332)
        st2.minimap_objects.push(GsiMinimapObject {
            xpos: -990,
            ypos: -330,
            unitname: "npc_dota_observer_wards".to_string(),
            image: "minimap_ward_obs".to_string(),
            team: 2,
        });
        assert!(adv2.evaluate(&st2, Role::Mid, true).is_none());
        assert!(adv2.active_spots.is_empty());

        // 3. Mid NEVER receives side-lane wards (Top/Bot) and strictly keeps spots in center Mid corridor,
        // dynamically adapting to MIA threats on the Enemy Strip Panel and stopping past 16:00 if unwarded.
        let mut adv_mid = WardAdvisor::default();
        let st_mia = NormalizedGameState {
            map: GsiMap {
                matchid: "w_mid_strict".to_string(),
                clock_time: 340,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ward_purchase_cooldown: 0,
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let bot_mia = vec![TrackedEnemySnapshot {
            hero_key: "pudge".to_string(),
            hero_name: "Pudge".to_string(),
            is_visible: false,
            missing_secs: 20,
            last_seen_secs_ago: 20,
            u: 0.80,
            v: 0.82,
            is_dead: false,
        }];
        let mid_adv = adv_mid
            .evaluate_with_smart_context(&st_mia, Role::Mid, true, &["pudge".to_string()], &bot_mia)
            .expect("Mid should analyze bot-flank Pudge MIA threat");
        assert!(mid_adv.title.contains("Низ мида"), "Got: {}", mid_adv.title);
        assert!(
            adv_mid.active_spots.iter().all(|s| is_strict_mid_spot(s.u, s.v)),
            "Mid spots escaped strict Mid bounds: {:?}",
            adv_mid.active_spots
        );

        let mut st_late_mid = st_mia;
        st_late_mid.map.clock_time = 1100; // 18:20
        assert!(adv_mid.evaluate_with_smart_context(&st_late_mid, Role::Mid, true, &[], &[]).is_none());
        assert!(adv_mid.active_spots.is_empty());
    }
}
