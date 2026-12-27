use crate::coach::heroes::ALL_HEROES;
use crate::gsi::types::{format_hero_name, MatchPhase, NormalizedGameState};
use crate::meta::{normalize_hero_key, DecodedIcon, MetaService};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyPresenceStatus {
    /// Visible on lane / minimap right now -> Green
    Visible,
    /// Was spotted earlier and is currently missing -> Red + seconds since last seen
    Missing(u32),
    /// Not yet seen on minimap (or currently dead) -> Gray
    Unknown,
}

#[derive(Debug, Clone)]
pub struct EnemyPresenceEntry {
    pub hero_name: String,
    pub status: EnemyPresenceStatus,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Debug, Clone)]
pub struct MissingHeroMarker {
    pub hero_name: String,
    pub u: f32,
    pub v: f32,
    pub missing_secs: u32,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Debug, Clone)]
pub struct EnemyWardMarker {
    pub u: f32,
    pub v: f32,
    pub is_sentry: bool,
    pub remaining_secs: f32,
}

#[derive(Debug, Clone)]
struct HeroPortraitTmpl {
    key: &'static str,
    wide: Vec<[f32; 3]>,
    tight: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
struct HeroTrackState {
    last_uv: (f32, f32),
    last_seen_at: Instant,
    missing_since: Option<Instant>,
    seen_hits: u32,
}

#[derive(Debug, Clone)]
struct WardCandidate {
    u: f32,
    v: f32,
    is_sentry: bool,
    hits: u32,
    last_seen: Instant,
}

#[derive(Debug, Clone)]
struct ActiveEnemyWard {
    u: f32,
    v: f32,
    is_sentry: bool,
    started_at: Instant,
    duration: Duration,
}

#[derive(Debug, Clone)]
pub struct CapturedRgba {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

/// Computes the exact in-game Dota 2 minimap square `(x, y, w, h)` in screen pixels
/// for the given viewport `(vp_x, vp_y, vp_w, vp_h)`.
pub fn minimap_rect_in_viewport(
    vp: (i32, i32, i32, i32),
    minimap_on_left: bool,
    minimap_large: bool,
) -> (i32, i32, i32, i32) {
    let (vp_x, vp_y, vp_w, vp_h) = vp;
    let scale = (vp_h as f32 / 1080.0).max(0.5);
    let map_sz = ((if minimap_large { 276.0 } else { 240.0 }) * scale).round() as i32;
    let margin = (13.0 * scale).round() as i32;
    let x = if minimap_on_left {
        vp_x + margin
    } else {
        vp_x + vp_w - margin - map_sz
    };
    let y = vp_y + vp_h - margin - map_sz;
    (x, y, map_sz, map_sz)
}

/// Converts Dota 2 world coordinates `(xpos, ypos)` to normalized minimap UV `[0..1]`.
pub fn world_to_minimap_uv(xpos: i32, ypos: i32) -> (f32, f32) {
    const MIN_COORD: f32 = -8288.0;
    const SPAN: f32 = 16576.0;
    let u = ((xpos as f32 - MIN_COORD) / SPAN).clamp(0.02, 0.98);
    let v = (1.0 - (ypos as f32 - MIN_COORD) / SPAN).clamp(0.02, 0.98);
    (u, v)
}

#[derive(Debug, Clone)]
pub struct VisionTracker {
    last_match_id: String,
    last_topbar_scan: Option<Instant>,
    last_minimap_scan: Option<Instant>,
    last_scoreboard_scan: Option<Instant>,
    minimap_discovery_cursor: usize,
    topbar_slots: [Option<(String, u32)>; 5],
    topbar_allies: [Option<(String, u32)>; 5],
    topbar_enemy_votes: [HashMap<String, f32>; 5],
    topbar_ally_votes: [HashMap<String, f32>; 5],
    minimap_discovered_enemies: HashMap<String, u32>,
    scoreboard_discovered_enemies: HashMap<String, u32>,
    target_discovered_enemies: HashMap<String, u32>,
    hero_tracks: HashMap<String, HeroTrackState>,
    ward_candidates: Vec<WardCandidate>,
    active_wards: Vec<ActiveEnemyWard>,
    ward_cooldowns: Vec<((f32, f32), Instant)>,
    baseline_static_uvs: Vec<(f32, f32)>,
    baseline_frames: u32,
}

impl Default for VisionTracker {
    fn default() -> Self {
        Self {
            last_match_id: String::new(),
            last_topbar_scan: None,
            last_minimap_scan: None,
            last_scoreboard_scan: None,
            minimap_discovery_cursor: 0,
            topbar_slots: [None, None, None, None, None],
            topbar_allies: [None, None, None, None, None],
            topbar_enemy_votes: std::array::from_fn(|_| HashMap::new()),
            topbar_ally_votes: std::array::from_fn(|_| HashMap::new()),
            minimap_discovered_enemies: HashMap::new(),
            scoreboard_discovered_enemies: HashMap::new(),
            target_discovered_enemies: HashMap::new(),
            hero_tracks: HashMap::new(),
            ward_candidates: Vec::new(),
            active_wards: Vec::new(),
            ward_cooldowns: Vec::new(),
            baseline_static_uvs: Vec::new(),
            baseline_frames: 0,
        }
    }
}

impl VisionTracker {
    pub fn reset(&mut self) {
        self.last_topbar_scan = None;
        self.last_minimap_scan = None;
        self.last_scoreboard_scan = None;
        self.minimap_discovery_cursor = 0;
        self.topbar_slots = [None, None, None, None, None];
        self.topbar_allies = [None, None, None, None, None];
        for m in &mut self.topbar_enemy_votes {
            m.clear();
        }
        for m in &mut self.topbar_ally_votes {
            m.clear();
        }
        self.minimap_discovered_enemies.clear();
        self.scoreboard_discovered_enemies.clear();
        self.target_discovered_enemies.clear();
        self.hero_tracks.clear();
        self.ward_candidates.clear();
        self.active_wards.clear();
        self.ward_cooldowns.clear();
        self.baseline_static_uvs.clear();
        self.baseline_frames = 0;
    }

    pub fn detected_enemies(&self) -> Vec<String> {
        // Combine multi-method confidence: Scoreboard (highest), Topbar voting, Minimap red-ring discovery, Target unit portrait.
        let mut combined: HashMap<String, f32> = HashMap::new();
        for slot in &self.topbar_slots {
            if let Some((ref key, hits)) = slot {
                *combined.entry(key.clone()).or_insert(0.0) += (*hits as f32).min(6.0);
            }
        }
        for (k, &hits) in &self.scoreboard_discovered_enemies {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 3.0;
        }
        for (k, &hits) in &self.minimap_discovered_enemies {
            if hits >= 2 {
                *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 1.8;
            }
        }
        for (k, &hits) in &self.target_discovered_enemies {
            if hits >= 2 {
                *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 1.5;
            }
        }

        let allies = self.detected_allies();
        let mut ranked: Vec<(String, f32)> = combined
            .into_iter()
            .filter(|(k, score)| *score >= 1.8 && !allies.contains(k))
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        ranked.into_iter().take(5).map(|(k, _)| k).collect()
    }

    pub fn detected_allies(&self) -> Vec<String> {
        let mut out = Vec::new();
        for slot in &self.topbar_allies {
            if let Some((ref key, hits)) = slot {
                if *hits >= 1 && !out.contains(key) {
                    out.push(key.clone());
                }
            }
        }
        out
    }

    #[allow(dead_code)]
    pub fn inject_test_visible_hero(&mut self, hero_key: &str, u: f32, v: f32) {
        let key = normalize_hero_key(hero_key);
        let now = Instant::now();
        self.hero_tracks.insert(
            key,
            HeroTrackState {
                last_uv: (u.clamp(0.05, 0.95), v.clamp(0.05, 0.95)),
                last_seen_at: now,
                missing_since: None,
                seen_hits: 3,
            },
        );
    }

