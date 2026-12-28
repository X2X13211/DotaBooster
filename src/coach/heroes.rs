use super::draft::HeroAttr;
use super::Role;
use crate::meta::normalize_hero_key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildStyle {
    CarryCleave,
    CarryIllusion,
    CarryRanged,
    CarryProc,
    MidTempoBottle,
    MidMagicCast,
    MidRightClick,
    OfflaneInitiator,
    OfflaneAuraTank,
    SupportRoam4,
    SupportBackline5,
}

#[derive(Debug, Clone, Copy)]
pub struct CatalogHero {
    pub id: u32,
    pub key: &'static str,
    pub name: &'static str,
    pub short_code: &'static str,
    pub attr: HeroAttr,
    pub is_ranged: bool,
    pub roles: &'static [Role],
    pub style: BuildStyle,
    pub aliases: &'static str,
}

impl CatalogHero {
    pub fn primary_role(self) -> Role {
        self.roles.first().copied().unwrap_or(Role::Carry)
    }

    pub fn opendota_roles(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.roles.contains(&Role::Carry) {
            out.push("Carry".to_string());
        }
        if self.roles.contains(&Role::Support4) || self.roles.contains(&Role::Support5) {
            out.push("Support".to_string());
        }
        match self.style {
            BuildStyle::OfflaneInitiator => {
                out.push("Initiator".to_string());
                out.push("Durable".to_string());
            }
            BuildStyle::OfflaneAuraTank => {
                out.push("Durable".to_string());
            }
            BuildStyle::MidMagicCast | BuildStyle::MidTempoBottle => {
                out.push("Nuker".to_string());
            }
            _ => {}
        }
        if out.is_empty() {
            out.push("Carry".to_string());
        }
        out
    }
}

macro_rules! hero {
    ($id:expr, $key:expr, $name:expr, $code:expr, $attr:ident, $ranged:expr, [$($role:ident),+], $style:ident, $aliases:expr) => {
        CatalogHero {
            id: $id,
            key: $key,
            name: $name,
            short_code: $code,
            attr: HeroAttr::$attr,
            is_ranged: $ranged,
            roles: &[$(Role::$role),+],
            style: BuildStyle::$style,
            aliases: $aliases,
        }
    };
}

