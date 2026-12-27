use super::heroes::{find_catalog_hero, find_catalog_hero_by_id, is_ranged_hero, BuildStyle, CatalogHero};
use super::Role;
use crate::gsi::types::{format_hero_name, NormalizedGameState};
use crate::meta::{is_meaningful_build_item, normalize_hero_key, MetaDatabase};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct RoleBuildStages {
    pub start_items: Vec<String>,
    pub early_items: Vec<String>,
    pub mid_items: Vec<String>,
    pub late_items: Vec<String>,
    pub from_opendota: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StageKind {
    Start,
    Early,
    Mid,
    Late,
}

#[derive(Debug, Clone)]
pub struct RecommendedItem {
    pub key: String,
    pub name: String,
    pub cost: i32,
    pub owned: bool,
    pub reason: String,
    pub priority: i32,
    pub is_counter_pick: bool,
}

#[derive(Debug, Clone)]
pub struct EnemyThreatCard {
    pub title: String,
    pub tag: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchBuildStage {
    Start,
    Early,
    Mid,
    Late,
}

impl MatchBuildStage {
    pub fn from_clock_and_hero(
        clock_sec: i32,
        hero_level: i32,
        has_boots: bool,
        owns_major_core: bool,
    ) -> Self {
        if clock_sec >= 1620 || hero_level >= 18 {
            Self::Late
        } else if clock_sec >= 720 || hero_level >= 11 || (has_boots && owns_major_core) {
            Self::Mid
        } else if clock_sec >= 90 || hero_level >= 3 || has_boots {
            Self::Early
        } else {
            Self::Start
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            Self::Start => "Старт (0–3 мин)",
            Self::Early => "Ранняя игра (3–13 мин)",
            Self::Mid => "Мидгейм (13–28 мин)",
            Self::Late => "Лейт (28+ мин)",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Start => "СТАРТ",
            Self::Early => "РАННЯЯ",
            Self::Mid => "МИД",
            Self::Late => "ЛЕЙТ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LiveBuildPlan {
    pub stage: MatchBuildStage,
    pub source_label: String,
    pub next_item: Option<RecommendedItem>,
    pub core_path: Vec<RecommendedItem>,
    pub situational: Vec<RecommendedItem>,
    pub matchup_notes: Vec<String>,
    pub board_threats: Vec<EnemyThreatCard>,
}

pub fn analyze_live_build(
    state: &NormalizedGameState,
    role: Role,
    allies: &[String],
    enemies: &[String],
    db: &MetaDatabase,
) -> LiveBuildPlan {
    let clock = state.map.clock_time;
    let hero_key = normalize_hero_key(&state.hero.name);
    let hero_id = if state.hero.id > 0 {
        state.hero.id
    } else {
        db.find_hero(&hero_key).map(|h| h.id).unwrap_or(0)
    };

    let mut owned_keys: Vec<String> = state
        .main_items
        .iter()
        .chain(state.backpack_items.iter())
        .map(|(_, it)| it.name.strip_prefix("item_").unwrap_or(&it.name).to_string())
        .collect();
    if state.hero.aghanim_shard {
        owned_keys.push("aghanims_shard".to_string());
    }
    if state.hero.aghanim_scepter {
        owned_keys.push("ultimate_scepter".to_string());
    }

    let has_boots = owned_keys.iter().any(|k| is_upgraded_boots(k));
    let owns_major_core = owned_keys
        .iter()
        .any(|k| !is_upgraded_boots(k) && db.item_cost(k) >= 2200);
    let stage = MatchBuildStage::from_clock_and_hero(
        clock,
        state.hero.level,
        has_boots,
        owns_major_core,
    );

    let enemy_keys: Vec<String> = enemies.iter().map(|s| normalize_hero_key(s)).collect();
    let ally_keys: Vec<String> = allies.iter().map(|s| normalize_hero_key(s)).collect();
    let hero_ranged = is_ranged_hero(&hero_key);

    // 1. Unified Hero + Position build pipeline (OpenDota popularity filtered & anchored to hero+role)
    let resolved = resolve_role_build_stages(&hero_key, hero_id, role, db);
    let source_label = if resolved.from_opendota {
        format!("{} · {} · OpenDota", stage.label_ru(), role.label())
    } else {
        format!("{} · роль «{}»", stage.label_ru(), role.label())
    };
    let base_start = resolved.start_items;
    let base_early = resolved.early_items;
    let base_mid = resolved.mid_items;
    let base_late = resolved.late_items;

    // 2. Analyze 5 enemy + 4 ally matchups
    let tactical = evaluate_5v5_tactics(role, &hero_key, hero_ranged, &ally_keys, &enemy_keys);

    // 3. Build stage-adapted Core Path so recommendations change across Start / Early / Mid / Late
    let mut core_candidates: Vec<(String, i32, String, bool)> = Vec::new();

    match stage {
        MatchBuildStage::Start => {
            for (idx, k) in base_start
                .iter()
                .filter(|k| {
                    !matches!(
                        k.as_str(),
                        "branches" | "clarity" | "faerie_fire" | "enchanted_mango"
                    )
                })
                .take(2)
                .enumerate()
            {
                push_unique(
                    &mut core_candidates,
                    k,
                    92 - idx as i32 * 4,
                    "Стартовый закуп на линию",
                    false,
                );
            }
            for (idx, k) in base_early.iter().take(2).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    88 - idx as i32 * 4,
                    "Первые слоты на линии",
                    false,
                );
            }
            if let Some(first_mid) = base_mid.first() {
                push_unique(
                    &mut core_candidates,
                    first_mid,
                    72,
                    "Первый ключевой предмет",
                    false,
                );
            }
        }
        MatchBuildStage::Early => {
            for (idx, k) in base_early.iter().take(3).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    96 - idx as i32 * 4,
                    "Основа на ранней стадии",
                    false,
                );
            }
            for (idx, k) in base_mid.iter().take(3).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    80 - idx as i32 * 5,
                    "Выход в мидгейм",
                    false,
                );
            }
        }
        MatchBuildStage::Mid => {
            if !has_boots {
                if let Some(boots) = base_early.iter().find(|k| is_upgraded_boots(k)) {
                    push_unique(
                        &mut core_candidates,
                        boots,
                        88,
                        "Заверши ботинок",
                        false,
                    );
                }
            }
            for (idx, k) in base_mid.iter().take(4).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    95 - idx as i32 * 5,
                    "Основа мидгейма",
                    false,
                );
            }
            for (idx, k) in base_late.iter().take(2).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    68 - idx as i32 * 4,
                    "Усиление ближе к лейту",
                    false,
                );
            }
        }
        MatchBuildStage::Late => {
            for (idx, k) in base_mid
                .iter()
                .filter(|k| db.item_cost(k) >= 2200 || k.as_str() == "blink")
                .take(2)
                .enumerate()
            {
                push_unique(
                    &mut core_candidates,
                    k,
                    84 - idx as i32 * 4,
                    "Незаменимый слот",
                    false,
                );
            }
            for (idx, k) in base_late.iter().take(5).enumerate() {
                push_unique(
                    &mut core_candidates,
                    k,
                    98 - idx as i32 * 4,
                    "Финальный слот для лейта",
                    false,
                );
            }
        }
    }

    // Apply 5v5 enemy & ally adjustments (outside Start consumables phase unless core/counter needed)
    let mut situational_raw: Vec<(String, i32, String, bool)> = Vec::new();
    for adj in &tactical.item_boosts {
        if adj.promote_to_core && stage != MatchBuildStage::Start {
            boost_or_insert(&mut core_candidates, &adj.item_key, adj.bonus, &adj.reason);
        } else {
            push_unique(
                &mut situational_raw,
                &adj.item_key,
                80 + adj.bonus,
                &adj.reason,
                true,
            );
        }
    }

    let mut core_path: Vec<RecommendedItem> = core_candidates
        .into_iter()
        .filter(|(k, _, _, _)| !(has_boots && is_upgraded_boots(k) && !is_owned_equivalent(k, &owned_keys)))
        .map(|(k, prio, reason, is_counter)| to_rec_item(k, prio, reason, is_counter, &owned_keys, db))
        .collect();

    // Sort active unowned stage items first, keeping owned items cleanly marked below
    core_path.sort_by(|a, b| match (a.owned, b.owned) {
        (false, true) => std::cmp::Ordering::Less,
        (true, false) => std::cmp::Ordering::Greater,
        _ => b.priority.cmp(&a.priority),
    });
    core_path.truncate(6);

    let mut situational: Vec<RecommendedItem> = situational_raw
        .into_iter()
        .filter(|(k, _, _, _)| !core_path.iter().any(|c| c.key == *k))
        .map(|(k, prio, reason, is_counter)| to_rec_item(k, prio, reason, is_counter, &owned_keys, db))
        .collect();
    situational.sort_by(|a, b| b.priority.cmp(&a.priority));
    situational.truncate(4);

    // #1 Next Item = highest-priority unowned item from core or top situational counter
    let next_item = core_path
        .iter()
        .chain(situational.iter())
        .filter(|it| {
            !it.owned
                && match stage {
                    MatchBuildStage::Start => it.cost >= 100 || it.cost == 0,
                    MatchBuildStage::Early => it.cost >= 450 || it.cost == 0,
                    _ => it.cost >= 1300,
                }
        })
        .max_by_key(|it| it.priority)
        .cloned();

    let board_threats = build_board_threat_cards(&enemy_keys);

    LiveBuildPlan {
        stage,
        source_label,
        next_item,
        core_path,
        situational,
        matchup_notes: tactical.notes,
        board_threats,
    }
}