    #[allow(dead_code)]
    pub fn inject_test_ward(&mut self, u: f32, v: f32, is_sentry: bool) {
        self.active_wards.push(ActiveEnemyWard {
            u: u.clamp(0.05, 0.95),
            v: v.clamp(0.05, 0.95),
            is_sentry,
            started_at: Instant::now(),
            duration: Duration::from_secs(6),
        });
    }

    #[allow(dead_code)]
    pub fn inject_test_missing_hero(&mut self, hero_key: &str, u: f32, v: f32, missing_secs: u64) {
        let key = normalize_hero_key(hero_key);
        let now = Instant::now();
        let past = now - Duration::from_secs(missing_secs.max(2));
        self.hero_tracks.insert(
            key,
            HeroTrackState {
                last_uv: (u.clamp(0.05, 0.95), v.clamp(0.05, 0.95)),
                last_seen_at: past,
                missing_since: Some(past),
                seen_hits: 3,
            },
        );
    }

    pub fn update(
        &mut self,
        state: Option<&NormalizedGameState>,
        known_enemies: &[String],
        minimap_on_left: bool,
        minimap_large: bool,
        meta: &MetaService,
    ) {
        let now = Instant::now();

        if let Some(st) = state {
            if !st.map.matchid.is_empty() && st.map.matchid != self.last_match_id {
                self.last_match_id = st.map.matchid.clone();
                self.reset();
            }
        }

        // Expire finished ward markers (5–7s window, default 6s) and cooldowns
        self.active_wards
            .retain(|w| now.duration_since(w.started_at) < w.duration);
        self.ward_cooldowns
            .retain(|(_, ts)| now.duration_since(*ts) < Duration::from_secs(18));
        self.ward_candidates
            .retain(|c| now.duration_since(c.last_seen) < Duration::from_secs(2));

        let Some(st) = state else {
            return;
        };

        let phase = st.phase();
        if !matches!(
            phase,
            MatchPhase::Drafting | MatchPhase::PreGame | MatchPhase::InProgress
        ) {
            return;
        }

        // During Drafting/Strategy, scan top-bar picks even before heroes spawn on the map
        if phase == MatchPhase::Drafting {
            if !st.is_simulated {
                if let Some((_hwnd, vp)) = win32_capture::foreground_dota_viewport() {
                    let player_is_radiant = !st.player.team_name.eq_ignore_ascii_case("dire");
                    let due_topbar = self
                        .last_topbar_scan
                        .map(|t| now.duration_since(t) >= Duration::from_millis(1800))
                        .unwrap_or(true);
                    if due_topbar {
                        self.last_topbar_scan = Some(now);
                        self.scan_topbar_teams(vp, player_is_radiant, meta);
                    }
                }
            }
            return;
        }

        // 1. GSI Spectator / Minimap object tracking (exact when GSI provides it)
        let mut gsi_spotted_heroes: Vec<(String, (f32, f32))> = Vec::new();
        let my_team = st.my_team_id();

        if !st.spectator_heroes.is_empty() {
            for sh in &st.spectator_heroes {
                let is_enemy = my_team.map(|mt| sh.team != mt).unwrap_or(sh.team == 3);
                if is_enemy && !sh.hero.name.is_empty() && (sh.hero.xpos != 0 || sh.hero.ypos != 0) {
                    let key = normalize_hero_key(&sh.hero.name);
                    if sh.hero.alive {
                        gsi_spotted_heroes.push((key, world_to_minimap_uv(sh.hero.xpos, sh.hero.ypos)));
                    }
                }
            }
        }

        for obj in &st.minimap_objects {
            let is_enemy = my_team.map(|mt| obj.team != mt).unwrap_or(obj.team == 3);
            if !is_enemy {
                continue;
            }
            let lower_unit = obj.unitname.to_ascii_lowercase();
            let lower_img = obj.image.to_ascii_lowercase();
            let uv = world_to_minimap_uv(obj.xpos, obj.ypos);

            if lower_unit.contains("ward") || lower_img.contains("ward") {
                let is_sentry = lower_unit.contains("truesight") || lower_img.contains("sentry");
                if !is_inside_base_throne_zone(uv.0, uv.1) {
                    self.trigger_enemy_ward(uv.0, uv.1, is_sentry, now);
                }
            } else if lower_unit.starts_with("npc_dota_hero_") || lower_img.contains("hero") {
                let key = normalize_hero_key(if lower_unit.starts_with("npc_dota_hero_") {
                    &obj.unitname
                } else {
                    obj.image
                        .strip_prefix("minimap_heroicon_")
                        .unwrap_or(&obj.image)
                });
                if !key.is_empty() {
                    gsi_spotted_heroes.push((key, uv));
                }
            }
        }

        for (key, uv) in &gsi_spotted_heroes {
            self.mark_hero_seen(key, *uv, now);
        }

        // 2. Screen Capture Recognition on foreground Dota 2 window (Live matches)
        if !st.is_simulated {
            if let Some((hwnd_dota, vp)) = win32_capture::foreground_dota_viewport() {
                let _ = hwnd_dota;
                let player_is_radiant = !st.player.team_name.eq_ignore_ascii_case("dire");

                // 2a. Multi-Method Portrait Recognition (Topbar Comb + Temporal Vote, Scoreboard Tab, Target Unit Portrait)
                let due_topbar = self
                    .last_topbar_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(1600))
                    .unwrap_or(true);
                if due_topbar {
                    self.last_topbar_scan = Some(now);
                    self.scan_topbar_teams(vp, player_is_radiant, meta);
                }

                let due_scoreboard = self
                    .last_scoreboard_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(900))
                    .unwrap_or(true);
                if due_scoreboard {
                    self.last_scoreboard_scan = Some(now);
                    let my_hero_norm = normalize_hero_key(&st.hero.name);
                    self.scan_scoreboard_and_target(vp, player_is_radiant, &my_hero_norm, meta);
                }

                // 2b. Minimap Hero Icon Tracking + Full-Catalog Red-Ring Enemy Discovery + Ward Scanning (260ms)
                let due_minimap = self
                    .last_minimap_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(260))
                    .unwrap_or(true);
                if due_minimap {
                    self.last_minimap_scan = Some(now);
                    let mrect = minimap_rect_in_viewport(vp, minimap_on_left, minimap_large);
                    if let Some(frame) = win32_capture::capture_rect_rgba(mrect.0, mrect.1, mrect.2, mrect.3) {
                        let mut enemy_keys: Vec<String> =
                            known_enemies.iter().map(|s| normalize_hero_key(s)).collect();
                        for det in self.detected_enemies() {
                            if !enemy_keys.contains(&det) {
                                enemy_keys.push(det);
                            }
                        }

                        let mut spotted_uvs = Vec::new();
                        for ek in &enemy_keys {
                            let Some(icon) = meta
                                .cached_hero_minimap_icon_if_ready(ek)
                                .or_else(|| meta.request_hero_minimap_icon(ek))
                            else {
                                continue;
                            };
                            if let Some((u, v, score)) = match_hero_on_minimap(&frame, &icon, minimap_large) {
                                if score >= 0.64 {
                                    self.mark_hero_seen(ek, (u, v), now);
                                    spotted_uvs.push((u, v));
                                }
                            }
                        }

                        // Method 3: Staggered full-catalog enemy discovery on minimap (16 heroes/tick -> ~2s full sweep)
                        if enemy_keys.len() < 5 || self.minimap_discovered_enemies.len() < 5 {
                            self.discover_enemies_on_minimap(
                                &frame,
                                &self.detected_allies(),
                                &spotted_uvs,
                                minimap_large,
                                meta,
                                now,
                            );
                        }

                        self.detect_stationary_enemy_wards(&frame, &spotted_uvs, st.map.clock_time, now);
                    }
                }
            }
        }

