use super::Role;
use crate::meta::{normalize_hero_key, MetaDatabase};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeroAttr {
    Strength,
    Agility,
    Intelligence,
    Universal,
}

impl HeroAttr {
    pub fn short(self) -> &'static str {
        match self {
            Self::Strength => "СИЛ",
            Self::Agility => "ЛОВ",
            Self::Intelligence => "ИНТ",
            Self::Universal => "УНИ",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HeroProfile {
    pub id: &'static str,
    pub name: &'static str,
    pub short_code: &'static str,
    pub attr: HeroAttr,
    pub roles: &'static [Role],
    pub style_tag: &'static str,
    pub starter_tip: &'static str,
    pub counters: &'static [&'static str],
    pub weak_to: &'static [&'static str],
}

#[derive(Debug, Clone)]
pub struct RecHero {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct DraftRecommendation {
    pub hero: RecHero,
    pub score: i32,
    pub reason: String,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HeroPoolPrefs {
    pub favorites_by_role: std::collections::HashMap<String, Vec<String>>,
    pub ignored: Vec<String>,
    pub only_favorites_in_draft: bool,
}

impl HeroPoolPrefs {
    pub fn role_key(role: Role) -> &'static str {
        match role {
            Role::Carry => "carry",
            Role::Mid => "mid",
            Role::Offlane => "offlane",
            Role::Support4 => "support4",
            Role::Support5 => "support5",
        }
    }

    pub fn is_favorite(&self, role: Role, hero_key: &str) -> bool {
        let norm = normalize_hero_key(hero_key);
        self.favorites_by_role
            .get(Self::role_key(role))
            .map(|list| list.iter().any(|k| k == &norm))
            .unwrap_or(false)
    }

    pub fn is_ignored(&self, hero_key: &str) -> bool {
        let norm = normalize_hero_key(hero_key);
        self.ignored.iter().any(|k| k == &norm)
    }

    pub fn toggle_favorite(&mut self, role: Role, hero_key: &str) {
        let norm = normalize_hero_key(hero_key);
        self.ignored.retain(|k| k != &norm);
        let entry = self
            .favorites_by_role
            .entry(Self::role_key(role).to_string())
            .or_default();
        if let Some(pos) = entry.iter().position(|k| k == &norm) {
            entry.remove(pos);
        } else {
            entry.push(norm);
        }
    }

    pub fn toggle_ignored(&mut self, hero_key: &str) {
        let norm = normalize_hero_key(hero_key);
        if let Some(pos) = self.ignored.iter().position(|k| k == &norm) {
            self.ignored.remove(pos);
        } else {
            for list in self.favorites_by_role.values_mut() {
                list.retain(|k| k != &norm);
            }
            self.ignored.push(norm);
        }
    }

    pub fn clear_role_favorites(&mut self, role: Role) {
        self.favorites_by_role.remove(Self::role_key(role));
    }

    pub fn clear_ignored(&mut self) {
        self.ignored.clear();
    }

    pub fn favorite_count_for(&self, role: Role) -> usize {
        self.favorites_by_role
            .get(Self::role_key(role))
            .map(|v| v.len())
            .unwrap_or(0)
    }

    fn prefs_path() -> std::path::PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("DotaBuster").join("hero_pool.json")
    }

