use super::heroes::{find_catalog_hero, find_catalog_hero_by_id, is_ranged_hero, BuildStyle, CatalogHero};
use super::Role;
use crate::gsi::types::{format_hero_name, MatchPhase, NormalizedGameState};
use crate::meta::{is_meaningful_build_item, normalize_hero_key, MetaDatabase};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
pub struct RoleBuildStages {
    pub start_items: Vec<String>,
    pub early_items: Vec<String>,
    pub mid_items: Vec<String>,
    pub late_items: Vec<String>,
    pub situational_items: Vec<String>,
    pub from_opendota: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StageItemWithTime {
    pub key: String,
    pub name: String,
    pub target_time_label: String,
}

impl RoleBuildStages {
    #[allow(dead_code)]
    pub fn resolve_timed_stages(
        &self,
        role: Role,
        db: &MetaDatabase,
    ) -> (
        Vec<StageItemWithTime>,
        Vec<StageItemWithTime>,
        Vec<StageItemWithTime>,
        Vec<StageItemWithTime>,
    ) {
        let mut prev_min = 0_i32;
        let map_stage = |keys: &[String], kind: StageKind, prev: &mut i32| -> Vec<StageItemWithTime> {
            keys.iter()
                .enumerate()
                .map(|(idx, k)| {
                    let cost = db.item_cost(k);
                    let name = db.item_display_name(k);
                    let min_est = estimate_stage_item_minute(k, cost, role, kind, idx, prev);
                    let target_time_label = format_target_minute(kind, min_est);
                    StageItemWithTime {
                        key: k.clone(),
                        name,
                        target_time_label,
                    }
                })
                .collect()
        };

        let budgeted_start = fit_600g_starting_pack(&self.start_items, db);
        let start = map_stage(&budgeted_start, StageKind::Start, &mut prev_min);
        let early = map_stage(&self.early_items, StageKind::Early, &mut prev_min);
        let mid = map_stage(&self.mid_items, StageKind::Mid, &mut prev_min);
        let late = map_stage(&self.late_items, StageKind::Late, &mut prev_min);
        (start, early, mid, late)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageKind {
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
    pub vs_label: String,
    pub target_time_label: String,
}

#[derive(Debug, Clone)]
pub struct EnemyCounterAdvice {
    pub item_key: String,
    pub vs_hero: String,
    #[allow(dead_code)]
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct EnemyThreatCard {
    pub hero_key: String,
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
    pub fn from_state(
        state: &NormalizedGameState,
        has_boots: bool,
        owns_major_core: bool,
    ) -> Self {
        let clock_sec = state.map.clock_time;
        let hero_level = state.hero.level;
        let phase = state.phase();
        // Once the player spawns on the fountain (hero_level >= 1 in PreGame/InProgress),
        // hide starting consumables and transition immediately into main-game items.
        let spawned_on_fountain =
            hero_level >= 1 && matches!(phase, MatchPhase::PreGame | MatchPhase::InProgress);

        if clock_sec >= 1620 || hero_level >= 18 {
            Self::Late
        } else if clock_sec >= 720 || hero_level >= 11 || (has_boots && owns_major_core) {
            Self::Mid
        } else if spawned_on_fountain || clock_sec >= 90 || hero_level >= 3 || has_boots {
            Self::Early
        } else {
            Self::Start
        }
    }

    #[allow(dead_code)]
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

#[derive(Debug, Clone, Default)]
pub struct FocusTargetChip {
    pub hero_key: String,
    pub hero_name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct FocusPriorityAdvice {
    pub primary: Vec<FocusTargetChip>,
    pub avoid: Vec<FocusTargetChip>,
    pub primary_targets: Vec<String>,
    pub avoid_first: Vec<String>,
    pub summary: String,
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
    pub focus_priority: FocusPriorityAdvice,
    pub counter_advices: Vec<EnemyCounterAdvice>,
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
        .chain(state.stash_items.iter())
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
    let stage = MatchBuildStage::from_state(state, has_boots, owns_major_core);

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

    // 2. Analyze 5 enemy + 4 ally matchups (taking current hero kit, owned items & clock into account)
    let tactical = evaluate_5v5_tactics(
        role,
        &hero_key,
        hero_ranged,
        &ally_keys,
        &enemy_keys,
        &owned_keys,
        clock,
        db,
    );

    // 3. Build stage-adapted Core Path so recommendations change across Start / Early / Mid / Late
    let mut core_candidates: Vec<(String, i32, String, bool)> = Vec::new();

    match stage {
        MatchBuildStage::Start => {
            // Before spawning on the fountain, show STRICTLY 600g starting items adapted to enemy draft picks.
            let adapted = adapt_starting_pack_for_enemies(
                &base_start,
                &hero_key,
                hero_ranged,
                role,
                &enemy_keys,
                db,
            );
            for (idx, (k, reason)) in adapted.into_iter().take(5).enumerate() {
                push_unique(
                    &mut core_candidates,
                    &k,
                    96 - idx as i32 * 4,
                    reason,
                    false,
                );
            }
        }
        MatchBuildStage::Early => {
            for (idx, k) in base_early
                .iter()
                .filter(|k| !is_starting_consumable(k))
                .take(3)
                .enumerate()
            {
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

    // Keep core items strictly as the hero's real stage progression.
    // All reactive counter items against specific enemy heroes go into `situational_raw`
    // (rendered under a ★ star above the main build, without altering the main core build).
    let mut situational_raw: Vec<(String, i32, String, String)> = Vec::new();
    for adj in &tactical.item_boosts {
        if let Some(existing) = core_candidates.iter_mut().find(|(k, _, _, _)| *k == adj.item_key) {
            existing.2 = adj.reason.clone();
        } else if !situational_raw.iter().any(|(k, _, _, _)| *k == adj.item_key) {
            situational_raw.push((
                adj.item_key.clone(),
                80 + adj.bonus,
                adj.reason.clone(),
                adj.vs_hero.clone(),
            ));
        }
    }

    let mut core_path: Vec<RecommendedItem> = Vec::new();
    let mut prev_min = match stage {
        MatchBuildStage::Start => 0,
        MatchBuildStage::Early => 1,
        MatchBuildStage::Mid => 10,
        MatchBuildStage::Late => 23,
    };
    let mut filtered_core: Vec<_> = core_candidates
        .into_iter()
        .filter(|(k, _, _, _)| !(has_boots && is_upgraded_boots(k) && !is_owned_equivalent(k, &owned_keys)))
        .filter(|(k, _, _, _)| stage == MatchBuildStage::Start || !is_starting_consumable(k))
        .collect();

    // Sort active unowned stage items first BEFORE computing stage minutes so timings never invert left-to-right.
    filtered_core.sort_by(|a, b| {
        let a_own = is_owned_equivalent(&a.0, &owned_keys);
        let b_own = is_owned_equivalent(&b.0, &owned_keys);
        match (a_own, b_own) {
            (false, true) => std::cmp::Ordering::Less,
            (true, false) => std::cmp::Ordering::Greater,
            _ => b.1.cmp(&a.1),
        }
    });
    filtered_core.truncate(6);

    for (idx, (k, prio, reason, _is_counter)) in filtered_core.into_iter().enumerate() {
        let cost = db.item_cost(&k);
        let owned = is_owned_equivalent(&k, &owned_keys);
        let sk = infer_stage_kind(stage, &k, cost);
        let target_min = estimate_live_item_minute(
            &k,
            cost,
            role,
            sk,
            idx,
            &mut prev_min,
            clock,
            state.player.gold,
            state.player.gpm,
            owned,
        );
        let target_label = format_target_minute(sk, target_min);
        core_path.push(to_rec_item(
            k,
            prio,
            reason,
            String::new(),
            target_label,
            &owned_keys,
            db,
        ));
    }

    let mut sit_prev = (clock.max(600) / 60).max(12);
    let mut situational: Vec<RecommendedItem> = situational_raw
        .into_iter()
        .enumerate()
        .map(|(idx, (k, prio, reason, vs_label))| {
            let cost = db.item_cost(&k);
            let owned = is_owned_equivalent(&k, &owned_keys);
            let sk = if cost < 1200 { StageKind::Early } else { StageKind::Mid };
            let target_min = estimate_live_item_minute(
                &k,
                cost,
                role,
                sk,
                idx,
                &mut sit_prev,
                clock,
                state.player.gold,
                state.player.gpm,
                owned,
            );
            let target_label = format_target_minute(sk, target_min);
            to_rec_item(k, prio, reason, vs_label, target_label, &owned_keys, db)
        })
        .collect();
    situational.sort_by(|a, b| b.priority.cmp(&a.priority));
    situational.truncate(4);

    // #1 Next Item = highest-priority unowned item from the hero's core progression
    let next_item = core_path
        .iter()
        .filter(|it| {
            !it.owned
                && match stage {
                    MatchBuildStage::Start => it.cost >= 50 || it.cost == 0,
                    MatchBuildStage::Early => it.cost >= 450 || it.cost == 0,
                    _ => it.cost >= 1300,
                }
        })
        .max_by_key(|it| it.priority)
        .cloned();

    let board_threats = build_board_threat_cards_for_matchup(&hero_key, &enemy_keys);
    let focus_priority = build_focus_priority_advice_for(&hero_key, role, &enemy_keys);
    let counter_advices: Vec<EnemyCounterAdvice> = tactical
        .counter_advices
        .into_iter()
        .filter(|c| !is_owned_equivalent(&c.item_key, &owned_keys))
        .collect();

    LiveBuildPlan {
        stage,
        source_label,
        next_item,
        core_path,
        situational,
        matchup_notes: tactical.notes,
        board_threats,
        focus_priority,
        counter_advices,
    }
}

/// Computes concise 3-second teamfight focus priority ("who to burst/lock first" & "who NOT to focus first")
/// from detected/selected enemy heroes.
pub fn build_focus_priority_advice(enemies: &[String]) -> FocusPriorityAdvice {
    build_focus_priority_advice_for("", Role::Mid, enemies)
}

/// Role- and hero-aware 3-second teamfight target priority advisor.
pub fn build_focus_priority_advice_for(
    my_hero: &str,
    role: Role,
    enemies: &[String],
) -> FocusPriorityAdvice {
    if enemies.is_empty() {
        return FocusPriorityAdvice::default();
    }

    let _my_norm = normalize_hero_key(my_hero);
    let mut focus_candidates: Vec<(i32, FocusTargetChip)> = Vec::new();
    let mut avoid_candidates: Vec<(i32, FocusTargetChip)> = Vec::new();

    for raw in enemies {
        let ek = normalize_hero_key(raw);
        if ek.is_empty() {
            continue;
        }
        let name = format_hero_name(&ek);
        let (mut focus_score, mut focus_reason): (i32, &'static str) = match ek.as_str() {
            "dazzle" | "oracle" | "wisp" | "io" | "winter_wyvern" => (100, "Сейв"),
            "enigma" | "warlock" | "witch_doctor" | "phoenix" | "omniknight" => (94, "Ульт-канал"),
            "pugna" | "shadow_shaman" | "bane" | "silencer" | "rubick" => (90, "Контроль/Сейв"),
            "sniper" | "tinker" | "arc_warden" | "drow_ranger" | "muerta" => (88, "Тонкий кор"),
            "zuus" | "skywrath_mage" | "lina" | "invoker" | "leshrac" | "clinkz" => {
                (83, "Маг. берст")
            }
            "obsidian_destroyer" | "storm_spirit" | "puck" | "queenofpain" | "gyrocopter" => {
                (78, "Высокий урон")
            }
            "luna" | "terrorblade" | "shadow_demon" | "keeper_of_the_light" => (76, "Бафф/Урон"),
            _ => find_catalog_hero(&ek)
                .map(|c| match c.style {
                    BuildStyle::SupportBackline5 => (75, "Бэклайн-сейв"),
                    BuildStyle::CarryRanged => (74, "Тонкий кор"),
                    BuildStyle::MidMagicCast => (66, "Прокастер"),
                    BuildStyle::SupportRoam4 => (54, "Инициация"),
                    BuildStyle::MidTempoBottle | BuildStyle::MidRightClick => (52, "Темпо-кор"),
                    BuildStyle::CarryProc | BuildStyle::CarryIllusion => (45, "Кор-цель"),
                    BuildStyle::CarryCleave => (36, "Фронт-керри"),
                    BuildStyle::OfflaneInitiator => (20, "Инициатор"),
                    BuildStyle::OfflaneAuraTank => (8, "Жирный танк"),
                })
                .unwrap_or((40, "Приоритет")),
        };

        // Supports prioritize stopping divers & channeling threats before chasing deep backliners.
        if role.is_support() {
            match ek.as_str() {
                "enigma" | "witch_doctor" | "bane" | "crystal_maiden" | "shadow_shaman" => {
                    focus_score += 12;
                    focus_reason = "Сбей каст";
                }
                "slark" | "phantom_assassin" | "storm_spirit" | "riki" | "ember_spirit"
                | "antimage" | "weaver" => {
                    focus_score = focus_score.max(82) + 8;
                    focus_reason = "Врывается";
                }
                _ => {}
            }
        }

        if !focus_candidates.iter().any(|(_, c)| c.hero_key == ek) {
            focus_candidates.push((
                focus_score,
                FocusTargetChip {
                    hero_key: ek.clone(),
                    hero_name: name.clone(),
                    reason: focus_reason.to_string(),
                },
            ));
        }

        let (avoid_score, avoid_reason) = match ek.as_str() {
            "bristleback" => (100, "Иглы со спины"),
            "medusa" => (98, "Щит маны"),
            "abaddon" => (95, "Ульт-лечение"),
            "wraith_king" | "skeleton_king" => (92, "2-я жизнь"),
            "centaur" | "axe" => (90, "Обратка/Агр"),
            "tidehunter" => (88, "Контр-ульт"),
            "underlord" | "timbersaw" | "shredder" => (85, "Броня/Аура"),
            "spectre" | "primal_beast" | "undying" | "dragon_knight" => (78, "Впитывает урон"),
            _ => (0, ""),
        };
        if avoid_score >= 78 && !avoid_candidates.iter().any(|(_, c)| c.hero_key == ek) {
            avoid_candidates.push((
                avoid_score,
                FocusTargetChip {
                    hero_key: ek,
                    hero_name: name,
                    reason: avoid_reason.to_string(),
                },
            ));
        }
    }

    focus_candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.hero_name.cmp(&b.1.hero_name))
    });
    avoid_candidates.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.hero_name.cmp(&b.1.hero_name))
    });

    let primary: Vec<FocusTargetChip> = focus_candidates
        .into_iter()
        .filter(|(sc, _)| *sc >= 62)
        .take(2)
        .map(|(_, c)| c)
        .collect();
    let avoid: Vec<FocusTargetChip> = avoid_candidates
        .into_iter()
        .filter(|(_, c)| !primary.iter().any(|p| p.hero_key == c.hero_key))
        .take(2)
        .map(|(_, c)| c)
        .collect();

    let primary_targets: Vec<String> = primary.iter().map(|c| c.hero_name.clone()).collect();
    let avoid_first: Vec<String> = avoid.iter().map(|c| c.hero_name.clone()).collect();

    let focus_phrase = primary
        .iter()
        .map(|c| format!("{} ({})", c.hero_name, c.reason))
        .collect::<Vec<_>>()
        .join(", ");
    let avoid_phrase = avoid
        .iter()
        .map(|c| c.hero_name.clone())
        .collect::<Vec<_>>()
        .join(", ");

    let summary = match (focus_phrase.is_empty(), avoid_phrase.is_empty()) {
        (false, false) => format!("Фокус №1: {focus_phrase} · Не врывайся в {avoid_phrase}"),
        (false, true) => format!("Фокус №1: {focus_phrase}"),
        (true, false) => format!("Не сливай фокус в {avoid_phrase}"),
        (true, true) => String::new(),
    };

    FocusPriorityAdvice {
        primary,
        avoid,
        primary_targets,
        avoid_first,
        summary,
    }
}

#[cfg_attr(not(test), allow(dead_code))]
fn build_board_threat_cards(enemies: &[String]) -> Vec<EnemyThreatCard> {
    build_board_threat_cards_for_matchup("", enemies)
}

fn rubick_steal_priority(enemy: &str) -> Option<&'static str> {
    match enemy {
        "tidehunter" => Some("Украсть: Ravage"),
        "enigma" => Some("Украсть: Black Hole"),
        "magnataur" => Some("Украсть: RP"),
        "faceless_void" => Some("Украсть: Chronosphere"),
        "earthshaker" => Some("Украсть: Echo / Fissure"),
        "doom_bringer" => Some("Украсть: Doom"),
        "lion" => Some("Украсть: Finger / Hex"),
        "lina" => Some("Украсть: Laguna Blade"),
        "warlock" => Some("Украсть: Голема"),
        "kunkka" => Some("Украсть: Корабль"),
        "shredder" | "necrolyte" => Some("Украсть: Косу / Пилу"),
        "jakiro" | "invoker" => Some("Украсть: Прокаст"),
        _ => None,
    }
}

fn morphling_donor_priority(enemy: &str) -> Option<&'static str> {
    match enemy {
        "earthshaker" => Some("Донор: Тотем + Fissure"),
        "gyrocopter" => Some("Донор: Flak / Barrage"),
        "dark_willow" => Some("Донор: Форма + Контроль"),
        "alchemist" => Some("Донор: Стан + Стим"),
        "shadow_shaman" | "lion" => Some("Донор: Хекс + Стан"),
        "puck" | "storm_spirit" | "queenofpain" => Some("Донор: Мобильность"),
        "phantom_assassin" => Some("Донор: Блинк + Бафф"),
        _ => None,
    }
}

fn build_board_threat_cards_for_matchup(my_hero: &str, enemies: &[String]) -> Vec<EnemyThreatCard> {
    let mut out = Vec::new();
    for ek in enemies {
        let hero_name = format_hero_name(ek);
        let (mut title, mut tag) = match ek.as_str() {
            "necrolyte" => (format!("{hero_name}: лечится и добивает ультой"), "Vessel / BKB"),
            "lion" => (format!("{hero_name}: два оглушения и сильная ульта"), "BKB / Lotus"),
            "dazzle" => (format!("{hero_name}: не даёт врагу умереть"), "Бей первым"),
            "oracle" => (format!("{hero_name}: спасает союзника ультой"), "Бей первым"),
            "phantom_assassin" => (format!("{hero_name}: огромные криты и уклонение"), "Нужен MKB"),
            "phantom_lancer" => (format!("{hero_name}: создаёт кучу копий"), "Урон по области"),
            "bristleback" => (format!("{hero_name}: мало урона в спину и хил"), "Silver / хил-рез"),
            "legion_commander" => (format!("{hero_name}: вызывает 1 на 1 в дуэль"), "Linken's / защита"),
            "doom_bringer" => (format!("{hero_name}: выключает скиллы и лечение"), "Linken's / Lotus"),
            "pudge" => (format!("{hero_name}: притягивает крюком в толпу"), "Следи за картой"),
            "axe" => (format!("{hero_name}: заставляет бить его в броню"), "Eul's / отойди"),
            "storm_spirit" => (format!("{hero_name}: мгновенно прилетает издали"), "Orchid / BKB"),
            "zuus" => (format!("{hero_name}: бьёт молниями по всей карте"), "BKB / Pipe"),
            "skywrath_mage" => (format!("{hero_name}: запрещает магию и сжигает"), "Force / BKB"),
            "slark" => (format!("{hero_name}: убегает и быстро лечится"), "Force / Hex"),
            "huskar" => (format!("{hero_name}: очень сильно лечится в бою"), "Spirit Vessel"),
            "viper" => (format!("{hero_name}: сильно замедляет ядом"), "BKB / Force"),
            "juggernaut" => (format!("{hero_name}: неуязвим во время ульты"), "Ghost / Eul's"),
            "ursa" => (format!("{hero_name}: мгновенно рвёт вблизи"), "Ghost / Force"),
            "antimage" => (format!("{hero_name}: сжигает ману и упрыгивает"), "Контроль / BKB"),
            "enigma" => (format!("{hero_name}: стягивает всех в чёрную дыру"), "Не стой в куче"),
            "faceless_void" => (format!("{hero_name}: замораживает всех в куполе"), "Не стой в куче"),
            "magnataur" => (format!("{hero_name}: стягивает ультой и увозит"), "Не стой в куче"),
            "earthshaker" => (format!("{hero_name}: взрывной удар по толпе"), "Не стой в куче"),
            "sand_king" => (format!("{hero_name}: прячется в песке и оглушает"), "BKB / Sentry"),
            "night_stalker" => (format!("{hero_name}: очень опасен ночью"), "Держись с командой"),
            "tinker" => (format!("{hero_name}: постоянно бьёт и слепит"), "Blink / BKB"),
            "obsidian_destroyer" => (format!("{hero_name}: огромный чистый урон с руки"), "BKB / Hex"),
            "silencer" => (format!("{hero_name}: отключает магию всей команде"), "BKB / Manta"),
            "medusa" => (format!("{hero_name}: прочный щит от маны"), "Halberd / Diffus"),
            "templar_assassin" => (format!("{hero_name}: блокирует удары и бьёт сильно"), "Ghost / броня"),
            "sven" | "monkey_king" | "marci" | "kez" => (
                format!("{hero_name}: очень высокий урон с руки"),
                "Ghost / Halberd",
            ),
            "riki" | "bounty_hunter" | "clinkz" | "nyx_assassin" | "mirana" => (
                format!("{hero_name}: нападает из невидимости"),
                "Dust / Sentry",
            ),
            "naga_siren" | "chaos_knight" | "terrorblade" | "meepo" | "broodmother" => (
                format!("{hero_name}: много копий или существ"),
                "Mjollnir / AoE",
            ),
            "alchemist" | "morphling" | "life_stealer" | "abaddon" | "shredder" | "dragon_knight" => (
                format!("{hero_name}: быстро восстанавливает HP"),
                "Vessel / Skadi",
            ),
            "sniper" | "drow_ranger" | "muerta" => (
                format!("{hero_name}: больно стреляет издалека"),
                "Blink к нему",
            ),
            "batrider" | "bane" | "spirit_breaker" | "bloodseeker" => (
                format!("{hero_name}: надолго ловит одну цель"),
                "Linken's / Lotus",
            ),
            "witch_doctor" | "crystal_maiden" | "shadow_shaman" | "warlock" => (
                format!("{hero_name}: опасная ульта, нужно сбить"),
                "Оглушение / BKB",
            ),
            "leshrac" | "lina" | "invoker" | "queenofpain" | "puck" | "death_prophet" => (
                format!("{hero_name}: быстрый магический урон"),
                "BKB / Pipe",
            ),
            _ => {
                let (problem, role_tag) = find_catalog_hero(ek)
                    .map(|c| match c.style {
                        BuildStyle::CarryCleave | BuildStyle::CarryProc => {
                            ("большой урон с руки", "Ghost / броня")
                        }
                        BuildStyle::CarryIllusion => ("много копий-иллюзий", "Mjollnir / AoE"),
                        BuildStyle::CarryRanged => ("бьёт с большой дистанции", "Blink к нему"),
                        BuildStyle::MidMagicCast => ("сильный урон скиллами", "BKB / Pipe"),
                        BuildStyle::MidTempoBottle => ("быстро прыгает по линиям", "Orchid / TP"),
                        BuildStyle::MidRightClick => ("опасно бьёт с руки", "BKB / Ghost"),
                        BuildStyle::OfflaneInitiator => ("прыгает и оглушает врагов", "Держи дистанцию"),
                        BuildStyle::OfflaneAuraTank => ("очень живучий впереди", "Vessel / Skadi"),
                        BuildStyle::SupportRoam4 => ("часто нападает с других линий", "Ставь варды"),
                        BuildStyle::SupportBackline5 => ("лечит и защищает своих", "Бей первым"),
                    })
                    .unwrap_or(("сильный контроль и урон", "BKB / защита"));
                (format!("{hero_name}: {problem}"), role_tag)
            }
        };
        if my_hero == "rubick" {
            if let Some(steal) = rubick_steal_priority(ek) {
                title = format!("{hero_name}: {steal}");
                tag = "Кража спелла";
            }
        } else if my_hero == "morphling" {
            if let Some(morph) = morphling_donor_priority(ek) {
                title = format!("{hero_name}: {morph}");
                tag = "Цель Morph";
            }
        }
        out.push(EnemyThreatCard {
            hero_key: ek.clone(),
            title,
            tag: tag.to_string(),
        });
        if out.len() >= 5 {
            break;
        }
    }
    out
}

struct ItemAdjustment {
    item_key: String,
    bonus: i32,
    reason: String,
    vs_hero: String,
}

struct TacticalSummary {
    item_boosts: Vec<ItemAdjustment>,
    notes: Vec<String>,
    counter_advices: Vec<EnemyCounterAdvice>,
}

/// Returns true if this hero/role realistically builds `Bottle` (or already owns one).
pub fn hero_uses_bottle(
    hero_key: &str,
    hero_id: u32,
    role: Role,
    state: Option<&NormalizedGameState>,
) -> bool {
    if state.map(|s| s.has_item_containing("bottle")).unwrap_or(false) {
        return true;
    }
    if role != Role::Mid {
        return false;
    }
    let clean = normalize_hero_key(hero_key);
    let stages = resolve_role_build_stages(&clean, hero_id, Role::Mid, &MetaDatabase::default());
    stages.early_items.iter().any(|k| k == "bottle")
}

/// Evaluates whether a counter-item realistically fits this specific hero's kit, attack range,
/// role, and damage profile (avoiding suggestions like Silver Edge on Viper or MKB on Zeus).
fn hero_accepts_counter(
    my_hero: &str,
    role: Role,
    hero_is_ranged: bool,
    item_key: &str,
) -> bool {
    let style = find_catalog_hero(my_hero).map(|c| c.style);
    match item_key {
        "silver_edge" => {
            if role.is_support()
                || matches!(
                    my_hero,
                    "viper" | "hoodwink" | "shadow_demon" | "doom_bringer"
                )
            {
                return false;
            }
            if matches!(
                style,
                Some(
                    BuildStyle::MidMagicCast
                        | BuildStyle::OfflaneInitiator
                        | BuildStyle::OfflaneAuraTank
                        | BuildStyle::SupportRoam4
                        | BuildStyle::SupportBackline5
                )
            ) || matches!(
                my_hero,
                "storm_spirit"
                    | "void_spirit"
                    | "ember_spirit"
                    | "puck"
                    | "queenofpain"
                    | "batrider"
                    | "pangolier"
                    | "zuus"
                    | "leshrac"
                    | "tinker"
                    | "necrolyte"
                    | "death_prophet"
                    | "invoker"
                    | "obsidian_destroyer"
            ) {
                return false;
            }
            true
        }
        "monkey_king_bar" => {
            !role.is_support()
                && !matches!(style, Some(BuildStyle::MidMagicCast))
                && !matches!(
                    my_hero,
                    "zuus"
                        | "leshrac"
                        | "tinker"
                        | "puck"
                        | "necrolyte"
                        | "death_prophet"
                        | "invoker"
                        | "pugna"
                        | "skywrath_mage"
                        | "phoenix"
                        | "dark_willow"
                        | "axe"
                        | "centaur"
                        | "tidehunter"
                )
        }
        "shivas_guard" => {
            let pure_agility_carry = matches!(
                style,
                Some(
                    BuildStyle::CarryCleave
                        | BuildStyle::CarryIllusion
                        | BuildStyle::CarryRanged
                        | BuildStyle::CarryProc
                )
            ) && role == Role::Carry;
            let never_shiva_core = matches!(
                my_hero,
                "drow_ranger"
                    | "sniper"
                    | "templar_assassin"
                    | "phantom_assassin"
                    | "antimage"
                    | "slark"
                    | "juggernaut"
                    | "morphling"
                    | "luna"
                    | "muerta"
                    | "clinkz"
                    | "weaver"
                    | "nevermore"
                    | "windrunner"
            );
            !pure_agility_carry && !never_shiva_core
        }
        "skadi" => {
            !role.is_support()
                && !matches!(style, Some(BuildStyle::MidMagicCast))
                && !matches!(
                    my_hero,
                    "zuus" | "tinker" | "pugna" | "skywrath_mage" | "axe" | "centaur"
                )
        }
        "spirit_vessel" => {
            role.is_support()
                || role == Role::Offlane
                || matches!(
                    my_hero,
                    "invoker"
                        | "ember_spirit"
                        | "void_spirit"
                        | "queenofpain"
                        | "spirit_breaker"
                        | "tiny"
                        | "earthshaker"
                        | "pugna"
                        | "phoenix"
                        | "batrider"
                        | "pangolier"
                        | "night_stalker"
                        | "primal_beast"
                )
        }
        "nullifier" => {
            matches!(role, Role::Carry | Role::Mid)
                && !matches!(style, Some(BuildStyle::MidMagicCast))
                && !matches!(
                    my_hero,
                    "zuus" | "tinker" | "puck" | "necrolyte" | "invoker" | "leshrac"
                )
        }
        "abyssal_blade" | "crimson_guard" | "echo_sabre" | "bfury" => !hero_is_ranged,
        "hurricane_pike" => hero_is_ranged,
        "mage_slayer" => {
            !role.is_support()
                && !matches!(
                    my_hero,
                    "zuus" | "tinker" | "skywrath_mage" | "pugna" | "leshrac" | "necrolyte"
                )
        }
        _ => true,
    }
}

fn evaluate_5v5_tactics(
    role: Role,
    my_hero: &str,
    hero_is_ranged: bool,
    allies: &[String],
    enemies: &[String],
    owned_keys: &[String],
    clock: i32,
    _db: &MetaDatabase,
) -> TacticalSummary {
    let mut boosts = Vec::new();
    let mut notes = Vec::new();
    let mut counter_advices = Vec::new();

    if enemies.is_empty() && allies.is_empty() {
        notes.push("Пики определяются автоматически — запусти драфт или матч в Dota 2.".to_string());
        return TacticalSummary {
            item_boosts: boosts,
            notes,
            counter_advices,
        };
    }

    let magic_enemies = filter_matching(enemies, &[
        "zuus", "skywrath_mage", "lina", "leshrac", "lion", "shadow_shaman", "puck",
        "storm_spirit", "invoker", "earthshaker", "disruptor", "bane", "jakiro",
        "queenofpain", "tinker", "crystal_maiden", "rubick", "sand_king", "nyx_assassin",
        "venomancer", "death_prophet", "pugna", "obsidian_destroyer", "dark_willow", "phoenix",
    ]);
    let target_ult_enemies = filter_matching(enemies, &[
        "doom_bringer", "legion_commander", "batrider", "bane", "necrolyte", "pudge",
        "bloodseeker", "lich", "spirit_breaker", "beastmaster", "morphling", "lina",
    ]);
    let channel_combo_enemies = filter_matching(enemies, &[
        "enigma", "faceless_void", "magnataur", "witch_doctor", "crystal_maiden",
        "warlock", "shadow_shaman", "sand_king", "tidehunter", "earthshaker", "dark_seer",
    ]);
    let evasion_enemies = filter_matching(enemies, &[
        "phantom_assassin", "windrunner", "brewmaster", "arc_warden", "riki", "butterfly",
    ]);
    let heal_enemies = filter_matching(enemies, &[
        "necrolyte", "huskar", "alchemist", "morphling", "life_stealer", "bristleback",
        "oracle", "dazzle", "abaddon", "wisp", "pudge", "shredder",
        "dragon_knight", "death_prophet", "pugna", "treant", "omniknight",
        "warlock", "witch_doctor", "dawnbreaker", "phoenix",
    ]);
    let passive_enemies = filter_matching(enemies, &[
        "bristleback", "phantom_assassin", "huskar", "spectre", "shredder", "tidehunter",
        "abaddon", "dragon_knight", "enchantress",
    ]);
    let blink_call_enemies = filter_matching(enemies, &[
        "axe", "legion_commander", "ursa",
    ]);
    let illusion_enemies = filter_matching(enemies, &[
        "phantom_lancer", "naga_siren", "chaos_knight", "terrorblade", "meepo",
        "broodmother", "lycan", "chen", "furion", "visage", "enigma",
    ]);
    let elusive_enemies = filter_matching(enemies, &[
        "storm_spirit", "ember_spirit", "puck", "weaver", "antimage", "queenofpain",
        "slark", "pangolier", "void_spirit", "kez", "mirana",
    ]);
    let invis_enemies = filter_matching(enemies, &[
        "riki", "bounty_hunter", "clinkz", "nyx_assassin", "weaver", "mirana", "treant", "invoker",
    ]);
    let phys_burst_enemies = filter_matching(enemies, &[
        "phantom_assassin", "sven", "ursa", "templar_assassin", "clinkz", "slark",
        "juggernaut", "troll_warlord", "drow_ranger", "monkey_king", "marci", "kez", "muerta", "sniper",
    ]);
    let mana_silence_enemies = filter_matching(enemies, &[
        "antimage", "silencer", "skywrath_mage", "drow_ranger", "nyx_assassin",
        "obsidian_destroyer", "night_stalker", "death_prophet", "puck",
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
        let vs = format!("vs {}", format_hero_name(&magic_enemies[0]));
        if !role.is_support() {
            boosts.push(ItemAdjustment {
                item_key: "black_king_bar".to_string(),
                bonus: 28,
                reason: format!("Защита от контроля и магии ({names})"),
                vs_hero: vs.clone(),
            });
        } else {
            boosts.push(ItemAdjustment {
                item_key: "glimmer_cape".to_string(),
                bonus: 22,
                reason: format!("Сейв команды от маг-прокаста ({names})"),
                vs_hero: vs.clone(),
            });
        }
        if role == Role::Offlane && ally_saves.is_empty() {
            boosts.push(ItemAdjustment {
                item_key: "pipe".to_string(),
                bonus: 25,
                reason: format!("Щит команде от магии ({names})"),
                vs_hero: vs,
            });
        }
        notes.push(format!("Много маг-урона/контроля у врагов: {names}."));
    }

    // 2. Targeted Ultimates / Single-target Disables
    if !target_ult_enemies.is_empty() {
        let names = join_names(&target_ult_enemies);
        let vs = format!("vs {}", format_hero_name(&target_ult_enemies[0]));
        if !role.is_support() {
            boosts.push(ItemAdjustment {
                item_key: "sphere".to_string(),
                bonus: 22,
                reason: format!("Блокирует ключевой ульт ({names})"),
                vs_hero: vs.clone(),
            });
        }
        if role == Role::Offlane || role.is_support() {
            let bonus = if ally_saves.is_empty() { 26 } else { 18 };
            boosts.push(ItemAdjustment {
                item_key: "lotus_orb".to_string(),
                bonus,
                reason: format!("Снимает и отражает направленный контроль ({names})"),
                vs_hero: vs,
            });
        }
    }

    // 3. Evasion Counter (only for heroes that right-click!)
    if !evasion_enemies.is_empty() && hero_accepts_counter(my_hero, role, hero_is_ranged, "monkey_king_bar") {
        let names = join_names(&evasion_enemies);
        let first_enemy = format_hero_name(&evasion_enemies[0]);
        let vs = format!("vs {first_enemy}");
        boosts.push(ItemAdjustment {
            item_key: "monkey_king_bar".to_string(),
            bonus: 28,
            reason: format!("True Strike против промахов ({names})"),
            vs_hero: vs.clone(),
        });
        counter_advices.push(EnemyCounterAdvice {
            item_key: "monkey_king_bar".to_string(),
            vs_hero: vs,
            message: format!("Собери MKB против {first_enemy} — у него много уклонения"),
        });
        notes.push(format!("Против уклонения ({names}) планируй MKB или Bloodthorn."));
    } else if !evasion_enemies.is_empty() && matches!(role, Role::Mid | Role::Offlane) {
        let first_enemy = format_hero_name(&evasion_enemies[0]);
        let vs = format!("vs {first_enemy}");
        let magic_opt = if evasion_enemies.iter().any(|e| e == "windrunner") && hero_accepts_counter(my_hero, role, hero_is_ranged, "cyclone") {
            "cyclone"
        } else {
            "sheepstick"
        };
        boosts.push(ItemAdjustment {
            item_key: magic_opt.to_string(),
            bonus: 22,
            reason: format!("Контроль/диспел вместо райтклика против {first_enemy}"),
            vs_hero: vs,
        });
    }

    // 4. Healing / Regen Counter (matched to hero's actual build archetype + game clock)
    if !heal_enemies.is_empty() {
        let names = join_names(&heal_enemies);
        let first_enemy = format_hero_name(&heal_enemies[0]);
        let vs = format!("vs {first_enemy}");
        let is_late = clock >= 1800;
        if hero_accepts_counter(my_hero, role, hero_is_ranged, "spirit_vessel")
            && !is_late
            && !is_owned_equivalent("shivas_guard", owned_keys)
        {
            boosts.push(ItemAdjustment {
                item_key: "spirit_vessel".to_string(),
                bonus: 28,
                reason: format!("Режет лечение против {first_enemy}"),
                vs_hero: vs.clone(),
            });
            counter_advices.push(EnemyCounterAdvice {
                item_key: "spirit_vessel".to_string(),
                vs_hero: vs,
                message: format!("Собери Spirit Vessel против {first_enemy} — у него много лечения"),
            });
        } else if hero_accepts_counter(my_hero, role, hero_is_ranged, "skadi")
            && (role == Role::Carry || matches!(my_hero, "viper" | "nevermore" | "sniper" | "lina" | "windrunner" | "templar_assassin" | "clinkz" | "drow_ranger"))
        {
            boosts.push(ItemAdjustment {
                item_key: "skadi".to_string(),
                bonus: 24,
                reason: format!("Срезает реген и скорость ({names})"),
                vs_hero: vs.clone(),
            });
            counter_advices.push(EnemyCounterAdvice {
                item_key: "skadi".to_string(),
                vs_hero: vs,
                message: format!("Собери Skadi против {first_enemy} — срезает его лечение"),
            });
        } else if hero_accepts_counter(my_hero, role, hero_is_ranged, "shivas_guard") {
            boosts.push(ItemAdjustment {
                item_key: "shivas_guard".to_string(),
                bonus: 24,
                reason: format!("Снижает лечение и физ-урон по площади ({names})"),
                vs_hero: vs.clone(),
            });
            counter_advices.push(EnemyCounterAdvice {
                item_key: "shivas_guard".to_string(),
                vs_hero: vs,
                message: format!("Собери Shiva's Guard против {first_enemy} — режет лечение и хил"),
            });
        }
    }

    // 5. Passive Break (ONLY for right-click heroes without built-in Break, never Viper or casters!)
    if !passive_enemies.is_empty() && hero_accepts_counter(my_hero, role, hero_is_ranged, "silver_edge") {
        let names = join_names(&passive_enemies);
        let first_enemy = format_hero_name(&passive_enemies[0]);
        let vs = format!("vs {first_enemy}");
        boosts.push(ItemAdjustment {
            item_key: "silver_edge".to_string(),
            bonus: 24,
            reason: format!("Отключает пассивки ({names})"),
            vs_hero: vs.clone(),
        });
        counter_advices.push(EnemyCounterAdvice {
            item_key: "silver_edge".to_string(),
            vs_hero: vs,
            message: format!("Собери Silver Edge против {first_enemy} — отключает его пассивку"),
        });
    }

    // 5c. Blink Call / Duel / Ursa burst counter (use saves/kite instead of pointless Silver Edge)
    if !blink_call_enemies.is_empty() {
        let first_enemy = format_hero_name(&blink_call_enemies[0]);
        let vs = format!("vs {first_enemy}");
        let counter_key = if role.is_support() {
            "force_staff"
        } else if hero_is_ranged && matches!(role, Role::Carry | Role::Mid) {
            "hurricane_pike"
        } else if role == Role::Mid {
            "cyclone"
        } else {
            "heavens_halberd"
        };
        if hero_accepts_counter(my_hero, role, hero_is_ranged, counter_key) {
            let reason = match counter_key {
                "hurricane_pike" | "force_staff" => format!("Разрыв дистанции от {first_enemy}"),
                "cyclone" => format!("Сейв/поднятие от прыжка {first_enemy}"),
                _ => format!("Защита от физического врыва {first_enemy}"),
            };
            boosts.push(ItemAdjustment {
                item_key: counter_key.to_string(),
                bonus: 20,
                reason,
                vs_hero: vs,
            });
        }
    }

    // 5b. Invisibility Detection
    if !invis_enemies.is_empty() {
        let names = join_names(&invis_enemies);
        let first_enemy = format_hero_name(&invis_enemies[0]);
        let vs = format!("vs {first_enemy}");
        boosts.push(ItemAdjustment {
            item_key: "dust".to_string(),
            bonus: 24,
            reason: format!("Просвет невидимости ({names})"),
            vs_hero: vs.clone(),
        });
        counter_advices.push(EnemyCounterAdvice {
            item_key: "dust".to_string(),
            vs_hero: vs,
            message: format!("Носи Dust / Sentry против {first_enemy} — у него невидимость"),
        });
    }

    // 6. Illusions / Summons
    if !illusion_enemies.is_empty() {
        let names = join_names(&illusion_enemies);
        let vs = format!("vs {}", format_hero_name(&illusion_enemies[0]));
        if matches!(role, Role::Carry | Role::Mid) {
            boosts.push(ItemAdjustment {
                item_key: "mjollnir".to_string(),
                bonus: 24,
                reason: format!("Быстрая зачистка иллюзий ({names})"),
                vs_hero: vs,
            });
        } else if role == Role::Offlane {
            boosts.push(ItemAdjustment {
                item_key: "crimson_guard".to_string(),
                bonus: 24,
                reason: format!("Блок урона иллюзий/саммонов для команды ({names})"),
                vs_hero: vs,
            });
        }
    }

    // 7. Elusive Enemies vs Allied Lockdown Gap
    if !elusive_enemies.is_empty() {
        let names = join_names(&elusive_enemies);
        let vs = format!("vs {}", format_hero_name(&elusive_enemies[0]));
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
            format!("Нужен контроль/фиксация против {names}")
        } else {
            format!("Фиксация мобильных целей ({names})")
        };
        boosts.push(ItemAdjustment {
            item_key: key.to_string(),
            bonus,
            reason,
            vs_hero: vs,
        });
        if lack_cc {
            notes.push(format!("В союзном драфте мало контроля, а у врагов есть {names}."));
        }
    }

    // 8. Physical Burst vs Squishy / Missing Ally Saves
    if !phys_burst_enemies.is_empty() {
        let names = join_names(&phys_burst_enemies);
        let vs = format!("vs {}", format_hero_name(&phys_burst_enemies[0]));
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
                vs_hero: vs,
            });
        } else if role == Role::Offlane && ally_melee_cores.len() >= 1 {
            boosts.push(ItemAdjustment {
                item_key: "assault".to_string(),
                bonus: 18,
                reason: format!("Броня и аура для союзных коров против {names}"),
                vs_hero: vs,
            });
        }
    }

    // 8b. Channeled / Teamfight Combo Threats
    if !channel_combo_enemies.is_empty() {
        let names = join_names(&channel_combo_enemies);
        let vs = format!("vs {}", format_hero_name(&channel_combo_enemies[0]));
        notes.push(format!(
            "Проблема в тимфайтах — {names}: держите дистанцию и оставляйте сбивку каста / Aeon Disk."
        ));
        if role.is_support() {
            boosts.push(ItemAdjustment {
                item_key: "cyclone".to_string(),
                bonus: 18,
                reason: format!("Сбивка/сейв против тимфайта ({names})"),
                vs_hero: vs,
            });
        }
    }

    // 8c. Silence & Mana Burn Threats
    if !mana_silence_enemies.is_empty() {
        let names = join_names(&mana_silence_enemies);
        let vs = format!("vs {}", format_hero_name(&mana_silence_enemies[0]));
        notes.push(format!(
            "Проблема с безмолвием/маной ({names}): нужен диспел (Manta / BKB / Lotus / Eul)."
        ));
        if role == Role::Carry {
            boosts.push(ItemAdjustment {
                item_key: "manta".to_string(),
                bonus: 20,
                reason: format!("Снятие безмолвия и контроля ({names})"),
                vs_hero: vs,
            });
        } else if role == Role::Mid {
            boosts.push(ItemAdjustment {
                item_key: "cyclone".to_string(),
                bonus: 18,
                reason: format!("Снятие безмолвия ({names})"),
                vs_hero: vs,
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
                vs_hero: "Темп".to_string(),
            });
        }
    }
    if !ally_minus_armor.is_empty() && role == Role::Carry {
        let names = join_names(&ally_minus_armor);
        notes.push(format!(
            "Отличная синергия с минус-бронёй союзников ({names}) — физ-предметы бьют сильнее."
        ));
    }

    boosts.retain(|adj| {
        hero_accepts_counter(my_hero, role, hero_is_ranged, &adj.item_key)
            && !is_owned_equivalent(&adj.item_key, owned_keys)
    });
    counter_advices.retain(|adv| {
        hero_accepts_counter(my_hero, role, hero_is_ranged, &adv.item_key)
            && !is_owned_equivalent(&adv.item_key, owned_keys)
    });

    TacticalSummary {
        item_boosts: boosts,
        notes,
        counter_advices,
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

fn to_rec_item(
    key: String,
    priority: i32,
    reason: String,
    vs_label: String,
    target_time_label: String,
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
        vs_label,
        target_time_label,
    }
}