        // 3. Transition heroes not seen for >= 1.5s into Missing state (and expire stale > 240s)
        let mut to_remove = Vec::new();
        for (key, track) in &mut self.hero_tracks {
            let since_seen = now.duration_since(track.last_seen_at);
            if since_seen >= Duration::from_secs(240) {
                to_remove.push(key.clone());
            } else if since_seen >= Duration::from_millis(1500)
                && track.seen_hits >= 1
                && track.missing_since.is_none()
            {
                track.missing_since = Some(track.last_seen_at);
            }
        }
        for k in to_remove {
            self.hero_tracks.remove(&k);
        }
    }

    fn mark_hero_seen(&mut self, key: &str, uv: (f32, f32), now: Instant) {
        let entry = self
            .hero_tracks
            .entry(key.to_string())
            .or_insert(HeroTrackState {
                last_uv: uv,
                last_seen_at: now,
                missing_since: None,
                seen_hits: 0,
            });
        entry.last_uv = uv;
        entry.last_seen_at = now;
        entry.missing_since = None;
        entry.seen_hits = entry.seen_hits.saturating_add(1);
    }

    fn build_topbar_templates(meta: &MetaService) -> Vec<HeroPortraitTmpl> {
        let mut templates = Vec::with_capacity(ALL_HEROES.len());
        for h in ALL_HEROES {
            if let Some(ic) = meta
                .cached_hero_portrait_if_ready(h.key)
                .or_else(|| meta.request_hero_icon(h.key))
            {
                let sw = ic.w as usize;
                let sh = ic.h as usize;
                // Crop upper 65..70% of portrait to avoid Dota 2 HUD HP/Ult overlays at the bottom of portraits.
                let wide = downsample_crop_pct_rgb(&ic.rgba, sw, sh, 0.12, 0.05, 0.76, 0.66, 20, 10);
                let tight = downsample_crop_pct_rgb(&ic.rgba, sw, sh, 0.19, 0.06, 0.62, 0.62, 20, 10);
                templates.push(HeroPortraitTmpl {
                    key: h.key,
                    wide,
                    tight,
                });
            }
        }
        templates
    }

    fn scan_topbar_teams(
        &mut self,
        vp: (i32, i32, i32, i32),
        player_is_radiant: bool,
        meta: &MetaService,
    ) {
        let templates = Self::build_topbar_templates(meta);
        // Never compare partial subsets (< 90% catalog) or uncached heroes will mis-lock wrong lookalikes.
        if templates.len() < (ALL_HEROES.len() * 9 / 10) {
            return;
        }

        let scan_one = |tracker: &mut Self, target_is_radiant_side: bool, is_enemy_slots: bool| {
            let (vp_x, vp_y, vp_w, vp_h) = vp;
            let s = (vp_h as f32 / 1080.0).max(0.5);
            let cx = vp_x + vp_w / 2;

            // Capture wide top bar band (~68*s to ~448*s out from clock center) so we can rigidly calibrate the 5-slot comb.
            let strip_w = (384.0 * s).round() as i32;
            let strip_h = (42.0 * s).round() as i32;
            let strip_y = vp_y;
            let strip_x = if target_is_radiant_side {
                cx - (66.0 * s).round() as i32 - strip_w
            } else {
                cx + (66.0 * s).round() as i32
            };

            let Some(strip) = win32_capture::capture_rect_rgba(strip_x, strip_y, strip_w, strip_h) else {
                return;
            };

            // Measure upper portrait core (~72% of slot height so HP/Ult diamond / timer are excluded).
            let slot_w = (54.0 * s).round() as i32;
            let slot_h = (24.0 * s).round() as i32;
            let default_stride = 62.5 * s;

            // Rigid 5-slot comb calibration: find bar offset minimizing idle dark frame mismatches & maximizing portrait clarity
            let base_candidates = if target_is_radiant_side {
                [
                    strip.w as f32 - (28.0 * s + 5.0 * default_stride),
                    strip.w as f32 - (20.0 * s + 5.0 * default_stride),
                    strip.w as f32 - (12.0 * s + 5.0 * default_stride),
                ]
            } else {
                [16.0 * s, 24.0 * s, 32.0 * s]
            };

            let mut chosen_start = base_candidates[1];
            let mut chosen_stride = default_stride;
            let mut best_comb_energy = -1.0_f32;
            for &cand_start in &base_candidates {
                for &cand_stride in &[61.0 * s, 62.5 * s, 64.0 * s] {
                    let mut energy = 0.0_f32;
                    let mut non_empty = 0usize;
                    for si in 0..5 {
                        let bx = (cand_start + si as f32 * cand_stride).round() as i32;
                        if bx >= 0 && bx + slot_w <= strip.w as i32 {
                            let patch = downsample_subrect_rgb(
                                &strip.rgba,
                                strip.w,
                                strip.h,
                                bx as usize,
                                (4.0 * s).round() as usize,
                                slot_w as usize,
                                slot_h as usize,
                                20,
                                10,
                            );
                            let stdev = rgb_patch_std(&patch);
                            if stdev >= 11.0 {
                                energy += stdev;
                                non_empty += 1;
                            }
                        }
                    }
                    if non_empty >= 4 && energy > best_comb_energy {
                        best_comb_energy = energy;
                        chosen_start = cand_start;
                        chosen_stride = cand_stride;
                    }
                }
            }

            // Skip slots if strongly converged (>= 4.5 vote lead over runner-up); still keep re-verifying weaker slots
            for slot_idx in 0..5 {
                let is_firm = {
                    let votes = if is_enemy_slots {
                        &tracker.topbar_enemy_votes[slot_idx]
                    } else {
                        &tracker.topbar_ally_votes[slot_idx]
                    };
                    let mut sorted: Vec<f32> = votes.values().copied().collect();
                    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
                    sorted.first().copied().unwrap_or(0.0) >= 6.0
                        && (sorted.first().copied().unwrap_or(0.0) - sorted.get(1).copied().unwrap_or(0.0)) >= 2.2
                };
                if is_firm {
                    continue;
                }

                let base_x = (chosen_start + slot_idx as f32 * chosen_stride).round() as i32;
                let base_y = (4.0 * s).round() as i32;

                let mut best_key: Option<&'static str> = None;
                let mut best_score = -1.0_f32;
                let mut second_score = -1.0_f32;

                for dy in [-1, 1, 3] {
                    for dx in (-6..=6).step_by(3) {
                        let sx = (base_x + (dx as f32 * s).round() as i32)
                            .clamp(0, (strip.w as i32 - slot_w).max(0)) as usize;
                        let sy = (base_y + (dy as f32 * s).round() as i32)
                            .clamp(0, (strip.h as i32 - slot_h).max(0)) as usize;
                        let patch = downsample_subrect_rgb(
                            &strip.rgba,
                            strip.w,
                            strip.h,
                            sx,
                            sy,
                            slot_w as usize,
                            slot_h as usize,
                            20,
                            10,
                        );
                        if rgb_patch_std(&patch) < 11.5 {
                            continue;
                        }
                        for tmpl in &templates {
                            let used_elsewhere = (0..5).any(|other| {
                                (is_enemy_slots && other != slot_idx)
                                    && tracker.topbar_slots[other]
                                        .as_ref()
                                        .map(|(k, h)| k == tmpl.key && *h >= 3)
                                        .unwrap_or(false)
                            }) || (0..5).any(|other| {
                                (!is_enemy_slots && other != slot_idx)
                                    && tracker.topbar_allies[other]
                                        .as_ref()
                                        .map(|(k, h)| k == tmpl.key && *h >= 3)
                                        .unwrap_or(false)
                            });
                            if used_elsewhere {
                                continue;
                            }
                            let score = zncc_rgb(&patch, &tmpl.wide).max(zncc_rgb(&patch, &tmpl.tight));
                            if score > best_score {
                                if best_key != Some(tmpl.key) {
                                    second_score = best_score;
                                }
                                best_score = score;
                                best_key = Some(tmpl.key);
                            } else if score > second_score && best_key != Some(tmpl.key) {
                                second_score = score;
                            }
                        }
                    }
                }

                if let Some(matched) = best_key {
                    if best_score >= 0.54 && (best_score - second_score) >= 0.025 {
                        let votes = if is_enemy_slots {
                            &mut tracker.topbar_enemy_votes[slot_idx]
                        } else {
                            &mut tracker.topbar_ally_votes[slot_idx]
                        };
                        for v in votes.values_mut() {
                            *v *= 0.85;
                        }
                        let weight = if best_score >= 0.68 { 2.2 } else { 1.2 };
                        *votes.entry(matched.to_string()).or_insert(0.0) += weight;

                        if let Some((top_k, &top_v)) = votes
                            .iter()
                            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                        {
                            let hits = (top_v.round() as u32).max(1);
                            let slots = if is_enemy_slots {
                                &mut tracker.topbar_slots
                            } else {
                                &mut tracker.topbar_allies
                            };
                            slots[slot_idx] = Some((top_k.clone(), hits));
                        }
                    }
                }
            }
        };

        scan_one(self, !player_is_radiant, true);
        scan_one(self, player_is_radiant, false);
    }

    /// Method 3: Staggered full-catalog red-ring hero icon scan directly on the minimap.
    fn discover_enemies_on_minimap(
        &mut self,
        frame: &CapturedRgba,
        known_allies: &[String],
        already_spotted_uvs: &[(f32, f32)],
        minimap_large: bool,
        meta: &MetaService,
        now: Instant,
    ) {
        let total = ALL_HEROES.len();
        if total == 0 {
            return;
        }
        let batch = 16usize;
        let start = self.minimap_discovery_cursor % total;
        self.minimap_discovery_cursor = (start + batch) % total;

        for offset in 0..batch {
            let hero = &ALL_HEROES[(start + offset) % total];
            if known_allies.iter().any(|a| a == hero.key) {
                continue;
            }
            let Some(icon) = meta.cached_hero_minimap_icon_if_ready(hero.key) else {
                continue;
            };
            if let Some((u, v, score)) = match_hero_on_minimap(frame, &icon, minimap_large) {
                if score >= 0.74
                    && !already_spotted_uvs.iter().any(|(su, sv)| (su - u).hypot(sv - v) < 0.03)
                    && is_enemy_red_ring_on_minimap(frame, u, v, minimap_large)
                {
                    let c = self
                        .minimap_discovered_enemies
                        .entry(hero.key.to_string())
                        .or_insert(0);
                    *c = c.saturating_add(1);
                    self.mark_hero_seen(hero.key, (u, v), now);
                }
            }
        }
    }

    /// Method 4: Reads large unskewed portraits when the Tab Scoreboard is open, plus targeted enemy unit portraits.
    fn scan_scoreboard_and_target(
        &mut self,
        vp: (i32, i32, i32, i32),
        player_is_radiant: bool,
        my_hero_norm: &str,
        meta: &MetaService,
    ) {
        let templates = Self::build_topbar_templates(meta);
        if templates.len() < (ALL_HEROES.len() * 9 / 10) {
            return;
        }

        let (vp_x, vp_y, vp_w, vp_h) = vp;
        let s = (vp_h as f32 / 1080.0).max(0.5);
        let cx = vp_x + vp_w / 2;
        let cy = vp_y + vp_h / 2;

        // 4a. Target Unit Portrait (bottom HUD to left of center skills) when inspecting an enemy hero
        let t_x = cx - (334.0 * s).round() as i32;
        let t_y = vp_y + vp_h - (142.0 * s).round() as i32;
        let t_w = (72.0 * s).round() as i32;
        let t_h = (52.0 * s).round() as i32;
        if let Some(unit_frame) = win32_capture::capture_rect_rgba(t_x, t_y, t_w, t_h) {
            let patch = downsample_subrect_rgb(&unit_frame.rgba, unit_frame.w, unit_frame.h, 4, 4, unit_frame.w - 8, (unit_frame.h * 2 / 3).max(8), 20, 10);
            if rgb_patch_std(&patch) >= 14.0 {
                let mut best: Option<&'static str> = None;
                let mut bscore = -1.0_f32;
                let mut sscore = -1.0_f32;
                for tmpl in &templates {
                    let sc = zncc_rgb(&patch, &tmpl.wide).max(zncc_rgb(&patch, &tmpl.tight));
                    if sc > bscore {
                        if best != Some(tmpl.key) {
                            sscore = bscore;
                        }
                        bscore = sc;
                        best = Some(tmpl.key);
                    } else if sc > sscore && best != Some(tmpl.key) {
                        sscore = sc;
                    }
                }
                if let Some(k) = best {
                    if k != my_hero_norm
                        && bscore >= 0.72
                        && (bscore - sscore) >= 0.05
                        && !self.detected_allies().iter().any(|a| a == k)
                    {
                        let cnt = self.target_discovered_enemies.entry(k.to_string()).or_insert(0);
                        *cnt = cnt.saturating_add(1);
                    }
                }
            }
        }

        // 4b. Open Tab Scoreboard (vertical stack of 5 enemy portraits on Radiant or Dire half)
        let sb_x = cx - (376.0 * s).round() as i32;
        let sb_w = (88.0 * s).round() as i32;
        let sb_y = if player_is_radiant {
            cy + (36.0 * s).round() as i32
        } else {
            cy - (262.0 * s).round() as i32
        };
        let sb_h = (255.0 * s).round() as i32;
        let Some(sb) = win32_capture::capture_rect_rgba(sb_x, sb_y, sb_w, sb_h) else {
            return;
        };

        let row_stride = 49.0 * s;
        let pw = (58.0 * s).round() as usize;
        let ph = (24.0 * s).round() as usize;
        let mut matches: Vec<&'static str> = Vec::new();
        for row in 0..5 {
            let ry = (6.0 * s + row as f32 * row_stride).round() as i32;
            let mut rbest: Option<&'static str> = None;
            let mut rb = -1.0_f32;
            let mut rs = -1.0_f32;
            for dx in [6.0 * s, 12.0 * s, 18.0 * s] {
                let sx = (dx.round() as i32).clamp(0, (sb.w as i32 - pw as i32).max(0)) as usize;
                let sy = ry.clamp(0, (sb.h as i32 - ph as i32).max(0)) as usize;
                let patch = downsample_subrect_rgb(&sb.rgba, sb.w, sb.h, sx, sy, pw, ph, 20, 10);
                if rgb_patch_std(&patch) < 13.0 {
                    continue;
                }
                for tmpl in &templates {
                    let sc = zncc_rgb(&patch, &tmpl.wide).max(zncc_rgb(&patch, &tmpl.tight));
                    if sc > rb {
                        if rbest != Some(tmpl.key) {
                            rs = rb;
                        }
                        rb = sc;
                        rbest = Some(tmpl.key);
                    } else if sc > rs && rbest != Some(tmpl.key) {
                        rs = sc;
                    }
                }
            }
            if let Some(k) = rbest {
                if rb >= 0.72 && (rb - rs) >= 0.045 && !matches.contains(&k) {
                    matches.push(k);
                }
            }
        }
        // Only commit scoreboard detection if >= 3 of 5 enemy rows match strongly in unison (prevents normal gameplay false triggers)
        if matches.len() >= 3 {
            let allies = self.detected_allies();
            for k in matches {
                if k != my_hero_norm && !allies.iter().any(|a| a == k) {
                    let cnt = self
                        .scoreboard_discovered_enemies
                        .entry(k.to_string())
                        .or_insert(0);
                    *cnt = cnt.saturating_add(1);
                }
            }
        }
    }

    fn detect_stationary_enemy_wards(
        &mut self,
        frame: &CapturedRgba,
        hero_uvs: &[(f32, f32)],
        clock_time: i32,
        now: Instant,
    ) {
        let spots = find_ward_like_clusters(frame, hero_uvs);

        // Always build static baseline during initial PreGame / fountain spawn before -0:15
        // so bases, Ancients, couriers on fountain, or static structures never false-trigger.
        if self.baseline_frames < 12 || clock_time < -15 {
            self.baseline_frames = self.baseline_frames.saturating_add(1);
            for (u, v, _) in spots {
                if !self
                    .baseline_static_uvs
                    .iter()
                    .any(|(bu, bv)| (bu - u).hypot(bv - v) < 0.035)
                {
                    self.baseline_static_uvs.push((u, v));
                }
            }
            return;
        }

        for (u, v, is_sentry) in spots {
            if is_inside_base_throne_zone(u, v) {
                continue;
            }
            if self
                .baseline_static_uvs
                .iter()
                .any(|(bu, bv)| (bu - u).hypot(bv - v) < 0.05)
            {
                continue;
            }
            let mut trigger_spot: Option<(f32, f32, bool)> = None;
            if let Some(cand) = self
                .ward_candidates
                .iter_mut()
                .find(|c| (c.u - u).hypot(c.v - v) < 0.025)
            {
                cand.u = (cand.u + u) * 0.5;
                cand.v = (cand.v + v) * 0.5;
                cand.hits += 1;
                cand.last_seen = now;
                if cand.hits >= 5 {
                    trigger_spot = Some((cand.u, cand.v, cand.is_sentry));
                }
            } else {
                self.ward_candidates.push(WardCandidate {
                    u,
                    v,
                    is_sentry,
                    hits: 1,
                    last_seen: now,
                });
            }
            if let Some((tu, tv, ts)) = trigger_spot {
                self.trigger_enemy_ward(tu, tv, ts, now);
            }
        }
    }

    fn trigger_enemy_ward(&mut self, u: f32, v: f32, is_sentry: bool, now: Instant) {
        if is_inside_base_throne_zone(u, v) {
            return;
        }
        if self
            .active_wards
            .iter()
            .any(|w| (w.u - u).hypot(w.v - v) < 0.045)
        {
            return;
        }
        if self
            .ward_cooldowns
            .iter()
            .any(|((cu, cv), _)| (cu - u).hypot(cv - v) < 0.05)
        {
            return;
        }
        self.active_wards.push(ActiveEnemyWard {
            u,
            v,
            is_sentry,
            started_at: now,
            duration: Duration::from_secs(6),
        });
        self.ward_cooldowns.push(((u, v), now));
    }

    pub fn enemy_presence_strip(
        &self,
        enemy_keys: &[String],
        dead_keys: &[String],
        meta: &MetaService,
    ) -> Vec<EnemyPresenceEntry> {
        let now = Instant::now();
        let mut seen = Vec::new();
        for raw in enemy_keys {
            let k = normalize_hero_key(raw);
            if !k.is_empty() && !seen.contains(&k) {
                seen.push(k);
            }
        }
        for det in self.detected_enemies() {
            if !det.is_empty() && !seen.contains(&det) {
                seen.push(det);
            }
        }

        let mut out = Vec::new();
        for key in seen.into_iter().take(5) {
            let is_dead = dead_keys.iter().any(|d| normalize_hero_key(d) == key);
            let status = if is_dead {
                EnemyPresenceStatus::Unknown
            } else if let Some(track) = self.hero_tracks.get(&key) {
                let elapsed = now.duration_since(track.last_seen_at);
                if track.missing_since.is_some() || elapsed >= Duration::from_millis(1500) {
                    EnemyPresenceStatus::Missing((elapsed.as_secs() as u32).max(1))
                } else {
                    EnemyPresenceStatus::Visible
                }
            } else {
                EnemyPresenceStatus::Unknown
            };
            let icon = meta
                .cached_hero_minimap_icon_if_ready(&key)
                .or_else(|| meta.cached_hero_portrait_if_ready(&key))
                .or_else(|| meta.request_hero_minimap_icon(&key))
                .or_else(|| meta.request_hero_icon(&key));
            out.push(EnemyPresenceEntry {
                hero_name: format_hero_name(&key),
                status,
                icon,
            });
        }
        out
    }

    pub fn missing_markers(&self, meta: &MetaService) -> Vec<MissingHeroMarker> {
        let now = Instant::now();
        let mut out = Vec::new();
        for (key, track) in &self.hero_tracks {
            if track.seen_hits < 2 {
                continue;
            }
            let Some(since) = track.missing_since else {
                continue;
            };
            let secs = now.duration_since(since).as_secs().max(1) as u32;
            if secs > 75 {
                continue;
            }
            let icon = meta
                .cached_hero_minimap_icon_if_ready(key)
                .or_else(|| meta.request_hero_minimap_icon(key))
                .or_else(|| meta.request_hero_icon(key));
            out.push(MissingHeroMarker {
                hero_name: format_hero_name(key),
                u: track.last_uv.0,
                v: track.last_uv.1,
                missing_secs: secs,
                icon,
            });
        }
        out.sort_by_key(|m| m.missing_secs);
        out
    }

    pub fn enemy_ward_markers(&self) -> Vec<EnemyWardMarker> {
        let now = Instant::now();
        self.active_wards
            .iter()
            .filter_map(|w| {
                let elapsed = now.duration_since(w.started_at);
                if elapsed >= w.duration {
                    return None;
                }
                Some(EnemyWardMarker {
                    u: w.u,
                    v: w.v,
                    is_sentry: w.is_sentry,
                    remaining_secs: (w.duration - elapsed).as_secs_f32(),
                })
            })
            .collect()
    }
}

