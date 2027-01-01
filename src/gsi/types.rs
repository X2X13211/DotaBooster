use serde::Deserialize;
use std::collections::BTreeMap;

/// Raw JSON payload pushed by Dota 2 Game State Integration (GSI) via HTTP POST.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiPayload {
    pub provider: Option<GsiProvider>,
    pub auth: Option<GsiAuth>,
    pub map: Option<GsiMap>,
    pub player: Option<serde_json::Value>,
    pub hero: Option<serde_json::Value>,
    pub items: Option<serde_json::Value>,
    pub abilities: Option<serde_json::Value>,
    pub draft: Option<serde_json::Value>,
    pub minimap: Option<serde_json::Value>,
    pub roshan: Option<GsiRoshan>,
    pub events: Option<Vec<GsiEvent>>,
}

#[derive(Debug, Clone, Default)]
pub struct GsiMinimapObject {
    pub unitname: String,
    pub image: String,
    pub team: i32,
    pub xpos: i32,
    pub ypos: i32,
}

#[derive(Debug, Clone, Default)]
pub struct GsiSpectatorHero {
    pub team: i32,
    pub hero: GsiHero,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiRoshan {
    pub alive: Option<bool>,
    pub health: i32,
    pub max_health: i32,
    pub phase_time_remaining: i32,
    pub spawn_phase: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiEvent {
    pub game_time: i32,
    pub event_type: String,
    pub hero: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiProvider {
    pub name: String,
    pub appid: u32,
    pub version: u32,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiAuth {
    pub token: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiMap {
    pub name: String,
    pub matchid: String,
    pub game_time: i32,
    pub clock_time: i32,
    pub daytime: bool,
    pub nightstalker_night: bool,
    pub game_state: String,
    pub paused: bool,
    pub win_team: String,
    pub customgamename: String,
    pub radiant_score: i32,
    pub dire_score: i32,
    pub ward_purchase_cooldown: i32,
    pub roshan_state: Option<String>,
    pub roshan_state_end_seconds: Option<i32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiPlayer {
    pub steamid: String,
    pub accountid: String,
    pub name: String,
    pub activity: String,
    pub kills: i32,
    pub deaths: i32,
    pub assists: i32,
    #[serde(alias = "last_hits")]
    pub lasthits: i32,
    pub denies: i32,
    pub kill_streak: i32,
    pub team_name: String,
    pub gold: i32,
    pub gold_reliable: i32,
    pub gold_unreliable: i32,
    #[serde(alias = "gold_per_min")]
    pub gpm: i32,
    #[serde(alias = "xp_per_min")]
    pub xpm: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiHero {
    pub id: u32,
    pub name: String,
    pub level: i32,
    pub xp: i32,
    pub ability_points: i32,
    pub alive: bool,
    pub respawn_seconds: i32,
    pub buyback_cost: i32,
    pub buyback_cooldown: i32,
    pub health: i32,
    pub max_health: i32,
    pub health_percent: i32,
    pub mana: i32,
    pub max_mana: i32,
    pub mana_percent: i32,
    pub silenced: bool,
    pub stunned: bool,
    pub disarmed: bool,
    pub magicimmune: bool,
    pub hexed: bool,
    pub muted: bool,
    #[serde(rename = "break")]
    pub is_broken: bool,
    pub smoked: bool,
    pub has_debuff: bool,
    pub aghanim_scepter: bool,
    pub aghanim_shard: bool,
    pub xpos: i32,
    pub ypos: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiItem {
    pub name: String,
    pub purchaser: i32,
    pub can_cast: bool,
    pub cooldown: i32,
    pub passive: bool,
    pub charges: i32,
    pub secondary_charges: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GsiAbility {
    #[serde(skip)]
    pub slot_index: usize,
    pub name: String,
    pub level: i32,
    pub can_cast: bool,
    pub passive: bool,
    pub ability_active: bool,
    pub cooldown: i32,
    pub ultimate: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NormalizedDraft {
    pub active_team: i32,
    pub time_remaining: i32,
    pub is_pick_turn: bool,
    pub player_team_is_radiant: Option<bool>,
    pub allied_picks: Vec<String>,
    pub enemy_picks: Vec<String>,
    pub banned_heroes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPhase {
    Menu,
    Drafting,
    PreGame,
    InProgress,
    PostGame,
}

/// Normalized, easy-to-use snapshot of the current Dota 2 state.
#[derive(Debug, Clone, Default)]
pub struct NormalizedGameState {
    pub is_simulated: bool,
    #[allow(dead_code)]
    pub last_packet_unix: u64,
    #[allow(dead_code)]
    pub received_at: Option<std::time::Instant>,
    #[allow(dead_code)]
    pub provider_timestamp: u64,
    pub packets_received: u64,
    pub is_spectating: bool,
    pub map: GsiMap,
    pub player: GsiPlayer,
    pub hero: GsiHero,
    pub main_items: Vec<(String, GsiItem)>,
    pub backpack_items: Vec<(String, GsiItem)>,
    pub stash_items: Vec<(String, GsiItem)>,
    pub tp_scroll: Option<GsiItem>,
    pub neutral_item: Option<GsiItem>,
    pub neutral_enhancement: Option<GsiItem>,
    pub abilities: Vec<GsiAbility>,
    pub draft: NormalizedDraft,
    pub minimap_objects: Vec<GsiMinimapObject>,
    pub spectator_heroes: Vec<GsiSpectatorHero>,
    pub roshan: Option<GsiRoshan>,
    pub events: Vec<GsiEvent>,
}

impl NormalizedGameState {
    pub fn my_team_id(&self) -> Option<i32> {
        if self.player.team_name.eq_ignore_ascii_case("radiant") {
            Some(2)
        } else if self.player.team_name.eq_ignore_ascii_case("dire") {
            Some(3)
        } else {
            self.draft
                .player_team_is_radiant
                .map(|rad| if rad { 2 } else { 3 })
        }
    }
    pub fn phase(&self) -> MatchPhase {
        match self.map.game_state.as_str() {
            "DOTA_GAMERULES_STATE_HERO_SELECTION" | "DOTA_GAMERULES_STATE_STRATEGY_TIME" => {
                MatchPhase::Drafting
            }
            "DOTA_GAMERULES_STATE_PRE_GAME"
            | "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
            | "DOTA_GAMERULES_STATE_INIT" => MatchPhase::PreGame,
            "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS" => MatchPhase::InProgress,
            "DOTA_GAMERULES_STATE_POST_GAME" | "DOTA_GAMERULES_STATE_DISCONNECT" => {
                MatchPhase::PostGame
            }
            _ => MatchPhase::Menu,
        }
    }

    pub fn is_in_match(&self) -> bool {
        matches!(
            self.phase(),
            MatchPhase::Drafting | MatchPhase::PreGame | MatchPhase::InProgress | MatchPhase::PostGame
        )
    }

    pub fn from_raw(raw: &GsiPayload, packet_count: u64, now_unix: u64) -> Self {
        let map = raw.map.clone().unwrap_or_default();
        let (player, is_spectating) = extract_player(raw.player.as_ref());
        let hero = extract_hero(raw.hero.as_ref());
        let (main_items, backpack_items, stash_items, tp_scroll, neutral_item, neutral_enhancement) =
            extract_items(raw.items.as_ref());
        let abilities = extract_abilities(raw.abilities.as_ref());
        let draft = extract_draft(raw.draft.as_ref(), &player.team_name);
        let minimap_objects = extract_minimap(raw.minimap.as_ref());
        let spectator_heroes = extract_spectator_heroes(raw.hero.as_ref());

        Self {
            is_simulated: false,
            last_packet_unix: now_unix,
            received_at: Some(std::time::Instant::now()),
            provider_timestamp: raw.provider.as_ref().map(|p| p.timestamp).unwrap_or(0),
            packets_received: packet_count,
            is_spectating,
            map,
            player,
            hero,
            main_items,
            backpack_items,
            stash_items,
            tp_scroll,
            neutral_item,
            neutral_enhancement,
            abilities,
            draft,
            minimap_objects,
            spectator_heroes,
            roshan: raw.roshan.clone(),
            events: raw.events.clone().unwrap_or_default(),
        }
    }

    pub fn has_item_containing(&self, needle: &str) -> bool {
        let needle_lower = needle.to_ascii_lowercase();
        self.main_items
            .iter()
            .chain(self.backpack_items.iter())
            .chain(self.stash_items.iter())
            .any(|(_, item)| item.name.to_ascii_lowercase().contains(&needle_lower))
    }

    pub fn find_item_containing(&self, needle: &str) -> Option<&GsiItem> {
        let needle_lower = needle.to_ascii_lowercase();
        self.main_items
            .iter()
            .find(|(_, item)| item.name.to_ascii_lowercase().contains(&needle_lower))
            .map(|(_, item)| item)
    }
}

fn extract_player(val: Option<&serde_json::Value>) -> (GsiPlayer, bool) {
    let Some(v) = val else {
        return (GsiPlayer::default(), false);
    };
    if v.get("name").is_some()
        || v.get("activity").is_some()
        || v.get("team_name").is_some()
        || v.get("kills").is_some()
        || v.get("lasthits").is_some()
        || v.get("last_hits").is_some()
    {
        let parsed: GsiPlayer = serde_json::from_value(v.clone()).unwrap_or_default();
        return (parsed, false);
    }
    for team_key in ["team2", "team3"] {
        if let Some(team_obj) = v.get(team_key).and_then(|t| t.as_object()) {
            for (_slot, p_val) in team_obj {
                let parsed: GsiPlayer = serde_json::from_value(p_val.clone()).unwrap_or_default();
                if !parsed.name.is_empty() {
                    return (parsed, true);
                }
            }
        }
    }
    (GsiPlayer::default(), false)
}

fn extract_hero(val: Option<&serde_json::Value>) -> GsiHero {
    let Some(v) = val else {
        return GsiHero::default();
    };
    if v.get("name").is_some() || v.get("id").is_some() {
        return serde_json::from_value(v.clone()).unwrap_or_default();
    }
    for team_key in ["team2", "team3"] {
        if let Some(team_obj) = v.get(team_key).and_then(|t| t.as_object()) {
            for (_slot, h_val) in team_obj {
                let parsed: GsiHero = serde_json::from_value(h_val.clone()).unwrap_or_default();
                if parsed.id > 0 || !parsed.name.is_empty() {
                    return parsed;
                }
            }
        }
    }
    GsiHero::default()
}

fn extract_draft(val: Option<&serde_json::Value>, player_team: &str) -> NormalizedDraft {
    let Some(v) = val else {
        return NormalizedDraft::default();
    };
    let Some(obj) = v.as_object() else {
        return NormalizedDraft::default();
    };

    let active_team = obj
        .get("activeteam")
        .and_then(|x| x.as_i64())
        .unwrap_or(0) as i32;
    let time_remaining = obj
        .get("activeteam_time_remaining")
        .and_then(|x| x.as_i64())
        .unwrap_or(0) as i32;
    let is_pick_turn = obj.get("pick").and_then(|x| x.as_bool()).unwrap_or(true);

    let mut radiant_picks = Vec::new();
    let mut dire_picks = Vec::new();
    let mut banned = Vec::new();
    let mut home_from_draft: Option<bool> = if player_team.eq_ignore_ascii_case("radiant") {
        Some(true)
    } else if player_team.eq_ignore_ascii_case("dire") {
        Some(false)
    } else {
        None
    };

    for (team_key, is_rad) in [
        ("radiant", true),
        ("team2", true),
        ("dire", false),
        ("team3", false),
    ] {
        let Some(team_obj) = obj.get(team_key).and_then(|t| t.as_object()) else {
            continue;
        };
        if is_rad && team_obj.get("home_team").and_then(|h| h.as_bool()) == Some(true) {
            home_from_draft = Some(true);
        }
        if !is_rad && team_obj.get("home_team").and_then(|h| h.as_bool()) == Some(true) {
            home_from_draft = Some(false);
        }

        let mut picks_here = Vec::new();
        for (k, fv) in team_obj {
            let Some(hero_cls) = fv.as_str() else {
                continue;
            };
            if hero_cls.is_empty() || hero_cls == "empty" {
                continue;
            }
            if k.starts_with("pick") && k.ends_with("_class") {
                picks_here.push((k.clone(), hero_cls.to_string()));
            } else if k.starts_with("ban") && k.ends_with("_class") {
                banned.push(hero_cls.to_string());
            }
        }
        picks_here.sort_by(|a, b| a.0.cmp(&b.0));
        let dest = if is_rad {
            &mut radiant_picks
        } else {
            &mut dire_picks
        };
        for (_, h) in picks_here {
            if !dest.contains(&h) {
                dest.push(h);
            }
        }
    }

    let radiant_is_home = home_from_draft.unwrap_or(false);
    let (allied_picks, enemy_picks) = if radiant_is_home {
        (radiant_picks, dire_picks)
    } else {
        (dire_picks, radiant_picks)
    };

    NormalizedDraft {
        active_team,
        time_remaining,
        is_pick_turn,
        player_team_is_radiant: home_from_draft,
        allied_picks,
        enemy_picks,
        banned_heroes: banned,
    }
}

fn extract_items(
    val: Option<&serde_json::Value>,
) -> (
    Vec<(String, GsiItem)>,
    Vec<(String, GsiItem)>,
    Vec<(String, GsiItem)>,
    Option<GsiItem>,
    Option<GsiItem>,
    Option<GsiItem>,
) {
    let mut main_items = Vec::new();
    let mut backpack_items = Vec::new();
    let mut stash_items = Vec::new();
    let mut tp_scroll = None;
    let mut neutral_item = None;
    let mut neutral_enhancement = None;

    let Some(v) = val else {
        return (
            main_items,
            backpack_items,
            stash_items,
            tp_scroll,
            neutral_item,
            neutral_enhancement,
        );
    };

    let map: BTreeMap<String, serde_json::Value> =
        serde_json::from_value(v.clone()).unwrap_or_default();

    for (slot, item_val) in map {
        let Ok(item) = serde_json::from_value::<GsiItem>(item_val) else {
            continue;
        };
        if item.name.is_empty() || item.name == "empty" {
            continue;
        }
        if slot.starts_with("slot") {
            main_items.push((slot, item));
        } else if slot.starts_with("backpack") {
            backpack_items.push((slot, item));
        } else if slot.starts_with("stash") {
            stash_items.push((slot, item));
        } else if slot.starts_with("teleport") {
            tp_scroll = Some(item);
        } else if slot.starts_with("neutral") {
            let is_enhancement =
                slot == "neutral1" || item.name.starts_with("item_enhancement_");
            if is_enhancement {
                neutral_enhancement = Some(item);
            } else {
                neutral_item = Some(item);
            }
        }
    }

    (
        main_items,
        backpack_items,
        stash_items,
        tp_scroll,
        neutral_item,
        neutral_enhancement,
    )
}

fn extract_abilities(val: Option<&serde_json::Value>) -> Vec<GsiAbility> {
    let Some(v) = val else {
        return Vec::new();
    };
    let map: BTreeMap<String, serde_json::Value> =
        serde_json::from_value(v.clone()).unwrap_or_default();
    let mut abilities: Vec<GsiAbility> = map
        .into_iter()
        .filter_map(|(slot, av)| {
            let mut ab = serde_json::from_value::<GsiAbility>(av).ok()?;
            if ab.name.is_empty() || ab.name == "empty" {
                return None;
            }
            ab.slot_index = slot
                .strip_prefix("ability")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(99);
            Some(ab)
        })
        .collect();
    abilities.sort_by_key(|a| a.slot_index);
    abilities
}

fn extract_minimap(val: Option<&serde_json::Value>) -> Vec<GsiMinimapObject> {
    let Some(obj) = val.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_key, entry) in obj {
        let Some(m) = entry.as_object() else {
            continue;
        };
        let unitname = m
            .get("unitname")
            .or_else(|| m.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let image = m
            .get("image")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let team = m.get("team").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let xpos = m.get("xpos").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let ypos = m.get("ypos").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        if !unitname.is_empty() || !image.is_empty() {
            out.push(GsiMinimapObject {
                unitname,
                image,
                team,
                xpos,
                ypos,
            });
        }
    }
    out
}

fn extract_spectator_heroes(val: Option<&serde_json::Value>) -> Vec<GsiSpectatorHero> {
    let Some(v) = val else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (team_key, team_id) in [("team2", 2), ("team3", 3)] {
        let Some(team_obj) = v.get(team_key).and_then(|t| t.as_object()) else {
            continue;
        };
        for (_slot, h_val) in team_obj {
            let parsed: GsiHero = serde_json::from_value(h_val.clone()).unwrap_or_default();
            if parsed.id > 0 || !parsed.name.is_empty() {
                out.push(GsiSpectatorHero {
                    team: team_id,
                    hero: parsed,
                });
            }
        }
    }
    out
}

/// Converts Dota 2 internal hero key (`npc_dota_hero_antimage`) into readable title.
pub fn format_hero_name(raw: &str) -> String {
    if raw.is_empty() {
        return "Не выбран".to_string();
    }
    let clean = raw.strip_prefix("npc_dota_hero_").unwrap_or(raw);
    if let Some(entry) = crate::coach::heroes::find_catalog_hero(clean) {
        return entry.name.to_string();
    }
    match clean {
        "nevermore" => "Shadow Fiend".to_string(),
        "zuus" => "Zeus".to_string(),
        "windrunner" => "Windranger".to_string(),
        "wisp" => "Io".to_string(),
        "obsidian_destroyer" => "Outworld Devourer".to_string(),
        "skeleton_king" => "Wraith King".to_string(),
        "rattletrap" => "Clockwerk".to_string(),
        "furion" => "Nature's Prophet".to_string(),
        "life_stealer" => "Lifestealer".to_string(),
        "doom_bringer" => "Doom".to_string(),
        "shredder" => "Timbersaw".to_string(),
        "magnataur" => "Magnus".to_string(),
        "treant" => "Treant Protector".to_string(),
        "abyssal_underlord" => "Underlord".to_string(),
        "centaur" => "Centaur Warrunner".to_string(),
        "vengefulspirit" => "Vengeful Spirit".to_string(),
        "queenofpain" => "Queen of Pain".to_string(),
        "antimage" => "Anti-Mage".to_string(),
        "necrolyte" => "Necrophos".to_string(),
        "ringmaster" => "Ring Master".to_string(),
        "templar_assassin" => "Templar Assassin".to_string(),
        "phantom_lancer" => "Phantom Lancer".to_string(),
        "phantom_assassin" => "Phantom Assassin".to_string(),
        "faceless_void" => "Faceless Void".to_string(),
        "drow_ranger" => "Drow Ranger".to_string(),
        "crystal_maiden" => "Crystal Maiden".to_string(),
        _ => title_case_underscores(clean),
    }
}

/// Converts Dota 2 internal item key (`item_black_king_bar`) into compact readable name.
pub fn format_item_name(raw: &str) -> String {
    let clean = raw.strip_prefix("item_").unwrap_or(raw);
    match clean {
        "black_king_bar" => "BKB".to_string(),
        "tpscroll" => "TP".to_string(),
        "bfury" => "Battle Fury".to_string(),
        "manta" => "Manta".to_string(),
        "power_treads" => "Treads".to_string(),
        "phase_boots" => "Phase".to_string(),
        "arcane_boots" => "Arcanes".to_string(),
        "travel_boots" | "travel_boots_2" => "BoT".to_string(),
        "blink" => "Blink".to_string(),
        "magic_wand" => "Wand".to_string(),
        "magic_stick" => "Stick".to_string(),
        "quelling_blade" => "Quelling".to_string(),
        "hand_of_midas" => "Midas".to_string(),
        "ultimate_scepter" => "Aghanim".to_string(),
        "aghanims_shard" => "Shard".to_string(),
        "ward_observer" => "Observer".to_string(),
        "ward_sentry" => "Sentry".to_string(),
        "ward_dispenser" => "Wards".to_string(),
        "smoke_of_deceit" => "Smoke".to_string(),
        "dust" => "Dust".to_string(),
        "aegis" => "Aegis".to_string(),
        "silver_edge" => "Silver Edge".to_string(),
        "invis_sword" => "Shadow Blade".to_string(),
        "greater_crit" => "Daedalus".to_string(),
        "monkey_king_bar" => "MKB".to_string(),
        "sphere" => "Linken's".to_string(),
        "cyclone" => "Eul's".to_string(),
        "force_staff" => "Force Staff".to_string(),
        "glimmer_cape" => "Glimmer".to_string(),
        _ => title_case_underscores(clean),
    }
}

pub fn format_ability_name(hero_raw: &str, ability_raw: &str) -> String {
    let clean = match ability_raw {
        "earthshaker_aftershock" => return "Афтершок".to_string(),
        "earthshaker_fissure" => return "Фиссура".to_string(),
        "earthshaker_enchant_totem" => return "Тотем".to_string(),
        "earthshaker_echo_slam" => return "Echo Slam".to_string(),
        "juggernaut_blade_fury" => return "Blade Fury (крутилка)".to_string(),
        "juggernaut_healing_ward" => return "Healing Ward".to_string(),
        "juggernaut_blade_dance" => return "Крит (Blade Dance)".to_string(),
        "juggernaut_omni_slash" => return "Omnislash".to_string(),
        "antimage_mana_break" => return "Mana Break".to_string(),
        "antimage_blink" => return "Blink".to_string(),
        "antimage_counterspell" => return "Counterspell".to_string(),
        "antimage_mana_void" => return "Mana Void".to_string(),
        "sven_storm_bolt" => return "Storm Hammer".to_string(),
        "sven_great_cleave" => return "Great Cleave".to_string(),
        "sven_warcry" => return "Warcry".to_string(),
        "sven_gods_strength" => return "God's Strength".to_string(),
        "axe_berserkers_call" => return "Berserker's Call".to_string(),
        "axe_battle_hunger" => return "Battle Hunger".to_string(),
        "axe_counter_helix" => return "Counter Helix".to_string(),
        "axe_culling_blade" => return "Culling Blade".to_string(),
        _ => {
            let hero_prefix = hero_raw
                .strip_prefix("npc_dota_hero_")
                .unwrap_or(hero_raw);
            ability_raw
                .strip_prefix(&format!("{hero_prefix}_"))
                .unwrap_or(ability_raw)
        }
    };
    title_case_underscores(clean)
}

fn title_case_underscores(s: &str) -> String {
    s.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_match_gsi_payload() {
        let json = r#"{
            "provider": { "name": "Dota 2", "appid": 570, "version": 47, "timestamp": 1700000000 },
            "auth": { "token": "dotabuster_local_v1" },
            "map": {
                "name": "start",
                "matchid": "8123456789",
                "clock_time": 412,
                "daytime": true,
                "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
                "radiant_score": 8,
                "dire_score": 5,
                "ward_purchase_cooldown": 0
            },
            "player": {
                "name": "CarryPlayer",
                "activity": "playing",
                "kills": 3,
                "deaths": 1,
                "assists": 4,
                "lasthits": 54,
                "denies": 7,
                "gold": 1850,
                "gpm": 540,
                "xpm": 610
            },
            "hero": {
                "id": 8,
                "name": "npc_dota_hero_juggernaut",
                "level": 9,
                "alive": true,
                "buyback_cost": 410,
                "buyback_cooldown": 0,
                "health": 980,
                "max_health": 1100,
                "health_percent": 89,
                "mana": 310,
                "max_mana": 450,
                "mana_percent": 69,
                "aghanim_shard": false
            },
            "items": {
                "slot0": { "name": "item_phase_boots" },
                "slot1": { "name": "item_bfury" },
                "slot2": { "name": "empty" },
                "teleport0": { "name": "item_tpscroll", "charges": 1 },
                "neutral0": { "name": "empty" }
            }
        }"#;

        let raw: GsiPayload = serde_json::from_str(json).expect("should parse live JSON");
        let state = NormalizedGameState::from_raw(&raw, 1, 1700000001);

        assert_eq!(state.phase(), MatchPhase::InProgress);
        assert_eq!(state.map.clock_time, 412);
        assert_eq!(state.player.lasthits, 54);
        assert_eq!(format_hero_name(&state.hero.name), "Juggernaut");
        assert_eq!(state.main_items.len(), 2);
        assert!(state.tp_scroll.is_some());
        assert!(state.neutral_item.is_none());
        assert!(state.neutral_enhancement.is_none());
        assert!(state.has_item_containing("bfury"));
    }

    #[test]
    fn keeps_neutral_artifact_separate_from_enhancement() {
        let json = r#"{
            "map": { "clock_time": 1850, "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS" },
            "items": {
                "slot0": { "name": "item_power_treads" },
                "neutral0": { "name": "item_dandelion_amulet", "item_level": 3, "passive": true },
                "neutral1": { "name": "item_enhancement_quickened", "item_level": 3, "passive": true }
            }
        }"#;
        let raw: GsiPayload = serde_json::from_str(json).expect("should parse 7.38+ neutral slots");
        let state = NormalizedGameState::from_raw(&raw, 4, 1700000300);
        assert_eq!(
            state.neutral_item.as_ref().map(|i| i.name.as_str()),
            Some("item_dandelion_amulet")
        );
        assert_eq!(
            state.neutral_enhancement.as_ref().map(|i| i.name.as_str()),
            Some("item_enhancement_quickened")
        );
    }

    #[test]
    fn parses_draft_stage_picks_and_bans() {
        let json = r#"{
            "map": {
                "game_state": "DOTA_GAMERULES_STATE_HERO_SELECTION"
            },
            "draft": {
                "activeteam": 2,
                "activeteam_time_remaining": 22,
                "pick": true,
                "radiant": {
                    "home_team": true,
                    "ban0_class": "npc_dota_hero_pudge",
                    "pick0_class": "npc_dota_hero_lion"
                },
                "dire": {
                    "home_team": false,
                    "pick0_class": "npc_dota_hero_phantom_lancer",
                    "pick1_class": "npc_dota_hero_bristleback"
                }
            }
        }"#;
        let raw: GsiPayload = serde_json::from_str(json).expect("should parse draft");
        let state = NormalizedGameState::from_raw(&raw, 1, 1700000005);
        assert_eq!(state.phase(), MatchPhase::Drafting);
        assert_eq!(state.draft.time_remaining, 22);
        assert_eq!(state.draft.allied_picks, vec!["npc_dota_hero_lion"]);
        assert_eq!(
            state.draft.enemy_picks,
            vec!["npc_dota_hero_phantom_lancer", "npc_dota_hero_bristleback"]
        );
        assert_eq!(state.draft.banned_heroes, vec!["npc_dota_hero_pudge"]);
    }

    #[test]
    fn parses_menu_heartbeat_with_empty_hero() {
        let json = r#"{
            "provider": { "name": "Dota 2", "appid": 570, "version": 47, "timestamp": 1700000100 },
            "player": { "activity": "menu" },
            "hero": {}
        }"#;
        let raw: GsiPayload = serde_json::from_str(json).expect("should parse menu heartbeat");
        let state = NormalizedGameState::from_raw(&raw, 2, 1700000101);
        assert_eq!(state.phase(), MatchPhase::Menu);
        assert!(!state.is_in_match());
    }

    #[test]
    fn parses_roshan_block_and_events_array() {
        let json = r#"{
            "map": { "clock_time": 1245, "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS" },
            "roshan": { "alive": false, "phase_time_remaining": 300, "spawn_phase": 1 },
            "events": [
                { "event_type": "roshan_killed", "game_time": 1245 },
                { "event_type": "aegis_picked_up", "game_time": 1248, "hero": "npc_dota_hero_sven" }
            ]
        }"#;
        let raw: GsiPayload = serde_json::from_str(json).expect("should parse roshan+events");
        let state = NormalizedGameState::from_raw(&raw, 3, 1700000200);
        assert_eq!(state.roshan.as_ref().and_then(|r| r.alive), Some(false));
        assert_eq!(state.events.len(), 2);
        assert_eq!(state.events[0].event_type, "roshan_killed");
    }

    #[test]
    fn parses_minimap_and_spectator_heroes() {
        let json = r#"{
            "map": { "clock_time": 300, "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS" },
            "player": { "team_name": "radiant" },
            "hero": {
                "team2": { "player0": { "id": 8, "name": "npc_dota_hero_juggernaut", "alive": true, "xpos": -1000, "ypos": -1000 } },
                "team3": { "player5": { "id": 14, "name": "npc_dota_hero_pudge", "alive": true, "xpos": 1200, "ypos": 800 } }
            },
            "minimap": {
                "o0": { "unitname": "npc_dota_ward_base", "image": "minimap_ward", "team": 3, "xpos": -1400, "ypos": 1100 }
            }
        }"#;
        let raw: GsiPayload = serde_json::from_str(json).expect("should parse minimap+spectator");
        let state = NormalizedGameState::from_raw(&raw, 4, 1700000300);
        assert_eq!(state.spectator_heroes.len(), 2);
        assert_eq!(state.minimap_objects.len(), 1);
        assert_eq!(state.minimap_objects[0].unitname, "npc_dota_ward_base");
        assert_eq!(state.my_team_id(), Some(2));
    }
}
