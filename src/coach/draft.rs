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
    pub fit_pct: u8,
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

    pub fn role_favorites(&self, role: Role) -> &[String] {
        self.favorites_by_role
            .get(Self::role_key(role))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn favorite_rank(&self, role: Role, hero_key: &str) -> Option<usize> {
        let norm = normalize_hero_key(hero_key);
        self.favorites_by_role
            .get(Self::role_key(role))
            .and_then(|list| list.iter().position(|k| k == &norm))
    }

    pub fn move_favorite(&mut self, role: Role, hero_key: &str, to_idx: usize) {
        let norm = normalize_hero_key(hero_key);
        if let Some(list) = self.favorites_by_role.get_mut(Self::role_key(role)) {
            if let Some(from_idx) = list.iter().position(|k| k == &norm) {
                let item = list.remove(from_idx);
                let dest = to_idx.min(list.len());
                list.insert(dest, item);
            }
        }
    }

    pub fn move_ignored(&mut self, hero_key: &str, to_idx: usize) {
        let norm = normalize_hero_key(hero_key);
        if let Some(from_idx) = self.ignored.iter().position(|k| k == &norm) {
            let item = self.ignored.remove(from_idx);
            let dest = to_idx.min(self.ignored.len());
            self.ignored.insert(dest, item);
        }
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
pub struct DraftAdvice {
    pub recommendations: Vec<DraftRecommendation>,
    pub strategy_headline: String,
    pub strategy_detail: String,
    pub ours_win_pct: u8,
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
    HeroProfile {
        id: "npc_dota_hero_slark",
        name: "Slark",
        short_code: "SL",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Ловит соло · Крадёт ловкость",
        starter_tip: "Сбивай варды пассивкой ульты, цепляй тонких саппортов через Shadow Blade / Aghanim.",
        counters: &["lifestealer", "pudge", "medusa", "drow_ranger"],
        weak_to: &["bloodseeker", "grimstroke", "earthshaker"],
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
    HeroProfile {
        id: "npc_dota_hero_invoker",
        name: "Invoker",
        short_code: "IN",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid],
        style_tag: "Контроль · Глобал Sun Strike",
        starter_tip: "Помогай боковым линиям через Sun Strike, держи Tornado/EMP под инициацию команды.",
        counters: &["medusa", "tinker", "templar_assassin", "juggernaut"],
        weak_to: &["antimage", "nyx_assassin", "storm_spirit"],
    },
    HeroProfile {
        id: "npc_dota_hero_zuus",
        name: "Zeus",
        short_code: "ZS",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid],
        style_tag: "Маг-урон · Вижн по вардам",
        starter_tip: "Держи дистанцию в драке с Aghanim/Phylactery, сбивай вражеские варды молнией.",
        counters: &["tinker", "puck", "phantom_lancer", "nevermore"],
        weak_to: &["antimage", "storm_spirit", "spectre"],
    },
    HeroProfile {
        id: "npc_dota_hero_lina",
        name: "Lina",
        short_code: "LN",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid, Role::Carry],
        style_tag: "Берст · Темп с Fiery Soul",
        starter_tip: "Набивай стаки Fiery Soul спамом скиллов, быстро забирай вышки после Travel/Gleipnir.",
        counters: &["phantom_lancer", "naga_siren", "puck", "templar_assassin"],
        weak_to: &["nyx_assassin", "spirit_breaker", "axe"],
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
    HeroProfile {
        id: "npc_dota_hero_abyssal_underlord",
        name: "Underlord",
        short_code: "UL",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Ауры · Глобал-портал",
        starter_tip: "Дави пачками через Firestorm и собирай Pipe/Crimson + Guardian Greaves для команды.",
        counters: &["spirit_breaker", "meepo", "chaos_knight", "slark"],
        weak_to: &["ursa", "lifestealer", "juggernaut"],
    },
    HeroProfile {
        id: "npc_dota_hero_doom_bringer",
        name: "Doom",
        short_code: "DM",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Выключает кора · Фарм пассивкой",
        starter_tip: "Жарь ключевого кастера или мобильного керри ультой сразу после Blink + BKB.",
        counters: &["storm_spirit", "ember_spirit", "weaver", "puck"],
        weak_to: &["lifestealer", "drow_ranger", "oracle"],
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
    HeroProfile {
        id: "npc_dota_hero_tusk",
        name: "Tusk",
        short_code: "TS",
        attr: HeroAttr::Strength,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Сейв в Снежке · Пробой через BKB",
        starter_tip: "Прячь союзников под фокусом в Snowball и сбивай BKB-телепорты Walrus Punch.",
        counters: &["enigma", "legion_commander", "faceless_void", "sniper"],
        weak_to: &["razor", "oracle", "rubick"],
    },
    HeroProfile {
        id: "npc_dota_hero_nyx_assassin",
        name: "Nyx Assassin",
        short_code: "NX",
        attr: HeroAttr::Universal,
        roles: &[Role::Support4],
        style_tag: "Охота в инвизе · Выжигание маны",
        starter_tip: "Контроль руны с 6-го уровня в Vendetta, наказывай магов с большим пулом маны.",
        counters: &["invoker", "tinker", "lina", "skywrath_mage"],
        weak_to: &["bounty_hunter", "slardar", "lifestealer"],
    },
    HeroProfile {
        id: "npc_dota_hero_tiny",
        name: "Tiny",
        short_code: "TN",
        attr: HeroAttr::Strength,
        roles: &[Role::Support4, Role::Mid],
        style_tag: "Бросок в команду · Прокаст",
        starter_tip: "Гангай мид с Toss на ранних уровнях, после Blink лови загулявших коров.",
        counters: &["drow_ranger", "sniper", "invoker", "hoodwink"],
        weak_to: &["lifestealer", "viper", "necromancer"],
    },
    HeroProfile {
        id: "npc_dota_hero_bounty_hunter",
        name: "Bounty Hunter",
        short_code: "BH",
        attr: HeroAttr::Agility,
        roles: &[Role::Support4],
        style_tag: "Track-золото · Анти-инвиз",
        starter_tip: "Вешай Track в каждой драке и сбивай курьеров в лесу на первых минутах.",
        counters: &["nyx_assassin", "riki", "clinkz", "weaver"],
        weak_to: &["slardar", "oracle", "abaddon"],
    },
    HeroProfile {
        id: "npc_dota_hero_mirana",
        name: "Mirana",
        short_code: "MN",
        attr: HeroAttr::Agility,
        roles: &[Role::Support4],
        style_tag: "Длинный стан · Командный инвиз",
        starter_tip: "Подставляй стрелу под чужой контроль и отступай с ультой всей командой.",
        counters: &["juggernaut", "lifestealer", "drow_ranger", "enigma"],
        weak_to: &["slardar", "bounty_hunter", "storm_spirit"],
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
    HeroProfile {
        id: "npc_dota_hero_warlock",
        name: "Warlock",
        short_code: "WL",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Fatal Bonds · Голем сквозь BKB",
        starter_tip: "Держись далеко за спиной керри, давай связку + Рок на контр-инициацию.",
        counters: &["phantom_lancer", "meepo", "chaos_knight", "enigma"],
        weak_to: &["rubick", "nyx_assassin", "silencer"],
    },
    HeroProfile {
        id: "npc_dota_hero_witch_doctor",
        name: "Witch Doctor",
        short_code: "WD",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Maledict · Огромный урон ульты",
        starter_tip: "Ставь бочонок в двух врагов + Maledict, бери Glimmer/Shard для сейва на ульте.",
        counters: &["huskar", "necrolyte", "axe", "lifestealer"],
        weak_to: &["rubick", "nyx_assassin", "silencer"],
    },
    HeroProfile {
        id: "npc_dota_hero_disruptor",
        name: "Disruptor",
        short_code: "DI",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Glimpse · Безмолвие по области",
        starter_tip: "Возвращай врага на ТП или Blink через Glimpse, держи Aghanim под тимфайты.",
        counters: &["antimage", "weaver", "storm_spirit", "ember_spirit"],
        weak_to: &["lifestealer", "juggernaut", "oracle"],
    },
    HeroProfile {
        id: "npc_dota_hero_shadow_shaman",
        name: "Shadow Shaman",
        short_code: "SH",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Долгий контроль · Снос вышек",
        starter_tip: "Хватаешь мобильных коров в Hex + Shackles и закрываешь рошпит/вышки змейками.",
        counters: &["storm_spirit", "weaver", "slark", "antimage"],
        weak_to: &["rubick", "oracle", "abaddon"],
    },
    HeroProfile {
        id: "npc_dota_hero_lich",
        name: "Lich",
        short_code: "LC",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Броня для коров · Анти-пуш",
        starter_tip: "Вешай Frost Shield на фронтового кора или вышку, врывайся в кучу врагов с ультой.",
        counters: &["meepo", "phantom_lancer", "chaos_knight", "ursa"],
        weak_to: &["rubick", "nyx_assassin", "oracle"],
    },
    HeroProfile {
        id: "npc_dota_hero_phantom_assassin",
        name: "Phantom Assassin",
        short_code: "PA",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Криты · Мобильный бёрст",
        starter_tip: "Копи Desolator + BKB, заходи с Blur по задней линии и выключай тонких саппортов.",
        counters: &["sniper", "drow_ranger", "zuus", "windrunner"],
        weak_to: &["axe", "centaur", "morphling"],
    },
    HeroProfile {
        id: "npc_dota_hero_morphling",
        name: "Morphling",
        short_code: "MP",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry, Role::Mid],
        style_tag: "Перекачка · Взрывной урон",
        starter_tip: "Следи за маной под перекачку в силу и используй Morph в сильных вражеских героев.",
        counters: &["sniper", "phantom_assassin", "ember_spirit", "storm_spirit"],
        weak_to: &["ancient_apparition", "lion", "doom_bringer"],
    },
    HeroProfile {
        id: "npc_dota_hero_medusa",
        name: "Medusa",
        short_code: "MD",
        attr: HeroAttr::Agility,
        roles: &[Role::Carry],
        style_tag: "Танк маной · Поздняя башня",
        starter_tip: "Стакай эншентов с Manta/Butterfly и встречай вражеские врывы ультой Stone Gaze.",
        counters: &["storm_spirit", "ember_spirit", "void_spirit", "marci"],
        weak_to: &["antimage", "nyx_assassin", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_void_spirit",
        name: "Void Spirit",
        short_code: "VS",
        attr: HeroAttr::Universal,
        roles: &[Role::Mid],
        style_tag: "Мобильность · Резонансный щит",
        starter_tip: "Забирай 6-ю минуту на рунах и наказывай загулявших коров через Astral Step + Dissimilate.",
        counters: &["sniper", "drow_ranger", "invoker", "zuus"],
        weak_to: &["puck", "doom_bringer", "faceless_void"],
    },
    HeroProfile {
        id: "npc_dota_hero_leshrac",
        name: "Leshrac",
        short_code: "LS",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid, Role::Offlane],
        style_tag: "Маг-урон · Быстрый пуш",
        starter_tip: "Сноси вышки Diabolic Edict и держи Bloodstone + Eul в гуще тимфайта.",
        counters: &["meepo", "chen", "broodmother", "phantom_lancer"],
        weak_to: &["life_stealer", "antimage", "pugna"],
    },
    HeroProfile {
        id: "npc_dota_hero_kunkka",
        name: "Kunkka",
        short_code: "KK",
        attr: HeroAttr::Strength,
        roles: &[Role::Mid, Role::Offlane],
        style_tag: "X-Mark · Корабль в драку",
        starter_tip: "Лови мобильных героев на X-Mark + Torrent, держи команду под баффом рома.",
        counters: &["puck", "templar_assassin", "ember_spirit", "slark"],
        weak_to: &["life_stealer", "juggernaut", "ursa"],
    },
    HeroProfile {
        id: "npc_dota_hero_pangolier",
        name: "Pangolier",
        short_code: "PN",
        attr: HeroAttr::Universal,
        roles: &[Role::Mid, Role::Offlane],
        style_tag: "Стан шаром · Разоружение",
        starter_tip: "Влетай в узкие проходы и рошпит под Rolling Thunder, сбивая позиционку врагов.",
        counters: &["chaos_knight", "drow_ranger", "phantom_lancer", "tinker"],
        weak_to: &["grimstroke", "bloodseeker", "puck"],
    },
    HeroProfile {
        id: "npc_dota_hero_necrolyte",
        name: "Necrophos",
        short_code: "NC",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Mid, Role::Offlane],
        style_tag: "Коса · Сустейн в тимфайте",
        starter_tip: "Выжигай плотных фронтлейнеров Heartstopper-аурой и закрывай ключевую цель косой.",
        counters: &["huskar", "sven", "axe", "ursa"],
        weak_to: &["ancient_apparition", "viper", "nyx_assassin"],
    },
    HeroProfile {
        id: "npc_dota_hero_slardar",
        name: "Slardar",
        short_code: "SL",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Раш · Срез брони · Быстрый Рошан",
        starter_tip: "Стакай Bash перед врывом с Blink, вешай ульту на коров и забирай раннего Рошана.",
        counters: &["riki", "bounty_hunter", "life_stealer", "sven"],
        weak_to: &["oracle", "abaddon", "drow_ranger"],
    },
    HeroProfile {
        id: "npc_dota_hero_primal_beast",
        name: "Primal Beast",
        short_code: "PB",
        attr: HeroAttr::Strength,
        roles: &[Role::Offlane],
        style_tag: "Инициация · Топтание по БКБ",
        starter_tip: "Разгоняйся на лайне Trample-оллами и фокуси тонких магов через Pulverize.",
        counters: &["drow_ranger", "sniper", "puck", "tinker"],
        weak_to: &["life_stealer", "ursa", "nyx_assassin"],
    },
    HeroProfile {
        id: "npc_dota_hero_marci",
        name: "Marci",
        short_code: "MC",
        attr: HeroAttr::Universal,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Бросок · Бафф урона кору",
        starter_tip: "Прыгай в спину под Sidekick и выкидывай врага прямо под фокус своей команды.",
        counters: &["sniper", "drow_ranger", "invoker", "zuus"],
        weak_to: &["bane", "axe", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_dark_willow",
        name: "Dark Willow",
        short_code: "DW",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Террор · Неуязвимость в тени",
        starter_tip: "Комбинируй Bramble Maze + Cursed Crown и срывай фокусировку ультой Terrorize.",
        counters: &["ursa", "sven", "legion_commander", "troll_warlord"],
        weak_to: &["nyx_assassin", "juggernaut", "zuus"],
    },
    HeroProfile {
        id: "npc_dota_hero_snapfire",
        name: "Snapfire",
        short_code: "SF",
        attr: HeroAttr::Universal,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Дальняя артиллерия · Сейв печенькой",
        starter_tip: "Вытаскивай союзников через Firesnap Cookie и заливай рошпит ультой издалека.",
        counters: &["phantom_assassin", "hoodwink", "enigma", "phoenix"],
        weak_to: &["storm_spirit", "antimage", "nyx_assassin"],
    },
    HeroProfile {
        id: "npc_dota_hero_grimstroke",
        name: "Grimstroke",
        short_code: "GS",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Связка Soulbind · Сайленс фантомом",
        starter_tip: "Связывай двух коров ультой перед прилётом точечных станов и прожатий своей команды.",
        counters: &["pangolier", "weaver", "storm_spirit", "ember_spirit"],
        weak_to: &["oracle", "abaddon", "life_stealer"],
    },
    HeroProfile {
        id: "npc_dota_hero_phoenix",
        name: "Phoenix",
        short_code: "PX",
        attr: HeroAttr::Strength,
        roles: &[Role::Support4, Role::Support5],
        style_tag: "Сверхновая · Процентный урон",
        starter_tip: "Срезай скорость атаки Fire Spirits по вражескому керри перед постановкой яйца.",
        counters: &["enigma", "tiny", "sven", "legion_commander"],
        weak_to: &["ursa", "snapfire", "juggernaut"],
    },
    HeroProfile {
        id: "npc_dota_hero_weaver",
        name: "Weaver",
        short_code: "WV",
        attr: HeroAttr::Agility,
        roles: &[Role::Support4],
        style_tag: "Жуки · Быстрый вижн · Сейв с ультой",
        starter_tip: "Ставь глубокие варды под Shukuchi и спасай коров Aghanim-ным Time Lapse.",
        counters: &["drow_ranger", "sniper", "ancient_apparition", "crystal_maiden"],
        weak_to: &["puck", "doom_bringer", "grimstroke"],
    },
    HeroProfile {
        id: "npc_dota_hero_abaddon",
        name: "Abaddon",
        short_code: "AB",
        attr: HeroAttr::Universal,
        roles: &[Role::Support5, Role::Offlane],
        style_tag: "Снятие контроля щитом · Хил",
        starter_tip: "Держи Aphotic Shield готовым, чтобы мгновенно снимать вражеские станы и ульты.",
        counters: &["mirana", "bane", "batrider", "lion"],
        weak_to: &["ancient_apparition", "shadow_demon", "slark"],
    },
    HeroProfile {
        id: "npc_dota_hero_ancient_apparition",
        name: "Ancient Apparition",
        short_code: "AA",
        attr: HeroAttr::Intelligence,
        roles: &[Role::Support5],
        style_tag: "Блок лечения · Глобальный ульт",
        starter_tip: "Запускай Ice Blast издалека, полностью выключая отхил вражеских танков и коров.",
        counters: &["huskar", "necrolyte", "morphling", "abaddon"],
        weak_to: &["nyx_assassin", "storm_spirit", "phantom_assassin"],
    },
];

pub fn role_pool_heroes(role: Role) -> Vec<&'static HeroProfile> {
    HERO_POOL
        .iter()
        .filter(|h| h.roles.contains(&role))
        .take(15)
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

/// Overlay-ready draft picks: always guarantees at least 5 recommended heroes for the chosen role,
/// falling back cleanly to proven role Meta picks in Turbo / Bots when enemy picks are hidden.
pub fn recommend_draft_overlay_picks(
    role: Role,
    picked_hero: &str,
    allies: &[String],
    enemies: &[String],
    banned: &[String],
    db: Option<&MetaDatabase>,
    prefs: Option<&HeroPoolPrefs>,
) -> DraftAdvice {
    let mut advice = score_draft_candidates(role, picked_hero, allies, enemies, banned, db, prefs);
    if advice.recommendations.len() >= 5 {
        return advice;
    }

    let unavailable: Vec<String> = allies
        .iter()
        .chain(enemies.iter())
        .chain(banned.iter())
        .map(|s| normalize_hero_key(s))
        .collect();
    let mut chosen: Vec<String> = advice
        .recommendations
        .iter()
        .map(|r| normalize_hero_key(&r.hero.id))
        .collect();

    // Pad first from strict role pool (ignoring strict_favorites filter if favorites < 5), then any remaining meta hero.
    let mut pad_pool: Vec<&super::heroes::CatalogHero> = super::heroes::ALL_HEROES
        .iter()
        .filter(|h| h.roles.contains(&role))
        .collect();
    pad_pool.sort_by(|a, b| {
        let ab = offline_meta_role_bonus(role, a.key)
            + db.and_then(|d| d.find_hero(a.key).map(|m| ((m.high_wr - 50.0) * 3.0).round() as i32)).unwrap_or(0);
        let bb = offline_meta_role_bonus(role, b.key)
            + db.and_then(|d| d.find_hero(b.key).map(|m| ((m.high_wr - 50.0) * 3.0).round() as i32)).unwrap_or(0);
        bb.cmp(&ab)
    });

    for entry in pad_pool.into_iter().chain(super::heroes::ALL_HEROES.iter()) {
        if advice.recommendations.len() >= 5 {
            break;
        }
        if chosen.iter().any(|k| k == entry.key) || unavailable.iter().any(|u| u == entry.key) {
            continue;
        }
        if prefs.map(|p| p.is_ignored(entry.key)).unwrap_or(false) {
            continue;
        }
        chosen.push(entry.key.to_string());
        let prev_pct = advice
            .recommendations
            .last()
            .map(|r| r.fit_pct)
            .unwrap_or(78);
        let raw_score = 52 + offline_meta_role_bonus(role, entry.key);
        let fit_pct = score_to_fit_pct(raw_score, false).min(prev_pct.saturating_sub(2).max(60));
        advice.recommendations.push(DraftRecommendation {
            hero: RecHero {
                id: format!("npc_dota_hero_{}", entry.key),
                name: entry.name.to_string(),
            },
            score: raw_score,
            fit_pct,
            reason: catalog_style_tag(entry).to_string(),
            is_favorite: false,
        });
    }
    advice
}

fn offline_meta_role_bonus(role: Role, key: &str) -> i32 {
    let tier_list: &[&str] = match role {
        Role::Carry => &[
            "life_stealer",
            "juggernaut",
            "medusa",
            "morphling",
            "drow_ranger",
            "slark",
            "templar_assassin",
            "phantom_assassin",
            "luna",
            "faceless_void",
        ],
        Role::Mid => &[
            "storm_spirit",
            "ember_spirit",
            "puck",
            "sand_king",
            "queenofpain",
            "lina",
            "viper",
            "nevermore",
            "leshrac",
            "invoker",
        ],
        Role::Offlane => &[
            "axe",
            "mars",
            "centaur",
            "sand_king",
            "tidehunter",
            "legion_commander",
            "bristleback",
            "underlord",
            "dawnbreaker",
            "primal_beast",
        ],
        Role::Support4 => &[
            "spirit_breaker",
            "earthshaker",
            "hoodwink",
            "rubick",
            "tusk",
            "nyx_assassin",
            "tiny",
            "marci",
            "shadow_shaman",
            "weaver",
        ],
        Role::Support5 => &[
            "lich",
            "witch_doctor",
            "jakiro",
            "oracle",
            "crystal_maiden",
            "lion",
            "warlock",
            "dazzle",
            "disruptor",
            "undying",
        ],
    };
    tier_list
        .iter()
        .position(|&k| k == key)
        .map(|pos| 10 - (pos as i32).min(9))
        .unwrap_or(0)
}

fn score_to_fit_pct(raw_score: i32, is_fav: bool) -> u8 {
    let fav_nudge = if is_fav { 5 } else { 0 };
    let effective = raw_score + fav_nudge;
    let pct = 58 + ((effective - 42) * 39 / 46).clamp(1, 41);
    pct.clamp(58, 99) as u8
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
    let ally_keys: Vec<String> = allies
        .iter()
        .map(|s| normalize_hero_key(s))
        .filter(|k| !k.is_empty())
        .collect();
    let enemy_keys: Vec<String> = enemies
        .iter()
        .map(|s| normalize_hero_key(s))
        .filter(|k| !k.is_empty())
        .collect();
    let unavailable: Vec<String> = ally_keys
        .iter()
        .chain(enemy_keys.iter())
        .cloned()
        .chain(banned.iter().map(|s| normalize_hero_key(s)))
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
        let mut raw_score = if profile.is_some() { 52 } else { 50 };
        if entry.roles.first() == Some(&role) {
            raw_score += 5;
        }
        if enemy_keys.is_empty() {
            raw_score += offline_meta_role_bonus(role, entry.key);
        }

        let mut good_against = Vec::new();
        let mut bad_against = Vec::new();
        let mut synergy_note: Option<String> = None;

        if let Some(prof) = profile {
            for ek in &enemy_keys {
                if prof.counters.contains(&ek.as_str()) {
                    raw_score += 22;
                    good_against.push(pretty_key(ek));
                }
                if prof.weak_to.contains(&ek.as_str()) {
                    raw_score -= 18;
                    bad_against.push(pretty_key(ek));
                }
            }
        } else {
            let bonus = style_counter_bonus(entry.style, entry.key, &enemy_keys);
            raw_score += bonus.0;
            good_against.extend(bonus.1);
        }

        // PTS Booster style ally synergy & draft-balance bonus
        let (syn_pts, syn_lbl) = ally_synergy_and_balance_bonus(entry, &ally_keys, &enemy_keys);
        raw_score += syn_pts;
        if let Some(lbl) = syn_lbl {
            synergy_note = Some(lbl);
        }

        let mut extra_notes = Vec::new();
        if let Some(d) = db {
            if let Some(mh) = d.find_hero(entry.key) {
                let wr_mul = if enemy_keys.is_empty() { 2.1 } else { 1.3 };
                let mut wr_delta = (mh.high_wr - 50.0) * wr_mul;
                if enemy_keys.is_empty() && mh.high_picks > 0 {
                    wr_delta += (mh.high_picks as f32).log10().max(0.0).min(6.0) * 1.1;
                }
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
                raw_score += wr_delta.round() as i32;
            }
        }

        let score = raw_score + if is_fav { 48 } else { 0 };
        let fit_pct = score_to_fit_pct(raw_score, is_fav);

        let base_reason = if !good_against.is_empty() {
            if let Some(ref syn) = synergy_note {
                format!("Силён против {} · {syn}", good_against.join(", "))
            } else {
                format!("Силён против {}", good_against.join(", "))
            }
        } else if let Some(ref syn) = synergy_note {
            syn.clone()
        } else if !bad_against.is_empty() {
            format!("Осторожно: слаб против {}", bad_against.join(", "))
        } else if enemy_keys.is_empty() {
            let tag = profile.map(|p| p.style_tag).unwrap_or_else(|| catalog_style_tag(entry));
            format!("Мета на роль · {tag}")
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
            fit_pct,
            reason,
            is_favorite: is_fav,
        });
    }

    scored.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.fit_pct.cmp(&a.fit_pct)));
    scored.truncate(25);
    let mut prev_pct = 99u8;
    for rec in &mut scored {
        if rec.fit_pct > prev_pct {
            rec.fit_pct = prev_pct;
        }
        prev_pct = rec.fit_pct;
    }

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
                format!("Топ-5 мета-пиков: {}", role.label()),
                "Пики врагов скрыты (турбо / боты) — предложены лучшие мета-герои на роль."
                    .to_string(),
            )
        } else {
            (
                format!("Лучший пик сейчас: {} ({}%)", top.hero.name, top.fit_pct),
                top.reason.clone(),
            )
        }
    } else {
        (
            format!("Стадия драфта · {}", role.label()),
            "Оцени контроль команды, баланс физ/маг урона и линию.".to_string(),
        )
    };

    let ours_win_pct = compute_team_draft_winchance(&ally_keys, &enemy_keys, scored.first(), db);

    DraftAdvice {
        recommendations: scored,
        strategy_headline,
        strategy_detail,
        ours_win_pct,
    }
}