/// Complete catalog of all 128 Dota 2 heroes (including Kez, Ring Master, Bex, Largo).
pub const ALL_HEROES: &[CatalogHero] = &[
    hero!(1, "antimage", "Anti-Mage", "AM", Agility, false, [Carry], CarryCleave, "am антимаг"),
    hero!(2, "axe", "Axe", "AX", Strength, false, [Offlane], OfflaneInitiator, "акс"),
    hero!(3, "bane", "Bane", "BN", Universal, true, [Support5, Support4], SupportBackline5, "бейн"),
    hero!(4, "bloodseeker", "Bloodseeker", "BS", Agility, false, [Carry, Mid, Offlane], CarryProc, "bs сикер бладсикер"),
    hero!(5, "crystal_maiden", "Crystal Maiden", "CM", Intelligence, true, [Support5, Support4], SupportBackline5, "cm цм"),
    hero!(6, "drow_ranger", "Drow Ranger", "DR", Agility, true, [Carry], CarryRanged, "drow др тракса"),
    hero!(7, "earthshaker", "Earthshaker", "ES", Strength, false, [Support4, Offlane, Mid], OfflaneInitiator, "es esh шейкер"),
    hero!(8, "juggernaut", "Juggernaut", "JG", Agility, false, [Carry], CarryCleave, "jugg джага джаггер"),
    hero!(9, "mirana", "Mirana", "MN", Agility, true, [Support4, Mid, Carry], SupportRoam4, "потма мирана"),
    hero!(10, "morphling", "Morphling", "MP", Agility, true, [Carry, Mid], CarryRanged, "morph морф"),
    hero!(11, "nevermore", "Shadow Fiend", "SF", Agility, true, [Mid, Carry], MidRightClick, "sf сф невермор"),
    hero!(12, "phantom_lancer", "Phantom Lancer", "PL", Agility, false, [Carry], CarryIllusion, "pl пл лансер"),
    hero!(13, "puck", "Puck", "PK", Intelligence, true, [Mid], MidTempoBottle, "пак"),
    hero!(14, "pudge", "Pudge", "PD", Strength, false, [Offlane, Support4, Mid, Carry], OfflaneAuraTank, "пудж"),
    hero!(15, "razor", "Razor", "RZ", Agility, true, [Offlane, Mid, Carry], CarryProc, "разор"),
    hero!(16, "sand_king", "Sand King", "SK", Universal, false, [Offlane, Mid, Support4], OfflaneInitiator, "sk ск сэнд кинг"),
    hero!(17, "storm_spirit", "Storm Spirit", "SS", Intelligence, true, [Mid], MidTempoBottle, "storm шторм"),
    hero!(18, "sven", "Sven", "SV", Strength, false, [Carry, Support5], CarryCleave, "свен"),
    hero!(19, "tiny", "Tiny", "TN", Strength, false, [Mid, Support4, Carry], MidTempoBottle, "тини"),
    hero!(20, "vengefulspirit", "Vengeful Spirit", "VS", Agility, true, [Support5, Support4, Offlane], SupportBackline5, "vs венга"),
    hero!(21, "windrunner", "Windranger", "WR", Universal, true, [Carry, Mid, Support4, Offlane], CarryRanged, "wr вр виндра"),
    hero!(22, "zuus", "Zeus", "ZS", Intelligence, true, [Mid, Support4], MidMagicCast, "zeus зевс"),
    hero!(23, "kunkka", "Kunkka", "KK", Strength, false, [Mid, Offlane, Support4], OfflaneAuraTank, "кунка"),
    hero!(25, "lina", "Lina", "LN", Intelligence, true, [Mid, Carry, Support4], MidMagicCast, "лина"),
    hero!(26, "lion", "Lion", "LI", Intelligence, true, [Support5, Support4], SupportBackline5, "лион"),
    hero!(27, "shadow_shaman", "Shadow Shaman", "SH", Intelligence, true, [Support5, Support4], SupportBackline5, "ss раста шаман"),
    hero!(28, "slardar", "Slardar", "SL", Strength, false, [Offlane, Carry], OfflaneInitiator, "селедка слардар"),
    hero!(29, "tidehunter", "Tidehunter", "TH", Strength, false, [Offlane], OfflaneAuraTank, "th тайд"),
    hero!(30, "witch_doctor", "Witch Doctor", "WD", Intelligence, true, [Support5, Support4], SupportBackline5, "wd вд"),
    hero!(31, "lich", "Lich", "LC", Intelligence, true, [Support5, Support4], SupportBackline5, "лич"),
    hero!(32, "riki", "Riki", "RK", Agility, false, [Carry, Support4], CarryProc, "рики"),
    hero!(33, "enigma", "Enigma", "EN", Universal, true, [Offlane, Support4], OfflaneAuraTank, "энигма"),
    hero!(34, "tinker", "Tinker", "TK", Intelligence, true, [Mid, Support4, Support5], MidMagicCast, "тинкер"),
    hero!(35, "sniper", "Sniper", "SN", Agility, true, [Mid, Carry], CarryRanged, "снайпер"),
    hero!(36, "necrolyte", "Necrophos", "NC", Intelligence, true, [Mid, Offlane], OfflaneAuraTank, "necro некр некрофос"),
    hero!(37, "warlock", "Warlock", "WL", Intelligence, true, [Support5], SupportBackline5, "варлок"),
    hero!(38, "beastmaster", "Beastmaster", "BM", Universal, false, [Offlane, Mid], OfflaneAuraTank, "bm бистмастер"),
    hero!(39, "queenofpain", "Queen of Pain", "QP", Intelligence, true, [Mid], MidTempoBottle, "qop квопа"),
    hero!(40, "venomancer", "Venomancer", "VN", Universal, true, [Support4, Support5, Offlane], SupportRoam4, "veno веник"),
    hero!(41, "faceless_void", "Faceless Void", "FV", Agility, false, [Carry], CarryProc, "fv войд"),
    hero!(42, "skeleton_king", "Wraith King", "WK", Strength, false, [Carry, Offlane], CarryCleave, "wk вк леорик"),
    hero!(43, "death_prophet", "Death Prophet", "DP", Universal, true, [Offlane, Mid], OfflaneAuraTank, "dp банша дп"),
    hero!(44, "phantom_assassin", "Phantom Assassin", "PA", Agility, false, [Carry], CarryCleave, "pa фантомка па"),
    hero!(45, "pugna", "Pugna", "PG", Intelligence, true, [Support4, Support5, Mid], SupportBackline5, "пугна"),
    hero!(46, "templar_assassin", "Templar Assassin", "TA", Agility, true, [Carry, Mid], CarryRanged, "ta темпларка"),
    hero!(47, "viper", "Viper", "VP", Agility, true, [Mid, Offlane], MidRightClick, "вайпер"),
    hero!(48, "luna", "Luna", "LU", Agility, true, [Carry], CarryRanged, "луна"),
    hero!(49, "dragon_knight", "Dragon Knight", "DK", Strength, false, [Carry, Offlane, Mid], CarryProc, "dk дк"),
    hero!(50, "dazzle", "Dazzle", "DZ", Universal, true, [Support5, Mid, Support4], SupportBackline5, "дазл даззл"),
    hero!(51, "rattletrap", "Clockwerk", "CW", Strength, false, [Support5, Support4], SupportRoam4, "clock клокверк"),
    hero!(52, "leshrac", "Leshrac", "LS", Intelligence, true, [Mid, Offlane], MidMagicCast, "лешрак"),
    hero!(53, "furion", "Nature's Prophet", "NP", Universal, true, [Carry, Support4, Support5, Offlane, Mid], CarryRanged, "np furion фура"),
    hero!(54, "life_stealer", "Lifestealer", "LS", Strength, false, [Carry], CarryProc, "naix гуля наикс"),
    hero!(55, "dark_seer", "Dark Seer", "DS", Intelligence, false, [Offlane], OfflaneAuraTank, "ds дс дарксир"),
    hero!(56, "clinkz", "Clinkz", "CL", Agility, true, [Carry, Mid], CarryRanged, "боник клинкз"),
    hero!(57, "omniknight", "Omniknight", "OM", Strength, false, [Offlane, Support5], OfflaneAuraTank, "омник омнинайт"),
    hero!(58, "enchantress", "Enchantress", "EC", Intelligence, true, [Support5, Support4], SupportBackline5, "коза энча"),
    hero!(59, "huskar", "Huskar", "HK", Strength, true, [Mid, Offlane, Carry], MidRightClick, "хускар"),
    hero!(60, "night_stalker", "Night Stalker", "NS", Strength, false, [Offlane], OfflaneInitiator, "ns баланар сталкер"),
    hero!(61, "broodmother", "Broodmother", "BR", Agility, false, [Offlane, Mid, Carry], MidRightClick, "бруда паук"),
    hero!(62, "bounty_hunter", "Bounty Hunter", "BH", Agility, false, [Support4, Offlane], SupportRoam4, "bh бх баунти"),
    hero!(63, "weaver", "Weaver", "WV", Agility, true, [Carry, Support4], CarryRanged, "вивер жук"),
    hero!(64, "jakiro", "Jakiro", "JK", Intelligence, true, [Support5, Support4], SupportBackline5, "джакиро"),
    hero!(65, "batrider", "Batrider", "BT", Universal, true, [Mid, Support4, Offlane], MidTempoBottle, "бэт бетрайдер"),
    hero!(66, "chen", "Chen", "CH", Intelligence, true, [Support5, Support4], SupportBackline5, "чен"),
    hero!(67, "spectre", "Spectre", "SP", Agility, false, [Carry], CarryProc, "спектра"),
    hero!(68, "ancient_apparition", "Ancient Apparition", "AA", Intelligence, true, [Support5, Support4], SupportBackline5, "aa аа аппарат"),
    hero!(69, "doom_bringer", "Doom", "DM", Strength, false, [Offlane], OfflaneAuraTank, "дум"),
    hero!(70, "ursa", "Ursa", "UR", Agility, false, [Carry], CarryCleave, "урса"),
    hero!(71, "spirit_breaker", "Spirit Breaker", "SB", Strength, false, [Support4, Offlane], SupportRoam4, "sb бара спирит брейкер"),
    hero!(72, "gyrocopter", "Gyrocopter", "GY", Agility, true, [Carry, Support4, Support5], CarryRanged, "гиро гирокоптер"),
    hero!(73, "alchemist", "Alchemist", "AL", Strength, false, [Carry, Offlane], CarryCleave, "алхимик"),
    hero!(74, "invoker", "Invoker", "IN", Intelligence, true, [Mid, Support4], MidMagicCast, "инвокер"),
    hero!(75, "silencer", "Silencer", "SI", Intelligence, true, [Support5, Support4, Mid], SupportBackline5, "сало сайленсер"),
    hero!(76, "obsidian_destroyer", "Outworld Devourer", "OD", Intelligence, true, [Mid], MidRightClick, "od од дестроер"),
    hero!(77, "lycan", "Lycan", "LY", Strength, false, [Offlane, Carry], OfflaneAuraTank, "ликан"),
    hero!(78, "brewmaster", "Brewmaster", "BW", Universal, false, [Offlane], OfflaneAuraTank, "панда брюмастер"),
    hero!(79, "shadow_demon", "Shadow Demon", "SD", Intelligence, true, [Support5, Support4], SupportBackline5, "sd сд шадоу демон"),
    hero!(80, "lone_druid", "Lone Druid", "LD", Agility, true, [Carry, Mid, Offlane], MidRightClick, "ld лд мишка"),
    hero!(81, "chaos_knight", "Chaos Knight", "CK", Strength, false, [Carry, Offlane], CarryIllusion, "ck цк хаос"),
    hero!(82, "meepo", "Meepo", "ME", Universal, false, [Mid, Carry], CarryIllusion, "мипо"),
    hero!(83, "treant", "Treant Protector", "TP", Strength, false, [Support5, Support4], SupportBackline5, "трент дерево"),
    hero!(84, "ogre_magi", "Ogre Magi", "OG", Strength, false, [Support5, Support4, Offlane], SupportBackline5, "огр"),
    hero!(85, "undying", "Undying", "UN", Strength, false, [Support5, Offlane], SupportBackline5, "зомби андаинг"),
    hero!(86, "rubick", "Rubick", "RB", Intelligence, true, [Support4, Mid], SupportRoam4, "рубик"),
    hero!(87, "disruptor", "Disruptor", "DI", Intelligence, true, [Support5, Support4], SupportBackline5, "дизраптор"),
    hero!(88, "nyx_assassin", "Nyx Assassin", "NX", Universal, false, [Support4, Mid], SupportRoam4, "никс"),
    hero!(89, "naga_siren", "Naga Siren", "NG", Agility, false, [Carry, Support5, Support4], CarryIllusion, "нага"),
    hero!(90, "keeper_of_the_light", "Keeper of the Light", "KL", Intelligence, true, [Mid, Support4, Support5], MidMagicCast, "kotl котл"),
    hero!(91, "wisp", "Io", "IO", Universal, true, [Support5, Support4], SupportBackline5, "io wisp висп ио"),
    hero!(92, "visage", "Visage", "VS", Universal, true, [Offlane, Mid], OfflaneAuraTank, "визаж"),
    hero!(93, "slark", "Slark", "SL", Agility, false, [Carry, Support4], CarryProc, "сларк"),
    hero!(94, "medusa", "Medusa", "MD", Agility, true, [Carry], CarryIllusion, "дуза медуза"),
    hero!(95, "troll_warlord", "Troll Warlord", "TW", Agility, false, [Carry], CarryCleave, "тролль"),
    hero!(96, "centaur", "Centaur Warrunner", "CN", Strength, false, [Offlane], OfflaneInitiator, "кентавр"),
    hero!(97, "magnataur", "Magnus", "MG", Universal, false, [Offlane, Mid, Carry], OfflaneInitiator, "магнус"),
    hero!(98, "shredder", "Timbersaw", "TB", Strength, false, [Offlane, Mid], OfflaneAuraTank, "тимбер"),
    hero!(99, "bristleback", "Bristleback", "BB", Strength, false, [Offlane, Carry], OfflaneAuraTank, "bb бб брист"),
    hero!(100, "tusk", "Tusk", "TS", Strength, false, [Support4, Support5, Mid], SupportRoam4, "туск тускар"),
    hero!(101, "skywrath_mage", "Skywrath Mage", "SW", Intelligence, true, [Support4, Mid], MidMagicCast, "скай скаймаг"),
    hero!(102, "abaddon", "Abaddon", "AB", Universal, false, [Support5, Offlane, Carry], OfflaneAuraTank, "аббадон"),
    hero!(103, "elder_titan", "Elder Titan", "ET", Strength, false, [Support5, Support4, Offlane], SupportBackline5, "et титан"),
    hero!(104, "legion_commander", "Legion Commander", "LC", Strength, false, [Offlane], OfflaneInitiator, "lc лк лега"),
    hero!(105, "techies", "Techies", "TC", Universal, true, [Support4, Support5, Mid], SupportRoam4, "течис минер"),
    hero!(106, "ember_spirit", "Ember Spirit", "EM", Agility, false, [Mid], MidTempoBottle, "ember эмбер"),
    hero!(107, "earth_spirit", "Earth Spirit", "EP", Strength, false, [Support4, Mid, Offlane], SupportRoam4, "земеля ерс спирит"),
    hero!(108, "abyssal_underlord", "Underlord", "UL", Strength, false, [Offlane], OfflaneAuraTank, "питлорд андерлорд"),
    hero!(109, "terrorblade", "Terrorblade", "TB", Agility, false, [Carry, Offlane], CarryIllusion, "tb тб террор"),
    hero!(110, "phoenix", "Phoenix", "PX", Strength, true, [Support5, Support4, Offlane], SupportBackline5, "феникс"),
    hero!(111, "oracle", "Oracle", "OR", Intelligence, true, [Support5], SupportBackline5, "оракл"),
    hero!(112, "winter_wyvern", "Winter Wyvern", "WW", Intelligence, true, [Support5, Support4, Mid], SupportBackline5, "ww виверна"),
    hero!(113, "arc_warden", "Arc Warden", "AW", Universal, true, [Mid, Carry], MidRightClick, "aw арк варден"),
    hero!(114, "monkey_king", "Monkey King", "MK", Agility, false, [Carry, Mid, Support4], CarryProc, "mk мк манки"),
    hero!(119, "dark_willow", "Dark Willow", "DW", Intelligence, true, [Support4, Support5], SupportBackline5, "dw виллоу фея"),
    hero!(120, "pangolier", "Pangolier", "PN", Universal, false, [Mid, Offlane], MidTempoBottle, "панго пангольер"),
    hero!(121, "grimstroke", "Grimstroke", "GS", Intelligence, true, [Support4, Support5], SupportBackline5, "грим"),
    hero!(123, "hoodwink", "Hoodwink", "HW", Agility, true, [Support4, Support5], SupportRoam4, "белка худвинк"),
    hero!(126, "void_spirit", "Void Spirit", "VS", Universal, false, [Mid], MidTempoBottle, "войд спирит иней"),
    hero!(128, "snapfire", "Snapfire", "SF", Universal, true, [Support4, Support5, Mid], SupportBackline5, "бабка снэпфайр"),
    hero!(129, "mars", "Mars", "MR", Strength, false, [Offlane, Mid], OfflaneInitiator, "марс"),
    hero!(131, "ringmaster", "Ring Master", "RM", Intelligence, true, [Support4, Support5], SupportBackline5, "рингмастер"),
    hero!(135, "dawnbreaker", "Dawnbreaker", "DB", Strength, false, [Offlane, Carry, Support5], OfflaneAuraTank, "db валора даунбрейкер"),
    hero!(136, "marci", "Marci", "MC", Universal, false, [Carry, Support4, Support5], CarryProc, "марси"),
    hero!(137, "primal_beast", "Primal Beast", "PB", Strength, false, [Offlane, Mid], OfflaneInitiator, "pb праймал бист"),
    hero!(138, "muerta", "Muerta", "MU", Intelligence, true, [Carry, Support4], CarryRanged, "муэрта"),
    hero!(145, "kez", "Kez", "KZ", Agility, false, [Carry, Mid], CarryCleave, "кез"),
    hero!(150, "bex", "Bex", "BX", Intelligence, true, [Support5, Support4, Mid], SupportBackline5, "бекс бекс и богг bex & bogg"),
    hero!(155, "largo", "Largo", "LG", Strength, false, [Support5, Support4, Offlane], SupportBackline5, "ларго"),
];

pub fn find_catalog_hero(raw: &str) -> Option<&'static CatalogHero> {
    let key = normalize_hero_key(raw);
    ALL_HEROES.iter().find(|h| h.key == key)
}

pub fn find_catalog_hero_by_id(id: u32) -> Option<&'static CatalogHero> {
    ALL_HEROES.iter().find(|h| h.id == id)
}

pub fn primary_role_for_hero(raw: &str) -> Role {
    find_catalog_hero(raw)
        .map(|h| h.primary_role())
        .unwrap_or(Role::Carry)
}

pub fn is_ranged_hero(raw: &str) -> bool {
    find_catalog_hero(raw).map(|h| h.is_ranged).unwrap_or(false)
}

pub fn hero_matches_search(key: &str, name: &str, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    if name.to_ascii_lowercase().contains(&q) || key.to_ascii_lowercase().contains(&q) {
        return true;
    }
    if let Some(entry) = find_catalog_hero(key) {
        return entry.aliases.to_ascii_lowercase().contains(&q)
            || entry.short_code.to_ascii_lowercase() == q;
    }
    false
}