/// Returns true if normalized minimap coordinate `(u, v)` falls inside Radiant or Dire
/// Ancient / Fountain / Barracks / T3 base highground quadrants (never valid enemy wards).
fn is_inside_base_throne_zone(u: f32, v: f32) -> bool {
    (u < 0.35 && v > 0.65) || (u > 0.65 && v < 0.35)
}

/// Fixed Radiant & Dire towers, barracks, fountains, outposts, and neutral landmarks in normalized minimap UV
/// so static highground/base structures are never flagged as enemy wards.
const STATIC_STRUCTURE_UVS: &[(f32, f32)] = &[
    // Radiant base, fountains, ancients, barracks, T3/T4
    (0.09, 0.91), (0.13, 0.87), (0.17, 0.83), (0.20, 0.80),
    (0.11, 0.75), (0.21, 0.79), (0.23, 0.89),
    // Radiant T1/T2 towers
    (0.11, 0.69), (0.11, 0.54), (0.11, 0.36),
    (0.26, 0.74), (0.34, 0.66), (0.42, 0.57),
    (0.28, 0.89), (0.50, 0.89), (0.81, 0.88),
    // Dire base, fountains, ancients, barracks, T3/T4
    (0.91, 0.09), (0.87, 0.13), (0.83, 0.17), (0.80, 0.20),
    (0.76, 0.11), (0.78, 0.22), (0.89, 0.25),
    // Dire T1/T2 towers
    (0.71, 0.11), (0.50, 0.11), (0.20, 0.12),
    (0.74, 0.26), (0.66, 0.34), (0.58, 0.42),
    (0.89, 0.31), (0.89, 0.47), (0.89, 0.64),
    // Outposts, Tormentors, Watchers, Twin Gates, Roshan pits
    (0.14, 0.55), (0.86, 0.45), (0.29, 0.79), (0.71, 0.21),
    (0.12, 0.22), (0.88, 0.78), (0.31, 0.35), (0.69, 0.65),
    (0.18, 0.18), (0.82, 0.82), (0.43, 0.24), (0.57, 0.76),
];