fn build_board_threat_cards(enemies: &[String]) -> Vec<EnemyThreatCard> {
    let mut out = Vec::new();
    for ek in enemies {
        let (title, tag) = match ek.as_str() {
            "necrolyte" => ("Коса Некра", "Бёрст"),
            "lion" => ("Хекс и палец Лиона", "Контроль"),
            "dazzle" => ("Грейв Даззла", "Сейв"),
            "oracle" => ("Ульта Оракла", "Сейв"),
            "phantom_assassin" => ("Крит и миссы PA", "Уклонение"),
            "phantom_lancer" => ("Иллюзии PL", "Спам"),
            "bristleback" => ("Пассивка Бристла", "Нужен Break"),
            "legion_commander" => ("Дуэль LC", "Фокус"),
            "doom_bringer" => ("Ульт Дума", "Сайленс"),
            "pudge" => ("Хук и Дисмембер", "Сквозь BKB"),
            "axe" => ("Агр Акса", "Сквозь BKB"),
            "storm_spirit" => ("Влёт Шторма", "Мобильность"),
            "zuus" => ("Глобал урон Зевса", "Магия"),
            "skywrath_mage" => ("Прокаст Скаймага", "Маг-бёрст"),
            "slark" => ("Прыжок и ульт Сларка", "Эскейп"),
            "huskar" => ("Хил и агрессия Хускара", "Реген"),
            "viper" => ("Яд и Break Вайпера", "Пассивки"),
            "juggernaut" => ("Omnislash Джаггера", "Физ-бёрст"),
            "ursa" => ("Бёрст Урсы", "Физ-урон"),
            "antimage" => ("Сжигание маны AM", "Сплит"),
            _ => continue,
        };
        out.push(EnemyThreatCard {
            title: title.to_string(),
            tag: tag.to_string(),
        });
        if out.len() >= 4 {
            break;
        }
    }
    out
}

struct ItemAdjustment {
    item_key: String,
    bonus: i32,
    reason: String,
    promote_to_core: bool,
}

struct TacticalSummary {
    item_boosts: Vec<ItemAdjustment>,
    notes: Vec<String>,
}

