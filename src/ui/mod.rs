mod visuals;

use crate::audio::{AudioEngine, AudioMode, CueTone, VoiceNarrator, VoiceVerbosity};
use crate::coach::build::{
    analyze_live_build, evaluate_starting_gold_advice, resolve_role_build_stages, LiveBuildPlan,
    MatchBuildStage,
};
use crate::coach::draft::{
    build_live_draft_advice_with_prefs, role_pool_heroes, HeroPoolPrefs, HeroProfile,
};
use crate::coach::heroes::{hero_matches_search, primary_role_for_hero, ALL_HEROES};
use crate::coach::wards::WardAdvisor;
use crate::coach::{
    current_neutral_tier, evaluate_match, format_clock, format_seconds_ru, hero_default_skill,
    pace_rating_label, AlertCategory, AlertPrefs, CoachSnapshot, MatchSimulator,
    NotificationDispatch, Role, RoleAlertPolicy, RoshanTracker, SkillAdvisor, TipSeverity,
};
use crate::gsi::server::{ServerStatus, SharedGsiState, DEFAULT_GSI_PORT, GSI_AUTH_TOKEN};
use crate::gsi::types::{format_hero_name, format_item_name, MatchPhase, NormalizedGameState};
use crate::meta::{
    format_time_ago, normalize_hero_key, normalize_item_key, DecodedIcon, MetaService,
    RuneIconKind, SyncStatus,
};
use crate::overlay::{
    BoardBuildItem, BoardThreatItem, BuildCounterPin, BuildWindowData, BuildWindowItem,
    CoachBoardData, EnemyPresenceStatusKind, HotkeyEvent, MenuOverlayData, MinimapEnemyStripPin,
    MinimapEnemyWardPin, MinimapMissingHeroPin, MinimapOverlayData, MinimapWardPin,
    OverlayController, OverlayHotkey, OverlayHudSnapshot, OverlayPosition, OverlayToast,
};
use crate::vision::{EnemyPresenceStatus, VisionTracker};
use crate::steam::{
    install_gsi_config, install_gsi_config_at_dota_dir, refresh_outdated_gsi_cfg_if_needed,
    scan_steam_environment, LaunchOptionStatus, SteamDiagnostics, VideoMode,
};
use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2, ViewportCommand};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use visuals::{
    draw_account_icon, draw_account_row_icon, draw_ban_icon, draw_crimson_slider,
    draw_crossed_swords_icon, draw_heart_icon, draw_hero_pool_tile, draw_map_legend_icon,
    draw_minimap_showcase_card, draw_pace_gauge, draw_palette_icon, draw_pts_toggle,
    draw_role_icon, draw_screen_preview, draw_segmented_bar, draw_segmented_choices,
    draw_setting_icon, draw_stat_kpi, draw_timer_tile, draw_toast_preview_card,
    draw_window_control_icon, palette, HERO_POOL_TILE_H, MapMarkerKind, SettingIcon,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Home,
    Meta,
    Draft,
    Overlay,
    Match,
    MyHeroes,
    Settings,
    Account,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MyHeroesMode {
    Favorites,
    Ignored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftPickTarget {
    Enemies,
    Allies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MetaRoleFilter {
    All,
    Carry,
    Support,
    Initiator,
    Durable,
    Nuker,
}

impl MetaRoleFilter {
    const ALL: [MetaRoleFilter; 6] = [
        MetaRoleFilter::All,
        MetaRoleFilter::Carry,
        MetaRoleFilter::Support,
        MetaRoleFilter::Initiator,
        MetaRoleFilter::Durable,
        MetaRoleFilter::Nuker,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Все",
            Self::Carry => "Керри",
            Self::Support => "Саппорт",
            Self::Initiator => "Инициатор",
            Self::Durable => "Фронтлейн",
            Self::Nuker => "Маг / Берст",
        }
    }

    fn matches(self, roles: &[String]) -> bool {
        match self {
            Self::All => true,
            Self::Carry => roles.iter().any(|r| r == "Carry"),
            Self::Support => roles.iter().any(|r| r == "Support"),
            Self::Initiator => roles.iter().any(|r| r == "Initiator"),
            Self::Durable => roles.iter().any(|r| r == "Durable"),
            Self::Nuker => roles.iter().any(|r| r == "Nuker"),
        }
    }
}

enum CoachAction {
    StartMatchSim(i32),
    StartDraftSim,
    StopSim,
    ResetTimers,
    TriggerRoshan(i32),
    ResetRoshan,
    ShowCustomToast(OverlayToast),
    NotifyAudio(CueTone, String),
    PlayVoiceSample(VoiceNarrator, i32, i32),
}

struct LiveCoachCore {
    shared_gsi: Arc<SharedGsiState>,
    meta: Arc<MetaService>,
    audio: AudioEngine,
    overlay: OverlayController,

    role: Role,
    audio_mode: AudioMode,
    overlay_toasts: bool,
    overlay_hud: bool,
    board_visible: bool,
    hide_build: bool,
    hide_neutral: bool,
    overlay_pos: OverlayPosition,
    map_wards_enabled: bool,
    minimap_on_left: bool,
    minimap_large: bool,
    alert_prefs: AlertPrefs,
    manual_allies: Vec<String>,
    manual_enemies: Vec<String>,
    preview_hero_key: String,

    alert_dispatch: NotificationDispatch,
    ward_advisor: WardAdvisor,
    vision: VisionTracker,
    skill_advisor: SkillAdvisor,
    notified_item_afford: HashSet<String>,
    notified_start_gold: bool,
    simulator: MatchSimulator,
    roshan: RoshanTracker,
    last_match_id: String,
    last_tick: Instant,

    latest_state: Option<NormalizedGameState>,
    latest_snapshot: Option<CoachSnapshot>,
    latest_build: Option<LiveBuildPlan>,
    pending_ui_role: Option<Role>,
    pending_open_app: bool,
}

impl LiveCoachCore {
    fn new(shared_gsi: Arc<SharedGsiState>, meta: Arc<MetaService>) -> Self {
        let audio = AudioEngine::new();
        let overlay = OverlayController::new(audio.clone());
        overlay.set_position(OverlayPosition::TopCenter);
        overlay.set_toasts_enabled(true);
        overlay.set_hud_enabled(true);
        overlay.set_audio_mode(AudioMode::Chime);
        overlay.set_minimap_config(true, false, true);

        Self {
            shared_gsi,
            meta,
            audio,
            overlay,
            role: Role::Carry,
            audio_mode: AudioMode::Chime,
            overlay_toasts: true,
            overlay_hud: true,
            board_visible: false,
            hide_build: false,
            hide_neutral: false,
            overlay_pos: OverlayPosition::TopCenter,
            map_wards_enabled: true,
            minimap_on_left: true,
            minimap_large: false,
            alert_prefs: AlertPrefs::default(),
            manual_allies: Vec::new(),
            manual_enemies: Vec::new(),
            preview_hero_key: "juggernaut".to_string(),
            alert_dispatch: NotificationDispatch::default(),
            ward_advisor: WardAdvisor::default(),
            vision: VisionTracker::default(),
            skill_advisor: SkillAdvisor::default(),
            notified_item_afford: HashSet::new(),
            notified_start_gold: false,
            simulator: MatchSimulator::default(),
            roshan: RoshanTracker::default(),
            last_match_id: String::new(),
            last_tick: Instant::now(),
            latest_state: None,
            latest_snapshot: None,
            latest_build: None,
            pending_ui_role: None,
            pending_open_app: false,
        }
    }

    fn active_game_state(&mut self) -> Option<NormalizedGameState> {
        let real_state = self
            .shared_gsi
            .latest
            .lock()
            .ok()
            .and_then(|guard| guard.clone());

        if let Some(real) = real_state {
            if real.is_in_match() {
                if self.simulator.active {
                    self.simulator.stop();
                }
                return Some(real);
            }
            if !self.simulator.active {
                return Some(real);
            }
        }

        self.simulator
            .active
            .then(|| self.simulator.build_state(self.role))
    }

    fn combined_5v5(&self, state: Option<&NormalizedGameState>) -> (Vec<String>, Vec<String>) {
        let mut allies = state
            .map(|s| s.draft.allied_picks.clone())
            .unwrap_or_default();
        for det in self.vision.detected_allies() {
            if !allies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(&det))
            {
                allies.push(det);
            }
        }
        for a in &self.manual_allies {
            if !allies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(a))
            {
                allies.push(a.clone());
            }
        }

        let mut enemies = state
            .map(|s| s.draft.enemy_picks.clone())
            .unwrap_or_default();
        for det in self.vision.detected_enemies() {
            if !enemies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(&det))
            {
                enemies.push(det);
            }
        }
        for e in &self.manual_enemies {
            if !enemies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(e))
            {
                enemies.push(e.clone());
            }
        }
        (allies, enemies)
    }

    fn trigger_roshan_killed(&mut self, clock_time: i32) {
        self.roshan.mark_killed(clock_time);
        self.overlay.show_toast(OverlayToast {
            category_tag: AlertCategory::Roshan.badge().to_string(),
            title: "Рошан убит · Аегис 5:00".to_string(),
            severity: TipSeverity::Timing,
            duration: Duration::from_secs(6),
            icon: self.meta.request_item_icon("aegis"),
            sound: Some((CueTone::Timing, "Рошан убит. Аегис на 5 минут.".to_string())),
        });
    }

    fn resolve_toast_icon(
        &self,
        category_tag: &str,
        title: &str,
        hero_fallback: Option<&str>,
    ) -> Option<Arc<crate::meta::DecodedIcon>> {
        match category_tag {
            "ЛОТОС" => self.meta.request_item_icon("famango"),
            "МУДРОСТЬ" => Some(self.meta.request_rune_icon(RuneIconKind::Wisdom)),
            "РУНЫ" => {
                if title.contains("воды") || title.contains("Воды") {
                    Some(self.meta.request_rune_icon(RuneIconKind::Water))
                } else if title.contains("богатства") || title.contains("Богатства") {
                    Some(self.meta.request_rune_icon(RuneIconKind::Bounty))
                } else {
                    Some(self.meta.request_rune_icon(RuneIconKind::Power))
                }
            }
            "ТЕРЗАТЕЛЬ" => self.meta.request_item_icon("aghanims_shard"),
            "РОШАН" | "АЕГИС" => self.meta.request_item_icon("aegis"),
            "ВАРДЫ" => {
                if title.contains("Sentry") {
                    self.meta.request_item_icon("ward_sentry")
                } else {
                    self.meta.request_item_icon("ward_observer")
                }
            }
            "ДРАФТ" => hero_fallback
                .filter(|s| !s.is_empty())
                .and_then(|k| self.meta.request_hero_icon(k))
                .or_else(|| self.meta.request_hero_icon("sven")),
            _ => {
                if title.contains("TP") {
                    self.meta.request_item_icon("tpscroll")
                } else if title.contains("BKB") || title.contains("выжива") {
                    self.meta.request_item_icon("black_king_bar")
                } else if title.contains("обзор") || title.contains("вард") {
                    self.meta.request_item_icon("ward_observer")
                } else {
                    None
                }
            }
        }
    }

    fn dispatch_live_alerts(
        &mut self,
        state: &NormalizedGameState,
        build: Option<&LiveBuildPlan>,
        enemies_5v5: &[String],
    ) {
        if self.alert_prefs.hero_alerts && !self.notified_start_gold {
            if let Some(gold_msg) = evaluate_starting_gold_advice(state, self.role, enemies_5v5) {
                self.notified_start_gold = true;
                self.overlay.show_toast(OverlayToast {
                    category_tag: "СТАРТ".to_string(),
                    title: gold_msg.clone(),
                    severity: TipSeverity::Timing,
                    duration: Duration::from_secs(7),
                    icon: self.meta.request_item_icon("tango"),
                    sound: Some((CueTone::Timing, gold_msg)),
                });
            }
        }

        if self.alert_prefs.roshan {
            if let Some(rosh_alert) = self.roshan.sync_from_gsi(state) {
                let spoken = rosh_alert.title.clone();
                self.overlay.show_toast(OverlayToast {
                    category_tag: rosh_alert.category.badge().to_string(),
                    title: rosh_alert.title,
                    severity: rosh_alert.severity,
                    duration: rosh_alert.duration,
                    icon: self.meta.request_item_icon("aegis"),
                    sound: Some((rosh_alert.tone, spoken)),
                });
            }
        }

        if self.alert_prefs.hero_alerts && state.phase() == MatchPhase::InProgress {
            if let Some((skill_name, ability_key)) = self.skill_advisor.evaluate(state) {
                let ab_icon = self.meta.request_ability_icon_sync(&ability_key);
                self.overlay.show_skill_pill(&skill_name, ab_icon);
            }
        }

        let ward_alert = self
            .ward_advisor
            .evaluate(state, self.role, self.map_wards_enabled);
        if let Some(wa) = ward_alert {
            let tag = wa.category.badge();
            let icon = self.resolve_toast_icon(tag, &wa.title, None);
            let spoken = wa.title.clone();
            self.overlay.show_toast(OverlayToast {
                category_tag: tag.to_string(),
                title: wa.title,
                severity: wa.severity,
                duration: wa.duration,
                icon,
                sound: Some((wa.tone, spoken)),
            });
        }

        let alerts = self.alert_dispatch.collect_alerts(
            state,
            self.role,
            &self.roshan,
            &self.alert_prefs,
        );
        let hero_fallback = if !state.hero.name.is_empty() {
            state.hero.name.as_str()
        } else {
            self.preview_hero_key.as_str()
        };
        for alert in alerts {
            let tag = alert.category.badge();
            let icon = self.resolve_toast_icon(tag, &alert.title, Some(hero_fallback));
            let spoken = alert.title.clone();
            self.overlay.show_toast(OverlayToast {
                category_tag: tag.to_string(),
                title: alert.title,
                severity: alert.severity,
                duration: alert.duration,
                icon,
                sound: Some((alert.tone, spoken)),
            });
        }

        if self.alert_prefs.hero_alerts && state.phase() == MatchPhase::InProgress {
            if let Some(next_item) = build.and_then(|b| b.next_item.as_ref()) {
                if next_item.cost >= 2000
                    && state.player.gold >= next_item.cost
                    && !self.notified_item_afford.contains(&next_item.key)
                {
                    self.notified_item_afford.insert(next_item.key.clone());
                    let title = format!("Хватает на {} ({} з.)", next_item.name, next_item.cost);
                    self.overlay.show_toast(OverlayToast {
                        category_tag: "СБОРКА".to_string(),
                        title: title.clone(),
                        severity: TipSeverity::Neutral,
                        duration: Duration::from_secs(5),
                        icon: self.meta.request_item_icon(&next_item.key),
                        sound: Some((CueTone::Info, title)),
                    });
                }
            }
        }
    }

    fn sync_in_game_hud(&self, state: Option<&NormalizedGameState>, snap: Option<&CoachSnapshot>) {
        let Some((st, s)) = state.zip(snap) else {
            self.overlay.update_hud(OverlayHudSnapshot {
                visible: false,
                in_match: false,
                ..Default::default()
            });
            return;
        };
        if !st.is_in_match() || st.phase() == MatchPhase::Drafting {
            self.overlay.update_hud(OverlayHudSnapshot {
                visible: false,
                in_match: false,
                ..Default::default()
            });
            return;
        }

        let t1 = s.timers.first();
        let t2 = s.timers.get(1);
        let status_pill = if let Some(ref rosh) = s.roshan_status {
            rosh.clone()
        } else {
            s.buyback.label.clone()
        };

        let (farm_badge, farm_severity) = if s.pace.show_cs_benchmark {
            let (lbl, sev) = pace_rating_label(&s.pace);
            let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
            (format!("{lbl} {sign}{}", s.pace.delta_lh), sev)
        } else {
            (String::new(), TipSeverity::Neutral)
        };

        self.overlay.update_hud(OverlayHudSnapshot {
            visible: true,
            in_match: true,
            clock_label: format_clock(st.map.clock_time),
            timer1_label: t1
                .map(|t| format!("{} {}", t.label, format_clock(t.seconds_left)))
                .unwrap_or_default(),
            timer1_hot: t1.map(|t| t.highlight).unwrap_or(false),
            timer2_label: t2
                .map(|t| format!("{} {}", t.label, format_clock(t.seconds_left)))
                .unwrap_or_default(),
            timer2_hot: t2.map(|t| t.highlight).unwrap_or(false),
            status_pill,
            status_ready: s.roshan_status.is_none() && s.buyback.ready,
            farm_badge,
            farm_severity,
        });
    }

    fn sync_coach_board(
        &self,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
        build: Option<&LiveBuildPlan>,
    ) {
        let Some((st, s)) = state.zip(snap) else {
            let (allies_5v5, enemies_5v5) = self.combined_5v5(state);
            let mut active_key = state
                .map(|st| normalize_hero_key(&st.hero.name))
                .filter(|k| !k.is_empty())
                .unwrap_or_else(|| self.preview_hero_key.clone());
            if active_key.is_empty() {
                active_key = "juggernaut".to_string();
            }

            let resolved_id = self
                .meta
                .db
                .lock()
                .ok()
                .and_then(|db| db.find_hero(&active_key).map(|h| h.id))
                .unwrap_or(0);
            if resolved_id > 0 {
                self.meta.ensure_hero_details(resolved_id);
            }

            let mut preview_st = state.cloned().unwrap_or_default();
            preview_st.hero.name = if active_key.starts_with("npc_dota_hero_") {
                active_key.clone()
            } else {
                format!("npc_dota_hero_{active_key}")
            };
            preview_st.hero.id = resolved_id;
            preview_st.map.clock_time = 0;

            let preview_build = self.meta.db.lock().ok().map(|db| {
                analyze_live_build(&preview_st, self.role, &allies_5v5, &enemies_5v5, &db)
            });

            let build_items = preview_build
                .as_ref()
                .map(|b| {
                    b.core_path
                        .iter()
                        .take(5)
                        .map(|it| BoardBuildItem {
                            label: if it.cost > 0 {
                                format!("{} · {} з. · {}", it.name, it.cost, it.target_time_label)
                            } else {
                                format!("{} · {}", it.name, it.target_time_label)
                            },
                            owned: false,
                            highlighted: b
                                .next_item
                                .as_ref()
                                .map(|n| n.key == it.key)
                                .unwrap_or(false),
                            icon: self.meta.request_item_icon(&it.key),
                        })
                        .collect()
                })
                .unwrap_or_default();

            let threats = preview_build
                .as_ref()
                .map(|b| {
                    b.board_threats
                        .iter()
                        .map(|t| BoardThreatItem {
                            title: t.title.clone(),
                            tag: t.tag.clone(),
                            icon: self
                                .meta
                                .cached_hero_portrait_if_ready(&t.hero_key)
                                .or_else(|| self.meta.request_hero_icon(&t.hero_key)),
                        })
                        .collect()
                })
                .unwrap_or_default();

            let hero_display = format_hero_name(&preview_st.hero.name);
            let (def_sk_name, def_sk_key) = hero_default_skill(&active_key);
            let is_drafting = state
                .map(|st| st.phase() == MatchPhase::Drafting)
                .unwrap_or(false);

            self.overlay.update_board(CoachBoardData {
                hero_kda_badge: format!("{hero_display} · {}", self.role.label()),
                advice_title: if is_drafting {
                    format!("Драфт · {hero_display}")
                } else {
                    format!("Сборка · {hero_display}")
                },
                advice_detail: String::new(),
                skill_hint: format!("Начни с: {def_sk_name}"),
                skill_icon: self.meta.request_ability_icon(def_sk_key),
                build_stage_tag: preview_build
                    .as_ref()
                    .map(|b| b.stage.short_tag().to_string())
                    .unwrap_or_else(|| "СТАРТ".to_string()),
                build_items,
                neutral_title: "НЕЙТРАЛКА · ТИР 1".to_string(),
                neutral_detail: "Доступна с 0:00".to_string(),
                pace_summary: "Крипы: —".to_string(),
                pace_ratio: 0.5,
                cs_detail: "Денаи: — · GPM —".to_string(),
                farm_badge: String::new(),
                farm_severity: TipSeverity::Neutral,
                buyback_summary: "Выкуп: —".to_string(),
                threats,
                hide_build: self.hide_build,
                hide_neutral: self.hide_neutral,
            });
            return;
        };

        let hero_kda_badge = if !st.hero.name.is_empty() {
            format!(
                "{} · Ур. {} · КДА {}/{}/{}",
                format_hero_name(&st.hero.name),
                st.hero.level,
                st.player.kills,
                st.player.deaths,
                st.player.assists
            )
        } else {
            format!(
                "КДА {} / {} / {}",
                st.player.kills, st.player.deaths, st.player.assists
            )
        };

        let (def_sk_name, def_sk_key) = hero_default_skill(&st.hero.name);
        let skill_hint = self
            .skill_advisor
            .current_recommendation
            .as_deref()
            .map(|sk| format!("Прокачай: {sk}"))
            .unwrap_or_else(|| format!("Далее: {def_sk_name}"));
        let skill_icon = self
            .skill_advisor
            .current_ability_key
            .as_deref()
            .and_then(|k| self.meta.request_ability_icon(k))
            .or_else(|| self.meta.request_ability_icon(def_sk_key));

        let build_items = build
            .map(|b| {
                b.core_path
                    .iter()
                    .take(5)
                    .map(|it| BoardBuildItem {
                        label: if it.owned {
                            format!("Есть: {}", it.name)
                        } else if it.cost > 0 {
                            format!("{} · {} з. · {}", it.name, it.cost, it.target_time_label)
                        } else {
                            format!("{} · {}", it.name, it.target_time_label)
                        },
                        owned: it.owned,
                        highlighted: !it.owned
                            && b.next_item
                                .as_ref()
                                .map(|n| n.key == it.key)
                                .unwrap_or(false),
                        icon: self.meta.request_item_icon(&it.key),
                    })
                    .collect()
            })
            .unwrap_or_default();

        let tier = current_neutral_tier(st.map.clock_time);
        let neutral_title = format!("НЕЙТРАЛКА · ТИР {tier}");
        let neutral_detail = st
            .neutral_item
            .as_ref()
            .map(|n| format!("Экипировано: {}", format_item_name(&n.name)))
            .unwrap_or_else(|| format!("Свободный слот — скрафти тир {tier}"));

        let pace_summary = if s.pace.show_cs_benchmark {
            let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
            format!(
                "Крипы: {} / {} ({}{})",
                s.pace.actual_lh, s.pace.expected_lh, sign, s.pace.delta_lh
            )
        } else {
            format!("Крипы: {} · Денаи: {}", s.pace.actual_lh, s.pace.denies)
        };
        let pace_ratio = if s.pace.expected_lh > 0 {
            (s.pace.actual_lh as f32 / (s.pace.expected_lh as f32 * 1.25)).clamp(0.1, 1.0)
        } else {
            0.5
        };
        let (farm_badge_lbl, farm_severity) = if s.pace.show_cs_benchmark {
            let (lbl, sev) = pace_rating_label(&s.pace);
            (lbl.to_string(), sev)
        } else {
            (String::new(), TipSeverity::Neutral)
        };
        let cs_detail = format!(
            "Денаи: {} · GPM {} · {} з.",
            s.pace.denies, st.player.gpm, st.player.gold
        );

        let buyback_summary = if let Some(ref rosh) = s.roshan_status {
            format!("{} · {}", s.buyback.label, rosh)
        } else {
            s.buyback.label.clone()
        };

        let threats = build
            .map(|b| {
                b.board_threats
                    .iter()
                    .map(|t| BoardThreatItem {
                        title: t.title.clone(),
                        tag: t.tag.clone(),
                        icon: self
                            .meta
                            .cached_hero_portrait_if_ready(&t.hero_key)
                            .or_else(|| self.meta.request_hero_icon(&t.hero_key)),
                    })
                    .collect()
            })
            .unwrap_or_default();

        self.overlay.update_board(CoachBoardData {
            hero_kda_badge,
            advice_title: s.tip.headline.clone(),
            advice_detail: s.tip.detail.clone(),
            skill_hint,
            skill_icon,
            build_stage_tag: build
                .as_ref()
                .map(|b| b.stage.short_tag().to_string())
                .unwrap_or_default(),
            build_items,
            neutral_title,
            neutral_detail,
            pace_summary,
            pace_ratio,
            cs_detail,
            farm_badge: farm_badge_lbl,
            farm_severity,
            buyback_summary,
            threats,
            hide_build: self.hide_build,
            hide_neutral: self.hide_neutral,
        });
    }

    fn sync_build_window(
        &self,
        state: Option<&NormalizedGameState>,
        build: Option<&LiveBuildPlan>,
    ) {
        let Some((st, plan)) = state.zip(build) else {
            self.overlay.update_build_window(BuildWindowData::default());
            return;
        };
        if self.hide_build || !st.is_in_match() || st.phase() == MatchPhase::PostGame {
            self.overlay.update_build_window(BuildWindowData::default());
            return;
        }

        let items: Vec<BuildWindowItem> = plan
            .core_path
            .iter()
            .take(5)
            .map(|it| BuildWindowItem {
                name: it.name.clone(),
                cost: it.cost,
                target_time: it.target_time_label.clone(),
                owned: it.owned,
                affordable: !it.owned && it.cost > 0 && st.player.gold >= it.cost,
                is_counter: false,
                icon: self.meta.request_item_icon(&it.key),
            })
            .collect();

        let mut counters: Vec<BuildCounterPin> = Vec::new();
        if plan.stage != MatchBuildStage::Start {
            for adv in &plan.counter_advices {
                let name = self
                    .meta
                    .db
                    .lock()
                    .ok()
                    .map(|db| db.item_display_name(&adv.item_key))
                    .unwrap_or_else(|| format_item_name(&adv.item_key));
                let cost = self
                    .meta
                    .db
                    .lock()
                    .ok()
                    .map(|db| db.item_cost(&adv.item_key))
                    .unwrap_or(0);
                if !counters.iter().any(|c| c.name == name) {
                    counters.push(BuildCounterPin {
                        name,
                        vs_hero: adv.vs_hero.clone(),
                        cost,
                        owned: false,
                        affordable: cost > 0 && st.player.gold >= cost,
                        icon: self.meta.request_item_icon(&adv.item_key),
                        hero_icon: self.hero_icon_for_vs_label(&adv.vs_hero),
                    });
                }
            }
            for sit in &plan.situational {
                if !counters.iter().any(|c| c.name == sit.name) {
                    counters.push(BuildCounterPin {
                        name: sit.name.clone(),
                        vs_hero: sit.vs_label.clone(),
                        cost: sit.cost,
                        owned: sit.owned,
                        affordable: !sit.owned && sit.cost > 0 && st.player.gold >= sit.cost,
                        icon: self.meta.request_item_icon(&sit.key),
                        hero_icon: self.hero_icon_for_vs_label(&sit.vs_label),
                    });
                }
            }
            counters.truncate(3);
        }

        self.overlay.update_build_window(BuildWindowData {
            visible: true,
            stage_tag: plan.stage.short_tag().to_string(),
            role_label: self.role.label().to_string(),
            counters,
            items,
        });
    }

    fn hero_icon_for_vs_label(&self, vs_label: &str) -> Option<Arc<DecodedIcon>> {
        let raw = vs_label
            .trim()
            .strip_prefix("vs ")
            .unwrap_or(vs_label)
            .trim();
        if raw.is_empty() {
            return None;
        }
        let found = ALL_HEROES.iter().find(|h| {
            h.key.eq_ignore_ascii_case(raw) || format_hero_name(h.key).eq_ignore_ascii_case(raw)
        })?;
        self.meta
            .cached_hero_portrait_if_ready(found.key)
            .or_else(|| self.meta.request_hero_icon(found.key))
    }

    fn sync_minimap_overlay(&self, state: Option<&NormalizedGameState>) {
        let in_match = state
            .map(|s| matches!(s.phase(), MatchPhase::PreGame | MatchPhase::InProgress))
            .unwrap_or(false);
        if !in_match {
            self.overlay.update_minimap(MinimapOverlayData::default());
            return;
        }

        let clock_time = state.map(|s| s.map.clock_time).unwrap_or(0);
        let ward_spots = self
            .ward_advisor
            .active_spots
            .iter()
            .map(|s| MinimapWardPin {
                kind: s.kind,
                u: s.u,
                v: s.v,
            })
            .collect();

        let missing_heroes = self
            .vision
            .confirmed_missing_markers(clock_time, &self.meta)
            .into_iter()
            .map(|m| MinimapMissingHeroPin {
                hero_name: m.hero_name,
                u: m.u,
                v: m.v,
                missing_secs: m.missing_secs,
                icon: m.icon,
            })
            .collect();

        let enemy_wards = self
            .vision
            .enemy_ward_markers()
            .into_iter()
            .map(|w| MinimapEnemyWardPin {
                u: w.u,
                v: w.v,
                is_sentry: w.is_sentry,
                remaining_secs: w.remaining_secs,
            })
            .collect();

        let extra_enemies: Vec<String> = state
            .map(|st| {
                let mut list = st.draft.enemy_picks.clone();
                let my_team = st.my_team_id();
                for sh in &st.spectator_heroes {
                    let is_enemy = my_team.map(|mt| sh.team != mt).unwrap_or(sh.team == 3);
                    if is_enemy && !sh.hero.name.is_empty() && !list.contains(&sh.hero.name) {
                        list.push(sh.hero.name.clone());
                    }
                }
                for e in &self.manual_enemies {
                    if !list.iter().any(|x| x == e) {
                        list.push(e.clone());
                    }
                }
                list
            })
            .unwrap_or_default();

        let dead_enemies: Vec<String> = state
            .map(|st| {
                let my_team = st.my_team_id();
                st.spectator_heroes
                    .iter()
                    .filter(|sh| {
                        let is_enemy = my_team.map(|mt| sh.team != mt).unwrap_or(sh.team == 3);
                        is_enemy && !sh.hero.alive && !sh.hero.name.is_empty()
                    })
                    .map(|sh| sh.hero.name.clone())
                    .collect()
            })
            .unwrap_or_default();

        // Show the Enemy Strip ONLY when all 5 enemy heroes are confirmed (clean HD icons, zero allies).
        let enemy_strip: Vec<MinimapEnemyStripPin> = self
            .vision
            .confirmed_minimap_strip(&extra_enemies, &dead_enemies, clock_time, &self.meta)
            .into_iter()
            .map(|ep| MinimapEnemyStripPin {
                hero_name: ep.hero_name,
                status: match ep.status {
                    EnemyPresenceStatus::Visible => EnemyPresenceStatusKind::Visible,
                    EnemyPresenceStatus::Missing(_) => EnemyPresenceStatusKind::Missing,
                    EnemyPresenceStatus::Unknown => EnemyPresenceStatusKind::Unknown,
                },
                missing_secs: match ep.status {
                    EnemyPresenceStatus::Missing(s) => s,
                    _ => 0,
                },
                icon: ep.icon,
                scanning: false,
            })
            .collect();

        self.overlay.update_minimap(MinimapOverlayData {
            in_match: true,
            ward_spots,
            missing_heroes,
            enemy_wards,
            enemy_strip,
        });
    }

    fn sync_menu_overlay(&self, state: Option<&NormalizedGameState>) {
        let in_match = state.map(|s| s.is_in_match()).unwrap_or(false);
        let live_dot = if state.is_some() {
            [68, 186, 130, 255]
        } else {
            [224, 70, 94, 255]
        };
        self.overlay.update_menu(MenuOverlayData {
            visible: !in_match,
            role: self.role,
            live_dot,
        });
    }

    /// Evaluates live game state, fires in-game alerts/pills, and syncs overlays.
    /// Runs from a dedicated background thread so minimized/occluded windows never pause overlays.
    fn step(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.25);
        self.last_tick = now;

        if self.simulator.active {
            self.simulator.tick(dt);
        }

        let current_state = self.active_game_state();

        for ev in self.overlay.poll_hotkeys() {
            match ev {
                HotkeyEvent::RoshanKilled => {
                    let clock = current_state.as_ref().map(|s| s.map.clock_time).unwrap_or(0);
                    self.trigger_roshan_killed(clock);
                }
                HotkeyEvent::ToggleBoard => {
                    self.board_visible = !self.board_visible;
                }
                HotkeyEvent::ToggleHud => {
                    self.overlay_hud = !self.overlay_hud;
                }
                HotkeyEvent::CycleAudio => {
                    self.audio_mode = if self.audio_mode == AudioMode::Muted {
                        AudioMode::Chime
                    } else {
                        AudioMode::Muted
                    };
                    self.overlay.set_audio_mode(self.audio_mode);
                    if self.audio_mode != AudioMode::Muted {
                        self.audio
                            .notify(self.audio_mode, CueTone::Info, "Звук включён");
                    }
                }
                HotkeyEvent::MenuSelectRole(r) => {
                    self.role = r;
                    self.pending_ui_role = Some(r);
                    self.audio.notify(
                        self.audio_mode,
                        CueTone::Info,
                        &format!("Выбрана роль: {}", r.label()),
                    );
                }
                HotkeyEvent::MenuOpenApp => {
                    self.pending_open_app = true;
                }
                HotkeyEvent::MenuStartSimMatch => {
                    self.apply_action(CoachAction::StartMatchSim(158));
                }
                HotkeyEvent::MenuToggleBoard => {
                    self.board_visible = !self.board_visible;
                    self.overlay.set_board_visible(self.board_visible);
                }
            }
        }

        if let Some(ref st) = current_state {
            if !st.map.matchid.is_empty() && st.map.matchid != "0" {
                let real_match_changed = !self.last_match_id.is_empty()
                    && self.last_match_id != "0"
                    && st.map.matchid != self.last_match_id;
                self.last_match_id = st.map.matchid.clone();
                if real_match_changed {
                    self.roshan.reset();
                    self.alert_dispatch.reset();
                    self.ward_advisor.reset();
                    self.vision.reset();
                    self.skill_advisor.reset();
                    self.notified_item_afford.clear();
                    self.notified_start_gold = false;
                }
            }
            if !st.hero.name.is_empty() || st.hero.id > 0 {
                let hero_id = if st.hero.id > 0 {
                    st.hero.id
                } else {
                    self.meta
                        .db
                        .lock()
                        .ok()
                        .and_then(|db| db.find_hero(&st.hero.name).map(|h| h.id))
                        .unwrap_or(0)
                };
                if hero_id > 0 {
                    self.meta.ensure_hero_details(hero_id);
                }
            }
        }

        let (_, pre_enemies) = self.combined_5v5(current_state.as_ref());
        self.vision.update(
            current_state.as_ref(),
            &pre_enemies,
            self.minimap_on_left,
            self.minimap_large,
            &self.meta,
        );

        let coach_snapshot = current_state
            .as_ref()
            .filter(|s| s.is_in_match())
            .map(|s| evaluate_match(s, self.role, &self.roshan));

        let (allies_5v5, enemies_5v5) = self.combined_5v5(current_state.as_ref());
        let live_build = current_state
            .as_ref()
            .filter(|s| s.is_in_match() && !s.hero.name.is_empty())
            .and_then(|st| {
                self.meta
                    .db
                    .lock()
                    .ok()
                    .map(|db| analyze_live_build(st, self.role, &allies_5v5, &enemies_5v5, &db))
            });

        if let Some(ref st) = current_state {
            if st.is_in_match() {
                self.dispatch_live_alerts(st, live_build.as_ref(), &enemies_5v5);
            }
        }

        self.sync_in_game_hud(current_state.as_ref(), coach_snapshot.as_ref());
        self.sync_coach_board(
            current_state.as_ref(),
            coach_snapshot.as_ref(),
            live_build.as_ref(),
        );
        self.sync_build_window(current_state.as_ref(), live_build.as_ref());
        self.sync_minimap_overlay(current_state.as_ref());
        self.sync_menu_overlay(current_state.as_ref());

        self.latest_state = current_state;
        self.latest_snapshot = coach_snapshot;
        self.latest_build = live_build;
    }

    fn apply_action(&mut self, action: CoachAction) {
        match action {
            CoachAction::StartMatchSim(t) => {
                self.roshan.reset();
                self.alert_dispatch.reset();
                self.ward_advisor.reset();
                self.vision.reset();
                self.notified_item_afford.clear();
                self.notified_start_gold = false;
                self.simulator.start_match(t);
            }
            CoachAction::StartDraftSim => {
                self.alert_dispatch.reset();
                self.ward_advisor.reset();
                self.vision.reset();
                self.notified_start_gold = false;
                self.simulator.start_draft();
            }
            CoachAction::StopSim => {
                self.simulator.stop();
            }
            CoachAction::ResetTimers => {
                self.alert_dispatch.reset();
                self.ward_advisor.reset();
                self.notified_start_gold = false;
            }
            CoachAction::TriggerRoshan(clock) => {
                self.trigger_roshan_killed(clock);
            }
            CoachAction::ResetRoshan => {
                self.roshan.reset();
            }
            CoachAction::ShowCustomToast(mut t) => {
                if t.icon.is_none() {
                    let hero_fb = self
                        .latest_state
                        .as_ref()
                        .map(|s| s.hero.name.as_str())
                        .filter(|n| !n.is_empty())
                        .unwrap_or(self.preview_hero_key.as_str());
                    t.icon = self.resolve_toast_icon(&t.category_tag, &t.title, Some(hero_fb));
                }
                self.overlay.show_toast(t);
            }
            CoachAction::NotifyAudio(tone, msg) => {
                self.audio.notify(self.audio_mode, tone, &msg);
            }
            CoachAction::PlayVoiceSample(narrator, rate_pct, vol_pct) => {
                self.audio.update_voice_config(rate_pct, vol_pct, narrator);
                self.audio.speak_sample(narrator, rate_pct, vol_pct);
            }
        }
    }
}

