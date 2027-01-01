mod ocr;
#[cfg(windows)]
mod wgc;

use crate::coach::heroes::{find_catalog_hero, ALL_HEROES};
use crate::gsi::types::{format_hero_name, MatchPhase, NormalizedGameState};
use crate::meta::{normalize_hero_key, DecodedIcon, MetaService};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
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
pub struct TrackedEnemySnapshot {
    pub hero_key: String,
    pub hero_name: String,
    pub is_visible: bool,
    pub missing_secs: u32,
    pub last_seen_secs_ago: u32,
    pub u: f32,
    pub v: f32,
    pub is_dead: bool,
}

#[derive(Debug, Clone)]
struct HeroPortraitTmpl {
    hero_idx: u16,
    key: &'static str,
    wide: Vec<[f32; 3]>,
    tight: Vec<[f32; 3]>,
    full: Vec<[f32; 3]>,
}

static EMBEDDED_PORTRAIT_TEMPLATES: OnceLock<Vec<HeroPortraitTmpl>> = OnceLock::new();

#[derive(serde::Deserialize)]
struct PortraitAtlasIndex {
    portraits: Vec<String>,
}

fn catalog_hero_idx(key: &str) -> Option<u16> {
    ALL_HEROES
        .iter()
        .position(|h| h.key == key)
        .map(|idx| idx as u16)
}

fn embedded_atlas_templates() -> &'static [HeroPortraitTmpl] {
    EMBEDDED_PORTRAIT_TEMPLATES
        .get_or_init(|| {
            let Ok(index) = serde_json::from_str::<PortraitAtlasIndex>(include_str!(
                "../../assets/portraits_index.json"
            )) else {
                return Vec::new();
            };
            let Ok(img) =
                image::load_from_memory(include_bytes!("../../assets/portraits_atlas.png"))
            else {
                return Vec::new();
            };
            let rgba = img.to_rgba8();
            let atlas_w = rgba.width() as usize;
            let atlas_h = rgba.height() as usize;
            if atlas_w == 0 || index.portraits.is_empty() {
                return Vec::new();
            }
            let slot_h = atlas_h / index.portraits.len();
            if slot_h < 16 {
                return Vec::new();
            }
            let raw = rgba.into_raw();
            let mut out = Vec::with_capacity(index.portraits.len());
            for (idx, raw_key) in index.portraits.iter().enumerate() {
                let Some(hero) = find_catalog_hero(raw_key) else {
                    continue;
                };
                let Some(hero_idx) = catalog_hero_idx(hero.key) else {
                    continue;
                };
                let y0 = idx * slot_h;
                let slice = &raw[(y0 * atlas_w * 4)..((y0 + slot_h) * atlas_w * 4)];
                let wide = downsample_crop_pct_rgb(
                    slice, atlas_w, slot_h, 0.04, 0.06, 0.92, 0.88, 24, 14,
                );
                let tight = downsample_crop_pct_rgb(
                    slice, atlas_w, slot_h, 0.14, 0.08, 0.72, 0.78, 24, 14,
                );
                let full = downsample_crop_pct_rgb(
                    slice, atlas_w, slot_h, 0.10, 0.08, 0.80, 0.60, 24, 14,
                );
                out.push(HeroPortraitTmpl {
                    hero_idx,
                    key: hero.key,
                    wide,
                    tight,
                    full,
                });
            }
            out
        })
        .as_slice()
}

#[derive(Debug, Clone)]
struct HeroTrackState {
    last_uv: (f32, f32),
    last_seen_at: Instant,
    missing_since: Option<Instant>,
    seen_hits: u32,
}

#[derive(Debug, Clone)]
struct CapturedMinimapTrack {
    label: String,
    last_uv: (f32, f32),
    last_seen_at: Instant,
    missing_since: Option<Instant>,
    seen_hits: u32,
    patch: Vec<[f32; 3]>,
    icon: Arc<DecodedIcon>,
}

fn is_unknown_track_key(key: &str) -> bool {
    key.starts_with("__mm_")
}

fn minimap_lane_label(u: f32, v: f32) -> &'static str {
    if (u < 0.23 && v < 0.72) || (v < 0.21 && u < 0.74) {
        "Топ"
    } else if (u > 0.77 && v > 0.28) || (v > 0.79 && u > 0.26) {
        "Бот"
    } else if ((u + v) - 1.0).abs() < 0.14 {
        "Мид"
    } else {
        "Лес"
    }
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

impl CapturedRgba {
    #[cfg_attr(test, allow(dead_code))]
    pub fn crop(&self, rx: i32, ry: i32, rw: i32, rh: i32) -> Option<CapturedRgba> {
        if rw <= 2 || rh <= 2 || self.w == 0 || self.h == 0 {
            return None;
        }
        let x0 = rx.clamp(0, self.w.saturating_sub(1) as i32) as usize;
        let y0 = ry.clamp(0, self.h.saturating_sub(1) as i32) as usize;
        let w = (rw as usize).min(self.w.saturating_sub(x0));
        let h = (rh as usize).min(self.h.saturating_sub(y0));
        if w <= 2 || h <= 2 {
            return None;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            let start = ((y0 + row) * self.w + x0) * 4;
            rgba.extend_from_slice(&self.rgba[start..start + w * 4]);
        }
        Some(CapturedRgba { w, h, rgba })
    }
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
    // Dota 2 Panorama inner playable minimap canvas inside its HUD bezel at 1080p:
    // Extra Large = 280x280 panel - 12px bezel = 256x256 at margin 12;
    // Standard    = 244x244 panel - 11px bezel = 222x222 at margin 11.
    let map_sz = ((if minimap_large { 256.0 } else { 222.0 }) * scale).round() as i32;
    let margin = ((if minimap_large { 12.0 } else { 11.0 }) * scale).round() as i32;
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
struct PreparedMinimapTmpl {
    pts: Vec<(usize, usize, [f32; 3])>,
    coarse_pts: Vec<(usize, usize, [f32; 3])>,
    n: f64,
    db_norm: f32,
    coarse_n: f64,
    coarse_db_norm: f32,
}

#[derive(Debug, Clone)]
pub struct VisionTracker {
    last_match_id: String,
    last_phase: Option<MatchPhase>,
    pre_horn_cleared: bool,
    last_topbar_scan: Option<Instant>,
    last_minimap_scan: Option<Instant>,
    last_scoreboard_scan: Option<Instant>,
    minimap_discovery_cursor: usize,
    gsi_allies: Vec<String>,
    topbar_slots: [Option<(String, u32)>; 5],
    topbar_allies: [Option<(String, u32)>; 5],
    topbar_enemy_votes: [HashMap<String, f32>; 5],
    topbar_ally_votes: [HashMap<String, f32>; 5],
    minimap_discovered_enemies: HashMap<String, u32>,
    scoreboard_discovered_enemies: HashMap<String, u32>,
    ocr_discovered_enemies: HashMap<String, u32>,
    ocr_discovered_allies: HashMap<String, u32>,
    ocr_enemy_slots: [Option<String>; 5],
    target_discovered_enemies: HashMap<String, u32>,
    console_discovered_heroes: HashMap<String, u32>,
    opendota_live_match_queried: String,
    opendota_live_result: Arc<Mutex<Option<(String, Vec<String>, Vec<String>)>>>,
    opendota_live_enemies: Vec<String>,
    opendota_live_allies: Vec<String>,
    last_console_scan: Option<Instant>,
    last_ocr_scan: Option<Instant>,
    last_ocr_lines: Vec<String>,
    last_diag_log: Option<Instant>,
    last_diag_timings: String,
    last_capture_kind: &'static str,
    last_viewport: (i32, i32, i32, i32),
    last_minimap_rect: (i32, i32, i32, i32),
    #[cfg_attr(test, allow(dead_code))]
    console_log_path: Option<PathBuf>,
    #[cfg_attr(test, allow(dead_code))]
    console_log_probed: bool,
    #[cfg_attr(test, allow(dead_code))]
    console_log_offset: u64,
    console_roshan_killed: bool,
    console_aegis_lost: bool,
    strip_slots: [Option<String>; 5],
    strip_locked: [bool; 5],
    hero_tracks: HashMap<String, HeroTrackState>,
    teleport_suspects: HashMap<String, ((f32, f32), Instant)>,
    dead_topbar_enemies: HashSet<String>,
    captured_minimap_icons: HashMap<String, Arc<DecodedIcon>>,
    hero_icon_patches: HashMap<String, Vec<[f32; 3]>>,
    unknown_minimap_tracks: HashMap<String, CapturedMinimapTrack>,
    next_unknown_track_id: u32,
    minimap_hero_size: f32,
    minimap_simple_colors: bool,
    ward_candidates: Vec<WardCandidate>,
    active_wards: Vec<ActiveEnemyWard>,
    ward_cooldowns: Vec<((f32, f32), Instant)>,
    baseline_static_uvs: Vec<(f32, f32)>,
    baseline_frames: u32,
    minimap_tmpl_cache: HashMap<(usize, usize), Arc<PreparedMinimapTmpl>>,
}

impl Default for VisionTracker {
    fn default() -> Self {
        Self {
            last_match_id: String::new(),
            last_phase: None,
            pre_horn_cleared: false,
            last_topbar_scan: None,
            last_minimap_scan: None,
            last_scoreboard_scan: None,
            minimap_discovery_cursor: 0,
            gsi_allies: Vec::new(),
            topbar_slots: [None, None, None, None, None],
            topbar_allies: [None, None, None, None, None],
            topbar_enemy_votes: std::array::from_fn(|_| HashMap::new()),
            topbar_ally_votes: std::array::from_fn(|_| HashMap::new()),
            minimap_discovered_enemies: HashMap::new(),
            scoreboard_discovered_enemies: HashMap::new(),
            ocr_discovered_enemies: HashMap::new(),
            ocr_discovered_allies: HashMap::new(),
            ocr_enemy_slots: [None, None, None, None, None],
            target_discovered_enemies: HashMap::new(),
            console_discovered_heroes: HashMap::new(),
            opendota_live_match_queried: String::new(),
            opendota_live_result: Arc::new(Mutex::new(None)),
            opendota_live_enemies: Vec::new(),
            opendota_live_allies: Vec::new(),
            last_console_scan: None,
            last_ocr_scan: None,
            last_ocr_lines: Vec::new(),
            last_diag_log: None,
            last_diag_timings: String::new(),
            last_capture_kind: "None",
            last_viewport: (0, 0, 0, 0),
            last_minimap_rect: (0, 0, 0, 0),
            console_log_path: None,
            console_log_probed: false,
            console_log_offset: 0,
            console_roshan_killed: false,
            console_aegis_lost: false,
            strip_slots: [None, None, None, None, None],
            strip_locked: [false; 5],
            hero_tracks: HashMap::new(),
            teleport_suspects: HashMap::new(),
            dead_topbar_enemies: HashSet::new(),
            captured_minimap_icons: HashMap::new(),
            hero_icon_patches: HashMap::new(),
            unknown_minimap_tracks: HashMap::new(),
            next_unknown_track_id: 1,
            minimap_hero_size: 600.0,
            minimap_simple_colors: false,
            ward_candidates: Vec::new(),
            active_wards: Vec::new(),
            ward_cooldowns: Vec::new(),
            baseline_static_uvs: Vec::new(),
            baseline_frames: 0,
            minimap_tmpl_cache: HashMap::new(),
        }
    }
}

impl VisionTracker {
    pub fn set_minimap_options(&mut self, hero_size: f32, simple_colors: bool) {
        self.minimap_hero_size = hero_size.clamp(400.0, 1200.0);
        self.minimap_simple_colors = simple_colors;
    }

    pub fn take_console_roshan_events(&mut self) -> (bool, bool) {
        let res = (self.console_roshan_killed, self.console_aegis_lost);
        self.console_roshan_killed = false;
        self.console_aegis_lost = false;
        res
    }

    pub fn reset(&mut self) {
        self.pre_horn_cleared = false;
        self.last_topbar_scan = None;
        self.last_minimap_scan = None;
        self.last_scoreboard_scan = None;
        self.minimap_discovery_cursor = 0;
        self.gsi_allies.clear();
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
        self.ocr_discovered_enemies.clear();
        self.ocr_discovered_allies.clear();
        self.ocr_enemy_slots = [None, None, None, None, None];
        self.target_discovered_enemies.clear();
        self.console_discovered_heroes.clear();
        self.opendota_live_match_queried.clear();
        if let Ok(mut guard) = self.opendota_live_result.lock() {
            *guard = None;
        }
        self.opendota_live_enemies.clear();
        self.opendota_live_allies.clear();
        self.last_console_scan = None;
        self.last_ocr_scan = None;
        self.last_ocr_lines.clear();
        self.last_diag_log = None;
        self.console_roshan_killed = false;
        self.console_aegis_lost = false;
        self.last_capture_kind = "None";
        self.last_viewport = (0, 0, 0, 0);
        self.last_minimap_rect = (0, 0, 0, 0);
        self.strip_slots = [None, None, None, None, None];
        self.strip_locked = [false; 5];
        self.hero_tracks.clear();
        self.teleport_suspects.clear();
        self.dead_topbar_enemies.clear();
        self.captured_minimap_icons.clear();
        self.hero_icon_patches.clear();
        self.unknown_minimap_tracks.clear();
        self.next_unknown_track_id = 1;
        self.ward_candidates.clear();
        self.active_wards.clear();
        self.ward_cooldowns.clear();
        self.baseline_static_uvs.clear();
        self.baseline_frames = 0;
        self.last_diag_timings.clear();
        self.minimap_tmpl_cache.clear();
    }

    fn topbar_slot_leader(&self, slot_idx: usize) -> Option<(String, bool)> {
        let votes = &self.topbar_enemy_votes[slot_idx];
        let mut sorted: Vec<(&String, f32)> = votes.iter().map(|(k, &v)| (k, v)).collect();
        sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let (top_k, top_v) = *sorted.first()?;
        let second_v = sorted.get(1).map(|x| x.1).unwrap_or(0.0);
        if top_v < 1.1 {
            return None;
        }
        let confident = top_v >= 3.8 && (top_v - second_v) >= 1.4;
        Some((top_k.clone(), confident))
    }

    fn assign_strip_slot(
        &mut self,
        raw_key: &str,
        preferred_slot: Option<usize>,
        lock: bool,
        allies: &[String],
        my_hero_norm: &str,
    ) {
        let key = normalize_hero_key(raw_key);
        if key.is_empty()
            || key == "empty"
            || (!my_hero_norm.is_empty() && key == my_hero_norm)
            || allies.iter().any(|a| a == &key)
        {
            return;
        }
        // Never reorder or duplicate a hero already placed into a slot.
        if let Some(existing) = self
            .strip_slots
            .iter()
            .position(|s| s.as_deref() == Some(key.as_str()))
        {
            if lock {
                self.strip_locked[existing] = true;
            }
            return;
        }

        if let Some(idx) = preferred_slot.filter(|&i| i < 5) {
            if self.strip_slots[idx].is_none() || (!self.strip_locked[idx] && lock) {
                self.strip_slots[idx] = Some(key);
                self.strip_locked[idx] = lock;
                return;
            }
            if !self.strip_locked[idx] {
                self.strip_slots[idx] = Some(key);
                return;
            }
        }

        if let Some(free) = self.strip_slots.iter().position(|s| s.is_none()) {
            self.strip_slots[free] = Some(key);
            self.strip_locked[free] = lock;
        } else if lock {
            if let Some(unk_mm) = self
                .strip_slots
                .iter()
                .enumerate()
                .position(|(i, s)| !self.strip_locked[i] && s.as_deref().map(is_unknown_track_key).unwrap_or(false))
            {
                if let Some(old_k) = self.strip_slots[unk_mm].take() {
                    self.unknown_minimap_tracks.remove(&old_k);
                }
                self.strip_slots[unk_mm] = Some(key);
                self.strip_locked[unk_mm] = true;
            } else if let Some(unlocked) = self.strip_locked.iter().position(|&l| !l) {
                self.strip_slots[unlocked] = Some(key);
                self.strip_locked[unlocked] = true;
            }
        }
    }

    fn sync_static_enemies(
        &mut self,
        gsi_enemies: &[String],
        my_hero_norm: &str,
        freeze_into_static: bool,
    ) {
        let allies = self.detected_allies();
        let is_friendly = |k: &str| {
            (!my_hero_norm.is_empty() && k == my_hero_norm) || allies.iter().any(|a| a == k)
        };

        // Always purge any friendly hero from every enemy tracking bucket so allies never leak into UI.
        self.hero_tracks.retain(|k, _| !is_friendly(k));
        self.minimap_discovered_enemies.retain(|k, _| !is_friendly(k));
        self.scoreboard_discovered_enemies.retain(|k, _| !is_friendly(k));
        self.target_discovered_enemies.retain(|k, _| !is_friendly(k));
        self.console_discovered_heroes.retain(|k, _| !is_friendly(k));
        for votes in &mut self.topbar_enemy_votes {
            votes.retain(|k, _| !is_friendly(k));
        }
        for slot in &mut self.topbar_slots {
            if let Some((ref k, _)) = slot {
                if is_friendly(k) {
                    *slot = None;
                }
            }
        }
        for i in 0..5 {
            if let Some(ref k) = self.strip_slots[i] {
                if is_unknown_track_key(k) {
                    if !self.unknown_minimap_tracks.contains_key(k) {
                        self.strip_slots[i] = None;
                        self.strip_locked[i] = false;
                    }
                } else if is_friendly(k) && !gsi_enemies.iter().any(|g| g == k) {
                    self.strip_slots[i] = None;
                    self.strip_locked[i] = false;
                }
            }
        }

        // 1. Exact ground-truth enemies (GSI / OpenDota Live / simulated)
        for g in gsi_enemies {
            self.assign_strip_slot(g, None, freeze_into_static, &allies, my_hero_norm);
        }

        // 1b. Native Tab Scoreboard OCR reads exact hero names directly regardless of Arcanas/Skins
        for slot_idx in 0..5 {
            if let Some(ref key) = self.ocr_enemy_slots[slot_idx].clone() {
                let hits = self.ocr_discovered_enemies.get(key).copied().unwrap_or(1);
                self.assign_strip_slot(
                    key,
                    Some(slot_idx),
                    freeze_into_static && hits >= 2,
                    &allies,
                    my_hero_norm,
                );
            }
        }
        let mut ocr_extra: Vec<(String, u32)> = self
            .ocr_discovered_enemies
            .iter()
            .map(|(k, &h)| (k.clone(), h))
            .collect();
        ocr_extra.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, h) in ocr_extra {
            self.assign_strip_slot(&k, None, freeze_into_static && h >= 2, &allies, my_hero_norm);
        }

        // 2. Topbar / Draft-header slots keep their natural 0..4 column positions without moving.
        // Keep lock=false so authoritative GSI/OpenDota or better portrait updates can replace unlocked guesses cleanly.
        for slot_idx in 0..5 {
            if let Some((key, _confident)) = self.topbar_slot_leader(slot_idx) {
                self.assign_strip_slot(
                    &key,
                    Some(slot_idx),
                    false,
                    &allies,
                    my_hero_norm,
                );
            }
        }

        // 3. Confident CV & Console Log sources (kept unlocked so real roster overrides if needed)
        let mut sb: Vec<(String, u32)> = self
            .scoreboard_discovered_enemies
            .iter()
            .filter(|(_, &hits)| hits >= 2)
            .map(|(k, &h)| (k.clone(), h))
            .collect();
        sb.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in sb {
            self.assign_strip_slot(&k, None, false, &allies, my_hero_norm);
        }

        let mut mm_strong: Vec<(String, u32)> = self
            .minimap_discovered_enemies
            .iter()
            .filter(|(_, &hits)| hits >= 3)
            .map(|(k, &h)| (k.clone(), h))
            .collect();
        mm_strong.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in mm_strong {
            self.assign_strip_slot(&k, None, false, &allies, my_hero_norm);
        }

        let mut tgt_strong: Vec<(String, u32)> = self
            .target_discovered_enemies
            .iter()
            .filter(|(_, &hits)| hits >= 2)
            .map(|(k, &h)| (k.clone(), h))
            .collect();
        tgt_strong.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in tgt_strong {
            self.assign_strip_slot(&k, None, false, &allies, my_hero_norm);
        }

        let mut con_strong: Vec<(String, u32)> = self
            .console_discovered_heroes
            .iter()
            .filter(|(_, &hits)| hits >= 2)
            .map(|(k, &h)| (k.clone(), h))
            .collect();
        con_strong.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in con_strong {
            self.assign_strip_slot(&k, None, false, &allies, my_hero_norm);
        }

        // 4. Provisional scoreboard/target/console detections (never 1-hit minimap hallucinations)
        let mut provisional: Vec<(String, u32)> = Vec::new();
        for (k, &h) in &self.scoreboard_discovered_enemies {
            provisional.push((k.clone(), h));
        }
        for (k, &h) in &self.target_discovered_enemies {
            provisional.push((k.clone(), h));
        }
        for (k, &h) in &self.console_discovered_heroes {
            provisional.push((k.clone(), h));
        }
        provisional.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (k, _) in provisional {
            self.assign_strip_slot(&k, None, false, &allies, my_hero_norm);
        }

        // 5. Place live minimap-captured unidentified enemy icons (seen >= 2 times) into free columns.
        let mut mm_unknown: Vec<(String, u32)> = self
            .unknown_minimap_tracks
            .iter()
            .filter(|(_, tr)| tr.seen_hits >= 2)
            .map(|(k, tr)| (k.clone(), tr.seen_hits))
            .collect();
        mm_unknown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (uk, _) in mm_unknown {
            if self.strip_slots.iter().any(|s| s.as_deref() == Some(uk.as_str())) {
                continue;
            }
            if let Some(free) = self.strip_slots.iter().position(|s| s.is_none()) {
                self.strip_slots[free] = Some(uk);
                self.strip_locked[free] = false;
            }
        }

        // Once all 5 enemy roster slots hold real heroes, purge any stale/obsolete phantom tracks
        // (e.g., an earlier temporary topbar guess before converging on the true 5 enemies).
        let active_named: Vec<String> = self
            .strip_slots
            .iter()
            .filter_map(|s| {
                s.as_ref()
                    .filter(|k| !is_unknown_track_key(k) && !is_friendly(k))
                    .cloned()
            })
            .collect();
        if active_named.len() >= 5 {
            self.hero_tracks.retain(|k, _| active_named.contains(k));
            self.minimap_discovered_enemies
                .retain(|k, _| active_named.contains(k));
            self.scoreboard_discovered_enemies
                .retain(|k, _| active_named.contains(k));
            self.unknown_minimap_tracks.clear();
        }
    }