fn evaluate_5v5_tactics(
    role: Role,
    _my_hero: &str,
    hero_is_ranged: bool,
    allies: &[String],
    enemies: &[String],
) -> TacticalSummary {
    let mut boosts = Vec::new();
    let mut notes = Vec::new();

    if enemies.is_empty() && allies.is_empty() {
        notes.push("Укажи врагов и союзников во вкладке «Драфт» для анализа контр-предметов.".to_string());
        return TacticalSummary {
            item_boosts: boosts,
            notes,
        };
    }

    let magic_enemies = filter_matching(enemies, &[
        "zuus", "skywrath_mage", "lina", "leshrac", "lion", "shadow_shaman", "puck",
        "storm_spirit", "invoker", "earthshaker", "disruptor", "bane", "jakiro",
        "queenofpain", "tinker", "crystal_maiden", "rubick", "sand_king", "nyx_assassin",
        "venomancer", "death_prophet", "pugna",
    ]);
    let target_ult_enemies = filter_matching(enemies, &[
        "doom_bringer", "legion_commander", "batrider", "bane", "necrolyte", "pudge",
        "bloodseeker", "lich", "spirit_breaker", "beastmaster",
    ]);
    let evasion_enemies = filter_matching(enemies, &[
        "phantom_assassin", "windrunner", "brewmaster", "arc_warden", "riki",
    ]);
    let heal_enemies = filter_matching(enemies, &[
        "necrolyte", "huskar", "alchemist", "morphling", "life_stealer", "bristleback",
        "oracle", "dazzle", "abaddon", "wisp", "pudge", "shredder",
    ]);
    let passive_enemies = filter_matching(enemies, &[
        "bristleback", "phantom_assassin", "huskar", "spectre", "shredder", "tidehunter",
        "abaddon", "dragon_knight", "enchantress",
    ]);
    let illusion_enemies = filter_matching(enemies, &[
        "phantom_lancer", "naga_siren", "chaos_knight", "terrorblade", "meepo",
        "broodmother", "lycan", "chen", "furion",
    ]);
    let elusive_enemies = filter_matching(enemies, &[
        "storm_spirit", "ember_spirit", "puck", "weaver", "antimage", "queenofpain",
        "slark", "pangolier", "void_spirit",
    ]);
    let phys_burst_enemies = filter_matching(enemies, &[
        "phantom_assassin", "sven", "ursa", "templar_assassin", "clinkz", "slark",
        "juggernaut", "troll_warlord", "drow_ranger", "monkey_king", "marci",
    ]);

    // Ally structure inspection
    let ally_saves = filter_matching(allies, &[
        "oracle", "dazzle", "abaddon", "wisp", "shadow_demon", "tusk", "omniknight", "chen",
    ]);
    let ally_lockdowns = filter_matching(allies, &[
        "lion", "shadow_shaman", "axe", "mars", "centaur", "tidehunter", "earthshaker",
        "legion_commander", "bane", "spirit_breaker", "pudge", "faceless_void",
        "magnataur", "slardar", "nyx_assassin", "beastmaster",
    ]);
    let ally_greedy = filter_matching(allies, &[
        "antimage", "medusa", "spectre", "phantom_lancer", "faceless_void",
        "terrorblade", "naga_siren", "arc_warden", "alchemist",
    ]);
    let ally_minus_armor = filter_matching(allies, &[
        "slardar", "dazzle", "templar_assassin", "nevermore", "vengefulspirit",
        "alchemist", "elder_titan",
    ]);
    let ally_melee_cores = filter_matching(allies, &[
        "axe", "mars", "centaur", "tidehunter", "bristleback", "sven", "ursa",
        "life_stealer", "juggernaut", "slardar", "phantom_assassin", "skeleton_king",
    ]);

    // 1. Magic & Control Countering
    if magic_enemies.len() >= 2 {
        let names = join_names(&magic_enemies);
        if !role.is_support() {
            boosts.push(ItemAdjustment {
                item_key: "black_king_bar".to_string(),
                bonus: 28,
                reason: format!("Обязательный BKB против контроля и магии ({names})"),
                promote_to_core: true,
            });
        } else {
            boosts.push(ItemAdjustment {
                item_key: "glimmer_cape".to_string(),
                bonus: 22,
                reason: format!("Сейв команды от маг-прокаста ({names})"),
                promote_to_core: true,
            });
        }
        if role == Role::Offlane && ally_saves.is_empty() {
            boosts.push(ItemAdjustment {
                item_key: "pipe".to_string(),
                bonus: 25,
                reason: format!("У союзников нет сейва против магии ({names})"),
                promote_to_core: true,
            });
        }
        notes.push(format!("Много маг-урона/контроля у врагов: {names}."));
    }

    // 2. Targeted Ultimates / Single-target Disables
    if !target_ult_enemies.is_empty() {
        let names = join_names(&target_ult_enemies);
        if !role.is_support() {
            boosts.push(ItemAdjustment {
                item_key: "sphere".to_string(),
                bonus: 16,
                reason: format!("Блокирует ключевой ульт ({names})"),
                promote_to_core: false,
            });
        }
        if role == Role::Offlane || role.is_support() {
            let bonus = if ally_saves.is_empty() { 24 } else { 15 };
            boosts.push(ItemAdjustment {
                item_key: "lotus_orb".to_string(),
                bonus,
                reason: format!("Снимает и отражает направленный контроль ({names})"),
                promote_to_core: role == Role::Offlane && ally_saves.is_empty(),
            });
        }
    }

    // 3. Evasion Counter
    if !evasion_enemies.is_empty() && matches!(role, Role::Carry | Role::Mid) {
        let names = join_names(&evasion_enemies);
        boosts.push(ItemAdjustment {
            item_key: "monkey_king_bar".to_string(),
            bonus: 22,
            reason: format!("True Strike против промахов ({names})"),
            promote_to_core: true,
        });
        notes.push(format!("Против уклонения ({names}) планируй MKB или Bloodthorn."));
    }

    // 4. Healing / Regen Counter
    if !heal_enemies.is_empty() {
        let names = join_names(&heal_enemies);
        if role.is_support() || role == Role::Offlane {
            boosts.push(ItemAdjustment {
                item_key: "spirit_vessel".to_string(),
                bonus: 24,
                reason: format!("Режет хил и реген ({names})"),
                promote_to_core: true,
            });
        } else if role == Role::Carry {
            boosts.push(ItemAdjustment {
                item_key: "skadi".to_string(),
                bonus: 20,
                reason: format!("Срезает реген и скорость ({names})"),
                promote_to_core: false,
            });
        } else {
            boosts.push(ItemAdjustment {
                item_key: "shivas_guard".to_string(),
                bonus: 20,
                reason: format!("Снижает лечение по площади ({names})"),
                promote_to_core: false,
            });
        }
    }

    // 5. Passive Break
    if !passive_enemies.is_empty() && matches!(role, Role::Carry | Role::Mid | Role::Offlane) {
        let names = join_names(&passive_enemies);
        boosts.push(ItemAdjustment {
            item_key: "silver_edge".to_string(),
            bonus: 20,
            reason: format!("Отключает пассивки ({names})"),
            promote_to_core: false,
        });
    }

    // 6. Illusions / Summons
    if !illusion_enemies.is_empty() {
        let names = join_names(&illusion_enemies);
        if matches!(role, Role::Carry | Role::Mid) {
            let key = if hero_is_ranged { "mjollnir" } else { "mjollnir" };
            boosts.push(ItemAdjustment {
                item_key: key.to_string(),
                bonus: 22,
                reason: format!("Быстрая зачистка иллюзий ({names})"),
                promote_to_core: true,
            });
        } else if role == Role::Offlane {
            boosts.push(ItemAdjustment {
                item_key: "crimson_guard".to_string(),
                bonus: 22,
                reason: format!("Блок урона иллюзий/саммонов для команды ({names})"),
                promote_to_core: true,
            });
        }
    }

    // 7. Elusive Enemies vs Allied Lockdown Gap
    if !elusive_enemies.is_empty() {
        let names = join_names(&elusive_enemies);
        let lack_cc = !allies.is_empty() && ally_lockdowns.len() <= 1;
        let bonus = if lack_cc { 26 } else { 14 };
        let key = match role {
            Role::Mid => "orchid",
            Role::Carry => {
                if hero_is_ranged {
                    "bloodthorn"
                } else {
                    "abyssal_blade"
                }
            }
            Role::Offlane | Role::Support4 => "blink",
            Role::Support5 => "sheepstick",
        };
        let reason = if lack_cc {
            format!("У союзников мало контроля — нужен catch против {names}")
        } else {
            format!("Фиксация мобильных целей ({names})")
        };
        boosts.push(ItemAdjustment {
            item_key: key.to_string(),
            bonus,
            reason,
            promote_to_core: lack_cc,
        });
        if lack_cc {
            notes.push(format!("В союзном драфте мало контроля, а у врагов есть {names}."));
        }
    }

    // 8. Physical Burst vs Squishy / Missing Ally Saves
    if !phys_burst_enemies.is_empty() {
        let names = join_names(&phys_burst_enemies);
        if role.is_support() {
            let key = if ally_saves.is_empty() {
                "force_staff"
            } else {
                "ghost"
            };
            boosts.push(ItemAdjustment {
                item_key: key.to_string(),
                bonus: 22,
                reason: format!("Спасение от физ-прыжков ({names})"),
                promote_to_core: true,
            });
        } else if role == Role::Offlane && ally_melee_cores.len() >= 1 {
            boosts.push(ItemAdjustment {
                item_key: "assault".to_string(),
                bonus: 18,
                reason: format!("Броня и аура для союзных коров против {names}"),
                promote_to_core: false,
            });
        }
    }

    // 9. Allied Tempo / Synergy Notes
    if !ally_greedy.is_empty() && matches!(role, Role::Mid | Role::Offlane) {
        let greedy_names = join_names(&ally_greedy);
        notes.push(format!(
            "В команде уже есть жадный лейт ({greedy_names}) — играй в темп через ранние драки."
        ));
        if role == Role::Offlane {
            boosts.push(ItemAdjustment {
                item_key: "blink".to_string(),
                bonus: 18,
                reason: format!("Ранний темп и пространство для {greedy_names}"),
                promote_to_core: true,
            });
        }
    }
    if !ally_minus_armor.is_empty() && role == Role::Carry {
        let names = join_names(&ally_minus_armor);
        notes.push(format!(
            "Отличная синергия с минус-бронёй союзников ({names}) — физ-предметы бьют сильнее."
        ));
    }

    TacticalSummary {
        item_boosts: boosts,
        notes,
    }
}

fn filter_matching(heroes: &[String], set: &[&str]) -> Vec<String> {
    heroes
        .iter()
        .filter(|h| set.contains(&h.as_str()))
        .cloned()
        .collect()
}

fn join_names(keys: &[String]) -> String {
    keys.iter()
        .take(3)
        .map(|k| format_hero_name(k))
        .collect::<Vec<_>>()
        .join(", ")
}

fn push_unique(
    list: &mut Vec<(String, i32, String, bool)>,
    key: &str,
    prio: i32,
    reason: &str,
    is_counter: bool,
) {
    if !list.iter().any(|(k, _, _, _)| k == key) {
        list.push((key.to_string(), prio, reason.to_string(), is_counter));
    }
}

fn boost_or_insert(
    list: &mut Vec<(String, i32, String, bool)>,
    key: &str,
    bonus: i32,
    reason: &str,
) {
    if let Some(existing) = list.iter_mut().find(|(k, _, _, _)| k == key) {
        existing.1 += bonus;
        existing.2 = reason.to_string();
        existing.3 = true;
    } else {
        list.push((key.to_string(), 78 + bonus, reason.to_string(), true));
    }
}

fn to_rec_item(
    key: String,
    priority: i32,
    reason: String,
    is_counter_pick: bool,
    owned_keys: &[String],
    db: &MetaDatabase,
) -> RecommendedItem {
    let owned = is_owned_equivalent(&key, owned_keys);
    let name = db.item_display_name(&key);
    let cost = db.item_cost(&key);
    RecommendedItem {
        key,
        name,
        cost,
        owned,
        reason,
        priority,
        is_counter_pick,
    }
}

fn is_owned_equivalent(target: &str, owned: &[String]) -> bool {
    if owned.iter().any(|k| k == target) {
        return true;
    }
    match target {
        "invis_sword" => owned.iter().any(|k| k == "silver_edge"),
        "orchid" => owned.iter().any(|k| k == "bloodthorn"),
        "maelstrom" => owned.iter().any(|k| k == "mjollnir" || k == "gungir"),
        "rod_of_atos" => owned.iter().any(|k| k == "gungir"),
        "arcane_boots" => owned.iter().any(|k| k == "guardian_greaves"),
        "mekansm" => owned.iter().any(|k| k == "guardian_greaves"),
        "blink" => owned
            .iter()
            .any(|k| k == "overwhelming_blink" || k == "swift_blink" || k == "arcane_blink"),
        "vanguard" => owned.iter().any(|k| k == "crimson_guard"),
        "hood_of_defiance" => owned.iter().any(|k| k == "pipe"),
        _ => false,
    }
}