fn spawn_coach_worker(
    core: Arc<Mutex<LiveCoachCore>>,
    shared_gsi: Arc<SharedGsiState>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let mut last_seq = shared_gsi.packet_seq.load(Ordering::Relaxed);
        loop {
            if shared_gsi.shutdown.load(Ordering::Relaxed) {
                break;
            }
            let sim_active = if let Ok(mut guard) = core.lock() {
                guard.step();
                guard.simulator.active
            } else {
                false
            };

            let seq = shared_gsi.packet_seq.load(Ordering::Acquire);
            if seq != last_seq || sim_active {
                last_seq = seq;
                ctx.request_repaint();
            }

            shared_gsi.wait_for_packet_or_timeout(Duration::from_millis(200));
        }
    });
}

pub struct DotaBusterApp {
    shared_gsi: Arc<SharedGsiState>,
    meta: Arc<MetaService>,
    coach_core: Arc<Mutex<LiveCoachCore>>,
    steam_diag: SteamDiagnostics,

    tab: NavTab,
    role: Role,
    audio_mode: AudioMode,
    always_on_top: bool,
    mini_mode: bool,

    overlay_toasts: bool,
    overlay_hud: bool,
    board_visible: bool,
    overlay_pos: OverlayPosition,
    overlay_scale_pct: i32,
    overlay_opacity_pct: i32,
    board_hotkey: OverlayHotkey,
    team_coach_enabled: bool,
    build_above_inventory: bool,
    neutral_tips_enabled: bool,
    voice_verbosity: VoiceVerbosity,
    voice_narrator: VoiceNarrator,
    voice_rate_pct: i32,
    voice_volume_pct: i32,
    subtitles_enabled: bool,
    sound_cues_enabled: bool,
    map_wards_enabled: bool,
    map_farm_route_enabled: bool,
    minimap_on_left: bool,
    minimap_large: bool,
    synced_scale_pct: i32,
    synced_opacity_pct: i32,
    synced_hotkey: OverlayHotkey,
    synced_voice_cfg: (i32, i32, VoiceNarrator),
    alert_prefs: AlertPrefs,
    lotus_before_mid: bool,

    selected_pool_hero: Option<&'static HeroProfile>,
    meta_role_filter: MetaRoleFilter,
    meta_build_role: Role,
    meta_search: String,
    selected_meta_hero_id: u32,

    draft_target: DraftPickTarget,
    manual_allies: Vec<String>,
    manual_enemies: Vec<String>,
    vision_detected_allies: Vec<String>,
    vision_detected_enemies: Vec<String>,
    hero_filter: String,
    hero_pool_prefs: HeroPoolPrefs,
    my_heroes_mode: MyHeroesMode,
    my_heroes_role: Role,
    my_heroes_search: String,
    my_heroes_search_active: bool,
    account_notice: Option<String>,
    account_profile_expanded: bool,
    auto_switched_to_draft: bool,
    auto_switched_to_match: bool,
    sim_active: bool,
    roshan_killed_at_clock: Option<i32>,
    free_games_played: u8,

    item_textures: HashMap<String, egui::TextureHandle>,
    pending_actions: Vec<CoachAction>,

    manual_dota_path: String,
    feedback_msg: Option<(String, bool)>,
    copied_flag_at: Option<Instant>,
}

impl DotaBusterApp {
    pub fn new(cc: &eframe::CreationContext<'_>, shared_gsi: Arc<SharedGsiState>) -> Self {
        if let Ok(mut guard) = shared_gsi.repaint_ctx.lock() {
            *guard = Some(cc.egui_ctx.clone());
        }
        apply_visual_style(&cc.egui_ctx);

        let meta = Arc::new(MetaService::new(cc.egui_ctx.clone()));
        let mut steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
        if refresh_outdated_gsi_cfg_if_needed(&steam_diag, DEFAULT_GSI_PORT, GSI_AUTH_TOKEN) {
            steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
        }
        let minimap_prefs = steam_diag.minimap_prefs.clone();
        let manual_dota_path = steam_diag
            .primary_install()
            .map(|i| i.root.display().to_string())
            .unwrap_or_default();

        let mut core = LiveCoachCore::new(Arc::clone(&shared_gsi), Arc::clone(&meta));
        core.minimap_on_left = minimap_prefs.minimap_on_left;
        core.minimap_large = minimap_prefs.minimap_large;
        core.vision.set_minimap_options(
            minimap_prefs.minimap_hero_size,
            minimap_prefs.minimap_simple_colors,
        );
        core.overlay.set_minimap_config(
            minimap_prefs.minimap_on_left,
            minimap_prefs.minimap_large,
            core.map_wards_enabled,
        );

        let coach_core = Arc::new(Mutex::new(core));
        spawn_coach_worker(
            Arc::clone(&coach_core),
            Arc::clone(&shared_gsi),
            cc.egui_ctx.clone(),
        );

        Self {
            shared_gsi,
            meta,
            coach_core,
            steam_diag,
            tab: NavTab::Home,
            role: Role::Carry,
            audio_mode: AudioMode::Chime,
            always_on_top: false,
            mini_mode: false,
            overlay_toasts: true,
            overlay_hud: true,
            board_visible: false,
            overlay_pos: OverlayPosition::TopCenter,
            overlay_scale_pct: 100,
            overlay_opacity_pct: 100,
            board_hotkey: OverlayHotkey::Tilde,
            team_coach_enabled: true,
            build_above_inventory: true,
            neutral_tips_enabled: true,
            voice_verbosity: VoiceVerbosity::Normal,
            voice_narrator: VoiceNarrator::Vasiliy,
            voice_rate_pct: 100,
            voice_volume_pct: 80,
            subtitles_enabled: true,
            sound_cues_enabled: true,
            map_wards_enabled: true,
            map_farm_route_enabled: true,
            minimap_on_left: minimap_prefs.minimap_on_left,
            minimap_large: minimap_prefs.minimap_large,
            synced_scale_pct: 100,
            synced_opacity_pct: 100,
            synced_hotkey: OverlayHotkey::AltX,
            synced_voice_cfg: (100, 80, VoiceNarrator::Vasiliy),
            alert_prefs: AlertPrefs::default(),
            lotus_before_mid: true,
            selected_pool_hero: None,
            meta_role_filter: MetaRoleFilter::All,
            meta_build_role: Role::Carry,
            meta_search: String::new(),
            selected_meta_hero_id: 8,
            draft_target: DraftPickTarget::Enemies,
            manual_allies: Vec::new(),
            manual_enemies: Vec::new(),
            vision_detected_allies: Vec::new(),
            vision_detected_enemies: Vec::new(),
            hero_filter: String::new(),
            hero_pool_prefs: HeroPoolPrefs::load_from_disk(),
            my_heroes_mode: MyHeroesMode::Favorites,
            my_heroes_role: Role::Carry,
            my_heroes_search: String::new(),
            my_heroes_search_active: false,
            account_notice: None,
            account_profile_expanded: false,
            auto_switched_to_draft: false,
            auto_switched_to_match: false,
            sim_active: false,
            roshan_killed_at_clock: None,
            free_games_played: 0,
            item_textures: HashMap::new(),
            pending_actions: Vec::new(),
            manual_dota_path,
            feedback_msg: None,
            copied_flag_at: None,
        }
    }