    pub fn load_from_disk() -> Self {
        let p = Self::prefs_path();
        if let Ok(txt) = std::fs::read_to_string(&p) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&txt) {
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save_to_disk(&self) {
        let p = Self::prefs_path();
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&p, json);
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThreatWarning {
    pub enemy_name: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct DraftAdvice {
    pub recommendations: Vec<DraftRecommendation>,
    pub threats: Vec<ThreatWarning>,
    pub strategy_headline: String,
    pub strategy_detail: String,
}

pub const HERO_POOL: &[HeroProfile] = &[
    // Carries
    HeroProfile {
        id: "npc_dota_hero_juggernaut",
        name: "Juggernaut",
        short_code: "JG",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Темп · Хил · Иммунитет",
        starter_tip: "Возьми Tango + Quelling + ветки, на 1-м уровне Blade Fury под килл или фарм пачки.",
        counters: &["pudge", "lion", "tidehunter", "shadow_shaman", "crystal_maiden"],
        weak_to: &["ursa", "axe", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_templar_assassin",
        name: "Templar Assassin",
        short_code: "TA",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry, Role::Mid],
        style_tag: "Берст · Рошан · Темп",
        starter_tip: "Фармь древние стаки с Psi Blades и забирай Рошана сразу после Desolator + Blink.",
        counters: &["puck", "invoker", "sniper", "drow_ranger", "shadow_fiend"],
        weak_to: &["viper", "huskar", "venomancer", "pudge"],
    },
    HeroProfile {
        id: "npc_dota_hero_sven",
        name: "Sven",
        short_code: "SV",
        attr: HeroAttr::Strength,
        roles: &[Role::Carry],
        style_tag: "Сплиш · Против иллюзий",
        starter_tip: "Быстро стакай лес и забирай большие пачки с Great Cleave — к 15-й минуте нужен Echo/Mom + BKB.",
        counters: &["phantom_lancer", "naga_siren", "chaos_knight", "terrorblade", "meepo"],
        weak_to: &["viper", "razor", "drow_ranger"],
    },
    HeroProfile {
        id: "npc_dota_hero_antimage",
        name: "Anti-Mage",
        short_code: "AM",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Сплитпуш · Против магов",
        starter_tip: "Играй безопасно до Battle Fury, уходи на свободные линии и сжигай ману ключевым кастерам.",
        counters: &["medusa", "storm_spirit", "leshrac", "zuus", "skywrath_mage"],
        weak_to: &["axe", "legion_commander", "phantom_assassin", "meepo"],
    },
    HeroProfile {
        id: "npc_dota_hero_drow_ranger",
        name: "Drow Ranger",
        short_code: "DR",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Дальний урон · Против брони",
        starter_tip: "Держи дистанцию на линии через Frost Arrows, купи Pike раньше Daedalus против прыгунов.",
        counters: &["morphling", "terrorblade", "timbersaw", "axe", "necrolyte"],
        weak_to: &["phantom_assassin", "spirit_breaker", "mars"],
    },
    HeroProfile {
        id: "npc_dota_hero_ursa",
        name: "Ursa",
        short_code: "UR",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Рошан · Сильная линия",
        starter_tip: "Выбивай оффлейнера пачками Fury Swipes и забирай раннего Рошана после Battle Fury / Diffusal.",
        counters: &["pudge", "timbersaw", "bristleback", "tidehunter", "axe"],
        weak_to: &["viper", "drow_ranger", "razor"],
    },
    HeroProfile {
        id: "npc_dota_hero_phantom_lancer",
        name: "Phantom Lancer",
        short_code: "PL",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Иллюзии · Затяжной лейт",
        starter_tip: "Старайся не умирать до Diffusal + Aghanim, путай врага иллюзиями с Doppelganger.",
        counters: &["sniper", "invoker", "arc_warden", "templar_assassin"],
        weak_to: &["sven", "earthshaker", "leshrac", "axe"],
    },
    HeroProfile {
        id: "npc_dota_hero_faceless_void",
        name: "Faceless Void",
        short_code: "FV",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Контроль · Хроносфера",
        starter_tip: "Не трать Time Walk вперёд без страховки, ищи Хроносферу под прокаст команды.",
        counters: &["weaver", "puck", "storm_spirit", "ember_spirit", "slark"],
        weak_to: &["vengefulspirit", "silencer", "dazzle"],
    },
    HeroProfile {
        id: "npc_dota_hero_life_stealer",
        name: "Lifestealer",
        short_code: "LS",
        attr: HeroAttr::Strength,
        roles: &[Role::Carry],
        style_tag: "Встроенное BKB · Против жира",
        starter_tip: "На линии дави танков через Feast + Rage, вылетай из мобильных инициаторов в драке.",
        counters: &["pudge", "centaur", "tidehunter", "bristleback", "earthshaker"],
        weak_to: &["slark", "ursa", "razor"],
    },
    // Mid
    HeroProfile {
        id: "npc_dota_hero_storm_spirit",
        name: "Storm Spirit",
        short_code: "SS",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid],
        style_tag: "Мобильность · Ганги с 6-го",
        starter_tip: "Контроль руны воды на 2:00 и 4:00 для Bottle, после 6-го смещайся на боковые линии.",
        counters: &["sniper", "tinker", "arc_warden", "zuus", "crystal_maiden"],
        weak_to: &["antimage", "silencer", "doom_bringer"],
    },
    HeroProfile {
        id: "npc_dota_hero_ember_spirit",
        name: "Ember Spirit",
        short_code: "ES",
        attr: HeroAttr::Agility,
        roles: &[Role::Mid],
        style_tag: "Темп · Уворот · Сплит",
        starter_tip: "Обязательно держи Remnant в тылу перед влётом, забирай руны воды на миде.",
        counters: &["phantom_lancer", "naga_siren", "puck", "meepo"],
        weak_to: &["viper", "huskar", "monkey_king"],
    },
    HeroProfile {
        id: "npc_dota_hero_puck",
        name: "Puck",
        short_code: "PK",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid],
        style_tag: "Инициация · Ловкость в драке",
        starter_tip: "До 6-й минуты толкай пачку Orb и забирай руны, затем ищи киллы с Dream Coil.",
        counters: &["ember_spirit", "storm_spirit", "weaver", "phantom_assassin"],
        weak_to: &["silencer", "night_stalker", "templar_assassin"],
    },
    HeroProfile {
        id: "npc_dota_hero_viper",
        name: "Viper",
        short_code: "VP",
        attr: HeroAttr::Agility,
        roles: &[Role::Mid, Role::Offlane],
        style_tag: "Истощение · Доминирует линию",
        starter_tip: "Выключи вражеские пассивки с Nethertoxin — идеальный ответ на Bristleback, PA и Huskar.",
        counters: &["bristleback", "phantom_assassin", "huskar", "templar_assassin", "timbersaw"],
        weak_to: &["antimage", "sniper", "phantom_lancer"],
    },
    HeroProfile {
        id: "npc_dota_hero_nevermore",
        name: "Shadow Fiend",
        short_code: "SF",
        attr: HeroAttr::Agility,
        roles: &[Role::Mid, Role::Carry],
        style_tag: "Огромный урон · Сноубол",
        starter_tip: "Набери души на первых пачках и стакай ближайший кемп, чтобы быстрее дойти до BKB/Blink.",
        counters: &["meepo", "slark", "juggernaut"],
        weak_to: &["zuus", "pudge", "spirit_breaker"],
    },
    HeroProfile {
        id: "npc_dota_hero_queenofpain",
        name: "Queen of Pain",
        short_code: "QP",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid],
        style_tag: "Маг-берст · Доминирование",
        starter_tip: "Харась кинжалом на 1–3 уровнях, не прыгай в центр драки без BKB или Kay/Eul.",
        counters: &["zuus", "drow_ranger", "sniper", "invoker"],
        weak_to: &["puck", "antimage", "silencer"],
    },
    // Offlane
    HeroProfile {
        id: "npc_dota_hero_axe",
        name: "Axe",
        short_code: "AX",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Сквозь BKB · Против ловкачей",
        starter_tip: "Ранний Vanguard/Phase и быстрый Blink Dagger — наказывай керри в пачке крипов.",
        counters: &["phantom_assassin", "drow_ranger", "antimage", "phantom_lancer", "troll_warlord"],
        weak_to: &["viper", "ursa", "lifestealer", "timbersaw"],
    },
    HeroProfile {
        id: "npc_dota_hero_mars",
        name: "Mars",
        short_code: "MR",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Арена · Сейв команды",
        starter_tip: "Сбей темп вражеским дальникам Ареной, собери Blink + BKB к ключевым тимфайтам.",
        counters: &["drow_ranger", "sniper", "windrunner", "weaver"],
        weak_to: &["lifestealer", "juggernaut", "timbersaw"],
    },
    HeroProfile {
        id: "npc_dota_hero_centaur",
        name: "Centaur Warrunner",
        short_code: "CW",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Фронтлейн · Глобал-ускорение",
        starter_tip: "Ультой спасаешь союзников от гангов по всей карте, после Blink инициируй первым.",
        counters: &["weaver", "windrunner", "phantom_assassin", "sniper"],
        weak_to: &["lifestealer", "timbersaw", "ursa"],
    },
    HeroProfile {
        id: "npc_dota_hero_tidehunter",
        name: "Tidehunter",
        short_code: "TH",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Ravage · Снятие дебафов",
        starter_tip: "Krill Eater и Kraken Shell позволяют стоять тяжёлую линию; ищи Ravage по 2+ героям.",
        counters: &["slark", "faceless_void", "templar_assassin", "phantom_assassin"],
        weak_to: &["ursa", "lifestealer", "viper"],
    },
    HeroProfile {
        id: "npc_dota_hero_bristleback",
        name: "Bristleback",
        short_code: "BB",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane, Role::Carry],
        style_tag: "Танк · Давление на линии",
        starter_tip: "Разводи врагов на ману на первых уровнях, держись спиной под фокусом и бери Aghanim/Bloodstone.",
        counters: &["pudge", "zuus", "crystal_maiden", "rubick"],
        weak_to: &["viper", "ursa", "lifestealer", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_legion_commander",
        name: "Legion Commander",
        short_code: "LC",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Дуэль · Снятие контроля",
        starter_tip: "Снимай станы союзникам вторым скиллом, после Blink+Blade Mail лови мобильных коров.",
        counters: &["antimage", "weaver", "storm_spirit", "ember_spirit", "puck"],
        weak_to: &["dazzle", "oracle", "ursa"],
    },
    // Support 4
    HeroProfile {
        id: "npc_dota_hero_spirit_breaker",
        name: "Spirit Breaker",
        short_code: "SB",
        attr: HeroAttr::Strength,
        roles: &[Role::Support4, Role::Offlane],
        style_tag: "Роам по карте · Сквозь BKB",
        starter_tip: "Выходи на мид под 2:00/4:00 руны воды и сбивай сплитпушеров на любой линии.",
        counters: &["sniper", "drow_ranger", "tinker", "antimage", "nevermore"],
        weak_to: &["underlord", "rubick", "lion"],
    },
    HeroProfile {
        id: "npc_dota_hero_rubick",
        name: "Rubick",
        short_code: "RB",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support4],
        style_tag: "Кража ультов · Сейв позицией",
        starter_tip: "Покупай Smoke на 4–6 минуты, держи дистанцию и жди ключевой ульт врага (Ravage, Black Hole).",
        counters: &["enigma", "tidehunter", "magnus", "pudge", "earthshaker"],
        weak_to: &["night_stalker", "spirit_breaker", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_earthshaker",
        name: "Earthshaker",
        short_code: "EK",
        attr: HeroAttr::Strength,
        roles: &[Role::Support4, Role::Offlane],
        style_tag: "Против иллюзий · Стан-цепочка",
        starter_tip: "Закрывай отход фиссурой на линии, стакай древних и жди Blink Dagger.",
        counters: &["phantom_lancer", "naga_siren", "broodmother", "chaos_knight", "meepo"],
        weak_to: &["rubick", "life_stealer", "clockwerk"],
    },
    HeroProfile {
        id: "npc_dota_hero_hoodwink",
        name: "Hoodwink",
        short_code: "HW",
        attr: HeroAttr::Agility,
        roles: &[Role::Support4],
        style_tag: "Break · Дальний контроль",
        starter_tip: "Ульт отключает пассивки (Bristleback, PA) — прячься в деревьях и сбивай телепорты.",
        counters: &["bristleback", "phantom_assassin", "spectre", "huskar"],
        weak_to: &["spirit_breaker", "storm_spirit", "zuus"],
    },
    // Support 5
    HeroProfile {
        id: "npc_dota_hero_lion",
        name: "Lion",
        short_code: "LN",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5, Role::Support4],
        style_tag: "Мгновенный хекс · Против иллюзий",
        starter_tip: "Мана-дрейн сразу сбивает иллюзии и наказывает силовиков без маны; береги лотосы на 3:00.",
        counters: &["slark", "storm_spirit", "weaver", "ember_spirit", "medusa"],
        weak_to: &["pudge", "juggernaut", "rubick"],
    },
    HeroProfile {
        id: "npc_dota_hero_oracle",
        name: "Oracle",
        short_code: "OR",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Сейв ультой · Развеивание",
        starter_tip: "Снимай руты и баффы первым скиллом, держи False Promise под критический фокус врагов.",
        counters: &["legion_commander", "necrolyte", "dark_seer", "ember_spirit"],
        weak_to: &["axe", "phantom_assassin", "night_stalker"],
    },
    HeroProfile {
        id: "npc_dota_hero_dazzle",
        name: "Dazzle",
        short_code: "DZ",
        attr: HeroAttr::Universal,
        roles: &[Role::Support5],
        style_tag: "Shallow Grave · Сильная линия",
        starter_tip: "Агрессивно разменивайся с Poison Touch на 1–2 уровне, не подставляйся сам до Grave.",
        counters: &["legion_commander", "faceless_void", "necrolyte", "huskar"],
        weak_to: &["axe", "ancient_apparition", "silencer"],
    },
    HeroProfile {
        id: "npc_dota_hero_crystal_maiden",
        name: "Crystal Maiden",
        short_code: "CM",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Аура маны · Заморозка мобильных",
        starter_tip: "Возьми 1-й уровень Frostbite для рун, стакай лес и забирай мудрость на 7:00.",
        counters: &["ember_spirit", "weaver", "pangolier", "slark"],
        weak_to: &["juggernaut", "spirit_breaker", "rubick"],
    },
    HeroProfile {
        id: "npc_dota_hero_jakiro",
        name: "Jakiro",
        short_code: "JK",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Пуш вышек · Сильный размен",
        starter_tip: "Сбивай скорость атаки вражескому керри Liquid Fire, забирай ранние T1 вышки.",
        counters: &["meepo", "chaos_knight", "troll_warlord", "ursa"],
        weak_to: &["rubick", "oracle", "life_stealer"],
    },
];

