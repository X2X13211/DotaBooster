use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct RawHeroStat {
    pub id: u32,
    pub name: String,
    pub localized_name: String,
    pub img: String,
    pub roles: Vec<String>,
    #[serde(rename = "7_pick")]
    pub div_pick: u64,
    #[serde(rename = "7_win")]
    pub div_win: u64,
    #[serde(rename = "8_pick")]
    pub imm_pick: u64,
    #[serde(rename = "8_win")]
    pub imm_win: u64,
    pub pro_pick: u64,
    pub pro_win: u64,
    pub pro_ban: u64,
    pub pub_pick: u64,
    pub pub_win: u64,
}

impl Default for RawHeroStat {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            localized_name: String::new(),
            img: String::new(),
            roles: Vec::new(),
            div_pick: 0,
            div_win: 0,
            imm_pick: 0,
            imm_win: 0,
            pro_pick: 0,
            pro_win: 0,
            pro_ban: 0,
            pub_pick: 0,
            pub_win: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MetaHero {
    pub id: u32,
    pub key: String,
    pub name: String,
    pub img_path: String,
    pub roles: Vec<String>,
    pub high_picks: u64,
    pub high_wr: f32,
    pub pro_picks: u64,
    pub pro_bans: u64,
    pub meta_score: f32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct RawItemConst {
    pub id: Option<u32>,
    pub dname: Option<String>,
    pub qual: Option<String>,
    pub cost: Option<i32>,
    pub img: Option<String>,
    pub components: Option<Vec<String>>,
    pub created: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct ItemInfo {
    pub name: String,
    pub cost: i32,
    pub qual: String,
    pub img_path: String,
    pub components: Vec<String>,
    pub created: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuneIconKind {
    Water,
    Power,
    Wisdom,
    Bounty,
}

#[derive(Debug, Clone)]
pub struct DecodedIcon {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

enum IconState {
    Pending,
    Ready(Arc<DecodedIcon>),
    Failed,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct RawItemPopularity {
    pub start_game_items: BTreeMap<String, u32>,
    pub early_game_items: BTreeMap<String, u32>,
    pub mid_game_items: BTreeMap<String, u32>,
    pub late_game_items: BTreeMap<String, u32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct RawItemTiming {
    pub hero_id: u32,
    pub item: String,
    pub time: i32,
    pub games: serde_json::Value,
    pub wins: serde_json::Value,
}

fn parse_json_u64(v: &serde_json::Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .unwrap_or(0)
}

#[derive(Debug, Clone, Default)]
pub struct HeroPopularityBuild {
    pub start_items: Vec<String>,
    pub early_items: Vec<String>,
    pub mid_items: Vec<String>,
    pub late_items: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct HeroMatchup {
    pub hero_id: u32,
    pub games_played: u64,
    pub wins: u64,
}

impl HeroMatchup {
    pub fn winrate(&self) -> f32 {
        if self.games_played == 0 {
            50.0
        } else {
            (self.wins as f32 / self.games_played as f32) * 100.0
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Loading,
    Ready { updated_unix: u64, from_cache: bool },
    Error(String),
}

#[derive(Default)]
pub struct MetaDatabase {
    pub status: SyncStatus,
    pub heroes: Vec<MetaHero>,
    pub heroes_by_key: HashMap<String, usize>,
    pub heroes_by_id: HashMap<u32, usize>,
    pub items_by_key: HashMap<String, ItemInfo>,
    pub items_by_id: HashMap<u32, String>,
    pub raw_hero_builds: HashMap<u32, RawItemPopularity>,
    pub hero_builds: HashMap<u32, HeroPopularityBuild>,
    pub hero_item_timings: HashMap<u32, HashMap<String, i32>>,
    pub hero_matchups: HashMap<u32, HashMap<u32, HeroMatchup>>,
    pub pending_hero_fetches: HashMap<u32, u64>,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl MetaDatabase {
    pub fn find_hero(&self, raw_key: &str) -> Option<&MetaHero> {
        let norm = normalize_hero_key(raw_key);
        self.heroes_by_key
            .get(&norm)
            .and_then(|&idx| self.heroes.get(idx))
    }

    pub fn find_hero_by_id(&self, id: u32) -> Option<&MetaHero> {
        self.heroes_by_id
            .get(&id)
            .and_then(|&idx| self.heroes.get(idx))
    }

    pub fn item_cost(&self, raw_item_key: &str) -> i32 {
        let clean = normalize_item_key(raw_item_key);
        self.items_by_key
            .get(&clean)
            .map(|i| i.cost)
            .filter(|&c| c > 0)
            .unwrap_or_else(|| fallback_item_cost(&clean))
    }

    pub fn item_display_name(&self, raw_item_key: &str) -> String {
        let clean = normalize_item_key(raw_item_key);
        self.items_by_key
            .get(&clean)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| crate::gsi::types::format_item_name(raw_item_key))
    }

    pub fn item_img_path(&self, raw_item_key: &str) -> String {
        let clean = normalize_item_key(raw_item_key);
        self.items_by_key
            .get(&clean)
            .map(|i| i.img_path.clone())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| format!("/apps/dota2/images/dota_react/items/{clean}.png"))
    }

    pub fn hero_img_path(&self, raw_hero_key: &str) -> String {
        let clean = normalize_hero_key(raw_hero_key);
        self.find_hero(&clean)
            .map(|h| h.img_path.clone())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| format!("/apps/dota2/images/dota_react/heroes/{clean}.png"))
    }
}

struct IconJob {
    cache_key: String,
    folder: &'static str,
    file_key: String,
    img_path: String,
}

pub struct MetaService {
    pub db: Arc<Mutex<MetaDatabase>>,
    egui_ctx: egui::Context,
    icons: Arc<Mutex<HashMap<String, IconState>>>,
    icon_tx: Mutex<std::sync::mpsc::Sender<IconJob>>,
    refresh_in_flight: Arc<AtomicBool>,
}

impl MetaService {
    pub fn new(egui_ctx: egui::Context) -> Self {
        let db = Arc::new(Mutex::new(MetaDatabase::default()));
        let icons = Arc::new(Mutex::new(HashMap::new()));
        let (icon_tx, icon_rx) = std::sync::mpsc::channel::<IconJob>();
        let shared_rx = Arc::new(Mutex::new(icon_rx));

        for _ in 0..8 {
            let rx_ref = Arc::clone(&shared_rx);
            let icons_ref = Arc::clone(&icons);
            let ctx_ref = egui_ctx.clone();
            std::thread::spawn(move || loop {
                let job = rx_ref.lock().ok().and_then(|rx| rx.recv().ok());
                let Some(j) = job else {
                    break;
                };
                let decoded = load_or_fetch_cached_icon(j.folder, &j.file_key, &j.img_path);
                if let Ok(mut map) = icons_ref.lock() {
                    match decoded {
                        Some(ic) => {
                            map.insert(j.cache_key, IconState::Ready(Arc::new(ic)));
                        }
                        None => {
                            map.insert(j.cache_key, IconState::Failed);
                        }
                    }
                }
                ctx_ref.request_repaint();
            });
        }

        let svc = Self {
            db,
            egui_ctx,
            icons,
            icon_tx: Mutex::new(icon_tx),
            refresh_in_flight: Arc::new(AtomicBool::new(false)),
        };
        svc.load_cached_and_refresh(false);
        svc.prewarm_overlay_icons();
        svc.prewarm_all_hero_recognition_assets();
        svc
    }

    #[cfg(test)]
    pub fn new_offline_for_test() -> Self {
        let (icon_tx, _icon_rx) = std::sync::mpsc::channel::<IconJob>();
        Self {
            db: Arc::new(Mutex::new(MetaDatabase::default())),
            egui_ctx: egui::Context::default(),
            icons: Arc::new(Mutex::new(HashMap::new())),
            icon_tx: Mutex::new(icon_tx),
            refresh_in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    fn prewarm_all_hero_recognition_assets(&self) {
        let icons = Arc::clone(&self.icons);
        std::thread::spawn(move || {
            let heroes = crate::coach::heroes::ALL_HEROES;
            let workers = 8usize;
            let chunk_size = (heroes.len() + workers - 1) / workers;
            let mut handles = Vec::with_capacity(workers);
            for chunk in heroes.chunks(chunk_size) {
                let icons_ref = Arc::clone(&icons);
                let items: Vec<&'static str> = chunk.iter().map(|h| h.key).collect();
                handles.push(std::thread::spawn(move || {
                    for key in &items {
                        let portrait_path =
                            format!("/apps/dota2/images/dota_react/heroes/{key}.png");
                        if let Some(ic) = load_or_fetch_cached_icon("heroes", key, &portrait_path)
                        {
                            if let Ok(mut map) = icons_ref.lock() {
                                map.entry(format!("heroes:{key}"))
                                    .or_insert_with(|| IconState::Ready(Arc::new(ic)));
                            }
                        }
                    }
                    for key in &items {
                        let mini_path =
                            format!("/apps/dota2/images/dota_react/heroes/icons/{key}.png");
                        if let Some(ic) = load_or_fetch_cached_icon("hero_icons", key, &mini_path)
                        {
                            if let Ok(mut map) = icons_ref.lock() {
                                map.entry(format!("hero_icons:{key}"))
                                    .or_insert_with(|| IconState::Ready(Arc::new(ic)));
                            }
                        }
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
        });
    }

    /// Pre-loads common item, hero, ability and rune icons used by instant in-game popups and the board.
    fn prewarm_overlay_icons(&self) {
        for kind in [
            RuneIconKind::Water,
            RuneIconKind::Power,
            RuneIconKind::Wisdom,
            RuneIconKind::Bounty,
        ] {
            let _ = self.request_rune_icon(kind);
        }
        for item_key in [
            "famango",
            "aghanims_shard",
            "aegis",
            "bottle_bounty",
            "bottle_water",
            "bottle_doubledamage",
            "tome_of_knowledge",
            "tpscroll",
            "ward_observer",
            "black_king_bar",
            "phase_boots",
            "power_treads",
        ] {
            let _ = self.request_item_icon(item_key);
        }
        for hero_key in ["sven", "juggernaut", "earthshaker"] {
            let _ = self.request_hero_icon(hero_key);
        }
        for ab_key in [
            "earthshaker_aftershock",
            "earthshaker_fissure",
            "juggernaut_blade_fury",
            "juggernaut_blade_dance",
            "juggernaut_omni_slash",
            "sven_storm_bolt",
            "antimage_mana_break",
            "axe_berserkers_call",
        ] {
            let _ = self.request_ability_icon(ab_key);
        }
    }

    pub fn request_item_icon(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_item_key(raw_key);
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        let img_path = self
            .db
            .lock()
            .ok()
            .map(|db| db.item_img_path(&clean))
            .unwrap_or_else(|| format!("/apps/dota2/images/dota_react/items/{clean}.png"));
        self.request_cached_icon("items", &clean, img_path)
    }

    pub fn request_hero_icon(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_hero_key(raw_key);
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        let img_path = self
            .db
            .lock()
            .ok()
            .map(|db| db.hero_img_path(&clean))
            .unwrap_or_else(|| format!("/apps/dota2/images/dota_react/heroes/{clean}.png"));
        self.request_cached_icon("heroes", &clean, img_path)
    }

    pub fn request_hero_minimap_icon(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_hero_key(raw_key);
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        let img_path = format!("/apps/dota2/images/dota_react/heroes/icons/{clean}.png");
        self.request_cached_icon("hero_icons", &clean, img_path)
    }

    pub fn cached_hero_portrait_if_ready(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_hero_key(raw_key);
        let cache_key = format!("heroes:{clean}");
        let map = self.icons.lock().ok()?;
        match map.get(&cache_key) {
            Some(IconState::Ready(ic)) => Some(Arc::clone(ic)),
            _ => None,
        }
    }

    pub fn cached_hero_minimap_icon_if_ready(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_hero_key(raw_key);
        let cache_key = format!("hero_icons:{clean}");
        let map = self.icons.lock().ok()?;
        match map.get(&cache_key) {
            Some(IconState::Ready(ic)) => Some(Arc::clone(ic)),
            _ => None,
        }
    }

    pub fn request_hero_model(&self, raw_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = normalize_hero_key(raw_key);
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        let img_path = format!("/apps/dota2/videos/dota_react/heroes/renders/{clean}.png");
        self.request_cached_icon("models", &clean, img_path)
    }

    pub fn request_ability_icon(&self, raw_ability_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = raw_ability_key.trim().to_ascii_lowercase();
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        let img_path = format!("/apps/dota2/images/dota_react/abilities/{clean}.png");
        self.request_cached_icon("abilities", &clean, img_path)
    }

    /// Lazily fetches and caches talent winrates from OpenDota Explorer for heroes not fully cached offline.
    pub fn ensure_hero_talent_winrates(&self, hero_id: u32, hero_key: &str) {
        if hero_id == 0 || hero_key.is_empty() {
            return;
        }
        let norm = normalize_hero_key(hero_key);
        let Some(entry) = crate::coach::hero_talent_db().get(&norm) else {
            return;
        };
        let needs_fetch = entry
            .talents
            .iter()
            .any(|t| t.left.wr.is_none() || t.right.wr.is_none());
        if !needs_fetch {
            return;
        }

        static TALENT_IN_FLIGHT: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashSet<u32>>,
        > = std::sync::OnceLock::new();
        let lock = TALENT_IN_FLIGHT.get_or_init(|| std::sync::Mutex::new(Default::default()));
        {
            let Ok(mut set) = lock.lock() else {
                return;
            };
            if !set.insert(hero_id) {
                return;
            }
        }

        let cache_base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("DotaBooster")
            .join("talents_cache");
        let cache_path = cache_base.join(format!("hero_{hero_id}.json"));

        // Try fast local cache hit synchronously (<1ms) first
        if let Ok(raw) = std::fs::read_to_string(&cache_path) {
            if let Ok(cached) = serde_json::from_str::<Vec<(String, f32, u32)>>(&raw) {
                if !cached.is_empty() {
                    crate::coach::register_live_talent_stats(cached);
                    return;
                }
            }
        }

        let mut id_to_key: Vec<(i32, String)> = Vec::new();
        for t in &entry.talents {
            if t.left.id > 0 && !t.left.key.is_empty() {
                id_to_key.push((t.left.id, t.left.key.clone()));
            }
            if t.right.id > 0 && !t.right.key.is_empty() {
                id_to_key.push((t.right.id, t.right.key.clone()));
            }
        }
        if id_to_key.is_empty() {
            return;
        }

        std::thread::spawn(move || {
            let ids_csv = id_to_key
                .iter()
                .map(|(id, _)| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "SELECT u.ab_id, COUNT(*)::int AS picks, \
                 SUM(CASE WHEN (pm.player_slot < 128) = m.radiant_win THEN 1 ELSE 0 END)::int AS wins \
                 FROM (SELECT match_id, player_slot, ability_upgrades_arr FROM player_matches \
                 WHERE hero_id = {hero_id} AND ability_upgrades_arr IS NOT NULL LIMIT 1600) pm \
                 JOIN matches m ON m.match_id = pm.match_id \
                 CROSS JOIN LATERAL unnest(pm.ability_upgrades_arr) AS u(ab_id) \
                 WHERE u.ab_id IN ({ids_csv}) GROUP BY u.ab_id"
            );
            let encoded: String = sql
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                        (b as char).to_string()
                    }
                    b' ' => "%20".to_string(),
                    _ => format!("%{:02X}", b),
                })
                .collect();
            let path = format!("/api/explorer?sql={encoded}");
            let Ok(bytes) = winhttp_get_bytes("api.opendota.com", &path) else {
                return;
            };
            let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                return;
            };
            let Some(rows) = val.get("rows").and_then(|r| r.as_array()) else {
                return;
            };
            let mut out: Vec<(String, f32, u32)> = Vec::new();
            for r in rows {
                let ab_id = r.get("ab_id").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                let picks = r.get("picks").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let wins = r.get("wins").and_then(|x| x.as_u64()).unwrap_or(0) as f32;
                if picks >= 15 {
                    if let Some((_, key)) = id_to_key.iter().find(|(id, _)| *id == ab_id) {
                        let wr = ((wins * 100.0 / picks as f32) * 10.0).round() / 10.0;
                        out.push((key.clone(), wr, picks));
                    }
                }
            }
            if !out.is_empty() {
                let _ = std::fs::create_dir_all(&cache_base);
                if let Ok(json_s) = serde_json::to_string(&out) {
                    let _ = std::fs::write(&cache_path, json_s);
                }
                crate::coach::register_live_talent_stats(out);
            }
        });
    }

    /// Synchronous variant used by the background coach worker so instant Skill-Up pills always show real ability icons.
    #[allow(dead_code)]
    pub fn request_ability_icon_sync(&self, raw_ability_key: &str) -> Option<Arc<DecodedIcon>> {
        let clean = raw_ability_key.trim().to_ascii_lowercase();
        if clean.is_empty() || clean == "empty" {
            return None;
        }
        if let Some(cached) = self.request_ability_icon(&clean) {
            return Some(cached);
        }
        let cache_key = format!("abilities:{clean}");
        let img_path = format!("/apps/dota2/images/dota_react/abilities/{clean}.png");
        if let Some(decoded) = load_or_fetch_cached_icon("abilities", &clean, &img_path) {
            let arc = Arc::new(decoded);
            if let Ok(mut map) = self.icons.lock() {
                map.insert(cache_key, IconState::Ready(Arc::clone(&arc)));
            }
            return Some(arc);
        }
        None
    }

    pub fn request_rune_icon(&self, kind: RuneIconKind) -> Arc<DecodedIcon> {
        let key = match kind {
            RuneIconKind::Water => "rune_syn:water",
            RuneIconKind::Power => "rune_syn:power",
            RuneIconKind::Wisdom => "rune_syn:wisdom",
            RuneIconKind::Bounty => "rune_syn:bounty",
        };
        if let Ok(mut map) = self.icons.lock() {
            if let Some(IconState::Ready(ic)) = map.get(key) {
                return Arc::clone(ic);
            }
            let syn = Arc::new(synthesize_rune_icon(kind));
            map.insert(key.to_string(), IconState::Ready(Arc::clone(&syn)));
            return syn;
        }
        Arc::new(synthesize_rune_icon(kind))
    }

    fn request_cached_icon(
        &self,
        folder: &'static str,
        clean_key: &str,
        img_path: String,
    ) -> Option<Arc<DecodedIcon>> {
        let cache_key = format!("{folder}:{clean_key}");
        {
            let map = self.icons.lock().ok()?;
            match map.get(&cache_key) {
                Some(IconState::Ready(ic)) => return Some(Arc::clone(ic)),
                Some(IconState::Pending | IconState::Failed) => return None,
                None => {}
            }
        }

        // Fast synchronous check of local disk cache so instant popups have crisp icons immediately.
        let safe_name: String = clean_key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let cache_path = meta_cache_dir().join(folder).join(format!("{safe_name}.png"));
        if let Ok(disk_bytes) = fs::read(&cache_path) {
            if let Some(decoded) = decode_png_rgba(&disk_bytes) {
                let arc = Arc::new(decoded);
                if let Ok(mut map) = self.icons.lock() {
                    map.insert(cache_key, IconState::Ready(Arc::clone(&arc)));
                }
                return Some(arc);
            }
        }

        if let Ok(mut map) = self.icons.lock() {
            if let Some(IconState::Ready(ic)) = map.get(&cache_key) {
                return Some(Arc::clone(ic));
            }
            if matches!(map.get(&cache_key), Some(IconState::Pending | IconState::Failed)) {
                return None;
            }
            map.insert(cache_key.clone(), IconState::Pending);
        }
        if let Ok(tx) = self.icon_tx.lock() {
            let _ = tx.send(IconJob {
                cache_key,
                folder,
                file_key: clean_key.to_string(),
                img_path,
            });
        }
        None
    }

    pub fn refresh_now(&self) {
        self.load_cached_and_refresh(true);
    }

    pub fn ensure_hero_details(&self, hero_id: u32) {
        if hero_id == 0 {
            return;
        }
        let now = now_unix();
        {
            let Ok(mut guard) = self.db.lock() else {
                return;
            };
            if guard.hero_builds.contains_key(&hero_id)
                && guard.hero_item_timings.contains_key(&hero_id)
                && guard.hero_matchups.contains_key(&hero_id)
            {
                return;
            }
            if let Some(&last_try) = guard.pending_hero_fetches.get(&hero_id) {
                if now.saturating_sub(last_try) < 25 {
                    return;
                }
            }
            guard.pending_hero_fetches.insert(hero_id, now);
        }

        let db = Arc::clone(&self.db);
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let cache_dir = meta_cache_dir();
            let build_cache = cache_dir.join(format!("build_{hero_id}.json"));
            let timings_cache = cache_dir.join(format!("timings_{hero_id}.json"));
            let matchup_cache = cache_dir.join(format!("matchups_{hero_id}.json"));

            let pop_raw = read_fresh_cache(&build_cache, 12 * 3600)
                .and_then(|t| serde_json::from_str::<RawItemPopularity>(&t).ok())
                .or_else(|| {
                    opendota_get(&format!("/api/heroes/{hero_id}/itemPopularity"))
                        .ok()
                        .and_then(|txt| {
                            let parsed = serde_json::from_str::<RawItemPopularity>(&txt).ok()?;
                            let _ = write_cache(&build_cache, &txt);
                            Some(parsed)
                        })
                        .or_else(|| {
                            fs::read_to_string(&build_cache)
                                .ok()
                                .and_then(|t| serde_json::from_str::<RawItemPopularity>(&t).ok())
                        })
                });
            let timings_raw = read_fresh_cache(&timings_cache, 12 * 3600)
                .and_then(|t| serde_json::from_str::<Vec<RawItemTiming>>(&t).ok())
                .or_else(|| {
                    opendota_get(&format!("/api/scenarios/itemTimings?hero_id={hero_id}"))
                        .ok()
                        .and_then(|txt| {
                            let parsed = serde_json::from_str::<Vec<RawItemTiming>>(&txt).ok()?;
                            let _ = write_cache(&timings_cache, &txt);
                            Some(parsed)
                        })
                        .or_else(|| {
                            fs::read_to_string(&timings_cache)
                                .ok()
                                .and_then(|t| serde_json::from_str::<Vec<RawItemTiming>>(&t).ok())
                        })
                });
            let matchups = read_fresh_cache(&matchup_cache, 12 * 3600)
                .and_then(|t| serde_json::from_str::<Vec<HeroMatchup>>(&t).ok())
                .or_else(|| {
                    opendota_get(&format!("/api/heroes/{hero_id}/matchups"))
                        .ok()
                        .and_then(|txt| {
                            let parsed = serde_json::from_str::<Vec<HeroMatchup>>(&txt).ok()?;
                            let _ = write_cache(&matchup_cache, &txt);
                            Some(parsed)
                        })
                        .or_else(|| {
                            fs::read_to_string(&matchup_cache)
                                .ok()
                                .and_then(|t| serde_json::from_str::<Vec<HeroMatchup>>(&t).ok())
                        })
                });

            if let Ok(mut guard) = db.lock() {
                if let Some(raw_pop) = pop_raw {
                    guard.raw_hero_builds.insert(hero_id, raw_pop.clone());
                    if !guard.items_by_id.is_empty() {
                        let parsed = parse_popularity_build(&raw_pop, &guard);
                        guard.hero_builds.insert(hero_id, parsed);
                    }
                }
                if let Some(t_list) = timings_raw {
                    let mut weighted: HashMap<String, (u64, u64)> = HashMap::new();
                    for row in t_list {
                        if row.time <= 0 {
                            continue;
                        }
                        let g = parse_json_u64(&row.games);
                        if g < 15 {
                            continue;
                        }
                        let key = normalize_item_key(&row.item);
                        let entry = weighted.entry(key).or_insert((0, 0));
                        entry.0 = entry.0.saturating_add(g.saturating_mul(row.time as u64));
                        entry.1 = entry.1.saturating_add(g);
                    }
                    let avg_map: HashMap<String, i32> = weighted
                        .into_iter()
                        .filter_map(|(k, (sum_t, sum_g))| {
                            (sum_g > 0).then(|| (k, (sum_t / sum_g) as i32))
                        })
                        .collect();
                    if !avg_map.is_empty() {
                        guard.hero_item_timings.insert(hero_id, avg_map);
                    }
                }
                if let Some(list) = matchups {
                    let map: HashMap<u32, HeroMatchup> =
                        list.into_iter().map(|m| (m.hero_id, m)).collect();
                    guard.hero_matchups.insert(hero_id, map);
                }
            }
            ctx.request_repaint();
        });
    }

    fn load_cached_and_refresh(&self, force_network: bool) {
        let db = Arc::clone(&self.db);
        let ctx = self.egui_ctx.clone();

        // Load cache synchronously first so UI has data immediately on frame 1.
        let cache_dir = meta_cache_dir();
        let hero_cache = cache_dir.join("hero_stats.json");
        let item_cache = cache_dir.join("constants_items.json");

        let cached_items = fs::read_to_string(&item_cache).ok();
        let cached_heroes = fs::read_to_string(&hero_cache).ok();
        let cache_is_fresh = is_file_fresh(&hero_cache, 6 * 3600)
            && is_file_fresh(&item_cache, 24 * 3600);

        if let Ok(mut guard) = db.lock() {
            if let Some(ref txt) = cached_items {
                populate_items(&mut guard, txt);
            }
            if let Some(ref txt) = cached_heroes {
                populate_heroes(&mut guard, txt);
                ensure_builtin_heroes_present(&mut guard);
                guard.status = SyncStatus::Ready {
                    updated_unix: file_mtime_unix(&hero_cache).unwrap_or_else(now_unix),
                    from_cache: true,
                };
            } else {
                ensure_builtin_heroes_present(&mut guard);
                guard.status = SyncStatus::Loading;
            }
        }

        if !force_network && cache_is_fresh && cached_heroes.is_some() && cached_items.is_some() {
            return;
        }
        if self
            .refresh_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }

        if let Ok(mut guard) = db.lock() {
            if guard.heroes.is_empty() || force_network {
                guard.status = SyncStatus::Loading;
            }
        }

        let in_flight_flag = Arc::clone(&self.refresh_in_flight);
        std::thread::spawn(move || {
            struct FlagReset(Arc<AtomicBool>);
            impl Drop for FlagReset {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release);
                }
            }
            let _reset = FlagReset(in_flight_flag);

            // Fetch heroStats FIRST so "ТОП МЕТЫ" renders immediately without blocking on heavy items JSON.
            let mut heroes_err = None;
            let heroes_txt = match opendota_get("/api/heroStats") {
                Ok(body) => {
                    let _ = write_cache(&hero_cache, &body);
                    Some(body)
                }
                Err(e) => {
                    heroes_err = Some(e);
                    fs::read_to_string(&hero_cache).ok()
                }
            };

            if let Ok(mut guard) = db.lock() {
                if let Some(ref txt) = heroes_txt {
                    populate_heroes(&mut guard, txt);
                    ensure_builtin_heroes_present(&mut guard);
                    guard.status = SyncStatus::Ready {
                        updated_unix: now_unix(),
                        from_cache: heroes_err.is_some(),
                    };
                }
            }
            ctx.request_repaint();

            let mut items_err = None;
            let items_txt = if !force_network && is_file_fresh(&item_cache, 24 * 3600) {
                fs::read_to_string(&item_cache).ok()
            } else {
                match opendota_get("/api/constants/items") {
                    Ok(body) => {
                        let _ = write_cache(&item_cache, &body);
                        Some(body)
                    }
                    Err(e) => {
                        items_err = Some(e);
                        fs::read_to_string(&item_cache).ok()
                    }
                }
            };

            if let Ok(mut guard) = db.lock() {
                if let Some(ref txt) = items_txt {
                    populate_items(&mut guard, txt);
                }
                if let Some(ref txt) = heroes_txt {
                    if guard.heroes.is_empty() {
                        populate_heroes(&mut guard, txt);
                        ensure_builtin_heroes_present(&mut guard);
                    }
                    guard.status = SyncStatus::Ready {
                        updated_unix: now_unix(),
                        from_cache: heroes_err.is_some(),
                    };
                } else {
                    ensure_builtin_heroes_present(&mut guard);
                    let err_msg = heroes_err
                        .or(items_err)
                        .unwrap_or_else(|| "Не удалось загрузить данные OpenDota".to_string());
                    guard.status = SyncStatus::Error(err_msg);
                }
            }
            ctx.request_repaint();
        });
    }
}

pub fn normalize_hero_key(raw: &str) -> String {
    raw.strip_prefix("npc_dota_hero_")
        .unwrap_or(raw)
        .to_ascii_lowercase()
}

pub fn normalize_item_key(raw: &str) -> String {
    raw.trim()
        .strip_prefix("item_")
        .unwrap_or(raw.trim())
        .to_ascii_lowercase()
}

/// Synthesizes high-contrast 48x48 glowing Dota rune crystal icons (Wisdom, Water, Power, Bounty).
pub fn synthesize_rune_icon(kind: RuneIconKind) -> DecodedIcon {
    let size = 48u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let c = size as f32 * 0.5;

    let (bg_aura, edge_col, core_col, hi_col) = match kind {
        RuneIconKind::Wisdom => (
            [72.0_f32, 22.0, 128.0],
            [158.0_f32, 64.0, 245.0],
            [216.0_f32, 128.0, 255.0],
            [252.0_f32, 224.0, 255.0],
        ),
        RuneIconKind::Water => (
            [18.0_f32, 76.0, 118.0],
            [56.0_f32, 182.0, 242.0],
            [132.0_f32, 226.0, 255.0],
            [236.0_f32, 252.0, 255.0],
        ),
        RuneIconKind::Power | RuneIconKind::Bounty => (
            [98.0_f32, 64.0, 16.0],
            [226.0_f32, 160.0, 52.0],
            [252.0_f32, 208.0, 102.0],
            [255.0_f32, 248.0, 214.0],
        ),
    };

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5 - c;
            let fy = y as f32 + 0.5 - c;
            let dist = fx.hypot(fy);

            // Soft circular background aura
            let aura_a = ((22.0 - dist) / 10.0).clamp(0.0, 1.0) * 0.65;

            // Faceted crystal rune silhouette
            let dx = fx.abs();
            let dy = fy.abs();
            let crystal = (dx / 12.5) + (dy / 16.5);
            let inner = (dx / 6.5) + (dy / 9.5);
            let sigil = (dx < 2.1 && dy < 7.5) || (dy < 2.1 && dx < 5.5);

            let mut r = bg_aura[0];
            let mut g = bg_aura[1];
            let mut b = bg_aura[2];
            let mut a = aura_a;

            if crystal <= 1.08 {
                let aa = ((1.08 - crystal) * 9.0).clamp(0.0, 1.0);
                let top_left = (fx * -0.45 + fy * -0.75).clamp(-1.0, 1.0) * 0.5 + 0.5;
                let mix = (1.0 - crystal).clamp(0.0, 1.0);
                r = edge_col[0] * (1.0 - mix) + core_col[0] * mix + top_left * 32.0;
                g = edge_col[1] * (1.0 - mix) + core_col[1] * mix + top_left * 24.0;
                b = edge_col[2] * (1.0 - mix) + core_col[2] * mix + top_left * 38.0;
                if crystal > 0.82 {
                    r = edge_col[0] * 0.72 + hi_col[0] * 0.28;
                    g = edge_col[1] * 0.72 + hi_col[1] * 0.28;
                    b = edge_col[2] * 0.72 + hi_col[2] * 0.28;
                }
                if inner <= 1.0 || sigil {
                    let s = ((1.0 - inner).clamp(0.0, 1.0) * 0.65) + if sigil { 0.45 } else { 0.0 };
                    let s = s.clamp(0.0, 1.0);
                    r = r * (1.0 - s) + hi_col[0] * s;
                    g = g * (1.0 - s) + hi_col[1] * s;
                    b = b * (1.0 - s) + hi_col[2] * s;
                }
                a = a.max(aa);
            }

            let i = ((y * size + x) * 4) as usize;
            rgba[i] = r.clamp(0.0, 255.0) as u8;
            rgba[i + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[i + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[i + 3] = (a.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }

    DecodedIcon {
        w: size,
        h: size,
        rgba,
    }
}

pub fn populate_items(db: &mut MetaDatabase, json_txt: &str) {
    let Ok(map) = serde_json::from_str::<HashMap<String, RawItemConst>>(json_txt) else {
        return;
    };
    db.items_by_key.clear();
    db.items_by_id.clear();

    for (key, raw) in map {
        let Some(id) = raw.id else {
            continue;
        };
        let name = raw
            .dname
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| crate::gsi::types::format_item_name(&key));
        let info = ItemInfo {
            name,
            cost: raw.cost.unwrap_or(0),
            qual: raw.qual.unwrap_or_default(),
            img_path: raw.img.unwrap_or_default(),
            components: raw.components.unwrap_or_default(),
            created: raw.created.unwrap_or(false),
        };
        db.items_by_id.insert(id, key.clone());
        db.items_by_key.insert(key, info);
    }

    let cached_raw: Vec<(u32, RawItemPopularity)> = db
        .raw_hero_builds
        .iter()
        .map(|(&id, raw)| (id, raw.clone()))
        .collect();
    for (hid, raw) in cached_raw {
        let parsed = parse_popularity_build(&raw, db);
        db.hero_builds.insert(hid, parsed);
    }
}

pub fn ensure_builtin_heroes_present(db: &mut MetaDatabase) {
    let mut added = false;
    for entry in crate::coach::heroes::ALL_HEROES {
        if db.heroes_by_key.contains_key(entry.key) {
            continue;
        }
        let idx = db.heroes.len();
        let hero = MetaHero {
            id: entry.id,
            key: entry.key.to_string(),
            name: entry.name.to_string(),
            img_path: format!("/apps/dota2/images/dota_react/heroes/{}.png", entry.key),
            roles: entry.opendota_roles(),
            high_picks: 0,
            high_wr: 50.0,
            pro_picks: 0,
            pro_bans: 0,
            meta_score: 45.0,
        };
        db.heroes.push(hero);
        db.heroes_by_key.insert(entry.key.to_string(), idx);
        db.heroes_by_id.insert(entry.id, idx);
        added = true;
    }
    if added {
        db.heroes.sort_by(|a, b| {
            b.meta_score
                .partial_cmp(&a.meta_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        db.heroes_by_key.clear();
        db.heroes_by_id.clear();
        for (idx, h) in db.heroes.iter().enumerate() {
            db.heroes_by_key.insert(h.key.clone(), idx);
            db.heroes_by_id.insert(h.id, idx);
        }
    }
}

pub fn populate_heroes(db: &mut MetaDatabase, json_txt: &str) {
    let Ok(raw_list) = serde_json::from_str::<Vec<RawHeroStat>>(json_txt) else {
        return;
    };

    let mut heroes = Vec::with_capacity(raw_list.len());
    for r in raw_list {
        if r.id == 0 || r.name.is_empty() {
            continue;
        }
        let (high_picks, high_wins) = if r.imm_pick >= 200 {
            (r.imm_pick, r.imm_win)
        } else if r.div_pick >= 100 {
            (r.div_pick, r.div_win)
        } else {
            (r.pub_pick, r.pub_win)
        };
        let high_wr = if high_picks > 0 {
            (high_wins as f32 / high_picks as f32) * 100.0
        } else if r.pub_pick > 0 {
            (r.pub_win as f32 / r.pub_pick as f32) * 100.0
        } else {
            50.0
        };
        // Composite meta score: high-MMR winrate + high-MMR / pro presence
        let presence_bonus = ((high_picks as f32).ln_1p() * 0.9)
            + (((r.pro_pick + r.pro_ban) as f32).ln_1p() * 0.7);
        let meta_score = high_wr + presence_bonus;

        heroes.push(MetaHero {
            id: r.id,
            key: normalize_hero_key(&r.name),
            name: if r.localized_name.is_empty() {
                crate::gsi::types::format_hero_name(&r.name)
            } else {
                r.localized_name
            },
            img_path: r.img,
            roles: r.roles,
            high_picks,
            high_wr,
            pro_picks: r.pro_pick,
            pro_bans: r.pro_ban,
            meta_score,
        });
    }

    heroes.sort_by(|a, b| {
        b.meta_score
            .partial_cmp(&a.meta_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    db.heroes_by_key.clear();
    db.heroes_by_id.clear();
    for (idx, h) in heroes.iter().enumerate() {
        db.heroes_by_key.insert(h.key.clone(), idx);
        db.heroes_by_id.insert(h.id, idx);
    }
    db.heroes = heroes;
}

pub fn parse_popularity_build(
    raw: &RawItemPopularity,
    db: &MetaDatabase,
) -> HeroPopularityBuild {
    HeroPopularityBuild {
        start_items: top_stage_items(&raw.start_game_items, db, 6, true),
        early_items: top_stage_items(&raw.early_game_items, db, 5, false),
        mid_items: top_stage_items(&raw.mid_game_items, db, 6, false),
        late_items: top_stage_items(&raw.late_game_items, db, 6, false),
    }
}

fn top_stage_items(
    counts: &BTreeMap<String, u32>,
    db: &MetaDatabase,
    limit: usize,
    allow_consumables: bool,
) -> Vec<String> {
    let mut ranked: Vec<(String, u32)> = counts
        .iter()
        .filter_map(|(id_str, &count)| {
            let id: u32 = id_str.parse().ok()?;
            let key = db.items_by_id.get(&id)?.clone();
            if !is_meaningful_build_item(&key, db, allow_consumables) {
                return None;
            }
            Some((key, count))
        })
        .collect();

    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    ranked.into_iter().take(limit).map(|(k, _)| k).collect()
}

pub fn is_meaningful_build_item(key: &str, db: &MetaDatabase, allow_consumables: bool) -> bool {
    if key.starts_with("recipe_") || key == "tpscroll" || key == "aegis" {
        return false;
    }
    if allow_consumables {
        return !matches!(
            key,
            "boots" | "broadsword" | "claymore" | "ogre_axe" | "staff_of_wizardry"
        );
    }
    if matches!(
        key,
        "tango"
            | "flask"
            | "clarity"
            | "enchanted_mango"
            | "faerie_fire"
            | "branches"
            | "blood_grenade"
            | "ward_observer"
            | "ward_sentry"
            | "ward_dispenser"
            | "smoke_of_deceit"
            | "dust"
            | "boots"
            | "pers"
            | "oblivion_staff"
            | "cornucopia"
            | "ring_of_basilius"
            | "buckler"
            | "headdress"
            | "voodoo_mask"
            | "fluffy_hat"
            | "tiara_of_selemene"
            | "crown"
            | "diadem"
            | "blitz_knuckles"
            | "eagle"
            | "reaver"
            | "mystic_staff"
            | "ultimate_orb"
            | "demon_edge"
            | "sacred_relic"
            | "hyperstone"
            | "talisman_of_evasion"
            | "platemail"
            | "point_booster"
            | "vitality_booster"
            | "energy_booster"
            | "ring_of_health"
            | "void_stone"
            | "broadsword"
            | "claymore"
            | "mithril_hammer"
            | "javelin"
            | "ogre_axe"
            | "staff_of_wizardry"
            | "blade_of_alacrity"
            | "orb_of_venom"
            | "orb_of_frost"
            | "blight_stone"
            | "wind_lace"
            | "gloves"
            | "belt_of_strength"
            | "boots_of_elves"
            | "robe"
            | "ring_of_protection"
            | "chainmail"
            | "helm_of_iron_will"
            | "quarterstaff"
            | "sobi_mask"
            | "ring_of_regen"
            | "cloak"
            | "circlet"
            | "gauntlets"
            | "slippers"
            | "mantle"
            | "lifesteal"
            | "shadow_amulet"
            | "gem"
    ) {
        return false;
    }
    if let Some(info) = db.items_by_key.get(key) {
        if info.qual == "secret_shop" {
            return false;
        }
        if info.qual == "component"
            && !info.created
            && !matches!(key, "blink" | "magic_wand" | "bottle" | "ghost")
        {
            return false;
        }
        if !info.created
            && info.components.is_empty()
            && !matches!(
                key,
                "blink"
                    | "bottle"
                    | "hand_of_midas"
                    | "ultimate_scepter"
                    | "aghanims_shard"
                    | "ghost"
                    | "moon_shard"
                    | "magic_wand"
                    | "power_treads"
                    | "phase_boots"
                    | "arcane_boots"
                    | "tranquil_boots"
                    | "bfury"
                    | "black_king_bar"
            )
            && info.qual != "rare"
            && info.qual != "epic"
            && info.qual != "artifact"
        {
            return false;
        }
    }
    true
}

fn fallback_item_cost(clean_key: &str) -> i32 {
    match clean_key {
        "ward_observer" => 0,
        "clarity" | "branches" | "blood_grenade" | "ward_sentry" | "ward_dispenser" | "smoke_of_deceit" => 50,
        "enchanted_mango" | "faerie_fire" => 65,
        "dust" => 80,
        "tango" => 90,
        "quelling_blade" => 100,
        "flask" => 110,
        "gauntlets" | "slippers" | "mantle" => 140,
        "circlet" => 155,
        "ring_of_protection" => 175,
        "magic_stick" => 200,
        "wind_lace" => 225,
        "orb_of_venom" => 250,
        "blight_stone" => 300,
        "magic_wand" => 450,
        "boots" => 500,
        "wraith_band" | "bracer" | "null_talisman" => 505,
        "bottle" => 675,
        "soul_ring" => 805,
        "urn_of_shadows" => 880,
        "tranquil_boots" => 900,
        "orb_of_corrosion" => 925,
        "falcon_blade" => 1125,
        "power_treads" | "arcane_boots" => 1400,
        "aghanims_shard" => 1400,
        "phase_boots" | "ghost" => 1500,
        "mask_of_madness" => 1775,
        "dragon_lance" => 1900,
        "blade_mail" => 2100,
        "glimmer_cape" => 2150,
        "force_staff" | "vladmir" | "hand_of_midas" => 2200,
        "blink" | "rod_of_atos" | "holy_locket" => 2250,
        "aether_lens" => 2275,
        "phylactery" => 2400,
        "travel_boots" | "armlet" | "diffusal_blade" => 2500,
        "cyclone" | "solar_crest" => 2600,
        "echo_sabre" => 2700,
        "witch_blade" => 2775,
        "spirit_vessel" => 2780,
        "maelstrom" => 2950,
        "aeon_disk" => 3000,
        "orchid" => 3275,
        "desolator" => 3500,
        "pipe" | "crimson_guard" => 3725,
        "lotus_orb" => 3850,
        "black_king_bar" => 4050,
        "bfury" | "sange_and_yasha" | "kaya_and_sange" | "yasha_and_kaya" => 4100,
        "ultimate_scepter" => 4200,
        "boots_of_bearing" => 4275,
        "nullifier" => 4375,
        "hurricane_pike" => 4450,
        "manta" => 4600,
        "monkey_king_bar" | "radiance" | "harpoon" => 4700,
        "sphere" | "octarine_core" => 4800,
        "guardian_greaves" => 4950,
        "refresher" => 5000,
        "greater_crit" => 5100,
        "assault" => 5125,
        "gungir" => 5150,
        "shivas_guard" => 5175,
        "sheepstick" | "heart" => 5200,
        "skadi" => 5300,
        "devastator" => 5325,
        "silver_edge" => 5450,
        "mjollnir" => 5500,
        "disperser" => 6100,
        "abyssal_blade" => 6250,
        "bloodthorn" => 6625,
        "wind_waker" => 6825,
        _ => 0,
    }
}

fn meta_cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DotaBuster").join("cache")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn file_mtime_unix(path: &PathBuf) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

fn is_file_fresh(path: &PathBuf, max_age_secs: u64) -> bool {
    file_mtime_unix(path)
        .map(|m| now_unix().saturating_sub(m) < max_age_secs)
        .unwrap_or(false)
}

fn read_fresh_cache(path: &PathBuf, max_age_secs: u64) -> Option<String> {
    is_file_fresh(path, max_age_secs)
        .then(|| fs::read_to_string(path).ok())
        .flatten()
}

fn write_cache(path: &PathBuf, content: &str) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn load_or_fetch_cached_icon(folder: &str, clean_key: &str, img_path: &str) -> Option<DecodedIcon> {
    let safe_name: String = clean_key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let cache_path = meta_cache_dir().join(folder).join(format!("{safe_name}.png"));

    if let Ok(disk_bytes) = fs::read(&cache_path) {
        if let Some(decoded) = decode_png_rgba(&disk_bytes) {
            return Some(decoded);
        }
    }

    let req_path = if img_path.starts_with('/') {
        img_path.to_string()
    } else if !img_path.is_empty() {
        format!("/{img_path}")
    } else {
        format!("/apps/dota2/images/dota_react/{folder}/{clean_key}.png")
    };

    let bytes = cdn_get_bytes(&req_path).ok()?;
    let (decoded, disk_bytes) = if folder == "models" {
        decode_and_downscale_model(&bytes, 220)?
    } else {
        (decode_png_rgba(&bytes)?, bytes)
    };
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&cache_path, &disk_bytes);
    Some(decoded)
}

fn decode_and_downscale_model(bytes: &[u8], max_dim: u32) -> Option<(DecodedIcon, Vec<u8>)> {
    let mut dyn_img = image::load_from_memory(bytes).ok()?;
    if dyn_img.width() > max_dim || dyn_img.height() > max_dim {
        dyn_img = dyn_img.resize(max_dim, max_dim, image::imageops::FilterType::Triangle);
    }
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut out_png = Vec::new();
    let _ = dyn_img.write_to(&mut std::io::Cursor::new(&mut out_png), image::ImageFormat::Png);
    let save_bytes = if out_png.is_empty() { bytes.to_vec() } else { out_png };
    Some((
        DecodedIcon {
            w,
            h,
            rgba: rgba.into_raw(),
        },
        save_bytes,
    ))
}

fn decode_png_rgba(bytes: &[u8]) -> Option<DecodedIcon> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    Some(DecodedIcon {
        w,
        h,
        rgba: rgba.into_raw(),
    })
}

fn cdn_get_bytes(path: &str) -> Result<Vec<u8>, String> {
    winhttp_get_bytes("cdn.cloudflare.steamstatic.com", path)
}

#[cfg(windows)]
#[cfg_attr(test, allow(dead_code))]
pub fn lookup_live_match_rosters(match_id: &str) -> Option<(Vec<String>, Vec<String>)> {
    let trimmed = match_id.trim();
    if trimmed.is_empty() || trimmed == "0" {
        return None;
    }
    let body = opendota_get("/api/live").ok()?;
    let arr: Vec<serde_json::Value> = serde_json::from_str(&body).ok()?;
    for entry in arr {
        let entry_id = entry.get("match_id").and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        });
        if entry_id.as_deref() != Some(trimmed) {
            continue;
        }
        let Some(players) = entry.get("players").and_then(|p| p.as_array()) else {
            continue;
        };
        let mut radiant = Vec::new();
        let mut dire = Vec::new();
        for p in players {
            let hid = p.get("hero_id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let team = p.get("team").and_then(|v| v.as_u64()).unwrap_or(99);
            if let Some(ch) = crate::coach::heroes::find_catalog_hero_by_id(hid) {
                let k = ch.key.to_string();
                if team == 0 && !radiant.contains(&k) {
                    radiant.push(k);
                } else if team == 1 && !dire.contains(&k) {
                    dire.push(k);
                }
            }
        }
        if !radiant.is_empty() || !dire.is_empty() {
            return Some((radiant, dire));
        }
    }
    None
}

#[cfg(windows)]
fn opendota_get(path: &str) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 0..2 {
        match winhttp_get_bytes("api.opendota.com", path) {
            Ok(bytes) => {
                return String::from_utf8(bytes).map_err(|e| format!("UTF-8 error: {e}"));
            }
            Err(e) => {
                last_err = e;
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(400));
                }
            }
        }
    }
    Err(last_err)
}

#[cfg(windows)]
fn winhttp_get_bytes(host_str: &str, path: &str) -> Result<Vec<u8>, String> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
        WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    let agent: Vec<u16> = "DotaBooster/0.3\0".encode_utf16().collect();
    let host: Vec<u16> = format!("{host_str}\0").encode_utf16().collect();
    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let obj: Vec<u16> = format!("{path}\0").encode_utf16().collect();

    unsafe {
        let h_session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err(format!("WinHttpOpen err={}", GetLastError()));
        }
        WinHttpSetTimeouts(h_session, 6000, 8000, 15000, 15000);

        let h_connect = WinHttpConnect(h_session, host.as_ptr(), 443, 0);
        if h_connect.is_null() {
            let e = GetLastError();
            WinHttpCloseHandle(h_session);
            return Err(format!("WinHttpConnect err={e}"));
        }

        let h_req = WinHttpOpenRequest(
            h_connect,
            verb.as_ptr(),
            obj.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            let e = GetLastError();
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("WinHttpOpenRequest err={e}"));
        }

        let sent = WinHttpSendRequest(h_req, std::ptr::null(), 0, null_mut(), 0, 0, 0);
        let recv = if sent != 0 {
            WinHttpReceiveResponse(h_req, null_mut())
        } else {
            0
        };
        if recv == 0 {
            let e = GetLastError();
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("WinHttpSend/Recv err={e}"));
        }

        let mut status: u32 = 0;
        let mut status_len: u32 = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut _,
            &mut status_len,
            std::ptr::null_mut(),
        ) != 0
            && status >= 400
        {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err(format!("HTTP {status} for {host_str}{path}"));
        }

        let mut bytes: Vec<u8> = Vec::with_capacity(16 * 1024);
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let chunk_size = avail.min(64 * 1024) as usize;
            let mut buf = vec![0u8; chunk_size];
            let mut read: u32 = 0;
            if WinHttpReadData(h_req, buf.as_mut_ptr() as *mut _, avail.min(64 * 1024), &mut read)
                == 0
                || read == 0
            {
                break;
            }
            bytes.extend_from_slice(&buf[..read as usize]);
            if bytes.len() > 8 * 1024 * 1024 {
                break;
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        Ok(bytes)
    }
}

#[cfg(not(windows))]
#[cfg_attr(test, allow(dead_code))]
pub fn lookup_live_match_rosters(_match_id: &str) -> Option<(Vec<String>, Vec<String>)> {
    None
}

#[cfg(not(windows))]
fn opendota_get(_path: &str) -> Result<String, String> {
    Err("Unsupported platform".to_string())
}

#[cfg(not(windows))]
fn winhttp_get_bytes(_host: &str, _path: &str) -> Result<Vec<u8>, String> {
    Err("Unsupported platform".to_string())
}

pub fn format_time_ago(unix_ts: u64) -> String {
    let diff = now_unix().saturating_sub(unix_ts);
    if diff < 60 {
        "только что".to_string()
    } else if diff < 3600 {
        format!("{} мин назад", diff / 60)
    } else {
        format!("{} ч назад", diff / 3600)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_opendota_hero_stats_and_popularity_items() {
        let mut db = MetaDatabase::default();
        let items_json = r#"{
            "quelling_blade": {"id": 11, "dname": "Quelling Blade", "qual": "component", "cost": 100},
            "phase_boots": {"id": 50, "dname": "Phase Boots", "qual": "common", "cost": 1500},
            "bfury": {"id": 145, "dname": "Battle Fury", "qual": "rare", "cost": 4100},
            "black_king_bar": {"id": 116, "dname": "Black King Bar", "qual": "epic", "cost": 4050}
        }"#;
        populate_items(&mut db, items_json);
        assert_eq!(db.item_cost("item_bfury"), 4100);
        assert_eq!(db.item_display_name("item_black_king_bar"), "Black King Bar");

        let heroes_json = r#"[{
            "id": 8,
            "name": "npc_dota_hero_juggernaut",
            "localized_name": "Juggernaut",
            "primary_attr": "agi",
            "attack_type": "Melee",
            "roles": ["Carry", "Pusher"],
            "7_pick": 18000,
            "7_win": 9600,
            "8_pick": 0,
            "8_win": 0,
            "pro_pick": 25,
            "pro_win": 14,
            "pro_ban": 18,
            "pub_pick": 200000,
            "pub_win": 104000
        }]"#;
        populate_heroes(&mut db, heroes_json);
        assert_eq!(db.heroes.len(), 1);
        assert!((db.heroes[0].high_wr - 53.33).abs() < 0.2);

        let pop_raw = RawItemPopularity {
            start_game_items: BTreeMap::from([("11".to_string(), 90)]),
            early_game_items: BTreeMap::from([("50".to_string(), 120)]),
            mid_game_items: BTreeMap::from([("145".to_string(), 85), ("116".to_string(), 60)]),
            late_game_items: BTreeMap::from([("116".to_string(), 75)]),
        };
        let build = parse_popularity_build(&pop_raw, &db);
        assert_eq!(build.start_items, vec!["quelling_blade"]);
        assert_eq!(build.early_items, vec!["phase_boots"]);
        assert_eq!(build.mid_items, vec!["bfury", "black_king_bar"]);
    }

    #[test]
    fn resolves_item_icon_paths_and_decodes_png() {
        let mut db = MetaDatabase::default();
        populate_items(
            &mut db,
            r#"{"blink": {"id": 1, "dname": "Blink Dagger", "cost": 2250, "img": "/apps/dota2/images/dota_react/items/blink.png?t=123"}}"#,
        );
        assert_eq!(normalize_item_key("item_Blink"), "blink");
        assert_eq!(
            db.item_img_path("item_blink"),
            "/apps/dota2/images/dota_react/items/blink.png?t=123"
        );
        assert_eq!(
            db.item_img_path("item_force_staff"),
            "/apps/dota2/images/dota_react/items/force_staff.png"
        );

        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 180, 0, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        let decoded = decode_png_rgba(&png_bytes).expect("decode valid png");
        assert_eq!((decoded.w, decoded.h), (2, 2));
        assert_eq!(decoded.rgba.len(), 16);
    }

    #[test]
    #[ignore = "live network smoke check"]
    fn live_winhttp_fetches_opendota() {
        let res = opendota_get("/api/heroStats");
        assert!(res.is_ok(), "opendota_get failed: {:?}", res.err());
        let txt = res.unwrap();
        assert!(txt.len() > 10_000, "len={}", txt.len());
    }
}