fn is_starting_consumable(key: &str) -> bool {
    matches!(
        key,
        "tango"
            | "flask"
            | "clarity"
            | "faerie_fire"
            | "enchanted_mango"
            | "branches"
            | "quelling_blade"
            | "blood_grenade"
            | "circlet"
            | "gauntlets"
            | "slippers"
            | "mantle"
            | "ring_of_protection"
            | "orb_of_venom"
            | "blight_stone"
            | "magic_stick"
            | "wind_lace"
            | "ward_observer"
            | "ward_sentry"
            | "ward_dispenser"
            | "smoke_of_deceit"
    )
}

fn role_expected_gpm(role: Role) -> f32 {
    match role {
        Role::Carry => 560.0,
        Role::Mid => 530.0,
        Role::Offlane => 440.0,
        Role::Support4 => 320.0,
        Role::Support5 => 270.0,
    }
}

fn infer_stage_kind(stage: MatchBuildStage, key: &str, cost: i32) -> StageKind {
    match stage {
        MatchBuildStage::Start => {
            if is_starting_consumable(key) || cost < 400 {
                StageKind::Start
            } else {
                StageKind::Early
            }
        }
        MatchBuildStage::Early => {
            if is_upgraded_boots(key) || cost < 1900 {
                StageKind::Early
            } else {
                StageKind::Mid
            }
        }
        MatchBuildStage::Mid => {
            if is_upgraded_boots(key) && key != "travel_boots" && key != "guardian_greaves" && key != "boots_of_bearing" {
                StageKind::Early
            } else if cost >= 5100 {
                StageKind::Late
            } else {
                StageKind::Mid
            }
        }
        MatchBuildStage::Late => StageKind::Late,
    }
}