    fn select_role(&mut self, new_role: Role) {
        if self.role == new_role {
            return;
        }
        let prev = self.role;
        self.role = new_role;
        self.selected_pool_hero = None;
        if new_role == Role::Mid {
            self.lotus_before_mid = self.alert_prefs.lotus;
            self.alert_prefs.lotus = false;
        } else if prev == Role::Mid && !self.alert_prefs.lotus {
            self.alert_prefs.lotus = self.lotus_before_mid;
        }
    }

    fn set_always_on_top(&mut self, ctx: &egui::Context, enabled: bool) {
        self.always_on_top = enabled;
        let level = if enabled {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
    }

    fn set_mini_mode(&mut self, ctx: &egui::Context, enabled: bool) {
        self.mini_mode = enabled;
        if enabled {
            self.set_always_on_top(ctx, true);
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(390.0, 178.0)));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(Vec2::new(390.0, 178.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(390.0, 178.0)));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(1300.0, 800.0)));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(Vec2::new(1300.0, 800.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(1300.0, 800.0)));
        }
    }

    fn combined_5v5(&self, state: Option<&NormalizedGameState>) -> (Vec<String>, Vec<String>) {
        let mut allies = state
            .map(|s| s.draft.allied_picks.clone())
            .unwrap_or_default();
        for det in &self.vision_detected_allies {
            if !allies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(det))
            {
                allies.push(det.clone());
            }
        }
        for a in &self.manual_allies {
            if !allies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(a))
            {
                allies.push(a.clone());
            }
        }

        let mut enemies = state
            .map(|s| s.draft.enemy_picks.clone())
            .unwrap_or_default();
        for det in &self.vision_detected_enemies {
            if !enemies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(det))
            {
                enemies.push(det.clone());
            }
        }
        for e in &self.manual_enemies {
            if !enemies
                .iter()
                .any(|x| normalize_hero_key(x) == normalize_hero_key(e))
            {
                enemies.push(e.clone());
            }
        }
        (allies, enemies)
    }

    fn handle_tab_auto_switch(&mut self, state: Option<&NormalizedGameState>) {
        let Some(st) = state else {
            self.auto_switched_to_draft = false;
            self.auto_switched_to_match = false;
            return;
        };

        match st.phase() {
            MatchPhase::Drafting => {
                if !self.auto_switched_to_draft && !self.mini_mode {
                    self.tab = NavTab::Draft;
                    self.auto_switched_to_draft = true;
                }
            }
            MatchPhase::PreGame | MatchPhase::InProgress => {
                if !self.auto_switched_to_match && !self.mini_mode {
                    self.tab = NavTab::Match;
                    self.auto_switched_to_match = true;
                }
            }
            MatchPhase::Menu | MatchPhase::PostGame => {
                self.auto_switched_to_draft = false;
                self.auto_switched_to_match = false;
            }
        }
    }

    fn trigger_roshan_killed(&mut self, clock_time: i32) {
        self.pending_actions.push(CoachAction::TriggerRoshan(clock_time));
    }

    fn is_gsi_receiving(&self, state: Option<&NormalizedGameState>) -> bool {
        state
            .map(|s| !s.is_simulated && s.packets_received > 0)
            .unwrap_or(false)
    }
}

impl eframe::App for DotaBusterApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let (
            current_state,
            coach_snapshot,
            live_build,
            prev_board,
            prev_hud,
            prev_audio,
            menu_role,
            open_app,
        ) = if let Ok(mut core) = self.coach_core.lock() {
            self.board_visible = core.board_visible;
            self.overlay_hud = core.overlay_hud;
            self.audio_mode = core.audio_mode;
            self.sim_active = core.simulator.active;
            self.roshan_killed_at_clock = core.roshan.killed_at_clock;
            self.vision_detected_allies = core.vision.detected_allies();
            self.vision_detected_enemies = core.vision.detected_enemies();
            let mr = core.pending_ui_role.take();
            let oa = core.pending_open_app;
            core.pending_open_app = false;
            (
                core.latest_state.clone(),
                core.latest_snapshot.clone(),
                core.latest_build.clone(),
                core.board_visible,
                core.overlay_hud,
                core.audio_mode,
                mr,
                oa,
            )
        } else {
            (
                None,
                None,
                None,
                self.board_visible,
                self.overlay_hud,
                self.audio_mode,
                None,
                false,
            )
        };

        if let Some(r) = menu_role {
            self.select_role(r);
        }
        if open_app {
            self.tab = NavTab::Draft;
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }

        if self.sim_active {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        self.handle_tab_auto_switch(current_state.as_ref());

        let in_match = current_state
            .as_ref()
            .map(|s| s.is_in_match())
            .unwrap_or(false);

        if self.mini_mode {
            let panel_frame = egui::Frame::NONE
                .fill(palette::BG)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 52, 66)))
                .inner_margin(egui::Margin::same(12));
            egui::CentralPanel::default()
                .frame(panel_frame)
                .show(ctx, |ui| {
                    self.render_mini_overlay(
                        ui,
                        ctx,
                        current_state.as_ref(),
                        coach_snapshot.as_ref(),
                    );
                });
        } else {
            egui::TopBottomPanel::top("top_header")
                .exact_height(50.0)
                .frame(
                    egui::Frame::NONE
                        .fill(palette::SIDEBAR_BG)
                        .stroke(Stroke::new(1.0_f32, palette::BORDER))
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ctx, |ui| {
                    self.render_top_bar(ui, ctx, current_state.as_ref());
                });

            egui::SidePanel::left("nav_sidebar")
                .exact_width(232.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(palette::SIDEBAR_BG)
                        .stroke(Stroke::new(1.0_f32, palette::BORDER))
                        .inner_margin(egui::Margin::symmetric(10, 14)),
                )
                .show(ctx, |ui| {
                    self.render_sidebar(ui, current_state.as_ref(), in_match);
                });

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(palette::BG))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::symmetric(24, 18))
                                .show(ui, |ui| {
                                    let avail_w = ui.available_width();
                                    let max_w = 1020.0_f32.min(avail_w);
                                    let side_pad = ((avail_w - max_w) * 0.5).max(0.0);
                                    ui.horizontal_top(|ui| {
                                        ui.add_space(side_pad);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(max_w, ui.available_height()),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_width(max_w);
                                                match self.tab {
                                                    NavTab::Home => {
                                                        self.render_home_tab(
                                                            ui,
                                                            current_state.as_ref(),
                                                            coach_snapshot.as_ref(),
                                                        );
                                                    }
                                                    NavTab::Meta => {
                                                        self.render_meta_tab(ui);
                                                    }
                                                    NavTab::Draft => {
                                                        self.render_draft_tab(ui, current_state.as_ref());
                                                    }
                                                    NavTab::Overlay => {
                                                        self.render_overlay_tab(ui);
                                                    }
                                                    NavTab::Match => {
                                                        self.render_match_tab(
                                                            ui,
                                                            current_state.as_ref(),
                                                            coach_snapshot.as_ref(),
                                                            live_build.as_ref(),
                                                        );
                                                    }
                                                    NavTab::MyHeroes => {
                                                        self.render_my_heroes_tab(ui);
                                                    }
                                                    NavTab::Settings => {
                                                        self.render_settings_tab(
                                                            ui,
                                                            ctx,
                                                            current_state.as_ref(),
                                                        );
                                                    }
                                                    NavTab::Account => {
                                                        self.render_account_tab(ui, ctx);
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });
                        });
                });
        }

        // Sync active preview hero so Coach Board always reflects the user's pick/selection
        let ui_preview_hero = if self.tab == NavTab::Meta {
            self.meta
                .db
                .lock()
                .ok()
                .and_then(|db| db.find_hero_by_id(self.selected_meta_hero_id).map(|h| h.key.clone()))
        } else if let Some(h) = self.selected_pool_hero {
            Some(normalize_hero_key(h.id))
        } else {
            role_pool_heroes(self.role)
                .first()
                .map(|h| normalize_hero_key(h.id))
        }
        .unwrap_or_else(|| "juggernaut".to_string());

        // Sync UI settings & execute pending actions inside CoachCore (preserving dock clicks)
        let actions = std::mem::take(&mut self.pending_actions);
        if let Ok(mut core) = self.coach_core.lock() {
            core.role = self.role;
            core.overlay_toasts = self.overlay_toasts;
            core.overlay_pos = self.overlay_pos;
            core.hide_build = !self.build_above_inventory;
            core.hide_neutral = !self.neutral_tips_enabled;
            core.map_wards_enabled = self.map_wards_enabled;
            core.minimap_on_left = self.minimap_on_left;
            core.minimap_large = self.minimap_large;
            core.alert_prefs = self.alert_prefs.clone();
            core.manual_allies = self.manual_allies.clone();
            core.manual_enemies = self.manual_enemies.clone();
            core.preview_hero_key = ui_preview_hero;

            core.overlay.set_toasts_enabled(self.overlay_toasts);
            core.overlay.set_position(self.overlay_pos);
            core.overlay.set_minimap_config(
                self.minimap_on_left,
                self.minimap_large,
                self.map_wards_enabled,
            );

            if self.overlay_scale_pct != self.synced_scale_pct
                || self.overlay_opacity_pct != self.synced_opacity_pct
            {
                self.synced_scale_pct = self.overlay_scale_pct;
                self.synced_opacity_pct = self.overlay_opacity_pct;
                core.overlay.set_appearance(
                    self.overlay_scale_pct.clamp(50, 150) as u32,
                    self.overlay_opacity_pct.clamp(25, 100) as u32,
                );
            }
            if self.board_hotkey != self.synced_hotkey {
                self.synced_hotkey = self.board_hotkey;
                core.overlay.set_board_hotkey(self.board_hotkey);
            }
            let cur_vcfg = (self.voice_rate_pct, self.voice_volume_pct, self.voice_narrator);
            if cur_vcfg != self.synced_voice_cfg {
                self.synced_voice_cfg = cur_vcfg;
                core.audio.update_voice_config(
                    self.voice_rate_pct,
                    self.voice_volume_pct,
                    self.voice_narrator,
                );
            }

            if self.audio_mode != prev_audio {
                core.audio_mode = self.audio_mode;
                core.overlay.set_audio_mode(self.audio_mode);
            }
            if self.overlay_hud != prev_hud {
                core.overlay_hud = self.overlay_hud;
                core.overlay.set_hud_enabled(self.overlay_hud);
            }
            if self.board_visible != prev_board {
                core.board_visible = self.board_visible;
                core.overlay.set_board_visible(self.board_visible);
            }

            for act in actions {
                core.apply_action(act);
            }
            core.step();
        }

        if !self.mini_mode {
            let outline = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("window_borderless_outline"),
            ));
            outline.rect_stroke(
                ctx.screen_rect(),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Color32::from_rgb(54, 50, 62)),
                egui::StrokeKind::Inside,
            );
        }
    }
}