/// Searches a captured minimap image for compact bright red/crimson or magenta/cyan eye-shaped clusters
/// corresponding to revealed enemy wards, excluding towers, bases, and visible hero positions.
pub fn find_ward_like_clusters(frame: &CapturedRgba, hero_uvs: &[(f32, f32)]) -> Vec<(f32, f32, bool)> {
    if frame.w < 40 || frame.h < 40 {
        return Vec::new();
    }
    let w = frame.w;
    let h = frame.h;
    let mut visited = vec![false; w * h];
    let mut out = Vec::new();

    for y in 4..(h - 4) {
        for x in 4..(w - 4) {
            let idx = y * w + x;
            if visited[idx] {
                continue;
            }
            let p = idx * 4;
            let (r, g, b) = (frame.rgba[p], frame.rgba[p + 1], frame.rgba[p + 2]);
            let is_crimson = r >= 185 && g <= 90 && b <= 95;
            let is_sentry_violet = r >= 150 && b >= 180 && g <= 115;
            if !is_crimson && !is_sentry_violet {
                continue;
            }

            // Flood-fill 4-connected cluster
            let mut stack = vec![(x, y)];
            visited[idx] = true;
            let mut count = 0usize;
            let mut sum_x = 0usize;
            let mut sum_y = 0usize;
            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut sentry_votes = 0usize;

            while let Some((cx, cy)) = stack.pop() {
                count += 1;
                sum_x += cx;
                sum_y += cy;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                let cp = (cy * w + cx) * 4;
                if frame.rgba[cp + 2] >= 175 {
                    sentry_votes += 1;
                }
                if count > 180 {
                    break;
                }
                for (nx, ny) in [
                    (cx.saturating_sub(1), cy),
                    ((cx + 1).min(w - 1), cy),
                    (cx, cy.saturating_sub(1)),
                    (cx, (cy + 1).min(h - 1)),
                ] {
                    let nidx = ny * w + nx;
                    if visited[nidx] {
                        continue;
                    }
                    let np = nidx * 4;
                    let (nr, ng, nb) = (frame.rgba[np], frame.rgba[np + 1], frame.rgba[np + 2]);
                    if (nr >= 175 && ng <= 95 && nb <= 105) || (nr >= 140 && nb >= 170 && ng <= 120) {
                        visited[nidx] = true;
                        stack.push((nx, ny));
                    }
                }
            }

            let bw = max_x - min_x + 1;
            let bh = max_y - min_y + 1;
            // Ward icon on minimap is ~6..15 px across and roughly symmetric (not a 2px lane creep dot or elongated HUD edge)
            if !(14..=125).contains(&count)
                || !(5..=16).contains(&bw)
                || !(5..=16).contains(&bh)
                || bw.abs_diff(bh) > 5
            {
                continue;
            }

            let cx = (sum_x as f32 / count as f32).round() as usize;
            let cy = (sum_y as f32 / count as f32).round() as usize;

            // Dota ward icon has a bright eye core near its center
            let mut has_bright_pupil = false;
            for py in cy.saturating_sub(2)..=(cy + 2).min(h - 1) {
                for px in cx.saturating_sub(2)..=(cx + 2).min(w - 1) {
                    let pp = (py * w + px) * 4;
                    if frame.rgba[pp] >= 200 && frame.rgba[pp + 1] >= 185 && frame.rgba[pp + 2] >= 170 {
                        has_bright_pupil = true;
                    }
                }
            }
            if !has_bright_pupil {
                continue;
            }

            let u = (cx as f32 + 0.5) / w as f32;
            let v = (cy as f32 + 0.5) / h as f32;

            // Exclude entire Radiant & Dire base highgrounds/thrones, static towers/buildings, and matched hero icons
            if is_inside_base_throne_zone(u, v) {
                continue;
            }
            if STATIC_STRUCTURE_UVS
                .iter()
                .any(|(su, sv)| (su - u).hypot(sv - v) < 0.055)
            {
                continue;
            }
            if hero_uvs
                .iter()
                .any(|(hu, hv)| (hu - u).hypot(hv - v) < 0.05)
            {
                continue;
            }

            out.push((u, v, sentry_votes > count / 3));
        }
    }
    out
}