fn is_upgraded_boots(key: &str) -> bool {
    matches!(
        key,
        "power_treads"
            | "phase_boots"
            | "arcane_boots"
            | "tranquil_boots"
            | "guardian_greaves"
            | "travel_boots"
            | "travel_boots_2"
            | "boots_of_bearing"
    )
}

/// Resolves an accurate 4-stage build tailored to BOTH hero mechanics and chosen position.
/// Used identically in the Meta tab, Live Match coach, and In-Game Coach Board.
pub fn resolve_role_build_stages(
    hero_key: &str,
    hero_id: u32,
    role: Role,
    db: &MetaDatabase,
) -> RoleBuildStages {
    let norm_key = normalize_hero_key(hero_key);
    let catalog = find_catalog_hero(&norm_key).or_else(|| find_catalog_hero_by_id(hero_id));
    let clean_key = catalog.map(|c| c.key).unwrap_or(norm_key.as_str());
    let hero_ranged = catalog.map(|c| c.is_ranged).unwrap_or_else(|| is_ranged_hero(clean_key));
    let is_primary_role = catalog.map(|c| c.primary_role() == role).unwrap_or(true);

    let (sig_start, sig_early, sig_mid, sig_late) = template_build_for(clean_key, catalog, role);

    let raw_opt = if hero_id > 0 {
        db.raw_hero_builds.get(&hero_id)
    } else {
        db.find_hero(clean_key).and_then(|mh| db.raw_hero_builds.get(&mh.id))
    };

    let (start_items, early_items, mid_items, late_items, from_opendota) =
        if let Some(raw_pop) = raw_opt.filter(|_| !db.items_by_id.is_empty()) {
            let od_start = extract_filtered_od_items(
                &raw_pop.start_game_items,
                db,
                clean_key,
                hero_ranged,
                role,
                StageKind::Start,
                6,
            );
            let od_early = extract_filtered_od_items(
                &raw_pop.early_game_items,
                db,
                clean_key,
                hero_ranged,
                role,
                StageKind::Early,
                5,
            );
            let od_mid = extract_filtered_od_items(
                &raw_pop.mid_game_items,
                db,
                clean_key,
                hero_ranged,
                role,
                StageKind::Mid,
                6,
            );
            let od_late = extract_filtered_od_items(
                &raw_pop.late_game_items,
                db,
                clean_key,
                hero_ranged,
                role,
                StageKind::Late,
                6,
            );

            let has_od = !od_mid.is_empty() || !od_late.is_empty() || !od_early.is_empty();
            let start = if is_primary_role && od_start.len() >= 3 {
                merge_stage_lists(&od_start, &sig_start, 5)
            } else {
                merge_stage_lists(&sig_start, &od_start, 5)
            };
            let early_merged = if is_primary_role && !od_early.is_empty() {
                merge_stage_lists(&od_early, &sig_early, 5)
            } else {
                merge_stage_lists(&sig_early, &od_early, 5)
            };
            let mid_merged = if is_primary_role && !od_mid.is_empty() {
                merge_stage_lists(&sig_mid, &od_mid, 6)
            } else {
                merge_stage_lists(&sig_mid, &od_mid, 5)
            };
            let late_merged = if is_primary_role && !od_late.is_empty() {
                merge_stage_lists(&sig_late, &od_late, 6)
            } else {
                merge_stage_lists(&sig_late, &od_late, 5)
            };
            let (early, mid, late) = sanitize_progression(
                early_merged,
                mid_merged,
                late_merged,
                clean_key,
                hero_ranged,
                role,
            );
            (start, early, mid, late, has_od)
        } else if let Some(pop) = db.hero_builds.get(&hero_id) {
            let filter_stage = |list: &[String], st: StageKind| -> Vec<String> {
                list.iter()
                    .filter(|k| item_valid_for_hero_role(k, clean_key, hero_ranged, role, st, db))
                    .cloned()
                    .collect()
            };
            let start = merge_stage_lists(&sig_start, &filter_stage(&pop.start_items, StageKind::Start), 5);
            let early_m = merge_stage_lists(&sig_early, &filter_stage(&pop.early_items, StageKind::Early), 5);
            let mid_m = merge_stage_lists(&sig_mid, &filter_stage(&pop.mid_items, StageKind::Mid), 5);
            let late_m = merge_stage_lists(&sig_late, &filter_stage(&pop.late_items, StageKind::Late), 5);
            let (early, mid, late) = sanitize_progression(early_m, mid_m, late_m, clean_key, hero_ranged, role);
            (start, early, mid, late, true)
        } else {
            let (early, mid, late) =
                sanitize_progression(sig_early, sig_mid, sig_late, clean_key, hero_ranged, role);
            (sig_start, early, mid, late, false)
        };

    RoleBuildStages {
        start_items,
        early_items,
        mid_items,
        late_items,
        from_opendota,
    }
}

fn extract_filtered_od_items(
    counts: &BTreeMap<String, u32>,
    db: &MetaDatabase,
    hero_key: &str,
    hero_ranged: bool,
    role: Role,
    stage: StageKind,
    limit: usize,
) -> Vec<String> {
    let allow_consumables = stage == StageKind::Start;
    let max_count = counts.values().copied().max().unwrap_or(0);
    let min_threshold = if max_count >= 25 { 3 } else { 1 };

    let mut ranked: Vec<(String, u32)> = counts
        .iter()
        .filter(|(_, &cnt)| cnt >= min_threshold)
        .filter_map(|(id_str, &cnt)| {
            let id: u32 = id_str.parse().ok()?;
            let key = db.items_by_id.get(&id)?.clone();
            if !is_meaningful_build_item(&key, db, allow_consumables) {
                return None;
            }
            if !item_valid_for_hero_role(&key, hero_key, hero_ranged, role, stage, db) {
                return None;
            }
            Some((key, cnt))
        })
        .collect();

    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    ranked.into_iter().take(limit).map(|(k, _)| k).collect()
}