pub fn role_pool_heroes(role: Role) -> Vec<&'static HeroProfile> {
    HERO_POOL
        .iter()
        .filter(|h| h.roles.contains(&role))
        .take(5)
        .collect()
}

pub fn find_profile(hero_class: &str) -> Option<&'static HeroProfile> {
    let norm = hero_class.strip_prefix("npc_dota_hero_").unwrap_or(hero_class);
    HERO_POOL.iter().find(|h| {
        let h_norm = h.id.strip_prefix("npc_dota_hero_").unwrap_or(h.id);
        h_norm == norm
    })
}

pub fn build_draft_advice(
    role: Role,
    picked_hero: &str,
    allies: &[String],
    enemies: &[String],
    banned: &[String],
) -> DraftAdvice {
    score_draft_candidates(role, picked_hero, allies, enemies, banned, None, None)
}

/// Enriches draft recommendations with live OpenDota Immortal/Divine winrates and matchups.
#[allow(dead_code)]
pub fn build_live_draft_advice(
    role: Role,
    picked_hero: &str,
    allies: &[String],
    enemies: &[String],
    banned: &[String],
    db: &MetaDatabase,
) -> DraftAdvice {
    score_draft_candidates(role, picked_hero, allies, enemies, banned, Some(db), None)
}

/// Personalizes draft recommendations using the user's "Мои герои" and "Не предлагать" pools.
pub fn build_live_draft_advice_with_prefs(
    role: Role,
    picked_hero: &str,
    allies: &[String],
    enemies: &[String],
    banned: &[String],
    db: Option<&MetaDatabase>,
    prefs: &HeroPoolPrefs,
) -> DraftAdvice {
    score_draft_candidates(role, picked_hero, allies, enemies, banned, db, Some(prefs))
}