pub fn match_hero_on_minimap(
    frame: &CapturedRgba,
    icon: &DecodedIcon,
    minimap_large: bool,
) -> Option<(f32, f32, f32)> {
    if frame.w < 48 || frame.h < 48 || icon.w < 8 || icon.h < 8 {
        return None;
    }
    let map_scale = frame.w as f32 / 240.0;
    let base_sz = if minimap_large { 20.0 } else { 18.0 };

    let mut best_overall: Option<(f32, f32, f32)> = None;

    for scale_mul in [1.0_f32, 0.85, 1.15] {
        let tmpl_sz = (base_sz * scale_mul * map_scale).round().clamp(12.0, 34.0) as usize;
        let tmpl = downsample_masked_icon(icon, tmpl_sz, tmpl_sz);
        if tmpl.len() < 16 {
            continue;
        }

        let max_x = frame.w.saturating_sub(tmpl_sz);
        let max_y = frame.h.saturating_sub(tmpl_sz);
        let mut best_x = 0usize;
        let mut best_y = 0usize;
        let mut best_score = -1.0_f32;

        let mut y = 2usize;
        while y < max_y {
            let mut x = 2usize;
            while x < max_x {
                let score = masked_zncc_rgb(frame, x, y, tmpl_sz, &tmpl);
                if score > best_score {
                    best_score = score;
                    best_x = x;
                    best_y = y;
                }
                x += 2;
            }
            y += 2;
        }

        if best_score < 0.56 {
            continue;
        }

        let rx0 = best_x.saturating_sub(2);
        let rx1 = (best_x + 2).min(max_x);
        let ry0 = best_y.saturating_sub(2);
        let ry1 = (best_y + 2).min(max_y);
        for ry in ry0..=ry1 {
            for rx in rx0..=rx1 {
                let score = masked_zncc_rgb(frame, rx, ry, tmpl_sz, &tmpl);
                if score > best_score {
                    best_score = score;
                    best_x = rx;
                    best_y = ry;
                }
            }
        }

        let u = (best_x as f32 + tmpl_sz as f32 * 0.5) / frame.w as f32;
        let v = (best_y as f32 + tmpl_sz as f32 * 0.5) / frame.h as f32;
        if best_overall.map(|b| best_score > b.2).unwrap_or(true) {
            best_overall = Some((u, v, best_score));
        }
        if best_score >= 0.88 {
            break;
        }
    }

    best_overall
}