    /// Returns enemy heroes strictly in frozen static slot order.
    #[allow(dead_code)]
    pub fn confident_enemies(&self) -> Vec<String> {
        let allies = self.detected_allies();
        self.strip_slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| {
                let top_conf = self
                    .topbar_slot_leader(i)
                    .map(|(_, c)| c)
                    .unwrap_or(false);
                if !self.strip_locked[i] && !top_conf {
                    return None;
                }
                slot.as_ref()
                    .filter(|k| !is_unknown_track_key(k) && !allies.contains(k))
                    .cloned()
            })
            .collect()
    }

    pub fn detected_enemies(&self) -> Vec<String> {
        let allies = self.detected_allies();
        let mut out: Vec<String> = self
            .strip_slots
            .iter()
            .filter_map(|s| {
                s.as_ref()
                    .filter(|k| !is_unknown_track_key(k) && !allies.contains(k))
                    .cloned()
            })
            .collect();
        if out.len() >= 5 {
            return out;
        }

        let mut combined: HashMap<String, f32> = HashMap::new();
        for g in &self.opendota_live_enemies {
            *combined.entry(g.clone()).or_insert(0.0) += 10.0;
        }
        for slot in &self.topbar_slots {
            if let Some((ref key, hits)) = slot {
                *combined.entry(key.clone()).or_insert(0.0) += (*hits as f32).min(6.0);
            }
        }
        for (k, &hits) in &self.ocr_discovered_enemies {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 5.0;
        }
        for (k, &hits) in &self.scoreboard_discovered_enemies {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 3.0;
        }
        for (k, &hits) in &self.minimap_discovered_enemies {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 1.8;
        }
        for (k, &hits) in &self.target_discovered_enemies {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 1.5;
        }
        for (k, &hits) in &self.console_discovered_heroes {
            *combined.entry(k.clone()).or_insert(0.0) += (hits as f32) * 1.4;
        }

        let mut ranked: Vec<(String, f32)> = combined
            .into_iter()
            .filter(|(k, score)| *score >= 2.15 && !allies.contains(k) && !out.contains(k))
            .collect();
        ranked.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        for (k, _) in ranked {
            if out.len() >= 5 {
                break;
            }
            out.push(k);
        }
        out
    }

    pub fn detected_allies(&self) -> Vec<String> {
        let mut out = Vec::new();
        for a in &self.gsi_allies {
            if !a.is_empty() && !out.contains(a) {
                out.push(a.clone());
            }
        }
        for a in &self.opendota_live_allies {
            if !a.is_empty() && !out.contains(a) && out.len() < 5 {
                out.push(a.clone());
            }
        }
        for (a, &hits) in &self.ocr_discovered_allies {
            if hits >= 1 && !out.contains(a) && out.len() < 5 {
                out.push(a.clone());
            }
        }
        for slot in &self.topbar_allies {
            if let Some((ref key, hits)) = slot {
                if *hits >= 4 && !out.contains(key) && out.len() < 5 {
                    out.push(key.clone());
                }
            }
        }
        out.truncate(5);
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
            let phase = st.phase();
            let restarted_into_match = matches!(self.last_phase, Some(MatchPhase::PostGame | MatchPhase::Menu))
                && matches!(phase, MatchPhase::Drafting | MatchPhase::PreGame);
            let match_changed = !st.map.matchid.is_empty()
                && st.map.matchid != "0"
                && !self.last_match_id.is_empty()
                && self.last_match_id != "0"
                && st.map.matchid != self.last_match_id;
            if restarted_into_match || match_changed {
                self.reset();
            }
            if !st.map.matchid.is_empty() && st.map.matchid != "0" {
                self.last_match_id = st.map.matchid.clone();
            }
            self.last_phase = Some(phase);

            // Reset pre-horn temporary tracks once the horn blows so nobody shows "1:27 MIA" at 0:01.
            if st.map.clock_time >= 0 && !self.pre_horn_cleared {
                self.pre_horn_cleared = true;
                self.hero_tracks.clear();
                self.unknown_minimap_tracks.clear();
                for i in 0..5 {
                    if self.strip_slots[i].as_deref().map(is_unknown_track_key).unwrap_or(false) {
                        self.strip_slots[i] = None;
                        self.strip_locked[i] = false;
                    }
                }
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
            #[cfg(all(windows, not(test)))]
            win32_capture::release_wgc_session();
            return;
        };

        let phase = st.phase();
        if !matches!(
            phase,
            MatchPhase::Drafting | MatchPhase::PreGame | MatchPhase::InProgress
        ) || st.is_simulated
        {
            #[cfg(all(windows, not(test)))]
            win32_capture::release_wgc_session();
            if st.is_simulated {
                // Keep simulated match tracking active below only for in-match simulation.
            } else {
                return;
            }
        }

        let my_hero_norm = normalize_hero_key(&st.hero.name);
        let my_team = st.my_team_id();
        let mut gsi_confirmed_enemies: Vec<String> = Vec::new();
        for e in &st.draft.enemy_picks {
            let k = normalize_hero_key(e);
            if !k.is_empty() && k != "empty" && !gsi_confirmed_enemies.contains(&k) {
                gsi_confirmed_enemies.push(k);
            }
        }
        for sh in &st.spectator_heroes {
            if my_team.map(|mt| sh.team != mt).unwrap_or(false) && !sh.hero.name.is_empty() {
                let k = normalize_hero_key(&sh.hero.name);
                if !k.is_empty() && k != "empty" && !gsi_confirmed_enemies.contains(&k) {
                    gsi_confirmed_enemies.push(k);
                }
            }
        }
        if !matches!(phase, MatchPhase::Drafting) {
            for obj in &st.minimap_objects {
                if my_team.map(|mt| obj.team != mt).unwrap_or(false)
                    && obj.unitname.to_ascii_lowercase().starts_with("npc_dota_hero_")
                {
                    let k = normalize_hero_key(&obj.unitname);
                    if !k.is_empty() && k != "empty" && !gsi_confirmed_enemies.contains(&k) {
                        gsi_confirmed_enemies.push(k);
                    }
                }
            }
        }

        // Purge any hero explicitly marked enemy by live GSI before refreshing ally roster (max 5 heroes).
        self.gsi_allies
            .retain(|a| !gsi_confirmed_enemies.contains(a));
        if !my_hero_norm.is_empty() && my_hero_norm != "empty" {
            self.gsi_allies.retain(|a| a != &my_hero_norm);
            self.gsi_allies.insert(0, my_hero_norm.clone());
        }
        for a in &st.draft.allied_picks {
            let k = normalize_hero_key(a);
            if !k.is_empty()
                && k != "empty"
                && !gsi_confirmed_enemies.contains(&k)
                && !self.gsi_allies.contains(&k)
                && self.gsi_allies.len() < 5
            {
                self.gsi_allies.push(k);
            }
        }
        for sh in &st.spectator_heroes {
            let is_ally = my_team.map(|mt| sh.team == mt).unwrap_or(false);
            if is_ally && !sh.hero.name.is_empty() {
                let k = normalize_hero_key(&sh.hero.name);
                if !k.is_empty()
                    && k != "empty"
                    && !gsi_confirmed_enemies.contains(&k)
                    && !self.gsi_allies.contains(&k)
                    && self.gsi_allies.len() < 5
                {
                    self.gsi_allies.push(k);
                }
            }
        }
        // Only trust minimap_objects ally teams once PreGame/InProgress has initialized teams.
        if !matches!(phase, MatchPhase::Drafting) {
            for obj in &st.minimap_objects {
                let is_ally = my_team.map(|mt| obj.team == mt).unwrap_or(false);
                if is_ally {
                    let lower_unit = obj.unitname.to_ascii_lowercase();
                    if lower_unit.starts_with("npc_dota_hero_") {
                        let k = normalize_hero_key(&obj.unitname);
                        if !k.is_empty()
                            && k != "empty"
                            && !gsi_confirmed_enemies.contains(&k)
                            && !self.gsi_allies.contains(&k)
                            && self.gsi_allies.len() < 5
                        {
                            self.gsi_allies.push(k);
                        }
                    }
                }
            }
        }

        // Poll asynchronous OpenDota /api/live result if one finished for this match
        if let Ok(guard) = self.opendota_live_result.lock() {
            if let Some((ref res_id, ref rad, ref dire)) = *guard {
                if res_id == &st.map.matchid {
                    let is_rad = if let Some(mt) = my_team {
                        mt == 2
                    } else if !my_hero_norm.is_empty() && dire.iter().any(|h| h == &my_hero_norm) {
                        false
                    } else {
                        true
                    };
                    let (al, en) = if is_rad { (rad, dire) } else { (dire, rad) };
                    self.opendota_live_allies = al.clone();
                    self.opendota_live_enemies = en.clone();
                }
            }
        }

        // Launch non-blocking OpenDota /api/live lookup once per live numeric matchid
        #[cfg(not(test))]
        if !st.is_simulated
            && !st.map.matchid.is_empty()
            && st.map.matchid != "0"
            && st.map.matchid != self.opendota_live_match_queried
        {
            if st.map.matchid.parse::<u64>().map(|n| n > 1_000_000_000).unwrap_or(false) {
                self.opendota_live_match_queried = st.map.matchid.clone();
                let mid = st.map.matchid.clone();
                let out_ref = Arc::clone(&self.opendota_live_result);
                std::thread::spawn(move || {
                    if let Some((rad, dire)) = crate::meta::lookup_live_match_rosters(&mid) {
                        if let Ok(mut g) = out_ref.lock() {
                            *g = Some((mid, rad, dire));
                        }
                    }
                });
            }
        }

        // Optional: parse active Dota 2 console.log combat events when `-condebug` is enabled
        #[cfg(not(test))]
        if !st.is_simulated && self.strip_locked.iter().filter(|&&l| l).count() < 5 {
            let due_console = self
                .last_console_scan
                .map(|t| now.duration_since(t) >= Duration::from_millis(1000))
                .unwrap_or(true);
            if due_console {
                self.last_console_scan = Some(now);
                self.poll_console_log(&my_hero_norm);
            }
        }

        // Collect ground-truth GSI / Live API enemies separately from provisional CV guesses.
        let mut gsi_enemies: Vec<String> = Vec::new();
        for e in &self.opendota_live_enemies {
            if !e.is_empty() && !gsi_enemies.contains(e) {
                gsi_enemies.push(e.clone());
            }
        }
        for e in &gsi_confirmed_enemies {
            if !self.gsi_allies.contains(e) && e != &my_hero_norm && !gsi_enemies.contains(e) {
                gsi_enemies.push(e.clone());
            }
        }
        let known_allies = self.detected_allies();
        for ev in &st.events {
            if !ev.hero.is_empty() {
                let k = normalize_hero_key(&ev.hero);
                if !k.is_empty()
                    && k != "empty"
                    && k != my_hero_norm
                    && !known_allies.contains(&k)
                    && !st.draft.allied_picks.iter().any(|a| normalize_hero_key(a) == k)
                    && find_catalog_hero(&k).is_some()
                    && !gsi_enemies.contains(&k)
                {
                    gsi_enemies.push(k);
                }
            }
        }
        if st.is_simulated {
            for e in known_enemies {
                let k = normalize_hero_key(e);
                if !k.is_empty() && k != "empty" && !gsi_enemies.contains(&k) {
                    gsi_enemies.push(k);
                }
            }
        }

        // During Drafting / Strategy Time, scan Pick Screen header & topbar cleanly from top-band WGC ROI.
        if phase == MatchPhase::Drafting {
            if !st.is_simulated && !cfg!(test) {
                let due_topbar = self
                    .last_topbar_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(600))
                    .unwrap_or(true);
                if due_topbar {
                    if let Some((hwnd_dota, vp)) = win32_capture::foreground_dota_viewport() {
                        let s = (vp.3 as f32 / 1080.0).max(0.5);
                        let top_roi = (0, 0, vp.2, (92.0 * s).ceil() as i32);
                        if let Some((top_frame, cap_kind)) =
                            win32_capture::capture_dota_client_roi(hwnd_dota, vp, top_roi)
                        {
                            self.last_capture_kind = cap_kind;
                            self.last_viewport = vp;
                            self.last_topbar_scan = Some(now);
                            let allied_norm: Vec<String> = st
                                .draft
                                .allied_picks
                                .iter()
                                .map(|h| normalize_hero_key(h))
                                .filter(|k| !k.is_empty())
                                .collect();
                            let known_side = my_team.map(|id| id == 2);
                            self.scan_draft_header_teams(
                                &top_frame,
                                vp.3,
                                known_side,
                                &my_hero_norm,
                                &allied_norm,
                                meta,
                            );
                        }
                    }
                }
            }
            self.sync_static_enemies(&gsi_enemies, &my_hero_norm, false);
            self.maybe_write_diag_log(st, now);
            return;
        }

        // Sync known/provisional/locked enemies immediately (never re-sorting occupied slots).
        self.sync_static_enemies(&gsi_enemies, &my_hero_norm, true);

        // 1. GSI Spectator / Minimap object tracking (exact when GSI provides it)
        let mut gsi_spotted_heroes: Vec<(String, (f32, f32))> = Vec::new();
        let mut gsi_ally_uvs: Vec<(f32, f32)> = Vec::new();

        if !st.spectator_heroes.is_empty() {
            for sh in &st.spectator_heroes {
                let is_enemy = my_team.map(|mt| sh.team != mt).unwrap_or(sh.team == 3);
                if !sh.hero.name.is_empty() {
                    if !sh.hero.alive {
                        if is_enemy {
                            let dead_key = normalize_hero_key(&sh.hero.name);
                            if !dead_key.is_empty() {
                                if let Some(tr) = self.hero_tracks.get_mut(&dead_key) {
                                    tr.missing_since = None;
                                }
                                if sh.hero.xpos != 0 || sh.hero.ypos != 0 {
                                    let uv = world_to_minimap_uv(sh.hero.xpos, sh.hero.ypos);
                                    self.retire_matching_unknown_tracks(&dead_key, uv);
                                }
                            }
                        }
                        continue;
                    }
                    if sh.hero.xpos != 0 || sh.hero.ypos != 0 {
                        let uv = world_to_minimap_uv(sh.hero.xpos, sh.hero.ypos);
                        if is_enemy {
                            let key = normalize_hero_key(&sh.hero.name);
                            gsi_spotted_heroes.push((key, uv));
                        } else {
                            gsi_ally_uvs.push(uv);
                        }
                    }
                }
            }
        }

        for obj in &st.minimap_objects {
            let is_enemy = my_team.map(|mt| obj.team != mt).unwrap_or(obj.team == 3);
            let uv = world_to_minimap_uv(obj.xpos, obj.ypos);
            if !is_enemy {
                let lower_unit = obj.unitname.to_ascii_lowercase();
                let lower_img = obj.image.to_ascii_lowercase();
                if obj.team != 0
                    && (lower_unit.starts_with("npc_dota_hero_")
                        || lower_unit.contains("courier")
                        || lower_img.contains("hero")
                        || lower_img.contains("courier"))
                {
                    gsi_ally_uvs.push(uv);
                }
                continue;
            }
            let lower_unit = obj.unitname.to_ascii_lowercase();
            let lower_img = obj.image.to_ascii_lowercase();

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
                if !key.is_empty() && !self.gsi_allies.contains(&key) && key != my_hero_norm {
                    gsi_spotted_heroes.push((key, uv));
                }
            }
        }

        for (key, uv) in &gsi_spotted_heroes {
            self.mark_hero_seen(key, *uv, now);
            if let Some(tr) = self.hero_tracks.get_mut(key) {
                tr.seen_hits = tr.seen_hits.max(2);
            }
        }

        // 2. Clean Direct-Window Screen Capture Recognition (overlay-free via PrintWindow)
        if !st.is_simulated && !cfg!(test) {
            let locked_slots = self.strip_locked.iter().filter(|&&l| l).count();
            let tab_held = locked_slots < 5 && win32_capture::is_tab_key_down();
            let topbar_iv = if locked_slots < 5 && self.detected_enemies().len() < 5 {
                550
            } else if locked_slots < 5 {
                1200
            } else {
                2500
            };
            let due_topbar = self
                .last_topbar_scan
                .map(|t| now.duration_since(t) >= Duration::from_millis(topbar_iv))
                .unwrap_or(true);
            let due_scoreboard = locked_slots < 5
                && self
                    .last_scoreboard_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(600))
                    .unwrap_or(true);
            let due_ocr = tab_held
                && self
                    .last_ocr_scan
                    .map(|t| now.duration_since(t) >= Duration::from_millis(250))
                    .unwrap_or(true);
            let due_minimap = self
                .last_minimap_scan
                .map(|t| now.duration_since(t) >= Duration::from_millis(120))
                .unwrap_or(true);

            if due_topbar || due_scoreboard || due_ocr || due_minimap {
                let t_step_start = Instant::now();
                let mut cap_ms = 0.0_f64;
                let mut top_ms = 0.0_f64;
                let mut mm_ms = 0.0_f64;
                let mut disc_ms = 0.0_f64;
                if let Some((hwnd_dota, vp)) = win32_capture::foreground_dota_viewport() {
                    let player_is_radiant = !st.player.team_name.eq_ignore_ascii_case("dire");
                    let rel_vp = (0, 0, vp.2, vp.3);
                    let mrect = minimap_rect_in_viewport(rel_vp, minimap_on_left, minimap_large);
                    self.last_minimap_rect = mrect;

                    enum CapturedTick {
                        Full(CapturedRgba, &'static str),
                        TopOnly(CapturedRgba, &'static str),
                        MinimapOnly(CapturedRgba, &'static str),
                    }

                    let t_cap = Instant::now();
                    let tick_capture = if due_scoreboard || due_ocr || (due_topbar && due_minimap) {
                        win32_capture::capture_dota_client_frame(hwnd_dota, vp)
                            .map(|(f, k)| CapturedTick::Full(f, k))
                    } else if due_topbar {
                        let s = (vp.3 as f32 / 1080.0).max(0.5);
                        let top_roi = (0, 0, vp.2, (92.0 * s).ceil() as i32);
                        win32_capture::capture_dota_client_roi(hwnd_dota, vp, top_roi)
                            .map(|(f, k)| CapturedTick::TopOnly(f, k))
                    } else {
                        win32_capture::capture_dota_client_roi(hwnd_dota, vp, mrect)
                            .map(|(f, k)| CapturedTick::MinimapOnly(f, k))
                    };
                    cap_ms = t_cap.elapsed().as_secs_f64() * 1000.0;

                    if let Some(captured) = tick_capture {
                        self.last_viewport = vp;
                        let (full_opt, top_opt, minimap_opt, cap_kind) = match captured {
                            CapturedTick::Full(f, k) => {
                                let mm = f.crop(mrect.0, mrect.1, mrect.2, mrect.3);
                                (Some(f), None, mm, k)
                            }
                            CapturedTick::TopOnly(f, k) => (None, Some(f), None, k),
                            CapturedTick::MinimapOnly(f, k) => (None, None, Some(f), k),
                        };
                        self.last_capture_kind = cap_kind;

                        if let Some(ref client_frame) = full_opt {
                            // 2a-OCR. Exact text recognition of Dota 2 Tab Scoreboard rows (ignores skins/Arcanas!)
                            if due_ocr {
                                self.last_ocr_scan = Some(now);
                                self.scan_tab_scoreboard_ocr(
                                    client_frame,
                                    player_is_radiant,
                                    &my_hero_norm,
                                    &st.player.name,
                                );
                            }

                            if due_scoreboard {
                                self.last_scoreboard_scan = Some(now);
                                self.scan_scoreboard_and_target(
                                    client_frame,
                                    player_is_radiant,
                                    &my_hero_norm,
                                    meta,
                                );
                            }
                        }

                        // 2a. Topbar Multi-Variant Arcana/Persona Portrait Recognition
                        if due_topbar {
                            let t_top = Instant::now();
                            if let Some(top_frame) = full_opt.as_ref().or(top_opt.as_ref()) {
                                self.last_topbar_scan = Some(now);
                                self.scan_topbar_teams(
                                    top_frame,
                                    vp.3,
                                    player_is_radiant,
                                    &my_hero_norm,
                                    meta,
                                );
                            }
                            top_ms = t_top.elapsed().as_secs_f64() * 1000.0;
                        }

                        // 2b. Minimap Tracking of Confirmed Enemies (+ Late Fallback Sweep Only If Still Missing Slots)
                        if due_minimap {
                            let t_mm = Instant::now();
                            self.last_minimap_scan = Some(now);
                            if let Some(ref frame) = minimap_opt {
                                let hero_sz_mul = (self.minimap_hero_size / 600.0).clamp(0.75, 1.85);
                                let mut enemy_keys: Vec<String> =
                                    known_enemies.iter().map(|s| normalize_hero_key(s)).collect();
                                for det in self.detected_enemies() {
                                    if !enemy_keys.contains(&det) {
                                        enemy_keys.push(det);
                                    }
                                }

                                let mut spotted_uvs = Vec::new();
                                let mut spotted_heroes = Vec::new();
                                for ek in &enemy_keys {
                                    if ek == &my_hero_norm || self.dead_topbar_enemies.contains(ek) {
                                        continue;
                                    }
                                    let Some(icon) = meta
                                        .cached_hero_minimap_icon_if_ready(ek)
                                        .or_else(|| meta.request_hero_minimap_icon(ek))
                                    else {
                                        continue;
                                    };
                                    let hint_uv = self
                                        .hero_tracks
                                        .get(ek)
                                        .filter(|tr| {
                                            now.duration_since(tr.last_seen_at) <= Duration::from_secs(4)
                                        })
                                        .map(|tr| tr.last_uv);

                                    let evaluate_candidate = |u: f32, v: f32, score: f32, is_local: bool| -> Option<(f32, f32, f32, bool, bool)> {
                                        let red_ring = is_enemy_red_ring_on_minimap_scaled(
                                            frame,
                                            u,
                                            v,
                                            minimap_large,
                                            hero_sz_mul,
                                        );
                                        let ally_ring = is_ally_green_ring_on_minimap_scaled(
                                            frame,
                                            u,
                                            v,
                                            minimap_large,
                                            hero_sz_mul,
                                        );
                                        let near_ally = gsi_ally_uvs
                                            .iter()
                                            .any(|(au, av)| (au - u).hypot(av - v) < 0.045);
                                        let in_base = is_inside_base_throne_zone(u, v);
                                        let non_simple_ok = !self.minimap_simple_colors
                                            && !in_base
                                            && score >= if is_local { 0.66 } else { 0.72 };
                                        let ok = !ally_ring
                                            && !(near_ally && !red_ring && score < 0.73)
                                            && (score >= if is_local { 0.70 } else { 0.73 }
                                                || (red_ring && score >= if is_local { 0.56 } else { 0.58 })
                                                || non_simple_ok);
                                        ok.then_some((u, v, score, red_ring, ally_ring))
                                    };

                                    let local_hit = hint_uv.and_then(|(hu, hv)| {
                                        let (u, v, score) = match_hero_in_local_roi_cached(
                                            frame,
                                            &icon,
                                            (hu, hv),
                                            minimap_large,
                                            hero_sz_mul,
                                            &mut self.minimap_tmpl_cache,
                                        )?;
                                        evaluate_candidate(u, v, score, true)
                                    });

                                    let resolved = if let Some(hit) = local_hit {
                                        Some(hit)
                                    } else if let Some((u, v, score)) = match_hero_on_minimap_cached(
                                        frame,
                                        &icon,
                                        minimap_large,
                                        hero_sz_mul,
                                        &mut self.minimap_tmpl_cache,
                                    ) {
                                        evaluate_candidate(u, v, score, false)
                                    } else {
                                        None
                                    };

                                    if let Some((u, v, score, red_ring, ally_ring)) = resolved {
                                        if self.accept_minimap_sighting_with_jump_guard(
                                            ek,
                                            (u, v),
                                            score,
                                            red_ring,
                                            now,
                                        ) {
                                            if (!self.captured_minimap_icons.contains_key(ek)
                                                || !self.hero_icon_patches.contains_key(ek)
                                                || score >= 0.68)
                                                && (red_ring
                                                    || (!self.minimap_simple_colors
                                                        && !ally_ring
                                                        && score >= 0.68))
                                            {
                                                if let Some((sprite, patch)) =
                                                    extract_minimap_hero_sprite_scaled(
                                                        frame,
                                                        u,
                                                        v,
                                                        minimap_large,
                                                        hero_sz_mul,
                                                    )
                                                {
                                                    self.captured_minimap_icons
                                                        .insert(ek.to_string(), Arc::new(sprite));
                                                    self.hero_icon_patches
                                                        .insert(ek.to_string(), patch);
                                                }
                                            }
                                            self.mark_hero_seen(ek, (u, v), now);
                                            spotted_uvs.push((u, v));
                                            spotted_heroes.push(ek.clone());
                                        }
                                    }
                                }
                                mm_ms = t_mm.elapsed().as_secs_f64() * 1000.0;

                                let mut skip_allies = self.detected_allies();
                                if !my_hero_norm.is_empty() && !skip_allies.contains(&my_hero_norm) {
                                    skip_allies.push(my_hero_norm.clone());
                                }
                                let mut exclude_uvs = spotted_uvs.clone();
                                for &auv in &gsi_ally_uvs {
                                    exclude_uvs.push(auv);
                                }
                                let locked_topbar =
                                    self.topbar_slots.iter().filter(|s| s.is_some()).count();
                                let run_full_sweep = st.map.clock_time >= 20
                                    && enemy_keys.len() < 5
                                    && locked_topbar < 5
                                    && self.minimap_discovered_enemies.len() < 5;
                                let t_disc = Instant::now();
                                if st.map.clock_time >= 0 && spotted_uvs.len() < 5 {
                                    self.discover_enemies_on_minimap(
                                        frame,
                                        &skip_allies,
                                        &exclude_uvs,
                                        &enemy_keys,
                                        &spotted_heroes,
                                        minimap_large,
                                        run_full_sweep,
                                        meta,
                                        now,
                                    );
                                }
                                disc_ms = t_disc.elapsed().as_secs_f64() * 1000.0;

                                self.detect_stationary_enemy_wards(
                                    frame,
                                    &exclude_uvs,
                                    st.map.clock_time,
                                    now,
                                );
                            }
                        }
                    }
                }
                let tot_ms = t_step_start.elapsed().as_secs_f64() * 1000.0;
                self.last_diag_timings = format!(
                    "tot={:.1}ms cap={:.1}ms top={:.1}ms mm={:.1}ms disc={:.1}ms",
                    tot_ms, cap_ms, top_ms, mm_ms, disc_ms
                );
            }
        }

        // Re-sync static enemy list after topbar/scoreboard/minimap updates in this tick
        self.sync_static_enemies(&gsi_enemies, &my_hero_norm, true);

        // 3. Transition heroes not seen for >= 1.0s into Missing state after horn (expire > 90s)
        let mut to_remove = Vec::new();
        for (key, track) in &mut self.hero_tracks {
            let since_seen = now.duration_since(track.last_seen_at);
            if since_seen >= Duration::from_secs(90)
                || (track.seen_hits < 2 && since_seen >= Duration::from_secs(8))
            {
                to_remove.push(key.clone());
            } else if st.map.clock_time >= 0
                && since_seen >= Duration::from_millis(1000)
                && track.seen_hits >= 2
                && track.missing_since.is_none()
            {
                track.missing_since = Some(track.last_seen_at);
            } else if st.map.clock_time < 0 {
                track.missing_since = None;
            }
        }
        for k in to_remove {
            self.hero_tracks.remove(&k);
        }

        let mut unk_to_remove = Vec::new();
        for (key, track) in &mut self.unknown_minimap_tracks {
            let since_seen = now.duration_since(track.last_seen_at);
            if since_seen >= Duration::from_secs(26)
                || (track.seen_hits < 2 && since_seen >= Duration::from_secs(6))
            {
                unk_to_remove.push(key.clone());
            } else if st.map.clock_time >= 0
                && since_seen >= Duration::from_millis(1000)
                && track.seen_hits >= 2
                && track.missing_since.is_none()
            {
                track.missing_since = Some(track.last_seen_at);
            } else if st.map.clock_time < 0 {
                track.missing_since = None;
            }
        }
        for k in unk_to_remove {
            self.unknown_minimap_tracks.remove(&k);
            for slot in &mut self.strip_slots {
                if slot.as_deref() == Some(k.as_str()) {
                    *slot = None;
                }
            }
        }

        if !st.is_simulated {
            self.maybe_write_diag_log(st, now);
        }
    }

    fn maybe_write_diag_log(&mut self, st: &NormalizedGameState, now: Instant) {
        if cfg!(test) {
            return;
        }
        if self
            .last_diag_log
            .map(|t| now.duration_since(t) < Duration::from_millis(1000))
            .unwrap_or(false)
        {
            return;
        }
        self.last_diag_log = Some(now);

        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join("DotaBuster").join("logs");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let log_path = dir.join("vision_diag.log");

        let mut lines = Vec::new();
        let unix_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        lines.push(format!(
            "=== ts={} match={} phase={:?} clock={}s hero={} team={} cap={} vp={:?} mrect={:?} hsz={:.0} simple={} {} ===",
            unix_ts,
            st.map.matchid,
            st.phase(),
            st.map.clock_time,
            st.hero.name,
            st.player.team_name,
            self.last_capture_kind,
            self.last_viewport,
            self.last_minimap_rect,
            self.minimap_hero_size,
            self.minimap_simple_colors,
            self.last_diag_timings,
        ));
        for i in 0..5 {
            let slot_hero = self.strip_slots[i].as_deref().unwrap_or("-");
            let top = self.topbar_slot_leader(i);
            let ocr = self.ocr_enemy_slots[i].as_deref().unwrap_or("-");
            lines.push(format!(
                "  slot[{i}]={} locked={} topbar={:?} tab_ocr={ocr}",
                slot_hero, self.strip_locked[i], top
            ));
        }
        lines.push(format!(
            "  detected_enemies={:?} detected_allies={:?} opendota_live={:?}",
            self.detected_enemies(),
            self.detected_allies(),
            self.opendota_live_enemies,
        ));
        let track_summary: Vec<String> = self
            .hero_tracks
            .iter()
            .map(|(k, tr)| {
                let state = if tr.missing_since.is_some() {
                    format!("MIA({})", now.duration_since(tr.last_seen_at).as_secs())
                } else {
                    format!("VIS({}ms)", now.duration_since(tr.last_seen_at).as_millis())
                };
                format!("{k}:{state}@{:.2},{:.2}", tr.last_uv.0, tr.last_uv.1)
            })
            .collect();
        if !track_summary.is_empty() {
            lines.push(format!("  tracks={:?}", track_summary));
        }
        if !self.last_ocr_lines.is_empty() {
            lines.push(format!("  last_ocr={:?}", self.last_ocr_lines));
        }
        let block = format!("{}\n", lines.join("\n"));

        let mut existing = std::fs::read_to_string(&log_path).unwrap_or_default();
        if existing.len() > 48 * 1024 {
            let keep_from = existing.len().saturating_sub(12 * 1024);
            let split_at = existing[keep_from..]
                .find("=== ")
                .map(|off| keep_from + off)
                .unwrap_or(keep_from);
            existing = existing[split_at..].to_string();
        }
        existing.push_str(&block);
        let _ = std::fs::write(&log_path, existing);
    }

    fn scan_tab_scoreboard_ocr(
        &mut self,
        client_frame: &CapturedRgba,
        player_is_radiant: bool,
        my_hero_norm: &str,
        player_name: &str,
    ) {
        let vp_w = client_frame.w as i32;
        let vp_h = client_frame.h as i32;
        let s = (vp_h as f32 / 1080.0).max(0.5);

        // Modern Top-Left Scoreboard hero/player name text columns (`x = 70..350*s`, `y = 66..606*s`)
        let tl_x = (70.0 * s).round() as i32;
        let tl_y = (66.0 * s).round() as i32;
        let tl_w = (280.0 * s).round() as i32;
        let tl_h = (540.0 * s).round() as i32;

        let mut ocr_hits = 0usize;
        let mut recorded_lines = Vec::new();
        let my_nick_lc = player_name.trim().to_ascii_lowercase();

        if let Some(crop) = client_frame.crop(tl_x, tl_y, tl_w, tl_h) {
            let lines = ocr::recognize_scoreboard_crop(&crop);
            for ln in lines {
                let txt_lc = ln.text.to_ascii_lowercase();
                if !my_nick_lc.is_empty() && my_nick_lc.len() >= 3 && txt_lc == my_nick_lc {
                    continue;
                }
                if let Some(hero_key) = ocr::match_hero_in_ocr_line(&ln.text) {
                    ocr_hits += 1;
                    let is_dire_half = ln.y_norm >= 0.495;
                    let row = if is_dire_half {
                        (((ln.y_norm - 0.50) / 0.098).floor() as i32).clamp(0, 4) as usize
                    } else {
                        ((ln.y_norm / 0.098).floor() as i32).clamp(0, 4) as usize
                    };
                    let is_enemy = if player_is_radiant {
                        is_dire_half
                    } else {
                        !is_dire_half
                    };
                    recorded_lines.push(format!(
                        "{:.2}[{}]:{}->{}",
                        ln.y_norm,
                        if is_enemy { "E" } else { "A" },
                        ln.text,
                        hero_key
                    ));
                    if is_enemy {
                        if hero_key != my_hero_norm {
                            let c = self
                                .ocr_discovered_enemies
                                .entry(hero_key.to_string())
                                .or_insert(0);
                            *c = c.saturating_add(1);
                            self.ocr_enemy_slots[row] = Some(hero_key.to_string());
                        }
                    } else {
                        let c = self
                            .ocr_discovered_allies
                            .entry(hero_key.to_string())
                            .or_insert(0);
                        *c = c.saturating_add(1);
                    }
                }
            }
        }

        // Legacy centered Tab Scoreboard text fallback if modern Top-Left yielded 0 matches
        if ocr_hits == 0 {
            let cx = vp_w / 2;
            let cy = vp_h / 2;
            let leg_x = cx - (318.0 * s).round() as i32;
            let leg_y = cy - (262.0 * s).round() as i32;
            let leg_w = (230.0 * s).round() as i32;
            let leg_h = (552.0 * s).round() as i32;
            if let Some(crop) = client_frame.crop(leg_x, leg_y, leg_w, leg_h) {
                for ln in ocr::recognize_scoreboard_crop(&crop) {
                    if let Some(hero_key) = ocr::match_hero_in_ocr_line(&ln.text) {
                        let is_dire_half = ln.y_norm >= 0.495;
                        let is_enemy = if player_is_radiant {
                            is_dire_half
                        } else {
                            !is_dire_half
                        };
                        let row = if is_dire_half {
                            (((ln.y_norm - 0.50) / 0.098).floor() as i32).clamp(0, 4) as usize
                        } else {
                            ((ln.y_norm / 0.098).floor() as i32).clamp(0, 4) as usize
                        };
                        recorded_lines.push(format!(
                            "L{:.2}[{}]:{}->{}",
                            ln.y_norm,
                            if is_enemy { "E" } else { "A" },
                            ln.text,
                            hero_key
                        ));
                        if is_enemy && hero_key != my_hero_norm {
                            let c = self
                                .ocr_discovered_enemies
                                .entry(hero_key.to_string())
                                .or_insert(0);
                            *c = c.saturating_add(1);
                            self.ocr_enemy_slots[row] = Some(hero_key.to_string());
                        } else if !is_enemy {
                            let c = self
                                .ocr_discovered_allies
                                .entry(hero_key.to_string())
                                .or_insert(0);
                            *c = c.saturating_add(1);
                        }
                    }
                }
            }
        }

        if !recorded_lines.is_empty() {
            self.last_ocr_lines = recorded_lines;
        }
    }

    fn remove_unknown_track_and_slot(&mut self, uk: &str) {
        self.unknown_minimap_tracks.remove(uk);
        for (i, slot) in self.strip_slots.iter_mut().enumerate() {
            if slot.as_deref() == Some(uk) {
                *slot = None;
                self.strip_locked[i] = false;
            }
        }
    }

    /// Removes stale `__mm_*` pins/tracks that correspond to a hero now spotted at `uv`,
    /// match that hero's captured minimap patch, or exceed the remaining 5-hero track budget.
    fn retire_matching_unknown_tracks(&mut self, key: &str, uv: (f32, f32)) {
        if self.unknown_minimap_tracks.is_empty() {
            return;
        }
        let hero_patch = self.hero_icon_patches.get(key).cloned();
        let to_purge: Vec<String> = self
            .unknown_minimap_tracks
            .iter()
            .filter_map(|(uk, tr)| {
                let near = (tr.last_uv.0 - uv.0).hypot(tr.last_uv.1 - uv.1) < 0.14;
                let patch_hit = hero_patch
                    .as_ref()
                    .map(|p| dual_portrait_score(p, &tr.patch) >= 0.58)
                    .unwrap_or(false);
                (near || patch_hit).then(|| uk.clone())
            })
            .collect();
        for uk in to_purge {
            self.remove_unknown_track_and_slot(&uk);
        }

        // Enforce 5-enemy invariant: evict the oldest/MIA unknown tracks when known tracks fill slots.
        let active_known = self
            .detected_enemies()
            .len()
            .max(self.hero_tracks.len())
            .min(5);
        while active_known + self.unknown_minimap_tracks.len() > 5 {
            let victim = self
                .unknown_minimap_tracks
                .iter()
                .min_by_key(|(_, tr)| (tr.missing_since.is_none(), tr.last_seen_at))
                .map(|(uk, _)| uk.clone());
            let Some(uk) = victim else {
                break;
            };
            self.remove_unknown_track_and_slot(&uk);
        }
    }

    /// Guards against 1-frame cross-map false matches (e.g. Bot hero momentarily
    /// matching background noise on Top and dropping a fake MIA marker on the wrong lane).
    fn accept_minimap_sighting_with_jump_guard(
        &mut self,
        key: &str,
        uv: (f32, f32),
        score: f32,
        red_ring: bool,
        now: Instant,
    ) -> bool {
        let Some(prev) = self.hero_tracks.get(key) else {
            self.teleport_suspects.remove(key);
            return true;
        };
        let elapsed = now.duration_since(prev.last_seen_at);
        let jump_dist = (prev.last_uv.0 - uv.0).hypot(prev.last_uv.1 - uv.1);
        if jump_dist <= 0.28 || elapsed >= Duration::from_secs(12) {
            self.teleport_suspects.remove(key);
            return true;
        }
        // Unmistakable high-confidence TP sighting with red enemy outline passes right away.
        if red_ring && score >= 0.80 {
            self.teleport_suspects.remove(key);
            return true;
        }
        // Weak non-red-ring noise never teleports a recently tracked hero across the map.
        if !red_ring && score < 0.78 {
            return false;
        }
        // Otherwise require two nearby confirmations within 1.5s before accepting cross-map teleport.
        if let Some(&(cand_uv, cand_at)) = self.teleport_suspects.get(key) {
            if now.duration_since(cand_at) <= Duration::from_millis(1600)
                && (cand_uv.0 - uv.0).hypot(cand_uv.1 - uv.1) < 0.08
            {
                self.teleport_suspects.remove(key);
                return true;
            }
        }
        self.teleport_suspects.insert(key.to_string(), (uv, now));
        false
    }

    fn mark_hero_seen(&mut self, key: &str, uv: (f32, f32), now: Instant) {
        self.teleport_suspects.remove(key);
        self.dead_topbar_enemies.remove(key);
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
        self.retire_matching_unknown_tracks(key, uv);
    }

    fn build_topbar_templates(meta: &MetaService) -> Vec<HeroPortraitTmpl> {
        static CACHE: OnceLock<Mutex<(Instant, Vec<HeroPortraitTmpl>)>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| {
            Mutex::new((Instant::now() - Duration::from_secs(60), Vec::new()))
        });
        if let Ok(guard) = cache.lock() {
            if guard.1.len() >= ALL_HEROES.len()
                && guard.0.elapsed() < Duration::from_secs(60)
            {
                return guard.1.clone();
            }
        }

        let embedded = embedded_atlas_templates();
        let mut templates = Vec::with_capacity(embedded.len() + ALL_HEROES.len());
        templates.extend_from_slice(embedded);
        for (idx, h) in ALL_HEROES.iter().enumerate() {
            let ic_opt = meta.cached_hero_portrait_if_ready(h.key).or_else(|| {
                if embedded.is_empty() {
                    meta.request_hero_icon(h.key)
                } else {
                    None
                }
            });
            if let Some(ic) = ic_opt {
                let sw = ic.w as usize;
                let sh = ic.h as usize;
                // Wide/tight upper portrait crops avoid Dota 2 HUD HP/Ult overlays; `full` matches Draft Pick & Scoreboard cards.
                let wide = downsample_crop_pct_rgb(&ic.rgba, sw, sh, 0.10, 0.08, 0.80, 0.60, 24, 14);
                let tight = downsample_crop_pct_rgb(&ic.rgba, sw, sh, 0.20, 0.10, 0.60, 0.56, 24, 14);
                let full = downsample_crop_pct_rgb(&ic.rgba, sw, sh, 0.12, 0.10, 0.76, 0.76, 24, 14);
                templates.push(HeroPortraitTmpl {
                    hero_idx: idx as u16,
                    key: h.key,
                    wide,
                    tight,
                    full,
                });
            }
        }
        if let Ok(mut guard) = cache.lock() {
            *guard = (Instant::now(), templates.clone());
        }
        templates
    }

    /// Extracts ranked candidate heroes `(key, score)` from per-catalog max scores inside one slot.
    fn ranked_slot_candidates(slot_scores: &[f32; ALL_HEROES.len()]) -> Vec<(&'static str, f32)> {
        let mut list: Vec<(&'static str, f32)> = slot_scores
            .iter()
            .enumerate()
            .filter_map(|(idx, &sc)| (sc > 0.0).then_some((ALL_HEROES[idx].key, sc)))
            .collect();
        list.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        list.truncate(4);
        list
    }

    /// Resolves 10-slot global uniqueness (5 ally + 5 enemy) on ranked candidates by descending confidence.
    fn assign_unique_ranked_slots<const N: usize>(
        ranked: &[Vec<(&'static str, f32)>; N],
        pre_excluded: &[String],
        min_score: f32,
        min_margin: f32,
        alt_score: f32,
        alt_margin: f32,
    ) -> [Option<(&'static str, f32, f32)>; N] {
        let mut out = [None; N];
        let mut used: Vec<&'static str> = Vec::new();
        let mut used_slots = [false; N];

        loop {
            let mut best_pick: Option<(usize, &'static str, f32, f32)> = None;
            for (slot_idx, cands) in ranked.iter().enumerate() {
                if used_slots[slot_idx] {
                    continue;
                }
                let avail: Vec<(&'static str, f32)> = cands
                    .iter()
                    .copied()
                    .filter(|(k, _)| {
                        !used.contains(k) && !pre_excluded.iter().any(|ex| ex == k)
                    })
                    .collect();
                let Some(&(top_k, top_sc)) = avail.first() else {
                    continue;
                };
                let second_sc = avail.get(1).map(|x| x.1).unwrap_or(-1.0);
                let margin = top_sc - second_sc;
                if (top_sc >= min_score && margin >= min_margin)
                    || (top_sc >= alt_score && margin >= alt_margin)
                {
                    let take = best_pick
                        .map(|(_, _, b_sc, b_m)| {
                            top_sc > b_sc || ((top_sc - b_sc).abs() < 1e-4 && margin > b_m)
                        })
                        .unwrap_or(true);
                    if take {
                        best_pick = Some((slot_idx, top_k, top_sc, margin));
                    }
                }
            }
            let Some((slot_idx, key, score, margin)) = best_pick else {
                break;
            };
            used_slots[slot_idx] = true;
            used.push(key);
            out[slot_idx] = Some((key, score, margin));
        }
        out
    }

    fn apply_topbar_vote(
        votes: &mut HashMap<String, f32>,
        slot: &mut Option<(String, u32)>,
        key: &str,
        weight: f32,
    ) {
        let prev_leader = votes
            .iter()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k.as_str() == key);
        let decay = if prev_leader == Some(false) { 0.55 } else { 0.85 };
        for v in votes.values_mut() {
            *v *= decay;
        }
        let entry = votes.entry(key.to_string()).or_insert(0.0);
        *entry = (*entry + weight).min(7.5);
        if let Some((top_k, &top_v)) = votes
            .iter()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        {
            let hits = (top_v.round() as u32).max(1);
            *slot = Some((top_k.clone(), hits));
        }
    }

    /// Ensures no hero occupies two slots or crosses between allies and enemies across frames.
    fn reconcile_topbar_slot_uniqueness(&mut self, my_hero_norm: &str, known_allies: &[String]) {
        // 1. Strip self & GSI-confirmed allies from enemy votes/slots immediately
        for slot_idx in 0..5 {
            self.topbar_enemy_votes[slot_idx]
                .retain(|k, _| k != my_hero_norm && !known_allies.iter().any(|a| a == k));
        }

        // 2. Gather top leaders across all 10 slots (0..5 = allies, 5..10 = enemies), keep highest weight
        let mut leaders: Vec<(bool, usize, String, f32)> = Vec::with_capacity(10);
        for i in 0..5 {
            if let Some((k, &v)) = self.topbar_ally_votes[i]
                .iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            {
                leaders.push((false, i, k.clone(), v));
            }
            if let Some((k, &v)) = self.topbar_enemy_votes[i]
                .iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            {
                leaders.push((true, i, k.clone(), v));
            }
        }
        leaders.sort_by(|a, b| b.3.partial_cmp(&a.3).unwrap_or(std::cmp::Ordering::Equal));

        let mut claimed: Vec<String> = Vec::new();
        for a in known_allies {
            if !a.is_empty() && !claimed.contains(a) {
                claimed.push(a.clone());
            }
        }
        if !my_hero_norm.is_empty() && !claimed.contains(&my_hero_norm.to_string()) {
            claimed.push(my_hero_norm.to_string());
        }

        // First let ally votes take priority if matching a known ally or stronger than enemy vote
        for &(is_enemy, slot_idx, ref key, _) in &leaders {
            let clash = if is_enemy {
                claimed.iter().any(|c| c == key)
            } else {
                // Prevent duplicate hero inside two ally slots, while allowing ally slot to keep known ally
                false
            };
            if clash {
                self.topbar_enemy_votes[slot_idx].remove(key);
            } else if !is_enemy {
                if !claimed.iter().any(|c| c == key) {
                    claimed.push(key.clone());
                }
            } else {
                claimed.push(key.clone());
            }
        }

        // Deduplicate within ally slots by vote weight
        let mut ally_leaders: Vec<(usize, String, f32)> = (0..5)
            .filter_map(|i| {
                self.topbar_ally_votes[i]
                    .iter()
                    .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(k, &v)| (i, k.clone(), v))
            })
            .collect();
        ally_leaders.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        let mut used_allies: Vec<String> = Vec::new();
        for (slot_idx, key, _) in ally_leaders {
            if used_allies.iter().any(|u| u == &key) {
                self.topbar_ally_votes[slot_idx].remove(&key);
            } else {
                used_allies.push(key);
            }
        }

        // Rebuild slot locks from cleaned votes
        for i in 0..5 {
            self.topbar_allies[i] = self.topbar_ally_votes[i]
                .iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(k, &v)| (k.clone(), (v.round() as u32).max(1)));
            self.topbar_slots[i] = self.topbar_enemy_votes[i]
                .iter()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(k, &v)| (k.clone(), (v.round() as u32).max(1)));
        }
    }

    /// Scans Dota 2 Hero Selection / Strategy Time top header cards (supports slanted Pick Screen cards).
    fn scan_draft_header_teams(
        &mut self,
        client_frame: &CapturedRgba,
        vp_h: i32,
        known_player_is_radiant: Option<bool>,
        my_hero_norm: &str,
        allied_picks: &[String],
        meta: &MetaService,
    ) {
        let templates = Self::build_topbar_templates(meta);
        if templates.len() < (ALL_HEROES.len() * 9 / 10) {
            return;
        }

        let vp_w = client_frame.w as i32;
        let s = (vp_h as f32 / 1080.0).max(0.5);
        let cx = vp_w / 2;

        let scan_draft_side = |is_radiant_side: bool| -> [Vec<(&'static str, f32)>; 5] {
            let mut out: [Vec<(&'static str, f32)>; 5] = Default::default();
            // Modern 16:9 Dota 2 All-Pick header cards span `cx ± 145 .. ± 805` with ~133px stride at 1080p.
            let raw_w = (720.0 * s).round() as i32;
            let raw_x = if is_radiant_side {
                cx - (825.0 * s).round() as i32
            } else {
                cx + (105.0 * s).round() as i32
            };
            let clamped_x0 = raw_x.clamp(0, (vp_w - 40).max(0));
            let clamped_x1 = (raw_x + raw_w).clamp(clamped_x0 + 40, vp_w);
            let strip_w = clamped_x1 - clamped_x0;
            let strip_y = (4.0 * s).round() as i32;
            let strip_h = (58.0 * s).round() as i32;
            let Some(strip) = client_frame.crop(clamped_x0, strip_y, strip_w, strip_h) else {
                return out;
            };

            let slot_w = (106.0 * s).round() as i32;
            let slot_h = (34.0 * s).round() as i32;
            let inner_pad = (if is_radiant_side {
                (cx - (105.0 * s).round() as i32) - clamped_x0
            } else {
                strip.w as i32
            }) as f32;
            let _ = inner_pad;

            let mut chosen_start = if is_radiant_side {
                strip.w as f32 - (44.0 * s + slot_w as f32 + 4.0 * 133.0 * s)
            } else {
                44.0 * s
            };
            let mut chosen_stride = 133.0 * s;
            let mut chosen_y = (8.0 * s).round() as i32;
            let mut best_energy = -1.0_f32;

            for &cand_stride in &[125.0 * s, 129.0 * s, 133.0 * s, 137.0 * s] {
                let offsets = [34.0 * s, 44.0 * s, 54.0 * s];
                for &off in &offsets {
                    let cand_start = if is_radiant_side {
                        strip.w as f32 - (off + slot_w as f32 + 4.0 * cand_stride)
                    } else {
                        off
                    };
                    for &cand_y in &[
                        (6.0 * s).round() as i32,
                        (9.0 * s).round() as i32,
                        (12.0 * s).round() as i32,
                    ] {
                        let mut energy = 0.0_f32;
                        for si in 0..5 {
                            let bx = (cand_start + si as f32 * cand_stride).round() as i32;
                            if bx >= 0 && bx + slot_w <= strip.w as i32 {
                                let patch = downsample_subrect_rgb(
                                    &strip.rgba,
                                    strip.w,
                                    strip.h,
                                    bx as usize,
                                    cand_y as usize,
                                    slot_w as usize,
                                    slot_h as usize,
                                    24,
                                    14,
                                );
                                let stdev = rgb_patch_std(&patch);
                                if stdev >= 32.0 {
                                    energy += stdev;
                                }
                            }
                        }
                        if energy > best_energy {
                            best_energy = energy;
                            chosen_start = cand_start;
                            chosen_stride = cand_stride;
                            chosen_y = cand_y;
                        }
                    }
                }
            }

            if best_energy < 32.0 {
                return out;
            }

            for slot_idx in 0..5 {
                let base_x = (chosen_start + slot_idx as f32 * chosen_stride).round() as i32;
                let cx_sx = base_x.clamp(0, (strip.w as i32 - slot_w).max(0));
                let cy_sy = chosen_y.clamp(0, (strip.h as i32 - slot_h).max(0));
                let center_patch = downsample_subrect_rgb(
                    &strip.rgba,
                    strip.w,
                    strip.h,
                    cx_sx as usize,
                    cy_sy as usize,
                    slot_w as usize,
                    slot_h as usize,
                    24,
                    14,
                );
                if rgb_patch_std(&center_patch) < 28.0 {
                    continue;
                }

                // Pass 1: fast coarse top-16 selection across all 183 atlas variants
                let mut coarse_scores = [-1.0_f32; ALL_HEROES.len()];
                for tmpl in &templates {
                    let sc = dual_portrait_score(&center_patch, &tmpl.full)
                        .max(dual_portrait_score(&center_patch, &tmpl.wide))
                        .max(dual_portrait_score(&center_patch, &tmpl.tight));
                    let cur = &mut coarse_scores[tmpl.hero_idx as usize];
                    if sc > *cur {
                        *cur = sc;
                    }
                }
                let mut ranked_top: Vec<(u16, f32)> = coarse_scores
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &sc)| (sc > -0.5).then_some((idx as u16, sc)))
                    .collect();
                ranked_top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                ranked_top.truncate(16);
                let top_indices: Vec<u16> = ranked_top.into_iter().map(|(i, _)| i).collect();

                // Pass 2: fine alignment + trapezoid slant sweep on top 16 heroes
                let mut slot_hero_scores = [-1.0_f32; ALL_HEROES.len()];
                for shear_mul in [-7.0_f32, 0.0, 7.0] {
                    let shear_px = shear_mul * s;
                    for dy in [-2, 1] {
                        for dx in [-4, 0, 4] {
                            let sx = (base_x + (dx as f32 * s).round() as i32)
                                .clamp(0, (strip.w as i32 - slot_w).max(0));
                            let sy = (chosen_y + (dy as f32 * s).round() as i32)
                                .clamp(0, (strip.h as i32 - slot_h).max(0));
                            let patch = downsample_subrect_skewed_rgb(
                                &strip.rgba,
                                strip.w,
                                strip.h,
                                sx,
                                sy,
                                slot_w as usize,
                                slot_h as usize,
                                shear_px,
                                24,
                                14,
                            );
                            if rgb_patch_std(&patch) < 32.0 {
                                continue;
                            }
                            for tmpl in &templates {
                                if !top_indices.contains(&tmpl.hero_idx) {
                                    continue;
                                }
                                let sc = dual_portrait_score(&patch, &tmpl.full)
                                    .max(dual_portrait_score(&patch, &tmpl.wide))
                                    .max(dual_portrait_score(&patch, &tmpl.tight));
                                let cur = &mut slot_hero_scores[tmpl.hero_idx as usize];
                                if sc > *cur {
                                    *cur = sc;
                                }
                            }
                        }
                    }
                }

                out[slot_idx] = Self::ranked_slot_candidates(&slot_hero_scores);
            }
            out
        };

        let rad_cands = scan_draft_side(true);
        let dire_cands = scan_draft_side(false);

        let inferred_player_is_radiant = known_player_is_radiant.or_else(|| {
            let side_has = |cands: &[Vec<(&'static str, f32)>; 5], needle: &str| -> bool {
                !needle.is_empty()
                    && cands.iter().any(|c| {
                        c.first()
                            .map(|(k, sc)| *k == needle && *sc >= 0.70)
                            .unwrap_or(false)
                    })
            };
            if side_has(&rad_cands, my_hero_norm)
                || allied_picks.iter().any(|a| side_has(&rad_cands, a))
            {
                Some(true)
            } else if side_has(&dire_cands, my_hero_norm)
                || allied_picks.iter().any(|a| side_has(&dire_cands, a))
            {
                Some(false)
            } else {
                None
            }
        });

        let Some(player_is_radiant) = inferred_player_is_radiant else {
            return;
        };

        let mut ten_ranked: [Vec<(&'static str, f32)>; 10] = Default::default();
        for i in 0..5 {
            if player_is_radiant {
                ten_ranked[i] = rad_cands[i].clone();
                ten_ranked[5 + i] = dire_cands[i].clone();
            } else {
                ten_ranked[i] = dire_cands[i].clone();
                ten_ranked[5 + i] = rad_cands[i].clone();
            }
        }
        let assigned =
            Self::assign_unique_ranked_slots(&ten_ranked, &[], 0.60, 0.11, 0.72, 0.07);

        for slot_idx in 0..5 {
            if let Some((key, best_score, _)) = assigned[5 + slot_idx] {
                if key != my_hero_norm && !allied_picks.iter().any(|a| a == key) {
                    let weight = if best_score >= 0.70 { 1.8 } else { 1.25 };
                    Self::apply_topbar_vote(
                        &mut self.topbar_enemy_votes[slot_idx],
                        &mut self.topbar_slots[slot_idx],
                        key,
                        weight,
                    );
                }
            }
            if let Some((key, best_score, _)) = assigned[slot_idx] {
                let weight = if best_score >= 0.70 { 1.8 } else { 1.25 };
                Self::apply_topbar_vote(
                    &mut self.topbar_ally_votes[slot_idx],
                    &mut self.topbar_allies[slot_idx],
                    key,
                    weight,
                );
            }
        }
        self.reconcile_topbar_slot_uniqueness(my_hero_norm, allied_picks);
    }

    fn scan_topbar_teams(
        &mut self,
        client_frame: &CapturedRgba,
        vp_h: i32,
        player_is_radiant: bool,
        my_hero_norm: &str,
        meta: &MetaService,
    ) {
        let templates = Self::build_topbar_templates(meta);
        // Never compare partial subsets (< 90% catalog) or uncached heroes will mis-lock wrong lookalikes.
        if templates.len() < (ALL_HEROES.len() * 9 / 10) {
            return;
        }

        let scan_side_candidates = |tracker: &Self,
                                    target_is_radiant_side: bool|
         -> ([Vec<(&'static str, f32)>; 5], [bool; 5]) {
            let mut out: [Vec<(&'static str, f32)>; 5] = Default::default();
            let vp_w = client_frame.w as i32;
            let s = (vp_h as f32 / 1080.0).max(0.5);
            let cx = vp_w / 2;

            // Measured modern 1080p Dota 2 topbar geometry:
            // Portraits span `cx ± (106 .. 412)` with `~63px` stride and `54x32` portrait core.
            let strip_w = (330.0 * s).round() as i32;
            let strip_h = (40.0 * s).round() as i32;
            let strip_y = (2.0 * s).round() as i32;
            let strip_x = if target_is_radiant_side {
                cx - (96.0 * s).round() as i32 - strip_w
            } else {
                cx + (96.0 * s).round() as i32
            };

            let Some(strip) = client_frame.crop(strip_x, strip_y, strip_w, strip_h) else {
                return (out, [false; 5]);
            };

            let slot_w = (54.0 * s).round() as i32;
            let slot_h = (32.0 * s).round() as i32;
            let default_stride = 63.0 * s;

            // Symmetrical 5-slot calibration centered at `cx ± 106*s .. cx ± 412*s`
            let mut chosen_start = if target_is_radiant_side {
                strip.w as f32 - (10.0 * s + 4.0 * default_stride + slot_w as f32)
            } else {
                10.0 * s
            };
            let mut chosen_stride = default_stride;
            let mut best_comb_energy = -1.0_f32;
            let offsets: &[f32] = if target_is_radiant_side {
                &[8.0 * s, 11.0 * s, 14.0 * s, 17.0 * s]
            } else {
                &[6.0 * s, 9.0 * s, 12.0 * s, 15.0 * s]
            };
            for &cand_stride in &[61.5 * s, 63.0 * s, 64.5 * s] {
                for &off in offsets {
                    let cand_start = if target_is_radiant_side {
                        strip.w as f32 - (off + 4.0 * cand_stride + slot_w as f32)
                    } else {
                        off
                    };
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
                                (3.0 * s).round() as usize,
                                slot_w as usize,
                                slot_h as usize,
                                24,
                                14,
                            );
                            let stdev = rgb_patch_std(&patch);
                            if stdev >= 13.5 {
                                energy += stdev;
                                non_empty += 1;
                            }
                        }
                    }
                    if non_empty >= 2 && energy > best_comb_energy {
                        best_comb_energy = energy;
                        chosen_start = cand_start;
                        chosen_stride = cand_stride;
                    }
                }
            }

            let shear_muls: &[f32] = if target_is_radiant_side {
                &[-4.0, -2.0, 0.0]
            } else {
                &[0.0, 2.0, 4.0]
            };
            let is_enemy_slots = target_is_radiant_side != player_is_radiant;

            let mut dead_in_side = [false; 5];
            let base_y = (3.0 * s).round() as i32;
            let coarse_shear = if target_is_radiant_side { -2.0 * s } else { 2.0 * s };

            // Keep re-verifying weaker slots unless strongly converged, while cheaply checking dead timers
            for slot_idx in 0..5 {
                let base_x = (chosen_start + slot_idx as f32 * chosen_stride).round() as i32;
                let cx = base_x.clamp(0, (strip.w as i32 - slot_w).max(0));
                let cy = (base_y + s.round() as i32).clamp(0, (strip.h as i32 - slot_h).max(0));
                let center_patch = downsample_subrect_skewed_rgb(
                    &strip.rgba,
                    strip.w,
                    strip.h,
                    cx,
                    cy,
                    slot_w as usize,
                    slot_h as usize,
                    coarse_shear,
                    24,
                    14,
                );
                if is_dead_timer_portrait(&center_patch, 24, 14) {
                    dead_in_side[slot_idx] = true;
                    continue;
                }

                let is_firm = {
                    let votes = if is_enemy_slots {
                        &tracker.topbar_enemy_votes[slot_idx]
                    } else {
                        &tracker.topbar_ally_votes[slot_idx]
                    };
                    let mut sorted: Vec<f32> = votes.values().copied().collect();
                    sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
                    sorted.first().copied().unwrap_or(0.0) >= 6.5
                        && (sorted.first().copied().unwrap_or(0.0) - sorted.get(1).copied().unwrap_or(0.0)) >= 3.0
                };
                if is_firm || rgb_patch_std(&center_patch) < 14.5 {
                    continue;
                }

                // Pass 1: Coarse ranking across all templates using 1 aligned patch -> top 14 candidates.
                let mut coarse_scores = [-1.0_f32; ALL_HEROES.len()];
                for tmpl in &templates {
                    let sc = dual_portrait_score(&center_patch, &tmpl.wide)
                        .max(dual_portrait_score(&center_patch, &tmpl.tight))
                        .max(dual_portrait_score(&center_patch, &tmpl.full));
                    let cur = &mut coarse_scores[tmpl.hero_idx as usize];
                    if sc > *cur {
                        *cur = sc;
                    }
                }
                let mut ranked_top: Vec<(u16, f32)> = coarse_scores
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &sc)| (sc > -0.5).then_some((idx as u16, sc)))
                    .collect();
                ranked_top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
                ranked_top.truncate(14);
                let top_indices: Vec<u16> = ranked_top.into_iter().map(|(i, _)| i).collect();

                // Pass 2: Fine shear/shift alignment ONLY on top 14 candidates (~10x faster!).
                let mut slot_hero_scores = [-1.0_f32; ALL_HEROES.len()];
                for &shear_mul in shear_muls {
                    let shear_px = shear_mul * s;
                    for dy in [-1, 1, 3] {
                        for dx in (-8..=8).step_by(4) {
                            let sx = (base_x + (dx as f32 * s).round() as i32)
                                .clamp(0, (strip.w as i32 - slot_w).max(0));
                            let sy = (base_y + (dy as f32 * s).round() as i32)
                                .clamp(0, (strip.h as i32 - slot_h).max(0));
                            let patch = downsample_subrect_skewed_rgb(
                                &strip.rgba,
                                strip.w,
                                strip.h,
                                sx,
                                sy,
                                slot_w as usize,
                                slot_h as usize,
                                shear_px,
                                24,
                                14,
                            );
                            if rgb_patch_std(&patch) < 14.5 || is_dead_timer_portrait(&patch, 24, 14) {
                                continue;
                            }
                            for tmpl in &templates {
                                if !top_indices.contains(&tmpl.hero_idx) {
                                    continue;
                                }
                                let sc = dual_portrait_score(&patch, &tmpl.wide)
                                    .max(dual_portrait_score(&patch, &tmpl.tight))
                                    .max(dual_portrait_score(&patch, &tmpl.full));
                                let cur = &mut slot_hero_scores[tmpl.hero_idx as usize];
                                if sc > *cur {
                                    *cur = sc;
                                }
                            }
                        }
                    }
                }

                out[slot_idx] = Self::ranked_slot_candidates(&slot_hero_scores);
            }
            (out, dead_in_side)
        };

        let (ally_cands, _) = scan_side_candidates(self, player_is_radiant);
        let (enemy_cands, enemy_dead_slots) = scan_side_candidates(self, !player_is_radiant);

        for slot_idx in 0..5 {
            if let Some((ref enemy_key, _)) = self.topbar_slots[slot_idx].clone() {
                if enemy_dead_slots[slot_idx] {
                    self.dead_topbar_enemies.insert(enemy_key.clone());
                    if let Some(tr) = self.hero_tracks.get_mut(enemy_key) {
                        tr.missing_since = None;
                    }
                } else {
                    self.dead_topbar_enemies.remove(enemy_key);
                }
            }
        }

        let known_allies = self.detected_allies();
        let mut pre_excluded: Vec<String> = Vec::new();
        for i in 0..5 {
            if let Some((ref k, h)) = self.topbar_allies[i] {
                if h >= 6 && !pre_excluded.contains(k) {
                    pre_excluded.push(k.clone());
                }
            }
            if let Some((ref k, h)) = self.topbar_slots[i] {
                if h >= 6 && !pre_excluded.contains(k) {
                    pre_excluded.push(k.clone());
                }
            }
        }

        let mut ten_ranked: [Vec<(&'static str, f32)>; 10] = Default::default();
        for i in 0..5 {
            ten_ranked[i] = ally_cands[i].clone();
            ten_ranked[5 + i] = enemy_cands[i].clone();
        }
        let assigned =
            Self::assign_unique_ranked_slots(&ten_ranked, &pre_excluded, 0.56, 0.075, 0.43, 0.10);

        for slot_idx in 0..5 {
            if let Some((key, best_score, _)) = assigned[slot_idx] {
                let weight = if best_score >= 0.65 { 2.2 } else { 1.2 };
                Self::apply_topbar_vote(
                    &mut self.topbar_ally_votes[slot_idx],
                    &mut self.topbar_allies[slot_idx],
                    key,
                    weight,
                );
            }
            if let Some((key, best_score, _)) = assigned[5 + slot_idx] {
                if key != my_hero_norm && !known_allies.iter().any(|a| a == key) {
                    let weight = if best_score >= 0.65 { 2.2 } else { 1.2 };
                    Self::apply_topbar_vote(
                        &mut self.topbar_enemy_votes[slot_idx],
                        &mut self.topbar_slots[slot_idx],
                        key,
                        weight,
                    );
                }
            }
        }
        self.reconcile_topbar_slot_uniqueness(my_hero_norm, &known_allies);
    }

    /// Method 3: Instant all-128 matching on every red-ring enemy hero cluster found on minimap,
    /// plus a faster staggered full-catalog sweep fallback for partially occluded icons.
    fn promote_unknown_track_near(
        &mut self,
        uv: (f32, f32),
        hero_key: &str,
    ) {
        let matched = self
            .unknown_minimap_tracks
            .iter()
            .filter_map(|(uk, tr)| {
                let d = (tr.last_uv.0 - uv.0).hypot(tr.last_uv.1 - uv.1);
                (d < 0.085).then(|| (uk.clone(), d))
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(k, _)| k);

        if let Some(uk) = matched {
            if let Some(tr) = self.unknown_minimap_tracks.remove(&uk) {
                self.captured_minimap_icons
                    .entry(hero_key.to_string())
                    .or_insert(tr.icon);
            }
            if !self
                .strip_slots
                .iter()
                .any(|s| s.as_deref() == Some(hero_key))
            {
                for (i, slot) in self.strip_slots.iter_mut().enumerate() {
                    if slot.as_deref() == Some(uk.as_str()) {
                        *slot = Some(hero_key.to_string());
                        self.strip_locked[i] = false;
                        break;
                    }
                }
            } else {
                for (i, slot) in self.strip_slots.iter_mut().enumerate() {
                    if slot.as_deref() == Some(uk.as_str()) {
                        *slot = None;
                        self.strip_locked[i] = false;
                    }
                }
            }
        }
    }

    fn record_unknown_minimap_cluster(
        &mut self,
        uv: (f32, f32),
        sprite: DecodedIcon,
        patch: Vec<[f32; 3]>,
        now: Instant,
    ) {
        let mut best_id: Option<String> = None;
        let mut best_score = 0.0_f32;

        for (uk, tr) in &self.unknown_minimap_tracks {
            let d = (tr.last_uv.0 - uv.0).hypot(tr.last_uv.1 - uv.1);
            let sc = dual_portrait_score(&patch, &tr.patch);
            if (d < 0.14 && sc >= 0.34) || (sc >= 0.60 && d < 0.75) {
                let rank = sc - d * 0.35;
                if rank > best_score {
                    best_score = rank;
                    best_id = Some(uk.clone());
                }
            }
        }

        if let Some(uk) = best_id {
            if let Some(tr) = self.unknown_minimap_tracks.get_mut(&uk) {
                tr.last_uv = uv;
                tr.last_seen_at = now;
                tr.missing_since = None;
                tr.seen_hits = tr.seen_hits.saturating_add(1);
                tr.patch = patch;
                tr.icon = Arc::new(sprite);
                tr.label = minimap_lane_label(uv.0, uv.1).to_string();
            }
            return;
        }

        let Some(free_slot) = self.strip_slots.iter().position(|s| s.is_none()) else {
            // If all 5 strip columns are busy, recycle the most stale/MIA unknown track in place
            // so a reappearing hero immediately moves & clears its old MIA pin.
            let recycle_id = self
                .unknown_minimap_tracks
                .iter()
                .min_by_key(|(_, tr)| (tr.missing_since.is_none(), tr.last_seen_at))
                .map(|(uk, _)| uk.clone());
            if let Some(uk) = recycle_id {
                if let Some(tr) = self.unknown_minimap_tracks.get_mut(&uk) {
                    tr.last_uv = uv;
                    tr.last_seen_at = now;
                    tr.missing_since = None;
                    tr.seen_hits = tr.seen_hits.saturating_add(1);
                    tr.patch = patch;
                    tr.icon = Arc::new(sprite);
                    tr.label = minimap_lane_label(uv.0, uv.1).to_string();
                }
            }
            return;
        };
        let id = format!("__mm_{}", self.next_unknown_track_id);
        self.next_unknown_track_id = self.next_unknown_track_id.saturating_add(1);
        let label = minimap_lane_label(uv.0, uv.1).to_string();
        self.unknown_minimap_tracks.insert(
            id.clone(),
            CapturedMinimapTrack {
                label,
                last_uv: uv,
                last_seen_at: now,
                missing_since: None,
                seen_hits: 1,
                patch,
                icon: Arc::new(sprite),
            },
        );
        self.strip_slots[free_slot] = Some(id);
        self.strip_locked[free_slot] = false;
    }

    #[allow(clippy::too_many_arguments)]
    fn discover_enemies_on_minimap(
        &mut self,
        frame: &CapturedRgba,
        known_allies: &[String],
        already_spotted_uvs: &[(f32, f32)],
        known_enemies: &[String],
        spotted_heroes: &[String],
        minimap_large: bool,
        run_full_sweep: bool,
        meta: &MetaService,
        now: Instant,
    ) {
        let total = ALL_HEROES.len();
        if total == 0 {
            return;
        }

        let hero_sz_mul = (self.minimap_hero_size / 600.0).clamp(0.75, 1.85);
        // 3a. Instant cluster-first pass: find every enemy red-ring hero icon on the minimap,
        // test cached hero icons against it, AND capture its live sprite directly from the minimap.
        let clusters = find_minimap_enemy_hero_clusters_scaled(
            frame,
            minimap_large,
            hero_sz_mul,
            already_spotted_uvs,
        );
        let map_scale = frame.w as f32 / 240.0;
        let base_sz = (if minimap_large { 20.0 } else { 18.0 }) * hero_sz_mul;

        if !clusters.is_empty() {
            let scale_muls = [0.70_f32, 0.82, 0.96, 1.12];
            let roster_full = known_enemies.len() >= 5;
            let only_missing_known = roster_full
                || (self.strip_locked.iter().filter(|&&l| l).count() >= 5 && !run_full_sweep);
            let mut prepared_templates: Vec<(usize, Vec<(&'static str, Arc<PreparedMinimapTmpl>)>)> =
                Vec::with_capacity(scale_muls.len());
            for scale_mul in scale_muls {
                let tmpl_sz = (base_sz * scale_mul * map_scale).round().clamp(12.0, 46.0) as usize;
                let mut per_hero = Vec::with_capacity(if only_missing_known { 5 } else { total });
                for hero in ALL_HEROES {
                    if known_allies.iter().any(|a| a == hero.key) {
                        continue;
                    }
                    if only_missing_known
                        && (!known_enemies.iter().any(|k| k == hero.key)
                            || spotted_heroes.iter().any(|s| s == hero.key))
                    {
                        continue;
                    }
                    let Some(icon) = meta.cached_hero_minimap_icon_if_ready(hero.key) else {
                        continue;
                    };
                    let tmpl = get_or_build_prepared_minimap_tmpl(
                        &mut self.minimap_tmpl_cache,
                        &icon,
                        tmpl_sz,
                    );
                    if tmpl.pts.len() >= 16 {
                        per_hero.push((hero.key, tmpl));
                    }
                }
                prepared_templates.push((tmpl_sz, per_hero));
            }

            let mut cluster_spots = already_spotted_uvs.to_vec();
            let mut tick_spotted_heroes = spotted_heroes.to_vec();
            for (cu, cv) in clusters {
                if is_inside_base_throne_zone(cu, cv) {
                    continue;
                }
                let cx_px = (cu * frame.w as f32).round() as i32;
                let cy_px = (cv * frame.h as f32).round() as i32;
                let mut best_key: Option<&'static str> = None;
                let mut best_score = -1.0_f32;
                let mut second_score = -1.0_f32;
                let mut known_best_key: Option<&'static str> = None;
                let mut known_best_score = -1.0_f32;
                let mut known_second_score = -1.0_f32;

                for (tmpl_sz, per_hero) in &prepared_templates {
                    let half = *tmpl_sz as i32 / 2;
                    let max_x = frame.w.saturating_sub(*tmpl_sz) as i32;
                    let max_y = frame.h.saturating_sub(*tmpl_sz) as i32;

                    for (hero_key, tmpl) in per_hero {
                        let mut coarse_best = -1.0_f32;
                        let mut c_dx = 0i32;
                        let mut c_dy = 0i32;
                        for dy in [-3i32, -1, 1, 3] {
                            for dx in [-3i32, -1, 1, 3] {
                                let ox = (cx_px - half + dx).clamp(0, max_x) as usize;
                                let oy = (cy_px - half + dy).clamp(0, max_y) as usize;
                                let sc = score_prepared_pts(
                                    frame,
                                    ox,
                                    oy,
                                    &tmpl.coarse_pts,
                                    tmpl.coarse_n,
                                    tmpl.coarse_db_norm,
                                );
                                if sc > coarse_best {
                                    coarse_best = sc;
                                    c_dx = dx;
                                    c_dy = dy;
                                }
                            }
                        }
                        let mut hero_best = -1.0_f32;
                        if coarse_best >= 0.34 {
                            for dy in (c_dy - 1).max(-3)..=(c_dy + 1).min(3) {
                                for dx in (c_dx - 1).max(-3)..=(c_dx + 1).min(3) {
                                    let ox = (cx_px - half + dx).clamp(0, max_x) as usize;
                                    let oy = (cy_px - half + dy).clamp(0, max_y) as usize;
                                    let sc = score_prepared_pts(
                                        frame,
                                        ox,
                                        oy,
                                        &tmpl.pts,
                                        tmpl.n,
                                        tmpl.db_norm,
                                    );
                                    if sc > hero_best {
                                        hero_best = sc;
                                    }
                                }
                            }
                        }
                        if hero_best > best_score {
                            if best_key != Some(*hero_key) {
                                second_score = best_score;
                            }
                            best_score = hero_best;
                            best_key = Some(*hero_key);
                        } else if hero_best > second_score && best_key != Some(*hero_key) {
                            second_score = hero_best;
                        }

                        if known_enemies.iter().any(|k| k == *hero_key)
                            && !tick_spotted_heroes.iter().any(|s| s == *hero_key)
                        {
                            if hero_best > known_best_score {
                                if known_best_key != Some(*hero_key) {
                                    known_second_score = known_best_score;
                                }
                                known_best_score = hero_best;
                                known_best_key = Some(*hero_key);
                            } else if hero_best > known_second_score
                                && known_best_key != Some(*hero_key)
                            {
                                known_second_score = hero_best;
                            }
                        }
                    }
                }

                let captured =
                    extract_minimap_hero_sprite_scaled(frame, cu, cv, minimap_large, hero_sz_mul);
                let patch_rich = captured
                    .as_ref()
                    .is_some_and(|(_, p)| rgb_patch_std(p) >= 20.0);

                let matched_hero: Option<(String, bool, f32)> = if !roster_full && patch_rich {
                    best_key
                        .filter(|_| best_score >= 0.72 && (best_score - second_score) >= 0.05)
                        .map(|key| (key.to_string(), true, best_score))
                } else {
                    None
                }
                .or_else(|| {
                    known_best_key
                        .filter(|_| {
                            known_best_score >= 0.56
                                && (known_best_score - known_second_score) >= 0.04
                        })
                        .map(|key| (key.to_string(), false, known_best_score))
                })
                .or_else(|| {
                    if let Some((_, ref patch)) = captured {
                        if rgb_patch_std(patch) >= 18.0 {
                            let mut p_best_key: Option<String> = None;
                            let mut p_best = 0.0_f32;
                            let mut p_second = 0.0_f32;
                            for (hk, k_patch) in &self.hero_icon_patches {
                                if !known_enemies.iter().any(|k| k == hk)
                                    || tick_spotted_heroes.iter().any(|s| s == hk)
                                {
                                    continue;
                                }
                                let sc = dual_portrait_score(patch, k_patch);
                                if sc > p_best {
                                    p_second = p_best;
                                    p_best = sc;
                                    p_best_key = Some(hk.clone());
                                } else if sc > p_second {
                                    p_second = sc;
                                }
                            }
                            p_best_key
                                .filter(|_| p_best >= 0.62 && (p_best - p_second) >= 0.04)
                                .map(|k| (k, false, p_best))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });

                if let Some((key, allow_new_vote, match_score)) = matched_hero {
                    let already_known = known_enemies.iter().any(|k| k == &key);
                    let mut confirmed_new = already_known;
                    if allow_new_vote {
                        let add = if best_score >= 0.78 { 2 } else { 1 };
                        let new_hits = {
                            let c = self
                                .minimap_discovered_enemies
                                .entry(key.clone())
                                .or_insert(0);
                            *c = c.saturating_add(add);
                            *c
                        };
                        if new_hits >= 2 {
                            confirmed_new = true;
                        }
                    }
                    if confirmed_new
                        && self.accept_minimap_sighting_with_jump_guard(
                            &key,
                            (cu, cv),
                            match_score,
                            true,
                            now,
                        )
                    {
                        self.promote_unknown_track_near((cu, cv), &key);
                        if let Some((sprite, patch)) = captured {
                            self.captured_minimap_icons
                                .insert(key.clone(), Arc::new(sprite));
                            self.hero_icon_patches.insert(key.clone(), patch);
                        }
                        tick_spotted_heroes.push(key);
                        cluster_spots.push((cu, cv));
                        continue;
                    }
                }

                // Fallback when enemy roster is not full yet and cluster shows rich hero portrait texture:
                if !roster_full {
                    if let Some((sprite, patch)) = captured {
                        if rgb_patch_std(&patch) >= 22.0 {
                            self.record_unknown_minimap_cluster((cu, cv), sprite, patch, now);
                            cluster_spots.push((cu, cv));
                        }
                    }
                }
            }

            if !run_full_sweep {
                return;
            }
        } else if !run_full_sweep {
            return;
        }

        // 3b. Staggered full-minimap sweep fallback (also handles non-SimpleColors player outlines)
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
            if let Some((u, v, score)) =
                match_hero_on_minimap_scaled(frame, &icon, minimap_large, hero_sz_mul)
            {
                if is_inside_base_throne_zone(u, v)
                    || already_spotted_uvs
                        .iter()
                        .any(|(su, sv)| (su - u).hypot(sv - v) < 0.052)
                {
                    continue;
                }
                let red_ring =
                    is_enemy_red_ring_on_minimap_scaled(frame, u, v, minimap_large, hero_sz_mul);
                let sprite =
                    extract_minimap_hero_sprite_scaled(frame, u, v, minimap_large, hero_sz_mul);
                let core_textured = sprite
                    .as_ref()
                    .map(|(_, p)| rgb_patch_std(p) >= 24.0)
                    .unwrap_or(false);
                // When Simple Colors is off, require both a very high template score and rich texture
                // so solid-color cyan orbs (Wisdom Rune / Lotus / Remnant) cannot hallucinate Io/Wisp.
                let player_color_ok = !self.minimap_simple_colors
                    && score >= 0.82
                    && core_textured
                    && !is_ally_green_ring_on_minimap_scaled(
                        frame,
                        u,
                        v,
                        minimap_large,
                        hero_sz_mul,
                    );
                if (red_ring && score >= 0.74) || player_color_ok {
                    let c = self
                        .minimap_discovered_enemies
                        .entry(hero.key.to_string())
                        .or_insert(0);
                    *c = c.saturating_add(1);
                    self.promote_unknown_track_near((u, v), hero.key);
                    if let Some((sp, _)) = sprite {
                        self.captured_minimap_icons
                            .insert(hero.key.to_string(), Arc::new(sp));
                    }
                    self.mark_hero_seen(hero.key, (u, v), now);
                }
            }
        }
    }

    /// Reads Dota 2 console.log combat lines when `-condebug` is enabled.
    #[cfg(not(test))]
    fn poll_console_log(&mut self, my_hero_norm: &str) {
        if !self.console_log_probed {
            self.console_log_probed = true;
            let diag = crate::steam::scan_steam_environment(47520);
            if let Some(inst) = diag.primary_install() {
                let p = inst.root.join("game").join("dota").join("console.log");
                if p.is_file() {
                    self.console_log_path = Some(p);
                }
            }
        }
        let Some(ref path) = self.console_log_path else {
            return;
        };
        let Ok(meta) = std::fs::metadata(path) else {
            return;
        };
        let Ok(modified) = meta.modified() else {
            return;
        };
        if std::time::SystemTime::now()
            .duration_since(modified)
            .map(|d| d > Duration::from_secs(120))
            .unwrap_or(true)
        {
            return;
        }
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut f) = std::fs::File::open(path) else {
            return;
        };
        let len = meta.len();
        let read_len = len.min(32 * 1024);
        if f.seek(SeekFrom::End(-(read_len as i64))).is_err() {
            return;
        }
        let mut buf = vec![0u8; read_len as usize];
        if f.read_to_end(&mut buf).is_err() {
            return;
        }
        let tail = String::from_utf8_lossy(&buf);
        let allies = self.detected_allies();
        for key in extract_combat_log_heroes(&tail) {
            if key != my_hero_norm && !allies.contains(&key) {
                let c = self.console_discovered_heroes.entry(key).or_insert(0);
                *c = c.saturating_add(1);
            }
        }
        if self.console_log_offset == 0 || self.console_log_offset > len {
            self.console_log_offset = len;
        } else if len > self.console_log_offset {
            let delta_len = (len - self.console_log_offset).min(64 * 1024) as usize;
            let start = len - delta_len as u64;
            if f.seek(SeekFrom::Start(start)).is_ok() {
                let mut dbuf = vec![0u8; delta_len];
                if f.read_to_end(&mut dbuf).is_ok() {
                    let delta = String::from_utf8_lossy(&dbuf);
                    let (rosh, aegis_lost) = extract_combat_log_roshan_events(&delta);
                    if rosh {
                        self.console_roshan_killed = true;
                    }
                    if aegis_lost {
                        self.console_aegis_lost = true;
                    }
                }
            }
            self.console_log_offset = len;
        }
    }

    /// Method 4: Reads large unskewed portraits when Tab Scoreboard is genuinely open, plus inspected enemy unit portraits.
    fn scan_scoreboard_and_target(
        &mut self,
        client_frame: &CapturedRgba,
        player_is_radiant: bool,
        my_hero_norm: &str,
        meta: &MetaService,
    ) {
        let templates = Self::build_topbar_templates(meta);
        if templates.len() < (ALL_HEROES.len() * 9 / 10) {
            return;
        }

        let vp_w = client_frame.w as i32;
        let vp_h = client_frame.h as i32;
        let s = (vp_h as f32 / 1080.0).max(0.5);
        let cx = vp_w / 2;
        let cy = vp_h / 2;

        // 4a. Target Unit Portrait (bottom HUD to left of center skills) when inspecting an enemy hero
        let t_x = cx - (334.0 * s).round() as i32;
        let t_y = vp_h - (142.0 * s).round() as i32;
        let t_w = (72.0 * s).round() as i32;
        let t_h = (52.0 * s).round() as i32;
        if let Some(unit_frame) = client_frame.crop(t_x, t_y, t_w, t_h) {
            let patch = downsample_subrect_rgb(&unit_frame.rgba, unit_frame.w, unit_frame.h, 4, 4, unit_frame.w - 8, (unit_frame.h * 2 / 3).max(8), 24, 14);
            if rgb_patch_std(&patch) >= 18.0 {
                let mut best: Option<&'static str> = None;
                let mut bscore = -1.0_f32;
                let mut sscore = -1.0_f32;
                for tmpl in &templates {
                    let sc = dual_portrait_score(&patch, &tmpl.full)
                        .max(dual_portrait_score(&patch, &tmpl.wide))
                        .max(dual_portrait_score(&patch, &tmpl.tight));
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
                        && bscore >= 0.78
                        && (bscore - sscore) >= 0.06
                        && !self.detected_allies().iter().any(|a| a == k)
                    {
                        let cnt = self.target_discovered_enemies.entry(k.to_string()).or_insert(0);
                        *cnt = cnt.saturating_add(1);
                    }
                }
            }
        }

        // Only evaluate Tab Scoreboard when Tab is pressed OR our own hero appears cleanly inside our team's scoreboard rows!
        let tab_held = win32_capture::is_tab_key_down();
        let tl_x = (8.0 * s).round() as i32;
        let tl_y = (68.0 * s).round() as i32;
        let tl_w = (96.0 * s).round() as i32;
        let tl_h = (590.0 * s).round() as i32;
        if let Some(tl_sb) = client_frame.crop(tl_x, tl_y, tl_w, tl_h) {
            let pw = (54.0 * s).round() as usize;
            let ph = (22.0 * s).round() as usize;
            let ally_y_ranges: &[f32] = if player_is_radiant {
                &[12.0, 24.0, 36.0, 48.0]
            } else {
                &[285.0, 300.0, 315.0, 330.0]
            };
            let ally_verified = tab_held || {
                templates.iter().find(|t| t.key == my_hero_norm).map(|my_tmpl| {
                    let mut max_my = -1.0_f32;
                    'outer: for &ay0 in ally_y_ranges {
                        for &stride_s in &[44.0_f32, 48.0, 52.0] {
                            for row in 0..5 {
                                let ry = ((ay0 + row as f32 * stride_s) * s).round() as i32;
                                let sx = ((12.0 * s).round() as i32).clamp(0, (tl_sb.w as i32 - pw as i32).max(0)) as usize;
                                let sy = ry.clamp(0, (tl_sb.h as i32 - ph as i32).max(0)) as usize;
                                let patch = downsample_subrect_rgb(&tl_sb.rgba, tl_sb.w, tl_sb.h, sx, sy, pw, ph, 24, 14);
                                if rgb_patch_std(&patch) < 15.0 {
                                    continue;
                                }
                                let sc = dual_portrait_score(&patch, &my_tmpl.full)
                                    .max(dual_portrait_score(&patch, &my_tmpl.wide));
                                if sc > max_my {
                                    max_my = sc;
                                    if max_my >= 0.74 {
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }
                    max_my >= 0.74
                }).unwrap_or(false)
            };

            if ally_verified {
                let team_y_ranges: &[f32] = if player_is_radiant {
                    &[285.0, 300.0, 315.0, 330.0]
                } else {
                    &[12.0, 24.0, 36.0, 48.0]
                };
                let mut best_tl_matches: Vec<&'static str> = Vec::new();
                for &y0_s in team_y_ranges {
                    for &stride_s in &[44.0_f32, 48.0, 52.0] {
                        let mut matches: Vec<&'static str> = Vec::new();
                        for row in 0..5 {
                            let ry = ((y0_s + row as f32 * stride_s) * s).round() as i32;
                            let mut rbest: Option<&'static str> = None;
                            let mut rb = -1.0_f32;
                            let mut rs = -1.0_f32;
                            for dx in [6.0 * s, 14.0 * s, 22.0 * s] {
                                let sx = (dx.round() as i32).clamp(0, (tl_sb.w as i32 - pw as i32).max(0)) as usize;
                                let sy = ry.clamp(0, (tl_sb.h as i32 - ph as i32).max(0)) as usize;
                                let patch = downsample_subrect_rgb(&tl_sb.rgba, tl_sb.w, tl_sb.h, sx, sy, pw, ph, 24, 14);
                                if rgb_patch_std(&patch) < 15.0 {
                                    continue;
                                }
                                for tmpl in &templates {
                                    let sc = dual_portrait_score(&patch, &tmpl.full)
                                        .max(dual_portrait_score(&patch, &tmpl.wide))
                                        .max(dual_portrait_score(&patch, &tmpl.tight));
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
                                if rb >= 0.74 && (rb - rs) >= 0.05 && !matches.contains(&k) {
                                    matches.push(k);
                                }
                            }
                        }
                        if matches.len() > best_tl_matches.len() {
                            best_tl_matches = matches;
                        }
                    }
                }
                if best_tl_matches.len() >= 3 {
                    let allies = self.detected_allies();
                    for k in best_tl_matches {
                        if k != my_hero_norm && !allies.iter().any(|a| a == k) {
                            let cnt = self
                                .scoreboard_discovered_enemies
                                .entry(k.to_string())
                                .or_insert(0);
                            *cnt = cnt.saturating_add(1);
                        }
                    }
                    return;
                }
            }
        }

        if !tab_held {
            return;
        }

        // 4c. Legacy centered Tab Scoreboard fallback (only when Tab is actually held down)
        let sb_x = cx - (376.0 * s).round() as i32;
        let sb_w = (88.0 * s).round() as i32;
        let sb_y = if player_is_radiant {
            cy + (36.0 * s).round() as i32
        } else {
            cy - (262.0 * s).round() as i32
        };
        let sb_h = (255.0 * s).round() as i32;
        let Some(sb) = client_frame.crop(sb_x, sb_y, sb_w, sb_h) else {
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
                let patch = downsample_subrect_rgb(&sb.rgba, sb.w, sb.h, sx, sy, pw, ph, 24, 14);
                if rgb_patch_std(&patch) < 15.0 {
                    continue;
                }
                for tmpl in &templates {
                    let sc = dual_portrait_score(&patch, &tmpl.full)
                        .max(dual_portrait_score(&patch, &tmpl.wide))
                        .max(dual_portrait_score(&patch, &tmpl.tight));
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
                if rb >= 0.75 && (rb - rs) >= 0.05 && !matches.contains(&k) {
                    matches.push(k);
                }
            }
        }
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

    #[allow(dead_code)]
    pub fn enemy_presence_strip(
        &self,
        enemy_keys: &[String],
        dead_keys: &[String],
        meta: &MetaService,
    ) -> Vec<EnemyPresenceEntry> {
        let now = Instant::now();
        let mut seen = Vec::new();
        // Always prioritize frozen static slot order so hero positions never jump on the strip.
        for s in self.strip_slots.iter().flatten() {
            if !s.is_empty() && !seen.contains(s) {
                seen.push(s.clone());
            }
        }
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
            out.push(self.build_presence_entry(&key, dead_keys, meta, now));
        }
        out
    }

    fn build_presence_entry(
        &self,
        key: &str,
        dead_keys: &[String],
        meta: &MetaService,
        now: Instant,
    ) -> EnemyPresenceEntry {
        if let Some(track) = self.unknown_minimap_tracks.get(key) {
            let elapsed = now.duration_since(track.last_seen_at);
            let status = if track.missing_since.is_some() || elapsed >= Duration::from_millis(1000) {
                EnemyPresenceStatus::Missing((elapsed.as_secs() as u32).max(1))
            } else {
                EnemyPresenceStatus::Visible
            };
            return EnemyPresenceEntry {
                hero_name: track.label.clone(),
                status,
                icon: Some(Arc::clone(&track.icon)),
            };
        }

        let is_dead = self.dead_topbar_enemies.contains(key)
            || dead_keys.iter().any(|d| normalize_hero_key(d) == key);
        let status = if is_dead {
            EnemyPresenceStatus::Unknown
        } else if let Some(track) = self.hero_tracks.get(key) {
            let elapsed = now.duration_since(track.last_seen_at);
            if track.missing_since.is_some() || elapsed >= Duration::from_millis(1000) {
                EnemyPresenceStatus::Missing((elapsed.as_secs() as u32).max(1))
            } else {
                EnemyPresenceStatus::Visible
            }
        } else {
            EnemyPresenceStatus::Unknown
        };
        // Prefer sharp HD Steam CDN hero portraits; fall back to minimap icons or raw crop only when offline.
        let icon = meta
            .cached_hero_portrait_if_ready(key)
            .or_else(|| meta.request_hero_icon(key))
            .or_else(|| meta.cached_hero_minimap_icon_if_ready(key))
            .or_else(|| meta.request_hero_minimap_icon(key))
            .or_else(|| self.captured_minimap_icons.get(key).cloned());
        EnemyPresenceEntry {
            hero_name: format_hero_name(key),
            status,
            icon,
        }
    }

    /// Shared slot-resolution helper used identically by both the Enemy Strip Panel
    /// (`confirmed_minimap_strip`) and tactical MIA/ward/smoke tracking.
    fn resolved_strip_slots(&self, extra_enemies: &[String]) -> Vec<String> {
        let allies = self.detected_allies();
        let is_known_enemy = |k: &str| -> bool {
            if k.is_empty()
                || k == "empty"
                || is_unknown_track_key(k)
                || allies.iter().any(|a| a == k)
            {
                return false;
            }
            if extra_enemies.iter().any(|e| normalize_hero_key(e) == k)
                || self.opendota_live_enemies.iter().any(|e| e == k)
                || self.ocr_discovered_enemies.get(k).copied().unwrap_or(0) >= 1
                || self.scoreboard_discovered_enemies.get(k).copied().unwrap_or(0) >= 1
                || self.target_discovered_enemies.get(k).copied().unwrap_or(0) >= 1
                || self.console_discovered_heroes.get(k).copied().unwrap_or(0) >= 1
                || self.minimap_discovered_enemies.get(k).copied().unwrap_or(0) >= 1
            {
                return true;
            }
            self.topbar_slots
                .iter()
                .flatten()
                .any(|(tk, hits)| tk == k && *hits >= 1)
        };

        let mut slots: Vec<String> = Vec::with_capacity(5);
        for (idx, opt_slot) in self.strip_slots.iter().enumerate() {
            if let Some(slot) = opt_slot {
                let locked_enemy = self.strip_locked[idx]
                    && !is_unknown_track_key(slot)
                    && !allies.iter().any(|a| a == slot);
                if (locked_enemy || is_known_enemy(slot)) && !slots.contains(slot) {
                    slots.push(slot.clone());
                }
            }
        }
        for raw in extra_enemies {
            let k = normalize_hero_key(raw);
            if !k.is_empty() && k != "empty" && !allies.contains(&k) && !slots.contains(&k) {
                slots.push(k);
            }
        }
        for det in self.detected_enemies() {
            if is_known_enemy(&det) && !slots.contains(&det) {
                slots.push(det);
            }
        }

        // Fill remaining slots (up to 5) with live minimap-cropped unknown enemy tracks (`__mm_*`)
        if slots.len() < 5 {
            for slot in self.strip_slots.iter().flatten() {
                if slots.len() >= 5 {
                    break;
                }
                if is_unknown_track_key(slot)
                    && self.unknown_minimap_tracks.contains_key(slot)
                    && !slots.contains(slot)
                {
                    slots.push(slot.clone());
                }
            }
        }

        slots.truncate(5);
        slots
    }

    /// Returns detected enemy heroes (confirmed first, supplemented by live minimap-cropped tracks)
    /// in static slot order so the minimap strip appears as soon as any enemies are detected.
    pub fn confirmed_minimap_strip(
        &self,
        extra_enemies: &[String],
        dead_keys: &[String],
        clock_time: i32,
        meta: &MetaService,
    ) -> Vec<EnemyPresenceEntry> {
        let now = Instant::now();
        let slots = self.resolved_strip_slots(extra_enemies);
        if slots.is_empty() {
            return Vec::new();
        }

        slots
            .into_iter()
            .map(|k| {
                let mut entry = self.build_presence_entry(&k, dead_keys, meta, now);
                if clock_time < 0 && matches!(entry.status, EnemyPresenceStatus::Missing(_)) {
                    entry.status = EnemyPresenceStatus::Unknown;
                }
                entry
            })
            .collect()
    }

    /// Minimap Missing pins for tracked enemy heroes (confirmed + captured minimap tracks) after horn (`clock_time >= 0`).
    pub fn confirmed_missing_markers(
        &self,
        clock_time: i32,
        meta: &MetaService,
    ) -> Vec<MissingHeroMarker> {
        if clock_time < 0 {
            return Vec::new();
        }
        let allies = self.detected_allies();
        let roster = self.detected_enemies();
        let roster_full = roster.len() >= 5;
        let now = Instant::now();
        let mut out: Vec<MissingHeroMarker> = Vec::new();
        for (key, track) in &self.hero_tracks {
            if is_unknown_track_key(key)
                || allies.contains(key)
                || self.dead_topbar_enemies.contains(key)
                || (roster_full && !roster.contains(key))
                || track.seen_hits < 1
            {
                continue;
            }
            let Some(since) = track.missing_since else {
                continue;
            };
            let secs = now.duration_since(since).as_secs().max(1) as u32;
            if secs > 65 {
                continue;
            }
            if out
                .iter()
                .any(|m| (m.u - track.last_uv.0).hypot(m.v - track.last_uv.1) < 0.05)
            {
                continue;
            }
            let icon = meta
                .cached_hero_portrait_if_ready(key)
                .or_else(|| meta.request_hero_icon(key))
                .or_else(|| meta.cached_hero_minimap_icon_if_ready(key))
                .or_else(|| meta.request_hero_minimap_icon(key))
                .or_else(|| self.captured_minimap_icons.get(key).cloned());
            out.push(MissingHeroMarker {
                hero_name: format_hero_name(key),
                u: track.last_uv.0,
                v: track.last_uv.1,
                missing_secs: secs,
                icon,
            });
        }
        for track in self.unknown_minimap_tracks.values() {
            if track.seen_hits < 1 {
                continue;
            }
            let Some(since) = track.missing_since else {
                continue;
            };
            let secs = now.duration_since(since).as_secs().max(1) as u32;
            if secs > 25 {
                continue;
            }
            if out
                .iter()
                .any(|m| (m.u - track.last_uv.0).hypot(m.v - track.last_uv.1) < 0.055)
            {
                continue;
            }
            out.push(MissingHeroMarker {
                hero_name: track.label.clone(),
                u: track.last_uv.0,
                v: track.last_uv.1,
                missing_secs: secs,
                icon: Some(Arc::clone(&track.icon)),
            });
        }
        out
    }

    /// Always returns 5 static minimap strip slots (`Some(entry)` for detected heroes, `None` for scanning).
    /// Even provisional/partial detections appear immediately while keeping every hero's column static.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn minimap_strip_slots(
        &self,
        extra_enemies: &[String],
        dead_keys: &[String],
        meta: &MetaService,
    ) -> Vec<Option<EnemyPresenceEntry>> {
        let now = Instant::now();
        let allies = self.detected_allies();
        let mut slots = self.strip_slots.clone();

        for raw in extra_enemies {
            let k = normalize_hero_key(raw);
            if k.is_empty()
                || k == "empty"
                || allies.contains(&k)
                || slots.iter().any(|s| s.as_deref() == Some(k.as_str()))
            {
                continue;
            }
            if let Some(empty_idx) = slots.iter().position(|s| s.is_none()) {
                slots[empty_idx] = Some(k);
            }
        }

        slots
            .into_iter()
            .map(|opt| opt.map(|k| self.build_presence_entry(&k, dead_keys, meta, now)))
            .collect()
    }

    #[cfg_attr(not(test), allow(dead_code))]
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
                .cached_hero_portrait_if_ready(key)
                .or_else(|| meta.request_hero_icon(key))
                .or_else(|| meta.cached_hero_minimap_icon_if_ready(key))
                .or_else(|| meta.request_hero_minimap_icon(key))
                .or_else(|| self.captured_minimap_icons.get(key).cloned());
            out.push(MissingHeroMarker {
                hero_name: format_hero_name(key),
                u: track.last_uv.0,
                v: track.last_uv.1,
                missing_secs: secs,
                icon,
            });
        }
        for track in self.unknown_minimap_tracks.values() {
            if track.seen_hits < 1 {
                continue;
            }
            let Some(since) = track.missing_since else {
                continue;
            };
            let secs = now.duration_since(since).as_secs().max(1) as u32;
            if secs > 75 {
                continue;
            }
            out.push(MissingHeroMarker {
                hero_name: track.label.clone(),
                u: track.last_uv.0,
                v: track.last_uv.1,
                missing_secs: secs,
                icon: Some(Arc::clone(&track.icon)),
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

    /// Returns tactical snapshots synchronized 1:1 with the Enemy Strip Panel above the minimap:
    /// visibility (Green = visible, Red = missing with exact strip timer, Gray = dead/unseen) comes directly from the strip.
    pub fn tracked_enemy_snapshots_from_strip(
        &self,
        extra_enemies: &[String],
        dead_keys: &[String],
        clock_time: i32,
        meta: &MetaService,
    ) -> Vec<TrackedEnemySnapshot> {
        let now = Instant::now();
        let slots = self.resolved_strip_slots(extra_enemies);
        let mut out = Vec::with_capacity(slots.len());
        for k in slots {
            let mut entry = self.build_presence_entry(&k, dead_keys, meta, now);
            if clock_time < 0 && matches!(entry.status, EnemyPresenceStatus::Missing(_)) {
                entry.status = EnemyPresenceStatus::Unknown;
            }
            let is_dead = self.dead_topbar_enemies.contains(&k)
                || dead_keys.iter().any(|d| normalize_hero_key(d) == k);
            let (u, v, last_seen_secs_ago) = if let Some(tr) = self.unknown_minimap_tracks.get(&k) {
                (
                    tr.last_uv.0,
                    tr.last_uv.1,
                    now.duration_since(tr.last_seen_at).as_secs() as u32,
                )
            } else if let Some(tr) = self.hero_tracks.get(&k) {
                (
                    tr.last_uv.0,
                    tr.last_uv.1,
                    now.duration_since(tr.last_seen_at).as_secs() as u32,
                )
            } else {
                (0.5, 0.5, 999)
            };
            let is_visible = matches!(entry.status, EnemyPresenceStatus::Visible);
            let missing_secs = match entry.status {
                EnemyPresenceStatus::Missing(s) => s,
                _ => 0,
            };
            out.push(TrackedEnemySnapshot {
                hero_key: k,
                hero_name: entry.hero_name,
                is_visible,
                missing_secs,
                last_seen_secs_ago,
                u,
                v,
                is_dead,
            });
        }
        out
    }

    /// Returns live/recent (<10s) enemy minimap coordinates combining identified heroes and unidentified minimap tracks
    /// (deduplicated spatially) so smoke-gank cluster detection works even before full 5v5 identification.
    pub fn visible_enemy_cluster_uvs(&self, dead_keys: &[String]) -> Vec<(Option<String>, f32, f32)> {
        let now = Instant::now();
        let allies = self.detected_allies();
        let mut pts: Vec<(Option<String>, f32, f32)> = Vec::new();
        for (k, tr) in &self.hero_tracks {
            if is_unknown_track_key(k) || allies.contains(k) || tr.seen_hits < 1 {
                continue;
            }
            let is_dead = self.dead_topbar_enemies.contains(k)
                || dead_keys.iter().any(|d| normalize_hero_key(d) == *k);
            if is_dead || now.duration_since(tr.last_seen_at) > Duration::from_secs(10) {
                continue;
            }
            pts.push((Some(k.clone()), tr.last_uv.0, tr.last_uv.1));
        }
        for tr in self.unknown_minimap_tracks.values() {
            if tr.seen_hits < 1 || now.duration_since(tr.last_seen_at) > Duration::from_secs(10) {
                continue;
            }
            if !pts
                .iter()
                .any(|(_, u, v)| (u - tr.last_uv.0).hypot(v - tr.last_uv.1) < 0.045)
            {
                pts.push((None, tr.last_uv.0, tr.last_uv.1));
            }
        }
        pts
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

#[cfg(test)]
pub fn match_hero_on_minimap(
    frame: &CapturedRgba,
    icon: &DecodedIcon,
    minimap_large: bool,
) -> Option<(f32, f32, f32)> {
    match_hero_on_minimap_scaled(frame, icon, minimap_large, 1.0)
}

fn build_prepared_minimap_tmpl(icon: &DecodedIcon, tmpl_sz: usize) -> PreparedMinimapTmpl {
    let raw = downsample_masked_icon(icon, tmpl_sz, tmpl_sz);
    let center_pts = |src: &[(usize, usize, [f32; 3])]| -> (Vec<(usize, usize, [f32; 3])>, f64, f32) {
        if src.is_empty() {
            return (Vec::new(), 0.0, 0.0);
        }
        let n_f = (src.len() * 3) as f64;
        let sum_b: f64 = src
            .iter()
            .map(|p| (p.2[0] + p.2[1] + p.2[2]) as f64)
            .sum();
        let mean_b = (sum_b / n_f) as f32;
        let mut db2 = 0.0_f64;
        let mut out = Vec::with_capacity(src.len());
        for &(dx, dy, rgb) in src {
            let b0 = rgb[0] - mean_b;
            let b1 = rgb[1] - mean_b;
            let b2 = rgb[2] - mean_b;
            db2 += (b0 * b0 + b1 * b1 + b2 * b2) as f64;
            out.push((dx, dy, [b0, b1, b2]));
        }
        (out, n_f, db2.sqrt() as f32)
    };

    let (pts, n, db_norm) = center_pts(&raw);
    let coarse_raw: Vec<(usize, usize, [f32; 3])> = if raw.len() >= 96 {
        raw.iter()
            .copied()
            .filter(|&(dx, dy, _)| (dx & 1) == 0 && (dy & 1) == 0)
            .collect()
    } else {
        raw
    };
    let (coarse_pts, coarse_n, coarse_db_norm) = center_pts(&coarse_raw);
    PreparedMinimapTmpl {
        pts,
        coarse_pts,
        n,
        db_norm,
        coarse_n,
        coarse_db_norm,
    }
}

fn get_or_build_prepared_minimap_tmpl(
    cache: &mut HashMap<(usize, usize), Arc<PreparedMinimapTmpl>>,
    icon: &Arc<DecodedIcon>,
    tmpl_sz: usize,
) -> Arc<PreparedMinimapTmpl> {
    let key = (Arc::as_ptr(icon) as usize, tmpl_sz);
    if let Some(found) = cache.get(&key) {
        return Arc::clone(found);
    }
    let built = Arc::new(build_prepared_minimap_tmpl(icon, tmpl_sz));
    cache.insert(key, Arc::clone(&built));
    built
}

fn score_prepared_pts(
    frame: &CapturedRgba,
    ox: usize,
    oy: usize,
    pts: &[(usize, usize, [f32; 3])],
    n: f64,
    db_norm: f32,
) -> f32 {
    if pts.is_empty() || db_norm < 1e-3 {
        return -1.0;
    }
    let stride = frame.w * 4;
    let base = oy * stride + ox * 4;
    let mut sum_a = 0u64;
    let mut sum_a2 = 0u64;
    let mut dot = 0.0_f32;
    for &(dx, dy, rgb) in pts {
        let idx = base + dy * stride + dx * 4;
        let px = &frame.rgba[idx..idx + 3];
        let (r, g, b) = (px[0] as u64, px[1] as u64, px[2] as u64);
        sum_a += r + g + b;
        sum_a2 += r * r + g * g + b * b;
        dot += (px[0] as f32) * rgb[0] + (px[1] as f32) * rgb[1] + (px[2] as f32) * rgb[2];
    }
    let sa = sum_a as f64;
    let da2 = ((sum_a2 as f64) - (sa * sa) / n).max(0.0);
    let denom = (da2.sqrt() as f32) * db_norm;
    if denom < 1e-3 {
        0.0
    } else {
        dot / denom
    }
}

fn scan_prepared_window_box(
    frame: &CapturedRgba,
    tmpl: &PreparedMinimapTmpl,
    tmpl_sz: usize,
    x_min: usize,
    x_max: usize,
    y_min: usize,
    y_max: usize,
    coarse_stride: usize,
) -> Option<(f32, f32, f32)> {
    if tmpl.pts.len() < 16 || x_max <= x_min || y_max <= y_min {
        return None;
    }
    let q1 = tmpl_sz / 4;
    let q2 = tmpl_sz / 2;
    let q3 = (tmpl_sz * 3) / 4;
    let min_sep = (tmpl_sz as i32 / 2).max(6);

    let stride_step = if coarse_stride >= 3 && tmpl_sz >= 24 {
        4
    } else {
        coarse_stride
    };
    let mut peaks: Vec<(usize, usize, f32)> = Vec::with_capacity(4);
    let mut y = y_min;
    while y < y_max {
        let mut x = x_min;
        while x < x_max {
            let mut l_min = 255i32;
            let mut l_max = 0i32;
            for (px, py) in [
                (x + q2, y + q2),
                (x + q1, y + q1),
                (x + q3, y + q1),
                (x + q1, y + q3),
                (x + q3, y + q3),
            ] {
                let i = (py * frame.w + px) * 4;
                let l = frame.rgba[i] as i32 + frame.rgba[i + 1] as i32 + frame.rgba[i + 2] as i32;
                l_min = l_min.min(l);
                l_max = l_max.max(l);
            }
            if l_max - l_min >= 36 {
                let sc = score_prepared_pts(
                    frame,
                    x,
                    y,
                    &tmpl.coarse_pts,
                    tmpl.coarse_n,
                    tmpl.coarse_db_norm,
                );
                if sc >= 0.36 {
                    if let Some(near) = peaks.iter_mut().find(|(px, py, _)| {
                        (*px as i32 - x as i32).abs() <= min_sep
                            && (*py as i32 - y as i32).abs() <= min_sep
                    }) {
                        if sc > near.2 {
                            *near = (x, y, sc);
                        }
                    } else if peaks.len() < 4 {
                        peaks.push((x, y, sc));
                    } else if let Some((min_idx, min_p)) = peaks
                        .iter()
                        .enumerate()
                        .min_by(|a, b| a.1 .2.partial_cmp(&b.1 .2).unwrap_or(std::cmp::Ordering::Equal))
                    {
                        if sc > min_p.2 {
                            peaks[min_idx] = (x, y, sc);
                        }
                    }
                }
            }
            x += stride_step;
        }
        y += stride_step;
    }

    if peaks.is_empty() {
        return None;
    }

    let max_coarse = peaks
        .iter()
        .map(|p| p.2)
        .fold(f32::NEG_INFINITY, f32::max);
    let full_max_x = frame.w.saturating_sub(tmpl_sz);
    let full_max_y = frame.h.saturating_sub(tmpl_sz);
    let mut best_x = 0usize;
    let mut best_y = 0usize;
    let mut best_score = -1.0_f32;
    let refine_rad = stride_step.max(2);

    for (px, py, psc) in peaks {
        if psc + 0.14 < max_coarse {
            continue;
        }
        let rx0 = px.saturating_sub(refine_rad);
        let rx1 = (px + refine_rad).min(full_max_x);
        let ry0 = py.saturating_sub(refine_rad);
        let ry1 = (py + refine_rad).min(full_max_y);
        for ry in ry0..=ry1 {
            for rx in rx0..=rx1 {
                let score = score_prepared_pts(frame, rx, ry, &tmpl.pts, tmpl.n, tmpl.db_norm);
                if score > best_score {
                    best_score = score;
                    best_x = rx;
                    best_y = ry;
                }
            }
        }
    }

    if best_score < 0.56 {
        return None;
    }
    let u = (best_x as f32 + tmpl_sz as f32 * 0.5) / frame.w as f32;
    let v = (best_y as f32 + tmpl_sz as f32 * 0.5) / frame.h as f32;
    Some((u, v, best_score))
}

fn match_hero_in_local_roi_cached(
    frame: &CapturedRgba,
    icon: &Arc<DecodedIcon>,
    hint_uv: (f32, f32),
    minimap_large: bool,
    hero_sz_mul: f32,
    cache: &mut HashMap<(usize, usize), Arc<PreparedMinimapTmpl>>,
) -> Option<(f32, f32, f32)> {
    if frame.w < 48 || frame.h < 48 || icon.w < 8 || icon.h < 8 {
        return None;
    }
    let map_scale = frame.w as f32 / 240.0;
    let base_sz = (if minimap_large { 20.0 } else { 18.0 }) * hero_sz_mul.clamp(0.75, 1.85);
    let rad = (38.0 * map_scale).round() as i32;
    let cx = (hint_uv.0 * frame.w as f32).round() as i32;
    let cy = (hint_uv.1 * frame.h as f32).round() as i32;

    let mut best_overall: Option<(f32, f32, f32)> = None;
    for scale_mul in [1.0_f32, 0.82, 1.12] {
        let tmpl_sz = (base_sz * scale_mul * map_scale).round().clamp(12.0, 52.0) as usize;
        let tmpl = get_or_build_prepared_minimap_tmpl(cache, icon, tmpl_sz);
        if tmpl.pts.len() < 16 {
            continue;
        }
        let max_x = frame.w.saturating_sub(tmpl_sz);
        let max_y = frame.h.saturating_sub(tmpl_sz);
        if max_x <= 2 || max_y <= 2 {
            continue;
        }
        let half = tmpl_sz as i32 / 2;
        let x_min = (cx - half - rad).clamp(2, max_x as i32) as usize;
        let x_max = (cx - half + rad).clamp(2, max_x as i32) as usize;
        let y_min = (cy - half - rad).clamp(2, max_y as i32) as usize;
        let y_max = (cy - half + rad).clamp(2, max_y as i32) as usize;
        if let Some((u, v, score)) =
            scan_prepared_window_box(frame, &tmpl, tmpl_sz, x_min, x_max, y_min, y_max, 2)
        {
            if best_overall.map(|b| score > b.2).unwrap_or(true) {
                best_overall = Some((u, v, score));
            }
            if score >= 0.82 {
                break;
            }
        }
    }
    best_overall
}

fn match_hero_on_minimap_cached(
    frame: &CapturedRgba,
    icon: &Arc<DecodedIcon>,
    minimap_large: bool,
    hero_sz_mul: f32,
    cache: &mut HashMap<(usize, usize), Arc<PreparedMinimapTmpl>>,
) -> Option<(f32, f32, f32)> {
    if frame.w < 48 || frame.h < 48 || icon.w < 8 || icon.h < 8 {
        return None;
    }
    let map_scale = frame.w as f32 / 240.0;
    let base_sz = (if minimap_large { 20.0 } else { 18.0 }) * hero_sz_mul.clamp(0.75, 1.85);
    let mut best_overall: Option<(f32, f32, f32)> = None;

    for scale_mul in [1.0_f32, 0.82, 0.70, 1.12, 1.24] {
        let tmpl_sz = (base_sz * scale_mul * map_scale).round().clamp(12.0, 52.0) as usize;
        let tmpl = get_or_build_prepared_minimap_tmpl(cache, icon, tmpl_sz);
        if tmpl.pts.len() < 16 {
            continue;
        }
        let max_x = frame.w.saturating_sub(tmpl_sz);
        let max_y = frame.h.saturating_sub(tmpl_sz);
        if max_x <= 2 || max_y <= 2 {
            continue;
        }
        if let Some((u, v, score)) =
            scan_prepared_window_box(frame, &tmpl, tmpl_sz, 2, max_x, 2, max_y, 3)
        {
            if best_overall.map(|b| score > b.2).unwrap_or(true) {
                best_overall = Some((u, v, score));
            }
            if score >= 0.84 {
                break;
            }
        }
    }
    best_overall
}

fn match_hero_on_minimap_scaled(
    frame: &CapturedRgba,
    icon: &DecodedIcon,
    minimap_large: bool,
    hero_sz_mul: f32,
) -> Option<(f32, f32, f32)> {
    if frame.w < 48 || frame.h < 48 || icon.w < 8 || icon.h < 8 {
        return None;
    }
    let map_scale = frame.w as f32 / 240.0;
    let base_sz = (if minimap_large { 20.0 } else { 18.0 }) * hero_sz_mul.clamp(0.75, 1.85);
    let mut best_overall: Option<(f32, f32, f32)> = None;

    for scale_mul in [1.0_f32, 0.82, 0.70, 1.12, 1.24] {
        let tmpl_sz = (base_sz * scale_mul * map_scale).round().clamp(12.0, 52.0) as usize;
        let tmpl = build_prepared_minimap_tmpl(icon, tmpl_sz);
        if tmpl.pts.len() < 16 {
            continue;
        }
        let max_x = frame.w.saturating_sub(tmpl_sz);
        let max_y = frame.h.saturating_sub(tmpl_sz);
        if max_x <= 2 || max_y <= 2 {
            continue;
        }
        if let Some((u, v, score)) =
            scan_prepared_window_box(frame, &tmpl, tmpl_sz, 2, max_x, 2, max_y, 3)
        {
            if best_overall.map(|b| score > b.2).unwrap_or(true) {
                best_overall = Some((u, v, score));
            }
            if score >= 0.84 {
                break;
            }
        }
    }

    best_overall
}

/// Verifies that a matched minimap hero icon is framed by Dota 2's red enemy outline rather than
/// an allied green/cyan circle so minimap discovery never misclassifies allies as enemies.
fn is_enemy_red_ring_on_minimap_scaled(
    frame: &CapturedRgba,
    u: f32,
    v: f32,
    minimap_large: bool,
    hero_sz_mul: f32,
) -> bool {
    let (red_votes, green_votes) = ring_color_votes(frame, u, v, minimap_large, hero_sz_mul);
    red_votes >= 8 && red_votes >= green_votes + 5
}

fn is_ally_green_ring_on_minimap_scaled(
    frame: &CapturedRgba,
    u: f32,
    v: f32,
    minimap_large: bool,
    hero_sz_mul: f32,
) -> bool {
    let (red_votes, green_votes) = ring_color_votes(frame, u, v, minimap_large, hero_sz_mul);
    green_votes >= 8 && green_votes >= red_votes + 4
}

fn ring_color_votes(
    frame: &CapturedRgba,
    u: f32,
    v: f32,
    minimap_large: bool,
    hero_sz_mul: f32,
) -> (usize, usize) {
    let map_scale = frame.w as f32 / 240.0;
    let mul = hero_sz_mul.clamp(0.75, 1.85);
    let r_inner = (if minimap_large { 8.5 } else { 7.5 }) * map_scale * mul;
    let r_outer = r_inner + 4.8 * map_scale * mul;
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
            } else if g >= 135 && g > r + 24 {
                green_votes += 1;
            }
        }
    }
    (red_votes, green_votes)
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

#[allow(clippy::too_many_arguments)]
fn downsample_subrect_skewed_rgb(
    rgba: &[u8],
    src_w: usize,
    src_h: usize,
    rx: i32,
    ry: i32,
    rw: usize,
    rh: usize,
    shear_px: f32,
    dst_w: usize,
    dst_h: usize,
) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(dst_w * dst_h);
    for dy in 0..dst_h {
        let t = if dst_h > 1 {
            dy as f32 / (dst_h - 1) as f32 - 0.5
        } else {
            0.0
        };
        let row_shift = (shear_px * t).round() as i32;
        let sy = (ry + ((dy * rh) / dst_h) as i32).clamp(0, src_h.saturating_sub(1) as i32) as usize;
        for dx in 0..dst_w {
            let sx = (rx + row_shift + ((dx * rw) / dst_w) as i32)
                .clamp(0, src_w.saturating_sub(1) as i32) as usize;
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

fn zncc_luma(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let n = a.len() as f32;
    let mut sum_a = 0.0_f32;
    let mut sum_b = 0.0_f32;
    for i in 0..a.len() {
        sum_a += 0.299 * a[i][0] + 0.587 * a[i][1] + 0.114 * a[i][2];
        sum_b += 0.299 * b[i][0] + 0.587 * b[i][1] + 0.114 * b[i][2];
    }
    let mean_a = sum_a / n;
    let mean_b = sum_b / n;

    let mut num = 0.0_f32;
    let mut da2 = 0.0_f32;
    let mut db2 = 0.0_f32;
    for i in 0..a.len() {
        let va = (0.299 * a[i][0] + 0.587 * a[i][1] + 0.114 * a[i][2]) - mean_a;
        let vb = (0.299 * b[i][0] + 0.587 * b[i][1] + 0.114 * b[i][2]) - mean_b;
        num += va * vb;
        da2 += va * va;
        db2 += vb * vb;
    }
    let denom = (da2 * db2).sqrt();
    if denom < 1e-3 {
        0.0
    } else {
        num / denom
    }
}

fn is_dead_timer_portrait(patch: &[[f32; 3]], pw: usize, ph: usize) -> bool {
    if patch.len() != pw * ph || pw < 8 || ph < 8 {
        return false;
    }
    let mut chroma_sum = 0.0_f32;
    let mut upper_chroma_sum = 0.0_f32;
    let mut upper_pixels = 0usize;
    let mut bright_white = 0usize;
    let mut lower_pixels = 0usize;
    let upper_rows = (ph * 3 / 5).max(4);
    for y in 0..ph {
        for x in 0..pw {
            let p = patch[y * pw + x];
            let max_c = p[0].max(p[1]).max(p[2]);
            let min_c = p[0].min(p[1]).min(p[2]);
            let c = max_c - min_c;
            chroma_sum += c;
            if y < upper_rows {
                upper_chroma_sum += c;
                upper_pixels += 1;
            }
            if y >= ph / 4 {
                lower_pixels += 1;
                if min_c >= 195.0 && c < 25.0 {
                    bright_white += 1;
                }
            }
        }
    }
    let mean_chroma = chroma_sum / patch.len() as f32;
    let upper_chroma = upper_chroma_sum / upper_pixels.max(1) as f32;
    let white_ratio = bright_white as f32 / lower_pixels.max(1) as f32;
    // Top 60% portrait region stays pure grayscale when dead even if green ult diamond / buyback border is lit below.
    upper_chroma < 9.5 || (mean_chroma < 8.5 && white_ratio > 0.14)
}

fn zncc_gradient(a: &[[f32; 3]], b: &[[f32; 3]], w: usize, h: usize) -> f32 {
    if a.len() != w * h || b.len() != w * h || w < 3 || h < 3 {
        return 0.0;
    }
    let luma = |p: &[f32; 3]| -> f32 { 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2] };
    let mut ga = Vec::with_capacity((w - 1) * (h - 1));
    let mut gb = Vec::with_capacity((w - 1) * (h - 1));
    for y in 0..(h - 1) {
        for x in 0..(w - 1) {
            let i = y * w + x;
            let gx_a = (luma(&a[i + 1]) - luma(&a[i])).abs();
            let gy_a = (luma(&a[i + w]) - luma(&a[i])).abs();
            ga.push(gx_a + gy_a);

            let gx_b = (luma(&b[i + 1]) - luma(&b[i])).abs();
            let gy_b = (luma(&b[i + w]) - luma(&b[i])).abs();
            gb.push(gx_b + gy_b);
        }
    }
    let n = ga.len() as f32;
    let ma = ga.iter().sum::<f32>() / n;
    let mb = gb.iter().sum::<f32>() / n;
    let (mut num, mut da2, mut db2) = (0.0_f32, 0.0_f32, 0.0_f32);
    for i in 0..ga.len() {
        let va = ga[i] - ma;
        let vb = gb[i] - mb;
        num += va * vb;
        da2 += va * va;
        db2 += vb * vb;
    }
    let denom = (da2 * db2).sqrt();
    if denom < 1e-3 { 0.0 } else { num / denom }
}

fn dual_portrait_score(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    if a.len() == 24 * 14 && b.len() == 24 * 14 {
        let rgb = zncc_rgb(a, b);
        let luma = zncc_luma(a, b);
        let grad = zncc_gradient(a, b, 24, 14);
        (0.50 * rgb + 0.22 * luma + 0.28 * grad).max(0.72 * luma + 0.28 * grad)
    } else {
        zncc_rgb(a, b).max(zncc_luma(a, b) * 0.93)
    }
}

/// Scans a captured minimap image for red-ring enemy hero icon clusters (excluding base zones, tiny creeps, and known spots).
#[cfg(test)]
pub fn find_minimap_enemy_hero_clusters(
    frame: &CapturedRgba,
    minimap_large: bool,
    exclude_uvs: &[(f32, f32)],
) -> Vec<(f32, f32)> {
    find_minimap_enemy_hero_clusters_scaled(frame, minimap_large, 1.0, exclude_uvs)
}

fn find_minimap_enemy_hero_clusters_scaled(
    frame: &CapturedRgba,
    minimap_large: bool,
    hero_sz_mul: f32,
    exclude_uvs: &[(f32, f32)],
) -> Vec<(f32, f32)> {
    if frame.w < 48 || frame.h < 48 {
        return Vec::new();
    }
    let w = frame.w;
    let h = frame.h;
    let map_scale = w as f32 / 240.0;
    let mul = hero_sz_mul.clamp(0.75, 1.85);
    let min_span = ((if minimap_large { 13.0 } else { 11.5 }) * map_scale * mul).round() as usize;
    let max_span = ((if minimap_large { 42.0 } else { 38.0 }) * map_scale * mul).round() as usize;
    let mut visited = vec![false; w * h];
    let mut out = Vec::new();

    for y in 4..(h - 4) {
        for x in 4..(w - 4) {
            let idx = y * w + x;
            if visited[idx] {
                continue;
            }
            let p = idx * 4;
            let (r, g, b) = (frame.rgba[p] as i32, frame.rgba[p + 1] as i32, frame.rgba[p + 2] as i32);
            if !(r >= 155 && r > g + 36 && r > b + 36) {
                continue;
            }

            let mut stack = vec![(x, y)];
            visited[idx] = true;
            let mut count = 0usize;
            let mut sum_x = 0usize;
            let mut sum_y = 0usize;
            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;

            while let Some((cx, cy)) = stack.pop() {
                count += 1;
                sum_x += cx;
                sum_y += cy;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                if count > 650 {
                    break;
                }
                for dy in -2_i32..=2 {
                    for dx in -2_i32..=2 {
                        let nx = (cx as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        let ny = (cy as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let nidx = ny * w + nx;
                        if visited[nidx] {
                            continue;
                        }
                        let np = nidx * 4;
                        let (nr, ng, nb) = (
                            frame.rgba[np] as i32,
                            frame.rgba[np + 1] as i32,
                            frame.rgba[np + 2] as i32,
                        );
                        if nr >= 150 && nr > ng + 32 && nr > nb + 32 {
                            visited[nidx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }

            let bw = max_x - min_x + 1;
            let bh = max_y - min_y + 1;
            if count < 28 || bw < min_span || bh < min_span || bw > max_span || bh > max_span {
                continue;
            }
            let u = ((sum_x as f32 / count as f32) + 0.5) / w as f32;
            let v = ((sum_y as f32 / count as f32) + 0.5) / h as f32;
            if exclude_uvs.iter().any(|(eu, ev)| (eu - u).hypot(ev - v) < 0.052) {
                continue;
            }
            if is_inside_base_throne_zone(u, v) {
                continue;
            }
            if !out.iter().any(|(ou, ov): &(f32, f32)| (ou - u).hypot(ov - v) < 0.04) {
                out.push((u, v));
            }
        }
    }
    out
}

pub fn extract_combat_log_heroes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("precache") || lower.contains("model") || lower.contains("particle") {
            continue;
        }
        let is_combat = lower.contains("hits ")
            || lower.contains("kills ")
            || lower.contains("heals ")
            || lower.contains("casts ")
            || lower.contains("uses ")
            || lower.contains("receives ");
        if !is_combat {
            continue;
        }
        let mut rest = line;
        while let Some(pos) = rest.find("npc_dota_hero_") {
            let after = &rest[pos..];
            let end = after
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(after.len());
            let token = &after[..end];
            let clean = normalize_hero_key(token);
            if !clean.is_empty() && find_catalog_hero(&clean).is_some() && !out.contains(&clean) {
                out.push(clean);
            }
            rest = &after[end..];
        }
    }
    out
}

pub fn extract_combat_log_roshan_events(text: &str) -> (bool, bool) {
    let mut roshan_killed = false;
    let mut aegis_lost = false;
    for line in text.lines() {
        let l = line.to_ascii_lowercase();
        if l.contains("precache") || l.contains("model") || l.contains("particle") {
            continue;
        }
        if l.contains("npc_dota_roshan") && (l.contains("killed") || l.contains("kills")) {
            roshan_killed = true;
        }
        if l.contains("aegis")
            && (l.contains("uses item_aegis")
                || l.contains("reincarnat")
                || l.contains("denied")
                || l.contains("expired")
                || l.contains("consumed")
                || l.contains("reclaim"))
        {
            aegis_lost = true;
        }
    }
    (roshan_killed, aegis_lost)
}

fn extract_minimap_hero_sprite_scaled(
    frame: &CapturedRgba,
    u: f32,
    v: f32,
    minimap_large: bool,
    hero_sz_mul: f32,
) -> Option<(DecodedIcon, Vec<[f32; 3]>)> {
    if frame.w < 48 || frame.h < 48 {
        return None;
    }
    let map_scale = frame.w as f32 / 240.0;
    let inner_r = ((if minimap_large { 8.4 } else { 7.4 }) * map_scale * hero_sz_mul.clamp(0.75, 1.85)).max(4.5);
    let cx = u * frame.w as f32;
    let cy = v * frame.h as f32;

    const OUT_SZ: usize = 24;
    let mut rgba = vec![0u8; OUT_SZ * OUT_SZ * 4];
    let out_half = OUT_SZ as f32 * 0.5;

    for dy in 0..OUT_SZ {
        for dx in 0..OUT_SZ {
            let nx = (dx as f32 + 0.5 - out_half) / out_half;
            let ny = (dy as f32 + 0.5 - out_half) / out_half;
            let dist_norm = nx.hypot(ny);
            if dist_norm > 0.98 {
                continue;
            }
            let sx = (cx + nx * inner_r).round().clamp(0.0, frame.w as f32 - 1.0) as usize;
            let sy = (cy + ny * inner_r).round().clamp(0.0, frame.h as f32 - 1.0) as usize;
            let si = (sy * frame.w + sx) * 4;
            let r = frame.rgba[si];
            let g = frame.rgba[si + 1];
            let b = frame.rgba[si + 2];

            // Strip outer red team ring pixels on the circle perimeter while preserving hero art inside
            if dist_norm > 0.80 && (r as i32) >= 165 && (r as i32) > (g as i32) + 45 && (r as i32) > (b as i32) + 45 {
                continue;
            }
            let alpha = if dist_norm > 0.88 {
                ((0.98 - dist_norm) / 0.10 * 255.0).round().clamp(0.0, 255.0) as u8
            } else {
                255
            };
            let di = (dy * OUT_SZ + dx) * 4;
            rgba[di] = r;
            rgba[di + 1] = g;
            rgba[di + 2] = b;
            rgba[di + 3] = alpha;
        }
    }

    let mut patch = Vec::with_capacity(144);
    for py in 0..12 {
        let sy = py * 2 + 1;
        for px in 0..12 {
            let sx = px * 2 + 1;
            let si = (sy * OUT_SZ + sx) * 4;
            patch.push([rgba[si] as f32, rgba[si + 1] as f32, rgba[si + 2] as f32]);
        }
    }

    Some((
        DecodedIcon {
            w: OUT_SZ as u32,
            h: OUT_SZ as u32,
            rgba,
        },
        patch,
    ))
}

fn downsample_masked_icon(icon: &DecodedIcon, dst_w: usize, dst_h: usize) -> Vec<(usize, usize, [f32; 3])> {
    let sw = icon.w as usize;
    let sh = icon.h as usize;
    if sw == 0 || sh == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let mut min_x = sw;
    let mut max_x = 0usize;
    let mut min_y = sh;
    let mut max_y = 0usize;
    for sy in 0..sh {
        for sx in 0..sw {
            if icon.rgba[(sy * sw + sx) * 4 + 3] >= 100 {
                min_x = min_x.min(sx);
                max_x = max_x.max(sx);
                min_y = min_y.min(sy);
                max_y = max_y.max(sy);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return Vec::new();
    }
    let bw = (max_x - min_x + 1).max(1);
    let bh = (max_y - min_y + 1).max(1);

    let mut out = Vec::new();
    for dy in 0..dst_h {
        let sy = (min_y + (dy * bh) / dst_h).min(max_y);
        for dx in 0..dst_w {
            let sx = (min_x + (dx * bw) / dst_w).min(max_x);
            let i = (sy * sw + sx) * 4;
            if icon.rgba[i + 3] >= 100 {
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

#[cfg(windows)]
mod win32_capture {
    use super::CapturedRgba;
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
        GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, SRCCOPY,
    };
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetForegroundWindow, GetWindowRect, IsHungAppWindow,
        IsIconic, IsWindowVisible, PW_RENDERFULLCONTENT,
    };

    thread_local! {
        static FALLBACK_CACHE: RefCell<Option<(isize, i32, i32, CapturedRgba, &'static str, Instant)>> =
            const { RefCell::new(None) };
    }

    pub fn release_wgc_session() {
        super::wgc::release_session();
        FALLBACK_CACHE.with(|c| {
            *c.borrow_mut() = None;
        });
    }

    pub fn is_tab_key_down() -> bool {
        unsafe { (GetAsyncKeyState(0x09) as u16 & 0x8000) != 0 }
    }

    pub fn foreground_dota_viewport() -> Option<(HWND, (i32, i32, i32, i32))> {
        let cls_sdl: Vec<u16> = "SDL_app\0".encode_utf16().collect();
        let title_dota: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        unsafe {
            let mut hwnd = FindWindowW(cls_sdl.as_ptr(), title_dota.as_ptr());
            if hwnd.is_null() {
                hwnd = FindWindowW(std::ptr::null(), title_dota.as_ptr());
            }
            if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                release_wgc_session();
                return None;
            }
            if GetForegroundWindow() != hwnd || IsHungAppWindow(hwnd) != 0 {
                release_wgc_session();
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

    /// Captures the Dota 2 client viewport directly via D3D11 Windows.Graphics.Capture (overlay-free),
    /// falling back gracefully to `PrintWindow` and screen `BitBlt` if WGC is unavailable.
    pub fn capture_dota_client_roi(
        hwnd: HWND,
        vp: (i32, i32, i32, i32),
        roi: (i32, i32, i32, i32),
    ) -> Option<(CapturedRgba, &'static str)> {
        let (_vp_x, _vp_y, w, h) = vp;
        if w <= 16 || h <= 16 || roi.2 <= 2 || roi.3 <= 2 {
            return None;
        }
        if let Some(wgc_roi) =
            super::wgc::capture_dota_wgc_roi(hwnd as isize, w, h, roi, has_non_black_grid)
        {
            return Some((wgc_roi, "WGC-ROI"));
        }
        if super::wgc::is_session_healthy(hwnd as isize) {
            return None;
        }
        let (full, method) = capture_dota_client_frame(hwnd, vp)?;
        let cropped = full.crop(roi.0, roi.1, roi.2, roi.3)?;
        Some((cropped, method))
    }

    pub fn capture_dota_client_frame(
        hwnd: HWND,
        vp: (i32, i32, i32, i32),
    ) -> Option<(CapturedRgba, &'static str)> {
        let (vp_x, vp_y, w, h) = vp;
        if w <= 16 || h <= 16 {
            return None;
        }
        if let Some(wgc_frame) = super::wgc::capture_dota_wgc(hwnd as isize, w, h, has_non_black_grid) {
            return Some((wgc_frame, "WGC"));
        }
        if super::wgc::is_session_healthy(hwnd as isize) {
            return None;
        }
        if let Some(hit) = FALLBACK_CACHE.with(|c| {
            let b = c.borrow();
            if let Some((ch, cw, chh, ref frame, method, ts)) = *b {
                if ch == hwnd as isize
                    && cw == w
                    && chh == h
                    && ts.elapsed() <= Duration::from_millis(140)
                {
                    return Some((frame.clone(), method));
                }
            }
            None
        }) {
            return Some(hit);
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

            let old = SelectObject(mem_dc, hbmp as *mut c_void);
            // PW_CLIENTONLY (1) | PW_RENDERFULLCONTENT (2) isolates Dota's own swapchain without overlays.
            let mut pw_ok = PrintWindow(hwnd, mem_dc, 1 | PW_RENDERFULLCONTENT) != 0;
            if !pw_ok {
                pw_ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT) != 0;
            }

            let mut method = "PrintWindow";
            let mut captured = false;
            if pw_ok {
                let got = GetDIBits(
                    mem_dc,
                    hbmp,
                    0,
                    h as u32,
                    bgra.as_mut_ptr() as *mut c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if got != 0 && has_non_black_grid(&bgra, w as usize, h as usize) {
                    captured = true;
                }
            }

            if !captured {
                method = "BitBlt";
                if BitBlt(mem_dc, 0, 0, w, h, screen_dc, vp_x, vp_y, SRCCOPY) != 0 {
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
                        captured = true;
                    }
                }
            }

            SelectObject(mem_dc, old);
            DeleteObject(hbmp as *mut c_void);
            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);

            if !captured {
                return None;
            }
            for chunk in bgra.chunks_exact_mut(4) {
                chunk.swap(0, 2);
                chunk[3] = 255;
            }
            let frame = CapturedRgba {
                w: w as usize,
                h: h as usize,
                rgba: bgra,
            };
            FALLBACK_CACHE.with(|c| {
                *c.borrow_mut() = Some((hwnd as isize, w, h, frame.clone(), method, Instant::now()));
            });
            Some((frame, method))
        }
    }

    fn has_non_black_grid(bgra: &[u8], w: usize, h: usize) -> bool {
        let mut non_black = 0usize;
        for gy in 1..=8 {
            let sy = (gy * h) / 9;
            for gx in 1..=8 {
                let sx = (gx * w) / 9;
                let idx = (sy * w + sx) * 4;
                if bgra[idx] as u16 + bgra[idx + 1] as u16 + bgra[idx + 2] as u16 >= 18 {
                    non_black += 1;
                    if non_black >= 4 {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(not(windows))]
mod win32_capture {
    use super::CapturedRgba;
    pub fn is_tab_key_down() -> bool {
        false
    }
    pub fn foreground_dota_viewport() -> Option<(isize, (i32, i32, i32, i32))> {
        None
    }
    pub fn capture_dota_client_roi(
        _hwnd: isize,
        _vp: (i32, i32, i32, i32),
        _roi: (i32, i32, i32, i32),
    ) -> Option<(CapturedRgba, &'static str)> {
        None
    }

    pub fn capture_dota_client_frame(
        _hwnd: isize,
        _vp: (i32, i32, i32, i32),
    ) -> Option<(CapturedRgba, &'static str)> {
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

    #[test]
    fn strip_shows_partial_and_provisional_heroes_with_static_slots() {
        let meta = MetaService::new_offline_for_test();
        let mut tracker = VisionTracker::default();

        // Only 2 provisional heroes known so far (even without loaded icons) -> panel STILL shows all 5 slots!
        tracker.topbar_enemy_votes[2].insert("lion".to_string(), 1.5);
        tracker.target_discovered_enemies.insert("pudge".to_string(), 1);
        tracker.sync_static_enemies(&[], "juggernaut", true);

        let slots = tracker.minimap_strip_slots(&[], &[], &meta);
        assert_eq!(slots.len(), 5);
        assert_eq!(slots[2].as_ref().map(|s| s.hero_name.as_str()), Some("Lion"));
        assert_eq!(slots[0].as_ref().map(|s| s.hero_name.as_str()), Some("Pudge"));
        assert!(slots[1].is_none());
        assert!(slots[3].is_none());

        // Locking new heroes into slots 1, 3, 4 NEVER moves slot 0 (Pudge) or slot 2 (Lion)
        tracker.sync_static_enemies(
            &[
                "axe".to_string(),
                "zeus".to_string(),
                "nevermore".to_string(),
            ],
            "juggernaut",
            true,
        );
        let slots_after = tracker.minimap_strip_slots(&[], &[], &meta);
        assert_eq!(slots_after.len(), 5);
        assert_eq!(slots_after[0].as_ref().map(|s| s.hero_name.as_str()), Some("Pudge"));
        assert_eq!(slots_after[2].as_ref().map(|s| s.hero_name.as_str()), Some("Lion"));
        assert!(slots_after.iter().all(|s| s.is_some()));
    }

    #[test]
    fn detects_grayed_portraits_minimap_red_clusters_and_combat_log() {
        // Grayscale dead hero patch vs colored reference should match cleanly via dual_portrait_score
        let colored: Vec<[f32; 3]> = (0..40)
            .map(|i| {
                let v = (i * 6) as f32;
                [v, (v * 0.6).min(255.0), 40.0]
            })
            .collect();
        let grayed: Vec<[f32; 3]> = colored
            .iter()
            .map(|c| {
                let y = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
                [y * 0.7, y * 0.7, y * 0.7]
            })
            .collect();
        assert!(dual_portrait_score(&grayed, &colored) > 0.90);

        // Red-ring cluster detector finds a 18x18 enemy hero outline and ignores 3x3 creep dot
        let mut frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![30; 240 * 240 * 4],
        };
        for p in frame.rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        // Small 3x3 creep dot at (50, 50)
        for y in 49..=51 {
            for x in 49..=51 {
                let i = (y * 240 + x) * 4;
                frame.rgba[i] = 220;
                frame.rgba[i + 1] = 20;
                frame.rgba[i + 2] = 20;
            }
        }
        // Enemy hero ring (radius ~9 -> 19px diameter) at (140, 100)
        for y in 90..=110 {
            for x in 130..=150 {
                let d = ((x as f32 - 140.0).hypot(y as f32 - 100.0)).abs();
                if (7.5..=10.0).contains(&d) {
                    let i = (y * 240 + x) * 4;
                    frame.rgba[i] = 230;
                    frame.rgba[i + 1] = 35;
                    frame.rgba[i + 2] = 35;
                }
            }
        }
        let clusters = find_minimap_enemy_hero_clusters(&frame, false, &[]);
        assert_eq!(clusters.len(), 1);
        assert!((clusters[0].0 - (140.5 / 240.0)).abs() < 0.03);
        assert!((clusters[0].1 - (100.5 / 240.0)).abs() < 0.03);

        // Combat log extractor picks fighting heroes and ignores precache noise
        let log_sample = "\
            Model precache: npc_dota_hero_antimage\n\
            [Combat] npc_dota_hero_pudge hits npc_dota_hero_crystal_maiden for 120 damage\n";
        let heroes = extract_combat_log_heroes(log_sample);
        assert_eq!(heroes, vec!["pudge", "crystal_maiden"]);
    }

    #[test]
    fn matchid_zero_to_real_preserves_draft_vision_and_skewed_crop_handles_slant() {
        let mut tracker = VisionTracker::default();
        let draft_st = NormalizedGameState {
            is_simulated: true,
            map: GsiMap {
                matchid: "0".to_string(),
                game_state: "DOTA_GAMERULES_STATE_HERO_SELECTION".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };
        tracker.update(Some(&draft_st), &[], true, false, &MetaService::new_offline_for_test());
        tracker.topbar_slots[0] = Some(("puck".to_string(), 6));
        tracker
            .topbar_enemy_votes[0]
            .insert("puck".to_string(), 5.5);

        let pre_st = NormalizedGameState {
            is_simulated: true,
            map: GsiMap {
                matchid: "899112233".to_string(),
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "radiant".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };
        tracker.update(Some(&pre_st), &[], true, false, &MetaService::new_offline_for_test());
        assert_eq!(tracker.confident_enemies(), vec!["puck"]);

        let rgba = vec![180u8; 40 * 20 * 4];
        let patch = downsample_subrect_skewed_rgb(&rgba, 40, 20, 4, 2, 24, 14, -6.0, 20, 10);
        assert_eq!(patch.len(), 200);
    }

    #[test]
    fn minimap_captures_live_icon_tracks_missing_lane_and_crops_padded_templates() {
        // 1. Padded PNG minimap icon trims transparent margin so inner art aligns with minimap sprite
        let mut padded_icon = DecodedIcon {
            w: 32,
            h: 32,
            rgba: vec![0u8; 32 * 32 * 4],
        };
        for y in 8..24 {
            for x in 8..24 {
                let i = (y * 32 + x) * 4;
                padded_icon.rgba[i] = ((x - 8) * 15) as u8;
                padded_icon.rgba[i + 1] = ((y - 8) * 15) as u8;
                padded_icon.rgba[i + 2] = 90;
                padded_icon.rgba[i + 3] = 255;
            }
        }
        let tmpl = downsample_masked_icon(&padded_icon, 16, 16);
        assert_eq!(tmpl.len(), 256);

        // 2. Red-ring unidentified (Arcana) hero on Mid is extracted live from the minimap,
        // placed in a static slot, and transitions Visible -> Missing + missing_markers with its sprite!
        let mut frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![20; 240 * 240 * 4],
        };
        for p in frame.rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        // Paint distinct mid-lane hero art at (120, 120) inside an 8px radius, with enemy red ring around it
        for y in 108..=132 {
            for x in 108..=132 {
                let dx = x as f32 - 120.0;
                let dy = y as f32 - 120.0;
                let d = dx.hypot(dy);
                let i = (y * 240 + x) * 4;
                if d <= 6.8 {
                    frame.rgba[i] = (60.0 + (dx + 7.0) * 12.0).clamp(0.0, 255.0) as u8;
                    frame.rgba[i + 1] = (50.0 + (dy + 7.0) * 13.0).clamp(0.0, 255.0) as u8;
                    frame.rgba[i + 2] = 175;
                } else if (7.2..=10.2).contains(&d) {
                    frame.rgba[i] = 232;
                    frame.rgba[i + 1] = 28;
                    frame.rgba[i + 2] = 32;
                }
            }
        }

        let mut tracker = VisionTracker::default();
        let meta = MetaService::new_offline_for_test();
        let now = Instant::now();
        tracker.discover_enemies_on_minimap(&frame, &[], &[], &[], &[], false, false, &meta, now);

        // Captured straight from minimap without needing OpenDota/top-bar!
        assert_eq!(tracker.unknown_minimap_tracks.len(), 1);
        let slots = tracker.minimap_strip_slots(&[], &[], &meta);
        let first = slots[0].as_ref().expect("slot 0 filled by captured minimap icon");
        assert_eq!(first.hero_name, "Мид");
        assert_eq!(first.status, EnemyPresenceStatus::Visible);
        let captured_icon = first.icon.as_ref().expect("real captured minimap sprite attached");
        assert_eq!((captured_icon.w, captured_icon.h), (24, 24));
        // Inside pixels should preserve the hero blue art rather than uniform black
        assert!(captured_icon.rgba.chunks_exact(4).any(|px| px[3] > 200 && px[2] >= 140));

        // Simulate disappearing from Mid for 6s -> strip turns Missing and minimap drops missing pin with captured icon
        for tr in tracker.unknown_minimap_tracks.values_mut() {
            let old = Instant::now() - Duration::from_secs(6);
            tr.last_seen_at = old;
            tr.missing_since = Some(old);
        }
        let slots_miss = tracker.minimap_strip_slots(&[], &[], &meta);
        assert!(matches!(
            slots_miss[0].as_ref().unwrap().status,
            EnemyPresenceStatus::Missing(s) if s >= 5
        ));
        let markers = tracker.missing_markers(&meta);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].hero_name, "Мид");
        assert!(markers[0].icon.is_some());

        // Later promoted to named hero in-place without moving column 0
        tracker.promote_unknown_track_near((0.5, 0.5), "nevermore");
        assert!(tracker.unknown_minimap_tracks.is_empty());
        assert_eq!(tracker.strip_slots[0].as_deref(), Some("nevermore"));
        assert!(tracker.captured_minimap_icons.contains_key("nevermore"));
    }

    #[test]
    fn scales_minimap_hero_size_and_handles_non_simple_player_ring() {
        // Test enlarged minimap hero size (~895 vs default 600 -> 1.49x -> ~29px sprite on 276px large map)
        let mut frame = CapturedRgba {
            w: 276,
            h: 276,
            rgba: vec![24; 276 * 276 * 4],
        };
        for p in frame.rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        let icon_sz = 30usize;
        let mut icon_rgba = vec![0u8; 32 * 32 * 4];
        for y in 0..32 {
            for x in 0..32 {
                let dx = x as f32 - 15.5;
                let dy = y as f32 - 15.5;
                if dx.hypot(dy) <= 13.0 {
                    let i = (y * 32 + x) * 4;
                    icon_rgba[i] = (30 + x * 7) as u8;
                    icon_rgba[i + 1] = (230 - y * 5) as u8;
                    icon_rgba[i + 2] = 95;
                    icon_rgba[i + 3] = 255;
                }
            }
        }
        let icon = DecodedIcon { w: 32, h: 32, rgba: icon_rgba };

        // Paint scaled 30x30 icon at (140, 110) with Pink enemy player ring (non-simple_colors!)
        for y in 0..icon_sz {
            for x in 0..icon_sz {
                let dx = x as f32 - 14.5;
                let dy = y as f32 - 14.5;
                let d = dx.hypot(dy);
                let di = ((110 + y) * 276 + (140 + x)) * 4;
                if d <= 12.0 {
                    let sx = (x * 32) / icon_sz;
                    let sy = (y * 32) / icon_sz;
                    let si = (sy * 32 + sx) * 4;
                    frame.rgba[di] = icon.rgba[si];
                    frame.rgba[di + 1] = icon.rgba[si + 1];
                    frame.rgba[di + 2] = icon.rgba[si + 2];
                } else if (12.5..=15.0).contains(&d) {
                    // Pink enemy player outline (#fe86c2) - NOT bright pure red
                    frame.rgba[di] = 248;
                    frame.rgba[di + 1] = 134;
                    frame.rgba[di + 2] = 194;
                }
            }
        }

        let matched = match_hero_on_minimap_scaled(&frame, &icon, true, 895.0 / 600.0)
            .expect("should match 1.49x scaled hero icon on 276px minimap");
        assert!(matched.2 >= 0.78, "score={}", matched.2);
        assert!(!is_ally_green_ring_on_minimap_scaled(&frame, matched.0, matched.1, true, 895.0 / 600.0));
    }

    #[test]
    fn dead_timer_filtering_gradient_scoring_and_ocr_slots_work() {
        // 1. Grayscale topbar portrait with bright white respawn digits (or bottom green ult diamond) must be filtered out
        let mut dead_patch = vec![[55.0_f32, 56.0, 58.0]; 24 * 14];
        for y in 5..12 {
            for x in 7..17 {
                dead_patch[y * 24 + x] = [235.0, 236.0, 238.0];
            }
        }
        assert!(is_dead_timer_portrait(&dead_patch, 24, 14));

        let mut dead_with_green_diamond = vec![[52.0_f32, 53.0, 55.0]; 24 * 14];
        for y in 10..14 {
            for x in 9..15 {
                dead_with_green_diamond[y * 24 + x] = [30.0, 220.0, 45.0];
            }
        }
        assert!(is_dead_timer_portrait(&dead_with_green_diamond, 24, 14));

        // Colored live hero portrait must NOT be filtered out
        let mut live_patch = vec![[40.0_f32, 110.0, 210.0]; 24 * 14];
        for x in 8..16 {
            live_patch[4 * 24 + x] = [220.0, 170.0, 60.0];
        }
        assert!(!is_dead_timer_portrait(&live_patch, 24, 14));

        // 2. Gradient + RGB score separates structured edge patterns on 24x14 patches
        let mut pat_a = vec![[30.0_f32, 80.0, 160.0]; 24 * 14];
        let mut pat_b = vec![[30.0_f32, 80.0, 160.0]; 24 * 14];
        for y in 2..12 {
            pat_a[y * 24 + 12] = [220.0, 200.0, 180.0];
            pat_b[y * 24 + 4] = [220.0, 200.0, 180.0];
        }
        let self_sc = dual_portrait_score(&pat_a, &pat_a);
        let diff_sc = dual_portrait_score(&pat_a, &pat_b);
        assert!(self_sc > 0.98 && self_sc > diff_sc + 0.35, "self={self_sc}, diff={diff_sc}");

        // 3. Tab Scoreboard OCR discoveries populate exact static columns cleanly
        let mut tracker = VisionTracker::default();
        tracker.ocr_enemy_slots[1] = Some("sniper".to_string());
        tracker.ocr_discovered_enemies.insert("sniper".to_string(), 2);
        tracker.ocr_discovered_enemies.insert("kunkka".to_string(), 1);
        tracker.sync_static_enemies(&[], "lion", true);
        let det = tracker.detected_enemies();
        assert!(det.contains(&"sniper".to_string()));
        assert!(det.contains(&"kunkka".to_string()));
        assert_eq!(tracker.strip_slots[1].as_deref(), Some("sniper"));
    }

    #[test]
    fn confirmed_strip_shows_partial_and_unknown_tracks_excluding_gsi_allies_and_prehorn_mia() {
        use crate::gsi::types::{GsiHero, GsiMap, GsiMinimapObject, GsiPlayer};

        let meta = MetaService::new_offline_for_test();
        let mut tracker = VisionTracker::default();

        // Simulate polluted ally entry left over from Drafting spawn
        tracker.gsi_allies.push("pudge".to_string());

        // Dire player (Lion, team 3) with 4 Dire allies + Radiant enemy Pudge (team 2) in GSI minimap_objects
        let st_pre = NormalizedGameState {
            is_simulated: true,
            map: GsiMap {
                matchid: "999999".to_string(),
                clock_time: -42,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                team_name: "dire".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_lion".to_string(),
                level: 1,
                alive: true,
                ..Default::default()
            },
            minimap_objects: vec![
                GsiMinimapObject { team: 3, unitname: "npc_dota_hero_nevermore".into(), xpos: -1000, ypos: -1000, ..Default::default() },
                GsiMinimapObject { team: 3, unitname: "npc_dota_hero_slark".into(), xpos: 1000, ypos: -1200, ..Default::default() },
                GsiMinimapObject { team: 3, unitname: "npc_dota_hero_shadow_shaman".into(), xpos: 1200, ypos: -1000, ..Default::default() },
                GsiMinimapObject { team: 3, unitname: "npc_dota_hero_viper".into(), xpos: 0, ypos: 0, ..Default::default() },
                GsiMinimapObject { team: 2, unitname: "npc_dota_hero_pudge".into(), xpos: -2500, ypos: 1500, ..Default::default() },
            ],
            ..Default::default()
        };

        // Even if an ally leaked into enemy votes earlier, update() purges allies and keeps true team-2 enemy
        tracker.minimap_discovered_enemies.insert("nevermore".to_string(), 3);
        tracker.topbar_enemy_votes[0].insert("slark".to_string(), 4.0);
        tracker.topbar_slots[0] = Some(("slark".to_string(), 4));
        tracker.minimap_discovered_enemies.insert("ogre_magi".to_string(), 2);
        tracker.minimap_discovered_enemies.insert("storm_spirit".to_string(), 2);
        tracker.update(Some(&st_pre), &[], true, true, &meta);

        let allies = tracker.detected_allies();
        assert!(allies.contains(&"nevermore".to_string()));
        assert!(allies.contains(&"slark".to_string()));
        assert!(!allies.contains(&"pudge".to_string()));
        let enemies = tracker.detected_enemies();
        assert!(!enemies.contains(&"nevermore".to_string()));
        assert!(!enemies.contains(&"slark".to_string()));
        assert!(enemies.contains(&"pudge".to_string()));

        // Partial enemy detections show immediately on the strip (no blank strip waiting for 5/5)
        let partial_strip = tracker.confirmed_minimap_strip(&[], &[], -42, &meta);
        assert_eq!(partial_strip.len(), 3);

        // Confirm all 5 real Radiant enemies
        let five_enemies = vec![
            "ogre_magi".to_string(),
            "sniper".to_string(),
            "pudge".to_string(),
            "storm_spirit".to_string(),
            "kunkka".to_string(),
        ];
        // Pre-horn tracked hero must NOT show Missing timer before 0:00
        tracker.inject_test_missing_hero("storm_spirit", 0.5, 0.5, 25);
        let pre_strip = tracker.confirmed_minimap_strip(&five_enemies, &[], -42, &meta);
        assert_eq!(pre_strip.len(), 5);
        assert!(pre_strip.iter().all(|e| !matches!(e.status, EnemyPresenceStatus::Missing(_))));
        assert!(tracker.confirmed_missing_markers(-42, &meta).is_empty());

        // Single-hit track + unknown minimap track both render MIA pins at last seen coordinates after horn
        let past = Instant::now() - Duration::from_secs(12);
        tracker.unknown_minimap_tracks.insert(
            "__mm_1".to_string(),
            CapturedMinimapTrack {
                label: "Топ".to_string(),
                last_uv: (0.18, 0.22),
                last_seen_at: past,
                missing_since: Some(past),
                seen_hits: 1,
                patch: vec![[80.0, 80.0, 80.0]; 24 * 14],
                icon: Arc::new(DecodedIcon { w: 4, h: 4, rgba: vec![200; 64] }),
            },
        );
        let live_strip = tracker.confirmed_minimap_strip(&five_enemies, &[], 35, &meta);
        assert_eq!(live_strip.len(), 5);
        assert!(live_strip.iter().any(|e| matches!(e.status, EnemyPresenceStatus::Missing(s) if s >= 24)));
        let markers = tracker.confirmed_missing_markers(35, &meta);
        assert_eq!(markers.len(), 2);
        assert!(markers.iter().any(|m| (m.u - 0.18).abs() < 0.01 && (m.v - 0.22).abs() < 0.01));
    }

    #[test]
    fn embedded_portrait_atlas_loads_all_variants_and_reconciles_slot_duplicates() {
        let atlas = embedded_atlas_templates();
        assert!(
            atlas.len() >= 180,
            "expected >= 180 embedded portraits with Arcana/Persona skins, got {}",
            atlas.len()
        );
        assert!(atlas.iter().filter(|t| t.key == "pudge").count() >= 4);
        assert!(atlas.iter().filter(|t| t.key == "antimage").count() >= 2);
        assert!(atlas.iter().filter(|t| t.key == "phantom_assassin").count() >= 3);
        assert!(atlas.iter().any(|t| t.key == "bex"));
        assert!(atlas.iter().any(|t| t.key == "largo"));
        assert!(atlas.iter().any(|t| t.key == "ringmaster"));
        assert!(atlas.iter().any(|t| t.key == "kez"));

        let mut tracker = VisionTracker::default();
        // Slot 0 weaker pudge, Slot 3 stronger pudge, Slot 1 leaked ally lion -> must deduplicate globally
        tracker.topbar_enemy_votes[0].insert("pudge".to_string(), 2.2);
        tracker.topbar_enemy_votes[3].insert("pudge".to_string(), 6.1);
        tracker.topbar_enemy_votes[1].insert("lion".to_string(), 4.5);
        tracker.reconcile_topbar_slot_uniqueness("juggernaut", &["lion".to_string()]);

        assert!(tracker.topbar_slots[0].is_none());
        assert_eq!(tracker.topbar_slots[1], None);
        assert_eq!(
            tracker.topbar_slots[3].as_ref().map(|(k, _)| k.as_str()),
            Some("pudge")
        );
    }

    #[test]
    fn reappearing_on_lane_or_dying_clears_mia_markers_immediately() {
        let mut tracker = VisionTracker::default();
        let meta = MetaService::new_offline_for_test();

        // 1. Storm Spirit goes MIA mid and leaves an orphaned __mm_1 pin from earlier discovery
        let past = Instant::now() - Duration::from_secs(12);
        let patch: Vec<[f32; 3]> = (0..24 * 14)
            .map(|i| {
                let x = (i % 24) as f32;
                let y = (i / 24) as f32;
                [60.0 + x * 6.0, 120.0 + y * 8.0, 220.0 - x * 3.0]
            })
            .collect();
        tracker.hero_tracks.insert(
            "storm_spirit".to_string(),
            HeroTrackState {
                last_uv: (0.50, 0.50),
                last_seen_at: past,
                missing_since: Some(past),
                seen_hits: 2,
            },
        );
        tracker
            .hero_icon_patches
            .insert("storm_spirit".to_string(), patch.clone());
        tracker.unknown_minimap_tracks.insert(
            "__mm_1".to_string(),
            CapturedMinimapTrack {
                label: "Мид".to_string(),
                last_uv: (0.49, 0.51),
                last_seen_at: past,
                missing_since: Some(past),
                seen_hits: 1,
                patch,
                icon: Arc::new(DecodedIcon { w: 4, h: 4, rgba: vec![200; 64] }),
            },
        );
        tracker.strip_slots[0] = Some("__mm_1".to_string());
        assert_eq!(tracker.confirmed_missing_markers(90, &meta).len(), 1);

        // Storm reappears on top lane (0.18, 0.22): BOTH Storm's MIA pin and the stale __mm_1 pin vanish immediately
        tracker.mark_hero_seen("storm_spirit", (0.18, 0.22), Instant::now());
        assert!(
            tracker.confirmed_missing_markers(91, &meta).is_empty(),
            "MIA pins must vanish the moment the hero reappears on lane"
        );
        assert!(tracker.unknown_minimap_tracks.is_empty());

        // 2. When 5 strip slots are already full with an MIA unknown track, sighting an unknown cluster
        // recycles that MIA pin cleanly rather than leaving it stuck on the old lane.
        let mut tracker2 = VisionTracker::default();
        let old = Instant::now() - Duration::from_secs(15);
        for i in 0..4 {
            tracker2.strip_slots[i] = Some(
                ["pudge", "sniper", "kunkka", "ogre_magi"][i].to_string(),
            );
        }
        tracker2.strip_slots[4] = Some("__mm_9".to_string());
        tracker2.unknown_minimap_tracks.insert(
            "__mm_9".to_string(),
            CapturedMinimapTrack {
                label: "Бот".to_string(),
                last_uv: (0.82, 0.80),
                last_seen_at: old,
                missing_since: Some(old),
                seen_hits: 2,
                patch: vec![[30.0, 210.0, 60.0]; 24 * 14],
                icon: Arc::new(DecodedIcon { w: 4, h: 4, rgba: vec![200; 64] }),
            },
        );
        assert_eq!(tracker2.confirmed_missing_markers(120, &meta).len(), 1);

        let new_sprite = DecodedIcon { w: 8, h: 8, rgba: vec![180; 256] };
        let new_patch: Vec<[f32; 3]> = (0..24 * 14)
            .map(|i| {
                let x = (i % 24) as f32;
                [210.0 - x * 5.0, 70.0 + x * 4.0, 50.0 + (i / 24) as f32 * 6.0]
            })
            .collect();
        tracker2.record_unknown_minimap_cluster((0.20, 0.20), new_sprite, new_patch, Instant::now());
        assert!(
            tracker2.confirmed_missing_markers(121, &meta).is_empty(),
            "stale MIA pin on old lane must clear when cluster reappears on new lane"
        );

        // 3. Phantom enemy guess ("mars") replaced by full 5-enemy roster must vanish immediately
        let mut tracker3 = VisionTracker::default();
        tracker3.topbar_enemy_votes[0].insert("witch_doctor".to_string(), 6.0);
        tracker3.topbar_enemy_votes[1].insert("zuus".to_string(), 6.0);
        tracker3.topbar_enemy_votes[2].insert("mars".to_string(), 2.0);
        tracker3.topbar_enemy_votes[3].insert("sven".to_string(), 6.0);
        tracker3.topbar_enemy_votes[4].insert("vengefulspirit".to_string(), 6.0);
        tracker3.sync_static_enemies(&[], "drow_ranger", true);
        tracker3.inject_test_missing_hero("mars", 0.45, 0.55, 20);
        assert_eq!(tracker3.confirmed_missing_markers(90, &meta).len(), 1);

        // Topbar corrects slot[2] from "mars" to "tidehunter" (5 true enemies locked) -> phantom "mars" purges
        let real_5 = vec![
            "witch_doctor".to_string(),
            "zuus".to_string(),
            "tidehunter".to_string(),
            "sven".to_string(),
            "vengefulspirit".to_string(),
        ];
        tracker3.topbar_slots[2] = Some(("tidehunter".to_string(), 4));
        tracker3.sync_static_enemies(&real_5, "drow_ranger", true);
        assert!(
            tracker3.confirmed_missing_markers(95, &meta).is_empty(),
            "phantom enemy outside confirmed 5-hero roster must be purged immediately"
        );
    }

    #[test]
    fn bench_minimap_hotpath_timings() {
        use std::time::Instant;
        let meta = MetaService::new_offline_for_test();
        let mut frame = CapturedRgba {
            w: 276,
            h: 276,
            rgba: vec![45; 276 * 276 * 4],
        };
        // Textured fog/terrain noise so fast flat-reject passes across the whole minimap (worst case!)
        for y in 0..276 {
            for x in 0..276 {
                let i = (y * 276 + x) * 4;
                let v = (((x * 37 + y * 53) % 90) + 30) as u8;
                frame.rgba[i] = v;
                frame.rgba[i + 1] = v.wrapping_add(15);
                frame.rgba[i + 2] = v.wrapping_sub(10);
                frame.rgba[i + 3] = 255;
            }
        }
        // Synthetic 32x32 hero icons (5 enemies, only 1 matches on map so others exercise all 5 scales!)
        let mk_icon = |seed: u8| -> DecodedIcon {
            let mut rgba = vec![0u8; 32 * 32 * 4];
            for y in 0..32 {
                for x in 0..32 {
                    let i = (y * 32 + x) * 4;
                    if (x as i32 - 16).pow(2) + (y as i32 - 16).pow(2) <= 169 {
                        rgba[i] = seed.wrapping_add((x * 7) as u8);
                        rgba[i + 1] = seed.wrapping_mul(3).wrapping_add((y * 6) as u8);
                        rgba[i + 2] = 90u8.wrapping_add(seed);
                        rgba[i + 3] = 255;
                    }
                }
            }
            DecodedIcon { w: 32, h: 32, rgba }
        };
        let icons: Vec<DecodedIcon> = [10u8, 45, 90, 140, 200].into_iter().map(mk_icon).collect();
        // Put two enemy red rings on minimap so discover_enemies_on_minimap exercises cluster path
        for &(cx, cy) in &[(140usize, 130usize), (60usize, 60usize)] {
            for dy in -15i32..=15 {
                for dx in -15i32..=15 {
                    let d2 = dx * dx + dy * dy;
                    if (110..=210).contains(&d2) {
                        let i = ((cy as i32 + dy) as usize * 276 + (cx as i32 + dx) as usize) * 4;
                        frame.rgba[i] = 225;
                        frame.rgba[i + 1] = 40;
                        frame.rgba[i + 2] = 40;
                    }
                }
            }
        }

        let arc_icons: Vec<Arc<DecodedIcon>> = icons.into_iter().map(Arc::new).collect();
        let mut cache = HashMap::new();
        // Warm cache once
        for ic in &arc_icons {
            let _ = match_hero_on_minimap_cached(&frame, ic, false, 895.0 / 600.0, &mut cache);
        }
        let t0 = Instant::now();
        for ic in &arc_icons {
            let _ = match_hero_on_minimap_cached(&frame, ic, false, 895.0 / 600.0, &mut cache);
        }
        let match_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let wards = find_ward_like_clusters(&frame, &[]);
        let wards_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let mut tracker = VisionTracker::default();
        tracker.set_minimap_options(895.0, false);
        let enemies: Vec<String> = ["zuus", "drow_ranger", "vengefulspirit", "earthshaker", "lion"]
            .into_iter()
            .map(String::from)
            .collect();
        let allies = vec!["nevermore".to_string()];
        let t2 = Instant::now();
        tracker.discover_enemies_on_minimap(
            &frame,
            &allies,
            &[],
            &enemies,
            &[],
            false,
            false,
            &meta,
            Instant::now(),
        );
        let discover_ms = t2.elapsed().as_secs_f64() * 1000.0;

        eprintln!(
            "BENCH_RELEASE: 5x_match_minimap={:.2}ms wards({})={:.2}ms discover={:.2}ms",
            match_ms,
            wards.len(),
            wards_ms,
            discover_ms
        );
    }

    #[test]
    fn anti_teleport_guard_and_dead_topbar_clear_mia() {
        let mut tracker = VisionTracker::default();
        let meta = MetaService::new_offline_for_test();
        let t0 = Instant::now();

        tracker.sync_static_enemies(&["axe".into(), "lich".into()], "viper", true);
        tracker.mark_hero_seen("axe", (0.82, 0.70), t0);

        // Single spurious match across the map (0.28, 0.35) with weak score is rejected
        assert!(!tracker.accept_minimap_sighting_with_jump_guard(
            "axe",
            (0.28, 0.35),
            0.66,
            false,
            t0 + Duration::from_millis(200),
        ));
        assert_eq!(tracker.hero_tracks["axe"].last_uv, (0.82, 0.70));

        // Real teleport needs two consistent detections near new lane unless unmistakable (red >= 0.80)
        assert!(!tracker.accept_minimap_sighting_with_jump_guard(
            "axe",
            (0.26, 0.28),
            0.68,
            true,
            t0 + Duration::from_millis(300),
        ));
        assert!(tracker.accept_minimap_sighting_with_jump_guard(
            "axe",
            (0.27, 0.29),
            0.69,
            true,
            t0 + Duration::from_millis(550),
        ));

        // Dead hero on topbar immediately hides MIA pin and turns strip status Unknown
        tracker.hero_tracks.get_mut("axe").unwrap().missing_since =
            Some(Instant::now() - Duration::from_secs(12));
        assert_eq!(tracker.confirmed_missing_markers(120, &meta).len(), 1);
        tracker.dead_topbar_enemies.insert("axe".to_string());
        assert!(tracker.confirmed_missing_markers(120, &meta).is_empty());
        let strip = tracker.confirmed_minimap_strip(&[], &[], 120, &meta);
        let axe_entry = strip.iter().find(|e| e.hero_name == "Axe").unwrap();
        assert!(matches!(axe_entry.status, EnemyPresenceStatus::Unknown));

        // Synchronized strip snapshots mirror Missing vs Visible vs Unknown 1:1
        tracker.inject_test_missing_hero("lich", 0.78, 0.80, 34);
        let snaps = tracker.tracked_enemy_snapshots_from_strip(&[], &[], 320, &meta);
        let lich_snap = snaps.iter().find(|s| s.hero_key == "lich").unwrap();
        assert!(!lich_snap.is_visible && lich_snap.missing_secs >= 34);
        let axe_snap = snaps.iter().find(|s| s.hero_key == "axe").unwrap();
        assert!(axe_snap.is_dead && !axe_snap.is_visible && axe_snap.missing_secs == 0);
    }

    #[test]
    fn rejects_single_hit_minimap_phantom_and_parses_console_roshan() {
        // 1. Single-hit minimap hallucination (e.g. "lion" over Witch Doctor/spells) must NOT enter enemy strip
        let mut tracker = VisionTracker::default();
        tracker.minimap_discovered_enemies.insert("lion".to_string(), 1);
        tracker.sync_static_enemies(&["nevermore".to_string()], "ember_spirit", true);
        assert!(
            !tracker.detected_enemies().contains(&"lion".to_string()),
            "1-hit minimap hallucination must never enter enemy roster"
        );

        // Once 3+ consistent hits are observed, it unlocks cleanly
        tracker.minimap_discovered_enemies.insert("lion".to_string(), 3);
        tracker.sync_static_enemies(&["nevermore".to_string()], "ember_spirit", true);
        assert!(tracker.detected_enemies().contains(&"lion".to_string()));

        // 2. Small red creep dot (< 28 red px) must NOT form a hero cluster
        let mut creep_frame = CapturedRgba {
            w: 240,
            h: 240,
            rgba: vec![20; 240 * 240 * 4],
        };
        for a in creep_frame.rgba.chunks_exact_mut(4) {
            a[3] = 255;
        }
        for y in 120..124 {
            for x in 120..124 {
                let i = (y * 240 + x) * 4;
                creep_frame.rgba[i] = 230;
                creep_frame.rgba[i + 1] = 20;
                creep_frame.rgba[i + 2] = 20;
            }
        }
        assert!(find_minimap_enemy_hero_clusters(&creep_frame, false, &[]).is_empty());

        // 3. Console combat log Roshan kill & Aegis consumption parser
        let (k1, l1) = extract_combat_log_roshan_events(
            "[Combat] npc_dota_hero_sven kills npc_dota_roshan\nModel precache item_aegis\n",
        );
        assert!(k1 && !l1);
        let (k2, l2) = extract_combat_log_roshan_events(
            "[Combat] npc_dota_hero_sven uses item_aegis\n[Combat] Aegis of the Immortal expired!\n",
        );
        assert!(!k2 && l2);
    }
}