impl DotaBusterApp {
    fn render_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        state: Option<&NormalizedGameState>,
    ) {
        let drag_zone = ui.max_rect().expand2(Vec2::new(16.0, 10.0));
        let mut buttons_left = drag_zone.right();

        ui.horizontal_centered(|ui| {
            let ready_green = Color32::from_rgb(134, 204, 152);
            let (dot_color, status_text) = match state {
                Some(s) if s.is_simulated => (
                    palette::GOLD,
                    if s.phase() == MatchPhase::Drafting {
                        format!("Тест: Драфт · {}", format_seconds_ru(s.draft.time_remaining))
                    } else {
                        format!("Тест · {}", format_clock(s.map.clock_time))
                    },
                ),
                Some(s) if s.phase() == MatchPhase::Drafting => {
                    (palette::CRIMSON, "Драфт в игре".to_string())
                }
                Some(s) if s.is_in_match() => {
                    let prefix = if s.is_spectating { "Просмотр" } else { "В матче" };
                    (
                        palette::GREEN,
                        format!("{prefix} · {}", format_clock(s.map.clock_time)),
                    )
                }
                Some(_) => (ready_green, "Выбери роль перед матчем".to_string()),
                None if self.steam_diag.is_cfg_ready() => {
                    (ready_green, "Выбери роль перед матчем".to_string())
                }
                None => (palette::GOLD, "Нужно подключение".to_string()),
            };

            ui.label(
                RichText::new("DotaBooster")
                    .font(heading_font(16.0))
                    .color(palette::TEXT),
            );
            ui.label(RichText::new("v0.3").size(11.0).color(palette::SUBTLE));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if header_window_ctrl_button(ui, "hdr_close", false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                if header_window_ctrl_button(ui, "hdr_min", true).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                let access_label = format!(
                    "Бесплатный доступ · {}/3 игр сыграно",
                    self.free_games_played.min(3)
                );
                if header_capsule_pill(ui, &access_label, HeaderPillKind::CrossedSwords).clicked() {
                    self.tab = NavTab::Account;
                }

                let role_resp =
                    header_capsule_pill(ui, &status_text, HeaderPillKind::Dot(dot_color));
                buttons_left = role_resp.rect.left();
                if role_resp.clicked() {
                    self.tab = if state.map(|s| s.is_in_match()).unwrap_or(false) {
                        NavTab::Match
                    } else if state.map(|s| s.phase() == MatchPhase::Drafting).unwrap_or(false) {
                        NavTab::Draft
                    } else if !self.steam_diag.is_cfg_ready() && state.is_none() {
                        NavTab::Settings
                    } else {
                        NavTab::Home
                    };
                }
            });
        });

        // Strictly disjoint left-to-middle drag strip so buttons never share hit-test rect
        let drag_strip = egui::Rect::from_min_max(
            drag_zone.left_top(),
            egui::pos2((buttons_left - 6.0).max(drag_zone.left()), drag_zone.bottom()),
        );
        if drag_strip.width() > 20.0 {
            let drag_resp = ui.interact(
                drag_strip,
                ui.id().with("header_drag_bg"),
                egui::Sense::drag(),
            );
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
    }

    fn render_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        state: Option<&NormalizedGameState>,
        in_match: bool,
    ) {
        let is_draft = state
            .map(|s| s.phase() == MatchPhase::Drafting)
            .unwrap_or(false);

        let nav_items = [
            (NavTab::Home, "Главная", None),
            (NavTab::Meta, "Мета и сборки", None),
            (
                NavTab::Draft,
                "Драфт",
                is_draft.then_some(("LIVE", palette::CRIMSON)),
            ),
            (NavTab::Overlay, "Оверлей в игре", None),
            (
                NavTab::Match,
                "Матч и таймеры",
                (in_match && !is_draft).then_some(("LIVE", palette::GREEN)),
            ),
            (NavTab::MyHeroes, "Мои герои", None),
            (NavTab::Settings, "Настройки", None),
        ];

        ui.spacing_mut().item_spacing.y = 3.0;
        for (tab_id, title, badge) in nav_items {
            let active = self.tab == tab_id;
            let anim_id = ui.make_persistent_id(("sidebar_nav", title));
            let (was_hov, was_prs) = ui
                .ctx()
                .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
            let active_t = smooth_anim_t(ui.ctx(), anim_id.with("act"), active, 16.0);
            let hover_t = smooth_anim_t(ui.ctx(), anim_id.with("hov"), was_hov && !active, 18.0);
            let press_t = smooth_anim_t(ui.ctx(), anim_id.with("prs"), was_prs, 24.0);

            // Paint 100% opaque backgrounds matching SIDEBAR_BG -> hover -> active so nothing bleeds through
            let base_fill = blend_color(
                palette::SIDEBAR_BG,
                Color32::from_rgb(30, 28, 33),
                hover_t,
            );
            let fill = blend_color(base_fill, Color32::from_rgb(42, 40, 44), active_t);
            let fill = blend_color(fill, Color32::from_rgb(56, 36, 44), press_t * 0.55);
            let text_col = blend_color(
                blend_color(palette::MUTED, palette::TEXT, hover_t * 0.72),
                palette::TEXT,
                active_t,
            );

            let row_w = ui.available_width();
            let (rr, resp) =
                ui.allocate_exact_size(Vec2::new(row_w, 36.0), egui::Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let down = resp.is_pointer_button_down_on();
            ui.ctx()
                .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), down)));

            let p = ui.painter();
            let shift = 3.2 * active_t;
            if active_t > 0.01 {
                let crescent_col = blend_color(
                    palette::SIDEBAR_BG,
                    Color32::from_rgb(208, 62, 82),
                    active_t,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(rr.min, Vec2::new(28.0_f32.min(rr.width()), rr.height())),
                    CornerRadius::same(13),
                    crescent_col,
                );
            }
            let pill_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rr.left() + shift, rr.top()),
                rr.max,
            );
            p.rect_filled(pill_rect, CornerRadius::same(13), fill);

            let inner = pill_rect.shrink2(Vec2::new(14.0, 0.0));
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(title).size(13.0).color(text_col))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    if let Some((b_txt, b_col)) = badge {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            status_chip(ui, b_txt, b_col);
                        });
                    }
                },
            );
            if resp.clicked() {
                self.tab = tab_id;
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            // Clickable "Аккаунт" footer button with matching curved crimson crescent
            let acct_active = self.tab == NavTab::Account;
            let anim_id = ui.make_persistent_id("sidebar_account_btn");
            let (was_hov, was_prs) = ui
                .ctx()
                .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
            let active_t = smooth_anim_t(ui.ctx(), anim_id.with("act"), acct_active, 16.0);
            let hover_t = smooth_anim_t(ui.ctx(), anim_id.with("hov"), was_hov && !acct_active, 18.0);
            let press_t = smooth_anim_t(ui.ctx(), anim_id.with("prs"), was_prs, 24.0);

            let base_fill = blend_color(
                palette::SIDEBAR_BG,
                Color32::from_rgb(30, 28, 33),
                hover_t,
            );
            let fill = blend_color(base_fill, Color32::from_rgb(42, 40, 44), active_t);
            let fill = blend_color(fill, Color32::from_rgb(56, 36, 44), press_t * 0.55);
            let acct_col = blend_color(
                blend_color(
                    Color32::from_rgb(156, 152, 166),
                    palette::TEXT,
                    hover_t * 0.72,
                ),
                palette::TEXT,
                active_t,
            );

            let row_w = ui.available_width();
            let (rr, acct_resp) =
                ui.allocate_exact_size(Vec2::new(row_w, 36.0), egui::Sense::click());
            let acct_resp = acct_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let down = acct_resp.is_pointer_button_down_on();
            ui.ctx()
                .data_mut(|d| d.insert_temp(anim_id, (acct_resp.hovered(), down)));

            let p = ui.painter();
            let shift = 3.2 * active_t;
            if active_t > 0.01 {
                let crescent_col = blend_color(
                    palette::SIDEBAR_BG,
                    Color32::from_rgb(208, 62, 82),
                    active_t,
                );
                p.rect_filled(
                    egui::Rect::from_min_size(rr.min, Vec2::new(28.0_f32.min(rr.width()), rr.height())),
                    CornerRadius::same(13),
                    crescent_col,
                );
            }
            let pill_rect = egui::Rect::from_min_max(
                egui::Pos2::new(rr.left() + shift, rr.top()),
                rr.max,
            );
            p.rect_filled(pill_rect, CornerRadius::same(13), fill);

            let inner = pill_rect.shrink2(Vec2::new(14.0, 0.0));
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (r, _) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    draw_account_icon(ui.painter(), r.center(), acct_col);
                    ui.label(
                        RichText::new("Аккаунт")
                            .font(heading_font(13.0))
                            .color(acct_col),
                    );
                },
            );
            if acct_resp.clicked() {
                self.tab = NavTab::Account;
            }

            if self.sim_active {
                ui.add_space(6.0);
                if accent_button(ui, "Остановить тест", true).clicked() {
                    self.pending_actions.push(CoachAction::StopSim);
                }
            }
        });
    }

    fn render_home_tab(
        &mut self,
        ui: &mut egui::Ui,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
    ) {
        let receiving = self.is_gsi_receiving(state);
        let cfg_ready = self.steam_diag.is_cfg_ready();

        ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            // RIGHT COLUMN FIRST: Role Switch + Top 20 Meta (Screen 5: 20 heroes downwards)
            let _right_bottom = {
                let ui = right_ui;
                ui.spacing_mut().item_spacing.y = 6.0;
                card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, 106.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(avail_w);
                            ui.set_height(106.0);
                            ui.label(
                                RichText::new("РОЛЬ НА ИГРУ")
                                    .size(11.0)
                                    .color(palette::MUTED),
                            );
                            ui.add_space(5.0);

                            ui.columns(5, |rcols| {
                                for (idx, r) in Role::ALL.iter().enumerate() {
                                    let ui = &mut rcols[idx];
                                    let selected = self.role == *r;
                                    let fill = if selected {
                                        Color32::from_rgba_unmultiplied(224, 70, 94, 34)
                                    } else {
                                        palette::CARD_ALT
                                    };
                                    let cutout_bg = if selected {
                                        Color32::from_rgb(52, 30, 38)
                                    } else {
                                        palette::CARD_ALT
                                    };
                                    let border = if selected {
                                        palette::CRIMSON
                                    } else {
                                        palette::BORDER
                                    };
                                    let fg = if selected {
                                        palette::CRIMSON
                                    } else {
                                        Color32::from_rgb(172, 168, 180)
                                    };

                                    let resp = egui::Frame::NONE
                                        .fill(fill)
                                        .stroke(Stroke::new(1.0_f32, border))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(egui::Margin::symmetric(2, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.vertical_centered(|ui| {
                                                let (ir, _) = ui.allocate_exact_size(
                                                    Vec2::splat(20.0),
                                                    egui::Sense::hover(),
                                                );
                                                draw_role_icon(
                                                    ui.painter(),
                                                    ir.center(),
                                                    *r,
                                                    fg,
                                                    cutout_bg,
                                                );
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(r.label())
                                                        .size(11.0)
                                                        .color(if selected {
                                                            palette::TEXT
                                                        } else {
                                                            palette::MUTED
                                                        }),
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    if resp.clicked() {
                                        self.select_role(*r);
                                    }
                                }
                            });

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Уведомления в самой игре")
                                        .font(heading_font(13.0))
                                        .color(palette::TEXT),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let _ = draw_pts_toggle(ui, &mut self.overlay_toasts);
                                    },
                                );
                            });
                        },
                    );
                });

                card_frame()
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_width(avail_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("ТОП МЕТЫ")
                                    .size(11.0)
                                    .color(palette::MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if pill_button(ui, "Обновить", false).clicked() {
                                        self.meta.refresh_now();
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);

                        let top_heroes: Vec<(u32, String, String, f32)> = self
                            .meta
                            .db
                            .lock()
                            .map(|db| {
                                db.heroes
                                    .iter()
                                    .filter(|h| h.high_picks >= 300)
                                    .take(20)
                                    .map(|h| (h.id, h.key.clone(), h.name.clone(), h.high_wr))
                                    .collect()
                            })
                            .unwrap_or_default();

                        if top_heroes.is_empty() {
                            ui.label(
                                RichText::new("Загружаем статистику героев...")
                                    .size(12.0)
                                    .color(palette::MUTED),
                            );
                        } else {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let n_top = top_heroes.len();
                            for (idx, (hid, hkey, name, wr)) in top_heroes.into_iter().enumerate() {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(avail_w, 17.5),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(28.0, 17.0),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                ui.set_min_width(28.0);
                                                ui.label(
                                                    RichText::new(format!("#{}", idx + 1))
                                                        .size(11.0)
                                                        .color(palette::GOLD),
                                                );
                                            },
                                        );
                                        hero_icon_widget(
                                            ui,
                                            &self.meta,
                                            &mut self.item_textures,
                                            &hkey,
                                            Vec2::new(26.0, 15.0),
                                        );
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(&name)
                                                        .size(12.0)
                                                        .color(palette::TEXT),
                                                )
                                                .sense(egui::Sense::click()),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.selected_meta_hero_id = hid;
                                            self.meta_build_role = primary_role_for_hero(&hkey);
                                            self.meta.ensure_hero_details(hid);
                                            self.tab = NavTab::Meta;
                                        }
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!("{wr:.1}%"))
                                                        .font(heading_font(11.5))
                                                        .color(palette::GREEN),
                                                );
                                            },
                                        );
                                    },
                                );
                                if idx + 1 < n_top {
                                    ui.add_space(1.0);
                                }
                            }
                        }
                    })
                    .response
                    .rect
                    .bottom()
            };

            // LEFT COLUMN: Compact Status + 10 Role Heroes (2 rows × 5) + System stretched to right_bottom
            {
                let ui = left_ui;
                ui.spacing_mut().item_spacing.y = 6.0;
                hero_card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    let banner_in_match =
                        state.zip(snap).filter(|(st, _)| st.is_in_match()).is_some();
                    let banner_h = if banner_in_match || !cfg_ready { 106.0 } else { 32.0 };
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, banner_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(avail_w);
                            ui.set_height(banner_h);

                            if let Some((st, s)) = state.zip(snap).filter(|(st, _)| st.is_in_match())
                            {
                                ui.label(
                                    RichText::new(&s.tip.headline)
                                        .font(heading_font(20.0))
                                        .color(palette::TEXT),
                                );
                                ui.add_space(4.0);
                                wrapped_text(ui, &s.tip.detail, 12.0, palette::MUTED);
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    let go_label = if st.phase() == MatchPhase::Drafting {
                                        "Открыть драфт →"
                                    } else {
                                        "Открыть матч и сборку →"
                                    };
                                    if accent_button(ui, go_label, true).clicked() {
                                        self.tab = if st.phase() == MatchPhase::Drafting {
                                            NavTab::Draft
                                        } else {
                                            NavTab::Match
                                        };
                                    }
                                    if pill_button(ui, "Тост в игре", false).clicked() {
                                        self.pending_actions.push(CoachAction::ShowCustomToast(
                                            OverlayToast {
                                                category_tag: s.tip.category.badge().to_string(),
                                                title: s.tip.headline.clone(),
                                                severity: s.tip.severity,
                                                duration: Duration::from_secs(6),
                                                icon: None,
                                                sound: None,
                                            },
                                        ));
                                    }
                                });
                            } else {
                                let headline = if receiving {
                                    "Dota 2 подключена, ждём поиск игры"
                                } else if cfg_ready {
                                    "Конфиг готов — запускай Dota 2"
                                } else {
                                    "Подключи Dota 2 за 1 клик"
                                };

                                ui.label(
                                    RichText::new(headline)
                                        .font(heading_font(21.0))
                                        .color(palette::TEXT),
                                );
                                if !cfg_ready {
                                    ui.add_space(12.0);
                                    ui.horizontal_wrapped(|ui| {
                                        if accent_button(ui, "Подключить к игре", true).clicked() {
                                            match install_gsi_config(
                                                &self.steam_diag,
                                                DEFAULT_GSI_PORT,
                                                GSI_AUTH_TOKEN,
                                            ) {
                                                Ok(path) => {
                                                    self.steam_diag =
                                                        scan_steam_environment(DEFAULT_GSI_PORT);
                                                    self.feedback_msg = Some((
                                                        format!(
                                                            "Конфиг записан: {}",
                                                            path.display()
                                                        ),
                                                        false,
                                                    ));
                                                }
                                                Err(e) => self.feedback_msg = Some((e, true)),
                                            }
                                        }
                                    });
                                }
                            }
                        },
                    );
                });

                card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    let pool = role_pool_heroes(self.role);
                    let rows: Vec<&[&HeroProfile]> = pool.chunks(5).collect();
                    let grid_h = if rows.len() > 1 {
                        HERO_POOL_TILE_H * 2.0 + 8.0
                    } else {
                        HERO_POOL_TILE_H
                    };
                    let inner_h = 34.0 + grid_h;
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, inner_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(avail_w);
                            ui.set_height(inner_h);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "ГЕРОИ НА {}",
                                        self.role.label().to_uppercase()
                                    ))
                                    .size(11.0)
                                    .color(palette::MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if pill_button(ui, "Вся мета →", false).clicked() {
                                            self.tab = NavTab::Meta;
                                        }
                                    },
                                );
                            });
                            ui.add_space(6.0);

                            for (row_idx, chunk) in rows.iter().enumerate() {
                                ui.columns(5, |hcols| {
                                    for (idx, hero) in chunk.iter().enumerate() {
                                        let flat_idx = row_idx * 5 + idx;
                                        let is_sel = self
                                            .selected_pool_hero
                                            .map(|h| h.id == hero.id)
                                            .unwrap_or(flat_idx == 0);
                                        let hmodel = hero_model_tex(
                                            &hcols[idx],
                                            &self.meta,
                                            &mut self.item_textures,
                                            hero.id,
                                        );
                                        let hportrait = if hmodel.is_none() {
                                            hero_icon_tex(
                                                &hcols[idx],
                                                &self.meta,
                                                &mut self.item_textures,
                                                hero.id,
                                            )
                                        } else {
                                            None
                                        };
                                        if draw_hero_pool_tile(
                                            &mut hcols[idx],
                                            hero,
                                            hmodel,
                                            hportrait,
                                            is_sel,
                                        )
                                        .clicked()
                                        {
                                            self.selected_pool_hero = Some(hero);
                                        }
                                    }
                                });
                                if row_idx + 1 < rows.len() {
                                    ui.add_space(8.0);
                                }
                            }
                        },
                    );
                });

                card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    ui.label(
                        RichText::new("ПОДКЛЮЧЕНИЕ И СИСТЕМА")
                            .size(11.0)
                            .color(palette::MUTED),
                    );
                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        status_chip(
                            ui,
                            if cfg_ready {
                                "Конфиг GSI: Готов"
                            } else {
                                "Конфиг GSI: Нет"
                            },
                            if cfg_ready {
                                palette::GREEN
                            } else {
                                palette::GOLD
                            },
                        );

                        if receiving {
                            let pkt = state.map(|s| s.packets_received).unwrap_or(0);
                            status_chip(
                                ui,
                                &format!("Поток Dota 2: Активен ({pkt})"),
                                palette::GREEN,
                            );
                        } else if self.steam_diag.launch_option_status
                            == LaunchOptionStatus::Configured
                        {
                            status_chip(ui, "Флаг запуска: Прописан", palette::GREEN);
                        } else {
                            status_chip(ui, "Ожидание пакета от Dota 2", palette::MUTED);
                        }

                        if matches!(self.steam_diag.video_mode, VideoMode::ExclusiveFullscreen) {
                            status_chip(
                                ui,
                                "Полноэкранный (переключи на Без рамки)",
                                palette::RED,
                            );
                        }
                    });

                    if let Some((ref msg, is_err)) = self.feedback_msg {
                        ui.add_space(6.0);
                        wrapped_text(
                            ui,
                            msg,
                            11.5,
                            if is_err { palette::RED } else { palette::GREEN },
                        );
                    }
                });
            }
        });
    }

    fn render_meta_tab(&mut self, ui: &mut egui::Ui) {
        self.meta.ensure_hero_details(self.selected_meta_hero_id);
        ui.spacing_mut().item_spacing.y = 6.0;

        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("МЕТА И СБОРКИ")
                        .font(heading_font(13.5))
                        .color(palette::TEXT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if accent_button(ui, "Обновить", false).clicked() {
                        self.meta.refresh_now();
                    }
                    if let Ok(SyncStatus::Error(err)) = self.meta.db.lock().map(|d| d.status.clone())
                    {
                        ui.label(RichText::new(err).size(11.5).color(palette::RED));
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for rf in MetaRoleFilter::ALL {
                    if pill_button(ui, rf.label(), self.meta_role_filter == rf).clicked() {
                        self.meta_role_filter = rf;
                    }
                }
                stylish_search_box(ui, &mut self.meta_search, "Поиск героя...", 210.0);
            });
        });

        let q = self.meta_search.trim().to_ascii_lowercase();
        let filtered_heroes: Vec<(u32, String, String, f32, u64, u64, Vec<String>)> = self
            .meta
            .db
            .lock()
            .map(|db| {
                db.heroes
                    .iter()
                    .filter(|h| self.meta_role_filter.matches(&h.roles))
                    .filter(|h| hero_matches_search(&h.key, &h.name, &q))
                    .map(|h| {
                        (
                            h.id,
                            h.key.clone(),
                            h.name.clone(),
                            h.high_wr,
                            h.high_picks,
                            h.pro_picks + h.pro_bans,
                            h.roles.clone(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            // RIGHT FIRST: Selected Hero Build Breakdown (tight 5px block gap + exact bottom measurement)
            right_ui.spacing_mut().item_spacing.y = 5.0;
            let right_bottom = {
                let ui = right_ui;
                let selected_role = self.meta_build_role;
                let detail = self.meta.db.lock().ok().and_then(|db| {
                    let hero = db.find_hero_by_id(self.selected_meta_hero_id)?.clone();
                    let plan = resolve_role_build_stages(&hero.key, hero.id, selected_role, &db);
                    let resolve = |keys: &[String]| -> Vec<(String, String, i32)> {
                        keys.iter()
                            .map(|k| (k.clone(), db.item_display_name(k), db.item_cost(k)))
                            .collect()
                    };
                    let stages = (
                        resolve(&plan.start_items),
                        resolve(&plan.early_items),
                        resolve(&plan.mid_items),
                        resolve(&plan.late_items),
                    );
                    Some((hero, stages))
                });

                if let Some((hero, (start, early, mid, late))) = detail {
                    hero_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            hero_icon_widget(
                                ui,
                                &self.meta,
                                &mut self.item_textures,
                                &hero.key,
                                Vec2::new(50.0, 28.0),
                            );
                            ui.label(
                                RichText::new(&hero.name)
                                    .font(heading_font(20.0))
                                    .color(palette::TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    status_chip(
                                        ui,
                                        &format!("WR {:.1}%", hero.high_wr),
                                        palette::GREEN,
                                    );
                                },
                            );
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.5;
                            ui.spacing_mut().button_padding = Vec2::new(8.0, 4.0);
                            ui.label(
                                RichText::new("Позиция:")
                                    .size(11.0)
                                    .color(palette::MUTED),
                            );
                            for r in Role::ALL {
                                if pill_button(ui, r.label(), self.meta_build_role == r).clicked() {
                                    self.meta_build_role = r;
                                }
                            }
                        });
                    });

                    card_frame()
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("АКТУАЛЬНАЯ СБОРКА ПО СТАДИЯМ")
                                    .size(11.0)
                                    .color(palette::MUTED),
                            );
                            ui.add_space(6.0);

                            render_build_stage_with_icons(
                                ui,
                                &self.meta,
                                &mut self.item_textures,
                                "Старт",
                                &start,
                                true,
                            );
                            render_build_stage_with_icons(
                                ui,
                                &self.meta,
                                &mut self.item_textures,
                                "Ранняя игра",
                                &early,
                                true,
                            );
                            render_build_stage_with_icons(
                                ui,
                                &self.meta,
                                &mut self.item_textures,
                                "Мидгейм",
                                &mid,
                                !late.is_empty(),
                            );
                            render_build_stage_with_icons(
                                ui,
                                &self.meta,
                                &mut self.item_textures,
                                "Поздняя игра",
                                &late,
                                false,
                            );
                        })
                        .response
                        .rect
                        .bottom()
                } else {
                    card_frame()
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(
                                    "Выберите героя слева, чтобы увидеть актуальную сборку.",
                                )
                                .size(12.5)
                                .color(palette::MUTED),
                            );
                        })
                        .response
                        .rect
                        .bottom()
                }
            };

            // LEFT: Scrollable Meta Hero List aligned to exact bottom edge of Right column
            {
                let ui = left_ui;
                let target_outer_h = (right_bottom - ui.cursor().top()).max(220.0);
                let inner_h = (target_outer_h - 28.0).max(192.0);
                card_frame_scroll().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, inner_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(avail_w);
                            ui.set_height(inner_h);
                            if filtered_heroes.is_empty() {
                                ui.label(
                                    RichText::new("Нет данных или идёт загрузка...")
                                        .size(12.5)
                                        .color(palette::MUTED),
                                );
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("meta_hero_scroll")
                                    .min_scrolled_height(inner_h)
                                    .max_height(inner_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for (idx, (hid, hkey, name, wr, picks, _pro, roles)) in
                                            filtered_heroes.iter().enumerate()
                                        {
                                            let selected = self.selected_meta_hero_id == *hid;
                                            let resp = egui::Frame::NONE
                                                .fill(if selected {
                                                    palette::CARD_HERO
                                                } else {
                                                    palette::CARD_ALT
                                                })
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if selected {
                                                        palette::CRIMSON
                                                    } else {
                                                        palette::BORDER
                                                    },
                                                ))
                                                .corner_radius(CornerRadius::same(7))
                                                .inner_margin(egui::Margin::symmetric(9, 6))
                                                .show(ui, |ui| {
                                                    let row_w = ui.available_width();
                                                    ui.set_width(row_w);
                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(row_w, 30.0),
                                                        egui::Layout::left_to_right(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "#{}",
                                                                    idx + 1
                                                                ))
                                                                .size(11.5)
                                                                .color(palette::GOLD),
                                                            );
                                                            hero_icon_widget(
                                                                ui,
                                                                &self.meta,
                                                                &mut self.item_textures,
                                                                hkey,
                                                                Vec2::new(36.0, 20.0),
                                                            );
                                                            ui.vertical(|ui| {
                                                                ui.spacing_mut().item_spacing.y =
                                                                    1.0;
                                                                ui.label(
                                                                    RichText::new(name)
                                                                        .font(heading_font(12.5))
                                                                        .color(palette::TEXT),
                                                                );
                                                                ui.label(
                                                                    RichText::new(
                                                                        roles
                                                                            .iter()
                                                                            .take(2)
                                                                            .cloned()
                                                                            .collect::<Vec<_>>()
                                                                            .join(" · "),
                                                                    )
                                                                    .size(10.5)
                                                                    .color(palette::SUBTLE),
                                                                );
                                                            });
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    let wr_col = if *wr >= 52.0 {
                                                                        palette::GREEN
                                                                    } else if *wr >= 49.0 {
                                                                        palette::TEXT
                                                                    } else {
                                                                        palette::CRIMSON
                                                                    };
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "{wr:.1}%"
                                                                        ))
                                                                        .font(heading_font(12.5))
                                                                        .color(wr_col),
                                                                    );
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "{picks} игр"
                                                                        ))
                                                                        .size(10.5)
                                                                        .color(palette::MUTED),
                                                                    );
                                                                },
                                                            );
                                                        },
                                                    );
                                                })
                                                .response
                                                .interact(egui::Sense::click());
                                            if resp.clicked() {
                                                self.selected_meta_hero_id = *hid;
                                                self.meta_build_role =
                                                    primary_role_for_hero(hkey);
                                                self.meta.ensure_hero_details(*hid);
                                            }
                                            ui.add_space(4.0);
                                        }
                                    });
                            }
                        },
                    );
                });
            }
        });
    }

    fn render_draft_tab(&mut self, ui: &mut egui::Ui, state: Option<&NormalizedGameState>) {
        let gsi_allies = state
            .map(|s| s.draft.allied_picks.clone())
            .unwrap_or_default();
        let gsi_enemies = state
            .map(|s| s.draft.enemy_picks.clone())
            .unwrap_or_default();
        let gsi_banned = state
            .map(|s| s.draft.banned_heroes.clone())
            .unwrap_or_default();
        let picked_hero = state.map(|s| s.hero.name.as_str()).unwrap_or("");

        let (combined_allies, combined_enemies) = self.combined_5v5(state);

        let advice = {
            let db_guard = self.meta.db.lock().ok();
            build_live_draft_advice_with_prefs(
                self.role,
                picked_hero,
                &combined_allies,
                &combined_enemies,
                &gsi_banned,
                db_guard.as_deref(),
                &self.hero_pool_prefs,
            )
        };

        for rec in &advice.recommendations {
            if let Ok(db) = self.meta.db.lock() {
                if let Some(mh) = db.find_hero(&rec.hero.id) {
                    let hid = mh.id;
                    drop(db);
                    self.meta.ensure_hero_details(hid);
                }
            }
        }

        ui.columns(2, |cols| {
            let left_bottom;
            // LEFT: 5v5 Team Builder
            {
                let ui = &mut cols[0];
                left_bottom = card_frame_scroll().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::Frame::NONE
                        .inner_margin(egui::Margin {
                            left: 0,
                            right: 10,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("СОСТАВЫ И ДРАФТ")
                                        .size(11.0)
                                        .color(palette::MUTED),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if pill_button(ui, "Тост драфта", false).clicked() {
                                        self.pending_actions.push(CoachAction::ShowCustomToast(OverlayToast {
                                            category_tag: AlertCategory::Draft.badge().to_string(),
                                            title: advice.strategy_headline.clone(),
                                            severity: TipSeverity::Timing,
                                            duration: Duration::from_secs(6),
                                            icon: None,
                                            sound: None,
                                        }));
                                    }
                                    if pill_button(ui, "Тест драфта", false).clicked() {
                                        self.pending_actions.push(CoachAction::StartDraftSim);
                                    }
                                });
                            });

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for r in Role::ALL {
                                    if pill_button(ui, r.label(), self.role == r).clicked() {
                                        self.select_role(r);
                                    }
                                }
                            });

                            ui.add_space(10.0);

                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Союзники ({}/4):", combined_allies.len()))
                                        .size(11.5)
                                        .color(palette::BLUE),
                                );
                                if combined_allies.is_empty() {
                                    ui.label(
                                        RichText::new("не указаны")
                                            .size(11.5)
                                            .color(palette::SUBTLE),
                                    );
                                } else {
                                    for a in &combined_allies {
                                        let from_gsi = gsi_allies.contains(a);
                                        let lbl = if from_gsi {
                                            format_hero_name(a)
                                        } else {
                                            format!("{} ×", format_hero_name(a))
                                        };
                                        if pill_button(ui, &lbl, false).clicked() && !from_gsi {
                                            self.manual_allies.retain(|x| x != a);
                                        }
                                    }
                                }
                            });

                            ui.add_space(4.0);

                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Враги ({}/5):", combined_enemies.len()))
                                        .size(11.5)
                                        .color(palette::CRIMSON),
                                );
                                if combined_enemies.is_empty() {
                                    ui.label(
                                        RichText::new("не указаны")
                                            .size(11.5)
                                            .color(palette::SUBTLE),
                                    );
                                } else {
                                    for e in &combined_enemies {
                                        let from_gsi = gsi_enemies.contains(e);
                                        let lbl = if from_gsi {
                                            format_hero_name(e)
                                        } else {
                                            format!("{} ×", format_hero_name(e))
                                        };
                                        if pill_button(ui, &lbl, true).clicked() && !from_gsi {
                                            self.manual_enemies.retain(|x| x != e);
                                        }
                                    }
                                }
                            });

                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                if pill_button(
                                    ui,
                                    "Добавить: Врагов",
                                    self.draft_target == DraftPickTarget::Enemies,
                                )
                                .clicked()
                                {
                                    self.draft_target = DraftPickTarget::Enemies;
                                }
                                if pill_button(
                                    ui,
                                    "Добавить: Союзников",
                                    self.draft_target == DraftPickTarget::Allies,
                                )
                                .clicked()
                                {
                                    self.draft_target = DraftPickTarget::Allies;
                                }
                                if (!self.manual_enemies.is_empty() || !self.manual_allies.is_empty())
                                    && pill_button(ui, "Очистить", false).clicked()
                                {
                                    self.manual_enemies.clear();
                                    self.manual_allies.clear();
                                }
                            });

                            ui.add_space(6.0);
                            let search_w = ui.available_width();
                            stylish_search_box(
                                ui,
                                &mut self.hero_filter,
                                "Поиск среди всех героев Dota 2...",
                                search_w,
                            );
                            ui.add_space(8.0);
                        });

                    let q = self.hero_filter.trim().to_ascii_lowercase();
                    let mut hero_choices: Vec<(String, String)> = self
                        .meta
                        .db
                        .lock()
                        .ok()
                        .filter(|db| !db.heroes.is_empty())
                        .map(|db| {
                            db.heroes
                                .iter()
                                .filter(|h| hero_matches_search(&h.key, &h.name, &q))
                                .map(|h| (h.key.clone(), h.name.clone()))
                                .collect()
                        })
                        .unwrap_or_else(|| {
                            ALL_HEROES
                                .iter()
                                .filter(|h| hero_matches_search(h.key, h.name, &q))
                                .map(|h| (h.key.to_string(), h.name.to_string()))
                                .collect()
                        });
                    hero_choices.sort_by(|a, b| a.1.cmp(&b.1));

                    ui.label(
                        RichText::new(format!("Доступно героев: {}", hero_choices.len()))
                            .size(10.5)
                            .color(palette::SUBTLE),
                    );
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical()
                        .id_salt("draft_hero_picker_scroll")
                        .max_height(380.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let max_x = ui.cursor().left() + ui.available_width();
                            let font_id = FontId::proportional(11.5);
                            let mut idx = 0usize;
                            while idx < hero_choices.len() {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let row_start_x = ui.cursor().left();
                                    while idx < hero_choices.len() {
                                        let (ref hkey, ref hname) = hero_choices[idx];
                                        let galley = ui.fonts(|f| {
                                            f.layout_no_wrap(
                                                hname.clone(),
                                                font_id.clone(),
                                                palette::TEXT,
                                            )
                                        });
                                        let est_w = galley.size().x + 42.0;
                                        let cursor_x = ui.cursor().left();
                                        if cursor_x > row_start_x + 1.0 && cursor_x + est_w > max_x - 4.0 {
                                            break;
                                        }

                                        let is_enemy = combined_enemies
                                            .iter()
                                            .any(|x| normalize_hero_key(x) == *hkey);
                                        let is_ally = combined_allies
                                            .iter()
                                            .any(|x| normalize_hero_key(x) == *hkey);
                                        let active = match self.draft_target {
                                            DraftPickTarget::Enemies => is_enemy,
                                            DraftPickTarget::Allies => is_ally,
                                        };
                                        if hero_pick_pill(
                                            ui,
                                            &self.meta,
                                            &mut self.item_textures,
                                            hkey,
                                            hname,
                                            active,
                                        )
                                        .clicked()
                                        {
                                            match self.draft_target {
                                                DraftPickTarget::Enemies => {
                                                    if let Some(pos) = self
                                                        .manual_enemies
                                                        .iter()
                                                        .position(|x| normalize_hero_key(x) == *hkey)
                                                    {
                                                        self.manual_enemies.remove(pos);
                                                    } else if !is_ally && self.manual_enemies.len() < 5
                                                    {
                                                        self.manual_enemies.push(hkey.clone());
                                                    }
                                                }
                                                DraftPickTarget::Allies => {
                                                    if let Some(pos) = self
                                                        .manual_allies
                                                        .iter()
                                                        .position(|x| normalize_hero_key(x) == *hkey)
                                                    {
                                                        self.manual_allies.remove(pos);
                                                    } else if !is_enemy
                                                        && self.manual_allies.len() < 4
                                                    {
                                                        self.manual_allies.push(hkey.clone());
                                                    }
                                                }
                                            }
                                        }
                                        idx += 1;
                                    }
                                });
                                if idx < hero_choices.len() {
                                    ui.add_space(4.0);
                                }
                            }
                        });
                })
                .response
                .rect
                .bottom();
            }

            // RIGHT: Ranked Hero Picks aligned to exact bottom edge of Left column
            {
                let ui = &mut cols[1];
                let target_outer_h = (left_bottom - ui.cursor().top()).max(260.0);
                let total_inner_h = (target_outer_h - 28.0).max(232.0);

                card_frame_scroll().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    let inner_top = ui.cursor().top();
                    if let Some(st) = state {
                        if st.phase() == MatchPhase::Drafting && st.draft.time_remaining > 0 {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add_space(10.0);
                                    let turn_txt = if st.draft.active_team > 0 {
                                        let action = if st.draft.is_pick_turn {
                                            "Пик"
                                        } else {
                                            "Бан"
                                        };
                                        format!(
                                            "{action} · {}",
                                            format_seconds_ru(st.draft.time_remaining)
                                        )
                                    } else {
                                        format!(
                                            "Таймер: {}",
                                            format_seconds_ru(st.draft.time_remaining)
                                        )
                                    };
                                    status_chip(ui, &turn_txt, palette::GOLD);
                                },
                            );
                            ui.add_space(6.0);
                        }
                    }

                    let used_h = (ui.cursor().top() - inner_top).max(0.0);
                    let rec_scroll_h = (total_inner_h - used_h).max(400.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, rec_scroll_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(avail_w);
                            ui.set_height(rec_scroll_h);
                            egui::ScrollArea::vertical()
                                .id_salt("draft_rec_scroll")
                                .min_scrolled_height(rec_scroll_h)
                                .max_height(rec_scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let n_recs = advice.recommendations.len();
                                    for (idx, rec) in advice.recommendations.iter().enumerate() {
                                        let highlight = idx == 0 && !combined_enemies.is_empty();
                                        egui::Frame::NONE
                                            .fill(palette::CARD_ALT)
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                if highlight {
                                                    palette::GOLD
                                                } else {
                                                    palette::BORDER
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(egui::Margin::symmetric(10, 7))
                                            .show(ui, |ui| {
                                                let row_w = ui.available_width();
                                                ui.set_width(row_w);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(row_w, 28.0),
                                                    egui::Layout::left_to_right(egui::Align::Center),
                                                    |ui| {
                                                        hero_icon_widget(
                                                            ui,
                                                            &self.meta,
                                                            &mut self.item_textures,
                                                            &rec.hero.id,
                                                            Vec2::new(48.0, 27.0),
                                                        );
                                                        ui.add_space(4.0);
                                                        ui.label(
                                                            RichText::new(&rec.hero.name)
                                                                .font(heading_font(13.5))
                                                                .color(palette::TEXT),
                                                        );
                                                        if rec.is_favorite {
                                                            let (hr, _) = ui.allocate_exact_size(
                                                                Vec2::splat(13.0),
                                                                egui::Sense::hover(),
                                                            );
                                                            draw_heart_icon(
                                                                ui.painter(),
                                                                hr.center(),
                                                                10.0,
                                                                true,
                                                                palette::CRIMSON,
                                                            );
                                                        }
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                let col = if rec.score >= 70 {
                                                                    palette::GREEN
                                                                } else if rec.score >= 50 {
                                                                    palette::TEXT
                                                                } else {
                                                                    palette::CRIMSON
                                                                };
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{}%",
                                                                        rec.score.clamp(10, 99)
                                                                    ))
                                                                    .font(heading_font(13.5))
                                                                    .color(col),
                                                                );
                                                            },
                                                        );
                                                    },
                                                );
                                            });
                                        if idx + 1 < n_recs {
                                            ui.add_space(5.0);
                                        }
                                    }
                                });
                        },
                    );
                });
            }
        });
    }

    fn render_overlay_tab(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            // LEFT: 3 quick overlay settings cards (Screen 3)
            {
                let ui = &mut cols[0];
                ui.spacing_mut().item_spacing.y = 12.0;

                // Card 1: Подсказки, Размер, Видимость, Клавиша
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Eye,
                        "Подсказки",
                        None,
                        &mut self.overlay_toasts,
                    );
                    ui.add_space(8.0);
                    pts_setting_slider_row(
                        ui,
                        SettingIcon::Resize,
                        "Размер",
                        &mut self.overlay_scale_pct,
                        50,
                        150,
                    );
                    ui.add_space(8.0);
                    pts_setting_slider_row(
                        ui,
                        SettingIcon::Layers,
                        "Видимость",
                        &mut self.overlay_opacity_pct,
                        25,
                        100,
                    );
                    ui.add_space(8.0);
                    pts_setting_row(
                        ui,
                        SettingIcon::Keyboard,
                        false,
                        "Клавиша",
                        Some("Держи и нажми на совет, чтобы скрыть"),
                        |ui| {
                            if animated_rounded_choice_button(ui, self.board_hotkey.label()).clicked()
                            {
                                self.board_hotkey = self.board_hotkey.next();
                            }
                        },
                    );
                });

                // Card 2: Командный тренер
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Users,
                        "Командный тренер",
                        None,
                        &mut self.team_coach_enabled,
                    );
                });

                // Card 3: Сборка над инвентарём + Подсказка по нейтралкам
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Coins,
                        "Сборка над инвентарём",
                        None,
                        &mut self.build_above_inventory,
                    );
                    ui.add_space(8.0);
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Sparkles,
                        "Подсказка по нейтралкам",
                        None,
                        &mut self.neutral_tips_enabled,
                    );
                });
            }

            // RIGHT: Event alerts card (Screen 4)
            {
                let ui = &mut cols[1];
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new("УВЕДОМЛЕНИЯ О СОБЫТИЯХ")
                            .size(11.0)
                            .color(palette::MUTED),
                    );
                    ui.add_space(4.0);
                    let _ = toggle_row(
                        ui,
                        "Мини-таймеры в углу",
                        "Компактная полоса с 2 ближайшими таймингами и выкупом",
                        &mut self.overlay_hud,
                    );

                    let policy = RoleAlertPolicy::for_role(self.role);
                    let runes_desc = if policy.any_rune() {
                        "Мидовые руны воды (2:00, 4:00) и усиления (6:00+) за 20 секунд до спавна"
                    } else {
                        "Автоматически отключено для этой роли (только мидовые руны воды и усиления)"
                    };
                    toggle_row(
                        ui,
                        "Руны на миду (воды, усиления)",
                        runes_desc,
                        &mut self.alert_prefs.runes,
                    );
                    let lotus_desc = if !policy.lotus {
                        "Автоматически отключено для мидера (лотосы на боковых линиях)"
                    } else {
                        "Напоминание о созревании лотосов на краях линии (3:00+)"
                    };
                    toggle_row(
                        ui,
                        "Лотосы (каждые 3:00)",
                        lotus_desc,
                        &mut self.alert_prefs.lotus,
                    );
                    toggle_row(
                        ui,
                        "Руна мудрости (каждые 7:00)",
                        "Напоминание за 25 секунд до появления опыта",
                        &mut self.alert_prefs.wisdom,
                    );
                    toggle_row(
                        ui,
                        "Рошан и Аегис (автоматически + Alt+R)",
                        "Таймер Аегиса (за 30 секунд до конца) и окно респавна 5–8 минут",
                        &mut self.alert_prefs.roshan,
                    );
                    toggle_row(
                        ui,
                        "Терзатель (15:00) и стаки (:53)",
                        "Напоминание за 30 секунд до Терзателя и окно стака для саппорта",
                        &mut self.alert_prefs.tormentor,
                    );
                    self.alert_prefs.stacks = self.alert_prefs.tormentor;
                    toggle_row(
                        ui,
                        "Советы по герою, сборке и драфту",
                        "BKB при малом HP, хватает золота на слот, нет TP, вард, драфт",
                        &mut self.alert_prefs.hero_alerts,
                    );
                    self.alert_prefs.draft_alerts = self.alert_prefs.hero_alerts;
                });
            }
        });

        ui.add_space(6.0);

        // BOTTOM FULL-WIDTH STRETCHED PREVIEW CARD (Screen 5 stretched across full width)
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(2, |pcols| {
                {
                    let ui = &mut pcols[0];
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("КАК ВЫГЛЯДИТ УВЕДОМЛЕНИЕ В ИГРЕ")
                                .size(11.0)
                                .color(palette::MUTED),
                        );
                    });
                    ui.add_space(10.0);
                    draw_toast_preview_card(ui, self.overlay_scale_pct, self.overlay_opacity_pct);
                }

                {
                    let ui = &mut pcols[1];
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("ПОЗИЦИЯ НА ЭКРАНЕ DOTA 2")
                                .size(11.0)
                                .color(palette::MUTED),
                        );
                    });
                    ui.add_space(6.0);

                    let _ = draw_screen_preview(ui, &mut self.overlay_pos);
                    ui.add_space(6.0);

                    let pill_font = FontId::proportional(11.5);
                    let gap_x = ui.spacing().item_spacing.x;
                    let total_btn_w: f32 = OverlayPosition::ALL
                        .iter()
                        .map(|p| {
                            ui.fonts(|f| {
                                f.layout_no_wrap(p.label().to_string(), pill_font.clone(), palette::TEXT)
                                    .size()
                                    .x
                            }) + 24.0
                        })
                        .sum::<f32>()
                        + gap_x * (OverlayPosition::ALL.len().saturating_sub(1) as f32);
                    let avail_w = ui.available_width();
                    if total_btn_w <= avail_w {
                        ui.horizontal(|ui| {
                            ui.add_space(((avail_w - total_btn_w) * 0.5).max(0.0));
                            for pos in OverlayPosition::ALL {
                                if pill_button(ui, pos.label(), self.overlay_pos == pos).clicked() {
                                    self.overlay_pos = pos;
                                }
                            }
                        });
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for pos in OverlayPosition::ALL {
                                if pill_button(ui, pos.label(), self.overlay_pos == pos).clicked() {
                                    self.overlay_pos = pos;
                                }
                            }
                        });
                    }
                }
            });
        });
    }

    fn render_match_tab(
        &mut self,
        ui: &mut egui::Ui,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
        build: Option<&LiveBuildPlan>,
    ) {
        let Some((st, s)) = state.zip(snap) else {
            ui.spacing_mut().item_spacing.y = 8.0;

            // TOP FULL-WIDTH BANNER: stretched across full width, no redundant "РАДАР МАТЧА И СБОРКА" subtitle
            hero_card_frame().show(ui, |ui| {
                let avail_w = ui.available_width();
                ui.set_width(avail_w);
                ui.label(
                    RichText::new("Сейчас матч не запущен")
                        .font(heading_font(21.0))
                        .color(palette::TEXT),
                );
                ui.add_space(4.0);
                wrapped_text(
                    ui,
                    "Как только начнётся игра в Dota 2, здесь автоматически появятся таймеры карты, статус выкупа, темп фарма и сборка.",
                    12.5,
                    palette::MUTED,
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    if accent_button(ui, "Запустить тест матча", true).clicked() {
                        self.pending_actions.push(CoachAction::StartMatchSim(158));
                    }
                    if pill_button(ui, "Настроить пики в драфте →", false).clicked() {
                        self.tab = NavTab::Draft;
                    }
                });
            });

            // BOTTOM ROW: Timing Cheat Sheet with Dota 2 icons (Left) + Match Alerts Summary (Right)
            ui.columns(2, |cols| {
                {
                    let ui = &mut cols[0];
                    card_frame().show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_width(avail_w);
                        ui.label(
                            RichText::new("ШПАРГАЛКА ТАЙМИНГОВ КАРТЫ")
                                .size(11.0)
                                .color(palette::MUTED),
                        );
                        ui.add_space(8.0);
                        let rows = [
                            ("bottle_bounty", "Руны богатства", "0:00, далее каждые 4:00"),
                            ("bottle_water", "Руны воды", "2:00 и 4:00 (река)"),
                            ("famango", "Пруды лотосов", "3:00, далее каждые 3:00"),
                            ("bottle_doubledamage", "Руны усиления", "с 6:00 каждые 2:00"),
                            ("tome_of_knowledge", "Руна мудрости", "с 7:00 каждые 7:00"),
                            ("aghanims_shard", "Терзатель", "15:00"),
                            ("aegis", "Рошан / Аегис", "Alt + R → 5:00 Аегис, респ 5–8 м"),
                        ];
                        for (idx, (icon_key, name, time_txt)) in rows.iter().enumerate() {
                            ui.allocate_ui_with_layout(
                                Vec2::new(avail_w, 22.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    item_icon_widget(
                                        ui,
                                        &self.meta,
                                        &mut self.item_textures,
                                        icon_key,
                                        Vec2::new(24.0, 18.0),
                                    );
                                    ui.label(RichText::new(*name).size(12.5).color(palette::TEXT));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(*time_txt)
                                                    .size(12.0)
                                                    .color(palette::MUTED),
                                            );
                                        },
                                    );
                                },
                            );
                            if idx + 1 < rows.len() {
                                ui.add_space(4.0);
                            }
                        }
                    });
                }

                {
                    let ui = &mut cols[1];
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("ВСПЛЫВАЮЩИЕ УВЕДОМЛЕНИЯ В МАТЧЕ")
                                .size(11.0)
                                .color(palette::MUTED),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            let policy = RoleAlertPolicy::for_role(self.role);
                            status_chip(
                                ui,
                                if policy.any_rune() {
                                    "Руны (мид)"
                                } else {
                                    "Руны (откл для роли)"
                                },
                                if self.alert_prefs.runes && policy.any_rune() {
                                    palette::GREEN
                                } else {
                                    palette::SUBTLE
                                },
                            );
                            status_chip(
                                ui,
                                if !policy.lotus {
                                    "Лотосы (мид: откл)"
                                } else {
                                    "Лотосы"
                                },
                                if self.alert_prefs.lotus && policy.lotus {
                                    palette::GREEN
                                } else {
                                    palette::SUBTLE
                                },
                            );
                            status_chip(
                                ui,
                                "Мудрость",
                                if self.alert_prefs.wisdom {
                                    palette::GREEN
                                } else {
                                    palette::SUBTLE
                                },
                            );
                            status_chip(
                                ui,
                                "Рошан",
                                if self.alert_prefs.roshan {
                                    palette::GREEN
                                } else {
                                    palette::SUBTLE
                                },
                            );
                            status_chip(
                                ui,
                                "Сборка",
                                if self.alert_prefs.hero_alerts {
                                    palette::GREEN
                                } else {
                                    palette::SUBTLE
                                },
                            );
                        });
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill_button(ui, "Настроить оверлей →", false).clicked() {
                                self.tab = NavTab::Overlay;
                            }
                        });
                    });
                }
            });
            return;
        };

        // Top quick role & simulation controls
        ui.horizontal_wrapped(|ui| {
            for r in Role::ALL {
                if pill_button(ui, r.short_label(), self.role == r).clicked() {
                    self.select_role(r);
                }
            }
            if st.is_simulated {
                if self.role == Role::Mid {
                    if pill_button(ui, "01:38 Руна воды", false).clicked() {
                        self.pending_actions.push(CoachAction::ResetTimers);
                        self.pending_actions.push(CoachAction::StartMatchSim(98));
                    }
                    if pill_button(ui, "05:38 Руна усиления", false).clicked() {
                        self.pending_actions.push(CoachAction::ResetTimers);
                        self.pending_actions.push(CoachAction::StartMatchSim(338));
                    }
                } else if pill_button(ui, "02:38 Лотос", false).clicked() {
                    self.pending_actions.push(CoachAction::ResetTimers);
                    self.pending_actions.push(CoachAction::StartMatchSim(158));
                }
                if pill_button(ui, "06:35 Мудрость", false).clicked() {
                    self.pending_actions.push(CoachAction::ResetTimers);
                    self.pending_actions.push(CoachAction::StartMatchSim(395));
                }
                if pill_button(ui, "14:30 Терзатель", false).clicked() {
                    self.pending_actions.push(CoachAction::ResetTimers);
                    self.pending_actions.push(CoachAction::StartMatchSim(870));
                }
            }
            if pill_button(
                ui,
                if self.board_visible {
                    "Скрыть доску (Alt+X)"
                } else {
                    "Доска в игре (Alt+X)"
                },
                self.board_visible,
            )
            .clicked()
            {
                self.board_visible = !self.board_visible;
            }
        });

        ui.add_space(10.0);

        // Active Match 2-Column Bento Grid
        ui.columns(2, |cols| {
            // LEFT: Advice + Live 5v5 Build Analyzer
            {
                let ui = &mut cols[0];
                let accent = match s.tip.severity {
                    TipSeverity::Warning => palette::CRIMSON,
                    TipSeverity::Timing => palette::GOLD,
                    TipSeverity::Neutral => palette::GREEN,
                };
                hero_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        status_chip(ui, s.tip.category.badge(), accent);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let day_txt = if st.map.daytime { "День" } else { "Ночь" };
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}:{} · {}",
                                    format_clock(st.map.clock_time),
                                    st.map.radiant_score,
                                    st.map.dire_score,
                                    day_txt
                                ))
                                .size(12.0)
                                .color(palette::MUTED),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&s.tip.headline)
                            .font(heading_font(19.0))
                            .color(palette::TEXT),
                    );
                    ui.add_space(2.0);
                    wrapped_text(ui, &s.tip.detail, 12.5, palette::MUTED);
                });

                ui.add_space(10.0);

                if let Some(plan) = build {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "СБОРКА · {}",
                                    plan.stage.label_ru().to_uppercase()
                                ))
                                .size(11.0)
                                .color(palette::MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if pill_button(ui, "Изменить пики →", false).clicked() {
                                        self.tab = NavTab::Draft;
                                    }
                                },
                            );
                        });
                        ui.label(
                            RichText::new(&plan.source_label)
                                .size(10.5)
                                .color(palette::SUBTLE),
                        );
                        ui.add_space(8.0);

                        if let Some(ref next) = plan.next_item {
                            let can_buy = next.cost > 0 && st.player.gold >= next.cost;
                            let border_col = if can_buy {
                                palette::GREEN
                            } else if !next.vs_label.is_empty() {
                                palette::GOLD
                            } else {
                                palette::BORDER_CRIMSON
                            };

                            egui::Frame::NONE
                                .fill(palette::CARD_ALT)
                                .stroke(Stroke::new(1.0_f32, border_col))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(11, 9))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                            status_chip(
                                                ui,
                                                if can_buy {
                                                    "МОЖНО КУПИТЬ"
                                                } else {
                                                    "СЛЕДУЮЩИЙ СЛОТ"
                                                },
                                                if can_buy {
                                                    palette::GREEN
                                                } else {
                                                    palette::GOLD
                                                },
                                            );
                                        item_icon_widget(
                                            ui,
                                            &self.meta,
                                            &mut self.item_textures,
                                            &next.key,
                                            Vec2::new(26.0, 19.0),
                                        );
                                        ui.label(
                                            RichText::new(&next.name)
                                                .font(heading_font(14.5))
                                                .color(palette::TEXT),
                                        );
                                        if next.cost > 0 {
                                            let gap = (next.cost - st.player.gold).max(0);
                                            let txt = if gap == 0 {
                                                format!("{} з. (готово)", next.cost)
                                            } else {
                                                format!("{} з. (+{gap})", next.cost)
                                            };
                                            ui.label(
                                                RichText::new(txt).size(12.0).color(if gap == 0 {
                                                    palette::GREEN
                                                } else {
                                                    palette::GOLD
                                                }),
                                            );
                                        }
                                    });
                                    ui.add_space(3.0);
                                    wrapped_text(ui, &next.reason, 12.0, palette::MUTED);
                                });
                            ui.add_space(8.0);
                        }

                        ui.label(
                            RichText::new("План сборки")
                                .size(11.5)
                                .color(palette::MUTED),
                        );
                        ui.add_space(4.0);
                        let plan_chips: Vec<(Option<String>, String, Option<Color32>)> = plan
                            .core_path
                            .iter()
                            .map(|it| {
                                let col = if it.owned {
                                    palette::GREEN
                                } else if !it.vs_label.is_empty() {
                                    palette::GOLD
                                } else {
                                    palette::TEXT
                                };
                                let label = if it.owned {
                                    format!("Есть: {}", it.name)
                                } else if it.cost > 0 {
                                    format!("{} ({})", it.name, it.cost)
                                } else {
                                    it.name.clone()
                                };
                                (Some(it.key.clone()), label, Some(col))
                            })
                            .collect();
                        render_item_chip_flow(
                            ui,
                            &self.meta,
                            &mut self.item_textures,
                            &plan_chips,
                            false,
                        );

                        if !plan.situational.is_empty() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("По ситуации")
                                    .size(11.5)
                                    .color(palette::MUTED),
                            );
                            ui.add_space(4.0);
                            for it in &plan.situational {
                                ui.horizontal_wrapped(|ui| {
                                    item_icon_widget(
                                        ui,
                                        &self.meta,
                                        &mut self.item_textures,
                                        &it.key,
                                        Vec2::new(22.0, 16.0),
                                    );
                                    status_chip(
                                        ui,
                                        &it.name,
                                        if it.owned {
                                            palette::GREEN
                                        } else {
                                            palette::CRIMSON
                                        },
                                    );
                                    wrapped_text(ui, &it.reason, 11.5, palette::MUTED);
                                });
                                ui.add_space(2.0);
                            }
                        }

                        for note in &plan.matchup_notes {
                            ui.add_space(3.0);
                            wrapped_text(ui, &format!("• {note}"), 11.5, palette::SUBTLE);
                        }
                    });
                }
            }

            // RIGHT: 2x2 Timers + Roshan + Hero Economy/HP/Items
            {
                let ui = &mut cols[1];
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ТАЙМИНГИ КАРТЫ И РОШАН")
                                .size(11.0)
                                .color(palette::MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.roshan_killed_at_clock.is_some()
                                && pill_button(ui, "Сброс", false).clicked()
                            {
                                self.pending_actions.push(CoachAction::ResetRoshan);
                            }
                            if pill_button(
                                ui,
                                if self.roshan_killed_at_clock.is_some() {
                                    "Рошан снова (Alt+R)"
                                } else {
                                    "Рошан убит (Alt+R)"
                                },
                                self.roshan_killed_at_clock.is_some(),
                            )
                            .clicked()
                            {
                                self.trigger_roshan_killed(st.map.clock_time);
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // Clean 2x2 grid for timers so labels never squeeze
                    let first_row = s.timers.iter().take(2).collect::<Vec<_>>();
                    if !first_row.is_empty() {
                        ui.columns(first_row.len(), |tcols| {
                            for (i, t) in first_row.into_iter().enumerate() {
                                draw_timer_tile(&mut tcols[i], t, format_clock);
                            }
                        });
                    }
                    let second_row = s.timers.iter().skip(2).take(2).collect::<Vec<_>>();
                    if !second_row.is_empty() {
                        ui.add_space(6.0);
                        ui.columns(second_row.len(), |tcols| {
                            for (i, t) in second_row.into_iter().enumerate() {
                                draw_timer_tile(&mut tcols[i], t, format_clock);
                            }
                        });
                    }

                    if let Some(ref rosh_txt) = s.roshan_status {
                        ui.add_space(8.0);
                        status_chip(ui, rosh_txt, palette::GOLD);
                    }
                });

                ui.add_space(10.0);

                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        hero_icon_widget(
                            ui,
                            &self.meta,
                            &mut self.item_textures,
                            &st.hero.name,
                            Vec2::new(40.0, 23.0),
                        );
                        status_chip(ui, &format!("Ур. {}", st.hero.level), palette::BLUE);
                        ui.label(
                            RichText::new(format_hero_name(&st.hero.name))
                                .font(heading_font(15.5))
                                .color(palette::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let bb_col = if s.buyback.ready {
                                palette::GREEN
                            } else if s.buyback.cooldown > 0 || s.buyback.gold_needed > 0 {
                                palette::GOLD
                            } else {
                                palette::MUTED
                            };
                            status_chip(ui, &s.buyback.label, bb_col);
                        });
                    });

                    ui.add_space(8.0);
                    ui.columns(4, |kcols| {
                        let kda_txt = format!(
                            "{} / {} / {}",
                            st.player.kills, st.player.deaths, st.player.assists
                        );
                        let kda_accent = if st.player.kills >= st.player.deaths.max(1) {
                            palette::GREEN
                        } else {
                            palette::CRIMSON
                        };
                        draw_stat_kpi(&mut kcols[0], "КДА", &kda_txt, "У / С / П", kda_accent);

                        let lh_sub = if s.pace.show_cs_benchmark {
                            let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
                            format!("дн. {} · {}{}", s.pace.denies, sign, s.pace.delta_lh)
                        } else {
                            format!("денаи: {}", s.pace.denies)
                        };
                        let lh_col = if s.pace.show_cs_benchmark && s.pace.delta_lh < -5 {
                            palette::CRIMSON
                        } else if s.pace.show_cs_benchmark && s.pace.delta_lh >= 5 {
                            palette::GREEN
                        } else {
                            palette::TEXT
                        };
                        draw_stat_kpi(
                            &mut kcols[1],
                            "КРИПЫ",
                            &format!("{}", s.pace.actual_lh),
                            &lh_sub,
                            lh_col,
                        );

                        draw_stat_kpi(
                            &mut kcols[2],
                            "GPM / XPM",
                            &format!("{}", st.player.gpm),
                            &format!("XPM {}", st.player.xpm),
                            palette::BLUE,
                        );

                        draw_stat_kpi(
                            &mut kcols[3],
                            "ЗОЛОТО",
                            &format!("{} з.", st.player.gold),
                            self.role.short_label(),
                            palette::GOLD,
                        );
                    });

                    ui.add_space(8.0);
                    ui.columns(2, |hcols| {
                        draw_segmented_bar(
                            &mut hcols[0],
                            "HP",
                            st.hero.health,
                            st.hero.max_health,
                            st.hero.health_percent,
                            palette::GREEN,
                            6,
                        );
                        draw_segmented_bar(
                            &mut hcols[1],
                            "MP",
                            st.hero.mana,
                            st.hero.max_mana,
                            st.hero.mana_percent,
                            palette::BLUE,
                            5,
                        );
                    });

                    if s.pace.show_cs_benchmark {
                        ui.add_space(8.0);
                        let (rating_lbl, rating_sev) = pace_rating_label(&s.pace);
                        let rating_col = match rating_sev {
                            TipSeverity::Neutral => palette::GREEN,
                            TipSeverity::Timing => palette::GOLD,
                            TipSeverity::Warning => palette::CRIMSON,
                        };
                        let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Темп фарма: {} / {} ({}{})",
                                    s.pace.actual_lh, s.pace.expected_lh, sign, s.pace.delta_lh
                                ))
                                .size(12.0)
                                .color(palette::TEXT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                status_chip(ui, rating_lbl, rating_col);
                            });
                        });
                        ui.add_space(4.0);
                        draw_pace_gauge(ui, s.pace.actual_lh, s.pace.expected_lh, s.pace.delta_lh);
                    }

                    if !st.main_items.is_empty()
                        || st.tp_scroll.is_some()
                        || st.neutral_item.is_some()
                    {
                        ui.add_space(8.0);
                        let mut inv_chips: Vec<(Option<String>, String, Option<Color32>)> =
                            Vec::new();
                        for (_, item) in &st.main_items {
                            inv_chips.push((
                                Some(item.name.clone()),
                                format_item_name(&item.name),
                                None,
                            ));
                        }
                        if let Some(ref tp) = st.tp_scroll {
                            let txt = if tp.charges > 1 {
                                format!("TP ×{}", tp.charges)
                            } else {
                                "TP".to_string()
                            };
                            inv_chips.push((Some("tpscroll".to_string()), txt, None));
                        }
                        if let Some(ref neut) = st.neutral_item {
                            inv_chips.push((
                                Some(neut.name.clone()),
                                format_item_name(&neut.name),
                                None,
                            ));
                        }
                        render_item_chip_flow(
                            ui,
                            &self.meta,
                            &mut self.item_textures,
                            &inv_chips,
                            false,
                        );
                    }
                });
            }
        });
    }

    fn render_settings_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        state: Option<&NormalizedGameState>,
    ) {
        let receiving = self.is_gsi_receiving(state);
        let cfg_ready = self.steam_diag.is_cfg_ready();

        // Single clean 2-column Bento layout (Minimap + Voice on Left; Map Controls + Legend + GSI + Meta on Right)
        ui.columns(2, |cols| {
            // LEFT COLUMN: Minimap visual + Voice Settings (Screenshot #10 card removed)
            {
                let ui = &mut cols[0];
                ui.spacing_mut().item_spacing.y = 6.0;
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    draw_minimap_showcase_card(
                        ui,
                        self.minimap_on_left,
                        self.minimap_large,
                        self.map_wards_enabled,
                        self.map_farm_route_enabled,
                    );
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut voice_on = self.audio_mode == AudioMode::Voice;
                    if pts_setting_toggle_row(
                        ui,
                        SettingIcon::Speaker,
                        "Голос",
                        Some("Тренер говорит советы вслух"),
                        &mut voice_on,
                    ) {
                        self.audio_mode = if voice_on {
                            AudioMode::Voice
                        } else if self.sound_cues_enabled {
                            AudioMode::Chime
                        } else {
                            AudioMode::Muted
                        };
                    }
                    ui.add_space(8.0);
                    pts_setting_row(
                        ui,
                        SettingIcon::Lines,
                        false,
                        "Сколько говорить",
                        Some("Опасность, что забрать и куда идти дальше"),
                        |_| {},
                    );
                    ui.add_space(6.0);
                    draw_segmented_choices(
                        ui,
                        &[
                            (VoiceVerbosity::Quiet, "Тихий"),
                            (VoiceVerbosity::Normal, "Обычный"),
                            (VoiceVerbosity::Detailed, "Подробный"),
                        ],
                        &mut self.voice_verbosity,
                    );
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_row(
                        ui,
                        SettingIcon::WaveBars,
                        false,
                        "Диктор",
                        Some("Пример прозвучит сразу после выбора"),
                        |_| {},
                    );
                    ui.add_space(6.0);
                    if draw_segmented_choices(
                        ui,
                        &[
                            (VoiceNarrator::Vasiliy, "Василий"),
                            (VoiceNarrator::Irina, "Ирина"),
                            (VoiceNarrator::Anime, "Аниме"),
                        ],
                        &mut self.voice_narrator,
                    ) {
                        self.pending_actions.push(CoachAction::PlayVoiceSample(
                            self.voice_narrator,
                            self.voice_rate_pct,
                            self.voice_volume_pct,
                        ));
                    }
                    ui.add_space(8.0);
                    pts_setting_slider_row(
                        ui,
                        SettingIcon::Speed,
                        "Скорость",
                        &mut self.voice_rate_pct,
                        50,
                        150,
                    );
                    ui.add_space(8.0);
                    pts_setting_slider_row(
                        ui,
                        SettingIcon::Speaker,
                        "Громкость",
                        &mut self.voice_volume_pct,
                        0,
                        100,
                    );
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Subtitles,
                        "Субтитры",
                        Some("Слова тренера на экране, пока он говорит"),
                        &mut self.subtitles_enabled,
                    );
                    ui.add_space(8.0);
                    if pts_setting_toggle_row(
                        ui,
                        SettingIcon::Bell,
                        "Сигналы",
                        Some("Короткий звук при новом совете"),
                        &mut self.sound_cues_enabled,
                    ) {
                        if self.audio_mode != AudioMode::Voice {
                            self.audio_mode = if self.sound_cues_enabled {
                                AudioMode::Chime
                            } else {
                                AudioMode::Muted
                            };
                        }
                        if self.sound_cues_enabled {
                            self.pending_actions.push(CoachAction::NotifyAudio(
                                CueTone::Timing,
                                "Короткий сигнал включён".to_string(),
                            ));
                        }
                    }
                    ui.add_space(8.0);
                    let mut quiet_on = self.audio_mode == AudioMode::Muted;
                    if pts_setting_toggle_row(
                        ui,
                        SettingIcon::VolumeOff,
                        "Тихо",
                        Some("Отключить все звуки и голосовые подсказки"),
                        &mut quiet_on,
                    ) {
                        if quiet_on {
                            self.audio_mode = AudioMode::Muted;
                        } else {
                            self.audio_mode = if self.sound_cues_enabled {
                                AudioMode::Chime
                            } else {
                                AudioMode::Voice
                            };
                            self.pending_actions.push(CoachAction::NotifyAudio(
                                CueTone::Info,
                                "Звук включён".to_string(),
                            ));
                        }
                    }
                    ui.add_space(8.0);
                    let mut pin_top = self.always_on_top;
                    if pts_setting_toggle_row(
                        ui,
                        SettingIcon::Pin,
                        "Поверх",
                        Some("Закрепить окно поверх игры и других программ"),
                        &mut pin_top,
                    ) {
                        self.set_always_on_top(ctx, pin_top);
                    }
                    ui.add_space(8.0);
                    let mut mini_on = self.mini_mode;
                    if pts_setting_toggle_row(
                        ui,
                        SettingIcon::MiniWindow,
                        "Мини-окно",
                        Some("Компактный режим окна поверх экрана"),
                        &mut mini_on,
                    ) {
                        self.set_mini_mode(ctx, mini_on);
                    }
                });
            }

            // RIGHT COLUMN: Map Controls + Legend + Dota 2 GSI Connection + OpenDota Meta + Hotkeys
            {
                let ui = &mut cols[1];
                ui.spacing_mut().item_spacing.y = 6.0;

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::WardTarget,
                        "Варды",
                        Some("Куда поставить свои и где искать чужие"),
                        &mut self.map_wards_enabled,
                    );
                    ui.add_space(8.0);
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::FarmRoute,
                        "Маршрут фарма",
                        Some("Самый выгодный путь по лагерям и линиям"),
                        &mut self.map_farm_route_enabled,
                    );
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    pts_setting_row_reserved(
                        ui,
                        SettingIcon::MapFold,
                        false,
                        "Где миникарта",
                        None,
                        182.0,
                        |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(182.0, 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    draw_segmented_choices(
                                        ui,
                                        &[(true, "Слева"), (false, "Справа")],
                                        &mut self.minimap_on_left,
                                    );
                                },
                            );
                        },
                    );
                    ui.add_space(8.0);
                    pts_setting_row_reserved(
                        ui,
                        SettingIcon::Resize,
                        false,
                        "Размер миникарты",
                        None,
                        182.0,
                        |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(182.0, 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    draw_segmented_choices(
                                        ui,
                                        &[(false, "Обычная"), (true, "Большая")],
                                        &mut self.minimap_large,
                                    );
                                },
                            );
                        },
                    );
                    if self.steam_diag.minimap_prefs.detected_from_cfg {
                        let p = self.steam_diag.minimap_prefs.clone();
                        let side_s = if p.minimap_on_left { "Слева" } else { "Справа" };
                        let sz_s = if p.minimap_large { "Большая" } else { "Обычная" };
                        let hero_pct = (p.minimap_hero_size / 6.0).round() as i32;
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Авто из Dota 2: {side_s} · {sz_s} · Иконки {hero_pct}%"
                                ))
                                .size(11.0)
                                .color(palette::GREEN),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Синхр. Dota 2").clicked() {
                                    self.steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
                                    let mp = self.steam_diag.minimap_prefs.clone();
                                    self.minimap_on_left = mp.minimap_on_left;
                                    self.minimap_large = mp.minimap_large;
                                    if let Ok(mut core) = self.coach_core.lock() {
                                        core.vision.set_minimap_options(
                                            mp.minimap_hero_size,
                                            mp.minimap_simple_colors,
                                        );
                                    }
                                }
                            });
                        });
                        if !p.minimap_icons_always {
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new("Совет: в Dota 2 включены стрелки вместо портретов — включи «Всегда показывать иконки героев» на миникарте.")
                                    .size(11.0)
                                    .color(palette::GOLD),
                            );
                        }
                    }
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Метки на миникарте")
                            .size(12.0)
                            .color(palette::MUTED),
                    );
                    ui.add_space(6.0);
                    let leg_w = ui.available_width();
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new((leg_w * 0.58).max(160.0), 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let left_items = [
                                    (MapMarkerKind::ObsAlly, "Поставь обсервер"),
                                    (MapMarkerKind::ObsEnemy, "Обсервер врага"),
                                    (MapMarkerKind::LikelyWard, "Здесь враги часто ставят вард"),
                                    (MapMarkerKind::GankTarget, "Цель для ганга"),
                                ];
                                for (kind, text) in left_items {
                                    minimap_legend_row(ui, kind, text);
                                }
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new((leg_w * 0.42).max(120.0), 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let right_items = [
                                    (MapMarkerKind::SentryAlly, "Поставь сентри"),
                                    (MapMarkerKind::SentryEnemy, "Сентри врага"),
                                    (MapMarkerKind::FarmLine, "Маршрут фарма"),
                                ];
                                for (kind, text) in right_items {
                                    minimap_legend_row(ui, kind, text);
                                }
                            },
                        );
                    });
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("ПОДКЛЮЧЕНИЕ DOTA 2 (GSI)")
                            .size(11.0)
                            .color(palette::MUTED),
                    );
                    ui.add_space(8.0);

                    setting_info_row(
                        ui,
                        "Steam",
                        &self
                            .steam_diag
                            .steam_path
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|| "Не найден".to_string()),
                        palette::MUTED,
                    );
                    setting_info_row(
                        ui,
                        "Dota 2",
                        &self
                            .steam_diag
                            .primary_install()
                            .map(|p| p.root.display().to_string())
                            .unwrap_or_else(|| "Не найдена".to_string()),
                        palette::TEXT,
                    );
                    setting_info_row(
                        ui,
                        "Конфиг GSI",
                        if cfg_ready {
                            "Установлен и готов"
                        } else {
                            "Не установлен"
                        },
                        if cfg_ready {
                            palette::GREEN
                        } else {
                            palette::GOLD
                        },
                    );
                    if matches!(self.steam_diag.video_mode, VideoMode::ExclusiveFullscreen) {
                        setting_info_row(
                            ui,
                            "Видеорежим",
                            "Полноэкранный (нужно «Окно без рамки»)",
                            palette::RED,
                        );
                    }
                    let srv_txt = match self.shared_gsi.status.lock() {
                        Ok(g) => match &*g {
                            ServerStatus::Listening(p) if receiving => {
                                format!("Активен · 127.0.0.1:{p} (пакеты идут)")
                            }
                            ServerStatus::Listening(p) => format!("Слушаем 127.0.0.1:{p}"),
                            ServerStatus::BindError(e) => e.clone(),
                            ServerStatus::Starting => "Запуск...".to_string(),
                        },
                        Err(_) => "Ошибка статуса".to_string(),
                    };
                    setting_info_row(
                        ui,
                        "Приёмник",
                        &srv_txt,
                        if receiving {
                            palette::GREEN
                        } else {
                            palette::MUTED
                        },
                    );

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Папка Dota 2")
                            .size(11.5)
                            .color(palette::MUTED),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.manual_dota_path)
                            .desired_width(ui.available_width())
                            .hint_text(r"D:\SteamLibrary\steamapps\common\dota 2 beta"),
                    );
                    ui.add_space(8.0);

                    ui.horizontal_wrapped(|ui| {
                        if accent_button(ui, "Записать cfg", true).clicked() {
                            let p = PathBuf::from(self.manual_dota_path.trim());
                            match install_gsi_config_at_dota_dir(
                                &p,
                                DEFAULT_GSI_PORT,
                                GSI_AUTH_TOKEN,
                            ) {
                                Ok(written) => {
                                    self.steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
                                    self.feedback_msg =
                                        Some((format!("Записано: {}", written.display()), false));
                                }
                                Err(e) => self.feedback_msg = Some((e, true)),
                            }
                        }
                        if pill_button(ui, "Обновить поиск", false).clicked() {
                            self.steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
                        }
                        if let Some(primary) = self.steam_diag.primary_install() {
                            if pill_button(ui, "Открыть папку cfg", false).clicked() {
                                let _ = std::fs::create_dir_all(&primary.cfg_dir);
                                #[cfg(windows)]
                                let _ = std::process::Command::new("explorer")
                                    .arg(&primary.cfg_dir)
                                    .spawn();
                            }
                        }
                    });

                    ui.add_space(6.0);
                    let copied = self
                        .copied_flag_at
                        .map(|t| t.elapsed() < Duration::from_secs(2))
                        .unwrap_or(false);
                    ui.horizontal_wrapped(|ui| {
                        if pill_button(
                            ui,
                            if copied {
                                "Флаг скопирован"
                            } else {
                                "Скопировать -gamestateintegration"
                            },
                            copied,
                        )
                        .clicked()
                        {
                            ctx.copy_text("-gamestateintegration".to_string());
                            self.copied_flag_at = Some(Instant::now());
                        }
                        if self.steam_diag.launch_option_status == LaunchOptionStatus::Configured {
                            status_chip(ui, "Флаг есть в Steam", palette::GREEN);
                        }
                    });

                    if let Some((ref msg, is_err)) = self.feedback_msg {
                        ui.add_space(6.0);
                        wrapped_text(
                            ui,
                            msg,
                            11.5,
                            if is_err { palette::RED } else { palette::GREEN },
                        );
                    }
                });

                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("МЕТА И СБОРКИ")
                            .size(11.0)
                            .color(palette::MUTED),
                    );
                    ui.add_space(6.0);

                    let (hero_count, item_count, sync_txt, sync_col) = self
                        .meta
                        .db
                        .lock()
                        .map(|db| {
                            let (st_txt, st_col) = match db.status {
                                SyncStatus::Ready { updated_unix, from_cache } => (
                                    if from_cache {
                                        format!("Загружено из кэша ({})", format_time_ago(updated_unix))
                                    } else {
                                        format!("Обновлено {}", format_time_ago(updated_unix))
                                    },
                                    palette::GREEN,
                                ),
                                SyncStatus::Loading => ("Идёт загрузка...".to_string(), palette::GOLD),
                                SyncStatus::Error(ref e) => (e.clone(), palette::RED),
                                SyncStatus::Idle => ("Ожидание".to_string(), palette::MUTED),
                            };
                            (db.heroes.len(), db.items_by_key.len(), st_txt, st_col)
                        })
                        .unwrap_or((0, 0, "Недоступно".to_string(), palette::RED));

                    setting_info_row(ui, "Статус", &sync_txt, sync_col);
                    setting_info_row(
                        ui,
                        "В базе",
                        &format!("{hero_count} героев · {item_count} предметов"),
                        palette::TEXT,
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, "Обновить базу", false).clicked() {
                            self.meta.refresh_now();
                        }
                    });
                });
            }
        });
    }

    fn render_my_heroes_tab(&mut self, ui: &mut egui::Ui) {
        // Keyboard quick-type search when user types anywhere in the tab
        if !ui.ctx().wants_keyboard_input() {
            let typed = ui.input(|i| {
                let mut add = String::new();
                let mut backspace = false;
                for ev in &i.events {
                    match ev {
                        egui::Event::Text(t) => add.push_str(t),
                        egui::Event::Key {
                            key: egui::Key::Backspace,
                            pressed: true,
                            ..
                        } => backspace = true,
                        egui::Event::Key {
                            key: egui::Key::Escape,
                            pressed: true,
                            ..
                        } => {
                            self.my_heroes_search.clear();
                            self.my_heroes_search_active = false;
                        }
                        _ => {}
                    }
                }
                (add, backspace)
            });
            if typed.1 {
                self.my_heroes_search.pop();
            }
            if !typed.0.is_empty() {
                self.my_heroes_search.push_str(&typed.0);
                self.my_heroes_search_active = true;
            }
        }

        // Top mode toggle row: "Мои герои" / "Не предлагать" + "В драфте только мои герои"
        ui.horizontal(|ui| {
            let fav_active = self.my_heroes_mode == MyHeroesMode::Favorites;
            let fav_resp = egui::Frame::NONE
                .fill(if fav_active {
                    palette::CARD_ALT
                } else {
                    palette::CARD
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if fav_active {
                        palette::CRIMSON
                    } else {
                        palette::BORDER
                    },
                ))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (hr, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        draw_heart_icon(
                            ui.painter(),
                            hr.center(),
                            11.5,
                            fav_active,
                            if fav_active {
                                palette::CRIMSON
                            } else {
                                palette::MUTED
                            },
                        );
                        ui.label(
                            RichText::new("Мои герои")
                                .font(heading_font(12.5))
                                .color(if fav_active {
                                    palette::TEXT
                                } else {
                                    palette::MUTED
                                }),
                        );
                    });
                })
                .response
                .interact(egui::Sense::click());
            if fav_resp.clicked() {
                self.my_heroes_mode = MyHeroesMode::Favorites;
            }

            let ign_active = self.my_heroes_mode == MyHeroesMode::Ignored;
            let ign_resp = egui::Frame::NONE
                .fill(if ign_active {
                    palette::CARD_ALT
                } else {
                    palette::CARD
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if ign_active {
                        palette::CRIMSON
                    } else {
                        palette::BORDER
                    },
                ))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (br, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                        draw_ban_icon(
                            ui.painter(),
                            br.center(),
                            5.2,
                            if ign_active {
                                palette::CRIMSON
                            } else {
                                palette::MUTED
                            },
                        );
                        ui.label(
                            RichText::new("Не предлагать")
                                .font(heading_font(12.5))
                                .color(if ign_active {
                                    palette::TEXT
                                } else {
                                    palette::MUTED
                                }),
                        );
                    });
                })
                .response
                .interact(egui::Sense::click());
            if ign_resp.clicked() {
                self.my_heroes_mode = MyHeroesMode::Ignored;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if draw_pts_toggle(ui, &mut self.hero_pool_prefs.only_favorites_in_draft) {
                    self.hero_pool_prefs.save_to_disk();
                }
                ui.label(
                    RichText::new("В драфте только мои герои")
                        .font(heading_font(12.5))
                        .color(palette::TEXT),
                );
            });
        });

        ui.add_space(10.0);

        // Second row: 5 role tabs + Reset + Find hero
        ui.horizontal(|ui| {
            for r in Role::ALL {
                let selected = self.my_heroes_role == r;
                let fill = if selected {
                    Color32::from_rgba_unmultiplied(224, 70, 94, 34)
                } else {
                    palette::CARD_ALT
                };
                let cutout_bg = if selected {
                    Color32::from_rgb(52, 30, 38)
                } else {
                    palette::CARD_ALT
                };
                let fg = if selected {
                    palette::CRIMSON
                } else {
                    Color32::from_rgb(172, 168, 180)
                };
                let border = if selected {
                    palette::CRIMSON
                } else {
                    palette::BORDER
                };
                let resp = egui::Frame::NONE
                    .fill(fill)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(egui::Margin::symmetric(11, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ir, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            draw_role_icon(ui.painter(), ir.center(), r, fg, cutout_bg);
                            ui.label(
                                RichText::new(r.label())
                                    .size(12.0)
                                    .color(if selected {
                                        palette::TEXT
                                    } else {
                                        palette::MUTED
                                    }),
                            );
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    self.my_heroes_role = r;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.my_heroes_search_active || !self.my_heroes_search.is_empty() {
                    stylish_search_box(ui, &mut self.my_heroes_search, "Найти героя...", 175.0);
                } else if pill_button(ui, "Найти героя", false).clicked() {
                    self.my_heroes_search_active = true;
                }
                if pill_button(ui, "Сбросить", false).clicked() {
                    match self.my_heroes_mode {
                        MyHeroesMode::Favorites => {
                            self.hero_pool_prefs
                                .clear_role_favorites(self.my_heroes_role);
                        }
                        MyHeroesMode::Ignored => {
                            self.hero_pool_prefs.clear_ignored();
                        }
                    }
                    self.hero_pool_prefs.save_to_disk();
                }
            });
        });

        ui.add_space(10.0);

        let mut all_heroes: Vec<&'static crate::coach::heroes::CatalogHero> =
            ALL_HEROES.iter().collect();
        all_heroes.sort_by(|a, b| a.name.cmp(b.name));
        let q = self.my_heroes_search.trim().to_ascii_lowercase();
        let filtered: Vec<&'static crate::coach::heroes::CatalogHero> = all_heroes
            .into_iter()
            .filter(|h| q.is_empty() || hero_matches_search(h.key, h.name, &q))
            .collect();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("ВСЕ ГЕРОИ")
                    .size(10.5)
                    .color(palette::MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.my_heroes_search.is_empty() && pill_button(ui, "Сброс поиска", false).clicked() {
                    self.my_heroes_search.clear();
                    self.my_heroes_search_active = false;
                }
            });
        });
        ui.add_space(8.0);

        // 5-column Hero Grid matching Screenshot #2
        for row in filtered.chunks(5) {
            ui.columns(5, |cols| {
                for (i, hero) in row.iter().enumerate() {
                    let ui = &mut cols[i];
                    let is_fav = self.hero_pool_prefs.is_favorite(self.my_heroes_role, hero.key);
                    let is_ign = self.hero_pool_prefs.is_ignored(hero.key);
                    let active_hit = match self.my_heroes_mode {
                        MyHeroesMode::Favorites => is_fav,
                        MyHeroesMode::Ignored => is_ign,
                    };
                    let fill = if is_fav {
                        Color32::from_rgb(38, 26, 32)
                    } else if is_ign {
                        Color32::from_rgb(34, 24, 28)
                    } else {
                        palette::CARD_ALT
                    };
                    let border = if active_hit {
                        palette::CRIMSON
                    } else if is_fav || is_ign {
                        palette::BORDER_CRIMSON
                    } else {
                        palette::BORDER
                    };

                    let resp = egui::Frame::NONE
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let rw = ui.available_width();
                            ui.set_width(rw);
                            ui.allocate_ui_with_layout(
                                Vec2::new(rw, 22.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    hero_icon_widget(
                                        ui,
                                        &self.meta,
                                        &mut self.item_textures,
                                        hero.key,
                                        Vec2::new(26.0, 15.0),
                                    );
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(hero.name)
                                                .size(12.2)
                                                .color(if is_ign {
                                                    palette::MUTED
                                                } else {
                                                    palette::TEXT
                                                }),
                                        )
                                        .truncate(),
                                    );
                                    if is_fav || is_ign {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let (ir, _) = ui.allocate_exact_size(
                                                    Vec2::splat(13.0),
                                                    egui::Sense::hover(),
                                                );
                                                if is_fav {
                                                    draw_heart_icon(
                                                        ui.painter(),
                                                        ir.center(),
                                                        10.5,
                                                        true,
                                                        palette::CRIMSON,
                                                    );
                                                } else {
                                                    draw_ban_icon(
                                                        ui.painter(),
                                                        ir.center(),
                                                        4.8,
                                                        palette::RED,
                                                    );
                                                }
                                            },
                                        );
                                    }
                                },
                            );
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        match self.my_heroes_mode {
                            MyHeroesMode::Favorites => {
                                self.hero_pool_prefs
                                    .toggle_favorite(self.my_heroes_role, hero.key);
                            }
                            MyHeroesMode::Ignored => {
                                self.hero_pool_prefs.toggle_ignored(hero.key);
                            }
                        }
                        self.hero_pool_prefs.save_to_disk();
                    }
                }
            });
            ui.add_space(5.0);
        }
    }

    fn render_account_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.spacing_mut().item_spacing.y = 8.0;

        // 1. Account Identity Banner (Screenshot #15)
        egui::Frame::NONE
            .fill(Color32::from_rgb(20, 26, 36))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 72, 92)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(18, 16))
            .show(ui, |ui| {
                let row_w = ui.available_width();
                ui.set_width(row_w);
                ui.allocate_ui_with_layout(
                    Vec2::new(row_w, 52.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let (av_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            av_rect.center(),
                            26.0,
                            Color32::from_rgb(58, 60, 68),
                        );
                        ui.painter().text(
                            av_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "A",
                            heading_font(20.0),
                            palette::TEXT,
                        );
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Аккаунт")
                                .font(heading_font(19.0))
                                .color(palette::TEXT),
                        );
                    },
                );
            });

        // 2. "Оформление профиля" row card
        let prof_resp = egui::Frame::NONE
            .fill(palette::CARD)
            .stroke(Stroke::new(1.0_f32, palette::BORDER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 22.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let (ir, _) =
                            ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                        draw_palette_icon(
                            ui.painter(),
                            ir.center(),
                            Color32::from_rgb(138, 178, 226),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Оформление профиля")
                                .font(heading_font(13.5))
                                .color(palette::TEXT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(">").size(13.5).color(palette::SUBTLE));
                            ui.label(
                                RichText::new("0 предметов")
                                    .size(12.0)
                                    .color(palette::MUTED),
                            );
                        });
                    },
                );
            })
            .response
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if prof_resp.clicked() {
            self.account_profile_expanded = !self.account_profile_expanded;
        }
        if self.account_profile_expanded {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Дополнительные рамки и стили профиля появятся в будущих обновлениях.")
                        .size(12.0)
                        .color(palette::MUTED),
                );
            });
        }

        // 3. Referral Card
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("ПРИГЛАСИ ДРУГА")
                    .size(10.5)
                    .color(palette::MUTED),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("+30 дней за каждого, кто оплатит подписку")
                    .font(heading_font(17.5))
                    .color(palette::TEXT),
            );
            ui.add_space(4.0);
            wrapped_text(
                ui,
                "Отправь другу свою ссылку: дни придут, когда он оплатит подписку.",
                12.0,
                palette::MUTED,
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "Получить ссылку", true).clicked() {
                    ctx.copy_text("https://dotabooster.app/?ref=invite".to_string());
                    self.account_notice = Some("Пригласительная ссылка скопирована".to_string());
                }
                if let Some(ref msg) = self.account_notice {
                    status_chip(ui, msg, palette::GREEN);
                }
            });
        });

        // 4. Community / Support / Version list (Screenshots #12, #13, #14)
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let rows = [
                (0u8, "Наш Telegram"),
                (1u8, "Поддержать проект"),
                (2u8, "Версия 0.3"),
            ];
            for (idx, (kind, title)) in rows.into_iter().enumerate() {
                let anim_id = ui.make_persistent_id(("acct_row", kind));
                let (was_hov, was_prs) = ui
                    .ctx()
                    .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
                let hover_t = ui.ctx().animate_bool(anim_id.with("hov"), was_hov);
                let press_t = ui.ctx().animate_bool(anim_id.with("prs"), was_prs);
                let row_fill = blend_color(
                    blend_color(Color32::TRANSPARENT, Color32::from_rgb(33, 30, 37), hover_t),
                    Color32::from_rgb(44, 34, 40),
                    press_t * 0.7,
                );
                let row_resp = egui::Frame::NONE
                    .fill(row_fill)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        let rw = ui.available_width();
                        ui.set_width(rw);
                        ui.allocate_ui_with_layout(
                            Vec2::new(rw, 32.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let (box_rect, _) = ui
                                    .allocate_exact_size(Vec2::splat(30.0), egui::Sense::hover());
                                ui.painter().rect_filled(
                                    box_rect,
                                    CornerRadius::same(8),
                                    palette::CARD_ALT,
                                );
                                draw_account_row_icon(
                                    ui.painter(),
                                    box_rect.center(),
                                    kind,
                                    palette::TEXT,
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(title)
                                        .font(heading_font(13.5))
                                        .color(palette::TEXT),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(">").size(13.5).color(palette::SUBTLE),
                                        );
                                    },
                                );
                            },
                        );
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let down = row_resp.is_pointer_button_down_on();
                ui.ctx()
                    .data_mut(|d| d.insert_temp(anim_id, (row_resp.hovered(), down)));
                if row_resp.clicked() {
                    self.account_notice = Some(match kind {
                        0 => "Telegram-канал скоро откроется".to_string(),
                        1 => "Поддержка проекта скоро станет доступна".to_string(),
                        _ => "Установлена актуальная версия 0.3".to_string(),
                    });
                }
                if idx < 2 {
                    ui.add_space(2.0);
                }
            }
        });
    }

    fn render_mini_overlay(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
    ) {
        let full_zone = ui.max_rect().expand(12.0);
        let mut mini_buttons_left = full_zone.right();
        let top_row_resp = ui.horizontal(|ui| {
            let title = match state {
                Some(s) if s.is_simulated => format!("Тест · {}", format_clock(s.map.clock_time)),
                Some(s) if s.is_in_match() => format!(
                    "{} · {}",
                    format_hero_name(&s.hero.name),
                    format_clock(s.map.clock_time)
                ),
                _ => "DotaBooster · Ожидание".to_string(),
            };
            ui.label(RichText::new(title).size(12.0).color(palette::MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if header_window_ctrl_button(ui, "mini_close", false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if pill_button(ui, "Полное", false).clicked() {
                    self.set_mini_mode(ctx, false);
                }
                let audio_r = pill_button(
                    ui,
                    self.audio_mode.label(),
                    self.audio_mode != AudioMode::Muted,
                );
                mini_buttons_left = audio_r.rect.left();
                if audio_r.clicked() {
                    self.audio_mode = self.audio_mode.next();
                }
            });
        });

        let mini_top_drag = egui::Rect::from_min_max(
            full_zone.left_top(),
            egui::pos2(
                (mini_buttons_left - 6.0).max(full_zone.left()),
                top_row_resp.response.rect.bottom(),
            ),
        );
        if mini_top_drag.width() > 20.0 {
            let drag_resp = ui.interact(
                mini_top_drag,
                ui.id().with("mini_drag_top"),
                egui::Sense::drag(),
            );
            if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }

        ui.add_space(6.0);

        if let (Some(st), Some(s)) = (state, snap) {
            let accent = match s.tip.severity {
                TipSeverity::Warning => palette::CRIMSON,
                TipSeverity::Timing => palette::GOLD,
                TipSeverity::Neutral => palette::GREEN,
            };
            ui.label(
                RichText::new(&s.tip.headline)
                    .font(heading_font(15.0))
                    .color(accent),
            );
            wrapped_text(ui, &s.tip.detail, 11.5, palette::MUTED);

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for t in s.timers.iter().take(2) {
                    let col = if t.highlight {
                        palette::GOLD
                    } else {
                        palette::TEXT
                    };
                    status_chip(
                        ui,
                        &format!("{} {}", t.label, format_clock(t.seconds_left)),
                        col,
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_button(ui, "Рошан", self.roshan_killed_at_clock.is_some()).clicked() {
                        self.trigger_roshan_killed(st.map.clock_time);
                    }
                });
            });
        } else {
            ui.label(
                RichText::new("Ждём начала матча в Dota 2")
                    .font(heading_font(14.5))
                    .color(palette::TEXT),
            );
            wrapped_text(
                ui,
                "Откройте полное окно, чтобы запустить тест или выбрать драфт.",
                11.5,
                palette::MUTED,
            );
        }
    }
}