fn score_draft_candidates(
    role: Role,
    picked_hero: &str,
    allies: &[String],
    enemies: &[String],
    banned: &[String],
    db: Option<&MetaDatabase>,
    prefs: Option<&HeroPoolPrefs>,
) -> DraftAdvice {
    let enemy_keys: Vec<String> = enemies
        .iter()
        .map(|s| normalize_hero_key(s))
        .collect();
    let unavailable: Vec<String> = allies
        .iter()
        .chain(enemies.iter())
        .chain(banned.iter())
        .map(|s| normalize_hero_key(s))
        .collect();

    let strict_favs = prefs
        .map(|p| p.only_favorites_in_draft && p.favorite_count_for(role) > 0)
        .unwrap_or(false);

    let enemy_ids: Vec<(u32, String)> = db
        .map(|d| {
            enemies
                .iter()
                .filter_map(|e| d.find_hero(e).map(|h| (h.id, h.name.clone())))
                .collect()
        })
        .unwrap_or_default();

    let mut scored = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    for entry in super::heroes::ALL_HEROES {
        if prefs.map(|p| p.is_ignored(entry.key)).unwrap_or(false) {
            continue;
        }
        let is_fav = prefs.map(|p| p.is_favorite(role, entry.key)).unwrap_or(false);
        if strict_favs {
            if !is_fav {
                continue;
            }
        } else if !is_fav && !entry.roles.contains(&role) {
            continue;
        }
        if unavailable.iter().any(|u| u == entry.key) {
            continue;
        }
        seen_keys.insert(entry.key.to_string());

        let profile = find_profile(entry.key);
        let mut score = if profile.is_some() { 52 } else { 50 };
        if entry.roles.first() == Some(&role) {
            score += 4;
        }
        if is_fav {
            score += 48;
        }

        let mut good_against = Vec::new();
        let mut bad_against = Vec::new();

        if let Some(prof) = profile {
            for ek in &enemy_keys {
                if prof.counters.contains(&ek.as_str()) {
                    score += 22;
                    good_against.push(pretty_key(ek));
                }
                if prof.weak_to.contains(&ek.as_str()) {
                    score -= 18;
                    bad_against.push(pretty_key(ek));
                }
            }
        } else {
            let bonus = style_counter_bonus(entry.style, entry.key, &enemy_keys);
            score += bonus.0;
            good_against.extend(bonus.1);
        }

        let mut extra_notes = Vec::new();
        if let Some(d) = db {
            if let Some(mh) = d.find_hero(entry.key) {
                let mut wr_delta = (mh.high_wr - 50.0) * 1.3;
                if mh.high_picks > 0 {
                    extra_notes.push(format!("WR {:.1}%", mh.high_wr));
                }
                if let Some(matchups) = d.hero_matchups.get(&mh.id) {
                    for (eid, ename) in &enemy_ids {
                        if let Some(mu) = matchups.get(eid) {
                            if mu.games_played >= 15 {
                                let mwr = mu.winrate();
                                wr_delta += (mwr - 50.0) * 0.8;
                                if mwr >= 53.5 {
                                    extra_notes.push(format!("+{:.0}% vs {}", mwr - 50.0, ename));
                                }
                            }
                        }
                    }
                }
                score += wr_delta.round() as i32;
            }
        }

        let base_reason = if !good_against.is_empty() {
            format!("Силён против {}", good_against.join(", "))
        } else if !bad_against.is_empty() {
            format!("Осторожно: слаб против {}", bad_against.join(", "))
        } else if let Some(prof) = profile {
            prof.style_tag.to_string()
        } else {
            catalog_style_tag(entry).to_string()
        };

        let reason = if extra_notes.is_empty() {
            base_reason
        } else {
            format!("{} · {}", extra_notes.join(" · "), base_reason)
        };

        scored.push(DraftRecommendation {
            hero: RecHero {
                id: format!("npc_dota_hero_{}", entry.key),
                name: entry.name.to_string(),
            },
            score,
            reason,
            is_favorite: is_fav,
        });
    }

    scored.sort_by(|a, b| b.score.cmp(&a.score));
    scored.truncate(6);

    let threats = enemy_keys
        .iter()
        .map(|ek| ThreatWarning {
            enemy_name: pretty_key(ek),
            note: threat_note_for(ek).to_string(),
        })
        .collect();

    let (strategy_headline, strategy_detail) = if !picked_hero.is_empty() {
        if let Some(prof) = find_profile(picked_hero) {
            (
                format!("Выбран {} · план старта", prof.name),
                prof.starter_tip.to_string(),
            )
        } else {
            let hname = crate::gsi::types::format_hero_name(picked_hero);
            (
                format!("Выбран {hname} · проверь закуп"),
                "Возьми достаточно регена под линию и ключевые расходники до выхода крипов."
                    .to_string(),
            )
        }
    } else if let Some(top) = scored.first() {
        if enemies.is_empty() {
            (
                format!("Подбор на роль: {}", role.label()),
                "Выбери пики врагов ниже".to_string(),
            )
        } else {
            (
                format!("Лучший пик сейчас: {}", top.hero.name),
                top.reason.clone(),
            )
        }
    } else {
        (
            format!("Стадия драфта · {}", role.label()),
            "Оцени контроль команды, баланс физ/маг урона и линию.".to_string(),
        )
    };

    DraftAdvice {
        recommendations: scored,
        threats,
        strategy_headline,
        strategy_detail,
    }
}