fn ally_synergy_and_balance_bonus(
    cand: &super::heroes::CatalogHero,
    ally_keys: &[String],
    enemy_keys: &[String],
) -> (i32, Option<String>) {
    use super::heroes::BuildStyle;
    if ally_keys.is_empty() && enemy_keys.is_empty() {
        return (0, None);
    }
    let mut pts = 0_i32;
    let mut note: Option<String> = None;

    for ak in ally_keys {
        match (ak.as_str(), cand.key) {
            ("faceless_void", "invoker" | "skywrath_mage" | "snapfire" | "witch_doctor" | "jakiro" | "lich" | "ancient_apparition")
            | ("magnataur", "phantom_assassin" | "juggernaut" | "sven" | "troll_warlord")
            | ("drow_ranger", "vengefulspirit" | "centaur" | "axe" | "mars" | "treant")
            | ("grimstroke", "doom_bringer" | "lion" | "lich" | "luna" | "necrolyte")
            | ("legion_commander", "skywrath_mage" | "invoker" | "ancient_apparition" | "oracle") => {
                pts += 11;
                if note.is_none() {
                    note = Some(format!("Связка с {}", pretty_key(ak)));
                }
            }
            _ => {}
        }
    }

    // Check if enemy lineup has slippery mobility requiring instant lockdown
    let enemy_mobile = enemy_keys.iter().any(|k| {
        matches!(
            k.as_str(),
            "storm_spirit" | "ember_spirit" | "puck" | "antimage" | "weaver" | "slark" | "queenofpain" | "faceless_void"
        )
    });
    if enemy_mobile
        && matches!(
            cand.key,
            "lion" | "shadow_shaman" | "puck" | "axe" | "legion_commander" | "disruptor" | "earthshaker" | "doom_bringer"
        )
    {
        pts += 10;
        if note.is_none() {
            note = Some("Нужный контроль против мобильных врагов".to_string());
        }
    }

    // Role durability balance: if allies lack frontline, nudge durable tanks/initiators
    let ally_has_frontline = ally_keys.iter().any(|ak| {
        super::heroes::find_catalog_hero(ak)
            .map(|h| matches!(h.style, BuildStyle::OfflaneInitiator | BuildStyle::OfflaneAuraTank))
            .unwrap_or(false)
    });
    if !ally_has_frontline
        && !ally_keys.is_empty()
        && matches!(cand.style, BuildStyle::OfflaneInitiator | BuildStyle::OfflaneAuraTank | BuildStyle::MidTempoBottle)
    {
        pts += 5;
    }

    (pts, note)
}