fn wrapped_text(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap());
}

fn setting_info_row(ui: &mut egui::Ui, key: &str, value: &str, val_color: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{key}:"))
                .size(12.0)
                .color(palette::MUTED),
        );
        ui.add(egui::Label::new(RichText::new(value).size(12.0).color(val_color)).wrap());
    });
    ui.add_space(3.0);
}

fn stylish_search_box(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) {
    let w = width.max(120.0);
    let h = 29.0;
    let (box_rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let te_id = ui.make_persistent_id(hint);
    let focused = ui.ctx().memory(|m| m.has_focus(te_id));
    let hovered = ui.rect_contains_pointer(box_rect);

    let bg = Color32::from_rgb(20, 18, 25);
    let border = if focused {
        palette::CRIMSON
    } else if hovered {
        Color32::from_rgb(86, 78, 102)
    } else {
        Color32::from_rgb(54, 49, 64)
    };
    ui.painter().rect(
        box_rect,
        CornerRadius::same(10),
        bg,
        Stroke::new(if focused { 1.3_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Middle,
    );

    // Search lens icon on the left
    let icon_c = egui::pos2(box_rect.left() + 15.0, box_rect.center().y - 1.0);
    let icon_col = if focused {
        palette::CRIMSON
    } else {
        palette::MUTED
    };
    ui.painter()
        .circle_stroke(icon_c, 4.2, Stroke::new(1.4_f32, icon_col));
    ui.painter().line_segment(
        [
            egui::pos2(icon_c.x + 3.0, icon_c.y + 3.0),
            egui::pos2(icon_c.x + 6.2, icon_c.y + 6.2),
        ],
        Stroke::new(1.4_f32, icon_col),
    );

    let clear_reserve = if value.is_empty() { 10.0 } else { 26.0 };
    let inner_rect = egui::Rect::from_min_max(
        egui::pos2(box_rect.left() + 28.0, box_rect.top() + 5.0),
        egui::pos2(box_rect.right() - clear_reserve, box_rect.bottom() - 5.0),
    );
    let mut inner_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    inner_ui.add(
        egui::TextEdit::singleline(value)
            .id(te_id)
            .frame(false)
            .desired_width(inner_rect.width())
            .text_color(palette::TEXT)
            .hint_text(RichText::new(hint).size(12.0).color(palette::SUBTLE)),
    );

    if !value.is_empty() {
        let clear_rect = egui::Rect::from_center_size(
            egui::pos2(box_rect.right() - 14.0, box_rect.center().y),
            Vec2::splat(18.0),
        );
        let clear_resp = ui.interact(
            clear_rect,
            ui.make_persistent_id((hint, "clear")),
            egui::Sense::click(),
        );
        let ccol = if clear_resp.hovered() {
            palette::TEXT
        } else {
            palette::MUTED
        };
        ui.painter().text(
            clear_rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            FontId::proportional(14.0),
            ccol,
        );
        if clear_resp.clicked() {
            value.clear();
        }
    }
}

fn hero_model_tex(
    ui: &egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    raw_hero_key: &str,
) -> Option<(egui::TextureId, Vec2)> {
    let clean = normalize_hero_key(raw_hero_key);
    if clean.is_empty() {
        return None;
    }
    let cache_key = format!("model_{clean}");
    if !tex_cache.contains_key(&cache_key) {
        if let Some(decoded) = meta.request_hero_model(&clean) {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [decoded.w as usize, decoded.h as usize],
                &decoded.rgba,
            );
            let handle = ui.ctx().load_texture(
                format!("model_tex_{clean}"),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            tex_cache.insert(cache_key.clone(), handle);
        }
    }
    tex_cache.get(&cache_key).map(|h| (h.id(), h.size_vec2()))
}

fn hero_icon_tex(
    ui: &egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    raw_hero_key: &str,
) -> Option<egui::TextureId> {
    let clean = normalize_hero_key(raw_hero_key);
    if clean.is_empty() {
        return None;
    }
    let cache_key = format!("hero_{clean}");
    if !tex_cache.contains_key(&cache_key) {
        if let Some(decoded) = meta.request_hero_icon(&clean) {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [decoded.w as usize, decoded.h as usize],
                &decoded.rgba,
            );
            let handle = ui.ctx().load_texture(
                format!("hero_tex_{clean}"),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            tex_cache.insert(cache_key.clone(), handle);
        }
    }
    tex_cache.get(&cache_key).map(|h| h.id())
}

fn hero_pick_pill(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    hero_key: &str,
    hero_name: &str,
    active: bool,
) -> egui::Response {
    let font_id = FontId::proportional(11.5);
    let galley = ui.fonts(|f| {
        f.layout_no_wrap(
            hero_name.to_string(),
            font_id,
            if active {
                palette::TEXT
            } else {
                palette::MUTED
            },
        )
    });
    let icon_sz = Vec2::new(22.0, 13.0);
    let pad_x = 8.0;
    let gap = 6.0;
    let total_w = pad_x * 2.0 + icon_sz.x + gap + galley.size().x;
    let total_h = 25.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, total_h), egui::Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }

    let bg = if active {
        Color32::from_rgba_unmultiplied(224, 70, 94, 48)
    } else if resp.hovered() {
        Color32::from_rgb(42, 38, 50)
    } else {
        palette::CARD_ALT
    };
    let border = if active {
        palette::CRIMSON
    } else {
        palette::BORDER
    };
    ui.painter()
        .rect(rect, CornerRadius::same(7), bg, Stroke::new(1.0_f32, border), egui::StrokeKind::Middle);

    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + pad_x, rect.center().y - icon_sz.y * 0.5),
        icon_sz,
    );
    if let Some(tid) = hero_icon_tex(ui, meta, tex_cache, hero_key) {
        egui::Image::new((tid, icon_sz))
            .corner_radius(CornerRadius::same(3))
            .paint_at(ui, icon_rect);
    } else {
        ui.painter()
            .rect_filled(icon_rect, CornerRadius::same(3), Color32::from_rgb(48, 44, 58));
    }

    let text_pos = egui::pos2(
        icon_rect.right() + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, palette::TEXT);
    resp
}