/// Fits starting items strictly inside Dota 2's 600-gold starting budget.
pub fn fit_600g_starting_pack(candidates: &[String], db: &MetaDatabase) -> Vec<String> {
    let mut budget = 600_i32;
    let mut out = Vec::new();
    for k in candidates {
        let cost = db.item_cost(k);
        if cost <= budget {
            budget -= cost;
            out.push(k.clone());
        }
        if out.len() >= 5 {
            break;
        }
    }
    if out.is_empty() && !candidates.is_empty() {
        out.push(candidates[0].clone());
    }
    out
}

fn sanitize_starting_items(
    raw: Vec<String>,
    hero_key: &str,
    hero_ranged: bool,
    role: Role,
    db: &MetaDatabase,
) -> Vec<String> {
    let mut clean: Vec<String> = Vec::new();
    for k in raw {
        if !item_valid_for_hero_role(&k, hero_key, hero_ranged, role, StageKind::Start, db) {
            continue;
        }
        if k == "branches" {
            if clean.iter().filter(|x| x.as_str() == "branches").count() >= 2 {
                continue;
            }
        } else if clean.iter().any(|x| x == &k) {
            continue;
        }
        clean.push(k);
    }

    if !clean.iter().any(|k| k == "tango") {
        clean.insert(0, "tango".to_string());
    }
    let keep_qb = !hero_ranged
        && matches!(role, Role::Carry | Role::Offlane)
        && !clean.iter().any(|k| k == "quelling_blade");
    if keep_qb {
        clean.insert(0, "quelling_blade".to_string());
    }

    // Reserve ~170-220g for rapid Bottle mids that intentionally buy light starting stats
    let save_for_bottle = role == Role::Mid
        && !clean.iter().any(|k| k == "magic_stick")
        && matches!(
            hero_key,
            "storm_spirit"
                | "puck"
                | "queenofpain"
                | "void_spirit"
                | "ember_spirit"
                | "zuus"
                | "tinker"
                | "leshrac"
                | "nevermore"
                | "lina"
                | "kunkka"
                | "pangolier"
                | "tiny"
        );
    let target_budget = if save_for_bottle { 430 } else { 580 };
    let current_spend = |items: &[String]| -> i32 { items.iter().map(|k| db.item_cost(k)).sum() };

    let role_fillers: &[&str] = if role.is_support() {
        &["ward_sentry", "clarity", "enchanted_mango", "branches"]
    } else if role == Role::Mid {
        &["faerie_fire", "branches", "circlet"]
    } else if hero_ranged {
        &["slippers", "circlet", "branches", "faerie_fire"]
    } else {
        &["gauntlets", "circlet", "branches", "faerie_fire"]
    };
    for &f in role_fillers {
        if clean.len() >= 5 || current_spend(&clean) >= target_budget {
            break;
        }
        if !clean.iter().any(|k| k == f)
            && item_valid_for_hero_role(f, hero_key, hero_ranged, role, StageKind::Start, db)
            && current_spend(&clean) + db.item_cost(f) <= 600
        {
            clean.push(f.to_string());
        }
    }

    fit_600g_starting_pack(&clean, db)
}