fn item_valid_for_hero_role(
    key: &str,
    hero_key: &str,
    hero_ranged: bool,
    role: Role,
    stage: StageKind,
    db: &MetaDatabase,
) -> bool {
    if hero_ranged && matches!(key, "bfury" | "echo_sabre" | "harpoon" | "abyssal_blade" | "basher" | "vanguard") {
        return false;
    }
    if !hero_ranged && matches!(key, "dragon_lance" | "hurricane_pike") {
        return false;
    }
    if matches!(key, "bloodslinger" | "berserkers_sabatons") {
        return false;
    }
    if stage == StageKind::Start {
        if !role.is_support()
            && matches!(key, "ward_observer" | "ward_sentry" | "ward_dispenser" | "smoke_of_deceit" | "blood_grenade")
        {
            return false;
        }
        if role.is_support() && hero_ranged && key == "quelling_blade" {
            return false;
        }
        return true;
    }

    if stage == StageKind::Early && matches!(key, "bottle") && (role != Role::Mid || matches!(hero_key, "huskar" | "lone_druid" | "broodmother")) {
        return false;
    }

    if stage == StageKind::Late {
        if matches!(
            key,
            "wraith_band"
                | "null_talisman"
                | "bracer"
                | "soul_ring"
                | "bottle"
                | "magic_wand"
                | "magic_stick"
                | "quelling_blade"
                | "power_treads"
                | "phase_boots"
                | "arcane_boots"
                | "tranquil_boots"
                | "falcon_blade"
                | "urn_of_shadows"
                | "orb_of_corrosion"
                | "yasha"
                | "kaya"
                | "sange"
        ) {
            return false;
        }
        let cost = db.item_cost(key);
        if cost > 0 && cost < 1350 {
            return false;
        }
    }

    match role {
        Role::Carry => !matches!(
            key,
            "arcane_boots"
                | "tranquil_boots"
                | "guardian_greaves"
                | "boots_of_bearing"
                | "glimmer_cape"
                | "holy_locket"
                | "pavise"
                | "solar_crest"
                | "aether_lens"
                | "mekansm"
                | "spirit_vessel"
                | "urn_of_shadows"
                | "crimson_guard"
                | "pipe"
                | "lotus_orb"
        ),
        Role::Mid => !matches!(
            key,
            "tranquil_boots"
                | "guardian_greaves"
                | "boots_of_bearing"
                | "glimmer_cape"
                | "holy_locket"
                | "pavise"
                | "solar_crest"
                | "mekansm"
        ),
        Role::Offlane => !matches!(
            key,
            "bfury" | "butterfly" | "rapier" | "mask_of_madness" | "dragon_lance" | "hurricane_pike"
        ),
        Role::Support4 => !matches!(
            key,
            "power_treads"
                | "wraith_band"
                | "bfury"
                | "desolator"
                | "greater_crit"
                | "lesser_crit"
                | "monkey_king_bar"
                | "butterfly"
                | "satanic"
                | "manta"
                | "radiance"
                | "rapier"
                | "mask_of_madness"
                | "echo_sabre"
                | "harpoon"
                | "hand_of_midas"
                | "armlet"
                | "silver_edge"
                | "bloodthorn"
        ),
        Role::Support5 => !matches!(
            key,
            "power_treads"
                | "phase_boots"
                | "wraith_band"
                | "null_talisman"
                | "falcon_blade"
                | "bfury"
                | "desolator"
                | "greater_crit"
                | "lesser_crit"
                | "monkey_king_bar"
                | "butterfly"
                | "satanic"
                | "manta"
                | "radiance"
                | "rapier"
                | "mask_of_madness"
                | "echo_sabre"
                | "harpoon"
                | "diffusal_blade"
                | "disperser"
                | "hand_of_midas"
                | "armlet"
                | "invis_sword"
                | "silver_edge"
                | "mage_slayer"
                | "dragon_lance"
                | "hurricane_pike"
                | "witch_blade"
                | "devastator"
                | "bloodthorn"
        ),
    }
}

fn merge_stage_lists(primary: &[String], secondary: &[String], max_len: usize) -> Vec<String> {
    let mut out = Vec::new();
    for k in primary.iter().chain(secondary.iter()) {
        if !out.contains(k) {
            out.push(k.clone());
        }
        if out.len() >= max_len {
            break;
        }
    }
    out
}

fn sanitize_progression(
    early_raw: Vec<String>,
    mid_raw: Vec<String>,
    late_raw: Vec<String>,
    hero_key: &str,
    hero_ranged: bool,
    role: Role,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    // Allow at most 1 upgraded Early boot
    let mut saw_boot = false;
    let mut early = Vec::new();
    for k in early_raw {
        if is_upgraded_boots(&k) {
            if saw_boot {
                continue;
            }
            saw_boot = true;
        }
        early.push(k);
    }

    let mut late = late_raw;
    let mid: Vec<String> = mid_raw
        .into_iter()
        .filter(|k| !is_upgraded_boots(k) || k == "travel_boots")
        .filter(|k| {
            !(hero_ranged && matches!(k.as_str(), "bfury" | "echo_sabre" | "harpoon" | "abyssal_blade"))
        })
        .collect();

    // Remove downgraded components if upgraded form appears in mid or late
    let all_higher: Vec<String> = mid.iter().chain(late.iter()).cloned().collect();
    let superseded = |k: &str| -> bool {
        match k {
            "yasha" => all_higher.iter().any(|h| matches!(h.as_str(), "manta" | "sange_and_yasha" | "yasha_and_kaya")),
            "sange" => all_higher.iter().any(|h| matches!(h.as_str(), "sange_and_yasha" | "kaya_and_sange" | "heavens_halberd" | "abyssal_blade")),
            "kaya" => all_higher.iter().any(|h| matches!(h.as_str(), "kaya_and_sange" | "yasha_and_kaya" | "ethereal_blade")),
            "maelstrom" => all_higher.iter().any(|h| matches!(h.as_str(), "mjollnir" | "gungir")),
            "echo_sabre" => all_higher.iter().any(|h| h == "harpoon"),
            "dragon_lance" => late.iter().any(|h| h == "hurricane_pike"),
            "witch_blade" => late.iter().any(|h| h == "devastator"),
            "basher" => all_higher.iter().any(|h| h == "abyssal_blade"),
            "mekansm" => all_higher.iter().any(|h| h == "guardian_greaves"),
            "urn_of_shadows" => all_higher.iter().any(|h| h == "spirit_vessel"),
            "diffusal_blade" => late.iter().any(|h| h == "disperser"),
            "orchid" => late.iter().any(|h| h == "bloodthorn"),
            "blink" => late.iter().any(|h| matches!(h.as_str(), "swift_blink" | "overwhelming_blink" | "arcane_blink")),
            _ => false,
        }
    };

    let mid_clean: Vec<String> = mid
        .into_iter()
        .filter(|k| !superseded(k))
        .take(5)
        .collect();
    late.retain(|k| {
        !(hero_ranged && matches!(k.as_str(), "bfury" | "echo_sabre" | "harpoon" | "abyssal_blade"))
            && (k != "dragon_lance" && k != "witch_blade" && k != "echo_sabre" && k != "yasha" && k != "kaya" && k != "sange")
    });
    if late.is_empty() {
        let (_, _, _, def_late) = style_template_build(BuildStyle::CarryCleave, hero_ranged, role);
        late = def_late;
    }
    let _ = hero_key;
    (early.into_iter().take(4).collect(), mid_clean, late.into_iter().take(5).collect())
}

fn vecs(s: &[&str], e: &[&str], m: &[&str], l: &[&str]) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let to_v = |sl: &[&str]| sl.iter().map(|x| (*x).to_string()).collect();
    (to_v(s), to_v(e), to_v(m), to_v(l))
}

fn template_build_for(
    hero_key: &str,
    catalog: Option<&CatalogHero>,
    role: Role,
) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    if let Some(sig) = hero_role_signature(hero_key, role) {
        return sig;
    }
    let style = catalog.map(|c| c.style).unwrap_or(BuildStyle::CarryCleave);
    let ranged = catalog.map(|c| c.is_ranged).unwrap_or(false);
    let stat_band = match catalog.map(|c| c.attr) {
        Some(super::draft::HeroAttr::Intelligence) => "null_talisman",
        Some(super::draft::HeroAttr::Agility) => "wraith_band",
        _ => "bracer",
    };
    let mut built = style_template_build(style, ranged, role);
    if !role.is_support() && !built.1.iter().any(|k| matches!(k.as_str(), "bracer" | "wraith_band" | "null_talisman")) {
        if built.1.len() < 3 {
            built.1.push(stat_band.to_string());
        }
    }
    built
}