fn hero_icon_widget(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    raw_hero_key: &str,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if let Some(tid) = hero_icon_tex(ui, meta, tex_cache, raw_hero_key) {
        egui::Image::new((tid, size))
            .corner_radius(CornerRadius::same(4))
            .paint_at(ui, rect);
    } else {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(42, 38, 50));
    }
}

fn item_icon_widget(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    raw_key: &str,
    size: Vec2,
) {
    let clean = normalize_item_key(raw_key);
    if clean.is_empty() {
        return;
    }
    if !tex_cache.contains_key(&clean) {
        if let Some(decoded) = meta.request_item_icon(&clean) {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [decoded.w as usize, decoded.h as usize],
                &decoded.rgba,
            );
            let handle = ui.ctx().load_texture(
                format!("item_{clean}"),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            tex_cache.insert(clean.clone(), handle);
        }
    }
    if let Some(tex) = tex_cache.get(&clean) {
        ui.add(egui::Image::new((tex.id(), size)).corner_radius(CornerRadius::same(3)));
    } else {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(42, 38, 50));
    }
}

fn item_chip_with_icon(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    item_key: Option<&str>,
    text: &str,
    accent_col: Option<Color32>,
    muted_accent: bool,
) {
    let border_col = accent_col.unwrap_or_else(|| {
        if muted_accent {
            Color32::from_rgb(70, 64, 80)
        } else {
            palette::BORDER
        }
    });
    let text_col = accent_col.unwrap_or(palette::TEXT);
    let fill_col = match accent_col {
        Some(c) if c != palette::TEXT => Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 22),
        _ => palette::CARD_ALT,
    };
    egui::Frame::NONE
        .fill(fill_col)
        .stroke(Stroke::new(1.0_f32, border_col))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(k) = item_key {
                    item_icon_widget(ui, meta, tex_cache, k, Vec2::new(22.0, 16.0));
                }
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).color(text_col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
        });
}

