use super::{AlertCategory, OutgoingAlert, Role, TipSeverity};
use crate::audio::CueTone;
use crate::gsi::types::{MatchPhase, NormalizedGameState};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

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
    /// detects when a ward was placed from inventory to clear its minimap marker,
    /// and updates active minimap highlights (Yellow = Observer, Blue = Sentry).
    pub fn evaluate(
        &mut self,
        state: &NormalizedGameState,
        role: Role,
        enabled: bool,
    ) -> Option<OutgoingAlert> {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }

        if !enabled {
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

        let (obs_charges, sen_charges) = count_ward_charges(state);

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

        let is_radiant = !state.player.team_name.eq_ignore_ascii_case("dire");
        let clock = state.map.clock_time;

        let has_obs = obs_charges > 0;
        let has_sen = sen_charges > 0;
        let obs_in_stock = state.map.ward_purchase_cooldown == 0;

        let mut spots: Vec<ActiveWardSpot> = Vec::new();
        let mut pending_trigger: Option<(&'static str, i32, WardKind, String, String)> = None;

        match role {
            Role::Mid => {
                // Mid ONLY receives wards directly helping mid-laning / mid-gaming (highground & river runes).
                if clock < 60 {
                    let (u, v) = if is_radiant { (0.45, 0.48) } else { (0.55, 0.52) };
                    let spot = ActiveWardSpot {
                        spot_id: "mid_hg_obs_0".to_string(),
                        kind: WardKind::Observer,
                        u,
                        v,
                        label: "Мид ХГ".to_string(),
                        detail: "Поставь Observer на мидовый хайграунд для контроля вражеского мидера.".to_string(),
                    };
                    if !self.completed_spots.contains(&spot.spot_id) {
                        spots.push(spot.clone());
                        if (-40..=30).contains(&clock) {
                            pending_trigger = Some(("mid_hg_obs", 0, WardKind::Observer, spot.label, spot.detail));
                        }
                    }
                } else if clock < 280 {
                    let cycle = if clock < 180 { 1 } else { 2 };
                    let (u, v) = if is_radiant { (0.40, 0.43) } else { (0.61, 0.57) };
                    let spot = ActiveWardSpot {
                        spot_id: format!("mid_water_obs_{cycle}"),
                        kind: WardKind::Observer,
                        u,
                        v,
                        label: "Руна воды (мид)".to_string(),
                        detail: "Поставь Observer у речной руны воды для контроля подхода к миду.".to_string(),
                    };
                    if !self.completed_spots.contains(&spot.spot_id) {
                        spots.push(spot.clone());
                        if (95..=125).contains(&clock) || (215..=245).contains(&clock) {
                            pending_trigger = Some(("mid_water_obs", cycle, WardKind::Observer, spot.label, spot.detail));
                        }
                    }
                } else {
                    let cycle = (clock - 330).max(0) / 240;
                    let (obs_u, obs_v) = if is_radiant { (0.39, 0.41) } else { (0.62, 0.58) };
                    let (sen_u, sen_v) = if is_radiant { (0.44, 0.47) } else { (0.56, 0.52) };
                    let obs_spot = ActiveWardSpot {
                        spot_id: format!("mid_power_obs_{cycle}"),
                        kind: WardKind::Observer,
                        u: obs_u,
                        v: obs_v,
                        label: "Руна мида".to_string(),
                        detail: "Поставь Observer на речную руну усиления — безопасный фарм и ротации в мид-гейме.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: format!("mid_deward_sen_{cycle}"),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Девард мида".to_string(),
                        detail: "Поставь Sentry на мидовый утёс — сними обзор вражеского мидера.".to_string(),
                    };
                    if !self.completed_spots.contains(&obs_spot.spot_id) {
                        spots.push(obs_spot.clone());
                    }
                    if !self.completed_spots.contains(&sen_spot.spot_id) {
                        spots.push(sen_spot.clone());
                    }

                    let rem = (clock - 330).rem_euclid(240);
                    if clock >= 330 && clock <= 1500 && rem <= 25 {
                        if cycle % 2 == 1 && !has_obs && !self.completed_spots.contains(&sen_spot.spot_id) {
                            pending_trigger = Some(("mid_deward_sen", cycle, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                        } else if !self.completed_spots.contains(&obs_spot.spot_id) {
                            pending_trigger = Some(("mid_power_obs", cycle, WardKind::Observer, obs_spot.label, obs_spot.detail));
                        }
                    }
                }
            }
            Role::Support4 | Role::Support5 => {
                // Supports receive team-wide vision spots tailored to lane, runes, jungle, and Roshan.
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
                        detail: "Поставь стартовый Observer, чтобы видеть ганги на линию команды.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_start_sen_0".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: sen_lbl.clone(),
                        detail: "Поставь Sentry на кемп отводов, чтобы выиграть линию.".to_string(),
                    };
                    if !self.completed_spots.contains(&obs_spot.spot_id) {
                        spots.push(obs_spot.clone());
                    }
                    if !self.completed_spots.contains(&sen_spot.spot_id) {
                        spots.push(sen_spot.clone());
                    }
                    if (-45..=15).contains(&clock) && !self.completed_spots.contains(&sen_spot.spot_id) {
                        pending_trigger = Some(("sup_start_sen", 0, WardKind::Sentry, sen_lbl, sen_spot.detail));
                    } else if (20..=75).contains(&clock) && !self.completed_spots.contains(&obs_spot.spot_id) {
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
                        detail: "Поставь Observer у реки — защити коров от ранних ротаций.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_early_sen_1".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Утёс у реки".to_string(),
                        detail: "Поставь Sentry на речной утёс и проверь вражеский вижн.".to_string(),
                    };
                    if !self.completed_spots.contains(&obs_spot.spot_id) {
                        spots.push(obs_spot.clone());
                    }
                    if !self.completed_spots.contains(&sen_spot.spot_id) {
                        spots.push(sen_spot.clone());
                    }
                    if (165..=210).contains(&clock) && !self.completed_spots.contains(&obs_spot.spot_id) {
                        pending_trigger = Some(("sup_early_obs", 1, WardKind::Observer, obs_spot.label, obs_spot.detail));
                    } else if (320..=360).contains(&clock) && !self.completed_spots.contains(&sen_spot.spot_id) {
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
                        detail: "Обнови Observer на входе в лес и подход к руне мудрости.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: "sup_mid_sen_1".to_string(),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Лесной утёс".to_string(),
                        detail: "Поставь Sentry на лесной утёс перед командным выходом.".to_string(),
                    };
                    if !self.completed_spots.contains(&obs_spot.spot_id) {
                        spots.push(obs_spot.clone());
                    }
                    if !self.completed_spots.contains(&sen_spot.spot_id) {
                        spots.push(sen_spot.clone());
                    }
                    if (480..=525).contains(&clock) && !self.completed_spots.contains(&obs_spot.spot_id) {
                        pending_trigger = Some(("sup_mid_obs", 1, WardKind::Observer, obs_spot.label, obs_spot.detail));
                    } else if (720..=760).contains(&clock) && !self.completed_spots.contains(&sen_spot.spot_id) {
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
                        detail: "Поставь Observer в зону контроля Рошана и вражеского леса.".to_string(),
                    };
                    let sen_spot = ActiveWardSpot {
                        spot_id: format!("sup_obj_sen_{cycle}"),
                        kind: WardKind::Sentry,
                        u: sen_u,
                        v: sen_v,
                        label: "Девард под объект".to_string(),
                        detail: "Поставь Sentry рядом с объектом перед дракой команды.".to_string(),
                    };
                    if !self.completed_spots.contains(&obs_spot.spot_id) {
                        spots.push(obs_spot.clone());
                    }
                    if !self.completed_spots.contains(&sen_spot.spot_id) {
                        spots.push(sen_spot.clone());
                    }

                    let rem = (clock - 960).rem_euclid(210);
                    if rem <= 25 {
                        if cycle % 2 == 0 && !self.completed_spots.contains(&obs_spot.spot_id) {
                            pending_trigger = Some(("sup_obj_obs", cycle, WardKind::Observer, obs_spot.label, obs_spot.detail));
                        } else if !self.completed_spots.contains(&sen_spot.spot_id) {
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

        self.active_spots = spots;

        let (key, cycle, kind, spot_label, detail) = pending_trigger?;
        if !self.try_fire(key, cycle) {
            return None;
        }

        let has_needed = match kind {
            WardKind::Observer => has_obs,
            WardKind::Sentry => has_sen,
        };

        let title = match (kind, has_needed) {
            (WardKind::Observer, true) => {
                format!("Поставь Observer Ward: {spot_label}")
            }
            (WardKind::Observer, false) => {
                if obs_in_stock {
                    format!("Купи Observer Ward и поставь: {spot_label}")
                } else {
                    format!("Возьми Observer Ward и поставь: {spot_label}")
                }
            }
            (WardKind::Sentry, true) => {
                format!("Поставь Sentry Ward: {spot_label}")
            }
            (WardKind::Sentry, false) => {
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

fn count_ward_charges(state: &NormalizedGameState) -> (i32, i32) {
    let mut obs = 0_i32;
    let mut sen = 0_i32;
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
    (obs, sen)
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
}
