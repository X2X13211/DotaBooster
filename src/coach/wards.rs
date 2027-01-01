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

#[derive(Debug, Clone)]
pub struct TrackedFriendlyWard {
    pub u: f32,
    pub v: f32,
    pub is_sentry: bool,
    pub expires_clock: i32,
    pub exact_timer: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WardAdvisor {
    last_match_id: String,
    fired_cycles: HashMap<String, i32>,
    completed_spots: HashSet<String>,
    prev_obs_charges: Option<i32>,
    prev_sen_charges: Option<i32>,
    active_prompt_started_clock: Option<i32>,
    last_prompt_clock: Option<i32>,
    initialized_friendly_scan: bool,
    pub active_spots: Vec<ActiveWardSpot>,
    pub friendly_wards: Vec<TrackedFriendlyWard>,
}

impl WardAdvisor {
    pub fn reset(&mut self) {
        self.fired_cycles.clear();
        self.completed_spots.clear();
        self.prev_obs_charges = None;
        self.prev_sen_charges = None;
        self.active_prompt_started_clock = None;
        self.last_prompt_clock = None;
        self.initialized_friendly_scan = false;
        self.active_spots.clear();
        self.friendly_wards.clear();
    }

    pub fn prompt_remaining_secs(&self, clock: i32) -> Option<u16> {
        self.active_prompt_started_clock
            .map(|start| (30 - (clock - start)).clamp(0, 30) as u16)
    }

    /// Tracks friendly Observer (360s) and Sentry (420s) wards on `minimap_objects`.
    /// Immediately prunes any dewarded or expired wards, and avoids fabricating false 6:00 timers
    /// for pre-existing wards when attaching mid-match.
    pub fn update_friendly_ward_timers(&mut self, state: &NormalizedGameState) {
        if !state.map.matchid.is_empty() && state.map.matchid != self.last_match_id {
            self.last_match_id = state.map.matchid.clone();
            self.reset();
        }
        if !matches!(state.phase(), MatchPhase::PreGame | MatchPhase::InProgress) {
            self.friendly_wards.clear();
            self.initialized_friendly_scan = false;
            return;
        }
        if state.my_team_id().is_none() {
            return;
        }

        let clock = state.map.clock_time;
        let (obs_uvs, sen_uvs) = existing_friendly_wards_uv(state);
        let mut observed: Vec<(bool, f32, f32)> =
            Vec::with_capacity(obs_uvs.len() + sen_uvs.len());
        for (u, v) in obs_uvs {
            observed.push((false, u, v));
        }
        for (u, v) in sen_uvs {
            observed.push((true, u, v));
        }

        let mid_match_first_scan = !self.initialized_friendly_scan
            && state.phase() == MatchPhase::InProgress
            && clock > 45;

        let mut next_wards: Vec<TrackedFriendlyWard> = Vec::with_capacity(observed.len());
        let mut used_prev = vec![false; self.friendly_wards.len()];

        for (is_sentry, u, v) in observed {
            let best_idx = self
                .friendly_wards
                .iter()
                .enumerate()
                .filter(|(idx, w)| !used_prev[*idx] && w.is_sentry == is_sentry)
                .map(|(idx, w)| (idx, (w.u - u).hypot(w.v - v)))
                .filter(|&(_, d)| d <= 0.045)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(idx, _)| idx);

            if let Some(idx) = best_idx {
                used_prev[idx] = true;
                let mut prev = self.friendly_wards[idx].clone();
                prev.u = u;
                prev.v = v;
                if !prev.exact_timer || clock < prev.expires_clock {
                    next_wards.push(prev);
                }
            } else {
                let ttl = if is_sentry { 420 } else { 360 };
                next_wards.push(TrackedFriendlyWard {
                    u,
                    v,
                    is_sentry,
                    expires_clock: clock + ttl,
                    exact_timer: !mid_match_first_scan,
                });
            }
        }

        self.friendly_wards = next_wards;
        if !state.minimap_objects.is_empty() || state.phase() == MatchPhase::InProgress {
            self.initialized_friendly_scan = true;
        }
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
        self.update_friendly_ward_timers(state);

        if !enabled || matches!(role, Role::Carry | Role::Offlane) {
            self.active_spots.clear();
            return None;
        }