fn catalog_style_tag(h: &super::heroes::CatalogHero) -> &'static str {
    use super::heroes::BuildStyle;
    match h.style {
        BuildStyle::CarryCleave => "Сплиш · Темп фарма",
        BuildStyle::CarryIllusion => "Иллюзии · Скейл в лейт",
        BuildStyle::CarryRanged => "Дальний физ-урон · Осада",
        BuildStyle::CarryProc => "Ближний бой · Давление 1×1",
        BuildStyle::MidTempoBottle => "Мобильный мид · Ганги с 6-го",
        BuildStyle::MidMagicCast => "Маг-бёрст · Урон по области",
        BuildStyle::MidRightClick => "Сильная линия · Физ/чистый урон",
        BuildStyle::OfflaneInitiator => "Инициация · Blink + контроль",
        BuildStyle::OfflaneAuraTank => "Фронтлейн · Ауры и выживаемость",
        BuildStyle::SupportRoam4 => "Роам · Помощь миду и контроль",
        BuildStyle::SupportBackline5 => "Сейв и контроль · Линия и вижн",
    }
}

fn style_counter_bonus(
    style: super::heroes::BuildStyle,
    hero_key: &str,
    enemy_keys: &[String],
) -> (i32, Vec<String>) {
    use super::heroes::BuildStyle;
    let mut delta = 0;
    let mut good = Vec::new();
    for ek in enemy_keys {
        let hit = match (style, ek.as_str()) {
            (BuildStyle::CarryCleave | BuildStyle::MidMagicCast, "phantom_lancer" | "naga_siren" | "chaos_knight" | "broodmother" | "meepo") => true,
            (BuildStyle::CarryIllusion, "oracle" | "bane" | "sniper" | "tinker" | "medusa") => true,
            (BuildStyle::OfflaneInitiator | BuildStyle::SupportRoam4, "sniper" | "drow_ranger" | "tinker" | "storm_spirit" | "puck") => true,
            (BuildStyle::SupportBackline5, "legion_commander" | "necrolyte" | "juggernaut" | "pudge") => true,
            (BuildStyle::MidRightClick, "bristleback" | "huskar" | "spectre" | "phantom_assassin") if matches!(hero_key, "viper" | "obsidian_destroyer" | "sniper") => true,
            (_, "bristleback" | "spectre" | "phantom_assassin") if hero_key == "silver_edge" => false,
            _ => false,
        };
        if hit {
            delta += 14;
            good.push(pretty_key(ek));
        }
    }
    (delta, good)
}