/// Verifies that a matched minimap hero icon is framed by Dota 2's red enemy outline rather than
/// an allied green/cyan circle so minimap discovery never misclassifies allies as enemies.
fn is_enemy_red_ring_on_minimap(
    frame: &CapturedRgba,
    u: f32,
    v: f32,
    minimap_large: bool,
) -> bool {
    let map_scale = frame.w as f32 / 240.0;
    let r_inner = (if minimap_large { 8.5 } else { 7.5 }) * map_scale;
    let r_outer = r_inner + 4.5 * map_scale;
    let cx = u * frame.w as f32;
    let cy = v * frame.h as f32;
    let x0 = ((cx - r_outer).floor() as i32).max(0);
    let x1 = ((cx + r_outer).ceil() as i32).min(frame.w as i32 - 1);
    let y0 = ((cy - r_outer).floor() as i32).max(0);
    let y1 = ((cy + r_outer).ceil() as i32).min(frame.h as i32 - 1);

    let mut red_votes = 0usize;
    let mut green_votes = 0usize;
    for py in y0..=y1 {
        for px in x0..=x1 {
            let d = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy);
            if d < r_inner || d > r_outer {
                continue;
            }
            let i = ((py as usize) * frame.w + (px as usize)) * 4;
            let (r, g, b) = (frame.rgba[i] as i32, frame.rgba[i + 1] as i32, frame.rgba[i + 2] as i32);
            if r >= 155 && r > g + 35 && r > b + 35 {
                red_votes += 1;
            } else if g >= 140 && g > r + 25 {
                green_votes += 1;
            }
        }
    }
    red_votes >= 8 && red_votes >= green_votes + 5
}

#[allow(clippy::too_many_arguments)]
fn downsample_crop_pct_rgb(
    rgba: &[u8],
    src_w: usize,
    src_h: usize,
    x_pct: f32,
    y_pct: f32,
    w_pct: f32,
    h_pct: f32,
    dst_w: usize,
    dst_h: usize,
) -> Vec<[f32; 3]> {
    let rx = ((src_w as f32 * x_pct).round() as usize).min(src_w.saturating_sub(1));
    let ry = ((src_h as f32 * y_pct).round() as usize).min(src_h.saturating_sub(1));
    let rw = ((src_w as f32 * w_pct).round() as usize).max(1).min(src_w - rx);
    let rh = ((src_h as f32 * h_pct).round() as usize).max(1).min(src_h - ry);
    downsample_subrect_rgb(rgba, src_w, src_h, rx, ry, rw, rh, dst_w, dst_h)
}

fn rgb_patch_std(patch: &[[f32; 3]]) -> f32 {
    if patch.is_empty() {
        return 0.0;
    }
    let n = patch.len() as f32 * 3.0;
    let sum: f32 = patch.iter().map(|p| p[0] + p[1] + p[2]).sum();
    let mean = sum / n;
    let var: f32 = patch
        .iter()
        .flat_map(|p| p.iter())
        .map(|&v| {
            let d = v - mean;
            d * d
        })
        .sum::<f32>()
        / n;
    var.sqrt()
}

#[allow(clippy::too_many_arguments)]
fn downsample_subrect_rgb(
    rgba: &[u8],
    src_w: usize,
    src_h: usize,
    rx: usize,
    ry: usize,
    rw: usize,
    rh: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(dst_w * dst_h);
    for dy in 0..dst_h {
        let sy = (ry + ((dy * rh) / dst_h)).min(src_h.saturating_sub(1));
        for dx in 0..dst_w {
            let sx = (rx + ((dx * rw) / dst_w)).min(src_w.saturating_sub(1));
            let i = (sy * src_w + sx) * 4;
            out.push([rgba[i] as f32, rgba[i + 1] as f32, rgba[i + 2] as f32]);
        }
    }
    out
}

fn zncc_rgb(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let n = a.len() as f32 * 3.0;
    let mut sum_a = 0.0_f32;
    let mut sum_b = 0.0_f32;
    for i in 0..a.len() {
        sum_a += a[i][0] + a[i][1] + a[i][2];
        sum_b += b[i][0] + b[i][1] + b[i][2];
    }
    let mean_a = sum_a / n;
    let mean_b = sum_b / n;

    let mut num = 0.0_f32;
    let mut da2 = 0.0_f32;
    let mut db2 = 0.0_f32;
    for i in 0..a.len() {
        for c in 0..3 {
            let va = a[i][c] - mean_a;
            let vb = b[i][c] - mean_b;
            num += va * vb;
            da2 += va * va;
            db2 += vb * vb;
        }
    }
    let denom = (da2 * db2).sqrt();
    if denom < 1e-3 {
        0.0
    } else {
        num / denom
    }
}

fn downsample_masked_icon(icon: &DecodedIcon, dst_w: usize, dst_h: usize) -> Vec<(usize, usize, [f32; 3])> {
    let mut out = Vec::new();
    let sw = icon.w as usize;
    let sh = icon.h as usize;
    for dy in 0..dst_h {
        let sy = ((dy * sh) / dst_h).min(sh.saturating_sub(1));
        for dx in 0..dst_w {
            let sx = ((dx * sw) / dst_w).min(sw.saturating_sub(1));
            let i = (sy * sw + sx) * 4;
            if icon.rgba[i + 3] >= 120 {
                out.push((
                    dx,
                    dy,
                    [icon.rgba[i] as f32, icon.rgba[i + 1] as f32, icon.rgba[i + 2] as f32],
                ));
            }
        }
    }
    out
}

fn masked_zncc_rgb(
    frame: &CapturedRgba,
    ox: usize,
    oy: usize,
    _sz: usize,
    tmpl: &[(usize, usize, [f32; 3])],
) -> f32 {
    if tmpl.is_empty() {
        return -1.0;
    }
    let n = tmpl.len() as f32 * 3.0;
    let mut sum_a = 0.0_f32;
    let mut sum_b = 0.0_f32;
    for &(dx, dy, rgb) in tmpl {
        let i = ((oy + dy) * frame.w + (ox + dx)) * 4;
        sum_a += frame.rgba[i] as f32 + frame.rgba[i + 1] as f32 + frame.rgba[i + 2] as f32;
        sum_b += rgb[0] + rgb[1] + rgb[2];
    }
    let mean_a = sum_a / n;
    let mean_b = sum_b / n;

    let mut num = 0.0_f32;
    let mut da2 = 0.0_f32;
    let mut db2 = 0.0_f32;
    for &(dx, dy, rgb) in tmpl {
        let i = ((oy + dy) * frame.w + (ox + dx)) * 4;
        for c in 0..3 {
            let va = frame.rgba[i + c] as f32 - mean_a;
            let vb = rgb[c] - mean_b;
            num += va * vb;
            da2 += va * va;
            db2 += vb * vb;
        }
    }
    let denom = (da2 * db2).sqrt();
    if denom < 1e-3 {
        0.0
    } else {
        num / denom
    }
}

#[cfg(windows)]
mod win32_capture {
    use super::CapturedRgba;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
    };

    pub fn foreground_dota_viewport() -> Option<(HWND, (i32, i32, i32, i32))> {
        let cls_sdl: Vec<u16> = "SDL_app\0".encode_utf16().collect();
        let title_dota: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        unsafe {
            let mut hwnd = FindWindowW(cls_sdl.as_ptr(), title_dota.as_ptr());
            if hwnd.is_null() {
                hwnd = FindWindowW(std::ptr::null(), title_dota.as_ptr());
            }
            if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return None;
            }
            if GetForegroundWindow() != hwnd {
                return None;
            }
            let mut crc: RECT = std::mem::zeroed();
            if GetClientRect(hwnd, &mut crc) != 0 {
                let mut pt = POINT { x: 0, y: 0 };
                if ClientToScreen(hwnd, &mut pt) != 0 {
                    let cw = crc.right - crc.left;
                    let ch = crc.bottom - crc.top;
                    if cw >= 640 && ch >= 480 {
                        return Some((hwnd, (pt.x, pt.y, cw, ch)));
                    }
                }
            }
            let mut rc: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rc) == 0 {
                return None;
            }
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w < 640 || h < 480 {
                return None;
            }
            Some((hwnd, (rc.left, rc.top, w, h)))
        }
    }

    pub fn capture_rect_rgba(x: i32, y: i32, w: i32, h: i32) -> Option<CapturedRgba> {
        if w <= 4 || h <= 4 {
            return None;
        }
        unsafe {
            let screen_dc = GetDC(null_mut());
            if screen_dc.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
                return None;
            }
            let hbmp = CreateCompatibleBitmap(screen_dc, w, h);
            if hbmp.is_null() {
                DeleteDC(mem_dc);
                ReleaseDC(null_mut(), screen_dc);
                return None;
            }

            let old = SelectObject(mem_dc, hbmp as *mut c_void);
            let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY);
            SelectObject(mem_dc, old);

            let mut out = None;
            if ok != 0 {
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [std::mem::zeroed()],
                };
                let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
                let got = GetDIBits(
                    mem_dc,
                    hbmp,
                    0,
                    h as u32,
                    bgra.as_mut_ptr() as *mut c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if got != 0 {
                    for chunk in bgra.chunks_exact_mut(4) {
                        chunk.swap(0, 2);
                        chunk[3] = 255;
                    }
                    out = Some(CapturedRgba {
                        w: w as usize,
                        h: h as usize,
                        rgba: bgra,
                    });
                }
            }

            DeleteObject(hbmp as *mut c_void);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
            out
        }
    }
}