        let phase = state.phase();
        // Do NOT suggest/show wards during PreGame (before horn) or opening rune skirmishes (< 0:55);
        // ward coaching starts once laning actually begins (`InProgress` & `clock >= 55`).
        if phase != MatchPhase::InProgress || state.map.clock_time < 55 {
            self.active_spots.clear();
            self.active_prompt_started_clock = None;
            self.prev_obs_charges = None;
            self.prev_sen_charges = None;
            return None;
        }

        let (obs_charges, sen_charges, stash_obs, stash_sen) = count_ward_charges(state);

        // Detect ward placement (inventory charge dropped while hero alive) and remove that marker immediately.
        if state.hero.alive {
            if let Some(prev_obs) = self.prev_obs_charges {
                if obs_charges < prev_obs {
                    for s in &self.active_spots {
                        if s.kind == WardKind::Observer {
                            self.completed_spots.insert(s.spot_id.clone());
                        }
                    }
                    self.active_spots.retain(|s| s.kind != WardKind::Observer);
                }
            }
            if let Some(prev_sen) = self.prev_sen_charges {
                if sen_charges < prev_sen {
                    for s in &self.active_spots {
                        if s.kind == WardKind::Sentry {
                            self.completed_spots.insert(s.spot_id.clone());
                        }
                    }
                    self.active_spots.retain(|s| s.kind != WardKind::Sentry);
                }
            }
        }
        if self.active_spots.is_empty() {
            self.active_prompt_started_clock = None;
        }
        self.prev_obs_charges = Some(obs_charges);
        self.prev_sen_charges = Some(sen_charges);