fn threat_note_for(key: &str) -> &'static str {
    match key {
        "bristleback" | "phantom_assassin" | "huskar" | "timbersaw" => {
            "Возьми Magic Stick со старта и планируй Break / Silver Edge или Vessel."
        }
        "phantom_lancer" | "medusa" => {
            "Нужен массовый урон по иллюзиям или выжигание маны; не затягивай в глубокий лейт."
        }
        "zuus" | "skywrath_mage" | "storm_spirit" => {
            "Обязателен ранний Magic Wand / Raindrop и контроль рун на реке."
        }
        "pudge" | "axe" => {
            "Ставь обзор на подходы в лес и держи позицию за крипами."
        }
        "slark" | "viper" => {
            "Не затягивай размен на линии — уходи под вышку до накопления стаков."
        }
        "legion_commander" => {
            "Держи Linken's/сейв-артефакт в голове и не фармь в одиночку без вижна."
        }
        _ => "Проверь тип урона и контролируй первые руны и лотосы.",
    }
}

fn pretty_key(key: &str) -> String {
    match key {
        "phantom_lancer" => "PL".to_string(),
        "phantom_assassin" => "PA".to_string(),
        "legion_commander" => "LC".to_string(),
        "drow_ranger" => "Drow".to_string(),
        "templar_assassin" => "TA".to_string(),
        "storm_spirit" => "Storm".to_string(),
        "ember_spirit" => "Ember".to_string(),
        "spirit_breaker" => "SB".to_string(),
        "crystal_maiden" => "CM".to_string(),
        "necrolyte" => "Necrophos".to_string(),
        "antimage" => "Anti-Mage".to_string(),
        "nevermore" => "SF".to_string(),
        "life_stealer" => "Lifestealer".to_string(),
        _ => crate::gsi::types::format_hero_name(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_counter_picks_against_enemy_draft() {
        let enemies = vec!["npc_dota_hero_phantom_lancer".to_string()];
        let advice = build_draft_advice(Role::Carry, "", &[], &enemies, &[]);
        assert!(!advice.recommendations.is_empty());
        assert_eq!(advice.recommendations[0].hero.name, "Sven");
        assert!(advice.recommendations[0].reason.contains("PL"));
    }

    #[test]
    fn respects_my_heroes_favorites_and_ignored_in_draft() {
        let mut prefs = HeroPoolPrefs::default();
        prefs.toggle_ignored("sven");
        prefs.toggle_favorite(Role::Carry, "juggernaut");
        prefs.toggle_favorite(Role::Carry, "drow_ranger");

        let enemies = vec!["npc_dota_hero_phantom_lancer".to_string()];
        let advice = build_live_draft_advice_with_prefs(
            Role::Carry,
            "",
            &[],
            &enemies,
            &[],
            None,
            &prefs,
        );
        // Sven ignored, Juggernaut favored
        assert!(!advice.recommendations.iter().any(|r| r.hero.name == "Sven"));
        assert!(advice.recommendations[0].is_favorite);

        prefs.only_favorites_in_draft = true;
        let strict = build_live_draft_advice_with_prefs(
            Role::Carry,
            "",
            &[],
            &enemies,
            &[],
            None,
            &prefs,
        );
        assert_eq!(strict.recommendations.len(), 2);
        assert!(strict.recommendations.iter().all(|r| r.is_favorite));
    }
}