fn render_item_chip_flow(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    chips: &[(Option<String>, String, Option<Color32>)],
    muted_accent: bool,
) {
    let max_x = ui.max_rect().right();
    let font_id = FontId::proportional(11.5);
    let mut idx = 0;
    while idx < chips.len() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let row_start_x = ui.cursor().left();
            while idx < chips.len() {
                let (ref icon_key, ref text, accent_col) = chips[idx];
                let galley =
                    ui.fonts(|f| f.layout_no_wrap(text.clone(), font_id.clone(), palette::TEXT));
                let est_w = galley.size().x + 18.0 + if icon_key.is_some() { 28.0 } else { 0.0 };
                let cursor_x = ui.cursor().left();
                if cursor_x > row_start_x + 1.0 && cursor_x + est_w > max_x - 2.0 {
                    break;
                }
                item_chip_with_icon(
                    ui,
                    meta,
                    tex_cache,
                    icon_key.as_deref(),
                    text,
                    accent_col,
                    muted_accent,
                );
                idx += 1;
            }
        });
        if idx < chips.len() {
            ui.add_space(4.0);
        }
    }
}

fn render_build_stage_with_icons(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    label: &str,
    items: &[(String, String, i32)],
    trailing_gap: bool,
) {
    if items.is_empty() {
        return;
    }
    ui.label(RichText::new(label).size(11.5).color(palette::MUTED));
    ui.add_space(3.0);
    let chips: Vec<(Option<String>, String, Option<Color32>)> = items
        .iter()
        .map(|(key, name, _cost)| (Some(key.clone()), name.clone(), None))
        .collect();
    render_item_chip_flow(ui, meta, tex_cache, &chips, false);
    if trailing_gap {
        ui.add_space(7.0);
    }
}