        let clock = state.map.clock_time;
        // If player did not place the suggested ward within 30 seconds after the notification,
        // remove the minimap markers cleanly; remind again only every 2 minutes (120s).
        if let Some(started_at) = self.active_prompt_started_clock {
            if clock - started_at > 30 {
                self.active_spots.clear();
                self.active_prompt_started_clock = None;
            }
        }
        if let Some(last_p) = self.last_prompt_clock {
            if clock - last_p < 120 {
                // Within the 2-minute cooldown window: keep remaining un-expired markers (< 30s) or stay clean.
                if self.active_prompt_started_clock.is_some() {
                    let (friendly_obs, friendly_sen) = existing_friendly_wards_uv(state);
                    self.active_spots.retain(|s| match s.kind {
                        WardKind::Observer => !friendly_obs
                            .iter()
                            .any(|(fu, fv)| (fu - s.u).hypot(fv - s.v) < 0.145),
                        WardKind::Sentry => !friendly_sen
                            .iter()
                            .any(|(fu, fv)| (fu - s.u).hypot(fv - s.v) < 0.10),
                    });
                    if self.active_spots.is_empty() {
                        self.active_prompt_started_clock = None;
                    }
                } else {
                    self.active_spots.clear();
                }
                return None;
            }
        }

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
                if clock < 95 {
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
                        if (55..=115).contains(&clock) {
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
                // Phase- AND position-aware support warding:
                // 1) While laning (< 8:00 and standing on/near own home lane), ONLY suggest wards
                //    right on the support's own lane so we never drag a Bot Pos 5 to Top river at 2:00.
                // 2) Once the support starts roaming away from home lane (or after 8:00), evaluate all
                //    map-wide tactical ward spots and prioritize the closest uncovered ones near the player.
                let player_uv = if state.hero.xpos != 0 || state.hero.ypos != 0 {
                    Some(crate::vision::world_to_minimap_uv(
                        state.hero.xpos,
                        state.hero.ypos,
                    ))
                } else {
                    None
                };
                let (home_u, home_v) = match (role, is_radiant) {
                    (Role::Support5, true) => (0.76_f32, 0.79_f32),
                    (Role::Support5, false) => (0.24_f32, 0.21_f32),
                    (_, true) => (0.24_f32, 0.21_f32),
                    (_, false) => (0.76_f32, 0.79_f32),
                };
                let on_own_lane = match player_uv {
                    None => clock < 360,
                    Some((pu, pv)) => {
                        let in_fountain = (is_radiant && pu < 0.24 && pv > 0.76)
                            || (!is_radiant && pu > 0.76 && pv < 0.24);
                        let dist_home = (pu - home_u).hypot(pv - home_v);
                        // Before 4:00 (240s), keep support on home-lane laning wards even if contesting nearby rune/jungle.
                        in_fountain || clock < 240 || dist_home <= 0.34
                    }
                };

                struct CandidateSpot {
                    fire_key: &'static str,
                    spot_id: String,
                    kind: WardKind,
                    u: f32,
                    v: f32,
                    label: &'static str,
                    detail: String,
                    bonus: f32,
                }

                if clock < 480 && on_own_lane {
                    let mirror = |u: f32, v: f32| -> (f32, f32) {
                        if is_radiant {
                            (u, v)
                        } else {
                            (1.0 - u, 1.0 - v)
                        }
                    };
                    let (obs_spot, sen_spot, try_obs, try_sen) = match role {
                        Role::Support5 => {
                            let (su, sv) = mirror(0.69, 0.80);
                            let (ou0, ov0) = mirror(0.74, 0.71);
                            let (ou1, ov1) = mirror(0.84, 0.67);
                            let (ou2, ov2) = mirror(0.67, 0.67);
                            let (su1, sv1) = mirror(0.79, 0.82);

                            let obs_spot = if clock < 150 {
                                ActiveWardSpot {
                                    spot_id: "sup5_lane_obs_0".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou0,
                                    v: ov0,
                                    label: if is_radiant { "Обзор линии бот" } else { "Обзор линии топ" }.to_string(),
                                    detail: "Раскрывает заход вражеского саппорта в спину прямо на твоей линии.".to_string(),
                                }
                            } else if clock < 310 {
                                ActiveWardSpot {
                                    spot_id: "sup5_lane_obs_1".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou1,
                                    v: ov1,
                                    label: if is_radiant { "Край линии / лотосы бот" } else { "Край линии / лотосы топ" }.to_string(),
                                    detail: "Даёт обзор на пруд лотосов и проход с края линии без ухода от керри.".to_string(),
                                }
                            } else {
                                ActiveWardSpot {
                                    spot_id: "sup5_lane_obs_2".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou2,
                                    v: ov2,
                                    label: if is_radiant { "Вход в лес бот" } else { "Вход в лес топ" }.to_string(),
                                    detail: "Прикрывает своего керри на линии от ранних гангов со стороны леса и мида.".to_string(),
                                }
                            };
                            let sen_spot = if clock < 180 {
                                ActiveWardSpot {
                                    spot_id: "sup5_lane_sen_0".to_string(),
                                    kind: WardKind::Sentry,
                                    u: su,
                                    v: sv,
                                    label: if is_radiant { "Блок отвода бот" } else { "Блок отвода топ" }.to_string(),
                                    detail: "Блокирует большой кемп врага, чтобы пачка крипов не ушла под их вышку.".to_string(),
                                }
                            } else {
                                ActiveWardSpot {
                                    spot_id: "sup5_lane_sen_1".to_string(),
                                    kind: WardKind::Sentry,
                                    u: su1,
                                    v: sv1,
                                    label: "Девард / малый кемп".to_string(),
                                    detail: "Разблокируй свой кемп для отводов и сними вражеский вижн на линии.".to_string(),
                                }
                            };
                            let try_sen = (55..=115).contains(&clock)
                                || ((200..=420).contains(&clock) && (enemy_invis_threat || has_sen));
                            let try_obs = (55..=135).contains(&clock) || (150..=450).contains(&clock);
                            (obs_spot, sen_spot, try_obs, try_sen)
                        }
                        _ => {
                            let (su0, sv0) = mirror(0.24, 0.20);
                            let (ou0, ov0) = mirror(0.27, 0.32);
                            let (ou1, ov1) = mirror(0.17, 0.34);
                            let (ou2, ov2) = mirror(0.35, 0.34);
                            let (su1, sv1) = mirror(0.30, 0.19);

                            let obs_spot = if clock < 150 {
                                ActiveWardSpot {
                                    spot_id: "sup4_lane_obs_0".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou0,
                                    v: ov0,
                                    label: if is_radiant { "Подход к отводам топ" } else { "Подход к отводам бот" }.to_string(),
                                    detail: "Показывает вражеского саппорта за деревьями и заходы в спину.".to_string(),
                                }
                            } else if clock < 310 {
                                ActiveWardSpot {
                                    spot_id: "sup4_lane_obs_1".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou1,
                                    v: ov1,
                                    label: if is_radiant { "Край линии / лотосы топ" } else { "Край линии / лотосы бот" }.to_string(),
                                    detail: "Контролирует пруд лотосов и лесную тропу прямо рядом с твоей линией.".to_string(),
                                }
                            } else {
                                ActiveWardSpot {
                                    spot_id: "sup4_lane_obs_2".to_string(),
                                    kind: WardKind::Observer,
                                    u: ou2,
                                    v: ov2,
                                    label: "Выход в лес / река".to_string(),
                                    detail: "Прикрывает оффлейнера при давлении на вышку врага.".to_string(),
                                }
                            };
                            let sen_spot = if clock < 180 {
                                ActiveWardSpot {
                                    spot_id: "sup4_lane_sen_0".to_string(),
                                    kind: WardKind::Sentry,
                                    u: su0,
                                    v: sv0,
                                    label: "Блок отвода врага".to_string(),
                                    detail: "Закрой малый кемп врага, чтобы они не отводили твою пачку крипов.".to_string(),
                                }
                            } else {
                                ActiveWardSpot {
                                    spot_id: "sup4_lane_sen_1".to_string(),
                                    kind: WardKind::Sentry,
                                    u: su1,
                                    v: sv1,
                                    label: "Девард линии / кемпа".to_string(),
                                    detail: "Проверь большой кемп и кусты рядом с линией на вражеские варды.".to_string(),
                                }
                            };
                            let try_sen = (55..=115).contains(&clock)
                                || ((200..=420).contains(&clock) && (enemy_invis_threat || has_sen));
                            let try_obs = (55..=135).contains(&clock) || (150..=450).contains(&clock);
                            (obs_spot, sen_spot, try_obs, try_sen)
                        }
                    };

                    let obs_useful = !self.completed_spots.contains(&obs_spot.spot_id)
                        && !obs_already_covered(obs_spot.u, obs_spot.v);
                    let sen_useful = !self.completed_spots.contains(&sen_spot.spot_id)
                        && !sen_already_covered(sen_spot.u, sen_spot.v)
                        && (clock < 180 || enemy_invis_threat || has_sen || is_night);
                    if obs_useful {
                        spots.push(obs_spot.clone());
                    }
                    if sen_useful {
                        spots.push(sen_spot.clone());
                    }

                    let lane_cycle = clock.max(55) / 180;
                    if clock < 115 && try_sen && sen_useful {
                        pending_trigger = Some(("sup_lane_sen", 0, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                    } else if try_obs && obs_useful && (has_obs || in_stash_obs || obs_in_stock) {
                        pending_trigger = Some(("sup_lane_obs", lane_cycle, WardKind::Observer, obs_spot.label, obs_spot.detail));
                    } else if try_sen && sen_useful && (has_sen || in_stash_sen) {
                        pending_trigger = Some(("sup_lane_sen", lane_cycle + 1, WardKind::Sentry, sen_spot.label, sen_spot.detail));
                    }
                } else {
                    // Support is roaming or game moved past laning: pick tactical wards RIGHT NEXT TO player_uv!
                    let cycle = clock.max(0) / 210;
                    let (roam_obs, roam_sen) = if is_radiant {
                        (
                            vec![
                                ("roam_top_river", (0.37, 0.40), "Утёс у реки (верх)", "Показывает выходы из вражеского леса и контроль рун."),
                                ("roam_mid_top", (0.43, 0.46), "Заход на мид (верх)", "Раскрывает ротации и смок-ганги вокруг центральной линии."),
                                ("roam_mid_bot", (0.57, 0.54), "Заход на мид (низ)", "Защищает мид и нижнюю сторону леса от обходов."),
                                ("roam_dire_bot", (0.64, 0.61), "Вход в тройку / лес", "Обзор прохода в нижнюю половину карты и отводов."),
                                ("roam_bot_lane", (0.76, 0.72), "Край линии бот", "Видит подходы врагов вдоль нижней линии и леса."),
                                ("roam_dire_jg", (0.70, 0.42), "Лес врага / мудрость", "Контроль фарма врагов в лесу и подхода к мудрости."),
                                ("roam_rosh_pit", (0.32, 0.32), "Утёс под Рошана / Т2", "Ключевой вижн под Рошана и глубокий захват карты."),
                            ],
                            vec![
                                ("roam_sen_top_river", (0.41, 0.44), "Девард реки (верх)", "Сними вражеский Observer на популярном речном утёсе."),
                                ("roam_sen_bot_river", (0.59, 0.56), "Девард реки (низ)", "Проверь нижний утёс у реки и подсвети инвизников."),
                                ("roam_sen_our_jg", (0.52, 0.68), "Девард нашего леса", "Очисти свой основной лес от вражеского обзора."),
                                ("roam_sen_tri", (0.29, 0.58), "Девард тройки", "Проверь вход в тройку перед фармом коров."),
                                ("roam_sen_rosh", (0.35, 0.36), "Девард под объект", "Сними вижн врага перед заходом на Рошана или вышку."),
                            ],
                        )
                    } else {
                        (
                            vec![
                                ("roam_bot_river", (0.63, 0.60), "Утёс у реки (низ)", "Показывает выходы из вражеского леса и контроль рун."),
                                ("roam_mid_bot", (0.57, 0.54), "Заход на мид (низ)", "Раскрывает ротации и смок-ганги вокруг центральной линии."),
                                ("roam_mid_top", (0.43, 0.46), "Заход на мид (верх)", "Защищает мид и верхнюю сторону карты от обходов."),
                                ("roam_rad_top", (0.36, 0.39), "Вход в тройку / лес", "Обзор прохода в верхнюю половину карты и отводов."),
                                ("roam_top_lane", (0.24, 0.28), "Край линии топ", "Видит подходы врагов вдоль верхней линии и леса."),
                                ("roam_rad_jg", (0.30, 0.58), "Лес врага / мудрость", "Контроль фарма врагов в лесу и подхода к мудрости."),
                                ("roam_rosh_pit", (0.68, 0.68), "Утёс под Рошана / Т2", "Ключевой вижн под Рошана и глубокий захват карты."),
                            ],
                            vec![
                                ("roam_sen_bot_river", (0.59, 0.56), "Девард реки (низ)", "Сними вражеский Observer на популярном речном утёсе."),
                                ("roam_sen_top_river", (0.41, 0.44), "Девард реки (верх)", "Проверь верхний утёс у реки и подсвети инвизников."),
                                ("roam_sen_our_jg", (0.48, 0.32), "Девард нашего леса", "Очисти свой основной лес от вражеского обзора."),
                                ("roam_sen_tri", (0.71, 0.42), "Девард тройки", "Проверь вход в тройку перед фармом коров."),
                                ("roam_sen_rosh", (0.65, 0.64), "Девард под объект", "Сними вижн врага перед заходом на Рошана или вышку."),
                            ],
                        )
                    };

                    let mut candidates: Vec<(f32, CandidateSpot)> = Vec::new();
                    for (fkey, (u, v), lbl, det) in roam_obs {
                        let spot_id = format!("{fkey}_obs_{cycle}");
                        if self.completed_spots.contains(&spot_id) || obs_already_covered(u, v) {
                            continue;
                        }
                        let dist = player_uv.map(|(pu, pv)| (pu - u).hypot(pv - v)).unwrap_or(0.25);
                        let bonus = if has_obs { -0.05 } else { 0.0 };
                        candidates.push((
                            dist + bonus,
                            CandidateSpot {
                                fire_key: fkey,
                                spot_id,
                                kind: WardKind::Observer,
                                u,
                                v,
                                label: lbl,
                                detail: det.to_string(),
                                bonus: dist,
                            },
                        ));
                    }
                    if enemy_invis_threat || has_sen || in_stash_sen || is_night || clock >= 480 {
                        for (fkey, (u, v), lbl, det) in roam_sen {
                            let spot_id = format!("{fkey}_sen_{cycle}");
                            if self.completed_spots.contains(&spot_id) || sen_already_covered(u, v) {
                                continue;
                            }
                            let dist = player_uv.map(|(pu, pv)| (pu - u).hypot(pv - v)).unwrap_or(0.25);
                            let bonus = if enemy_invis_threat || has_sen { -0.03 } else { 0.04 };
                            candidates.push((
                                dist + bonus,
                                CandidateSpot {
                                    fire_key: fkey,
                                    spot_id,
                                    kind: WardKind::Sentry,
                                    u,
                                    v,
                                    label: lbl,
                                    detail: det.to_string(),
                                    bonus: dist,
                                },
                            ));
                        }
                    }

                    candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    let picked_obs = candidates
                        .iter()
                        .find(|(_, c)| c.kind == WardKind::Observer && (player_uv.is_none() || c.bonus <= 0.42))
                        .or_else(|| candidates.iter().find(|(_, c)| c.kind == WardKind::Observer));
                    let picked_sen = candidates
                        .iter()
                        .find(|(_, c)| c.kind == WardKind::Sentry && (player_uv.is_none() || c.bonus <= 0.42))
                        .or_else(|| candidates.iter().find(|(_, c)| c.kind == WardKind::Sentry));

                    if let Some((_, c)) = picked_obs {
                        spots.push(ActiveWardSpot {
                            spot_id: c.spot_id.clone(),
                            kind: c.kind,
                            u: c.u,
                            v: c.v,
                            label: c.label.to_string(),
                            detail: c.detail.clone(),
                        });
                    }
                    if let Some((_, c)) = picked_sen {
                        spots.push(ActiveWardSpot {
                            spot_id: c.spot_id.clone(),
                            kind: c.kind,
                            u: c.u,
                            v: c.v,
                            label: c.label.to_string(),
                            detail: c.detail.clone(),
                        });
                    }

                    if let Some((_, c)) = candidates.first() {
                        let nearby_ok = player_uv.is_none() || c.bonus <= 0.34;
                        let need_stock_ok = match c.kind {
                            WardKind::Observer => has_obs || in_stash_obs || obs_in_stock,
                            WardKind::Sentry => has_sen || in_stash_sen || enemy_invis_threat,
                        };
                        if nearby_ok && need_stock_ok {
                            pending_trigger = Some((c.fire_key, cycle, c.kind, c.label.to_string(), c.detail.clone()));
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

        let Some((key, cycle, kind, spot_label, detail)) = pending_trigger else {
            self.active_spots.clear();
            return None;
        };
        if role == Role::Mid && !spots.iter().any(|s| s.kind == kind) {
            self.active_spots.clear();
            return None;
        }
        if !self.try_fire(key, cycle) {
            self.active_spots.clear();
            return None;
        }

        // Only display minimap markers while an active 30-second reminder window is running.
        self.active_spots = spots;
        self.active_prompt_started_clock = Some(clock);
        self.last_prompt_clock = Some(clock);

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
        // Must stay silent during PreGame (-20s) and opening rune fight (15s) before laning starts!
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
        assert!(adv.evaluate(&st, Role::Support5, true).is_none());
        assert!(adv.active_spots.is_empty());

        st.map.clock_time = 15;
        st.map.game_state = "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string();
        assert!(adv.evaluate(&st, Role::Support5, true).is_none());
        assert!(adv.active_spots.is_empty());

        // Once laning begins (`0:65`), support gets laning Sentry & Observer markers
        st.map.clock_time = 65;
        let alert = adv.evaluate(&st, Role::Support5, true).expect("support laning ward");
        assert!(alert.title.contains("Sentry Ward"));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Observer));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Sentry));

        // Place sentry -> blue marker clears while yellow Observer remains
        st.main_items.remove(1);
        let _ = adv.evaluate(&st, Role::Support5, true);
        assert!(!adv.active_spots.iter().any(|s| s.kind == WardKind::Sentry));
        assert!(adv.active_spots.iter().any(|s| s.kind == WardKind::Observer));

        // Player ignores the remaining Observer marker for 31s -> marker disappears cleanly!
        st.map.clock_time = 97;
        assert!(adv.evaluate(&st, Role::Support5, true).is_none());
        assert!(adv.active_spots.is_empty());

        // Before 2 minutes (120s) have elapsed since 0:65 (at 2:30 = 150s), stays silent
        st.map.clock_time = 150;
        assert!(adv.evaluate(&st, Role::Support5, true).is_none());
        assert!(adv.active_spots.is_empty());

        // After 2 minutes (at 3:06 = 186s), reminds again!
        st.map.clock_time = 186;
        let reminder = adv.evaluate(&st, Role::Support5, true).expect("2-minute ward reminder");
        assert!(reminder.title.contains("Observer Ward"));
        assert!(!adv.active_spots.is_empty());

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
                clock_time: 65,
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

    #[test]
    fn support_laning_stays_on_lane_and_roaming_picks_nearest_ward() {
        // 1. Radiant Pos 5 standing on Bot safelane at 3:20 -> ONLY Bot-lane wards, NEVER top river (0.37, 0.40)
        let mut adv = WardAdvisor::default();
        let st_bot = NormalizedGameState {
            map: GsiMap {
                matchid: "sup_pos_1".to_string(),
                clock_time: 200,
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
                xpos: 4900,
                ypos: -5300, // u ≈ 0.80, v ≈ 0.82 (Radiant Bot safelane)
                ..Default::default()
            },
            main_items: vec![(
                "slot0".to_string(),
                GsiItem {
                    name: "item_ward_observer".to_string(),
                    charges: 1,
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        let a_lane = adv
            .evaluate_with_smart_context(&st_bot, Role::Support5, true, &[], &[])
            .expect("Pos 5 on Bot lane should get Bot laning ward");
        assert!(
            a_lane.title.contains("бот") || a_lane.title.contains("лотос"),
            "Unexpected cross-map ward for Bot laning Pos 5: {}",
            a_lane.title
        );
        assert!(
            adv.active_spots.iter().all(|s| s.u > 0.60 && s.v > 0.60),
            "Bot Pos 5 laning spots wandered across map: {:?}",
            adv.active_spots
        );

        // 2. Support roams near Top-Mid river (`u ≈ 0.38, v ≈ 0.40`) at 6:00 -> receives nearest river/mid cliff ward
        let mut st_roam = st_bot;
        st_roam.map.clock_time = 360;
        st_roam.hero.xpos = -2000;
        st_roam.hero.ypos = 1650; // u ≈ 0.38, v ≈ 0.40
        let roam_uv = crate::vision::world_to_minimap_uv(st_roam.hero.xpos, st_roam.hero.ypos);
        let a_roam = adv
            .evaluate_with_smart_context(&st_roam, Role::Support5, true, &[], &[])
            .expect("Roaming support should get nearby ward");
        let obs = adv
            .active_spots
            .iter()
            .find(|s| s.kind == WardKind::Observer)
            .expect("Should highlight nearest observer");
        let dist = (obs.u - roam_uv.0).hypot(obs.v - roam_uv.1);
        assert!(
            dist < 0.25,
            "Roaming ward `{}` too far from player ({roam_uv:?}): spot=({}, {}), dist={dist}",
            a_roam.title,
            obs.u,
            obs.v
        );
    }

    #[test]
    fn tracks_friendly_ward_timers_and_prunes_when_dewarded() {
        let mut adv = WardAdvisor::default();
        let mut st = NormalizedGameState {
            map: GsiMap {
                matchid: "live_wards".to_string(),
                clock_time: 10,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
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
            minimap_objects: vec![
                crate::gsi::types::GsiMinimapObject {
                    unitname: "npc_dota_observer_wards".to_string(),
                    image: "minimap_ward_obs".to_string(),
                    team: 2,
                    xpos: 0,
                    ypos: 0,
                },
                crate::gsi::types::GsiMinimapObject {
                    unitname: "npc_dota_sentry_wards".to_string(),
                    image: "minimap_ward_sentry".to_string(),
                    team: 2,
                    xpos: 1200,
                    ypos: 800,
                },
            ],
            ..Default::default()
        };

        adv.update_friendly_ward_timers(&st);
        assert_eq!(adv.friendly_wards.len(), 2);
        let obs = adv.friendly_wards.iter().find(|w| !w.is_sentry).unwrap();
        let sen = adv.friendly_wards.iter().find(|w| w.is_sentry).unwrap();
        assert!(obs.exact_timer);
        assert_eq!(obs.expires_clock, 370); // 10 + 360
        assert_eq!(sen.expires_clock, 430); // 10 + 420

        // Deward observer -> prunes immediately
        st.map.clock_time = 100;
        st.minimap_objects.retain(|o| o.unitname.contains("sentry"));
        adv.update_friendly_ward_timers(&st);
        assert_eq!(adv.friendly_wards.len(), 1);
        assert!(adv.friendly_wards[0].is_sentry);
    }
}