fn compute_team_draft_winchance(
    ally_keys: &[String],
    enemy_keys: &[String],
    top_rec: Option<&DraftRecommendation>,
    db: Option<&MetaDatabase>,
) -> u8 {
    let mut delta = 0.0_f32;
    if let Some(d) = db {
        for ak in ally_keys {
            if let Some(h) = d.find_hero(ak) {
                delta += (h.high_wr - 50.0) * 0.45;
            }
        }
        for ek in enemy_keys {
            if let Some(h) = d.find_hero(ek) {
                delta -= (h.high_wr - 50.0) * 0.45;
            }
        }
    }
    if let Some(top) = top_rec {
        if !enemy_keys.is_empty() {
            delta += (top.fit_pct as f32 - 76.0) * 0.28;
        }
    }
    (50.0 + delta).round().clamp(40.0, 62.0) as u8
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

    #[test]
    fn role_pool_returns_fifteen_heroes_for_every_role() {
        for role in Role::ALL {
            let pool = role_pool_heroes(role);
            assert_eq!(pool.len(), 15, "expected 15 heroes for {:?}", role);
        }
    }

    #[test]
    fn draft_percentages_descend_and_overlay_always_returns_five_for_bots_or_turbo() {
        // Blind pick (Bots / Turbo): 0 enemies -> returns >= 5 strong meta heroes with descending %
        for role in Role::ALL {
            let blind = recommend_draft_overlay_picks(role, "", &[], &[], &[], None, None);
            assert!(
                blind.recommendations.len() >= 5,
                "{role:?} returned < 5 recommendations: {}",
                blind.recommendations.len()
            );
            assert!(
                blind.recommendations[0].fit_pct >= 60 && blind.recommendations[0].fit_pct <= 99
            );
            for win in blind.recommendations.windows(2) {
                assert!(
                    win[0].fit_pct >= win[1].fit_pct,
                    "{role:?} percentages must be descending: {} < {}",
                    win[0].fit_pct,
                    win[1].fit_pct
                );
            }
        }

        // Strict favorites with only 1 hero -> overlay wrapper still pads up to 5 picks
        let mut prefs = HeroPoolPrefs::default();
        prefs.toggle_favorite(Role::Mid, "puck");
        prefs.only_favorites_in_draft = true;
        let padded = recommend_draft_overlay_picks(
            Role::Mid,
            "",
            &[],
            &["npc_dota_hero_huskar".to_string()],
            &[],
            None,
            Some(&prefs),
        );
        assert!(padded.recommendations.len() >= 5);
    }

    #[test]
    fn team_winchance_and_ally_synergy_score_consistently() {
        // Without enemy picks, team winchance stays near neutral/baseline and recommendations >= 5
        let empty = recommend_draft_overlay_picks(Role::Mid, "", &[], &[], &[], None, None);
        assert!((44..=62).contains(&empty.ours_win_pct));

        // Against illusion/heal/squishy cores, counter picks raise score and appear cleanly
        let vs_enemies = recommend_draft_overlay_picks(
            Role::Mid,
            "npc_dota_hero_leshrac",
            &[
                "npc_dota_hero_juggernaut".to_string(),
                "npc_dota_hero_crystal_maiden".to_string(),
            ],
            &[
                "npc_dota_hero_phantom_lancer".to_string(),
                "npc_dota_hero_huskar".to_string(),
                "npc_dota_hero_chen".to_string(),
            ],
            &[],
            None,
            None,
        );
        assert!(vs_enemies.recommendations.len() >= 5);
        assert!(!vs_enemies.strategy_headline.is_empty());
        assert!((35..=70).contains(&vs_enemies.ours_win_pct));
    }
}