fn toggle_row(ui: &mut egui::Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let text_max = (ui.available_width() - 52.0).max(140.0);
        ui.allocate_ui_with_layout(
            Vec2::new(text_max, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(
                    RichText::new(title)
                        .font(heading_font(12.5))
                        .color(palette::TEXT),
                );
                wrapped_text(ui, desc, 11.0, palette::MUTED);
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if draw_pts_toggle(ui, value) {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

fn apply_visual_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = palette::BG;
    style.visuals.window_fill = palette::BG;
    style.visuals.widgets.noninteractive.bg_fill = palette::CARD;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette::TEXT);
    style.visuals.widgets.inactive.bg_fill = palette::CARD_ALT;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette::TEXT);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 42, 54);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette::TEXT);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(56, 50, 66);
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.bar_outer_margin = 2.0;
    style.spacing.scroll.bar_inner_margin = 8.0;
    style.interaction.selectable_labels = false;
    ctx.set_style(style);
}

fn heading_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("heading".into()))
}

fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(palette::CARD)
        .stroke(Stroke::new(1.0_f32, palette::BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
}

fn card_frame_scroll() -> egui::Frame {
    egui::Frame::NONE
        .fill(palette::CARD)
        .stroke(Stroke::new(1.0_f32, palette::BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin {
            left: 14,
            right: 4,
            top: 14,
            bottom: 14,
        })
}

fn hero_card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(palette::CARD_HERO)
        .stroke(Stroke::new(1.0_f32, palette::BORDER_CRIMSON))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
}

fn smooth_anim_t(ctx: &egui::Context, id: egui::Id, target: bool, speed: f32) -> f32 {
    let tgt = if target { 1.0_f32 } else { 0.0_f32 };
    let cur = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(tgt);
    let next = if (tgt - cur).abs() <= 0.002 {
        tgt
    } else {
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        let alpha = 1.0 - (-dt * speed).exp();
        let v = (cur + (tgt - cur) * alpha).clamp(0.0, 1.0);
        ctx.request_repaint();
        v
    };
    ctx.data_mut(|d| d.insert_temp(id, next));
    next
}

fn blend_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 * inv + b.r() as f32 * t).round() as u8,
        (a.g() as f32 * inv + b.g() as f32 * t).round() as u8,
        (a.b() as f32 * inv + b.b() as f32 * t).round() as u8,
        (a.a() as f32 * inv + b.a() as f32 * t).round() as u8,
    )
}

fn pts_setting_card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgb(24, 22, 26))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(38, 35, 42)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(14, 12))
}

fn pts_setting_icon_badge(ui: &mut egui::Ui, kind: SettingIcon, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
    let bg = if active {
        Color32::from_rgb(48, 25, 32)
    } else {
        Color32::from_rgb(38, 36, 42)
    };
    let fg = if active {
        Color32::from_rgb(228, 86, 108)
    } else {
        Color32::from_rgb(176, 174, 184)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    draw_setting_icon(ui.painter(), rect.center(), kind, fg);
}

fn pts_setting_row(
    ui: &mut egui::Ui,
    icon: SettingIcon,
    icon_active: bool,
    title: &str,
    subtitle: Option<&str>,
    right_ui: impl FnOnce(&mut egui::Ui),
) {
    pts_setting_row_reserved(ui, icon, icon_active, title, subtitle, 56.0, right_ui);
}

fn pts_setting_row_reserved(
    ui: &mut egui::Ui,
    icon: SettingIcon,
    icon_active: bool,
    title: &str,
    subtitle: Option<&str>,
    right_reserve: f32,
    right_ui: impl FnOnce(&mut egui::Ui),
) {
    let row_h = if subtitle.is_some() { 36.0 } else { 32.0 };
    let w = ui.available_width();
    let text_w = (w - 32.0 - 12.0 - right_reserve).max(90.0);
    ui.allocate_ui_with_layout(
        Vec2::new(w, row_h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            pts_setting_icon_badge(ui, icon, icon_active);
            ui.add_space(6.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, row_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    if subtitle.is_none() {
                        ui.add_space(6.0);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .font(heading_font(13.0))
                                .color(palette::TEXT),
                        )
                        .truncate(),
                    );
                    if let Some(sub) = subtitle {
                        ui.add(
                            egui::Label::new(RichText::new(sub).size(11.0).color(palette::MUTED))
                                .truncate(),
                        );
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right_ui);
        },
    );
}

fn pts_setting_toggle_row(
    ui: &mut egui::Ui,
    icon: SettingIcon,
    title: &str,
    subtitle: Option<&str>,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    pts_setting_row(ui, icon, *value, title, subtitle, |ui| {
        changed = draw_pts_toggle(ui, value);
    });
    changed
}

fn pts_setting_slider_row(
    ui: &mut egui::Ui,
    icon: SettingIcon,
    title: &str,
    value: &mut i32,
    min: i32,
    max: i32,
) -> bool {
    let mut changed = false;
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, 32.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            pts_setting_icon_badge(ui, icon, false);
            ui.add_space(6.0);
            ui.allocate_ui_with_layout(
                Vec2::new(78.0, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(title)
                            .font(heading_font(12.8))
                            .color(palette::TEXT),
                    );
                },
            );
            let slider_w = (ui.available_width() - 48.0).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(slider_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed = draw_crimson_slider(ui, value, min, max);
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{value}%"))
                        .font(heading_font(12.0))
                        .color(palette::TEXT),
                );
            });
        },
    );
    changed
}

fn minimap_legend_row(ui: &mut egui::Ui, kind: MapMarkerKind, text: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
            draw_map_legend_icon(ui.painter(), r.center(), kind);
            ui.add_space(4.0);
            ui.label(RichText::new(text).size(11.8).color(palette::TEXT));
        },
    );
}

fn animated_rounded_choice_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let anim_id = ui.make_persistent_id(("round_choice_btn", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 18.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 24.0);
    let fill = blend_color(
        blend_color(Color32::from_rgb(31, 29, 34), Color32::from_rgb(44, 41, 49), hov_t),
        Color32::from_rgb(64, 34, 44),
        prs_t,
    );
    let border = blend_color(
        blend_color(Color32::from_rgb(62, 59, 68), Color32::from_rgb(108, 96, 118), hov_t),
        palette::CRIMSON,
        prs_t,
    );
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).font(heading_font(12.2)).color(palette::TEXT))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border))
                .corner_radius(CornerRadius::same(16))
                .min_size(Vec2::new(88.0, 32.0)),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    resp
}

fn pill_button(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let anim_id = ui.make_persistent_id(("pill_btn", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let act_t = smooth_anim_t(ui.ctx(), anim_id.with("a"), active, 18.0);
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 20.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 26.0);

    let rest_fill = blend_color(
        palette::CARD_ALT,
        Color32::from_rgba_unmultiplied(224, 70, 94, 38),
        act_t,
    );
    let fill = blend_color(
        blend_color(rest_fill, Color32::from_rgb(48, 43, 56), hov_t * (1.0 - act_t * 0.4)),
        Color32::from_rgba_unmultiplied(224, 70, 94, 86),
        prs_t,
    );
    let rest_border = blend_color(palette::BORDER, palette::CRIMSON, act_t);
    let border_col = blend_color(
        blend_color(rest_border, Color32::from_rgb(112, 98, 126), hov_t * (1.0 - act_t)),
        palette::CRIMSON,
        prs_t,
    );
    let color = blend_color(
        blend_color(palette::MUTED, palette::TEXT, hov_t * 0.8),
        palette::TEXT,
        act_t.max(prs_t),
    );
    let h = 28.0 - prs_t * 1.0;
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).size(11.5).color(color))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border_col))
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(0.0, h))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    resp
}

fn accent_button(ui: &mut egui::Ui, text: &str, primary: bool) -> egui::Response {
    let anim_id = ui.make_persistent_id(("accent_btn", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let pri_t = smooth_anim_t(ui.ctx(), anim_id.with("act"), primary, 18.0);
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 20.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 26.0);

    let sec_fill = blend_color(palette::CARD_ALT, Color32::from_rgb(48, 43, 56), hov_t);
    let pri_fill = blend_color(palette::CRIMSON, Color32::from_rgb(240, 86, 110), hov_t);
    let base_fill = blend_color(sec_fill, pri_fill, pri_t);
    let fill = if pri_t > 0.5 {
        blend_color(base_fill, Color32::from_rgb(176, 44, 66), prs_t)
    } else {
        blend_color(base_fill, Color32::from_rgb(66, 36, 46), prs_t)
    };
    let border_col = blend_color(
        blend_color(palette::BORDER, Color32::from_rgb(112, 98, 126), hov_t),
        palette::CRIMSON,
        pri_t.max(prs_t * 0.7),
    );
    let h = 30.0 - prs_t * 1.0;
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).size(12.0).color(palette::TEXT))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border_col))
                .corner_radius(CornerRadius::same(8))
                .min_size(Vec2::new(0.0, h))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    resp
}

fn status_chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26);
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, color))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(11.0).color(color))
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
}

enum HeaderPillKind {
    Dot(Color32),
    CrossedSwords,
}

fn header_capsule_pill(
    ui: &mut egui::Ui,
    text: &str,
    kind: HeaderPillKind,
) -> egui::Response {
    let font_id = heading_font(11.8);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font_id, palette::TEXT));
    let icon_w = match kind {
        HeaderPillKind::Dot(_) => 10.0,
        HeaderPillKind::CrossedSwords => 15.0,
    };
    let gap = 7.0;
    let pad_x = 12.0;
    let w = pad_x * 2.0 + icon_w + gap + galley.size().x;
    let h = 29.0;

    let anim_id = ui.make_persistent_id(("hdr_pill", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 20.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 26.0);

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));

    let fill = blend_color(
        blend_color(
            Color32::from_rgb(33, 31, 38),
            Color32::from_rgb(44, 41, 50),
            hov_t,
        ),
        Color32::from_rgb(54, 48, 60),
        prs_t,
    );
    let stroke_col = blend_color(
        Color32::from_rgb(52, 48, 60),
        Color32::from_rgb(82, 76, 94),
        hov_t,
    );
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(15),
        fill,
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );

    let ic_center = egui::pos2(rect.left() + pad_x + icon_w * 0.5, rect.center().y);
    match kind {
        HeaderPillKind::Dot(c) => {
            p.circle_filled(ic_center, 3.6, c);
        }
        HeaderPillKind::CrossedSwords => {
            draw_crossed_swords_icon(p, ic_center, Color32::from_rgb(176, 172, 188));
        }
    }

    let text_pos = egui::pos2(
        rect.left() + pad_x + icon_w + gap,
        rect.center().y - galley.size().y * 0.5 - 0.5,
    );
    p.galley(text_pos, galley, palette::TEXT);
    resp
}

fn header_window_ctrl_button(ui: &mut egui::Ui, salt: &str, minimize: bool) -> egui::Response {
    let anim_id = ui.make_persistent_id(("hdr_win_ctrl", salt));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 22.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 28.0);

    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));

    let hov_fill = if minimize {
        Color32::from_rgb(40, 38, 46)
    } else {
        Color32::from_rgba_unmultiplied(224, 70, 94, 52)
    };
    let prs_fill = if minimize {
        Color32::from_rgb(50, 48, 58)
    } else {
        Color32::from_rgba_unmultiplied(224, 70, 94, 96)
    };
    let fill = blend_color(
        blend_color(Color32::TRANSPARENT, hov_fill, hov_t),
        prs_fill,
        prs_t,
    );
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), fill);
    }
    let ic_col = blend_color(
        Color32::from_rgb(162, 158, 172),
        if minimize {
            palette::TEXT
        } else {
            Color32::from_rgb(255, 228, 232)
        },
        hov_t.max(prs_t),
    );
    draw_window_control_icon(ui.painter(), rect.center(), minimize, ic_col);
    resp
}