fn hero_role_signature(
    hero_key: &str,
    role: Role,
) -> Option<(Vec<String>, Vec<String>, Vec<String>, Vec<String>)> {
    Some(match (hero_key, role) {
        ("juggernaut", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "circlet"],
            &["phase_boots", "magic_wand", "wraith_band"],
            &["bfury", "manta", "blink", "black_king_bar"],
            &["butterfly", "ultimate_scepter", "swift_blink", "abyssal_blade", "aghanims_shard"],
        ),
        ("antimage", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "circlet", "slippers"],
            &["power_treads", "magic_wand"],
            &["bfury", "manta", "ultimate_scepter"],
            &["butterfly", "abyssal_blade", "skadi", "disperser"],
        ),
        ("phantom_assassin", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["power_treads", "magic_wand", "orb_of_corrosion"],
            &["bfury", "desolator", "black_king_bar", "ultimate_scepter"],
            &["abyssal_blade", "satanic", "nullifier", "aghanims_shard"],
        ),
        ("sven", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "gauntlets", "circlet"],
            &["power_treads", "magic_wand", "bracer"],
            &["mask_of_madness", "harpoon", "blink", "black_king_bar"],
            &["greater_crit", "satanic", "assault", "aghanims_shard"],
        ),
        ("drow_ranger", Role::Carry) => vecs(
            &["tango", "branches", "slippers", "circlet", "faerie_fire"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["dragon_lance", "manta", "hurricane_pike", "black_king_bar"],
            &["butterfly", "greater_crit", "silver_edge", "satanic", "aghanims_shard"],
        ),
        ("ursa", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["phase_boots", "magic_wand"],
            &["bfury", "blink", "black_king_bar", "basher"],
            &["abyssal_blade", "ultimate_scepter", "swift_blink", "satanic", "aghanims_shard"],
        ),
        ("phantom_lancer", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["diffusal_blade", "manta", "ultimate_scepter", "heart"],
            &["disperser", "butterfly", "skadi", "bloodthorn", "aghanims_shard"],
        ),
        ("faceless_void", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["power_treads", "magic_wand", "mask_of_madness"],
            &["maelstrom", "manta", "black_king_bar", "mjollnir"],
            &["skadi", "butterfly", "greater_crit", "refresher", "aghanims_shard"],
        ),
        ("life_stealer", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "gauntlets", "circlet"],
            &["phase_boots", "magic_wand", "armlet"],
            &["radiance", "sange_and_yasha", "desolator", "ultimate_scepter"],
            &["basher", "abyssal_blade", "assault", "nullifier", "aghanims_shard"],
        ),
        ("medusa", Role::Carry) => vecs(
            &["tango", "branches", "circlet", "mantle", "magic_stick"],
            &["power_treads", "magic_wand", "null_talisman"],
            &["manta", "butterfly", "skadi", "disperser"],
            &["greater_crit", "ultimate_scepter", "mjollnir", "sheepstick", "aghanims_shard"],
        ),
        ("slark", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "orb_of_venom"],
            &["power_treads", "magic_wand", "diffusal_blade"],
            &["harpoon", "ultimate_scepter", "black_king_bar", "mage_slayer"],
            &["disperser", "skadi", "abyssal_blade", "butterfly", "aghanims_shard"],
        ),
        ("morphling", Role::Carry) => vecs(
            &["tango", "branches", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["vladmir", "manta", "butterfly", "black_king_bar"],
            &["skadi", "satanic", "greater_crit", "sphere", "aghanims_shard"],
        ),
        ("templar_assassin", Role::Carry) | ("templar_assassin", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "blight_stone"],
            &["desolator", "blink", "dragon_lance", "black_king_bar"],
            &["hurricane_pike", "greater_crit", "swift_blink", "nullifier", "aghanims_shard"],
        ),
        ("luna", Role::Carry) => vecs(
            &["tango", "branches", "slippers", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "mask_of_madness"],
            &["manta", "dragon_lance", "black_king_bar", "butterfly"],
            &["hurricane_pike", "satanic", "greater_crit", "aghanims_shard"],
        ),
        ("muerta", Role::Carry) => vecs(
            &["tango", "branches", "mantle", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "falcon_blade"],
            &["maelstrom", "dragon_lance", "black_king_bar", "mjollnir"],
            &["hurricane_pike", "greater_crit", "silver_edge", "sheepstick", "aghanims_shard"],
        ),
        ("kez", Role::Carry) | ("kez", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["phase_boots", "magic_wand", "falcon_blade"],
            &["bfury", "desolator", "black_king_bar", "ultimate_scepter"],
            &["greater_crit", "satanic", "abyssal_blade", "swift_blink", "aghanims_shard"],
        ),
        ("storm_spirit", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "mantle"],
            &["bottle", "power_treads", "magic_wand", "null_talisman"],
            &["witch_blade", "kaya_and_sange", "black_king_bar", "orchid"],
            &["devastator", "ultimate_scepter", "shivas_guard", "sheepstick", "aghanims_shard"],
        ),
        ("ember_spirit", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "faerie_fire", "magic_stick"],
            &["bottle", "phase_boots", "magic_wand", "orb_of_corrosion"],
            &["mage_slayer", "maelstrom", "black_king_bar", "kaya_and_sange"],
            &["shivas_guard", "ultimate_scepter", "mjollnir", "octarine_core", "aghanims_shard"],
        ),
        ("void_spirit", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "faerie_fire", "magic_stick"],
            &["bottle", "power_treads", "magic_wand"],
            &["echo_sabre", "harpoon", "black_king_bar", "ultimate_scepter"],
            &["manta", "kaya_and_sange", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("puck", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "mantle"],
            &["bottle", "power_treads", "magic_wand"],
            &["witch_blade", "blink", "kaya_and_sange", "ultimate_scepter"],
            &["devastator", "cyclone", "sphere", "mjollnir", "octarine_core"],
        ),
        ("queenofpain", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "mantle"],
            &["bottle", "power_treads", "magic_wand", "null_talisman"],
            &["witch_blade", "kaya_and_sange", "black_king_bar", "orchid"],
            &["devastator", "ultimate_scepter", "shivas_guard", "octarine_core", "aghanims_shard"],
        ),
        ("nevermore", Role::Mid) | ("nevermore", Role::Carry) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["bottle", "power_treads", "magic_wand"],
            &["yasha_and_kaya", "blink", "black_king_bar", "manta"],
            &["ultimate_scepter", "arcane_blink", "hurricane_pike", "greater_crit", "aghanims_shard"],
        ),
        ("zuus", Role::Mid) => vecs(
            &["tango", "branches", "clarity", "circlet", "magic_stick"],
            &["bottle", "arcane_boots", "magic_wand", "null_talisman"],
            &["phylactery", "kaya_and_sange", "ultimate_scepter", "manta"],
            &["octarine_core", "refresher", "wind_waker", "sheepstick", "aghanims_shard"],
        ),
        ("lina", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["bottle", "travel_boots", "magic_wand"],
            &["cyclone", "kaya_and_sange", "black_king_bar", "ultimate_scepter"],
            &["ethereal_blade", "sheepstick", "octarine_core", "wind_waker", "aghanims_shard"],
        ),
        ("lina", Role::Carry) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "falcon_blade"],
            &["maelstrom", "dragon_lance", "black_king_bar", "gungir"],
            &["greater_crit", "satanic", "hurricane_pike", "monkey_king_bar", "aghanims_shard"],
        ),
        ("lina", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "cyclone", "blink", "glimmer_cape"],
            &["boots_of_bearing", "force_staff", "sheepstick", "aeon_disk", "aghanims_shard"],
        ),
        ("windrunner", Role::Carry) | ("windrunner", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "bracer"],
            &["maelstrom", "black_king_bar", "gungir", "ultimate_scepter"],
            &["greater_crit", "monkey_king_bar", "hurricane_pike", "nullifier", "aghanims_shard"],
        ),
        ("windrunner", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["maelstrom", "force_staff", "blink", "black_king_bar"],
            &["gungir", "boots_of_bearing", "ultimate_scepter", "sheepstick", "aghanims_shard"],
        ),
        ("viper", Role::Mid) | ("viper", Role::Offlane) => vecs(
            &["tango", "branches", "circlet", "slippers", "magic_stick"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["dragon_lance", "black_king_bar", "hurricane_pike", "mage_slayer"],
            &["ultimate_scepter", "skadi", "manta", "bloodthorn", "aghanims_shard"],
        ),
        ("huskar", Role::Mid) | ("huskar", Role::Offlane) => vecs(
            &["tango", "branches", "gauntlets", "circlet", "faerie_fire"],
            &["phase_boots", "armlet", "bracer"],
            &["heavens_halberd", "black_king_bar", "ultimate_scepter"],
            &["satanic", "assault", "hurricane_pike", "aghanims_shard"],
        ),
        ("obsidian_destroyer", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "mantle"],
            &["power_treads", "magic_wand", "null_talisman"],
            &["witch_blade", "blink", "black_king_bar", "ultimate_scepter"],
            &["devastator", "moon_shard", "sheepstick", "hurricane_pike", "aghanims_shard"],
        ),
        ("invoker", Role::Mid) => vecs(
            &["tango", "branches", "circlet", "faerie_fire", "magic_stick"],
            &["power_treads", "magic_wand", "urn_of_shadows"],
            &["spirit_vessel", "witch_blade", "black_king_bar", "ultimate_scepter"],
            &["devastator", "sheepstick", "refresher", "octarine_core", "aghanims_shard"],
        ),
        ("tinker", Role::Mid) => vecs(
            &["tango", "branches", "clarity", "faerie_fire", "magic_stick"],
            &["bottle", "magic_wand", "null_talisman"],
            &["blink", "kaya_and_sange", "ultimate_scepter", "shivas_guard"],
            &["arcane_blink", "sheepstick", "wind_waker", "ethereal_blade", "aghanims_shard"],
        ),
        ("axe", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "ring_of_protection"],
            &["phase_boots", "magic_wand"],
            &["blade_mail", "blink", "black_king_bar", "ultimate_scepter"],
            &["shivas_guard", "crimson_guard", "overwhelming_blink", "heart", "aghanims_shard"],
        ),
        ("mars", Role::Offlane) | ("mars", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "soul_ring"],
            &["blink", "black_king_bar", "desolator", "cyclone"],
            &["refresher", "wind_waker", "ultimate_scepter", "shivas_guard", "aghanims_shard"],
        ),
        ("centaur", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "ring_of_protection", "gauntlets"],
            &["phase_boots", "magic_wand", "bracer"],
            &["blink", "crimson_guard", "pipe", "ultimate_scepter"],
            &["heart", "shivas_guard", "overwhelming_blink", "lotus_orb", "aghanims_shard"],
        ),
        ("tidehunter", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand", "vladmir"],
            &["pipe", "blink", "mage_slayer", "ultimate_scepter"],
            &["shivas_guard", "refresher", "lotus_orb", "guardian_greaves", "aghanims_shard"],
        ),
        ("bristleback", Role::Offlane) | ("bristleback", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "circlet"],
            &["arcane_boots", "magic_wand"],
            &["ultimate_scepter", "bloodstone", "black_king_bar", "kaya_and_sange"],
            &["shivas_guard", "lotus_orb", "heart", "assault", "aghanims_shard"],
        ),
        ("legion_commander", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "bracer"],
            &["blade_mail", "blink", "black_king_bar", "ultimate_scepter"],
            &["harpoon", "assault", "nullifier", "abyssal_blade", "aghanims_shard"],
        ),
        ("omniknight", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "gauntlets", "magic_stick"],
            &["phase_boots", "magic_wand", "soul_ring"],
            &["echo_sabre", "harpoon", "blink", "black_king_bar"],
            &["ultimate_scepter", "lotus_orb", "shivas_guard", "octarine_core", "aghanims_shard"],
        ),
        ("omniknight", Role::Support5) | ("omniknight", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "glimmer_cape", "force_staff", "aether_lens"],
            &["guardian_greaves", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        ("abaddon", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "gauntlets", "magic_stick"],
            &["phase_boots", "magic_wand", "bracer"],
            &["harpoon", "manta", "radiance", "blink"],
            &["abyssal_blade", "assault", "ultimate_scepter", "lotus_orb", "aghanims_shard"],
        ),
        ("abaddon", Role::Support5) | ("abaddon", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "solar_crest", "glimmer_cape", "aether_lens"],
            &["guardian_greaves", "lotus_orb", "ultimate_scepter", "aeon_disk", "aghanims_shard"],
        ),
        ("earthshaker", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "clarity"],
            &["arcane_boots", "magic_wand"],
            &["blink", "force_staff", "ultimate_scepter", "aghanims_shard"],
            &["octarine_core", "cyclone", "aeon_disk", "refresher"],
        ),
        ("earthshaker", Role::Mid) | ("earthshaker", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["phase_boots", "magic_wand", "bottle"],
            &["blink", "ultimate_scepter", "kaya_and_sange", "black_king_bar"],
            &["greater_crit", "octarine_core", "silver_edge", "aghanims_shard"],
        ),
        ("spirit_breaker", Role::Support4) | ("spirit_breaker", Role::Offlane) => vecs(
            &["tango", "blood_grenade", "branches", "magic_stick", "wind_lace"],
            &["phase_boots", "magic_wand", "urn_of_shadows"],
            &["invis_sword", "black_king_bar", "kaya_and_sange", "octarine_core"],
            &["silver_edge", "ultimate_scepter", "lotus_orb", "wind_waker", "aghanims_shard"],
        ),
        ("rubick", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "clarity"],
            &["arcane_boots", "magic_wand"],
            &["blink", "aether_lens", "force_staff", "glimmer_cape"],
            &["ultimate_scepter", "cyclone", "octarine_core", "aeon_disk", "aghanims_shard"],
        ),
        ("hoodwink", Role::Support4) | ("hoodwink", Role::Support5) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["rod_of_atos", "aether_lens", "force_staff", "gungir"],
            &["ultimate_scepter", "cyclone", "octarine_core", "aeon_disk", "aghanims_shard"],
        ),
        ("lion", Role::Support5) | ("lion", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["tranquil_boots", "magic_wand"],
            &["blink", "aether_lens", "glimmer_cape", "force_staff"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "ghost", "aghanims_shard"],
        ),
        ("oracle", Role::Support5) | ("oracle", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "glimmer_cape", "force_staff", "holy_locket"],
            &["blink", "aeon_disk", "ultimate_scepter", "lotus_orb", "aghanims_shard"],
        ),
        ("dazzle", Role::Support5) | ("dazzle", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "solar_crest", "glimmer_cape", "force_staff"],
            &["guardian_greaves", "aeon_disk", "ultimate_scepter", "octarine_core", "aghanims_shard"],
        ),
        ("crystal_maiden", Role::Support5) | ("crystal_maiden", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "clarity"],
            &["tranquil_boots", "magic_wand"],
            &["glimmer_cape", "blink", "force_staff", "black_king_bar"],
            &["ultimate_scepter", "boots_of_bearing", "aeon_disk", "octarine_core", "aghanims_shard"],
        ),
        ("jakiro", Role::Support5) | ("jakiro", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["force_staff", "glimmer_cape", "cyclone", "aether_lens"],
            &["ultimate_scepter", "boots_of_bearing", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("witch_doctor", Role::Support5) | ("witch_doctor", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "ultimate_scepter", "force_staff", "aghanims_shard"],
            &["black_king_bar", "aeon_disk", "blink", "lotus_orb"],
        ),
        ("lich", Role::Support5) | ("lich", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["tranquil_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "blink", "aether_lens"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("ringmaster", Role::Support4) | ("ringmaster", Role::Support5) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["rod_of_atos", "force_staff", "glimmer_cape", "blink"],
            &["ultimate_scepter", "aether_lens", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("largo", Role::Support5) | ("largo", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "solar_crest", "blink"],
            &["guardian_greaves", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        ("bex", Role::Support5) | ("bex", Role::Support4) => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "aether_lens", "force_staff", "blink"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        _ => return None,
    })
}

fn style_template_build(
    style: BuildStyle,
    ranged: bool,
    role: Role,
) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    match role {
        Role::Carry => {
            if ranged {
                vecs(
                    &["tango", "branches", "circlet", "slippers", "magic_stick"],
                    &["power_treads", "magic_wand", "falcon_blade"],
                    &["dragon_lance", "manta", "black_king_bar", "maelstrom"],
                    &["hurricane_pike", "butterfly", "greater_crit", "satanic", "aghanims_shard"],
                )
            } else {
                match style {
                    BuildStyle::CarryCleave => vecs(
                        &["quelling_blade", "tango", "branches", "magic_stick"],
                        &["power_treads", "magic_wand"],
                        &["bfury", "manta", "black_king_bar", "blink"],
                        &["butterfly", "abyssal_blade", "satanic", "aghanims_shard"],
                    ),
                    BuildStyle::CarryIllusion => vecs(
                        &["quelling_blade", "tango", "branches", "circlet"],
                        &["power_treads", "magic_wand", "wraith_band"],
                        &["diffusal_blade", "manta", "ultimate_scepter"],
                        &["disperser", "butterfly", "skadi", "heart", "aghanims_shard"],
                    ),
                    _ => vecs(
                        &["quelling_blade", "tango", "branches", "magic_stick"],
                        &["phase_boots", "magic_wand", "bracer"],
                        &["harpoon", "sange_and_yasha", "black_king_bar", "blink"],
                        &["abyssal_blade", "assault", "satanic", "aghanims_shard"],
                    ),
                }
            }
        }
        Role::Mid => match style {
            BuildStyle::MidMagicCast => vecs(
                &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
                &["bottle", "arcane_boots", "magic_wand"],
                &["kaya_and_sange", "cyclone", "black_king_bar", "blink"],
                &["ultimate_scepter", "octarine_core", "sheepstick", "shivas_guard", "aghanims_shard"],
            ),
            BuildStyle::MidRightClick => vecs(
                &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
                &["power_treads", "magic_wand", "wraith_band"],
                if ranged {
                    &["dragon_lance", "witch_blade", "black_king_bar", "blink"]
                } else {
                    &["orchid", "black_king_bar", "blink", "sange_and_yasha"]
                },
                if ranged {
                    &["hurricane_pike", "devastator", "sheepstick", "skadi"]
                } else {
                    &["bloodthorn", "abyssal_blade", "satanic", "assault"]
                },
            ),
            _ => vecs(
                &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
                &["bottle", "power_treads", "magic_wand"],
                &["witch_blade", "kaya_and_sange", "black_king_bar", "blink"],
                &["devastator", "ultimate_scepter", "shivas_guard", "sheepstick", "aghanims_shard"],
            ),
        },
        Role::Offlane => match style {
            BuildStyle::OfflaneInitiator => vecs(
                &["quelling_blade", "tango", "branches", "gauntlets", "magic_stick"],
                &["phase_boots", "magic_wand", "bracer"],
                &["blink", "blade_mail", "black_king_bar"],
                &["ultimate_scepter", "shivas_guard", "crimson_guard", "overwhelming_blink", "aghanims_shard"],
            ),
            _ => vecs(
                &["quelling_blade", "tango", "branches", "magic_stick"],
                &["arcane_boots", "magic_wand", "soul_ring"],
                &["pipe", "crimson_guard", "blink", "black_king_bar"],
                &["lotus_orb", "shivas_guard", "guardian_greaves", "ultimate_scepter", "aghanims_shard"],
            ),
        },
        Role::Support4 => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["blink", "force_staff", "aether_lens", "glimmer_cape"],
            &["boots_of_bearing", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        Role::Support5 => vecs(
            &["tango", "blood_grenade", "ward_dispenser", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "solar_crest", "aether_lens"],
            &["aeon_disk", "guardian_greaves", "lotus_orb", "ultimate_scepter", "aghanims_shard"],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gsi::types::{GsiHero, GsiItem, GsiMap, GsiPlayer};
    use crate::meta::RawItemPopularity;

    #[test]
    fn analyzes_5v5_enemies_and_allies_skipping_owned_items() {
        let mut db = MetaDatabase::default();
        crate::meta::populate_items(
            &mut db,
            r#"{
                "phase_boots": {"id": 50, "dname": "Phase Boots", "cost": 1500},
                "black_king_bar": {"id": 116, "dname": "Black King Bar", "cost": 4050},
                "monkey_king_bar": {"id": 135, "dname": "Monkey King Bar", "cost": 4700}
            }"#,
        );

        let state = NormalizedGameState {
            map: GsiMap {
                clock_time: 1100,
                ..Default::default()
            },
            player: GsiPlayer {
                gold: 2100,
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: "npc_dota_hero_juggernaut".to_string(),
                ..Default::default()
            },
            main_items: vec![(
                "slot0".to_string(),
                GsiItem {
                    name: "item_phase_boots".to_string(),
                    ..Default::default()
                },
            )],
            ..Default::default()
        };

        let allies = vec![
            "npc_dota_hero_slardar".to_string(),
            "npc_dota_hero_zeus".to_string(),
        ];
        let enemies = vec![
            "npc_dota_hero_phantom_assassin".to_string(),
            "npc_dota_hero_lion".to_string(),
            "npc_dota_hero_skywrath_mage".to_string(),
        ];

        let plan = analyze_live_build(&state, Role::Carry, &allies, &enemies, &db);
        assert!(plan
            .core_path
            .iter()
            .any(|i| i.key == "black_king_bar" && !i.owned));
        assert!(plan
            .core_path
            .iter()
            .any(|i| i.key == "monkey_king_bar" && !i.owned));
        assert!(plan.next_item.is_some());
    }

    #[test]
    fn builds_respect_hero_mechanics_and_position_filter_out_components() {
        let mut db = MetaDatabase::default();
        crate::meta::populate_items(
            &mut db,
            r#"{
                "tranquil_boots": {"id": 214, "dname": "Tranquil Boots", "qual": "rare", "cost": 900, "created": true},
                "power_treads": {"id": 63, "dname": "Power Treads", "qual": "common", "cost": 1400, "created": true},
                "dragon_lance": {"id": 236, "dname": "Dragon Lance", "qual": "artifact", "cost": 1900, "created": true},
                "echo_sabre": {"id": 252, "dname": "Echo Sabre", "qual": "artifact", "cost": 2700, "created": true},
                "blink": {"id": 1, "dname": "Blink Dagger", "qual": "component", "cost": 2250, "created": false},
                "glimmer_cape": {"id": 254, "dname": "Glimmer Cape", "qual": "rare", "cost": 2150, "created": true},
                "eagle": {"id": 52, "dname": "Eaglesong", "qual": "secret_shop", "cost": 2800, "created": false}
            }"#,
        );
        db.raw_hero_builds.insert(
            26,
            RawItemPopularity {
                early_game_items: BTreeMap::from([("214".into(), 52), ("63".into(), 10)]),
                mid_game_items: BTreeMap::from([("1".into(), 80), ("252".into(), 10), ("254".into(), 20)]),
                late_game_items: BTreeMap::from([("52".into(), 50)]),
                ..Default::default()
            },
        );
        let lion = resolve_role_build_stages("lion", 26, Role::Support5, &db);
        assert!(lion.early_items.contains(&"tranquil_boots".to_string()));
        assert!(!lion.early_items.contains(&"power_treads".to_string()));
        assert!(!lion.mid_items.contains(&"echo_sabre".to_string()));
        assert!(!lion.late_items.contains(&"eagle".to_string()));

        db.raw_hero_builds.insert(
            57,
            RawItemPopularity {
                mid_game_items: BTreeMap::from([("236".into(), 60), ("252".into(), 45)]),
                ..Default::default()
            },
        );
        let omni_off = resolve_role_build_stages("omniknight", 57, Role::Offlane, &db);
        let omni_sup = resolve_role_build_stages("omniknight", 57, Role::Support5, &db);
        assert!(!omni_off.mid_items.contains(&"dragon_lance".to_string()));
        assert!(!omni_sup.mid_items.contains(&"echo_sabre".to_string()));
        assert_ne!(omni_off.mid_items, omni_sup.mid_items);
    }

    #[test]
    fn builds_adapt_across_game_stages() {
        let db = MetaDatabase::default();
        let make_state = |clock: i32| NormalizedGameState {
            map: GsiMap {
                clock_time: clock,
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: "npc_dota_hero_juggernaut".to_string(),
                ..Default::default()
            },
            ..Default::default()
        };

        let start = analyze_live_build(&make_state(0), Role::Carry, &[], &[], &db);
        let early = analyze_live_build(&make_state(300), Role::Carry, &[], &[], &db);
        let mid = analyze_live_build(&make_state(1200), Role::Carry, &[], &[], &db);
        let late = analyze_live_build(&make_state(2100), Role::Carry, &[], &[], &db);

        assert_eq!(start.stage, MatchBuildStage::Start);
        assert_eq!(early.stage, MatchBuildStage::Early);
        assert_eq!(mid.stage, MatchBuildStage::Mid);
        assert_eq!(late.stage, MatchBuildStage::Late);

        // Start builds carry laning starter items; Late builds endgame items
        assert!(start.core_path.iter().any(|i| i.key == "tango" || i.key == "quelling_blade"));
        assert!(!early.core_path.iter().any(|i| i.key == "tango"));
        assert!(late.core_path.iter().any(|i| i.key == "butterfly" || i.key == "abyssal_blade" || i.key == "satanic"));
        assert!(!late.core_path.iter().any(|i| i.key == "quelling_blade"));
    }
}