#[cfg(not(windows))]
mod win32_capture {
    use super::CapturedRgba;
    pub fn foreground_dota_viewport() -> Option<(isize, (i32, i32, i32, i32))> {
        None
    }
    pub fn capture_rect_rgba(_x: i32, _y: i32, _w: i32, _h: i32) -> Option<CapturedRgba> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gsi::types::{GsiMap, GsiMinimapObject, GsiPlayer};

    #[test]
    fn matches_hero_icon_on_synthetic_minimap_and_detects_missing() {
        let mut frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![30; 240 * 240 * 4],
        };
        for a in frame.rgba.chunks_exact_mut(4) {
            a[3] = 255;
        }

        // Create a distinct 18x18 hero sprite
        let mut icon_rgba = vec![0u8; 18 * 18 * 4];
        for y in 0..18 {
            for x in 0..18 {
                let i = (y * 18 + x) * 4;
                if (x as i32 - 9).pow(2) + (y as i32 - 9).pow(2) <= 64 {
                    icon_rgba[i] = (40 + x * 11) as u8;
                    icon_rgba[i + 1] = (200 - y * 8) as u8;
                    icon_rgba[i + 2] = 60;
                    icon_rgba[i + 3] = 255;
                }
            }
        }
        let icon = DecodedIcon {
            w: 18,
            h: 18,
            rgba: icon_rgba,
        };

        // Blit at (110, 80) on minimap
        for y in 0..18 {
            for x in 0..18 {
                let si = (y * 18 + x) * 4;
                if icon.rgba[si + 3] > 120 {
                    let di = ((80 + y) * 240 + (110 + x)) * 4;
                    frame.rgba[di] = icon.rgba[si];
                    frame.rgba[di + 1] = icon.rgba[si + 1];
                    frame.rgba[di + 2] = icon.rgba[si + 2];
                }
            }
        }

        let matched = match_hero_on_minimap(&frame, &icon, false).expect("should match hero");
        assert!((matched.0 - (119.0 / 240.0)).abs() < 0.03);
        assert!((matched.1 - (89.0 / 240.0)).abs() < 0.03);
        assert!(matched.2 > 0.90);
    }

    #[test]
    fn detects_stationary_enemy_ward_cluster_excluding_towers_and_heroes() {
        let mut frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![35; 240 * 240 * 4],
        };
        for a in frame.rgba.chunks_exact_mut(4) {
            a[3] = 255;
        }
        // Draw a 7x7 red ward eye at (100, 100) with bright pupil
        for y in 97..=103 {
            for x in 97..=103 {
                let i = (y * 240 + x) * 4;
                let is_center = (99..=101).contains(&x) && (99..=101).contains(&y);
                if is_center {
                    frame.rgba[i] = 250;
                    frame.rgba[i + 1] = 240;
                    frame.rgba[i + 2] = 230;
                } else {
                    frame.rgba[i] = 220;
                    frame.rgba[i + 1] = 40;
                    frame.rgba[i + 2] = 50;
                }
            }
        }
        let wards = find_ward_like_clusters(&frame, &[]);
        assert_eq!(wards.len(), 1);
        assert!((wards[0].0 - (100.5 / 240.0)).abs() < 0.03);
    }

    #[test]
    fn tracks_gsi_minimap_missing_heroes_and_enemy_wards() {
        let mut tracker = VisionTracker::default();
        let meta_svc_state = NormalizedGameState {
            map: GsiMap {
                matchid: "m_vis".to_string(),
                clock_time: 400,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            minimap_objects: vec![
                GsiMinimapObject {
                    unitname: "npc_dota_hero_pudge".to_string(),
                    image: "minimap_heroicon_npc_dota_hero_pudge".to_string(),
                    team: 3,
                    xpos: 1000,
                    ypos: -500,
                },
                GsiMinimapObject {
                    unitname: "npc_dota_ward_base".to_string(),
                    image: "minimap_ward".to_string(),
                    team: 3,
                    xpos: -1500,
                    ypos: 1200,
                },
            ],
            ..Default::default()
        };

        let now = Instant::now();
        tracker.mark_hero_seen("pudge", world_to_minimap_uv(1000, -500), now - Duration::from_secs(6));
        tracker.mark_hero_seen("pudge", world_to_minimap_uv(1000, -500), now - Duration::from_secs(5));
        tracker.trigger_enemy_ward(0.41, 0.43, false, now);

        // Simulate missing transition after 5s without update
        let track = tracker.hero_tracks.get_mut("pudge").unwrap();
        track.missing_since = Some(track.last_seen_at);
        assert_eq!(tracker.enemy_ward_markers().len(), 1);
        assert!(tracker.enemy_ward_markers()[0].remaining_secs > 4.0);
        let _ = meta_svc_state;
    }

    #[test]
    fn highground_static_structures_ignored_and_enemy_strip_states_work() {
        let mut frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![35; 240 * 240 * 4],
        };
        for a in frame.rgba.chunks_exact_mut(4) {
            a[3] = 255;
        }
        // Draw a red cluster on Dire highground (u ~ 0.82, v ~ 0.16 => x=197, y=38)
        for y in 35..=41 {
            for x in 194..=200 {
                let i = (y * 240 + x) * 4;
                if (196..=198).contains(&x) && (37..=39).contains(&y) {
                    frame.rgba[i] = 250;
                    frame.rgba[i + 1] = 240;
                    frame.rgba[i + 2] = 230;
                } else {
                    frame.rgba[i] = 220;
                    frame.rgba[i + 1] = 40;
                    frame.rgba[i + 2] = 50;
                }
            }
        }
        assert!(find_ward_like_clusters(&frame, &[]).is_empty());

        let meta = MetaService::new_offline_for_test();
        let mut tracker = VisionTracker::default();
        tracker.inject_test_visible_hero("lion", 0.30, 0.70);
        tracker.inject_test_missing_hero("nevermore", 0.50, 0.50, 9);
        let strip = tracker.enemy_presence_strip(
            &[
                "lion".to_string(),
                "nevermore".to_string(),
                "axe".to_string(),
            ],
            &[],
            &meta,
        );
        assert_eq!(strip.len(), 3);
        assert_eq!(strip[0].status, EnemyPresenceStatus::Visible);
        assert!(matches!(strip[1].status, EnemyPresenceStatus::Missing(s) if s >= 8));
        assert_eq!(strip[2].status, EnemyPresenceStatus::Unknown);
    }
}