/// Tailors the 600g starting buy to enemy draft picks while preserving each hero's starter identity.
pub fn adapt_starting_pack_for_enemies(
    base_start: &[String],
    hero_key: &str,
    hero_ranged: bool,
    role: Role,
    enemies: &[String],
    db: &MetaDatabase,
) -> Vec<(String, &'static str)> {
    let clean_base = sanitize_starting_items(base_start.to_vec(), hero_key, hero_ranged, role, db);
    let enemy_keys: Vec<String> = enemies.iter().map(|e| normalize_hero_key(e)).collect();

    // Only strict lane spell spammers mandate an immediate starting Magic Stick over core stat starters.
    let spammer = enemy_keys.iter().find(|k| {
        matches!(
            k.as_str(),
            "zuus"
                | "bristleback"
                | "skywrath_mage"
                | "batrider"
                | "undying"
                | "necrolyte"
                | "pugna"
                | "leshrac"
                | "phantom_assassin"
        )
    });
    let invis = enemy_keys.iter().find(|k| {
        matches!(
            k.as_str(),
            "riki"
                | "bounty_hunter"
                | "nyx_assassin"
                | "clinkz"
                | "weaver"
                | "treant"
                | "mirana"
                | "hoodwink"
                | "sand_king"
        )
    });
    let phys_shred = enemy_keys.iter().find(|k| {
        matches!(
            k.as_str(),
            "slardar"
                | "templar_assassin"
                | "dazzle"
                | "nevermore"
                | "snapfire"
                | "windrunner"
                | "sniper"
                | "ursa"
                | "monkey_king"
                | "sven"
                | "kez"
        )
    });
    let heavy_slow = enemy_keys.iter().find(|k| {
        matches!(
            k.as_str(),
            "venomancer" | "viper" | "drow_ranger" | "razor" | "jakiro" | "crystal_maiden" | "lich"
        )
    });

    let mut ordered: Vec<(String, &'static str)> = Vec::new();
    let push_item = |list: &mut Vec<(String, &'static str)>, key: &str, reason: &'static str| {
        if !item_valid_for_hero_role(key, hero_key, hero_ranged, role, StageKind::Start, db) {
            return;
        }
        if key == "branches" {
            if list.iter().filter(|(x, _)| x == "branches").count() >= 2 {
                return;
            }
        } else if list.iter().any(|(x, _)| x == key) {
            return;
        }
        list.push((key.to_string(), reason));
    };

    // Preserve essential farming/regen anchors first, while keeping Magic Stick guaranteed inside 600g vs heavy lane spammers.
    if clean_base.iter().any(|k| k == "quelling_blade") {
        push_item(&mut ordered, "quelling_blade", "Начальный закуп (добивание крипов)");
    }
    push_item(&mut ordered, "tango", "Начальный закуп (реген на линии)");

    if role.is_support() && invis.is_some() {
        push_item(&mut ordered, "ward_sentry", "Сентри против инвиза врага");
    }
    if role.is_support() && clean_base.iter().any(|k| k == "blood_grenade") {
        push_item(&mut ordered, "blood_grenade", "Начальный закуп (размен и килл)");
    }

    if spammer.is_some() {
        push_item(&mut ordered, "magic_stick", "Стики против частого спама скиллами");
        for k in clean_base {
            if matches!(k.as_str(), "branches" | "circlet" | "magic_stick") {
                push_item(&mut ordered, &k, "Начальный закуп (бюджет 600 з.)");
            } else {
                // Signature item stays right behind essential Stick so both fit cleanly into 600g where budget allows.
                let pos = ordered
                    .iter()
                    .position(|(ok, _)| ok == "branches" || ok == "circlet")
                    .unwrap_or(ordered.len());
                if item_valid_for_hero_role(&k, hero_key, hero_ranged, role, StageKind::Start, db)
                    && !ordered.iter().any(|(ok, _)| ok == &k)
                {
                    ordered.insert(pos, (k, "Профильный старт под героя"));
                }
            }
        }
    } else {
        let mut deferred_generic: Vec<String> = Vec::new();
        for k in clean_base {
            if matches!(k.as_str(), "branches" | "circlet" | "magic_stick") {
                deferred_generic.push(k);
            } else {
                push_item(&mut ordered, &k, "Профильный старт под героя");
            }
        }

        if phys_shred.is_some() && (role == Role::Offlane || role.is_support()) {
            push_item(&mut ordered, "ring_of_protection", "Броня против высокого физ-урона");
        } else if heavy_slow.is_some() && role.is_support() {
            push_item(&mut ordered, "wind_lace", "Скорость бега против замедлений");
        }

        for k in deferred_generic {
            push_item(&mut ordered, &k, "Начальный закуп (бюджет 600 з.)");
        }
    }

    // Fit strictly within 600 gold while preserving 5 slots max.
    let mut budget = 600_i32;
    let mut final_pack = Vec::new();
    for (k, reason) in ordered {
        let cost = db.item_cost(&k);
        if cost <= budget {
            budget -= cost;
            final_pack.push((k, reason));
        }
        if final_pack.len() >= 5 {
            break;
        }
    }
    if final_pack.is_empty() {
        final_pack.push(("tango".to_string(), "Начальный закуп (бюджет 600 з.)"));
    }
    final_pack
}

/// Evaluates leftover gold on the fountain before 0:00 (after starter buy) and recommends
/// either buying an efficient lane item or saving for a key timing item (e.g. Bottle).
pub fn evaluate_starting_gold_advice(
    state: &NormalizedGameState,
    role: Role,
    enemies: &[String],
) -> Option<String> {
    if state.phase() != MatchPhase::PreGame || !state.hero.alive || state.hero.level <= 0 {
        return None;
    }
    let clock = state.map.clock_time;
    if clock > 15 {
        return None;
    }
    if state.main_items.is_empty() && clock < -40 {
        return None;
    }

    let gold = state.player.gold;
    if !(50..=520).contains(&gold) {
        return None;
    }

    let has_stick = state.has_item_containing("magic_stick") || state.has_item_containing("magic_wand");
    let has_quelling = state.has_item_containing("quelling_blade");
    let has_tango = state.has_item_containing("tango");
    let has_circlet = state.has_item_containing("circlet");
    let has_grenade = state.has_item_containing("blood_grenade");
    let has_sentry = state.has_item_containing("ward_sentry") || state.has_item_containing("ward_dispenser");
    let hero_ranged = is_ranged_hero(&normalize_hero_key(&state.hero.name));
    let spam_enemy = enemies.iter().any(|e| {
        matches!(
            normalize_hero_key(e).as_str(),
            "zuus"
                | "bristleback"
                | "skywrath_mage"
                | "batrider"
                | "phantom_assassin"
                | "lina"
                | "puck"
                | "storm_spirit"
                | "necrolyte"
                | "pugna"
                | "undying"
        )
    });

    let hero_key_norm = normalize_hero_key(&state.hero.name);
    let uses_bottle = hero_uses_bottle(&hero_key_norm, state.hero.id, role, Some(state));
    if role == Role::Mid && uses_bottle && gold >= 200 && !state.has_item_containing("bottle") {
        return Some(format!(
            "Осталось {gold} золота — придержи на быстрый Bottle после первых двух пачек!"
        ));
    }
    if gold >= 200 && !has_stick && (spam_enemy || !role.is_support()) {
        return Some(format!(
            "Осталось {gold} золота — докупи Magic Stick, на линии он быстро окупится!"
        ));
    }
    if !hero_ranged && !role.is_support() && gold >= 100 && !has_quelling {
        return Some(format!(
            "Осталось {gold} золота — докупи Quelling Blade для уверенного добивания крипов!"
        ));
    }
    if role.is_support() && gold >= 50 && (!has_grenade || !has_sentry) {
        return Some(format!(
            "Осталось {gold} золота — докупи Blood Grenade или Sentry на линию!"
        ));
    }
    if !role.is_support() && gold >= 155 && !has_circlet {
        return Some(format!(
            "Осталось {gold} золота — докупи Circlet на статы или придержи на быстрый сапог!"
        ));
    }
    if gold >= 90 && !has_tango {
        return Some(format!(
            "Осталось {gold} золота — обязательно возьми Tango, чтобы не просесть по регену!"
        ));
    }
    if gold >= 110 {
        return Some(format!(
            "Осталось {gold} золота — можешь придержать их на быстрый сапог или Magic Wand!"
        ));
    }
    if gold >= 65 {
        return Some(format!(
            "Осталось {gold} золота — докупи Faerie Fire или ветку на статы для лайнинга!"
        ));
    }
    Some(format!(
        "Осталось {gold} золота — возьми Iron Branch или Clarity под старт линии!"
    ))
}

fn estimate_stage_item_minute(
    key: &str,
    cost: i32,
    role: Role,
    kind: StageKind,
    idx: usize,
    prev_min: &mut i32,
) -> i32 {
    let est = match kind {
        StageKind::Start => 0,
        StageKind::Early => {
            let base = match key {
                "bottle" => 2,
                "magic_wand" => 3,
                "wraith_band" | "bracer" | "null_talisman" | "orb_of_corrosion" => 4,
                "tranquil_boots" => 5,
                "power_treads" | "phase_boots" | "arcane_boots" => 6,
                "soul_ring" | "urn_of_shadows" => 6,
                "falcon_blade" => 7,
                "hand_of_midas" | "armlet" | "mask_of_madness" | "vladmir" => 9,
                "travel_boots" => 10,
                _ => {
                    let gpm = role_expected_gpm(role) * 0.72;
                    ((cost.max(450) as f32 / gpm) + 2.0 + idx as f32 * 1.3).round() as i32
                }
            };
            let clamped = base.max((*prev_min + 1).min(8)).clamp(2, 10);
            *prev_min = clamped;
            clamped
        }
        StageKind::Mid => {
            if key == "aghanims_shard" {
                let m = (*prev_min + 1).clamp(16, 20);
                *prev_min = m;
                return m;
            }
            let base = match key {
                "blink" | "blade_mail" | "glimmer_cape" | "force_staff" | "aether_lens"
                | "solar_crest" | "holy_locket" | "dragon_lance" | "witch_blade"
                | "echo_sabre" | "diffusal_blade" | "rod_of_atos" | "maelstrom"
                | "phylactery" | "cyclone" => {
                    if role.is_support() {
                        13 + (idx as i32 * 3)
                    } else {
                        11 + (idx as i32 * 3)
                    }
                }
                "bfury" | "desolator" | "orchid" | "spirit_vessel" | "pipe"
                | "crimson_guard" | "mage_slayer" => 13 + (idx as i32 * 3),
                "radiance" => 16 + (idx as i32 * 2),
                "manta" | "black_king_bar" | "sange_and_yasha" | "kaya_and_sange"
                | "yasha_and_kaya" | "harpoon" | "hurricane_pike" | "ultimate_scepter"
                | "lotus_orb" | "guardian_greaves" | "boots_of_bearing" => {
                    17 + (idx as i32 * 3)
                }
                _ => {
                    let gpm = role_expected_gpm(role);
                    let cost_min = (cost.max(1500) as f32 / gpm).round() as i32;
                    11 + idx as i32 * 3 + (cost_min / 2)
                }
            };
            let min_floor = if *prev_min >= 10 { *prev_min + 2 } else { 11 };
            let clamped = base.max(min_floor).clamp(11, 25);
            *prev_min = clamped;
            clamped
        }
        StageKind::Late => {
            if key == "aghanims_shard" {
                return 19;
            }
            let min_floor = (*prev_min + 3).max(25);
            let step_est = 25 + (idx as i32 * 4) + ((cost.saturating_sub(3500)) / 1400).max(0);
            let clamped = step_est.max(min_floor).clamp(24, 42);
            *prev_min = clamped;
            clamped
        }
    };
    est
}

#[allow(clippy::too_many_arguments)]
fn estimate_live_item_minute(
    key: &str,
    cost: i32,
    role: Role,
    kind: StageKind,
    idx: usize,
    prev_min: &mut i32,
    clock_sec: i32,
    gold: i32,
    live_gpm: i32,
    owned: bool,
) -> i32 {
    let nominal = estimate_stage_item_minute(key, cost, role, kind, idx, prev_min);
    if kind == StageKind::Start || owned || clock_sec <= 0 {
        return nominal;
    }
    let now_min = (clock_sec as f32) / 60.0;
    let effective_gpm = if clock_sec >= 180 && live_gpm > 120 {
        (live_gpm as f32 * 0.6 + role_expected_gpm(role) * 0.4).max(220.0)
    } else {
        role_expected_gpm(role)
    };
    let needed = (cost - gold).max(0) as f32;
    let eta = (now_min + needed / effective_gpm).ceil() as i32;
    let result = if nominal as f32 >= now_min + 0.5 {
        nominal.max(eta.min(nominal + 4))
    } else {
        eta.max(now_min.ceil() as i32 + 1)
    };
    let min_floor = if key == "aghanims_shard" { 15 } else { (*prev_min).max(1) };
    let final_min = result.max(min_floor);
    if key != "aghanims_shard" {
        *prev_min = final_min;
    }
    final_min
}

fn format_target_minute(kind: StageKind, minute: i32) -> String {
    if kind == StageKind::Start || minute <= 0 {
        "0:00".to_string()
    } else {
        format!("~{minute} мин")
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

    let (start_items, early_items, mid_items, late_items, od_situational, from_opendota) =
        if let Some(raw_pop) = raw_opt.filter(|_| !db.items_by_id.is_empty()) {
            let timings_map = db.hero_item_timings.get(&hero_id).or_else(|| {
                db.find_hero(clean_key)
                    .and_then(|mh| db.hero_item_timings.get(&mh.id))
            });
            let od_start = extract_filtered_od_items(
                &raw_pop.start_game_items,
                db,
                clean_key,
                hero_ranged,
                role,
                StageKind::Start,
                6,
            );
            let od_early = sort_od_items_by_timing(
                extract_filtered_od_items(
                    &raw_pop.early_game_items,
                    db,
                    clean_key,
                    hero_ranged,
                    role,
                    StageKind::Early,
                    5,
                ),
                timings_map,
            );
            let od_mid = sort_od_items_by_timing(
                extract_filtered_od_items(
                    &raw_pop.mid_game_items,
                    db,
                    clean_key,
                    hero_ranged,
                    role,
                    StageKind::Mid,
                    6,
                ),
                timings_map,
            );
            let od_late = sort_od_items_by_timing(
                extract_filtered_od_items(
                    &raw_pop.late_game_items,
                    db,
                    clean_key,
                    hero_ranged,
                    role,
                    StageKind::Late,
                    6,
                ),
                timings_map,
            );

            let has_od = !od_mid.is_empty() || !od_late.is_empty() || !od_early.is_empty();
            // Always prioritize curated hero-archetype starting builds ahead of generic OpenDota averages
            // so Carries, Bottle Mids, Offlaners, Roamers, and Healers keep distinct 600g starters.
            let _ = is_primary_role;
            let start = merge_stage_lists(&sig_start, &od_start, 5);
            let early_merged = merge_stage_lists(&sig_early, &od_early, 5);
            let mid_merged = if sig_mid.is_empty() {
                od_mid.clone()
            } else {
                merge_stage_lists(&sig_mid, &od_mid, 6)
            };
            let late_merged = if sig_late.is_empty() {
                od_late.clone()
            } else {
                merge_stage_lists(&sig_late, &od_late, 6)
            };
            let (early, mid, late) = sanitize_progression(
                early_merged,
                mid_merged,
                late_merged,
                clean_key,
                hero_ranged,
                role,
            );
            let od_extra: Vec<String> = od_late.into_iter().chain(od_mid).collect();
            (start, early, mid, late, od_extra, has_od)
        } else if let Some(pop) = db.hero_builds.get(&hero_id) {
            let timings_map = db.hero_item_timings.get(&hero_id);
            let filter_stage = |list: &[String], st: StageKind| -> Vec<String> {
                sort_od_items_by_timing(
                    list.iter()
                        .filter(|k| item_valid_for_hero_role(k, clean_key, hero_ranged, role, st, db))
                        .cloned()
                        .collect(),
                    timings_map,
                )
            };
            let start = merge_stage_lists(&sig_start, &filter_stage(&pop.start_items, StageKind::Start), 5);
            let early_m = merge_stage_lists(&sig_early, &filter_stage(&pop.early_items, StageKind::Early), 5);
            let mid_od = filter_stage(&pop.mid_items, StageKind::Mid);
            let late_od = filter_stage(&pop.late_items, StageKind::Late);
            let mid_m = merge_stage_lists(&sig_mid, &mid_od, 5);
            let late_m = merge_stage_lists(&sig_late, &late_od, 5);
            let (early, mid, late) = sanitize_progression(early_m, mid_m, late_m, clean_key, hero_ranged, role);
            let od_extra: Vec<String> = late_od.into_iter().chain(mid_od).collect();
            (start, early, mid, late, od_extra, true)
        } else {
            let (early, mid, late) =
                sanitize_progression(sig_early, sig_mid, sig_late, clean_key, hero_ranged, role);
            (sig_start, early, mid, late, Vec::new(), false)
        };

    let start_items = sanitize_starting_items(start_items, clean_key, hero_ranged, role, db);

    let core_items: Vec<String> = start_items
        .iter()
        .chain(early_items.iter())
        .chain(mid_items.iter())
        .chain(late_items.iter())
        .cloned()
        .collect();
    let situational_items = resolve_situational_items(
        clean_key,
        catalog,
        hero_ranged,
        role,
        db,
        &core_items,
        &od_situational,
    );

    RoleBuildStages {
        start_items,
        early_items,
        mid_items,
        late_items,
        situational_items,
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
        if (role.is_support() || hero_ranged) && key == "quelling_blade" {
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

fn item_progression_order_rank(key: &str) -> i32 {
    match key {
        "bottle" => 100,
        "magic_wand" | "null_talisman" | "wraith_band" | "bracer" | "soul_ring" => 200,
        "power_treads" | "phase_boots" | "arcane_boots" | "tranquil_boots" => 300,
        "hand_of_midas" | "falcon_blade" | "urn_of_shadows" | "orb_of_corrosion" | "armlet"
        | "mask_of_madness" | "vladmir" => 450,
        "witch_blade" | "orchid" | "bfury" | "maelstrom" | "echo_sabre" | "desolator"
        | "phylactery" | "diffusal_blade" | "blade_mail" | "radiance" | "mage_slayer"
        | "dragon_lance" | "spirit_vessel" | "mekansm" | "aether_lens" | "glimmer_cape"
        | "rod_of_atos" | "pavise" | "solar_crest" => 700,
        "blink" | "force_staff" | "cyclone" | "invis_sword" | "pipe" | "crimson_guard"
        | "holy_locket" => 850,
        "kaya_and_sange" | "yasha_and_kaya" | "sange_and_yasha" | "manta" | "harpoon"
        | "hurricane_pike" | "gungir" | "mjollnir" | "bloodstone" | "heavens_halberd"
        | "ultimate_scepter" => 1050,
        "black_king_bar" => 1300,
        "sphere" | "lotus_orb" | "aeon_disk" | "guardian_greaves" | "boots_of_bearing" => 1450,
        "aghanims_shard" => 1500,
        "devastator" | "shivas_guard" | "greater_crit" | "butterfly" | "skadi" | "silver_edge"
        | "nullifier" | "bloodthorn" | "disperser" | "assault" | "heart" | "ethereal_blade" => 1700,
        "sheepstick" | "satanic" | "abyssal_blade" | "octarine_core" | "wind_waker"
        | "refresher" | "swift_blink" | "overwhelming_blink" | "arcane_blink" => 1950,
        _ => 1150,
    }
}

fn sort_od_items_by_timing(
    mut items: Vec<String>,
    timings: Option<&std::collections::HashMap<String, i32>>,
) -> Vec<String> {
    items.sort_by_key(|k| {
        if let Some(sec) = timings.and_then(|m| m.get(k)).copied() {
            let tier_bias = item_progression_order_rank(k) / 3;
            (sec + tier_bias, item_progression_order_rank(k))
        } else {
            (item_progression_order_rank(k), 0)
        }
    });
    items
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

    // Remove naked sub-components superseded anywhere, and midgame items only if their
    // direct upgrade is already placed inside `mid` (so Late upgrades like Parasma/Mjollnir
    // never wipe out Witch Blade / Maelstrom / Dragon Lance during Early/Mid progression).
    let all_higher: Vec<String> = mid.iter().chain(late.iter()).cloned().collect();
    let superseded = |k: &str| -> bool {
        match k {
            "yasha" => all_higher.iter().any(|h| matches!(h.as_str(), "manta" | "sange_and_yasha" | "yasha_and_kaya")),
            "sange" => all_higher.iter().any(|h| matches!(h.as_str(), "sange_and_yasha" | "kaya_and_sange" | "heavens_halberd" | "abyssal_blade")),
            "kaya" => all_higher.iter().any(|h| matches!(h.as_str(), "kaya_and_sange" | "yasha_and_kaya" | "ethereal_blade")),
            "maelstrom" => mid.iter().any(|h| matches!(h.as_str(), "mjollnir" | "gungir")),
            "echo_sabre" => mid.iter().any(|h| h == "harpoon"),
            "dragon_lance" => mid.iter().any(|h| h == "hurricane_pike"),
            "witch_blade" => mid.iter().any(|h| h == "devastator"),
            "basher" => all_higher.iter().any(|h| h == "abyssal_blade"),
            "mekansm" => all_higher.iter().any(|h| h == "guardian_greaves"),
            "urn_of_shadows" => all_higher.iter().any(|h| h == "spirit_vessel"),
            "diffusal_blade" => mid.iter().any(|h| h == "disperser"),
            "orchid" => mid.iter().any(|h| h == "bloodthorn"),
            "blink" => mid.iter().any(|h| matches!(h.as_str(), "swift_blink" | "overwhelming_blink" | "arcane_blink")),
            _ => false,
        }
    };

    let mid_clean: Vec<String> = mid
        .iter()
        .filter(|k| !superseded(k))
        .cloned()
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
            &["quelling_blade", "tango", "orb_of_venom", "branches", "faerie_fire"],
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
            &["dragon_lance", "manta", "black_king_bar", "silver_edge"],
            &["hurricane_pike", "butterfly", "greater_crit", "satanic", "aghanims_shard"],
        ),
        ("ursa", Role::Carry) => vecs(
            &["quelling_blade", "tango", "wind_lace", "branches", "faerie_fire"],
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
            &["quelling_blade", "tango", "slippers", "circlet", "branches"],
            &["power_treads", "magic_wand", "mask_of_madness"],
            &["maelstrom", "manta", "black_king_bar", "skadi"],
            &["mjollnir", "butterfly", "greater_crit", "refresher", "aghanims_shard"],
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
            &["tango", "blight_stone", "faerie_fire", "branches", "branches"],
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
            &["maelstrom", "dragon_lance", "black_king_bar", "silver_edge"],
            &["mjollnir", "hurricane_pike", "greater_crit", "sheepstick", "aghanims_shard"],
        ),
        ("kez", Role::Carry) | ("kez", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["phase_boots", "magic_wand", "falcon_blade"],
            &["bfury", "desolator", "black_king_bar", "ultimate_scepter"],
            &["greater_crit", "satanic", "abyssal_blade", "swift_blink", "aghanims_shard"],
        ),
        ("storm_spirit", Role::Mid) => vecs(
            &["tango", "mantle", "faerie_fire", "branches", "branches"],
            &["bottle", "power_treads", "magic_wand", "null_talisman"],
            &["witch_blade", "kaya_and_sange", "orchid", "black_king_bar"],
            &["devastator", "ultimate_scepter", "sheepstick", "shivas_guard", "aghanims_shard"],
        ),
        ("ember_spirit", Role::Mid) => vecs(
            &["quelling_blade", "tango", "faerie_fire", "branches", "branches"],
            &["bottle", "phase_boots", "magic_wand", "orb_of_corrosion"],
            &["mage_slayer", "maelstrom", "kaya_and_sange", "black_king_bar"],
            &["shivas_guard", "ultimate_scepter", "mjollnir", "octarine_core", "aghanims_shard"],
        ),
        ("void_spirit", Role::Mid) => vecs(
            &["quelling_blade", "tango", "circlet", "branches", "faerie_fire"],
            &["bottle", "power_treads", "magic_wand"],
            &["echo_sabre", "manta", "ultimate_scepter", "black_king_bar"],
            &["harpoon", "kaya_and_sange", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("puck", Role::Mid) => vecs(
            &["tango", "mantle", "branches", "branches", "faerie_fire"],
            &["bottle", "power_treads", "magic_wand"],
            &["witch_blade", "blink", "kaya_and_sange", "ultimate_scepter"],
            &["devastator", "cyclone", "sphere", "mjollnir", "octarine_core"],
        ),
        ("queenofpain", Role::Mid) => vecs(
            &["tango", "circlet", "mantle", "branches", "faerie_fire"],
            &["bottle", "power_treads", "magic_wand", "null_talisman"],
            &["witch_blade", "kaya_and_sange", "ultimate_scepter", "black_king_bar"],
            &["devastator", "shivas_guard", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("nevermore", Role::Mid) => vecs(
            &["tango", "enchanted_mango", "faerie_fire", "branches", "branches"],
            &["bottle", "power_treads", "magic_wand"],
            &["dragon_lance", "manta", "blink", "black_king_bar"],
            &["hurricane_pike", "butterfly", "satanic", "greater_crit", "aghanims_shard"],
        ),
        ("nevermore", Role::Carry) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "falcon_blade"],
            &["dragon_lance", "manta", "black_king_bar", "blink"],
            &["hurricane_pike", "butterfly", "satanic", "greater_crit", "aghanims_shard"],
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
            &["maelstrom", "dragon_lance", "black_king_bar", "greater_crit"],
            &["gungir", "satanic", "hurricane_pike", "monkey_king_bar", "aghanims_shard"],
        ),
        ("lina", Role::Support4) => vecs(
            &["tango", "blood_grenade", "clarity", "enchanted_mango", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "cyclone", "blink", "glimmer_cape"],
            &["boots_of_bearing", "force_staff", "sheepstick", "aeon_disk", "aghanims_shard"],
        ),
        ("windrunner", Role::Carry) | ("windrunner", Role::Mid) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["power_treads", "magic_wand", "bracer"],
            &["maelstrom", "blink", "black_king_bar", "ultimate_scepter"],
            &["gungir", "greater_crit", "monkey_king_bar", "nullifier", "aghanims_shard"],
        ),
        ("windrunner", Role::Support4) => vecs(
            &["tango", "blight_stone", "blood_grenade", "branches", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["maelstrom", "force_staff", "blink", "black_king_bar"],
            &["gungir", "boots_of_bearing", "ultimate_scepter", "sheepstick", "aghanims_shard"],
        ),
        ("viper", Role::Mid) | ("viper", Role::Offlane) => vecs(
            &["tango", "branches", "circlet", "slippers", "magic_stick"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["dragon_lance", "mage_slayer", "black_king_bar", "manta"],
            &["hurricane_pike", "ultimate_scepter", "skadi", "bloodthorn", "aghanims_shard"],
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
            &["echo_sabre", "blink", "black_king_bar", "ultimate_scepter"],
            &["harpoon", "lotus_orb", "shivas_guard", "octarine_core", "aghanims_shard"],
        ),
        ("omniknight", Role::Support5) | ("omniknight", Role::Support4) => vecs(
            &["tango", "flask", "ward_sentry", "enchanted_mango", "branches"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "glimmer_cape", "force_staff", "aether_lens"],
            &["guardian_greaves", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        ("abaddon", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "ring_of_protection", "gauntlets", "branches"],
            &["phase_boots", "magic_wand", "bracer"],
            &["harpoon", "manta", "radiance", "blink"],
            &["abyssal_blade", "assault", "ultimate_scepter", "lotus_orb", "aghanims_shard"],
        ),
        ("abaddon", Role::Support5) | ("abaddon", Role::Support4) => vecs(
            &["tango", "flask", "ward_sentry", "clarity", "branches"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "solar_crest", "glimmer_cape", "aether_lens"],
            &["guardian_greaves", "lotus_orb", "ultimate_scepter", "aeon_disk", "aghanims_shard"],
        ),
        ("earthshaker", Role::Support4) => vecs(
            &["tango", "wind_lace", "clarity", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["blink", "force_staff", "ultimate_scepter", "aghanims_shard"],
            &["octarine_core", "cyclone", "aeon_disk", "refresher"],
        ),
        ("earthshaker", Role::Mid) | ("earthshaker", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "gauntlets", "enchanted_mango", "branches"],
            &["phase_boots", "magic_wand", "bottle"],
            &["blink", "ultimate_scepter", "kaya_and_sange", "black_king_bar"],
            &["greater_crit", "octarine_core", "silver_edge", "aghanims_shard"],
        ),
        ("spirit_breaker", Role::Support4) | ("spirit_breaker", Role::Offlane) => vecs(
            &["tango", "wind_lace", "blood_grenade", "orb_of_venom", "branches"],
            &["phase_boots", "magic_wand", "urn_of_shadows"],
            &["invis_sword", "black_king_bar", "kaya_and_sange", "octarine_core"],
            &["silver_edge", "ultimate_scepter", "lotus_orb", "wind_waker", "aghanims_shard"],
        ),
        ("rubick", Role::Support4) => vecs(
            &["tango", "wind_lace", "clarity", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["blink", "aether_lens", "force_staff", "glimmer_cape"],
            &["ultimate_scepter", "cyclone", "octarine_core", "aeon_disk", "aghanims_shard"],
        ),
        ("hoodwink", Role::Support4) | ("hoodwink", Role::Support5) => vecs(
            &["tango", "blight_stone", "clarity", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["rod_of_atos", "aether_lens", "force_staff", "glimmer_cape"],
            &["gungir", "ultimate_scepter", "cyclone", "octarine_core", "aghanims_shard"],
        ),
        ("lion", Role::Support5) | ("lion", Role::Support4) => vecs(
            &["tango", "wind_lace", "blood_grenade", "ward_sentry", "branches"],
            &["tranquil_boots", "magic_wand"],
            &["blink", "aether_lens", "glimmer_cape", "force_staff"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "ghost", "aghanims_shard"],
        ),
        ("oracle", Role::Support5) | ("oracle", Role::Support4) => vecs(
            &["tango", "flask", "clarity", "ward_sentry", "enchanted_mango"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "glimmer_cape", "force_staff", "holy_locket"],
            &["blink", "aeon_disk", "ultimate_scepter", "lotus_orb", "aghanims_shard"],
        ),
        ("dazzle", Role::Support5) | ("dazzle", Role::Support4) => vecs(
            &["tango", "flask", "blight_stone", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["holy_locket", "solar_crest", "glimmer_cape", "force_staff"],
            &["guardian_greaves", "aeon_disk", "ultimate_scepter", "octarine_core", "aghanims_shard"],
        ),
        ("crystal_maiden", Role::Support5) | ("crystal_maiden", Role::Support4) => vecs(
            &["tango", "wind_lace", "clarity", "ward_sentry", "blood_grenade"],
            &["tranquil_boots", "magic_wand"],
            &["glimmer_cape", "blink", "force_staff", "black_king_bar"],
            &["ultimate_scepter", "boots_of_bearing", "aeon_disk", "octarine_core", "aghanims_shard"],
        ),
        ("jakiro", Role::Support5) | ("jakiro", Role::Support4) => vecs(
            &["tango", "ring_of_protection", "clarity", "ward_sentry", "blood_grenade"],
            &["arcane_boots", "magic_wand"],
            &["force_staff", "glimmer_cape", "cyclone", "aether_lens"],
            &["ultimate_scepter", "boots_of_bearing", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("witch_doctor", Role::Support5) | ("witch_doctor", Role::Support4) => vecs(
            &["tango", "blood_grenade", "enchanted_mango", "ward_sentry", "circlet"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "ultimate_scepter", "force_staff", "aghanims_shard"],
            &["black_king_bar", "aeon_disk", "blink", "lotus_orb"],
        ),
        ("lich", Role::Support5) | ("lich", Role::Support4) => vecs(
            &["tango", "enchanted_mango", "enchanted_mango", "wind_lace", "ward_sentry"],
            &["tranquil_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "blink", "aether_lens"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("ringmaster", Role::Support4) | ("ringmaster", Role::Support5) => vecs(
            &["tango", "clarity", "blood_grenade", "wind_lace", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["rod_of_atos", "force_staff", "glimmer_cape", "blink"],
            &["ultimate_scepter", "aether_lens", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("largo", Role::Support5) | ("largo", Role::Support4) => vecs(
            &["tango", "ring_of_protection", "blood_grenade", "ward_sentry", "clarity"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "solar_crest", "blink"],
            &["guardian_greaves", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        ("bex", Role::Support5) | ("bex", Role::Support4) => vecs(
            &["tango", "clarity", "blood_grenade", "ward_sentry", "circlet"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "aether_lens", "force_staff", "blink"],
            &["ultimate_scepter", "aeon_disk", "sheepstick", "octarine_core", "aghanims_shard"],
        ),
        ("bloodseeker", Role::Carry) | ("bloodseeker", Role::Mid) | ("bloodseeker", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["phase_boots", "magic_wand", "maelstrom"],
            &["mjollnir", "black_king_bar", "ultimate_scepter", "sange_and_yasha"],
            &["abyssal_blade", "butterfly", "satanic", "nullifier", "aghanims_shard"],
        ),
        ("spectre", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["power_treads", "magic_wand", "urn_of_shadows"],
            &["orchid", "manta", "radiance", "black_king_bar"],
            &["bloodthorn", "skadi", "heart", "abyssal_blade", "aghanims_shard"],
        ),
        ("skeleton_king", Role::Carry) | ("skeleton_king", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "armlet"],
            &["radiance", "blink", "desolator", "black_king_bar"],
            &["assault", "abyssal_blade", "ultimate_scepter", "overwhelming_blink", "aghanims_shard"],
        ),
        ("troll_warlord", Role::Carry) => vecs(
            &["quelling_blade", "tango", "slippers", "branches", "faerie_fire"],
            &["phase_boots", "magic_wand", "bfury"],
            &["sange_and_yasha", "black_king_bar", "diffusal_blade", "blink"],
            &["satanic", "butterfly", "skadi", "nullifier", "aghanims_shard"],
        ),
        ("gyrocopter", Role::Carry) => vecs(
            &["tango", "branches", "circlet", "slippers", "magic_stick"],
            &["power_treads", "magic_wand", "falcon_blade"],
            &["ultimate_scepter", "black_king_bar", "greater_crit", "butterfly"],
            &["satanic", "monkey_king_bar", "rapier", "disperser", "aghanims_shard"],
        ),
        ("gyrocopter", Role::Support4) | ("gyrocopter", Role::Support5) => vecs(
            &["tango", "wind_lace", "clarity", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "aether_lens", "aghanims_shard"],
            &["lotus_orb", "aeon_disk", "boots_of_bearing", "sheepstick"],
        ),
        ("naga_siren", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "circlet", "slippers"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["manta", "orchid", "heart", "diffusal_blade"],
            &["bloodthorn", "butterfly", "skadi", "disperser", "aghanims_shard"],
        ),
        ("chaos_knight", Role::Carry) | ("chaos_knight", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "gauntlets", "magic_stick"],
            &["power_treads", "magic_wand", "armlet"],
            &["manta", "blink", "black_king_bar", "orchid"],
            &["bloodthorn", "heart", "assault", "abyssal_blade", "aghanims_shard"],
        ),
        ("terrorblade", Role::Carry) | ("terrorblade", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "circlet", "slippers"],
            &["power_treads", "magic_wand", "dragon_lance"],
            &["manta", "skadi", "butterfly", "black_king_bar"],
            &["hurricane_pike", "satanic", "greater_crit", "ultimate_scepter", "aghanims_shard"],
        ),
        ("meepo", Role::Mid) | ("meepo", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "slippers", "circlet"],
            &["power_treads", "wraith_band", "diffusal_blade"],
            &["blink", "ultimate_scepter", "skadi", "aghanims_shard"],
            &["disperser", "sheepstick", "swift_blink", "heart"],
        ),
        ("monkey_king", Role::Carry) | ("monkey_king", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "orb_of_venom"],
            &["phase_boots", "magic_wand", "orb_of_corrosion"],
            &["diffusal_blade", "black_king_bar", "manta", "radiance"],
            &["disperser", "butterfly", "skadi", "abyssal_blade", "aghanims_shard"],
        ),
        ("marci", Role::Carry) | ("marci", Role::Support4) | ("marci", Role::Support5) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["phase_boots", "magic_wand", "bracer"],
            &["black_king_bar", "basher", "harpoon", "ultimate_scepter"],
            &["abyssal_blade", "satanic", "greater_crit", "nullifier", "aghanims_shard"],
        ),
        ("clinkz", Role::Carry) | ("clinkz", Role::Mid) => vecs(
            &["tango", "branches", "blight_stone", "magic_stick"],
            &["power_treads", "magic_wand", "phylactery"],
            &["desolator", "orchid", "black_king_bar", "dragon_lance"],
            &["bloodthorn", "hurricane_pike", "greater_crit", "nullifier", "aghanims_shard"],
        ),
        ("riki", Role::Carry) | ("riki", Role::Support4) => vecs(
            &["quelling_blade", "tango", "branches", "orb_of_venom"],
            &["power_treads", "magic_wand", "diffusal_blade"],
            &["manta", "ultimate_scepter", "black_king_bar", "disperser"],
            &["greater_crit", "nullifier", "abyssal_blade", "aghanims_shard"],
        ),
        ("weaver", Role::Carry) | ("weaver", Role::Support4) => vecs(
            &["tango", "branches", "circlet", "slippers", "faerie_fire"],
            &["power_treads", "magic_wand", "falcon_blade"],
            &["dragon_lance", "maelstrom", "black_king_bar", "desolator"],
            &["gungir", "greater_crit", "satanic", "sphere", "aghanims_shard"],
        ),
        ("alchemist", Role::Carry) | ("alchemist", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "soul_ring", "radiance"],
            &["blink", "black_king_bar", "assault", "basher"],
            &["abyssal_blade", "swift_blink", "octarine_core", "aghanims_shard"],
        ),
        ("arc_warden", Role::Mid) | ("arc_warden", Role::Carry) => vecs(
            &["tango", "branches", "circlet", "slippers", "faerie_fire"],
            &["power_treads", "magic_wand", "hand_of_midas"],
            &["maelstrom", "manta", "blink", "black_king_bar"],
            &["gungir", "bloodthorn", "butterfly", "sheepstick", "aghanims_shard"],
        ),
        ("broodmother", Role::Mid) | ("broodmother", Role::Offlane) | ("broodmother", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "soul_ring"],
            &["power_treads", "magic_wand", "orchid"],
            &["black_king_bar", "harpoon", "bloodthorn", "nullifier"],
            &["abyssal_blade", "butterfly", "satanic", "aghanims_shard"],
        ),
        ("lone_druid", Role::Carry) | ("lone_druid", Role::Mid) | ("lone_druid", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "orb_of_venom"],
            &["phase_boots", "power_treads", "diffusal_blade"],
            &["radiance", "assault", "black_king_bar", "maelstrom"],
            &["disperser", "mjollnir", "ultimate_scepter", "aghanims_shard"],
        ),
        ("necrolyte", Role::Mid) | ("necrolyte", Role::Offlane) => vecs(
            &["tango", "branches", "circlet", "mantle", "magic_stick"],
            &["arcane_boots", "magic_wand", "bracer"],
            &["radiance", "ultimate_scepter", "kaya_and_sange", "shivas_guard", "black_king_bar"],
            &["heart", "lotus_orb", "wind_waker", "octarine_core", "aghanims_shard"],
        ),
        ("leshrac", Role::Mid) | ("leshrac", Role::Offlane) => vecs(
            &["tango", "branches", "clarity", "circlet", "magic_stick"],
            &["bottle", "arcane_boots", "magic_wand"],
            &["kaya_and_sange", "bloodstone", "black_king_bar", "cyclone"],
            &["shivas_guard", "ultimate_scepter", "wind_waker", "octarine_core", "aghanims_shard"],
        ),
        ("death_prophet", Role::Mid) | ("death_prophet", Role::Offlane) => vecs(
            &["tango", "branches", "faerie_fire", "circlet", "magic_stick"],
            &["arcane_boots", "magic_wand", "null_talisman"],
            &["cyclone", "shivas_guard", "black_king_bar", "kaya_and_sange"],
            &["octarine_core", "refresher", "ultimate_scepter", "wind_waker", "aghanims_shard"],
        ),
        ("razor", Role::Offlane) | ("razor", Role::Mid) | ("razor", Role::Carry) => vecs(
            &["tango", "branches", "circlet", "slippers", "magic_stick"],
            &["phase_boots", "magic_wand", "falcon_blade"],
            &["black_king_bar", "sange_and_yasha", "ultimate_scepter", "shivas_guard"],
            &["refresher", "satanic", "butterfly", "assault", "aghanims_shard"],
        ),
        ("sniper", Role::Mid) | ("sniper", Role::Carry) => vecs(
            &["tango", "branches", "slippers", "circlet", "faerie_fire"],
            &["power_treads", "magic_wand", "wraith_band"],
            &["dragon_lance", "maelstrom", "black_king_bar", "silver_edge"],
            &["hurricane_pike", "mjollnir", "greater_crit", "satanic", "aghanims_shard"],
        ),
        ("enigma", Role::Offlane) | ("enigma", Role::Support4) => vecs(
            &["tango", "branches", "clarity", "magic_stick", "ring_of_protection"],
            &["arcane_boots", "magic_wand", "vladmir"],
            &["blink", "black_king_bar", "ultimate_scepter", "pipe"],
            &["refresher", "octarine_core", "shivas_guard", "aeon_disk", "aghanims_shard"],
        ),
        ("doom_bringer", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "ring_of_protection", "gauntlets"],
            &["phase_boots", "hand_of_midas", "magic_wand"],
            &["blink", "black_king_bar", "shivas_guard", "octarine_core"],
            &["refresher", "overwhelming_blink", "ultimate_scepter", "lotus_orb", "aghanims_shard"],
        ),
        ("sand_king", Role::Offlane) | ("sand_king", Role::Mid) | ("sand_king", Role::Support4) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand", "bracer"],
            &["blink", "bloodstone", "ultimate_scepter", "black_king_bar"],
            &["shivas_guard", "lotus_orb", "octarine_core", "wind_waker", "aghanims_shard"],
        ),
        ("magnataur", Role::Offlane) | ("magnataur", Role::Mid) | ("magnataur", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["power_treads", "magic_wand", "bracer"],
            &["blink", "harpoon", "black_king_bar", "force_staff"],
            &["refresher", "greater_crit", "ultimate_scepter", "octarine_core", "aghanims_shard"],
        ),
        ("slardar", Role::Offlane) | ("slardar", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["power_treads", "magic_wand", "bracer"],
            &["blink", "echo_sabre", "black_king_bar", "ultimate_scepter"],
            &["harpoon", "assault", "abyssal_blade", "satanic", "aghanims_shard"],
        ),
        ("kunkka", Role::Mid) | ("kunkka", Role::Offlane) | ("kunkka", Role::Support4) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "bracer"],
            &["phase_boots", "magic_wand", "bottle"],
            &["blade_mail", "ultimate_scepter", "black_king_bar", "shivas_guard"],
            &["refresher", "greater_crit", "silver_edge", "octarine_core", "aghanims_shard"],
        ),
        ("shredder", Role::Offlane) | ("shredder", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "ring_of_protection"],
            &["arcane_boots", "magic_wand", "soul_ring"],
            &["kaya_and_sange", "blink", "shivas_guard", "black_king_bar"],
            &["ultimate_scepter", "lotus_orb", "octarine_core", "wind_waker", "aghanims_shard"],
        ),
        ("night_stalker", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "bracer"],
            &["blink", "black_king_bar", "ultimate_scepter", "nullifier"],
            &["abyssal_blade", "assault", "satanic", "refresher", "aghanims_shard"],
        ),
        ("primal_beast", Role::Offlane) | ("primal_beast", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "bracer"],
            &["blade_mail", "black_king_bar", "blink", "kaya_and_sange"],
            &["ultimate_scepter", "shivas_guard", "heart", "overwhelming_blink", "aghanims_shard"],
        ),
        ("dawnbreaker", Role::Offlane) | ("dawnbreaker", Role::Carry) | ("dawnbreaker", Role::Support5) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "gauntlets"],
            &["phase_boots", "magic_wand", "soul_ring"],
            &["desolator", "black_king_bar", "ultimate_scepter", "harpoon"],
            &["octarine_core", "assault", "abyssal_blade", "satanic", "aghanims_shard"],
        ),
        ("abyssal_underlord", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "ring_of_protection"],
            &["arcane_boots", "magic_wand", "soul_ring"],
            &["pipe", "crimson_guard", "vladmir", "rod_of_atos"],
            &["guardian_greaves", "shivas_guard", "lotus_orb", "ultimate_scepter", "aghanims_shard"],
        ),
        ("lycan", Role::Offlane) | ("lycan", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["power_treads", "vladmir", "harpoon"],
            &["black_king_bar", "assault", "basher", "nullifier"],
            &["abyssal_blade", "satanic", "ultimate_scepter", "aghanims_shard"],
        ),
        ("beastmaster", Role::Offlane) | ("beastmaster", Role::Mid) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick"],
            &["arcane_boots", "magic_wand", "vladmir"],
            &["blink", "ultimate_scepter", "black_king_bar", "shivas_guard"],
            &["overwhelming_blink", "octarine_core", "refresher", "assault", "aghanims_shard"],
        ),
        ("dark_seer", Role::Offlane) => vecs(
            &["tango", "branches", "soul_ring", "clarity"],
            &["arcane_boots", "magic_wand", "mekansm"],
            &["blink", "guardian_greaves", "pipe", "ultimate_scepter"],
            &["shivas_guard", "refresher", "lotus_orb", "octarine_core", "aghanims_shard"],
        ),
        ("pangolier", Role::Mid) | ("pangolier", Role::Offlane) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["bottle", "arcane_boots", "magic_wand"],
            &["diffusal_blade", "blink", "black_king_bar", "ultimate_scepter"],
            &["disperser", "abyssal_blade", "octarine_core", "shivas_guard", "aghanims_shard"],
        ),
        ("tiny", Role::Mid) | ("tiny", Role::Support4) | ("tiny", Role::Carry) => vecs(
            &["quelling_blade", "tango", "branches", "magic_stick", "faerie_fire"],
            &["bottle", "power_treads", "magic_wand"],
            &["blink", "echo_sabre", "phylactery", "black_king_bar"],
            &["harpoon", "greater_crit", "assault", "moon_shard", "aghanims_shard"],
        ),
        ("batrider", Role::Mid) | ("batrider", Role::Offlane) | ("batrider", Role::Support4) => vecs(
            &["tango", "branches", "wind_lace", "magic_stick"],
            &["bottle", "travel_boots", "magic_wand"],
            &["blink", "black_king_bar", "force_staff", "octarine_core"],
            &["ultimate_scepter", "wind_waker", "sheepstick", "refresher", "aghanims_shard"],
        ),
        ("pudge", Role::Offlane) | ("pudge", Role::Support4) | ("pudge", Role::Mid) | ("pudge", Role::Carry) => vecs(
            &["tango", "branches", "wind_lace", "magic_stick", "ring_of_protection"],
            &["phase_boots", "magic_wand", "bracer"],
            &["blink", "blade_mail", "ultimate_scepter", "black_king_bar"],
            &["shivas_guard", "heart", "lotus_orb", "overwhelming_blink", "aghanims_shard"],
        ),
        ("nyx_assassin", Role::Support4) | ("nyx_assassin", Role::Mid) => vecs(
            &["tango", "blood_grenade", "enchanted_mango", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["blink", "phylactery", "force_staff", "ultimate_scepter"],
            &["octarine_core", "aeon_disk", "cyclone", "sheepstick", "aghanims_shard"],
        ),
        ("bounty_hunter", Role::Support4) | ("bounty_hunter", Role::Offlane) => vecs(
            &["tango", "orb_of_venom", "blood_grenade", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand", "phylactery"],
            &["spirit_vessel", "orchid", "lotus_orb", "force_staff"],
            &["boots_of_bearing", "bloodthorn", "sheepstick", "aeon_disk", "aghanims_shard"],
        ),
        ("shadow_shaman", Role::Support5) | ("shadow_shaman", Role::Support4) => vecs(
            &["tango", "wind_lace", "clarity", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["blink", "aether_lens", "glimmer_cape", "force_staff"],
            &["ultimate_scepter", "refresher", "aeon_disk", "octarine_core", "aghanims_shard"],
        ),
        ("bane", Role::Support5) | ("bane", Role::Support4) => vecs(
            &["tango", "enchanted_mango", "faerie_fire", "ward_sentry", "blood_grenade"],
            &["tranquil_boots", "magic_wand"],
            &["glimmer_cape", "aether_lens", "force_staff", "ultimate_scepter"],
            &["aeon_disk", "blink", "octarine_core", "lotus_orb", "aghanims_shard"],
        ),
        ("warlock", Role::Support5) => vecs(
            &["tango", "flask", "clarity", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "ultimate_scepter", "aghanims_shard"],
            &["refresher", "octarine_core", "aeon_disk", "lotus_orb"],
        ),
        ("disruptor", Role::Support5) | ("disruptor", Role::Support4) => vecs(
            &["tango", "clarity", "blood_grenade", "ward_sentry", "wind_lace"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "aether_lens", "blink"],
            &["ultimate_scepter", "aeon_disk", "octarine_core", "wind_waker", "aghanims_shard"],
        ),
        ("phoenix", Role::Support5) | ("phoenix", Role::Support4) | ("phoenix", Role::Offlane) => vecs(
            &["tango", "ring_of_protection", "gauntlets", "ward_sentry", "branches"],
            &["tranquil_boots", "magic_wand", "urn_of_shadows"],
            &["spirit_vessel", "shivas_guard", "force_staff", "cyclone"],
            &["refresher", "ultimate_scepter", "lotus_orb", "aeon_disk", "aghanims_shard"],
        ),
        ("treant", Role::Support5) | ("treant", Role::Support4) => vecs(
            &["tango", "orb_of_venom", "blood_grenade", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["blink", "solar_crest", "glimmer_cape", "force_staff"],
            &["ultimate_scepter", "refresher", "lotus_orb", "guardian_greaves", "aghanims_shard"],
        ),
        ("undying", Role::Support5) | ("undying", Role::Offlane) => vecs(
            &["tango", "enchanted_mango", "ring_of_protection", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand", "mekansm"],
            &["blade_mail", "force_staff", "glimmer_cape", "pipe"],
            &["guardian_greaves", "lotus_orb", "heart", "aeon_disk", "aghanims_shard"],
        ),
        ("ogre_magi", Role::Support5) | ("ogre_magi", Role::Support4) | ("ogre_magi", Role::Offlane) => vecs(
            &["tango", "ring_of_protection", "enchanted_mango", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand", "hand_of_midas"],
            &["force_staff", "glimmer_cape", "blink", "ultimate_scepter"],
            &["sheepstick", "octarine_core", "lotus_orb", "aeon_disk", "aghanims_shard"],
        ),
        ("grimstroke", Role::Support4) | ("grimstroke", Role::Support5) => vecs(
            &["tango", "clarity", "enchanted_mango", "blood_grenade", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "glimmer_cape", "force_staff", "ultimate_scepter"],
            &["blink", "ethereal_blade", "aeon_disk", "octarine_core", "aghanims_shard"],
        ),
        ("silencer", Role::Support5) | ("silencer", Role::Support4) | ("silencer", Role::Mid) => vecs(
            &["tango", "circlet", "mantle", "clarity", "ward_sentry"],
            &["arcane_boots", "magic_wand"],
            &["force_staff", "glimmer_cape", "witch_blade", "hurricane_pike"],
            &["refresher", "sheepstick", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        ("tusk", Role::Support4) | ("tusk", Role::Support5) | ("tusk", Role::Offlane) => vecs(
            &["tango", "orb_of_venom", "wind_lace", "blood_grenade", "branches"],
            &["phase_boots", "magic_wand", "wind_lace"],
            &["blink", "solar_crest", "force_staff", "boots_of_bearing"],
            &["ultimate_scepter", "aeon_disk", "lotus_orb", "octarine_core", "aghanims_shard"],
        ),
        ("earth_spirit", Role::Support4) | ("earth_spirit", Role::Mid) | ("earth_spirit", Role::Offlane) => vecs(
            &["tango", "orb_of_venom", "wind_lace", "blood_grenade", "branches"],
            &["power_treads", "magic_wand", "spirit_vessel"],
            &["blade_mail", "black_king_bar", "cyclone", "blink"],
            &["shivas_guard", "ultimate_scepter", "octarine_core", "wind_waker", "aghanims_shard"],
        ),
        ("mirana", Role::Support4) | ("mirana", Role::Support5) => vecs(
            &["tango", "blight_stone", "blood_grenade", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand", "urn_of_shadows"],
            &["spirit_vessel", "rod_of_atos", "force_staff", "glimmer_cape"],
            &["gungir", "boots_of_bearing", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("skywrath_mage", Role::Support4) | ("skywrath_mage", Role::Support5) | ("skywrath_mage", Role::Mid) => vecs(
            &["tango", "clarity", "enchanted_mango", "mantle", "circlet"],
            &["arcane_boots", "magic_wand", "null_talisman"],
            &["rod_of_atos", "phylactery", "force_staff", "glimmer_cape"],
            &["ultimate_scepter", "sheepstick", "ethereal_blade", "octarine_core", "aghanims_shard"],
        ),
        ("ancient_apparition", Role::Support5) | ("ancient_apparition", Role::Support4) => vecs(
            &["tango", "clarity", "enchanted_mango", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "aether_lens", "cyclone"],
            &["ultimate_scepter", "aeon_disk", "octarine_core", "sheepstick", "aghanims_shard"],
        ),
        ("shadow_demon", Role::Support5) | ("shadow_demon", Role::Support4) => vecs(
            &["tango", "wind_lace", "clarity", "ward_sentry", "blood_grenade"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "glimmer_cape", "force_staff", "blink"],
            &["ultimate_scepter", "aeon_disk", "octarine_core", "sheepstick", "aghanims_shard"],
        ),
        ("pugna", Role::Support5) | ("pugna", Role::Support4) | ("pugna", Role::Mid) => vecs(
            &["tango", "wind_lace", "clarity", "branches", "faerie_fire"],
            &["arcane_boots", "magic_wand"],
            &["aether_lens", "glimmer_cape", "force_staff", "blink"],
            &["ultimate_scepter", "octarine_core", "aeon_disk", "sheepstick", "aghanims_shard"],
        ),
        ("wisp", Role::Support5) | ("wisp", Role::Support4) => vecs(
            &["tango", "flask", "faerie_fire", "ward_sentry", "branches"],
            &["magic_wand", "urn_of_shadows", "tranquil_boots"],
            &["holy_locket", "mekansm", "glimmer_cape", "force_staff"],
            &["guardian_greaves", "heart", "lotus_orb", "ultimate_scepter", "aghanims_shard"],
        ),
        ("dark_willow", Role::Support4) | ("dark_willow", Role::Support5) => vecs(
            &["tango", "wind_lace", "clarity", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["cyclone", "blink", "glimmer_cape", "force_staff"],
            &["ultimate_scepter", "octarine_core", "wind_waker", "aeon_disk", "aghanims_shard"],
        ),
        ("snapfire", Role::Support4) | ("snapfire", Role::Support5) => vecs(
            &["tango", "blight_stone", "blood_grenade", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["force_staff", "solar_crest", "glimmer_cape", "blink"],
            &["ultimate_scepter", "boots_of_bearing", "aeon_disk", "sheepstick", "aghanims_shard"],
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
                    &["tango", "slippers", "circlet", "branches", "faerie_fire"],
                    &["power_treads", "magic_wand", "falcon_blade"],
                    &["dragon_lance", "manta", "black_king_bar", "maelstrom"],
                    &["hurricane_pike", "butterfly", "greater_crit", "satanic", "aghanims_shard"],
                )
            } else {
                match style {
                    BuildStyle::CarryCleave => vecs(
                        &["quelling_blade", "tango", "gauntlets", "branches", "faerie_fire"],
                        &["power_treads", "magic_wand"],
                        &["bfury", "manta", "black_king_bar", "blink"],
                        &["butterfly", "abyssal_blade", "satanic", "aghanims_shard"],
                    ),
                    BuildStyle::CarryIllusion => vecs(
                        &["quelling_blade", "tango", "slippers", "circlet", "branches"],
                        &["power_treads", "magic_wand", "wraith_band"],
                        &["diffusal_blade", "manta", "ultimate_scepter"],
                        &["disperser", "butterfly", "skadi", "heart", "aghanims_shard"],
                    ),
                    _ => vecs(
                        &["quelling_blade", "tango", "orb_of_venom", "branches", "faerie_fire"],
                        &["phase_boots", "magic_wand", "bracer"],
                        &["harpoon", "sange_and_yasha", "black_king_bar", "blink"],
                        &["abyssal_blade", "assault", "satanic", "aghanims_shard"],
                    ),
                }
            }
        }
        Role::Mid => match style {
            BuildStyle::MidMagicCast => vecs(
                &["tango", "mantle", "clarity", "faerie_fire", "branches"],
                &["bottle", "arcane_boots", "magic_wand"],
                &["kaya_and_sange", "cyclone", "black_king_bar", "blink"],
                &["ultimate_scepter", "octarine_core", "sheepstick", "shivas_guard", "aghanims_shard"],
            ),
            BuildStyle::MidRightClick => vecs(
                if ranged {
                    &["tango", "blight_stone", "faerie_fire", "branches", "branches"]
                } else {
                    &["quelling_blade", "tango", "faerie_fire", "branches", "branches"]
                },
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
                &["tango", "circlet", "faerie_fire", "branches", "branches"],
                &["bottle", "power_treads", "magic_wand"],
                &["witch_blade", "kaya_and_sange", "black_king_bar", "blink"],
                &["devastator", "ultimate_scepter", "shivas_guard", "sheepstick", "aghanims_shard"],
            ),
        },
        Role::Offlane => match style {
            BuildStyle::OfflaneInitiator => vecs(
                &["quelling_blade", "tango", "gauntlets", "ring_of_protection", "branches"],
                &["phase_boots", "magic_wand", "bracer"],
                &["blink", "blade_mail", "black_king_bar"],
                &["ultimate_scepter", "shivas_guard", "crimson_guard", "overwhelming_blink", "aghanims_shard"],
            ),
            _ => vecs(
                &["quelling_blade", "tango", "ring_of_protection", "enchanted_mango", "branches"],
                &["arcane_boots", "magic_wand", "soul_ring"],
                &["pipe", "crimson_guard", "blink", "black_king_bar"],
                &["lotus_orb", "shivas_guard", "guardian_greaves", "ultimate_scepter", "aghanims_shard"],
            ),
        },
        Role::Support4 => vecs(
            &["tango", "wind_lace", "blood_grenade", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["blink", "force_staff", "aether_lens", "glimmer_cape"],
            &["boots_of_bearing", "lotus_orb", "aeon_disk", "ultimate_scepter", "aghanims_shard"],
        ),
        Role::Support5 => vecs(
            &["tango", "flask", "clarity", "ward_sentry", "branches"],
            &["arcane_boots", "magic_wand"],
            &["glimmer_cape", "force_staff", "solar_crest", "aether_lens"],
            &["aeon_disk", "guardian_greaves", "lotus_orb", "ultimate_scepter", "aghanims_shard"],
        ),
    }
}

fn resolve_situational_items(
    hero_key: &str,
    catalog: Option<&CatalogHero>,
    hero_ranged: bool,
    role: Role,
    db: &MetaDatabase,
    core_items: &[String],
    od_extras: &[String],
) -> Vec<String> {
    let style = catalog.map(|c| c.style).unwrap_or(BuildStyle::CarryCleave);
    let mut pool: Vec<String> = Vec::new();
    if let Some(sig) = hero_situational_signature(hero_key, role) {
        pool.extend(sig.iter().map(|s| (*s).to_string()));
    }
    pool.extend(od_extras.iter().cloned());
    for k in style_situational_fallback(style, hero_ranged, role) {
        pool.push((*k).to_string());
    }

    let is_raw_component = |k: &str| -> bool {
        matches!(
            k,
            "soul_booster"
                | "point_booster"
                | "vitality_booster"
                | "energy_booster"
                | "platemail"
                | "hyperstone"
                | "reaver"
                | "mystic_staff"
                | "eagle"
                | "relic"
                | "ultimate_orb"
                | "talisman_of_evasion"
                | "demon_edge"
                | "mithril_hammer"
                | "javelin"
                | "blitz_knuckles"
                | "broadsword"
                | "claymore"
                | "cornucopia"
                | "tiara_of_selemene"
                | "diadem"
                | "pers"
                | "vanguard"
                | "hood_of_defiance"
        )
    };

    let is_superseded = |k: &str| -> bool {
        let has = |target: &str| core_items.iter().any(|c| c == target);
        match k {
            "basher" => has("abyssal_blade"),
            "invis_sword" => has("silver_edge"),
            "orchid" => has("bloodthorn"),
            "diffusal_blade" => has("disperser"),
            "blink" => has("swift_blink") || has("overwhelming_blink") || has("arcane_blink"),
            "cyclone" => has("wind_waker"),
            "mekansm" => has("guardian_greaves"),
            "force_staff" => hero_ranged && has("hurricane_pike"),
            "witch_blade" => has("devastator"),
            "maelstrom" => has("mjollnir") || has("gungir"),
            "urn_of_shadows" => has("spirit_vessel"),
            "dragon_lance" => has("hurricane_pike"),
            "echo_sabre" => has("harpoon"),
            "rod_of_atos" => has("gungir"),
            "kaya_and_sange" | "yasha_and_kaya" | "sange_and_yasha" => false,
            _ => false,
        }
    };

    let mut out = Vec::new();
    for key in pool {
        if core_items.iter().any(|c| c == &key) || out.iter().any(|x| x == &key) {
            continue;
        }
        if is_raw_component(&key) || is_superseded(&key) {
            continue;
        }
        if role == Role::Offlane && matches!(key.as_str(), "glimmer_cape" | "aether_lens" | "holy_locket") {
            continue;
        }
        if !item_valid_for_hero_role(&key, hero_key, hero_ranged, role, StageKind::Late, db) {
            continue;
        }
        out.push(key);
        if out.len() >= 5 {
            break;
        }
    }
    out
}

fn hero_situational_signature(hero_key: &str, role: Role) -> Option<&'static [&'static str]> {
    Some(match (hero_key, role) {
        ("juggernaut", Role::Carry) => &["monkey_king_bar", "nullifier", "sphere", "skadi", "sange_and_yasha"],
        ("antimage", Role::Carry) => &["black_king_bar", "nullifier", "sphere", "monkey_king_bar", "moon_shard"],
        ("phantom_assassin", Role::Carry) => &["monkey_king_bar", "sphere", "butterfly", "manta", "swift_blink"],
        ("sven", Role::Carry) => &["nullifier", "monkey_king_bar", "abyssal_blade", "silver_edge", "sphere"],
        ("drow_ranger", Role::Carry) => &["monkey_king_bar", "sphere", "swift_blink", "skadi", "nullifier"],
        ("ursa", Role::Carry) => &["nullifier", "diffusal_blade", "sphere", "monkey_king_bar", "silver_edge"],
        ("phantom_lancer", Role::Carry) => &["black_king_bar", "sphere", "abyssal_blade", "nullifier", "satanic"],
        ("faceless_void", Role::Carry) => &["monkey_king_bar", "sphere", "nullifier", "satanic", "bloodthorn"],
        ("life_stealer", Role::Carry) => &["monkey_king_bar", "satanic", "sphere", "heavens_halberd", "silver_edge"],
        ("medusa", Role::Carry) => &["black_king_bar", "sphere", "monkey_king_bar", "silver_edge", "rapier"],
        ("slark", Role::Carry) => &["nullifier", "sphere", "monkey_king_bar", "sange_and_yasha", "bloodthorn"],
        ("morphling", Role::Carry) => &["ultimate_scepter", "mjollnir", "monkey_king_bar", "silver_edge", "swift_blink"],
        ("templar_assassin", Role::Carry) | ("templar_assassin", Role::Mid) => &["manta", "butterfly", "satanic", "monkey_king_bar", "sphere"],
        ("luna", Role::Carry) => &["skadi", "sphere", "monkey_king_bar", "silver_edge", "disperser"],
        ("muerta", Role::Carry) => &["blink", "sphere", "monkey_king_bar", "bloodthorn", "satanic"],
        ("kez", Role::Carry) | ("kez", Role::Mid) => &["manta", "nullifier", "monkey_king_bar", "sphere", "butterfly"],
        ("storm_spirit", Role::Mid) => &["sphere", "nullifier", "bloodthorn", "eternal_shroud", "cyclone"],
        ("ember_spirit", Role::Mid) => &["sphere", "desolator", "nullifier", "blink", "bloodthorn"],
        ("void_spirit", Role::Mid) => &["cyclone", "shivas_guard", "nullifier", "sphere", "bloodthorn"],
        ("puck", Role::Mid) => &["black_king_bar", "shivas_guard", "sheepstick", "ethereal_blade", "sphere"],
        ("queenofpain", Role::Mid) => &["sphere", "cyclone", "sheepstick", "bloodthorn", "aeon_disk"],
        ("nevermore", Role::Mid) | ("nevermore", Role::Carry) => &["satanic", "butterfly", "silver_edge", "sphere", "monkey_king_bar"],
        ("zuus", Role::Mid) => &["black_king_bar", "ethereal_blade", "force_staff", "aeon_disk", "shivas_guard"],
        ("lina", Role::Mid) | ("lina", Role::Carry) => &["sphere", "silver_edge", "bloodthorn", "nullifier", "skadi"],
        ("windrunner", Role::Carry) | ("windrunner", Role::Mid) => &["sphere", "bloodthorn", "diffusal_blade", "silver_edge", "satanic"],
        ("viper", Role::Mid) | ("viper", Role::Offlane) => &["shivas_guard", "sphere", "butterfly", "sheepstick", "eternal_shroud"],
        ("huskar", Role::Mid) | ("huskar", Role::Offlane) => &["sange_and_yasha", "satanic", "blade_mail", "sphere", "monkey_king_bar"],
        ("obsidian_destroyer", Role::Mid) => &["sphere", "cyclone", "sheepstick", "shivas_guard", "octarine_core"],
        ("invoker", Role::Mid) => &["sphere", "cyclone", "blink", "shivas_guard", "wind_waker"],
        ("tinker", Role::Mid) => &["black_king_bar", "sphere", "ghost", "bloodstone", "octarine_core"],
        ("axe", Role::Offlane) => &["lotus_orb", "pipe", "heavens_halberd", "eternal_shroud", "silver_edge"],
        ("mars", Role::Offlane) | ("mars", Role::Mid) => &["lotus_orb", "pipe", "crimson_guard", "heavens_halberd", "satanic"],
        ("centaur", Role::Offlane) => &["black_king_bar", "eternal_shroud", "heavens_halberd", "blade_mail", "refresher"],
        ("tidehunter", Role::Offlane) => &["crimson_guard", "black_king_bar", "heavens_halberd", "octarine_core", "heart"],
        ("bristleback", Role::Offlane) | ("bristleback", Role::Carry) => &["eternal_shroud", "crimson_guard", "pipe", "sange_and_yasha", "octarine_core"],
        ("legion_commander", Role::Offlane) => &["silver_edge", "heavens_halberd", "sphere", "lotus_orb", "satanic"],
        ("earthshaker", Role::Support4) => &["lotus_orb", "glimmer_cape", "pipe", "black_king_bar", "ghost"],
        ("earthshaker", Role::Mid) | ("earthshaker", Role::Offlane) => &["black_king_bar", "shivas_guard", "refresher", "sphere", "overwhelming_blink"],
        ("spirit_breaker", Role::Support4) | ("spirit_breaker", Role::Offlane) => &["blade_mail", "crimson_guard", "pipe", "heavens_halberd", "sheepstick"],
        ("rubick", Role::Support4) => &["lotus_orb", "ghost", "black_king_bar", "sheepstick", "ethereal_blade"],
        ("hoodwink", Role::Support4) | ("hoodwink", Role::Support5) => &["mage_slayer", "glimmer_cape", "lotus_orb", "ghost", "sheepstick"],
        ("lion", Role::Support5) | ("lion", Role::Support4) => &["lotus_orb", "aeon_disk", "ethereal_blade", "octarine_core", "black_king_bar"],
        ("oracle", Role::Support5) | ("oracle", Role::Support4) => &["ghost", "cyclone", "boots_of_bearing", "sheepstick", "octarine_core"],
        ("dazzle", Role::Support5) | ("dazzle", Role::Support4) => &["blink", "lotus_orb", "ghost", "cyclone", "boots_of_bearing"],
        ("crystal_maiden", Role::Support5) | ("crystal_maiden", Role::Support4) => &["ghost", "cyclone", "lotus_orb", "sheepstick", "aether_lens"],
        ("jakiro", Role::Support5) | ("jakiro", Role::Support4) => &["ghost", "lotus_orb", "octarine_core", "shivas_guard", "holy_locket"],
        ("witch_doctor", Role::Support5) | ("witch_doctor", Role::Support4) => &["ghost", "blink", "aeon_disk", "boots_of_bearing", "sheepstick"],
        ("lich", Role::Support5) | ("lich", Role::Support4) => &["ghost", "lotus_orb", "solar_crest", "boots_of_bearing", "cyclone"],
        ("shadow_shaman", Role::Support5) | ("shadow_shaman", Role::Support4) => &["ghost", "lotus_orb", "cyclone", "boots_of_bearing", "sheepstick"],
        ("bane", Role::Support5) | ("bane", Role::Support4) => &["ghost", "cyclone", "black_king_bar", "solar_crest", "sheepstick"],
        ("warlock", Role::Support5) => &["spirit_vessel", "ghost", "boots_of_bearing", "holy_locket", "sheepstick"],
        ("disruptor", Role::Support5) | ("disruptor", Role::Support4) => &["ghost", "lotus_orb", "solar_crest", "boots_of_bearing", "sheepstick"],
        ("marci", Role::Support4) | ("marci", Role::Support5) | ("marci", Role::Carry) => &["basher", "blink", "monkey_king_bar", "nullifier", "lotus_orb"],
        ("dark_willow", Role::Support4) | ("dark_willow", Role::Support5) => &["blink", "cyclone", "force_staff", "glimmer_cape", "octarine_core"],
        ("snapfire", Role::Support4) | ("snapfire", Role::Support5) => &["force_staff", "glimmer_cape", "lotus_orb", "solar_crest", "sheepstick"],
        ("grimstroke", Role::Support4) | ("grimstroke", Role::Support5) => &["lotus_orb", "cyclone", "ghost", "sheepstick", "boots_of_bearing"],
        ("phoenix", Role::Support4) | ("phoenix", Role::Support5) | ("phoenix", Role::Offlane) => &["pipe", "crimson_guard", "heavens_halberd", "shivas_guard", "octarine_core"],
        ("abaddon", Role::Offlane) => &["pipe", "crimson_guard", "heavens_halberd", "sange_and_yasha", "blink"],
        ("abaddon", Role::Support5) | ("abaddon", Role::Support4) => &["pipe", "force_staff", "boots_of_bearing", "octarine_core", "ghost"],
        ("omniknight", Role::Offlane) => &["crimson_guard", "pipe", "radiance", "heavens_halberd", "assault"],
        ("omniknight", Role::Support5) | ("omniknight", Role::Support4) => &["pipe", "ghost", "boots_of_bearing", "cyclone", "blink"],
        ("beastmaster", Role::Offlane) | ("beastmaster", Role::Mid) => &["pipe", "crimson_guard", "lotus_orb", "heavens_halberd", "nullifier"],
        ("lycan", Role::Offlane) | ("lycan", Role::Carry) => &["orchid", "crimson_guard", "heavens_halberd", "desolator", "silver_edge", "monkey_king_bar"],
        ("chen", Role::Support5) | ("chen", Role::Support4) => &["pipe", "crimson_guard", "lotus_orb", "guardian_greaves", "boots_of_bearing"],
        ("monkey_king", Role::Carry) | ("monkey_king", Role::Mid) => &["monkey_king_bar", "nullifier", "silver_edge", "satanic", "sphere"],
        ("sand_king", Role::Offlane) | ("sand_king", Role::Mid) | ("sand_king", Role::Support4) => &["pipe", "crimson_guard", "eternal_shroud", "sheepstick", "heavens_halberd"],
        ("nyx_assassin", Role::Support4) | ("nyx_assassin", Role::Mid) => &["lotus_orb", "ghost", "spirit_vessel", "meteor_hammer", "boots_of_bearing"],
        ("ancient_apparition", Role::Support5) | ("ancient_apparition", Role::Support4) => &["force_staff", "glimmer_cape", "ghost", "cyclone", "sheepstick"],
        ("necrolyte", Role::Mid) | ("necrolyte", Role::Offlane) => &["pipe", "eternal_shroud", "heavens_halberd", "blink", "cyclone"],
        ("leshrac", Role::Mid) | ("leshrac", Role::Offlane) => &["eternal_shroud", "sphere", "lotus_orb", "sheepstick", "aeon_disk"],
        ("kunkka", Role::Mid) | ("kunkka", Role::Offlane) | ("kunkka", Role::Support4) => &["pipe", "crimson_guard", "heavens_halberd", "lotus_orb", "assault"],
        ("pangolier", Role::Mid) | ("pangolier", Role::Offlane) => &["maelstrom", "mage_slayer", "heavens_halberd", "lotus_orb", "pipe"],
        ("slardar", Role::Offlane) | ("slardar", Role::Carry) => &["blade_mail", "silver_edge", "heavens_halberd", "lotus_orb", "pipe"],
        ("primal_beast", Role::Offlane) | ("primal_beast", Role::Mid) => &["eternal_shroud", "pipe", "crimson_guard", "lotus_orb", "radiance"],
        ("dark_seer", Role::Offlane) => &["crimson_guard", "heavens_halberd", "black_king_bar", "aeon_disk", "sheepstick"],
        ("pudge", Role::Offlane) | ("pudge", Role::Support4) | ("pudge", Role::Mid) | ("pudge", Role::Carry) => &["eternal_shroud", "pipe", "crimson_guard", "aether_lens", "ghost"],
        _ => return None,
    })
}

fn style_situational_fallback(
    style: BuildStyle,
    ranged: bool,
    role: Role,
) -> &'static [&'static str] {
    match role {
        Role::Carry => {
            if ranged {
                &["monkey_king_bar", "sphere", "nullifier", "silver_edge", "skadi", "bloodthorn"]
            } else {
                match style {
                    BuildStyle::CarryIllusion => &[
                        "black_king_bar",
                        "sphere",
                        "nullifier",
                        "abyssal_blade",
                        "monkey_king_bar",
                        "bloodthorn",
                    ],
                    _ => &[
                        "monkey_king_bar",
                        "nullifier",
                        "sphere",
                        "silver_edge",
                        "skadi",
                        "sange_and_yasha",
                    ],
                }
            }
        }
        Role::Mid => match style {
            BuildStyle::MidMagicCast => &[
                "sphere",
                "aeon_disk",
                "ghost",
                "shivas_guard",
                "wind_waker",
                "lotus_orb",
            ],
            _ => &[
                "sphere",
                "nullifier",
                "monkey_king_bar",
                "silver_edge",
                "bloodthorn",
                "shivas_guard",
            ],
        },
        Role::Offlane => &[
            "lotus_orb",
            "pipe",
            "crimson_guard",
            "heavens_halberd",
            "eternal_shroud",
            "blade_mail",
        ],
        Role::Support4 => &[
            "ghost",
            "lotus_orb",
            "solar_crest",
            "spirit_vessel",
            "cyclone",
            "pipe",
        ],
        Role::Support5 => &[
            "ghost",
            "lotus_orb",
            "pipe",
            "cyclone",
            "boots_of_bearing",
            "holy_locket",
        ],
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
            .situational
            .iter()
            .any(|i| i.key == "monkey_king_bar" && !i.owned));
        assert!(plan
            .counter_advices
            .iter()
            .any(|c| c.item_key == "monkey_king_bar" && !c.vs_hero.is_empty()));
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
        assert!(!start.core_path[0].target_time_label.is_empty());
        assert!(early.core_path.iter().all(|i| i.target_time_label.contains("мин")));
    }

    #[test]
    fn fountain_spawn_removes_starting_items_and_surfaces_counter_advice() {
        let db = MetaDatabase::default();
        let spawned = NormalizedGameState {
            map: GsiMap {
                clock_time: -40,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: "npc_dota_hero_juggernaut".to_string(),
                level: 1,
                alive: true,
                ..Default::default()
            },
            main_items: vec![(
                "slot0".to_string(),
                GsiItem {
                    name: "item_tango".to_string(),
                    ..Default::default()
                },
            )],
            ..Default::default()
        };

        let enemies = vec!["npc_dota_hero_huskar".to_string()];
        let plan = analyze_live_build(&spawned, Role::Support5, &[], &enemies, &db);
        assert_eq!(plan.stage, MatchBuildStage::Early);
        assert!(!plan.core_path.iter().any(|i| i.key == "tango" || i.key == "branches"));
        assert!(plan.counter_advices.iter().any(|c| c.item_key == "spirit_vessel" && c.message.contains("Huskar")));
    }

    #[test]
    fn starting_pack_fits_600_gold_and_gives_leftover_gold_advice() {
        let db = MetaDatabase::default();
        let stage = resolve_role_build_stages("juggernaut", 8, Role::Carry, &db);
        let pack = fit_600g_starting_pack(&stage.start_items, &db);
        let total_cost: i32 = pack.iter().map(|k| db.item_cost(k)).sum();
        assert!(total_cost <= 600, "start pack cost {total_cost} exceeded 600");

        let pregame_leftover = NormalizedGameState {
            map: GsiMap {
                clock_time: -30,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            player: GsiPlayer {
                gold: 250,
                ..Default::default()
            },
            hero: GsiHero {
                name: "npc_dota_hero_storm_spirit".to_string(),
                level: 1,
                alive: true,
                ..Default::default()
            },
            main_items: vec![(
                "slot0".to_string(),
                GsiItem {
                    name: "item_tango".to_string(),
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        let mid_tip = evaluate_starting_gold_advice(&pregame_leftover, Role::Mid, &[])
            .expect("should give leftover advice");
        assert!(mid_tip.contains("Bottle"));
    }

    #[test]
    fn all_128_heroes_have_consistent_role_builds_and_threats() {
        let db = MetaDatabase::default();
        assert!(crate::coach::heroes::ALL_HEROES.len() >= 120);
        for hero in crate::coach::heroes::ALL_HEROES {
            for &role in hero.roles {
                let resolved = resolve_role_build_stages(hero.key, hero.id, role, &db);
                assert!(!resolved.start_items.is_empty(), "empty start for {}", hero.key);
                assert!(!resolved.early_items.is_empty(), "empty early for {}", hero.key);
                assert!(!resolved.mid_items.is_empty(), "empty mid for {}", hero.key);
                assert!(!resolved.late_items.is_empty(), "empty late for {}", hero.key);
                assert!(
                    !resolved.situational_items.is_empty(),
                    "empty situational for {} ({:?})",
                    hero.key,
                    role
                );
                for sit in &resolved.situational_items {
                    assert!(
                        !resolved.mid_items.contains(sit) && !resolved.late_items.contains(sit),
                        "duplicate situational item {sit} for {} ({:?})",
                        hero.key,
                        role
                    );
                }

                let pack = fit_600g_starting_pack(&resolved.start_items, &db);
                let cost: i32 = pack.iter().map(|k| db.item_cost(k)).sum();
                assert!(cost <= 600, "{} start pack exceeded 600g ({cost})", hero.key);

                if hero.is_ranged {
                    for k in resolved
                        .mid_items
                        .iter()
                        .chain(resolved.late_items.iter())
                        .chain(resolved.situational_items.iter())
                    {
                        assert!(
                            !matches!(k.as_str(), "bfury" | "echo_sabre" | "harpoon" | "abyssal_blade"),
                            "ranged {} should not build melee item {k}",
                            hero.key
                        );
                    }
                }
            }

            let cards = build_board_threat_cards(&[hero.key.to_string()]);
            assert_eq!(cards.len(), 1);
            assert!(!cards[0].title.is_empty());
            assert_ne!(cards[0].tag, "Угроза пика");
        }

        // Before spawning at fountain (StrategyTime / level 0): ONLY starter items, no early/core items
        let pre_spawn = NormalizedGameState {
            map: GsiMap {
                clock_time: 0,
                game_state: "DOTA_GAMERULES_STATE_STRATEGY_TIME".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: "npc_dota_hero_juggernaut".to_string(),
                level: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let start_plan = analyze_live_build(&pre_spawn, Role::Carry, &[], &[], &db);
        assert_eq!(start_plan.stage, MatchBuildStage::Start);
        assert!(start_plan.core_path.iter().all(|i| i.cost < 400));

        // Immediately after appearing on fountain (PreGame, level 1, -80s): ONLY main-game items
        let on_fountain = NormalizedGameState {
            map: GsiMap {
                clock_time: -80,
                game_state: "DOTA_GAMERULES_STATE_PRE_GAME".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 8,
                name: "npc_dota_hero_juggernaut".to_string(),
                level: 1,
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let main_plan = analyze_live_build(&on_fountain, Role::Carry, &[], &[], &db);
        assert_eq!(main_plan.stage, MatchBuildStage::Early);
        assert!(
            !main_plan.core_path.iter().any(|i| is_starting_consumable(&i.key)),
            "fountain spawn still showed starting consumables: {:?}",
            main_plan.core_path.iter().map(|i| &i.key).collect::<Vec<_>>()
        );
    }

    #[test]
    fn storm_spirit_recommends_witch_blade_and_kaya_before_bkb() {
        let mut db = MetaDatabase::default();
        crate::meta::populate_items(
            &mut db,
            r#"{
                "bottle": {"id": 41, "dname": "Bottle", "cost": 675, "created": false},
                "power_treads": {"id": 63, "dname": "Power Treads", "cost": 1400, "created": true},
                "magic_wand": {"id": 36, "dname": "Magic Wand", "cost": 450, "created": true},
                "witch_blade": {"id": 534, "dname": "Witch Blade", "cost": 2775, "created": true},
                "kaya_and_sange": {"id": 273, "dname": "Kaya and Sange", "cost": 4200, "created": true},
                "orchid": {"id": 98, "dname": "Orchid Malevolence", "cost": 3275, "created": true},
                "black_king_bar": {"id": 116, "dname": "Black King Bar", "cost": 4050, "created": true}
            }"#,
        );
        db.raw_hero_builds.insert(
            17,
            RawItemPopularity {
                early_game_items: BTreeMap::from([("41".into(), 900), ("63".into(), 850), ("36".into(), 700)]),
                mid_game_items: BTreeMap::from([("116".into(), 2000), ("534".into(), 1200), ("273".into(), 1100), ("98".into(), 950)]),
                ..Default::default()
            },
        );
        let st = NormalizedGameState {
            map: GsiMap {
                clock_time: 540,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 17,
                name: "npc_dota_hero_storm_spirit".to_string(),
                level: 9,
                alive: true,
                ..Default::default()
            },
            main_items: vec![
                ("slot0".into(), GsiItem { name: "item_bottle".into(), ..Default::default() }),
                ("slot1".into(), GsiItem { name: "item_power_treads".into(), ..Default::default() }),
                ("slot2".into(), GsiItem { name: "item_magic_wand".into(), ..Default::default() }),
            ],
            ..Default::default()
        };
        let enemies = vec!["npc_dota_hero_zeus".to_string(), "npc_dota_hero_lion".to_string()];
        let plan = analyze_live_build(&st, Role::Mid, &[], &enemies, &db);
        let keys: Vec<&str> = plan.core_path.iter().map(|i| i.key.as_str()).collect();
        let wb_pos = keys.iter().position(|&k| k == "witch_blade").expect("witch_blade in storm build");
        let ks_pos = keys.iter().position(|&k| k == "kaya_and_sange").expect("kaya_and_sange in storm build");
        if let Some(bkb_pos) = keys.iter().position(|&k| k == "black_king_bar") {
            assert!(wb_pos < bkb_pos && ks_pos < bkb_pos, "BKB jumped ahead of Storm tempo cores: {keys:?}");
        }
    }

    #[test]
    fn void_spirit_recommends_echo_sabre_before_harpoon() {
        let mut db = MetaDatabase::default();
        crate::meta::populate_items(
            &mut db,
            r#"{
                "bottle": {"id": 41, "dname": "Bottle", "cost": 675, "created": false},
                "power_treads": {"id": 63, "dname": "Power Treads", "cost": 1400, "created": true},
                "magic_wand": {"id": 36, "dname": "Magic Wand", "cost": 450, "created": true},
                "echo_sabre": {"id": 252, "dname": "Echo Sabre", "cost": 2700, "created": true},
                "manta": {"id": 147, "dname": "Manta Style", "cost": 4650, "created": true},
                "ultimate_scepter": {"id": 108, "dname": "Aghanim's Scepter", "cost": 4200, "created": true},
                "black_king_bar": {"id": 116, "dname": "Black King Bar", "cost": 4050, "created": true},
                "harpoon": {"id": 931, "dname": "Harpoon", "cost": 4700, "created": true}
            }"#,
        );
        let st = NormalizedGameState {
            map: GsiMap {
                clock_time: 540,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 126,
                name: "npc_dota_hero_void_spirit".to_string(),
                level: 8,
                alive: true,
                ..Default::default()
            },
            main_items: vec![
                ("slot0".into(), GsiItem { name: "item_bottle".into(), ..Default::default() }),
                ("slot1".into(), GsiItem { name: "item_power_treads".into(), ..Default::default() }),
                ("slot2".into(), GsiItem { name: "item_magic_wand".into(), ..Default::default() }),
            ],
            ..Default::default()
        };
        let plan = analyze_live_build(&st, Role::Mid, &[], &[], &db);
        let keys: Vec<&str> = plan.core_path.iter().map(|i| i.key.as_str()).collect();
        let echo_pos = keys.iter().position(|&k| k == "echo_sabre").expect("echo_sabre should not be suppressed by harpoon");
        if let Some(harpoon_pos) = keys.iter().position(|&k| k == "harpoon") {
            assert!(echo_pos < harpoon_pos, "Harpoon jumped ahead of Echo Sabre: {keys:?}");
        }
    }

    #[test]
    fn all_128_heroes_x_5_roles_valid_and_enemy_adaptive_starting_buy() {
        let db = MetaDatabase::default();
        let spam_enemies = vec!["bristleback".to_string(), "zuus".to_string()];
        let invis_enemies = vec!["riki".to_string(), "bounty_hunter".to_string()];

        for hero in crate::coach::heroes::ALL_HEROES {
            for &role in &Role::ALL {
                let resolved = resolve_role_build_stages(hero.key, hero.id, role, &db);
                assert!(!resolved.start_items.is_empty());
                assert!(
                    resolved.start_items.iter().any(|k| k == "tango"),
                    "{} ({:?}) start buy missing tango",
                    hero.key,
                    role
                );
                let base_cost: i32 = resolved.start_items.iter().map(|k| db.item_cost(k)).sum();
                assert!(
                    base_cost <= 600,
                    "{} ({:?}) start pack cost {base_cost} > 600",
                    hero.key,
                    role
                );
                if hero.is_ranged || role.is_support() {
                    assert!(
                        !resolved.start_items.iter().any(|k| k == "quelling_blade"),
                        "{} ({:?}) should not buy quelling_blade at start",
                        hero.key,
                        role
                    );
                }

                // Enemy draft spell spammers -> magic_stick must fit inside <= 600g
                let spam_pack = adapt_starting_pack_for_enemies(
                    &resolved.start_items,
                    hero.key,
                    hero.is_ranged,
                    role,
                    &spam_enemies,
                    &db,
                );
                let spam_cost: i32 = spam_pack.iter().map(|(k, _)| db.item_cost(k)).sum();
                assert!(spam_cost <= 600);
                assert!(
                    spam_pack.iter().any(|(k, _)| k == "magic_stick"),
                    "{} ({:?}) missing magic_stick vs spammers: {:?}",
                    hero.key,
                    role,
                    spam_pack
                );

                // Enemy invis -> Support4 / Support5 must bring ward_sentry inside <= 600g
                let invis_pack = adapt_starting_pack_for_enemies(
                    &resolved.start_items,
                    hero.key,
                    hero.is_ranged,
                    role,
                    &invis_enemies,
                    &db,
                );
                let invis_cost: i32 = invis_pack.iter().map(|(k, _)| db.item_cost(k)).sum();
                assert!(invis_cost <= 600);
                if role.is_support() {
                    assert!(
                        invis_pack.iter().any(|(k, _)| k == "ward_sentry"),
                        "{} ({:?}) missing ward_sentry vs Riki/BH",
                        hero.key,
                        role
                    );
                }
            }
        }
    }

    #[test]
    fn carry_shadow_fiend_skips_bottle_and_keeps_monotonic_timings() {
        let db = MetaDatabase::default();
        let st = NormalizedGameState {
            map: GsiMap {
                clock_time: 120,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 11,
                name: "npc_dota_hero_nevermore".to_string(),
                level: 3,
                alive: true,
                ..Default::default()
            },
            player: GsiPlayer {
                gold: 600,
                gpm: 450,
                ..Default::default()
            },
            ..Default::default()
        };
        let enemies = vec![
            "zuus".to_string(),
            "drow_ranger".to_string(),
            "vengefulspirit".to_string(),
            "earthshaker".to_string(),
            "lion".to_string(),
        ];

        let carry_plan = analyze_live_build(&st, Role::Carry, &[], &enemies, &db);
        let carry_keys: Vec<&str> = carry_plan.core_path.iter().map(|i| i.key.as_str()).collect();
        assert!(
            !carry_keys.contains(&"bottle"),
            "Carry SF must not recommend Bottle: {carry_keys:?}"
        );
        let dl_pos = carry_keys
            .iter()
            .position(|&k| k == "dragon_lance")
            .expect("dragon_lance present");
        let manta_pos = carry_keys
            .iter()
            .position(|&k| k == "manta")
            .expect("manta present");
        assert!(
            dl_pos < manta_pos,
            "Dragon Lance must precede Manta in Carry SF build: {carry_keys:?}"
        );

        let mid_plan = analyze_live_build(&st, Role::Mid, &[], &enemies, &db);
        let mid_keys: Vec<&str> = mid_plan.core_path.iter().map(|i| i.key.as_str()).collect();
        assert!(
            mid_keys.contains(&"bottle"),
            "Mid SF should keep Bottle: {mid_keys:?}"
        );
    }

    #[test]
    fn counter_items_respect_hero_kit_and_no_bottle_mid_heroes() {
        let db = MetaDatabase::default();
        // Viper has built-in Break (Nethertoxin) and does not build Bottle on Mid
        let st_viper = NormalizedGameState {
            map: GsiMap {
                clock_time: 600,
                game_state: "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS".to_string(),
                ..Default::default()
            },
            hero: GsiHero {
                id: 47,
                name: "npc_dota_hero_viper".to_string(),
                level: 10,
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!hero_uses_bottle("viper", 47, Role::Mid, Some(&st_viper)));
        assert!(hero_uses_bottle("storm_spirit", 17, Role::Mid, None));

        let enemies = vec![
            "axe".to_string(),
            "bristleback".to_string(),
            "drow_ranger".to_string(),
            "death_prophet".to_string(),
            "warlock".to_string(),
        ];
        let viper_plan = analyze_live_build(&st_viper, Role::Mid, &[], &enemies, &db);
        assert!(
            !viper_plan.situational.iter().any(|i| i.key == "silver_edge"),
            "Viper already has Nethertoxin Break and must never get Silver Edge: {:?}",
            viper_plan.situational.iter().map(|i| &i.key).collect::<Vec<_>>()
        );

        // Zeus Mid must never receive MKB or Silver Edge against PA/Bristleback
        let mut st_zeus = st_viper.clone();
        st_zeus.hero.id = 22;
        st_zeus.hero.name = "npc_dota_hero_zuus".to_string();
        let zeus_enemies = vec!["phantom_assassin".to_string(), "bristleback".to_string()];
        let zeus_plan = analyze_live_build(&st_zeus, Role::Mid, &[], &zeus_enemies, &db);
        assert!(
            !zeus_plan
                .situational
                .iter()
                .any(|i| i.key == "monkey_king_bar" || i.key == "silver_edge"),
            "Zeus caster must never receive MKB/Silver Edge: {:?}",
            zeus_plan.situational.iter().map(|i| &i.key).collect::<Vec<_>>()
        );
    }

    #[test]
    fn starter_builds_are_diverse_across_archetypes_and_roles() {
        use std::collections::HashSet;
        let db = MetaDatabase::default();
        let probes = [
            ("juggernaut", 8, Role::Carry),
            ("phantom_assassin", 44, Role::Carry),
            ("templar_assassin", 46, Role::Mid),
            ("storm_spirit", 17, Role::Mid),
            ("axe", 2, Role::Offlane),
            ("crystal_maiden", 5, Role::Support5),
            ("ogre_magi", 84, Role::Support5),
            ("hoodwink", 123, Role::Support4),
        ];
        let mut unique_packs = HashSet::new();
        for &(key, id, role) in &probes {
            let st = resolve_role_build_stages(key, id, role, &db);
            let adapted = adapt_starting_pack_for_enemies(
                &st.start_items,
                key,
                crate::coach::heroes::find_catalog_hero(key).map(|h| h.is_ranged).unwrap_or(false),
                role,
                &["sven".to_string(), "lina".to_string()],
                &db,
            );
            let keys: Vec<String> = adapted.into_iter().map(|(k, _)| k).collect();
            unique_packs.insert(keys);
        }
        assert!(
            unique_packs.len() >= 7,
            "Expected distinct hero-specific starter packs, got only {}: {unique_packs:?}",
            unique_packs.len()
        );
    }

    #[test]
    fn focus_priority_highlights_backline_savers_and_avoids_bait_tanks() {
        let enemies = vec![
            "bristleback".to_string(),
            "dazzle".to_string(),
            "sniper".to_string(),
            "centaur".to_string(),
            "earthshaker".to_string(),
        ];
        let fp = build_focus_priority_advice(&enemies);
        assert!(fp.primary_targets.iter().any(|h| h == "Dazzle"));
        assert!(fp.avoid_first.iter().any(|h| h == "Bristleback"));
        assert!(fp.primary.iter().any(|c| c.hero_key == "dazzle" && c.reason == "Сейв"));
        assert!(fp.avoid.iter().any(|c| c.hero_key == "bristleback" && !c.reason.is_empty()));
        assert!(fp.summary.contains("Фокус №1"));
        assert!(fp.summary.contains("Не врывайся"));

        // Supports prioritize stopping divers/channellers when relevant
        let dive_enemies = vec![
            "slark".to_string(),
            "enigma".to_string(),
            "tidehunter".to_string(),
        ];
        let sup_fp = build_focus_priority_advice_for("lion", Role::Support5, &dive_enemies);
        assert!(sup_fp.primary.iter().any(|c| c.hero_key == "enigma" && c.reason == "Сбей каст"));
        assert!(sup_fp.primary.iter().any(|c| c.hero_key == "slark"));
    }
}
