pub(crate) mod visuals;

use crate::audio::{
    load_voice_prefs, save_voice_prefs, AudioEngine, AudioMode, CueTone, VoiceNarrator,
    VoicePrefsCfg, VoiceVerbosity,
};
use crate::auth::{
    clear_saved_auth_session, load_saved_auth_session, logout_with_token, open_url_in_browser,
    save_saved_auth_session, spawn_fetch_my_alerts, spawn_generate_referral,
    spawn_install_release_update, spawn_login_request, spawn_prepare_bug_screenshot,
    spawn_prepare_clipboard_bug_screenshot, spawn_register_request, spawn_release_check,
    spawn_session_resume, spawn_submit_support_alert, spawn_subscription_check,
    subscriptions_url_for_user, validate_registration_fields, AuthSession, PreparedBugScreenshot,
    ReferralSummary, ReleaseUpdateInfo, SubscriptionInfo, SubscriptionSyncResult,
    SupportTicketItem, APP_VERSION, BUG_REPORT_CATEGORIES, TELEGRAM_URL,
};
use crate::coach::build::{
    analyze_live_build, evaluate_starting_gold_advice, resolve_role_build_stages, LiveBuildPlan,
    MatchBuildStage,
};
use crate::coach::draft::{
    build_live_draft_advice_with_prefs, recommend_draft_overlay_picks, role_pool_heroes,
    HeroPoolPrefs,
};
use crate::coach::heroes::{hero_matches_search, primary_role_for_hero, ALL_HEROES};
use crate::coach::wards::WardAdvisor;
use crate::coach::{
    build_sample_post_game_summary, evaluate_hero_mana_status, evaluate_match,
    evaluate_neutral_advisor, format_clock, format_seconds_ru, hero_default_skill,
    pace_rating_label, AlertCategory, AlertPrefs, CoachSnapshot, CombatTracker, MatchSimulator,
    NotificationDispatch, PostGameSummary, PostGameTracker, Role, RoleAlertPolicy, RoshanTracker,
    SkillAdvisor, TipSeverity,
};
use crate::gsi::server::{SharedGsiState, DEFAULT_GSI_PORT, GSI_AUTH_TOKEN};
use crate::gsi::types::{format_hero_name, format_item_name, MatchPhase, NormalizedGameState};
use crate::meta::{
    normalize_hero_key, normalize_item_key, DecodedIcon, MetaService, RuneIconKind, SyncStatus,
};
use crate::overlay::{
    BoardBuildItem, BoardThreatItem, BuildCounterPin, BuildWindowData, BuildWindowItem,
    CoachBoardData, DraftOverlayData, DraftOverlayHero, EnemyPresenceStatusKind, HotkeyEvent,
    MenuOverlayData, MinimapEnemyStripPin, MinimapEnemyWardPin, MinimapFriendlyWardPin,
    MinimapMissingHeroPin, MinimapOverlayData, MinimapWardPin, OverlayController, OverlayHotkey,
    OverlayHudSnapshot, OverlayPosition, OverlayToast, PostGameOverlayData,
};
use crate::vision::{EnemyPresenceStatus, VisionTracker};
use crate::steam::{
    install_gsi_config, refresh_outdated_gsi_cfg_if_needed, scan_steam_environment,
    SteamDiagnostics,
};
use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2, ViewportCommand};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use visuals::{
    blend_color, build_banner_bg_shape, build_nick_badge_texture, contrast_fg_on,
    draw_account_icon, draw_account_row_icon, draw_ban_icon, draw_centered_circle_badge,
    draw_chevron_icon, draw_crimson_slider, draw_eye_icon, draw_heart_icon,
    draw_hero_card_tile, draw_map_legend_icon, draw_minimap_showcase_card, draw_pace_gauge,
    draw_profile_avatar, draw_pts_toggle, draw_role_icon, draw_screen_preview,
    draw_segmented_bar, draw_segmented_choices, draw_setting_icon, draw_sidebar_icon,
    draw_stat_kpi, draw_timer_tile, draw_toast_preview_card, draw_window_control_icon, palette,
    set_active_app_theme, AppTheme, AvatarFrame, BannerBackground, HERO_POOL_TILE_H, MapMarkerKind,
    NickBadge, SettingIcon, SidebarIcon,
};

pub const LOGIN_WIN_W: f32 = 1300.0;
pub const LOGIN_WIN_H: f32 = 800.0;
const MAIN_WIN_W: f32 = 1300.0;
const MAIN_WIN_H: f32 = 800.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Home,
    Meta,
    Draft,
    Overlay,
    Match,
    MyHeroes,
    Settings,
    BugReport,
    Account,
}

struct AttachedBugShot {
    name: String,
    data_url: String,
    thumb_tex: egui::TextureHandle,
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
    ConsumeAegis,
    DismissPostGame,
    TestPostGameCard,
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
    combat_fade_enabled: bool,
    overlay_pos: OverlayPosition,
    map_wards_enabled: bool,
    minimap_on_left: bool,
    minimap_large: bool,
    alert_prefs: AlertPrefs,
    manual_allies: Vec<String>,
    manual_enemies: Vec<String>,
    preview_hero_key: String,

    alert_dispatch: NotificationDispatch,
    combat_tracker: CombatTracker,
    post_game: PostGameTracker,
    latest_post_game: Option<PostGameSummary>,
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
    hero_pool_prefs: HeroPoolPrefs,
    latest_draft_overlay_keys: Vec<String>,
    pending_toggle_favs: Vec<(Role, String)>,
    draft_matchups_warmed: Option<(String, Role)>,
}

fn format_talent_board_card(rec: Option<crate::coach::TalentRecommendation>) -> (String, String) {
    let Some(tr) = rec else {
        return (String::new(), String::new());
    };
    let check = if tr.already_picked { " ✓" } else { "" };
    let title = if let Some(wr) = tr.best_wr {
        format!("Тир {} · {}: {:.1}% WR{}", tr.tier, tr.best_side_label, wr, check)
    } else {
        format!("Тир {} · {} (реком.){}", tr.tier, tr.best_side_label, check)
    };
    let alt_label = if tr.is_left { "Прав" } else { "Лев" };
    let best_short_lbl = if tr.is_left { "Лев" } else { "Прав" };
    let cmp = match (tr.best_wr, tr.alt_wr) {
        (Some(b), Some(a)) => format!("{best_short_lbl}: {b:.1}% vs {alt_label}: {a:.1}%"),
        (Some(b), None) => format!("{best_short_lbl}: {b:.1}% WR (пики: {})", tr.best_picks),
        _ => format!("Выбор по матчам: {best_short_lbl}"),
    };
    (title, format!("{} | {cmp}", tr.best_text))
}

impl LiveCoachCore {
    fn new(shared_gsi: Arc<SharedGsiState>, meta: Arc<MetaService>) -> Self {
        let init_voice = load_voice_prefs();
        let init_audio_mode = init_voice.resolved_mode();
        let audio = AudioEngine::new();
        let overlay = OverlayController::new(audio.clone());
        overlay.set_position(OverlayPosition::TopCenter);
        overlay.set_toasts_enabled(true);
        overlay.set_hud_enabled(true);
        overlay.set_audio_mode(init_audio_mode);
        overlay.set_minimap_config(true, false, true);

        Self {
            shared_gsi,
            meta,
            audio,
            overlay,
            role: Role::Carry,
            audio_mode: init_audio_mode,
            overlay_toasts: true,
            overlay_hud: true,
            board_visible: false,
            hide_build: false,
            hide_neutral: false,
            combat_fade_enabled: true,
            overlay_pos: OverlayPosition::TopCenter,
            map_wards_enabled: true,
            minimap_on_left: true,
            minimap_large: false,
            alert_prefs: AlertPrefs::default(),
            manual_allies: Vec::new(),
            manual_enemies: Vec::new(),
            preview_hero_key: "juggernaut".to_string(),
            alert_dispatch: NotificationDispatch::default(),
            combat_tracker: CombatTracker::default(),
            post_game: PostGameTracker::default(),
            latest_post_game: None,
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
            hero_pool_prefs: HeroPoolPrefs::load_from_disk(),
            latest_draft_overlay_keys: Vec::new(),
            pending_toggle_favs: Vec::new(),
            draft_matchups_warmed: None,
        }
    }

    fn active_game_state(&mut self) -> Option<NormalizedGameState> {
        let real_state = self
            .shared_gsi
            .latest
            .lock()
            .ok()
            .and_then(|guard| guard.clone());

        if let Some(mut real) = real_state {
            self.shared_gsi.synced_clock_now(&mut real);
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
            detail: String::new(),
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
                } else if title.contains("смок") {
                    self.meta.request_item_icon("smoke_of_deceit")
                } else if title.contains("мана-реген") || title.contains("кларити") {
                    self.meta.request_item_icon("clarity")
                } else if title.contains("под руну") {
                    Some(self.meta.request_rune_icon(RuneIconKind::Power))
                } else if title.contains("обзор") || title.contains("вард") {
                    self.meta.request_item_icon("ward_observer")
                } else {
                    hero_fallback
                        .filter(|s| !s.is_empty())
                        .and_then(|k| self.meta.request_hero_icon(k))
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
                    detail: String::new(),
                    severity: TipSeverity::Timing,
                    duration: Duration::from_secs(7),
                    icon: self.meta.request_item_icon("tango"),
                    sound: Some((CueTone::Timing, gold_msg)),
                });
            }
        }

        let (console_rosh, console_aegis_lost) = self.vision.take_console_roshan_events();
        if console_rosh && self.roshan.killed_at_clock.is_none() {
            self.trigger_roshan_killed(state.map.clock_time);
        }
        if console_aegis_lost {
            self.roshan.mark_aegis_consumed();
        }
        if let Some(rosh_alert) = self.roshan.sync_from_gsi(state) {
            if self.alert_prefs.roshan {
                let spoken = rosh_alert.title.clone();
                self.overlay.show_toast(OverlayToast {
                    category_tag: rosh_alert.category.badge().to_string(),
                    title: rosh_alert.title,
                    detail: rosh_alert.detail,
                    severity: rosh_alert.severity,
                    duration: rosh_alert.duration,
                    icon: self.meta.request_item_icon("aegis"),
                    sound: Some((rosh_alert.tone, spoken)),
                });
            }
        }

        if self.alert_prefs.hero_alerts
            && matches!(state.phase(), MatchPhase::PreGame | MatchPhase::InProgress)
        {
            let hkey = crate::meta::normalize_hero_key(&state.hero.name);
            if let Some(ht_data) = crate::coach::hero_talent_db().get(&hkey) {
                for sk in &ht_data.skills {
                    let _ = self.meta.request_ability_icon(&sk.key);
                }
            }
            if let Some((skill_name, ability_key)) = self.skill_advisor.evaluate(state) {
                let ab_icon = if ability_key.starts_with("__talent__:") {
                    self.meta.request_hero_icon(&state.hero.name)
                } else {
                    self.meta.request_ability_icon(&ability_key)
                };
                self.overlay.show_skill_pill(&skill_name, ab_icon);
            }
        }

        let (extra_enemies, dead_enemies, dead_enemy_keys) =
            self.collect_enemy_context(Some(state));
        let tracked_enemies = self.vision.tracked_enemy_snapshots_from_strip(
            &extra_enemies,
            &dead_enemies,
            state.map.clock_time,
            &self.meta,
        );
        let cluster_uvs = self.vision.visible_enemy_cluster_uvs(&dead_enemy_keys);

        let ward_alert = self.ward_advisor.evaluate_with_smart_context(
            state,
            self.role,
            self.map_wards_enabled,
            enemies_5v5,
            &tracked_enemies,
        );
        if let Some(wa) = ward_alert {
            let tag = wa.category.badge();
            let icon = self.resolve_toast_icon(tag, &wa.title, None);
            let spoken = wa.title.clone();
            self.overlay.show_toast(OverlayToast {
                category_tag: tag.to_string(),
                title: wa.title,
                detail: wa.detail,
                severity: wa.severity,
                duration: wa.duration,
                icon,
                sound: Some((wa.tone, spoken)),
            });
        }

        let mut alerts = self.alert_dispatch.collect_alerts(
            state,
            self.role,
            &self.roshan,
            &self.alert_prefs,
        );
        let tactical = self.alert_dispatch.collect_tactical_vision_alerts(
            state,
            self.role,
            &self.alert_prefs,
            &tracked_enemies,
            &cluster_uvs,
        );
        alerts.extend(tactical);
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
                detail: alert.detail,
                severity: alert.severity,
                duration: alert.duration,
                icon,
                sound: Some((alert.tone, spoken)),
            });
        }

        let context_alerts = self.alert_dispatch.collect_match_context_alerts(
            state,
            self.role,
            enemies_5v5,
            build.map(|b| &b.focus_priority),
            &self.alert_prefs,
        );
        for alert in context_alerts {
            let tag = alert.category.badge();
            let icon = self.resolve_toast_icon(tag, &alert.title, Some(hero_fallback));
            let spoken = alert.title.clone();
            self.overlay.show_toast(OverlayToast {
                category_tag: tag.to_string(),
                title: alert.title,
                detail: alert.detail,
                severity: alert.severity,
                duration: alert.duration,
                icon,
                sound: Some((alert.tone, spoken)),
            });
        }

        if self.alert_prefs.hero_alerts && state.phase() == MatchPhase::InProgress {
            if let Some(next_item) = build.and_then(|b| b.next_item.as_ref()) {
                let bb_guard_blocks = !next_item.key.contains("black_king_bar")
                    && evaluate_match(state, self.role, &self.roshan)
                        .buyback
                        .purchase_breaks_buyback(next_item.cost);
                if !bb_guard_blocks
                    && next_item.cost >= 2000
                    && state.player.gold >= next_item.cost
                    && !self.notified_item_afford.contains(&next_item.key)
                {
                    self.notified_item_afford.insert(next_item.key.clone());
                    let title = format!("Хватает на {} ({} з.)", next_item.name, next_item.cost);
                    self.overlay.show_toast(OverlayToast {
                        category_tag: "СБОРКА".to_string(),
                        title: title.clone(),
                        detail: next_item.reason.clone(),
                        severity: TipSeverity::Neutral,
                        duration: Duration::from_secs(5),
                        icon: self.meta.request_item_icon(&next_item.key),
                        sound: Some((CueTone::Info, title)),
                    });
                }
            }
        }
    }

    fn sync_in_game_hud(
        &self,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
        build: Option<&LiveBuildPlan>,
    ) {
        let Some((st, s)) = state.zip(snap) else {
            self.overlay.update_hud(OverlayHudSnapshot {
                visible: false,
                in_match: false,
                ..Default::default()
            });
            return;
        };
        if !st.is_in_match() || matches!(st.phase(), MatchPhase::Drafting | MatchPhase::PostGame) {
            self.overlay.update_hud(OverlayHudSnapshot {
                visible: false,
                in_match: false,
                ..Default::default()
            });
            return;
        }

        let t1 = s.timers.first();
        let t2 = s.timers.get(1);
        let (status_pill, status_ready, status_warning) = if let Some(ref rosh) = s.roshan_status {
            (rosh.clone(), false, false)
        } else if s.buyback.risk_spending {
            (
                format!("Выкуп! +{}з", s.buyback.reserve_after_buyback),
                false,
                true,
            )
        } else if s.buyback.almost_ready {
            (
                format!("Выкуп -{}з", s.buyback.gold_needed),
                false,
                true,
            )
        } else {
            (s.buyback.label.clone(), s.buyback.ready, false)
        };

        let kda_label = format!(
            "КДА {} / {} / {}",
            st.player.kills, st.player.deaths, st.player.assists
        );
        let cs_label = format!(
            "Крипы {}/{} · {} GPM",
            st.player.lasthits, st.player.denies, st.player.gpm
        );
        let (farm_badge, farm_severity) = if s.pace.show_cs_benchmark {
            let (lbl, sev) = pace_rating_label(&s.pace);
            let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
            (format!("{lbl} {sign}{}", s.pace.delta_lh), sev)
        } else {
            (format!("Золото {} з.", st.player.gold), TipSeverity::Neutral)
        };

        let hero_key = normalize_hero_key(&st.hero.name);
        let hero_name = if !st.hero.name.is_empty() {
            format_hero_name(&st.hero.name)
        } else {
            String::new()
        };
        let gold_label = format!("{} золота", st.player.gold);
        let hero_icon = if !st.hero.name.is_empty() {
            self.meta.request_hero_icon(&st.hero.name)
        } else {
            None
        };
        let mana_casts_badge = evaluate_hero_mana_status(st, self.role)
            .map(|ms| ms.hud_badge)
            .unwrap_or_default();
        let next_item_badge = build
            .and_then(|b| b.next_item.as_ref())
            .map(|it| format!("{} {}", it.name, it.target_time_label))
            .unwrap_or_default();

        self.overlay.update_hud(OverlayHudSnapshot {
            visible: true,
            in_match: true,
            hero_key,
            hero_name,
            hero_level: st.hero.level,
            role_label: self.role.label().to_string(),
            gold_label,
            hp_pct: st.hero.health_percent.clamp(0, 100) as u8,
            mana_pct: st.hero.mana_percent.clamp(0, 100) as u8,
            mana_casts_badge,
            next_item_badge,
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
            status_ready,
            status_warning,
            kda_label,
            cs_label,
            farm_badge,
            farm_severity,
            hero_icon,
        });
    }

    fn sync_coach_board(
        &self,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
        build: Option<&LiveBuildPlan>,
        enemies_5v5: &[String],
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
            if let Some(hero_entry) = crate::coach::heroes::find_catalog_hero(&active_key) {
                self.meta
                    .ensure_hero_talent_winrates(hero_entry.id, hero_entry.key);
            }
            let (preview_talent_title, preview_talent_detail) = format_talent_board_card(
                crate::coach::hero_talent_recommendation(&active_key, 1, &[]),
            );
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
                talent_title: preview_talent_title,
                talent_detail: preview_talent_detail,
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
                focus_summary: String::new(),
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
        // Prewarm hero skill icons & live talent winrates cleanly so level-up pills and board cards stay instant.
        let hero_key_norm = crate::meta::normalize_hero_key(&st.hero.name);
        if let Some(hero_entry) = crate::coach::heroes::find_catalog_hero(&hero_key_norm) {
            self.meta
                .ensure_hero_talent_winrates(hero_entry.id, hero_entry.key);
        }
        if let Some(ht_data) = crate::coach::hero_talent_db().get(&hero_key_norm) {
            for sk in &ht_data.skills {
                let _ = self.meta.request_ability_icon(&sk.key);
            }
        }
        let fallback_rec = crate::coach::suggest_skill_from_db(st);
        let skill_hint = self
            .skill_advisor
            .current_recommendation
            .as_deref()
            .map(|sk| {
                if sk.starts_with("Талант") {
                    sk.to_string()
                } else {
                    format!("Прокачай: {sk}")
                }
            })
            .or_else(|| fallback_rec.as_ref().map(|(lbl, _)| format!("Прокачай: {lbl}")))
            .unwrap_or_else(|| format!("Далее: {def_sk_name}"));
        let resolved_ab_key = self
            .skill_advisor
            .current_ability_key
            .as_deref()
            .or_else(|| fallback_rec.as_ref().map(|(_, k)| k.as_str()));
        let skill_icon = resolved_ab_key
            .and_then(|k| {
                if k.starts_with("__talent__:") {
                    self.meta.request_hero_icon(&st.hero.name)
                } else {
                    self.meta.request_ability_icon(k)
                }
            })
            .or_else(|| self.meta.request_ability_icon(def_sk_key));
        let (talent_title, talent_detail) = format_talent_board_card(
            self.skill_advisor.current_talent.clone().or_else(|| {
                crate::coach::hero_talent_recommendation(&st.hero.name, st.hero.level, &st.abilities)
            }),
        );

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

        let neutral_plan = evaluate_neutral_advisor(st, self.role, enemies_5v5);
        let neutral_title = neutral_plan.board_title;
        let neutral_detail = neutral_plan.board_detail;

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

        let buyback_summary = if let Some(ref hint) = s.buyback.guard_hint {
            if let Some(ref rosh) = s.roshan_status {
                format!("{hint} · {rosh}")
            } else {
                hint.clone()
            }
        } else if let Some(ref rosh) = s.roshan_status {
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
            talent_title,
            talent_detail,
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
            focus_summary: build
                .map(|b| b.focus_priority.summary.clone())
                .unwrap_or_default(),
            threats,
            hide_build: self.hide_build,
            hide_neutral: self.hide_neutral,
        });
    }

    fn sync_build_window(
        &self,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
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
        let mut situational_chips: Vec<crate::overlay::BuildSituationalItem> = Vec::new();
        for sit in &plan.situational {
            if situational_chips.len() >= 4 {
                break;
            }
            if !situational_chips.iter().any(|s| s.name == sit.name) {
                situational_chips.push(crate::overlay::BuildSituationalItem {
                    name: sit.name.clone(),
                    owned: sit.owned,
                    icon: self.meta.request_item_icon(&sit.key),
                });
            }
        }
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
            counters.truncate(5);
        }

        let (focus_target, focus_reason, focus_icon) = plan
            .focus_priority
            .primary
            .first()
            .map(|c| {
                let ic = self
                    .meta
                    .cached_hero_portrait_if_ready(&c.hero_key)
                    .or_else(|| self.meta.request_hero_icon(&c.hero_key));
                (c.hero_name.clone(), c.reason.clone(), ic)
            })
            .unwrap_or_default();
        let focus_avoid = plan
            .focus_priority
            .avoid
            .first()
            .map(|a| a.hero_name.clone())
            .unwrap_or_default();

        let buyback_guard_msg = snap
            .filter(|s| s.buyback.guard_active)
            .and_then(|s| {
                if s.buyback.risk_spending {
                    Some(format!(
                        "СТРАЖ ВЫКУПА: запас {}з (цена {}з)",
                        s.buyback.reserve_after_buyback, s.buyback.cost
                    ))
                } else if s.buyback.almost_ready {
                    Some(format!(
                        "СТРАЖ ВЫКУПА: добери {}з (цена {}з)",
                        s.buyback.gold_needed, s.buyback.cost
                    ))
                } else if let Some(next_it) = plan.next_item.as_ref() {
                    if !next_it.owned
                        && !next_it.key.contains("black_king_bar")
                        && s.buyback.purchase_breaks_buyback(next_it.cost)
                    {
                        Some(format!(
                            "СТРАЖ ВЫКУПА: {} закроет байбэк ({}з)",
                            next_it.name, s.buyback.cost
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .unwrap_or_default();

        let stage_title = match plan.stage {
            MatchBuildStage::Start => "Стартовая сборка",
            MatchBuildStage::Early => "Ранняя сборка",
            MatchBuildStage::Mid => "Мид-гейм сборка",
            MatchBuildStage::Late => "Поздняя сборка",
        }
        .to_string();

        self.overlay.update_build_window(BuildWindowData {
            visible: true,
            stage_tag: plan.stage.short_tag().to_string(),
            stage_title,
            role_label: self.role.label().to_string(),
            counters,
            items,
            situational: situational_chips,
            focus_target,
            focus_reason,
            focus_avoid,
            focus_icon,
            buyback_guard_msg,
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

    fn collect_enemy_context(
        &self,
        state: Option<&NormalizedGameState>,
    ) -> (Vec<String>, Vec<String>, Vec<String>) {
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
        let dead_enemy_keys: Vec<String> = dead_enemies
            .iter()
            .map(|s| normalize_hero_key(s))
            .filter(|k| !k.is_empty())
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

        (extra_enemies, dead_enemies, dead_enemy_keys)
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
        let prompt_rem = self.ward_advisor.prompt_remaining_secs(clock_time);
        let ward_spots = if matches!(self.role, Role::Carry | Role::Offlane) {
            Vec::new()
        } else {
            self.ward_advisor
                .active_spots
                .iter()
                .filter(|s| {
                    self.role != Role::Mid || crate::coach::wards::is_strict_mid_spot(s.u, s.v)
                })
                .map(|s| MinimapWardPin {
                    kind: s.kind,
                    u: s.u,
                    v: s.v,
                    remaining_secs: prompt_rem,
                })
                .collect()
        };

        let friendly_wards: Vec<MinimapFriendlyWardPin> = self
            .ward_advisor
            .friendly_wards
            .iter()
            .map(|w| {
                let total_secs = if w.is_sentry { 420 } else { 360 };
                let remaining_secs = if w.exact_timer {
                    (w.expires_clock - clock_time).clamp(0, total_secs as i32) as u16
                } else {
                    total_secs
                };
                MinimapFriendlyWardPin {
                    u: w.u,
                    v: w.v,
                    is_sentry: w.is_sentry,
                    remaining_secs,
                    total_secs,
                    exact_timer: w.exact_timer,
                }
            })
            .collect();

        let (extra_enemies, dead_enemies, dead_enemy_keys) = self.collect_enemy_context(state);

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

        let full_strip_names: Vec<&str> = if enemy_strip.len() >= 5 {
            enemy_strip.iter().map(|e| e.hero_name.as_str()).collect()
        } else {
            Vec::new()
        };

        let missing_heroes = self
            .vision
            .confirmed_missing_markers(clock_time, &self.meta)
            .into_iter()
            .filter(|m| {
                let is_dead = dead_enemy_keys.iter().any(|dk| {
                    crate::gsi::types::format_hero_name(dk).eq_ignore_ascii_case(&m.hero_name)
                });
                let in_full_strip = full_strip_names.is_empty()
                    || full_strip_names
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(&m.hero_name));
                !is_dead && in_full_strip
            })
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

        self.overlay.update_minimap(MinimapOverlayData {
            in_match: true,
            ward_spots,
            friendly_wards,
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
        let theme = crate::ui::visuals::active_app_theme();
        self.overlay.set_theme(theme);
        self.overlay.update_menu(MenuOverlayData {
            visible: !in_match,
            role: self.role,
            live_dot,
            theme,
        });
    }

    fn sync_draft_overlay(
        &mut self,
        state: Option<&NormalizedGameState>,
        allies_5v5: &[String],
        enemies_5v5: &[String],
    ) {
        let Some(st) = state else {
            self.latest_draft_overlay_keys.clear();
            self.overlay.update_draft(DraftOverlayData::default());
            return;
        };
        if st.phase() != MatchPhase::Drafting || !st.hero.name.is_empty() || self.simulator.active
        {
            self.latest_draft_overlay_keys.clear();
            self.overlay.update_draft(DraftOverlayData::default());
            return;
        }

        // Prewarm OpenDota hero matchup details once per (match_id, role) for live counter scoring
        let warm_key = (st.map.matchid.clone(), self.role);
        if self.draft_matchups_warmed.as_ref() != Some(&warm_key) {
            self.draft_matchups_warmed = Some(warm_key);
            let role_pool = role_pool_heroes(self.role);
            let ids: Vec<u32> = self
                .meta
                .db
                .lock()
                .ok()
                .map(|db| {
                    role_pool
                        .iter()
                        .filter_map(|p| db.find_hero(p.id).map(|h| h.id))
                        .collect()
                })
                .unwrap_or_default();
            for id in ids {
                self.meta.ensure_hero_details(id);
            }
        }

        let advice = {
            let db_guard = self.meta.db.lock().ok();
            recommend_draft_overlay_picks(
                self.role,
                &st.hero.name,
                allies_5v5,
                enemies_5v5,
                &st.draft.banned_heroes,
                db_guard.as_deref(),
                Some(&self.hero_pool_prefs),
            )
        };

        let mut keys = Vec::with_capacity(5);
        let mut heroes = Vec::with_capacity(5);
        for rec in advice.recommendations.into_iter().take(5) {
            let key = normalize_hero_key(&rec.hero.id);
            let icon = self.meta.request_hero_icon(&key);
            keys.push(key.clone());
            heroes.push(DraftOverlayHero {
                key,
                name: rec.hero.name,
                fit_pct: rec.fit_pct,
                reason: rec.reason,
                is_favorite: rec.is_favorite,
                icon,
            });
        }
        self.latest_draft_overlay_keys = keys;

        let enemy_summary = if enemies_5v5.is_empty() {
            String::new()
        } else {
            enemies_5v5
                .iter()
                .take(4)
                .map(|e| format_hero_name(e))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let theme = crate::ui::visuals::active_app_theme();
        self.overlay.update_draft(DraftOverlayData {
            visible: true,
            role: self.role,
            enemies_count: enemies_5v5.len(),
            ours_win_pct: advice.ours_win_pct,
            enemy_summary,
            is_meta_fallback: enemies_5v5.is_empty(),
            theme,
            heroes,
        });
    }

    fn sync_post_game_overlay(&self) {
        let Some(ref pg) = self.latest_post_game else {
            self.overlay.update_post_game(PostGameOverlayData::default());
            return;
        };
        let hero_icon = self
            .meta
            .cached_hero_portrait_if_ready(&pg.hero_key)
            .or_else(|| self.meta.request_hero_icon(&pg.hero_key));
        self.overlay.update_post_game(PostGameOverlayData {
            visible: true,
            match_won: pg.match_won,
            hero_name: pg.hero_name.clone(),
            role_label: pg.role.label().to_string(),
            grade: pg.grade.to_string(),
            score_total: pg.score_total,
            duration_label: format_clock(pg.duration_secs),
            kda_label: format!("{} / {} / {}", pg.kills, pg.deaths, pg.assists),
            gpm_xpm_label: if pg.xpm > 0 {
                format!("{} / {}", pg.gpm, pg.xpm)
            } else {
                format!("{} GPM", pg.gpm)
            },
            cs_label: if let Some(cs10) = pg.cs_at_10m {
                format!("{} ({} на 10м)", pg.cs, cs10)
            } else {
                format!("{} / {}", pg.cs, pg.denies)
            },
            hero_icon,
            sub_scores: [
                (pg.sub_scores[0].0.to_string(), pg.sub_scores[0].1),
                (pg.sub_scores[1].0.to_string(), pg.sub_scores[1].1),
                (pg.sub_scores[2].0.to_string(), pg.sub_scores[2].1),
                (pg.sub_scores[3].0.to_string(), pg.sub_scores[3].1),
            ],
            badges: pg.badges.clone(),
            takeaways: pg.takeaways.clone(),
            next_game_focus: pg.next_game_focus.clone(),
        });
    }

    /// Evaluates live game state, fires in-game alerts/pills, and syncs overlays.
    /// Runs from a dedicated background thread so minimized/occluded windows never pause overlays.
    fn step(&mut self) {
        self.overlay.set_theme(crate::ui::visuals::active_app_theme());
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
                        load_voice_prefs().resolved_mode()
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
                HotkeyEvent::DraftToggleFavCard(idx) => {
                    if let Some(key) = self.latest_draft_overlay_keys.get(idx).cloned() {
                        let role = self.role;
                        self.hero_pool_prefs.toggle_favorite(role, &key);
                        self.hero_pool_prefs.save_to_disk();
                        self.pending_toggle_favs.push((role, key));
                    }
                }
                HotkeyEvent::DismissPostGame => {
                    self.latest_post_game = None;
                    self.sync_post_game_overlay();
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
            if matches!(st.phase(), MatchPhase::Drafting | MatchPhase::PreGame)
                && self.latest_post_game.is_some()
            {
                self.latest_post_game = None;
                self.sync_post_game_overlay();
            }
            if st.is_in_match() && st.phase() != MatchPhase::PostGame {
                self.ward_advisor.update_friendly_ward_timers(st);
                self.dispatch_live_alerts(st, live_build.as_ref(), &enemies_5v5);
            }
        }
        if let Some(pg_summary) =
            self.post_game
                .update(current_state.as_ref(), self.role, live_build.as_ref(), dt)
        {
            self.latest_post_game = Some(pg_summary.clone());
            self.sync_post_game_overlay();
            if self.overlay_toasts {
                self.audio
                    .notify(self.audio_mode, CueTone::Info, &pg_summary.voice_line);
            }
        }
        let combat_active = self
            .combat_tracker
            .update(current_state.as_ref(), Instant::now());
        self.overlay
            .set_combat_state(self.combat_fade_enabled, combat_active);

        self.sync_in_game_hud(
            current_state.as_ref(),
            coach_snapshot.as_ref(),
            live_build.as_ref(),
        );
        self.sync_coach_board(
            current_state.as_ref(),
            coach_snapshot.as_ref(),
            live_build.as_ref(),
            &enemies_5v5,
        );
        self.sync_build_window(
            current_state.as_ref(),
            coach_snapshot.as_ref(),
            live_build.as_ref(),
        );
        self.sync_minimap_overlay(current_state.as_ref());
        self.sync_menu_overlay(current_state.as_ref());
        self.sync_draft_overlay(current_state.as_ref(), &allies_5v5, &enemies_5v5);

        self.latest_state = current_state;
        self.latest_snapshot = coach_snapshot;
        self.latest_build = live_build;
    }

    fn apply_action(&mut self, action: CoachAction) {
        match action {
            CoachAction::StartMatchSim(t) => {
                self.roshan.reset();
                self.alert_dispatch.reset();
                self.combat_tracker.reset();
                self.post_game.reset();
                self.latest_post_game = None;
                self.sync_post_game_overlay();
                self.ward_advisor.reset();
                self.vision.reset();
                self.notified_item_afford.clear();
                self.notified_start_gold = false;
                self.simulator.start_match(t);
            }
            CoachAction::StartDraftSim => {
                self.alert_dispatch.reset();
                self.combat_tracker.reset();
                self.post_game.reset();
                self.latest_post_game = None;
                self.sync_post_game_overlay();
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
            CoachAction::ConsumeAegis => {
                self.roshan.mark_aegis_consumed();
            }
            CoachAction::DismissPostGame => {
                self.latest_post_game = None;
                self.sync_post_game_overlay();
            }
            CoachAction::TestPostGameCard => {
                let hero_fb = self
                    .latest_state
                    .as_ref()
                    .map(|s| s.hero.name.as_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or(self.preview_hero_key.as_str());
                self.latest_post_game = Some(build_sample_post_game_summary(self.role, hero_fb));
                self.sync_post_game_overlay();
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
    worker_stop: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        let mut last_seq = shared_gsi.packet_seq.load(Ordering::Relaxed);
        loop {
            if shared_gsi.shutdown.load(Ordering::Relaxed) || worker_stop.load(Ordering::Relaxed) {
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

            shared_gsi.wait_for_packet_or_timeout(Duration::from_millis(60));
        }
    });
}

enum ShellScreen {
    Login(LoginState),
    Main(Box<DotaBusterApp>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthScreenMode {
    Login,
    Register,
}

struct LoginState {
    mode: AuthScreenMode,
    username: String,
    email: String,
    password: String,
    confirm_password: String,
    show_password: bool,
    show_confirm_password: bool,
    error_msg: Option<String>,
    info_msg: Option<String>,
    notice_shown_at: Option<Instant>,
    pending_auth: Option<mpsc::Receiver<Result<AuthSession, String>>>,
    pending_kind: Option<AuthScreenMode>,
    auto_resuming: bool,
    centered_once: bool,
    focus_user_once: bool,
    focus_password_once: bool,
    mode_anim_at: Instant,
}

impl LoginState {
    fn new(ctx: &egui::Context) -> Self {
        let prof_cfg = load_account_profile_cfg();
        set_active_app_theme(prof_cfg.theme);
        apply_visual_style(ctx);
        let saved = load_saved_auth_session();
        let (prefill_user, auto_resuming, pending_auth, pending_kind, focus_user) =
            if let Some(s) = saved {
                let rx = spawn_session_resume(s.session_token, ctx.clone());
                (s.username, true, Some(rx), Some(AuthScreenMode::Login), false)
            } else {
                (String::new(), false, None, None, true)
            };
        Self {
            mode: AuthScreenMode::Login,
            username: prefill_user,
            email: String::new(),
            password: String::new(),
            confirm_password: String::new(),
            show_password: false,
            show_confirm_password: false,
            error_msg: None,
            info_msg: None,
            notice_shown_at: None,
            pending_auth,
            pending_kind,
            auto_resuming,
            centered_once: false,
            focus_user_once: focus_user,
            focus_password_once: false,
            mode_anim_at: Instant::now(),
        }
    }

    fn clear_notices(&mut self) {
        self.error_msg = None;
        self.info_msg = None;
        self.notice_shown_at = None;
    }

    fn set_error(&mut self, msg: impl Into<String>) {
        self.info_msg = None;
        self.error_msg = Some(msg.into());
        self.notice_shown_at = Some(Instant::now());
    }

    fn set_info(&mut self, msg: impl Into<String>) {
        self.error_msg = None;
        self.info_msg = Some(msg.into());
        self.notice_shown_at = Some(Instant::now());
    }

    fn switch_mode(&mut self, mode: AuthScreenMode) {
        self.mode = mode;
        self.password.clear();
        self.confirm_password.clear();
        self.clear_notices();
        self.focus_user_once = true;
        self.focus_password_once = false;
        self.mode_anim_at = Instant::now();
    }

    fn start_login(&mut self, ctx: &egui::Context) {
        if self.pending_auth.is_some() {
            return;
        }
        let user = self.username.trim().to_string();
        if user.is_empty() {
            self.set_error("Введите логин");
            return;
        }
        if self.password.is_empty() {
            self.set_error("Введите пароль");
            return;
        }
        if self.password.len() > 72 {
            self.set_error("Пароль слишком длинный (макс. 72 байта)");
            return;
        }
        self.clear_notices();
        self.pending_kind = Some(AuthScreenMode::Login);
        self.pending_auth = Some(spawn_login_request(
            user,
            self.password.clone(),
            ctx.clone(),
        ));
    }

    fn start_register(&mut self, ctx: &egui::Context) {
        if self.pending_auth.is_some() {
            return;
        }
        if let Err(err) = validate_registration_fields(
            &self.username,
            &self.email,
            &self.password,
            &self.confirm_password,
        ) {
            self.set_error(err);
            return;
        }
        self.clear_notices();
        self.pending_kind = Some(AuthScreenMode::Register);
        self.pending_auth = Some(spawn_register_request(
            self.username.trim().to_string(),
            self.email.trim().to_string(),
            self.password.clone(),
            self.confirm_password.clone(),
            String::new(),
            ctx.clone(),
        ));
    }
}

pub struct DotaBoosterShell {
    shared_gsi: Arc<SharedGsiState>,
    screen: ShellScreen,
}

impl DotaBoosterShell {
    pub fn new(cc: &eframe::CreationContext<'_>, shared_gsi: Arc<SharedGsiState>) -> Self {
        if let Ok(mut guard) = shared_gsi.repaint_ctx.lock() {
            *guard = Some(cc.egui_ctx.clone());
        }
        Self {
            shared_gsi,
            screen: ShellScreen::Login(LoginState::new(&cc.egui_ctx)),
        }
    }
}

fn ensure_fixed_main_window_size(ctx: &egui::Context) {
    let size = Vec2::new(MAIN_WIN_W, MAIN_WIN_H);
    ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(size));
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(size));
}

impl eframe::App for DotaBoosterShell {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let mut logged_in_session: Option<AuthSession> = None;
        let mut logout_token: Option<String> = None;
        let mut logout_requested = false;

        match &mut self.screen {
            ShellScreen::Login(login) => {
                if !login.centered_once {
                    if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                        let x = ((mon.x - LOGIN_WIN_W) * 0.5).max(16.0);
                        let y = ((mon.y - LOGIN_WIN_H) * 0.5).max(16.0);
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
                        login.centered_once = true;
                    }
                }

                if let Some(ref rx) = login.pending_auth {
                    match rx.try_recv() {
                        Ok(Ok(session)) => {
                            let kind = login.pending_kind.take().unwrap_or(AuthScreenMode::Login);
                            login.pending_auth = None;
                            login.auto_resuming = false;
                            match kind {
                                AuthScreenMode::Login => {
                                    save_saved_auth_session(&session);
                                    logged_in_session = Some(session);
                                }
                                AuthScreenMode::Register => {
                                    login.mode = AuthScreenMode::Login;
                                    login.username = session.username;
                                    login.password.clear();
                                    login.confirm_password.clear();
                                    login.set_info("Аккаунт создан. Введите пароль для входа.");
                                    login.focus_password_once = true;
                                }
                            }
                        }
                        Ok(Err(msg)) => {
                            let was_auto = login.auto_resuming;
                            login.auto_resuming = false;
                            login.pending_auth = None;
                            login.pending_kind = None;
                            if was_auto && msg == "SESSION_EXPIRED" {
                                clear_saved_auth_session();
                                login.focus_password_once = true;
                            } else {
                                login.set_error(msg);
                            }
                        }
                        Err(mpsc::TryRecvError::Disconnected) => {
                            login.set_error("Запрос авторизации прерван");
                            login.pending_auth = None;
                            login.pending_kind = None;
                        }
                        Err(mpsc::TryRecvError::Empty) => {
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                    }
                }

                if logged_in_session.is_none() {
                    render_login_window(ctx, login);
                }
            }
            ShellScreen::Main(app) => {
                app.update(ctx, frame);
                if app.wants_logout {
                    logout_requested = true;
                    logout_token = Some(app.auth_session_token.clone());
                }
            }
        }

        if let Some(session) = logged_in_session {
            ensure_fixed_main_window_size(ctx);
            let app = DotaBusterApp::new(ctx, Arc::clone(&self.shared_gsi), session);
            self.screen = ShellScreen::Main(Box::new(app));
            ctx.request_repaint();
        } else if logout_requested {
            clear_saved_auth_session();
            if let Some(tok) = logout_token {
                logout_with_token(tok);
            }
            ensure_fixed_main_window_size(ctx);
            let mut next = LoginState::new(ctx);
            next.centered_once = true;
            self.screen = ShellScreen::Login(next);
            ctx.request_repaint();
        }
    }
}

pub struct DotaBusterApp {
    meta: Arc<MetaService>,
    coach_core: Arc<Mutex<LiveCoachCore>>,
    worker_stop: Arc<AtomicBool>,
    steam_diag: SteamDiagnostics,
    auth_username: String,
    auth_email: String,
    auth_session_token: String,
    referral: ReferralSummary,
    subscription: SubscriptionInfo,
    sub_check_rx: Option<mpsc::Receiver<Result<SubscriptionSyncResult, String>>>,
    last_sub_check: Option<Instant>,
    update_check_rx: Option<mpsc::Receiver<Result<ReleaseUpdateInfo, String>>>,
    available_update: Option<ReleaseUpdateInfo>,
    update_install_rx: Option<mpsc::Receiver<Result<(), String>>>,
    updating_now: bool,
    updating_started_at: Option<Instant>,
    was_window_focused: bool,
    wants_logout: bool,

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
    combat_fade_enabled: bool,
    build_above_inventory: bool,
    neutral_tips_enabled: bool,
    voice_verbosity: VoiceVerbosity,
    voice_narrator: VoiceNarrator,
    voice_rate_pct: i32,
    voice_volume_pct: i32,
    sound_cues_enabled: bool,
    map_wards_enabled: bool,
    map_farm_route_enabled: bool,
    minimap_on_left: bool,
    minimap_large: bool,
    synced_scale_pct: i32,
    synced_opacity_pct: i32,
    synced_hotkey: OverlayHotkey,
    synced_voice_cfg: (i32, i32, VoiceNarrator),
    voice_preview_due: Option<Instant>,
    alert_prefs: AlertPrefs,
    lotus_before_mid: bool,

    selected_pool_hero: Option<&'static crate::coach::heroes::CatalogHero>,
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
    app_theme: AppTheme,
    theme_menu_open: bool,
    invite_copied_until: Option<Instant>,
    account_profile_expanded: bool,
    avatar_frame: Option<AvatarFrame>,
    banner_bg: Option<BannerBackground>,
    nick_badge: Option<NickBadge>,
    nick_badge_textures: HashMap<NickBadge, egui::TextureHandle>,
    avatar_photo_tex: Option<egui::TextureHandle>,
    avatar_picker_rx: Option<mpsc::Receiver<Option<PathBuf>>>,
    ref_gen_rx: Option<mpsc::Receiver<Result<ReferralSummary, String>>>,
    ref_error: Option<String>,
    bug_category_idx: usize,
    bug_cat_menu_open: bool,
    bug_title: String,
    bug_description: String,
    bug_shots: Vec<AttachedBugShot>,
    bug_picker_rx: Option<mpsc::Receiver<Option<PathBuf>>>,
    bug_prep_rx: Option<mpsc::Receiver<Result<PreparedBugScreenshot, String>>>,
    bug_submit_rx: Option<mpsc::Receiver<Result<String, String>>>,
    my_alerts: Vec<SupportTicketItem>,
    my_alerts_rx: Option<mpsc::Receiver<Result<Vec<SupportTicketItem>, String>>>,
    my_alerts_error: Option<String>,
    last_alerts_check: Option<Instant>,
    prev_tab: NavTab,
    tab_entered_at: Instant,
    home_anim_at: Instant,
    meta_anim_at: Instant,
    draft_anim_at: Instant,
    acct_custom_anim_at: Instant,
    my_heroes_anim_at: Instant,
    auto_switched_to_draft: bool,
    auto_switched_to_match: bool,
    sim_active: bool,
    latest_post_game: Option<PostGameSummary>,
    roshan_killed_at_clock: Option<i32>,

    item_textures: HashMap<String, egui::TextureHandle>,
    pending_actions: Vec<CoachAction>,

    feedback_msg: Option<(String, bool)>,
    feedback_shown_at: Option<Instant>,
}

impl Drop for DotaBusterApp {
    fn drop(&mut self) {
        self.worker_stop.store(true, Ordering::Relaxed);
    }
}

impl DotaBusterApp {
    pub fn new(ctx: &egui::Context, shared_gsi: Arc<SharedGsiState>, session: AuthSession) -> Self {
        if let Ok(mut guard) = shared_gsi.repaint_ctx.lock() {
            *guard = Some(ctx.clone());
        }
        let prof_cfg = load_account_profile_cfg();
        let voice_prefs = load_voice_prefs();
        let init_audio_mode = voice_prefs.resolved_mode();
        set_active_app_theme(prof_cfg.theme);
        apply_visual_style(ctx);

        let meta = Arc::new(MetaService::new(ctx.clone()));
        let mut steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
        if refresh_outdated_gsi_cfg_if_needed(&steam_diag, DEFAULT_GSI_PORT, GSI_AUTH_TOKEN) {
            steam_diag = scan_steam_environment(DEFAULT_GSI_PORT);
        }
        let minimap_prefs = steam_diag.minimap_prefs.clone();

        let mut core = LiveCoachCore::new(Arc::clone(&shared_gsi), Arc::clone(&meta));
        if minimap_prefs.detected_from_cfg {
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
        }
        let coach_core = Arc::new(Mutex::new(core));
        if let Ok(core) = coach_core.lock() {
            core.audio.update_voice_config(
                voice_prefs.rate_pct,
                voice_prefs.volume_pct,
                voice_prefs.narrator,
            );
        }
        let worker_stop = Arc::new(AtomicBool::new(false));
        spawn_coach_worker(
            Arc::clone(&coach_core),
            Arc::clone(&shared_gsi),
            Arc::clone(&worker_stop),
            ctx.clone(),
        );

        Self {
            meta,
            coach_core,
            worker_stop,
            steam_diag,
            auth_username: session.username.clone(),
            auth_email: session.email,
            auth_session_token: session.session_token,
            referral: session.referral,
            subscription: session.subscription,
            sub_check_rx: None,
            last_sub_check: Some(Instant::now()),
            update_check_rx: Some(spawn_release_check(ctx.clone())),
            available_update: None,
            update_install_rx: None,
            updating_now: false,
            updating_started_at: None,
            was_window_focused: true,
            wants_logout: false,
            tab: NavTab::Home,
            role: Role::Carry,
            audio_mode: init_audio_mode,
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
            combat_fade_enabled: true,
            build_above_inventory: true,
            neutral_tips_enabled: true,
            voice_verbosity: VoiceVerbosity::Normal,
            voice_narrator: voice_prefs.narrator,
            voice_rate_pct: voice_prefs.rate_pct,
            voice_volume_pct: voice_prefs.volume_pct,
            voice_preview_due: None,
            sound_cues_enabled: true,
            map_wards_enabled: true,
            map_farm_route_enabled: true,
            minimap_on_left: minimap_prefs.minimap_on_left,
            minimap_large: minimap_prefs.minimap_large,
            synced_scale_pct: 100,
            synced_opacity_pct: 100,
            synced_hotkey: OverlayHotkey::AltX,
            synced_voice_cfg: (
                voice_prefs.rate_pct,
                voice_prefs.volume_pct,
                voice_prefs.narrator,
            ),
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
            app_theme: prof_cfg.theme,
            theme_menu_open: false,
            invite_copied_until: None,
            account_profile_expanded: true,
            avatar_frame: prof_cfg.frame,
            banner_bg: prof_cfg.banner,
            nick_badge: prof_cfg.badge,
            nick_badge_textures: HashMap::new(),
            avatar_photo_tex: load_saved_avatar_texture(ctx),
            avatar_picker_rx: None,
            ref_gen_rx: None,
            ref_error: None,
            bug_category_idx: 0,
            bug_cat_menu_open: false,
            bug_title: String::new(),
            bug_description: String::new(),
            bug_shots: Vec::new(),
            bug_picker_rx: None,
            bug_prep_rx: None,
            bug_submit_rx: None,
            my_alerts: Vec::new(),
            my_alerts_rx: None,
            my_alerts_error: None,
            last_alerts_check: None,
            prev_tab: NavTab::Home,
            tab_entered_at: Instant::now(),
            home_anim_at: Instant::now(),
            meta_anim_at: Instant::now(),
            draft_anim_at: Instant::now(),
            acct_custom_anim_at: Instant::now(),
            my_heroes_anim_at: Instant::now(),
            auto_switched_to_draft: false,
            auto_switched_to_match: false,
            sim_active: false,
            latest_post_game: None,
            roshan_killed_at_clock: None,
            item_textures: HashMap::new(),
            pending_actions: Vec::new(),
            feedback_msg: None,
            feedback_shown_at: None,
        }
    }

    fn set_feedback(&mut self, msg: impl Into<String>, is_error: bool) {
        self.feedback_msg = Some((msg.into(), is_error));
        self.feedback_shown_at = Some(Instant::now());
    }

    fn clear_feedback(&mut self) {
        self.feedback_msg = None;
        self.feedback_shown_at = None;
    }

    fn select_role(&mut self, new_role: Role) {
        if self.role == new_role {
            return;
        }
        let prev = self.role;
        self.role = new_role;
        self.selected_pool_hero = None;
        self.home_anim_at = Instant::now();
        self.draft_anim_at = Instant::now();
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
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(Vec2::new(MAIN_WIN_W, MAIN_WIN_H)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(MAIN_WIN_W, MAIN_WIN_H)));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(MAIN_WIN_W, MAIN_WIN_H)));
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
            overlay_favs,
        ) = if let Ok(mut core) = self.coach_core.lock() {
            self.board_visible = core.board_visible;
            self.overlay_hud = core.overlay_hud;
            self.audio_mode = core.audio_mode;
            self.sim_active = core.simulator.active;
            self.latest_post_game = core.latest_post_game.clone();
            self.roshan_killed_at_clock = core.roshan.killed_at_clock;
            self.vision_detected_allies = core.vision.detected_allies();
            self.vision_detected_enemies = core.vision.detected_enemies();
            let mr = core.pending_ui_role.take();
            let oa = core.pending_open_app;
            core.pending_open_app = false;
            let favs = std::mem::take(&mut core.pending_toggle_favs);
            (
                core.latest_state.clone(),
                core.latest_snapshot.clone(),
                core.latest_build.clone(),
                core.board_visible,
                core.overlay_hud,
                core.audio_mode,
                mr,
                oa,
                favs,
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
                Vec::new(),
            )
        };

        if let Some(r) = menu_role {
            self.select_role(r);
        }
        if !overlay_favs.is_empty() {
            for (r, k) in overlay_favs {
                self.hero_pool_prefs.toggle_favorite(r, &k);
            }
            self.hero_pool_prefs.save_to_disk();
        }
        if open_app {
            self.tab = NavTab::Draft;
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }

        if let Some(ref rx) = self.sub_check_rx {
            match rx.try_recv() {
                Ok(Ok(sync_res)) => {
                    self.subscription = sync_res.subscription;
                    if self.ref_gen_rx.is_none()
                        && (!sync_res.referral.code.is_empty() || !sync_res.referral.link.is_empty())
                    {
                        self.referral = sync_res.referral;
                    }
                    self.sub_check_rx = None;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.sub_check_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(ref rx) = self.update_check_rx {
            match rx.try_recv() {
                Ok(Ok(info)) => {
                    if info.is_newer {
                        self.available_update = Some(info);
                    }
                    self.update_check_rx = None;
                }
                Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(ref rx) = self.update_install_rx {
            match rx.try_recv() {
                Ok(Ok(())) => {
                    self.update_install_rx = None;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Ok(Err(err)) => {
                    self.updating_now = false;
                    self.updating_started_at = None;
                    self.update_install_rx = None;
                    self.set_feedback(err, true);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.updating_now = false;
                    self.updating_started_at = None;
                    self.update_install_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let focused = ctx.input(|i| i.focused);
        let focus_regained = focused && !self.was_window_focused;
        self.was_window_focused = focused;
        let sub_stale = self
            .last_sub_check
            .map(|t| t.elapsed() >= Duration::from_secs(3))
            .unwrap_or(true);
        let home_sub_stale = self
            .last_sub_check
            .map(|t| t.elapsed() >= Duration::from_secs(8))
            .unwrap_or(true);
        if self.sub_check_rx.is_none()
            && !self.auth_username.trim().is_empty()
            && (focus_regained
                || (self.tab == NavTab::Account && sub_stale)
                || (self.tab == NavTab::Home && home_sub_stale))
        {
            self.last_sub_check = Some(Instant::now());
            self.sub_check_rx =
                Some(spawn_subscription_check(self.auth_username.clone(), ctx.clone()));
        }

        if let Some(ref rx) = self.avatar_picker_rx {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    if let Ok(tex) = load_and_persist_avatar_photo(&path, ctx) {
                        self.avatar_photo_tex = Some(tex);
                    }
                    self.avatar_picker_rx = None;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.avatar_picker_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(ref rx) = self.ref_gen_rx {
            match rx.try_recv() {
                Ok(Ok(summary)) => {
                    self.ref_error = None;
                    let resolved = summary.resolved_link();
                    if !resolved.is_empty() {
                        ctx.copy_text(resolved);
                        self.invite_copied_until =
                            Some(Instant::now() + Duration::from_millis(1600));
                    }
                    self.referral = summary;
                    self.ref_gen_rx = None;
                }
                Ok(Err(err)) => {
                    self.ref_error = Some(err.clone());
                    if !self.referral.has_signed_code() {
                        self.set_feedback(err, true);
                    }
                    self.ref_gen_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let err = "Запрос генерации ссылки прерван".to_string();
                    self.ref_error = Some(err.clone());
                    if !self.referral.has_signed_code() {
                        self.set_feedback(err, true);
                    }
                    self.ref_gen_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(ref rx) = self.bug_picker_rx {
            match rx.try_recv() {
                Ok(Some(path)) => {
                    if self.bug_shots.len() < 4 && self.bug_prep_rx.is_none() {
                        self.bug_prep_rx = Some(spawn_prepare_bug_screenshot(path, ctx.clone()));
                    }
                    self.bug_picker_rx = None;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => {
                    self.bug_picker_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(ref rx) = self.bug_prep_rx {
            match rx.try_recv() {
                Ok(Ok(prep)) => {
                    if self.bug_shots.len() < 4 {
                        let cimg = egui::ColorImage::from_rgba_unmultiplied(
                            [prep.thumb_w as usize, prep.thumb_h as usize],
                            &prep.thumb_rgba,
                        );
                        let tex_id = format!(
                            "bug_shot_{}_{}",
                            self.bug_shots.len(),
                            prep.data_url.len()
                        );
                        let thumb_tex =
                            ctx.load_texture(tex_id, cimg, egui::TextureOptions::LINEAR);
                        self.bug_shots.push(AttachedBugShot {
                            name: prep.name,
                            data_url: prep.data_url,
                            thumb_tex,
                        });
                    }
                    self.bug_prep_rx = None;
                }
                Ok(Err(err)) => {
                    self.set_feedback(err, true);
                    self.bug_prep_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.bug_prep_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(ref rx) = self.bug_submit_rx {
            match rx.try_recv() {
                Ok(Ok(_)) => {
                    self.bug_title.clear();
                    self.bug_description.clear();
                    self.bug_shots.clear();
                    self.set_feedback("Обращение отправлено", false);
                    self.bug_submit_rx = None;
                    if !self.auth_session_token.trim().is_empty() && self.my_alerts_rx.is_none() {
                        self.last_alerts_check = Some(Instant::now());
                        self.my_alerts_rx = Some(spawn_fetch_my_alerts(
                            self.auth_session_token.clone(),
                            ctx.clone(),
                        ));
                    }
                }
                Ok(Err(err)) => {
                    self.set_feedback(err, true);
                    self.bug_submit_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.set_feedback("Не удалось отправить заявку", true);
                    self.bug_submit_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(ref rx) = self.my_alerts_rx {
            match rx.try_recv() {
                Ok(Ok(items)) => {
                    self.my_alerts = items;
                    self.my_alerts_error = None;
                    self.my_alerts_rx = None;
                }
                Ok(Err(err)) => {
                    self.my_alerts_error = Some(err);
                    self.my_alerts_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.my_alerts_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let alerts_stale = self
            .last_alerts_check
            .map(|t| t.elapsed() >= Duration::from_secs(6))
            .unwrap_or(true);
        if self.tab == NavTab::BugReport
            && self.my_alerts_rx.is_none()
            && !self.auth_session_token.trim().is_empty()
            && (focus_regained || alerts_stale)
        {
            self.last_alerts_check = Some(Instant::now());
            self.my_alerts_rx = Some(spawn_fetch_my_alerts(
                self.auth_session_token.clone(),
                ctx.clone(),
            ));
        }

        if self.tab == NavTab::BugReport && self.bug_shots.len() < 4 && self.bug_prep_rx.is_none()
        {
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.bug_prep_rx = Some(spawn_prepare_bug_screenshot(path, ctx.clone()));
            } else if ctx.input(|i| {
                (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::V)
            }) {
                if let Some(rx) = spawn_prepare_clipboard_bug_screenshot(ctx.clone()) {
                    self.bug_prep_rx = Some(rx);
                }
            }
        }

        if self.sim_active {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        self.handle_tab_auto_switch(current_state.as_ref());

        if self.tab != self.prev_tab {
            self.prev_tab = self.tab;
            let now = Instant::now();
            self.tab_entered_at = now;
            self.home_anim_at = now;
            self.meta_anim_at = now;
            self.draft_anim_at = now;
            self.acct_custom_anim_at = now;
            if self.tab == NavTab::MyHeroes {
                self.my_heroes_anim_at = now;
            }
        }

        let in_match = current_state
            .as_ref()
            .map(|s| s.is_in_match())
            .unwrap_or(false);

        if self.updating_now {
            self.render_updating_screen(ctx);
        } else if self.mini_mode {
            let panel_frame = egui::Frame::NONE
                .fill(palette::bg())
                .stroke(Stroke::new(1.0_f32, palette::border()))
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
                        .fill(palette::sidebar_bg())
                        .stroke(Stroke::new(1.0_f32, palette::border()))
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ctx, |ui| {
                    self.render_top_bar(ui, ctx, current_state.as_ref());
                });

            egui::SidePanel::left("nav_sidebar")
                .exact_width(248.0)
                .resizable(false)
                .frame(
                    egui::Frame::NONE
                        .fill(palette::sidebar_bg())
                        .stroke(Stroke::new(1.0_f32, palette::border()))
                        .inner_margin(egui::Margin::symmetric(10, 14)),
                )
                .show(ctx, |ui| {
                    self.render_sidebar(ui, current_state.as_ref(), in_match);
                });

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(palette::bg()))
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
                                                    NavTab::BugReport => {
                                                        self.render_bug_report_tab(ui, ctx);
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
            Some(normalize_hero_key(h.key))
        } else if let Some(first_fav) = self.hero_pool_prefs.role_favorites(self.role).first() {
            Some(normalize_hero_key(first_fav))
        } else {
            role_pool_heroes(self.role)
                .first()
                .map(|h| normalize_hero_key(h.id))
        }
        .unwrap_or_else(|| "juggernaut".to_string());

        if let Some(due) = self.voice_preview_due {
            let pointer_down = ctx.input(|i| i.pointer.any_down());
            let now = Instant::now();
            if !pointer_down || now >= due {
                self.voice_preview_due = None;
                self.pending_actions.push(CoachAction::PlayVoiceSample(
                    self.voice_narrator,
                    self.voice_rate_pct,
                    self.voice_volume_pct,
                ));
            } else {
                ctx.request_repaint_after(due.saturating_duration_since(now));
            }
        }

        // Sync UI settings & execute pending actions inside CoachCore (preserving dock clicks)
        let actions = std::mem::take(&mut self.pending_actions);
        if let Ok(mut core) = self.coach_core.lock() {
            core.role = self.role;
            core.overlay_toasts = self.overlay_toasts;
            core.overlay_pos = self.overlay_pos;
            core.hide_build = !self.build_above_inventory;
            core.hide_neutral = !self.neutral_tips_enabled;
            core.combat_fade_enabled = self.combat_fade_enabled;
            core.map_wards_enabled = self.map_wards_enabled;
            core.minimap_on_left = self.minimap_on_left;
            core.minimap_large = self.minimap_large;
            core.alert_prefs = self.alert_prefs.clone();
            core.manual_allies = self.manual_allies.clone();
            core.manual_enemies = self.manual_enemies.clone();
            if core.pending_toggle_favs.is_empty() {
                core.hero_pool_prefs = self.hero_pool_prefs.clone();
            }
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
            let mode_changed = self.audio_mode != prev_audio;
            if cur_vcfg != self.synced_voice_cfg || mode_changed {
                self.synced_voice_cfg = cur_vcfg;
                let prefs = VoicePrefsCfg {
                    narrator: self.voice_narrator,
                    rate_pct: self.voice_rate_pct,
                    volume_pct: self.voice_volume_pct,
                    mode: Some(if self.audio_mode == AudioMode::Muted {
                        AudioMode::Muted
                    } else {
                        self.audio_mode
                    }),
                };
                save_voice_prefs(&prefs);
                core.audio.update_voice_config(
                    self.voice_rate_pct,
                    self.voice_volume_pct,
                    self.voice_narrator,
                );
            }

            if mode_changed {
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

            let has_actions = !actions.is_empty();
            for act in actions {
                core.apply_action(act);
            }
            if has_actions || mode_changed {
                core.step();
            }
        }

        self.render_app_top_toast(ctx);

        if !self.mini_mode {
            let outline = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("window_borderless_outline"),
            ));
            outline.rect_stroke(
                ctx.screen_rect(),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, palette::border()),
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
            let (dot_color, status_text) = match state {
                Some(s) if s.is_simulated => (
                    Some(palette::gold()),
                    if s.phase() == MatchPhase::Drafting {
                        format!("Тест: Драфт · {}", format_seconds_ru(s.draft.time_remaining))
                    } else {
                        format!("Тест · {}", format_clock(s.map.clock_time))
                    },
                ),
                Some(s) if s.phase() == MatchPhase::Drafting => {
                    (Some(palette::crimson()), "Драфт в игре".to_string())
                }
                Some(s) if s.is_in_match() => {
                    let prefix = if s.is_spectating { "Просмотр" } else { "В матче" };
                    (
                        Some(palette::green()),
                        format!("{prefix} · {}", format_clock(s.map.clock_time)),
                    )
                }
                Some(_) => (None, "Выбери роль перед матчем".to_string()),
                None if self.steam_diag.is_cfg_ready() => {
                    (None, "Выбери роль перед матчем".to_string())
                }
                None => (Some(palette::gold()), "Нужно подключение".to_string()),
            };

            ui.label(
                RichText::new("DotaBooster")
                    .font(heading_font(16.0))
                    .color(palette::text()),
            );
            ui.label(
                RichText::new(format!("v{APP_VERSION}"))
                    .size(11.0)
                    .color(palette::subtle()),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if header_window_ctrl_button(ui, "hdr_close", false).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                if header_window_ctrl_button(ui, "hdr_min", true).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                let role_pill_kind = match dot_color {
                    Some(c) => HeaderPillKind::Dot(c),
                    None => HeaderPillKind::None,
                };
                let role_resp =
                    header_capsule_pill(ui, &status_text, role_pill_kind);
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

                let (theme_resp, selected_theme) = render_theme_dropdown_controls(
                    ui,
                    ctx,
                    self.app_theme,
                    &mut self.theme_menu_open,
                    "main_theme",
                );
                if let Some(theme) = selected_theme {
                    self.app_theme = theme;
                    self.theme_menu_open = false;
                    set_active_app_theme(theme);
                    apply_visual_style(ctx);
                    save_account_profile_cfg(AccountProfileCfg {
                        frame: self.avatar_frame,
                        banner: self.banner_bg,
                        badge: self.nick_badge,
                        theme: self.app_theme,
                    });
                }

                buttons_left = theme_resp.rect.left();
                if let Some(ref upd) = self.available_update {
                    let lbl = if self.updating_now {
                        "Загрузка..."
                    } else {
                        "Обновить"
                    };
                    let upd_resp = header_update_pill(ui, lbl, self.updating_now);
                    buttons_left = buttons_left.min(upd_resp.rect.left());
                    if upd_resp.clicked() && !self.updating_now && self.update_install_rx.is_none()
                    {
                        self.updating_now = true;
                        self.updating_started_at = Some(Instant::now());
                        self.update_install_rx = Some(spawn_install_release_update(
                            upd.download_url.clone(),
                            upd.fallback_url.clone(),
                            ctx.clone(),
                        ));
                    }
                }
                if !self.subscription.is_pro() {
                    let sub_resp = header_buy_sub_button(ui, "Купить подписку");
                    buttons_left = buttons_left.min(sub_resp.rect.left());
                    if sub_resp.clicked() {
                        let url = subscriptions_url_for_user(
                            self.app_theme.slug(),
                            &self.auth_username,
                            &self.auth_email,
                        );
                        let _ = open_url_in_browser(&url);
                    }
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

        fn sidebar_nav_pill(
            ui: &mut egui::Ui,
            anim_id: egui::Id,
            active: bool,
            title: &str,
            use_heading: bool,
            badge: Option<(&str, Color32)>,
            draw_icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
        ) -> bool {
            const NAV_BTN_H: f32 = 45.0;
            const NAV_CORNER: CornerRadius = CornerRadius::same(15);
            const NAV_ICON_SIZE: f32 = 20.0;

            let (was_hov, was_prs) = ui
                .ctx()
                .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
            let active_t = smooth_anim_t(ui.ctx(), anim_id.with("act"), active, 16.0);
            let hover_t = smooth_anim_t(ui.ctx(), anim_id.with("hov"), was_hov && !active, 18.0);
            let press_t = smooth_anim_t(ui.ctx(), anim_id.with("prs"), was_prs, 24.0);

            // Paint 100% opaque backgrounds matching sidebar_bg -> hover -> active so nothing bleeds through
            let base_fill = blend_color(palette::sidebar_bg(), palette::hover(), hover_t);
            let fill = blend_color(base_fill, palette::active(), active_t);
            let fill = blend_color(fill, palette::press(), press_t * 0.55);
            let text_col = blend_color(
                blend_color(palette::muted(), palette::text(), hover_t * 0.72),
                palette::text(),
                active_t,
            );

            let row_w = ui.available_width();
            let (rr, resp) =
                ui.allocate_exact_size(Vec2::new(row_w, NAV_BTN_H), egui::Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let down = resp.is_pointer_button_down_on();
            ui.ctx()
                .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), down)));

            let p = ui.painter();
            let shift = 3.5 * active_t;
            if active_t > 0.01 {
                let crescent_col =
                    blend_color(palette::sidebar_bg(), palette::crimson(), active_t);
                p.rect_filled(
                    egui::Rect::from_min_size(
                        rr.min,
                        Vec2::new(30.0_f32.min(rr.width()), rr.height()),
                    ),
                    NAV_CORNER,
                    crescent_col,
                );
            }
            let pill_rect =
                egui::Rect::from_min_max(egui::Pos2::new(rr.left() + shift, rr.top()), rr.max);
            p.rect_filled(pill_rect, NAV_CORNER, fill);

            let inner = pill_rect.shrink2(Vec2::new(14.0, 0.0));
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (_, ir) = ui.allocate_space(Vec2::splat(NAV_ICON_SIZE));
                    draw_icon(ui.painter(), ir.center(), text_col);
                    let mut rich = RichText::new(title).color(text_col);
                    rich = if use_heading {
                        rich.font(heading_font(14.5))
                    } else {
                        rich.size(14.5)
                    };
                    ui.add(egui::Label::new(rich).wrap_mode(egui::TextWrapMode::Extend));
                    if let Some((b_txt, b_col)) = badge {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(b_txt)
                                        .font(heading_font(11.5))
                                        .color(b_col),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        });
                    }
                },
            );
            resp.clicked()
        }

        let nav_items = [
            (NavTab::Home, SidebarIcon::Home, "Главная", None),
            (NavTab::Meta, SidebarIcon::Meta, "Мета и сборки", None),
            (
                NavTab::Draft,
                SidebarIcon::Draft,
                "Драфт",
                is_draft.then_some(("LIVE", palette::crimson())),
            ),
            (
                NavTab::Overlay,
                SidebarIcon::Overlay,
                "Оверлей в игре",
                None,
            ),
            (
                NavTab::Match,
                SidebarIcon::Match,
                "Матч и таймеры",
                (in_match && !is_draft).then_some(("LIVE", palette::green())),
            ),
            (NavTab::MyHeroes, SidebarIcon::MyHeroes, "Мои герои", None),
            (NavTab::Settings, SidebarIcon::Settings, "Настройки", None),
            (NavTab::BugReport, SidebarIcon::Bug, "Нашел баг ?", None),
        ];

        ui.spacing_mut().item_spacing.y = 4.0;
        for (tab_id, icon, title, badge) in nav_items {
            let anim_id = ui.make_persistent_id(("sidebar_nav", title));
            if sidebar_nav_pill(
                ui,
                anim_id,
                self.tab == tab_id,
                title,
                false,
                badge,
                |painter, c, col| draw_sidebar_icon(painter, c, icon, col),
            ) {
                self.tab = tab_id;
                if tab_id != NavTab::BugReport {
                    self.bug_cat_menu_open = false;
                }
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            // Clickable "Аккаунт" footer row + transparent red "Выйти" action opposite it
            let active = self.tab == NavTab::Account;
            let anim_id = ui.make_persistent_id("sidebar_account_btn");
            let out_id = ui.make_persistent_id("sidebar_logout_btn");
            let (was_hov, was_prs) = ui
                .ctx()
                .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
            let (was_out_hov, was_out_prs) = ui
                .ctx()
                .data(|d| d.get_temp::<(bool, bool)>(out_id).unwrap_or((false, false)));

            let active_t = smooth_anim_t(ui.ctx(), anim_id.with("act"), active, 16.0);
            let hover_t = smooth_anim_t(ui.ctx(), anim_id.with("hov"), was_hov && !active, 18.0);
            let press_t = smooth_anim_t(ui.ctx(), anim_id.with("prs"), was_prs, 24.0);
            let out_hov_t = smooth_anim_t(ui.ctx(), out_id.with("hov"), was_out_hov, 18.0);
            let out_prs_t = smooth_anim_t(ui.ctx(), out_id.with("prs"), was_out_prs, 24.0);

            let base_fill = blend_color(palette::sidebar_bg(), palette::hover(), hover_t);
            let fill = blend_color(base_fill, palette::active(), active_t);
            let fill = blend_color(fill, palette::press(), press_t * 0.55);
            let text_col = blend_color(
                blend_color(palette::muted(), palette::text(), hover_t * 0.72),
                palette::text(),
                active_t,
            );

            let row_w = ui.available_width();
            let (rr, _) = ui.allocate_exact_size(Vec2::new(row_w, 45.0), egui::Sense::hover());

            let out_galley = ui.painter().layout_no_wrap(
                "Выйти".to_string(),
                heading_font(12.2),
                palette::red(),
            );
            let out_w = out_galley.size().x + 16.0;
            let (acct_click_rect, logout_hit_rect) = if active {
                let lr = egui::Rect::from_min_max(
                    egui::pos2((rr.right() - out_w - 6.0).max(rr.left() + 90.0), rr.top() + 4.0),
                    egui::pos2(rr.right() - 6.0, rr.bottom() - 4.0),
                );
                let ar = egui::Rect::from_min_max(rr.min, egui::pos2(lr.left(), rr.bottom()));
                (ar, Some(lr))
            } else {
                (rr, None)
            };

            let acct_resp = ui
                .interact(acct_click_rect, anim_id.with("hit"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let out_resp = logout_hit_rect.map(|lr| {
                ui.interact(lr, out_id.with("hit"), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
            });

            ui.ctx().data_mut(|d| {
                d.insert_temp(
                    anim_id,
                    (acct_resp.hovered(), acct_resp.is_pointer_button_down_on()),
                );
                d.insert_temp(
                    out_id,
                    out_resp
                        .as_ref()
                        .map(|r| (r.hovered(), r.is_pointer_button_down_on()))
                        .unwrap_or((false, false)),
                );
            });

            let p = ui.painter();
            let shift = 3.5 * active_t;
            if active_t > 0.01 {
                let crescent_col = blend_color(palette::sidebar_bg(), palette::crimson(), active_t);
                p.rect_filled(
                    egui::Rect::from_min_size(
                        rr.min,
                        Vec2::new(30.0_f32.min(rr.width()), rr.height()),
                    ),
                    CornerRadius::same(15),
                    crescent_col,
                );
            }
            let pill_rect =
                egui::Rect::from_min_max(egui::Pos2::new(rr.left() + shift, rr.top()), rr.max);
            p.rect_filled(pill_rect, CornerRadius::same(15), fill);

            let inner = pill_rect.shrink2(Vec2::new(14.0, 0.0));
            let ic_center = egui::pos2(inner.left() + 10.0, rr.center().y);
            draw_account_icon(p, ic_center, text_col);
            let acct_galley = p.layout_no_wrap(
                "Аккаунт".to_string(),
                heading_font(14.5),
                text_col,
            );
            p.galley(
                egui::pos2(
                    inner.left() + 30.0,
                    rr.center().y - acct_galley.size().y * 0.5,
                ),
                acct_galley,
                text_col,
            );

            if active {
                let out_col = blend_color(
                    blend_color(palette::red(), Color32::from_rgb(255, 128, 140), out_hov_t),
                    palette::accent_press(),
                    out_prs_t,
                );
                let out_pos = egui::pos2(
                    inner.right() - out_galley.size().x,
                    rr.center().y - out_galley.size().y * 0.5,
                );
                p.galley(out_pos, out_galley, out_col);
            }

            if out_resp.map(|r| r.clicked()).unwrap_or(false) {
                self.wants_logout = true;
            } else if acct_resp.clicked() {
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
        let cfg_ready = self.steam_diag.is_cfg_ready();
        let panel_bottom = ui.ctx().screen_rect().bottom() - 26.0;
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();
        let pool_elapsed = self.home_anim_at.elapsed().as_secs_f32();

        if let Some(pg) = self.latest_post_game.clone() {
            let grade_col = match pg.grade {
                "S" => palette::gold(),
                "A" => palette::green(),
                "B" => palette::blue(),
                _ => palette::crimson(),
            };
            hero_card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Разбор {} · Оценка {}", pg.hero_name, pg.grade))
                            .font(heading_font(17.5))
                            .color(palette::text()),
                    );
                    status_chip(
                        ui,
                        &format!("{} GPM · {}/{}/{}", pg.gpm, pg.kills, pg.deaths, pg.assists),
                        grade_col,
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, "Скрыть", false).clicked() {
                            self.pending_actions.push(CoachAction::DismissPostGame);
                        }
                        if accent_button(ui, "Открыть полный разбор →", true).clicked() {
                            self.tab = NavTab::Match;
                        }
                    });
                });
                ui.add_space(4.0);
                wrapped_text(ui, &pg.takeaways[0], 12.0, palette::muted());
            });
            ui.add_space(6.0);
        }

        ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            // LEFT COLUMN FIRST: Banner + 15 Role Heroes (3 rows × 5) stretched cleanly to panel_bottom
            let left_bottom = {
                let ui = left_ui;
                ui.spacing_mut().item_spacing.y = 6.0;
                let banner_in_match =
                    state.zip(snap).filter(|(st, _)| st.is_in_match()).is_some();
                let is_pro = self.subscription.is_pro();
                let banner_fill = if banner_in_match || !is_pro {
                    palette::card_hero()
                } else {
                    palette::card()
                };
                let banner_stroke = if banner_in_match || !is_pro {
                    palette::border_crimson()
                } else {
                    palette::border()
                };
                stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
                    let banner_resp = egui::Frame::NONE
                        .fill(banner_fill)
                        .stroke(Stroke::new(1.0_f32, banner_stroke))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                        let avail_w = ui.available_width();
                        ui.set_width(avail_w);
                        let banner_h = 106.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(avail_w, banner_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(avail_w);
                                ui.set_height(banner_h);

                                if let Some((st, s)) =
                                    state.zip(snap).filter(|(st, _)| st.is_in_match())
                                {
                                    ui.label(
                                        RichText::new(&s.tip.headline)
                                            .font(heading_font(20.0))
                                            .color(palette::text()),
                                    );
                                    ui.add_space(4.0);
                                    wrapped_text(ui, &s.tip.detail, 12.0, palette::muted());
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
                                            self.pending_actions.push(
                                                CoachAction::ShowCustomToast(OverlayToast {
                                                    category_tag: s.tip.category.badge().to_string(),
                                                    title: s.tip.headline.clone(),
                                                    detail: s.tip.detail.clone(),
                                                    severity: s.tip.severity,
                                                    duration: Duration::from_secs(6),
                                                    icon: None,
                                                    sound: None,
                                                }),
                                            );
                                        }
                                    });
                                } else if is_pro {
                                    ui.add_space(14.0);
                                    ui.label(
                                        RichText::new("Подписка Pro активна")
                                            .font(heading_font(20.0))
                                            .color(palette::text()),
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let status_line = if self.subscription.days_left > 0 {
                                            format!(
                                                "Все модули оверлея и аналитики включены · осталось {} дн.",
                                                self.subscription.days_left
                                            )
                                        } else {
                                            "Все модули оверлея и аналитики включены".to_string()
                                        };
                                        ui.label(
                                            RichText::new(status_line)
                                                .size(13.0)
                                                .color(palette::muted()),
                                        );
                                        if !cfg_ready {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if pill_button(ui, "Подключить к игре", false)
                                                        .clicked()
                                                    {
                                                        match install_gsi_config(
                                                            &self.steam_diag,
                                                            DEFAULT_GSI_PORT,
                                                            GSI_AUTH_TOKEN,
                                                        ) {
                                                            Ok(path) => {
                                                                self.steam_diag =
                                                                    scan_steam_environment(
                                                                        DEFAULT_GSI_PORT,
                                                                    );
                                                                let mp = self
                                                                    .steam_diag
                                                                    .minimap_prefs
                                                                    .clone();
                                                                if mp.detected_from_cfg {
                                                                    self.minimap_on_left =
                                                                        mp.minimap_on_left;
                                                                    self.minimap_large =
                                                                        mp.minimap_large;
                                                                    if let Ok(mut core) =
                                                                        self.coach_core.lock()
                                                                    {
                                                                        core.vision
                                                                            .set_minimap_options(
                                                                                mp.minimap_hero_size,
                                                                                mp.minimap_simple_colors,
                                                                            );
                                                                    }
                                                                }
                                                                self.set_feedback(
                                                                    format!(
                                                                        "Конфиг записан: {}",
                                                                        path.display()
                                                                    ),
                                                                    false,
                                                                );
                                                            }
                                                            Err(e) => self.set_feedback(e, true),
                                                        }
                                                    }
                                                },
                                            );
                                        }
                                    });
                                } else {
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Покупай подписку и выигрывай!")
                                            .font(heading_font(20.0))
                                            .color(palette::text()),
                                    );
                                    ui.add_space(18.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(avail_w, 32.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            ui.label(
                                                RichText::new("от 199 ₽")
                                                    .font(heading_font(19.0))
                                                    .color(palette::text()),
                                            );
                                            ui.label(
                                                RichText::new("/ мес")
                                                    .size(12.5)
                                                    .color(palette::muted()),
                                            );
                                            ui.add_space(8.0);
                                            if accent_button(ui, "Оформить Pro →", true).clicked() {
                                                let url = subscriptions_url_for_user(
                                                    self.app_theme.slug(),
                                                    &self.auth_username,
                                                    &self.auth_email,
                                                );
                                                let _ = open_url_in_browser(&url);
                                            }
                                            if !cfg_ready {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if pill_button(
                                                            ui,
                                                            "Подключить к игре",
                                                            false,
                                                        )
                                                        .clicked()
                                                        {
                                                            match install_gsi_config(
                                                                &self.steam_diag,
                                                                DEFAULT_GSI_PORT,
                                                                GSI_AUTH_TOKEN,
                                                            ) {
                                                                Ok(path) => {
                                                                    self.steam_diag =
                                                                        scan_steam_environment(
                                                                            DEFAULT_GSI_PORT,
                                                                        );
                                                                    let mp = self
                                                                        .steam_diag
                                                                        .minimap_prefs
                                                                        .clone();
                                                                    if mp.detected_from_cfg {
                                                                        self.minimap_on_left =
                                                                            mp.minimap_on_left;
                                                                        self.minimap_large =
                                                                            mp.minimap_large;
                                                                        if let Ok(mut core) =
                                                                            self.coach_core.lock()
                                                                        {
                                                                            core.vision
                                                                                .set_minimap_options(
                                                                                    mp.minimap_hero_size,
                                                                                    mp.minimap_simple_colors,
                                                                                );
                                                                        }
                                                                    }
                                                                    self.set_feedback(
                                                                        format!(
                                                                            "Конфиг записан: {}",
                                                                            path.display()
                                                                        ),
                                                                        false,
                                                                    );
                                                                }
                                                                Err(e) => {
                                                                    self.set_feedback(e, true)
                                                                }
                                                            }
                                                        }
                                                    },
                                                );
                                            }
                                        },
                                    );
                                }
                            },
                        );
                    })
                    .response;
                    if !banner_in_match && !is_pro {
                        draw_top_accent_line(ui.painter(), banner_resp.rect, palette::crimson());
                    }
                });

                let pool_min_inner = (panel_bottom - ui.cursor().top() - 28.0).max(500.0);
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                    card_frame()
                        .show(ui, |ui| {
                            let avail_w = ui.available_width();
                            ui.set_width(avail_w);
                            let role_favs = self.hero_pool_prefs.role_favorites(self.role);
                            let has_role_favs = !role_favs.is_empty();
                            let mut home_cards: Vec<(&'static crate::coach::heroes::CatalogHero, Option<usize>)> =
                                Vec::with_capacity(15);
                            for (idx, fav_key) in role_favs.iter().enumerate() {
                                if home_cards.len() >= 15 {
                                    break;
                                }
                                if let Some(ch) = ALL_HEROES.iter().find(|h| h.key == fav_key.as_str()) {
                                    home_cards.push((ch, Some(idx + 1)));
                                }
                            }
                            for prof in role_pool_heroes(self.role) {
                                if home_cards.len() >= 15 {
                                    break;
                                }
                                let k = normalize_hero_key(prof.id);
                                if self.hero_pool_prefs.is_ignored(&k)
                                    || home_cards.iter().any(|(ch, _)| ch.key == k)
                                {
                                    continue;
                                }
                                if let Some(ch) = ALL_HEROES.iter().find(|h| h.key == k) {
                                    home_cards.push((ch, None));
                                }
                            }
                            if home_cards.len() < 15 {
                                for ch in ALL_HEROES.iter() {
                                    if home_cards.len() >= 15 {
                                        break;
                                    }
                                    if ch.roles.contains(&self.role)
                                        && !self.hero_pool_prefs.is_ignored(ch.key)
                                        && !home_cards.iter().any(|(x, _)| x.key == ch.key)
                                    {
                                        home_cards.push((ch, None));
                                    }
                                }
                            }

                            let rows: Vec<&[(&'static crate::coach::heroes::CatalogHero, Option<usize>)]> =
                                home_cards.chunks(5).collect();
                            let row_count = rows.len().max(1);
                            let grid_h =
                                HERO_POOL_TILE_H * (row_count as f32) + 8.0 * ((row_count - 1) as f32);
                            let inner_h = pool_min_inner.max(34.0 + grid_h);
                            ui.allocate_ui_with_layout(
                                Vec2::new(avail_w, inner_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(avail_w);
                                    ui.set_height(inner_h);
                                    ui.horizontal(|ui| {
                                        let hdr_txt = if has_role_favs {
                                            format!("ТВОИ ГЕРОИ НА {}", self.role.label().to_uppercase())
                                        } else {
                                            format!("ГЕРОИ НА {}", self.role.label().to_uppercase())
                                        };
                                        ui.label(
                                            RichText::new(hdr_txt)
                                                .size(11.0)
                                                .color(palette::muted()),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if pill_button(ui, "Вся мета →", false).clicked() {
                                                    self.tab = NavTab::Meta;
                                                }
                                                if has_role_favs && pill_button(ui, "Мои герои", false).clicked() {
                                                    self.my_heroes_role = self.role;
                                                    self.tab = NavTab::MyHeroes;
                                                }
                                            },
                                        );
                                    });
                                    let extra_y = ((inner_h - (34.0 + grid_h)).max(0.0) * 0.45).round();
                                    ui.add_space(6.0 + extra_y);

                                    for (row_idx, chunk) in rows.iter().enumerate() {
                                        stagger_reveal(ui, pool_elapsed, row_idx, 0.025, |ui| {
                                            ui.columns(5, |hcols| {
                                                for (idx, (hero, fav_rank)) in chunk.iter().enumerate() {
                                                    let flat_idx = row_idx * 5 + idx;
                                                    let is_sel = self
                                                        .selected_pool_hero
                                                        .map(|h| h.key == hero.key)
                                                        .unwrap_or(flat_idx == 0);
                                                    let hmodel = hero_model_tex(
                                                        &hcols[idx],
                                                        &self.meta,
                                                        &mut self.item_textures,
                                                        hero.key,
                                                    );
                                                    let hportrait = if hmodel.is_none() {
                                                        hero_icon_tex(
                                                            &hcols[idx],
                                                            &self.meta,
                                                            &mut self.item_textures,
                                                            hero.key,
                                                        )
                                                    } else {
                                                        None
                                                    };
                                                    if draw_hero_card_tile(
                                                        &mut hcols[idx],
                                                        hero.key,
                                                        hero.name,
                                                        hero.short_code,
                                                        hero.attr,
                                                        *fav_rank,
                                                        hmodel,
                                                        hportrait,
                                                        is_sel,
                                                    )
                                                    .clicked()
                                                    {
                                                        self.selected_pool_hero = Some(*hero);
                                                    }
                                                }
                                            });
                                        });
                                        if row_idx + 1 < rows.len() {
                                            ui.add_space(8.0);
                                        }
                                    }
                                },
                            );
                        })
                        .response
                        .rect
                        .bottom()
                })
            };

            // RIGHT COLUMN: Role Switch + Top 20 Meta stretched to exact left_bottom
            {
                let ui = right_ui;
                ui.spacing_mut().item_spacing.y = 6.0;
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                                        .color(palette::muted()),
                                );
                                ui.add_space(5.0);

                                ui.columns(5, |rcols| {
                                    for (idx, r) in Role::ALL.iter().enumerate() {
                                        let ui = &mut rcols[idx];
                                        let selected = self.role == *r;
                                        let anim_id = ui.make_persistent_id(("home_role_tile", *r as u8));
                                        let (was_hov, was_prs) = ui.ctx().data(|d| {
                                            d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false))
                                        });
                                        let (fill, border, txt_col, fg) = capsule_palette_anim(
                                            ui.ctx(),
                                            anim_id,
                                            selected,
                                            was_hov,
                                            was_prs,
                                        );

                                        let resp = egui::Frame::NONE
                                            .fill(fill)
                                            .stroke(Stroke::new(1.0_f32, border))
                                            .corner_radius(CornerRadius::same(10))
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
                                                        fill,
                                                    );
                                                    ui.add_space(2.0);
                                                    ui.label(
                                                        RichText::new(r.label())
                                                            .size(11.0)
                                                            .color(txt_col),
                                                    );
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(
                                                anim_id,
                                                (resp.hovered(), resp.is_pointer_button_down_on()),
                                            )
                                        });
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
                                            .color(palette::text()),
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
                });

                let meta_min_inner = (left_bottom - ui.cursor().top() - 28.0).max(200.0);
                stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
                    card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    ui.set_min_height(meta_min_inner);
                    let card_top = ui.cursor().top();
                    let meta_status = self
                        .meta
                        .db
                        .lock()
                        .map(|db| db.status.clone())
                        .unwrap_or(SyncStatus::Loading);
                    let meta_loading = matches!(meta_status, SyncStatus::Loading);
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, 22.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new("ТОП МЕТЫ")
                                    .size(11.0)
                                    .color(palette::muted()),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let ref_id = ui.make_persistent_id("home_top_meta_refresh");
                                let (was_hov, was_prs) = ui.ctx().data(|d| {
                                    d.get_temp::<(bool, bool)>(ref_id).unwrap_or((false, false))
                                });
                                let hov_t = smooth_anim_t(ui.ctx(), ref_id.with("h"), was_hov, 18.0);
                                let prs_t = smooth_anim_t(ui.ctx(), ref_id.with("p"), was_prs, 24.0);
                                let ref_col = if meta_loading {
                                    palette::crimson()
                                } else {
                                    blend_color(
                                        blend_color(palette::muted(), Color32::WHITE, hov_t),
                                        palette::crimson(),
                                        prs_t,
                                    )
                                };
                                let btn_txt = if meta_loading {
                                    "Обновление..."
                                } else {
                                    "Обновить"
                                };
                                let ref_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(btn_txt)
                                                .font(heading_font(11.6))
                                                .color(ref_col),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        ref_id,
                                        (ref_resp.hovered(), ref_resp.is_pointer_button_down_on()),
                                    )
                                });
                                if ref_resp.clicked() && !meta_loading {
                                    self.meta.refresh_now();
                                }
                            });
                        },
                    );
                    ui.add_space(6.0);

                    let top_heroes: Vec<(u32, String, String, f32)> = self
                        .meta
                        .db
                        .lock()
                        .map(|db| {
                            let primary: Vec<_> = db
                                .heroes
                                .iter()
                                .filter(|h| h.high_picks >= 300)
                                .take(20)
                                .map(|h| (h.id, h.key.clone(), h.name.clone(), h.high_wr))
                                .collect();
                            if !primary.is_empty() {
                                primary
                            } else {
                                db.heroes
                                    .iter()
                                    .filter(|h| h.high_picks > 0)
                                    .take(20)
                                    .map(|h| (h.id, h.key.clone(), h.name.clone(), h.high_wr))
                                    .collect()
                            }
                        })
                        .unwrap_or_default();

                    if top_heroes.is_empty() {
                        match &meta_status {
                            SyncStatus::Error(_) => {
                                ui.label(
                                    RichText::new("OpenDota временно не отвечает — нажмите «Обновить»")
                                        .size(12.0)
                                        .color(palette::red()),
                                );
                            }
                            _ => {
                                ui.label(
                                    RichText::new("Загружаем статистику героев...")
                                        .size(12.0)
                                        .color(palette::muted()),
                                );
                            }
                        }
                    } else {
                        let used_hdr = (ui.cursor().top() - card_top).max(26.0);
                        let list_h = (meta_min_inner - used_hdr).max(360.0);
                        let n_top = top_heroes.len();
                        let gap = 2.0_f32;
                        let row_h = ((list_h - (n_top.saturating_sub(1) as f32) * gap)
                            / (n_top.max(1) as f32))
                        .clamp(17.5, 28.0);
                        let icon_h = (row_h - 4.0).clamp(15.0, 20.0);
                        let icon_w = (icon_h * 1.73).round();

                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (idx, (hid, hkey, name, wr)) in top_heroes.into_iter().enumerate() {
                            ui.allocate_ui_with_layout(
                                Vec2::new(avail_w, row_h),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(28.0, row_h),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(28.0);
                                            ui.label(
                                                RichText::new(format!("#{}", idx + 1))
                                                    .size(11.0)
                                                    .color(palette::gold()),
                                            );
                                        },
                                    );
                                    hero_icon_widget(
                                        ui,
                                        &self.meta,
                                        &mut self.item_textures,
                                        &hkey,
                                        Vec2::new(icon_w, icon_h),
                                    );
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&name)
                                                    .size(12.2)
                                                    .color(palette::text()),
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
                                                    .font(heading_font(11.8))
                                                    .color(palette::green()),
                                            );
                                        },
                                    );
                                },
                            );
                            if idx + 1 < n_top {
                                ui.add_space(gap);
                            }
                        }
                    }
                    });
                });
            }
        });
    }

    fn render_meta_tab(&mut self, ui: &mut egui::Ui) {
        self.meta.ensure_hero_details(self.selected_meta_hero_id);
        ui.spacing_mut().item_spacing.y = 6.0;
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();
        let meta_elapsed = self.meta_anim_at.elapsed().as_secs_f32();

        stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("МЕТА И СБОРКИ")
                            .font(heading_font(13.5))
                            .color(palette::text()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Ok(SyncStatus::Error(err)) = self.meta.db.lock().map(|d| d.status.clone())
                        {
                            ui.label(RichText::new(err).size(11.5).color(palette::red()));
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for rf in MetaRoleFilter::ALL {
                        if pill_button(ui, rf.label(), self.meta_role_filter == rf).clicked() {
                            if self.meta_role_filter != rf {
                                self.meta_role_filter = rf;
                                self.meta_anim_at = Instant::now();
                            }
                        }
                    }
                    stylish_search_box(ui, &mut self.meta_search, "Поиск героя...", 210.0);
                });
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

        let panel_bottom = ui.ctx().screen_rect().bottom() - 26.0;
        ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            // RIGHT FIRST: Selected Hero Build Breakdown stretched down to panel_bottom
            right_ui.spacing_mut().item_spacing.y = 5.0;
            let right_col_w = right_ui.available_width();
            let right_inner_w = (right_col_w - 28.0).max(200.0);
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
                        resolve(&plan.situational_items),
                    );
                    Some((hero, stages))
                });

                if let Some((hero, (start, early, mid, late, situational))) = detail {
                    stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                        hero_card_frame().show(ui, |ui| {
                            ui.set_width(right_inner_w);
                            ui.set_max_width(right_inner_w);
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
                                        .color(palette::text()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!("WR {:.1}%", hero.high_wr))
                                                .font(heading_font(12.8))
                                                .color(palette::green()),
                                        );
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for r in Role::ALL {
                                    if unified_capsule_button_compact(
                                        ui,
                                        ui.make_persistent_id(("meta_build_role", r as u8)),
                                        r.label(),
                                        self.meta_build_role == r,
                                        13.5,
                                        |painter, c, fg, bg| {
                                            draw_role_icon(painter, c, r, fg, bg);
                                        },
                                    )
                                    .clicked()
                                    {
                                        self.meta_build_role = r;
                                    }
                                }
                            });
                        });
                    });

                    let build_min_inner = (panel_bottom - ui.cursor().top() - 28.0).max(200.0);
                    stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
                        card_frame()
                            .show(ui, |ui| {
                                ui.set_width(right_inner_w);
                                ui.set_max_width(right_inner_w);
                                ui.set_min_height(build_min_inner);
                                ui.label(
                                    RichText::new("АКТУАЛЬНАЯ СБОРКА ПО СТАДИЯМ")
                                        .size(11.0)
                                        .color(palette::muted()),
                                );
                                ui.add_space(8.0);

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
                                    !situational.is_empty(),
                                );
                                render_build_stage_with_icons(
                                    ui,
                                    &self.meta,
                                    &mut self.item_textures,
                                    "Ситуативные предметы",
                                    &situational,
                                    false,
                                );
                            })
                            .response
                            .rect
                            .bottom()
                    })
                } else {
                    let build_min_inner = (panel_bottom - ui.cursor().top() - 28.0).max(200.0);
                    stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                        card_frame()
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height(build_min_inner);
                                ui.label(
                                    RichText::new(
                                        "Выберите героя слева, чтобы увидеть актуальную сборку.",
                                    )
                                    .size(12.5)
                                    .color(palette::muted()),
                                );
                            })
                            .response
                            .rect
                            .bottom()
                    })
                }
            };

            // LEFT: Scrollable Meta Hero List aligned to exact bottom edge of Right column
            {
                let ui = left_ui;
                let target_outer_h = (right_bottom - ui.cursor().top()).max(220.0);
                let inner_h = (target_outer_h - 28.0).max(192.0);
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                                            .color(palette::muted()),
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
                                                stagger_reveal(ui, meta_elapsed, idx, 0.011, |ui| {
                                                    let row_id = ui.make_persistent_id(("meta_hero_row", *hid));
                                                    let (was_hov, was_prs) = ui.ctx().data(|d| {
                                                        d.get_temp::<(bool, bool)>(row_id).unwrap_or((false, false))
                                                    });
                                                    let (row_fill, row_border, _, _) = capsule_palette_anim(
                                                        ui.ctx(),
                                                        row_id,
                                                        selected,
                                                        was_hov,
                                                        was_prs,
                                                    );
                                                    let resp = egui::Frame::NONE
                                                        .fill(row_fill)
                                                        .stroke(Stroke::new(1.0_f32, row_border))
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
                                                                .color(palette::gold()),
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
                                                                        .color(palette::text()),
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
                                                                    .color(palette::subtle()),
                                                                );
                                                            });
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    let wr_col = if *wr >= 52.0 {
                                                                        palette::green()
                                                                    } else if *wr >= 49.0 {
                                                                        palette::text()
                                                                    } else {
                                                                        palette::crimson()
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
                                                                        .color(palette::muted()),
                                                                    );
                                                                },
                                                            );
                                                        },
                                                    );
                                                })
                                                .response
                                                .interact(egui::Sense::click())
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                                    ui.ctx().data_mut(|d| {
                                                        d.insert_temp(
                                                            row_id,
                                                            (resp.hovered(), resp.is_pointer_button_down_on()),
                                                        )
                                                    });
                                                    if resp.clicked() {
                                                        self.selected_meta_hero_id = *hid;
                                                        self.meta_build_role =
                                                            primary_role_for_hero(hkey);
                                                        self.meta.ensure_hero_details(*hid);
                                                    }
                                                });
                                            ui.add_space(4.0);
                                        }
                                    });
                            }
                        },
                    );
                });
                });
            }
        });
    }

    fn render_draft_tab(&mut self, ui: &mut egui::Ui, state: Option<&NormalizedGameState>) {
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();
        let draft_elapsed = self.draft_anim_at.elapsed().as_secs_f32();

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
                left_bottom = stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
                    card_frame_scroll().show(ui, |ui| {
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
                                            .color(palette::muted()),
                                    );
                                    if !combined_allies.is_empty() || !combined_enemies.is_empty() {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let col = if advice.ours_win_pct >= 51 {
                                                    palette::green()
                                                } else if advice.ours_win_pct <= 48 {
                                                    palette::crimson()
                                                } else {
                                                    palette::gold()
                                                };
                                                status_chip(
                                                    ui,
                                                    &format!("Шанс команды: {}%", advice.ours_win_pct),
                                                    col,
                                                );
                                            },
                                        );
                                    }
                                });

                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for r in Role::ALL {
                                        if unified_capsule_button_compact(
                                            ui,
                                            ui.make_persistent_id(("draft_role", r as u8)),
                                            r.label(),
                                            self.role == r,
                                            13.5,
                                            |painter, c, fg, bg| {
                                                draw_role_icon(painter, c, r, fg, bg);
                                            },
                                        )
                                        .clicked()
                                        {
                                            self.select_role(r);
                                        }
                                    }
                                });

                            ui.add_space(10.0);

                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("Союзники ({}/4):", combined_allies.len()))
                                        .size(11.5)
                                        .color(palette::blue()),
                                );
                                if combined_allies.is_empty() {
                                    ui.label(
                                        RichText::new("не указаны")
                                            .size(11.5)
                                            .color(palette::subtle()),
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
                                        .color(palette::crimson()),
                                );
                                if combined_enemies.is_empty() {
                                    ui.label(
                                        RichText::new("не указаны")
                                            .size(11.5)
                                            .color(palette::subtle()),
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
                            .color(palette::subtle()),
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
                                                palette::text(),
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
                .bottom()
                });
            }

            // RIGHT: Ranked Hero Picks aligned to exact bottom edge of Left column
            {
                let ui = &mut cols[1];
                let target_outer_h = (left_bottom - ui.cursor().top()).max(260.0);
                let total_inner_h = (target_outer_h - 28.0).max(232.0);

                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                                    status_chip(ui, &turn_txt, palette::gold());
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
                                        stagger_reveal(ui, draft_elapsed, idx, 0.022, |ui| {
                                            let rec_id = ui.make_persistent_id(("draft_rec_row", rec.hero.id.as_str()));
                                            let was_hov = ui
                                                .ctx()
                                                .data(|d| d.get_temp::<bool>(rec_id).unwrap_or(false));
                                            let hov_t = smooth_anim_t(ui.ctx(), rec_id.with("h"), was_hov, 18.0);
                                            let rec_fill = blend_color(
                                                palette::card_alt(),
                                                blend_color(palette::hover(), palette::toggle_on_bg(), 0.25),
                                                hov_t,
                                            );
                                            let rec_border = if highlight {
                                                palette::crimson()
                                            } else {
                                                blend_color(
                                                    palette::border(),
                                                    blend_color(palette::subtle(), palette::crimson(), 0.58),
                                                    hov_t,
                                                )
                                            };
                                            let resp = egui::Frame::NONE
                                                .fill(rec_fill)
                                                .stroke(Stroke::new(1.0_f32, rec_border))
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
                                                                .color(palette::text()),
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
                                                                palette::crimson(),
                                                            );
                                                        }
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                let col = if rec.fit_pct >= 88 {
                                                                    palette::green()
                                                                } else if rec.fit_pct >= 78 {
                                                                    palette::text()
                                                                } else {
                                                                    palette::crimson()
                                                                };
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{}%",
                                                                        rec.fit_pct
                                                                    ))
                                                                    .font(heading_font(13.5))
                                                                    .color(col),
                                                                );
                                                            },
                                                        );
                                                    },
                                                );
                                            })
                                            .response;
                                            ui.ctx().data_mut(|d| d.insert_temp(rec_id, resp.hovered()));
                                        });
                                        if idx + 1 < n_recs {
                                            ui.add_space(5.0);
                                        }
                                    }
                                });
                        },
                    );
                });
                });
            }
        });
    }

    fn render_overlay_tab(&mut self, ui: &mut egui::Ui) {
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();

        ui.columns(2, |cols| {
            // LEFT: 3 quick overlay settings cards (Screen 3)
            {
                let ui = &mut cols[0];
                ui.spacing_mut().item_spacing.y = 12.0;

                // Card 1: Подсказки, Размер, Видимость, Клавиша
                stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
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
                        None,
                        |ui| {
                            if animated_rounded_choice_button(ui, self.board_hotkey.label()).clicked()
                            {
                                self.board_hotkey = self.board_hotkey.next();
                            }
                        },
                    );
                    });
                });

                // Card 2: Командный тренер
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                });

                // Card 3: Сборка над инвентарём + Подсказка по нейтралкам
                stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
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
                    ui.add_space(8.0);
                    pts_setting_toggle_row(
                        ui,
                        SettingIcon::Layers,
                        "Полупрозрачность в замесе",
                        None,
                        &mut self.combat_fade_enabled,
                    );
                    });
                });
            }

            // RIGHT: Event alerts card (Screen 4)
            {
                let ui = &mut cols[1];
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                    pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new("УВЕДОМЛЕНИЯ О СОБЫТИЯХ")
                            .size(11.0)
                            .color(palette::muted()),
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
                        "Напоминание о созревании лотосов на краях линии (3:00–12:00)"
                    };
                    toggle_row(
                        ui,
                        "Лотосы (3:00–12:00)",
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
                        "Терзатель (15:00) и стаки (1:55, :53)",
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
                });
            }
        });

        ui.add_space(6.0);

        // BOTTOM FULL-WIDTH STRETCHED PREVIEW CARD (Screen 5 stretched across full width)
        stagger_reveal(ui, tab_elapsed, 3, 0.032, |ui| {
            card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(2, |pcols| {
                {
                    let ui = &mut pcols[0];
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("КАК ВЫГЛЯДИТ УВЕДОМЛЕНИЕ В ИГРЕ")
                                .size(11.0)
                                .color(palette::muted()),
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
                                .color(palette::muted()),
                        );
                    });
                    ui.add_space(6.0);

                    let _ = draw_screen_preview(ui, &mut self.overlay_pos);
                    ui.add_space(6.0);

                    let pill_font = heading_font(11.6);
                    let gap_x = ui.spacing().item_spacing.x;
                    let total_btn_w: f32 = OverlayPosition::ALL
                        .iter()
                        .map(|p| {
                            ui.fonts(|f| {
                                f.layout_no_wrap(p.label().to_string(), pill_font.clone(), palette::text())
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
        });
    }

    fn render_match_tab(
        &mut self,
        ui: &mut egui::Ui,
        state: Option<&NormalizedGameState>,
        snap: Option<&CoachSnapshot>,
        build: Option<&LiveBuildPlan>,
    ) {
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();

        let Some((st, s)) = state.zip(snap).filter(|(st, _)| st.phase() != MatchPhase::PostGame) else {
            if let Some(pg) = self.latest_post_game.clone() {
                hero_card_frame().show(ui, |ui| {
                    let avail_w = ui.available_width();
                    ui.set_width(avail_w);
                    let grade_col = match pg.grade {
                        "S" => palette::gold(),
                        "A" => palette::green(),
                        "B" => palette::blue(),
                        _ => palette::crimson(),
                    };
                    ui.horizontal(|ui| {
                        hero_icon_widget(
                            ui,
                            &self.meta,
                            &mut self.item_textures,
                            &pg.hero_key,
                            Vec2::new(42.0, 24.0),
                        );
                        ui.label(
                            RichText::new(format!("Мини-разбор за 5 секунд · {}", pg.hero_name))
                                .font(heading_font(19.0))
                                .color(palette::text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pill_button(ui, "Скрыть", false).clicked() {
                                self.pending_actions.push(CoachAction::DismissPostGame);
                            }
                            status_chip(ui, &format!("Оценка {}", pg.grade), grade_col);
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        status_chip(ui, pg.role.short_label(), palette::blue());
                        if let Some(won) = pg.match_won {
                            status_chip(
                                ui,
                                if won { "Победа" } else { "Поражение" },
                                if won { palette::green() } else { palette::crimson() },
                            );
                        }
                        status_chip(
                            ui,
                            &format!("КДА {} / {} / {}", pg.kills, pg.deaths, pg.assists),
                            palette::text(),
                        );
                        if pg.xpm > 0 {
                            status_chip(
                                ui,
                                &format!("{} GPM · {} XPM", pg.gpm, pg.xpm),
                                palette::gold(),
                            );
                        } else {
                            status_chip(ui, &format!("{} GPM", pg.gpm), palette::gold());
                        }
                        status_chip(
                            ui,
                            &format!("Крипы {} / {}", pg.cs, pg.denies),
                            palette::blue(),
                        );
                        if let Some(cs10) = pg.cs_at_10m {
                            status_chip(
                                ui,
                                &format!("10:00: {cs10} / {}", pg.cs_10m_target),
                                if cs10 >= pg.cs_10m_target {
                                    palette::green()
                                } else {
                                    palette::gold()
                                },
                            );
                        }
                        status_chip(
                            ui,
                            &format!("Длительность {}", format_clock(pg.duration_secs)),
                            palette::muted(),
                        );
                    });
                    ui.add_space(8.0);
                    ui.columns(4, |scols| {
                        for (i, (lbl, val)) in pg.sub_scores.iter().enumerate() {
                            let col = if *val >= 82 {
                                palette::green()
                            } else if *val >= 65 {
                                palette::gold()
                            } else {
                                palette::crimson()
                            };
                            draw_stat_kpi(&mut scols[i], lbl, &format!("{val}"), "из 100", col);
                        }
                    });
                    if !pg.badges.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for b in &pg.badges {
                                let warn = b.contains("Риск") || b.contains("Застой");
                                status_chip(
                                    ui,
                                    b,
                                    if warn { palette::crimson() } else { palette::green() },
                                );
                            }
                        });
                    }
                    ui.add_space(6.0);
                    for note in &pg.takeaways {
                        ui.add_space(2.0);
                        wrapped_text(ui, &format!("• {note}"), 12.5, palette::text());
                    }
                    ui.add_space(6.0);
                    wrapped_text(ui, &pg.next_game_focus, 12.0, palette::gold());
                });
                ui.add_space(10.0);
            }
            // Centered animated waiting spinner
            stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
                let avail = ui.available_size();
                let wait_h = avail.y.max(360.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(avail.x, wait_h),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.add_space((wait_h - 86.0).max(24.0) * 0.44);
                        ui.ctx().request_repaint();
                        let t = ui.input(|i| i.time) as f32;
                        let (spin_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                        let p = ui.painter();
                        let c = spin_rect.center();
                        let r = 18.0_f32;
                        let cr = palette::crimson();
                        p.circle_stroke(
                            c,
                            r + 4.5,
                            Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(cr.r(), cr.g(), cr.b(), 22),
                            ),
                        );
                        p.circle_stroke(
                            c,
                            r,
                            Stroke::new(
                                2.6_f32,
                                Color32::from_rgba_unmultiplied(cr.r(), cr.g(), cr.b(), 46),
                            ),
                        );
                        // Primary rotating arc with dynamic sweep
                        let start_angle = t * 3.1;
                        let sweep = 1.65 + 0.65 * (t * 2.1).sin();
                        let steps = 22usize;
                        let mut arc_pts = Vec::with_capacity(steps + 1);
                        for i in 0..=steps {
                            let frac = i as f32 / steps as f32;
                            let a = start_angle + frac * sweep;
                            arc_pts.push(egui::Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
                        }
                        p.add(egui::Shape::line(arc_pts.clone(), Stroke::new(3.0_f32, cr)));
                        if let Some(&tip) = arc_pts.last() {
                            p.circle_filled(tip, 2.2, palette::text());
                        }
                        // Inner counter-rotating subtle arc
                        let inner_r = 10.5_f32;
                        let inner_start = -t * 2.2;
                        let inner_steps = 12usize;
                        let mut inner_pts = Vec::with_capacity(inner_steps + 1);
                        for i in 0..=inner_steps {
                            let frac = i as f32 / inner_steps as f32;
                            let a = inner_start + frac * 1.35;
                            inner_pts.push(egui::Pos2::new(
                                c.x + inner_r * a.cos(),
                                c.y + inner_r * a.sin(),
                            ));
                        }
                        p.add(egui::Shape::line(
                            inner_pts,
                            Stroke::new(
                                1.8_f32,
                                Color32::from_rgba_unmultiplied(cr.r(), cr.g(), cr.b(), 150),
                            ),
                        ));
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Ожидание игры...")
                                .font(heading_font(15.0))
                                .color(palette::muted()),
                        );
                        ui.add_space(10.0);
                        if pill_button(ui, "Карточка матча (окно)", false).clicked() {
                            self.pending_actions.push(CoachAction::TestPostGameCard);
                        }
                    },
                );
            });
            return;
        };

        // Top quick role & simulation controls
        stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
            ui.horizontal_wrapped(|ui| {
                for r in Role::ALL {
                    if unified_capsule_button(
                        ui,
                        ui.make_persistent_id(("match_role", r as u8)),
                        r.short_label(),
                        self.role == r,
                        15.0,
                        |painter, c, fg, bg| {
                            draw_role_icon(painter, c, r, fg, bg);
                        },
                    )
                    .clicked()
                    {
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
        });

        ui.add_space(10.0);

        // Active Match 2-Column Bento Grid
        ui.columns(2, |cols| {
            // LEFT: Advice + Live 5v5 Build Analyzer
            {
                let ui = &mut cols[0];
                let accent = match s.tip.severity {
                    TipSeverity::Warning => palette::crimson(),
                    TipSeverity::Timing => palette::gold(),
                    TipSeverity::Neutral => palette::green(),
                };
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                                .color(palette::muted()),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&s.tip.headline)
                            .font(heading_font(19.0))
                            .color(palette::text()),
                    );
                    ui.add_space(2.0);
                    wrapped_text(ui, &s.tip.detail, 12.5, palette::muted());
                    });
                });

                ui.add_space(10.0);

                if let Some(plan) = build {
                    stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
                        card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "СБОРКА · {}",
                                    plan.stage.label_ru().to_uppercase()
                                ))
                                .size(11.0)
                                .color(palette::muted()),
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
                                .color(palette::subtle()),
                        );
                        ui.add_space(8.0);

                        if let Some(ref next) = plan.next_item {
                            let can_buy = next.cost > 0 && st.player.gold >= next.cost;
                            let border_col = if can_buy {
                                palette::green()
                            } else if !next.vs_label.is_empty() {
                                palette::gold()
                            } else {
                                palette::border_crimson()
                            };

                            egui::Frame::NONE
                                .fill(palette::card_alt())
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
                                                    palette::green()
                                                } else {
                                                    palette::gold()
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
                                                .color(palette::text()),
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
                                                    palette::green()
                                                } else {
                                                    palette::gold()
                                                }),
                                            );
                                        }
                                    });
                                    ui.add_space(3.0);
                                    wrapped_text(ui, &next.reason, 12.0, palette::muted());
                                });
                            ui.add_space(8.0);
                        }

                        ui.label(
                            RichText::new("План сборки")
                                .size(11.5)
                                .color(palette::muted()),
                        );
                        ui.add_space(4.0);
                        let plan_chips: Vec<(Option<String>, String, Option<Color32>)> = plan
                            .core_path
                            .iter()
                            .map(|it| {
                                let col = if it.owned {
                                    palette::green()
                                } else if !it.vs_label.is_empty() {
                                    palette::gold()
                                } else {
                                    palette::text()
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
                                    .color(palette::muted()),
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
                                            palette::green()
                                        } else {
                                            palette::crimson()
                                        },
                                    );
                                    wrapped_text(ui, &it.reason, 11.5, palette::muted());
                                });
                                ui.add_space(2.0);
                            }
                        }

                        if !plan.focus_priority.summary.is_empty() {
                            ui.add_space(6.0);
                            egui::Frame::NONE
                                .fill(Color32::from_rgba_unmultiplied(44, 34, 24, 210))
                                .stroke(Stroke::new(1.0_f32, palette::gold().gamma_multiply(0.75)))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new("ПРИОРИТЕТ ФОКУСА ЗА 3 СЕКУНДЫ")
                                            .size(10.0)
                                            .color(palette::gold()),
                                    );
                                    ui.add_space(3.0);
                                    if !plan.focus_priority.primary.is_empty() {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("Бить 1-м:")
                                                    .size(11.5)
                                                    .color(palette::green()),
                                            );
                                            for ch in &plan.focus_priority.primary {
                                                hero_icon_widget(
                                                    ui,
                                                    &self.meta,
                                                    &mut self.item_textures,
                                                    &ch.hero_key,
                                                    Vec2::new(26.0, 15.0),
                                                );
                                                status_chip(
                                                    ui,
                                                    &format!("{} ({})", ch.hero_name, ch.reason),
                                                    palette::gold(),
                                                );
                                            }
                                        });
                                    }
                                    if !plan.focus_priority.avoid.is_empty() {
                                        ui.add_space(2.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("Не врывайся:")
                                                    .size(11.0)
                                                    .color(palette::crimson()),
                                            );
                                            for ch in &plan.focus_priority.avoid {
                                                status_chip(
                                                    ui,
                                                    &format!("{} ({})", ch.hero_name, ch.reason),
                                                    palette::crimson(),
                                                );
                                            }
                                        });
                                    }
                                });
                        }

                        for note in &plan.matchup_notes {
                            ui.add_space(3.0);
                            wrapped_text(ui, &format!("• {note}"), 11.5, palette::subtle());
                        }
                        });
                    });
                }
            }

            // RIGHT: 2x2 Timers + Roshan + Hero Economy/HP/Items
            {
                let ui = &mut cols[1];
                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                    card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ТАЙМИНГИ КАРТЫ И РОШАН")
                                .size(11.0)
                                .color(palette::muted()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.roshan_killed_at_clock.is_some()
                                && pill_button(ui, "Сброс", false).clicked()
                            {
                                self.pending_actions.push(CoachAction::ResetRoshan);
                            }
                            if s.roshan_status
                                .as_deref()
                                .is_some_and(|t| t.starts_with("Аегис"))
                                && pill_button(ui, "Аегис слит", false).clicked()
                            {
                                self.pending_actions.push(CoachAction::ConsumeAegis);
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
                        status_chip(ui, rosh_txt, palette::gold());
                    }
                    if let Some(ref bb_hint) = s.buyback.guard_hint {
                        ui.add_space(6.0);
                        status_chip(
                            ui,
                            bb_hint,
                            if s.buyback.risk_spending || s.buyback.almost_ready {
                                palette::crimson()
                            } else {
                                palette::green()
                            },
                        );
                    }
                    let (_, enemies_ui) = self.combined_5v5(state);
                    let neutral_ui = evaluate_neutral_advisor(st, self.role, &enemies_ui);
                    ui.add_space(8.0);
                    egui::Frame::NONE
                        .fill(palette::card_alt())
                        .stroke(Stroke::new(
                            1.0_f32,
                            if neutral_ui.upgrade_due && neutral_ui.tier >= 2 {
                                palette::gold()
                            } else {
                                palette::border()
                            },
                        ))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(9, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(&neutral_ui.board_title)
                                    .size(10.5)
                                    .color(if neutral_ui.upgrade_due && neutral_ui.tier >= 2 {
                                        palette::gold()
                                    } else {
                                        palette::blue()
                                    }),
                            );
                            ui.add_space(2.0);
                            wrapped_text(ui, &neutral_ui.board_detail, 11.5, palette::text());
                        });
                    });
                });

                ui.add_space(10.0);

                stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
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
                        status_chip(ui, &format!("Ур. {}", st.hero.level), palette::blue());
                        ui.label(
                            RichText::new(format_hero_name(&st.hero.name))
                                .font(heading_font(15.5))
                                .color(palette::text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let bb_col = if s.buyback.ready {
                                palette::green()
                            } else if s.buyback.cooldown > 0 || s.buyback.gold_needed > 0 {
                                palette::gold()
                            } else {
                                palette::muted()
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
                            palette::green()
                        } else {
                            palette::crimson()
                        };
                        draw_stat_kpi(&mut kcols[0], "КДА", &kda_txt, "У / С / П", kda_accent);

                        let lh_sub = if s.pace.show_cs_benchmark {
                            let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
                            format!("дн. {} · {}{}", s.pace.denies, sign, s.pace.delta_lh)
                        } else {
                            format!("денаи: {}", s.pace.denies)
                        };
                        let lh_col = if s.pace.show_cs_benchmark && s.pace.delta_lh < -5 {
                            palette::crimson()
                        } else if s.pace.show_cs_benchmark && s.pace.delta_lh >= 5 {
                            palette::green()
                        } else {
                            palette::text()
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
                            palette::blue(),
                        );

                        draw_stat_kpi(
                            &mut kcols[3],
                            "ЗОЛОТО",
                            &format!("{} з.", st.player.gold),
                            self.role.short_label(),
                            palette::gold(),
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
                            palette::green(),
                            6,
                        );
                        draw_segmented_bar(
                            &mut hcols[1],
                            "MP",
                            st.hero.mana,
                            st.hero.max_mana,
                            st.hero.mana_percent,
                            palette::blue(),
                            5,
                        );
                    });

                    if s.pace.show_cs_benchmark {
                        ui.add_space(8.0);
                        let (rating_lbl, rating_sev) = pace_rating_label(&s.pace);
                        let rating_col = match rating_sev {
                            TipSeverity::Neutral => palette::green(),
                            TipSeverity::Timing => palette::gold(),
                            TipSeverity::Warning => palette::crimson(),
                        };
                        let sign = if s.pace.delta_lh >= 0 { "+" } else { "" };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Темп фарма: {} / {} ({}{})",
                                    s.pace.actual_lh, s.pace.expected_lh, sign, s.pace.delta_lh
                                ))
                                .size(12.0)
                                .color(palette::text()),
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
                            let label = if let Some(ref enh) = st.neutral_enhancement {
                                let clean = enh.name.strip_prefix("item_enhancement_").unwrap_or(&enh.name);
                                format!("{} (+{})", format_item_name(&neut.name), format_item_name(clean))
                            } else {
                                format_item_name(&neut.name)
                            };
                            inv_chips.push((Some(neut.name.clone()), label, None));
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
                });
            }
        });
    }

    fn render_settings_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        _state: Option<&NormalizedGameState>,
    ) {
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();

        // Top row: Minimap preview + Voice on Left; Wards + Map Size + Map Legend aligned to same bottom edge on Right
        let row1_left_bottom = ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            let left_bottom = {
                let ui = left_ui;
                ui.spacing_mut().item_spacing.y = 6.0;
                stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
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
                });

                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                    pts_setting_card_frame()
                        .show(ui, |ui| {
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
                        })
                        .response
                        .rect
                        .bottom()
                })
            };

            {
                let ui = right_ui;
                ui.spacing_mut().item_spacing.y = 6.0;

                stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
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
                });

                stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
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
                    });
                });

                let legend_min_inner = (left_bottom - ui.cursor().top() - 24.0).max(118.0);
                stagger_reveal(ui, tab_elapsed, 3, 0.032, |ui| {
                    pts_setting_card_frame()
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(legend_min_inner);
                            ui.label(
                                RichText::new("Метки на миникарте")
                                    .size(12.0)
                                    .color(palette::muted()),
                            );
                            ui.add_space(8.0);
                            let leg_w = ui.available_width();
                            ui.horizontal_top(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new((leg_w * 0.58).max(160.0), 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 5.0;
                                        let left_items = [
                                            (MapMarkerKind::ObsAlly, "Поставь обсервер"),
                                            (MapMarkerKind::ObsEnemy, "Обсервер врага"),
                                            (
                                                MapMarkerKind::LikelyWard,
                                                "Здесь враги часто ставят вард",
                                            ),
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
                                        ui.spacing_mut().item_spacing.y = 5.0;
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
                        })
                        .response
                        .rect
                        .bottom()
                })
                .max(left_bottom)
            }
        });

        let _ = row1_left_bottom;
        ui.add_space(6.0);

        // Bottom row: Narrator/Speed/Volume on Left (Screenshot 4) + Signals/OnTop/MiniWindow symmetrically aligned on Right (Screenshot 3)
        ui.columns(2, |cols| {
            let (left_col, right_col) = cols.split_at_mut(1);
            let left_ui = &mut left_col[0];
            let right_ui = &mut right_col[0];

            let row2_left_h = stagger_reveal(left_ui, tab_elapsed, 2, 0.032, |ui| {
                pts_setting_card_frame()
                    .show(ui, |ui| {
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
                                (VoiceNarrator::Gryaznulka, "Грязнулька"),
                                (VoiceNarrator::Altushka, "Альтушка"),
                                (VoiceNarrator::Anime, "Аниме"),
                            ],
                            &mut self.voice_narrator,
                        ) {
                            self.audio_mode = AudioMode::Voice;
                            self.sound_cues_enabled = true;
                            self.voice_preview_due = None;
                            self.pending_actions.push(CoachAction::PlayVoiceSample(
                                self.voice_narrator,
                                self.voice_rate_pct,
                                self.voice_volume_pct,
                            ));
                        }

                        ui.add_space(8.0);
                        let rate_changed = pts_setting_slider_row(
                            ui,
                            SettingIcon::Speed,
                            "Скорость",
                            &mut self.voice_rate_pct,
                            50,
                            150,
                        );
                        ui.add_space(8.0);
                        let vol_changed = pts_setting_slider_row(
                            ui,
                            SettingIcon::Speaker,
                            "Громкость",
                            &mut self.voice_volume_pct,
                            0,
                            100,
                        );
                        if rate_changed || vol_changed {
                            self.voice_preview_due =
                                Some(Instant::now() + Duration::from_millis(240));
                            ctx.request_repaint_after(Duration::from_millis(250));
                        }
                    })
                    .response
                    .rect
                    .height()
            });

            let target_inner_h = (row2_left_h - 24.0).max(128.0);
            let row_gap = ((target_inner_h - 3.0 * 36.0) / 3.0).clamp(10.0, 22.0);
            let v_pad = ((target_inner_h - (3.0 * 36.0 + 2.0 * row_gap)) * 0.5).max(0.0);

            stagger_reveal(right_ui, tab_elapsed, 3, 0.032, |ui| {
                pts_setting_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(target_inner_h);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if v_pad > 0.5 {
                        ui.add_space(v_pad);
                    }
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
                    ui.add_space(row_gap);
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
                    ui.add_space(row_gap);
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
            });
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
            if unified_capsule_button(
                ui,
                ui.make_persistent_id("mh_mode_fav"),
                "Мои герои",
                fav_active,
                14.0,
                |painter, c, fg, _bg| {
                    draw_heart_icon(painter, c, 11.5, fav_active, fg);
                },
            )
            .clicked()
            {
                if self.my_heroes_mode != MyHeroesMode::Favorites {
                    self.my_heroes_mode = MyHeroesMode::Favorites;
                    self.my_heroes_anim_at = Instant::now();
                }
            }

            let ign_active = self.my_heroes_mode == MyHeroesMode::Ignored;
            if unified_capsule_button(
                ui,
                ui.make_persistent_id("mh_mode_ign"),
                "Не предлагать",
                ign_active,
                14.0,
                |painter, c, fg, _bg| {
                    draw_ban_icon(painter, c, 5.2, fg);
                },
            )
            .clicked()
            {
                if self.my_heroes_mode != MyHeroesMode::Ignored {
                    self.my_heroes_mode = MyHeroesMode::Ignored;
                    self.my_heroes_anim_at = Instant::now();
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if draw_pts_toggle(ui, &mut self.hero_pool_prefs.only_favorites_in_draft) {
                    self.hero_pool_prefs.save_to_disk();
                }
                ui.label(
                    RichText::new("В драфте только мои герои")
                        .font(heading_font(12.5))
                        .color(palette::text()),
                );
            });
        });

        ui.add_space(10.0);

        // Second row: 5 role tabs + Reset + Find hero (all sharing unified capsule hover animation)
        ui.horizontal(|ui| {
            for r in Role::ALL {
                let selected = self.my_heroes_role == r;
                if unified_capsule_button(
                    ui,
                    ui.make_persistent_id(("mh_role", r as u8)),
                    r.label(),
                    selected,
                    16.0,
                    |painter, c, fg, bg| {
                        draw_role_icon(painter, c, r, fg, bg);
                    },
                )
                .clicked()
                {
                    if self.my_heroes_role != r {
                        self.my_heroes_role = r;
                        self.my_heroes_anim_at = Instant::now();
                    }
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let search_open = self.my_heroes_search_active || !self.my_heroes_search.is_empty();
                let search_t = smooth_anim_t(
                    ui.ctx(),
                    ui.make_persistent_id("mh_search_vis"),
                    search_open,
                    16.0,
                );
                if search_open {
                    ui.scope(|ui| {
                        ui.multiply_opacity(search_t);
                        let anim_w = (175.0 * (0.35 + 0.65 * search_t)).max(64.0);
                        stylish_search_box(ui, &mut self.my_heroes_search, "Найти героя...", anim_w);
                    });
                } else if unified_capsule_button_text(
                    ui,
                    ui.make_persistent_id("mh_find_btn"),
                    "Найти героя",
                    false,
                )
                .clicked()
                {
                    self.my_heroes_search_active = true;
                }
                if unified_capsule_button_text(
                    ui,
                    ui.make_persistent_id("mh_reset_btn"),
                    "Сбросить",
                    false,
                )
                .clicked()
                {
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

        // Selected priority showcase cards (matching Screenshot 2: portrait + gold #N badge + top-right × remove + name)
        let selected_keys: Vec<String> = match self.my_heroes_mode {
            MyHeroesMode::Favorites => self
                .hero_pool_prefs
                .role_favorites(self.my_heroes_role)
                .to_vec(),
            MyHeroesMode::Ignored => self.hero_pool_prefs.ignored.clone(),
        };
        if !selected_keys.is_empty() {
            let drag_state_id = ui.make_persistent_id("mh_selected_drag_key");
            let active_drag_key: Option<String> =
                ui.ctx().data(|d| d.get_temp::<String>(drag_state_id));
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let mut drop_move: Option<(String, usize)> = None;
            let mut remove_key: Option<String> = None;
            let mut promote_key: Option<String> = None;

            let is_fav_mode = self.my_heroes_mode == MyHeroesMode::Favorites;
            let theme_accent = palette::crimson();
            let sel_accent = if is_fav_mode { theme_accent } else { palette::red() };
            let card_tint = blend_color(palette::card_alt(), sel_accent, 0.16);

            let card_w = 166.0_f32;
            let card_h = 122.0_f32;
            let gap = 10.0_f32;
            let avail_w = ui.available_width();
            let cols = (((avail_w + gap) / (card_w + gap)).floor() as usize).max(1);

            for (row_idx, row_keys) in selected_keys.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (c_idx, hero_key) in row_keys.iter().enumerate() {
                        let global_idx = row_idx * cols + c_idx;
                        let hero_name = ALL_HEROES
                            .iter()
                            .find(|h| h.key == hero_key.as_str())
                            .map(|h| h.name)
                            .unwrap_or(hero_key.as_str());
                        let is_dragging_this = active_drag_key.as_deref() == Some(hero_key.as_str());

                        let cid = ui.make_persistent_id(("mh_sel_card", hero_key));
                        let (was_hov, was_prs) = ui
                            .ctx()
                            .data(|d| d.get_temp::<(bool, bool)>(cid).unwrap_or((false, false)));
                        let hov_t = smooth_anim_t(ui.ctx(), cid.with("h"), was_hov, 18.0);
                        let prs_t = smooth_anim_t(ui.ctx(), cid.with("p"), was_prs, 24.0);

                        let (rect, card_resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), egui::Sense::click_and_drag());
                        let hovered_card = card_resp.hovered();
                        let is_drop_target = active_drag_key.is_some()
                            && !is_dragging_this
                            && ui.ctx().pointer_hover_pos().is_some_and(|p| rect.contains(p));

                        let border_col = if is_drop_target {
                            palette::text()
                        } else {
                            blend_color(
                                sel_accent.gamma_multiply(0.86),
                                blend_color(sel_accent, Color32::WHITE, 0.28),
                                hov_t * 0.65,
                            )
                        };
                        let bg_col = blend_color(
                            blend_color(card_tint, palette::hover(), hov_t * 0.35),
                            palette::press(),
                            prs_t * 0.45,
                        );

                        let p = ui.painter();
                        p.rect(
                            rect,
                            CornerRadius::same(11),
                            bg_col,
                            Stroke::new(if is_drop_target { 2.0_f32 } else { 1.5_f32 }, border_col),
                            egui::StrokeKind::Inside,
                        );

                        let img_rect = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 6.0, rect.top() + 6.0),
                            egui::pos2(rect.right() - 6.0, rect.top() + 86.0),
                        );
                        if let Some(tid) = hero_icon_tex(ui, &self.meta, &mut self.item_textures, hero_key) {
                            egui::Image::new((tid, img_rect.size()))
                                .corner_radius(CornerRadius::same(8))
                                .paint_at(ui, img_rect);
                        } else {
                            p.rect_filled(img_rect, CornerRadius::same(8), palette::pill_bg());
                        }

                        // Priority # badge top-left (exact inked center via mesh_bounds)
                        let badge_c = egui::pos2(img_rect.left() + 18.0, img_rect.top() + 17.0);
                        let rank_txt = if is_fav_mode {
                            format!("{}", global_idx + 1)
                        } else {
                            "×".to_string()
                        };
                        draw_centered_circle_badge(
                            p,
                            badge_c,
                            11.5,
                            sel_accent,
                            &rank_txt,
                            11.5,
                            if is_fav_mode { None } else { Some(Color32::WHITE) },
                        );

                        // Circular × remove button top-right
                        let rm_c = egui::pos2(img_rect.right() - 16.0, img_rect.top() + 16.0);
                        let rm_rect = egui::Rect::from_center_size(rm_c, Vec2::splat(24.0));
                        let rm_id = ui.make_persistent_id(("mh_sel_rm", hero_key));
                        let rm_resp = ui
                            .interact(rm_rect, rm_id, egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let rm_hov = smooth_anim_t(ui.ctx(), rm_id.with("h"), rm_resp.hovered(), 20.0);
                        let rm_bg = Color32::from_rgba_unmultiplied(16, 17, 22, (190.0 + 45.0 * rm_hov) as u8);
                        p.circle_filled(rm_c, 11.0, rm_bg);
                        if rm_hov > 0.05 {
                            p.circle_stroke(
                                rm_c,
                                11.0,
                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, (140.0 * rm_hov) as u8)),
                            );
                        }
                        let x_col = blend_color(Color32::from_rgb(228, 232, 238), Color32::WHITE, rm_hov);
                        let xr = 3.8_f32;
                        p.line_segment(
                            [egui::pos2(rm_c.x - xr, rm_c.y - xr), egui::pos2(rm_c.x + xr, rm_c.y + xr)],
                            Stroke::new(1.5_f32, x_col),
                        );
                        p.line_segment(
                            [egui::pos2(rm_c.x - xr, rm_c.y + xr), egui::pos2(rm_c.x + xr, rm_c.y - xr)],
                            Stroke::new(1.5_f32, x_col),
                        );

                        // Hero Name bottom-left
                        let name_galley = p.layout(
                            hero_name.to_string(),
                            heading_font(12.5),
                            palette::text(),
                            card_w - 18.0,
                        );
                        p.galley(
                            egui::pos2(rect.left() + 10.0, img_rect.bottom() + 9.0),
                            name_galley,
                            palette::text(),
                        );

                        ui.ctx().data_mut(|d| {
                            d.insert_temp(cid, (hovered_card, card_resp.is_pointer_button_down_on()));
                        });
                        if rm_resp.clicked() {
                            remove_key = Some(hero_key.clone());
                        } else if !rm_resp.hovered() && card_resp.drag_started() {
                            ui.ctx().data_mut(|d| d.insert_temp(drag_state_id, hero_key.clone()));
                        } else if !rm_resp.hovered() && card_resp.clicked() && global_idx > 0 {
                            promote_key = Some(hero_key.clone());
                        }
                        if pointer_released {
                            if let Some(ref drag_k) = active_drag_key {
                                if drag_k != hero_key
                                    && ui.ctx().pointer_hover_pos().is_some_and(|pos| rect.contains(pos))
                                {
                                    drop_move = Some((drag_k.clone(), global_idx));
                                }
                            }
                        }
                    }
                });
                ui.add_space(gap);
            }

            if pointer_released {
                ui.ctx().data_mut(|d| d.remove::<String>(drag_state_id));
            }
            if let Some(rm_k) = remove_key {
                match self.my_heroes_mode {
                    MyHeroesMode::Favorites => {
                        self.hero_pool_prefs.toggle_favorite(self.my_heroes_role, &rm_k);
                    }
                    MyHeroesMode::Ignored => {
                        self.hero_pool_prefs.toggle_ignored(&rm_k);
                    }
                }
                self.hero_pool_prefs.save_to_disk();
            } else if let Some((dk, to_idx)) = drop_move {
                match self.my_heroes_mode {
                    MyHeroesMode::Favorites => {
                        self.hero_pool_prefs.move_favorite(self.my_heroes_role, &dk, to_idx);
                    }
                    MyHeroesMode::Ignored => {
                        self.hero_pool_prefs.move_ignored(&dk, to_idx);
                    }
                }
                self.hero_pool_prefs.save_to_disk();
            } else if let Some(pk) = promote_key {
                match self.my_heroes_mode {
                    MyHeroesMode::Favorites => {
                        self.hero_pool_prefs.move_favorite(self.my_heroes_role, &pk, 0);
                    }
                    MyHeroesMode::Ignored => {
                        self.hero_pool_prefs.move_ignored(&pk, 0);
                    }
                }
                self.hero_pool_prefs.save_to_disk();
            }
            ui.add_space(4.0);
        }

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("ВСЕ ГЕРОИ")
                    .size(10.5)
                    .color(palette::muted()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.my_heroes_search.is_empty()
                    && unified_capsule_button_text(
                        ui,
                        ui.make_persistent_id("mh_clear_search"),
                        "Сброс поиска",
                        false,
                    )
                    .clicked()
                {
                    self.my_heroes_search.clear();
                    self.my_heroes_search_active = false;
                }
            });
        });
        ui.add_space(8.0);

        // Staggered smooth wave appearance + wide tight hero blocks matching Screenshot 1
        let anim_elapsed = self.my_heroes_anim_at.elapsed().as_secs_f32();
        let mut anim_in_flight = false;
        let is_fav_mode = self.my_heroes_mode == MyHeroesMode::Favorites;
        let theme_accent = palette::crimson();
        let grid_avail_w = ui.available_width();
        let col_gap = 4.0_f32;
        let col_w = ((grid_avail_w - col_gap * 4.0) / 5.0).floor().max(110.0);

        for (row_idx, row) in filtered.chunks(5).enumerate() {
            let delay = (row_idx as f32 * 0.011).min(0.22);
            let raw_t = ((anim_elapsed - delay) / 0.22).clamp(0.0, 1.0);
            if raw_t < 1.0 {
                anim_in_flight = true;
            }
            let row_ease = 1.0 - (1.0 - raw_t).powi(3);

            ui.scope(|ui| {
                ui.multiply_opacity(row_ease);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = col_gap;
                    for hero in row.iter() {
                        let fav_rank = self.hero_pool_prefs.favorite_rank(self.my_heroes_role, hero.key);
                        let is_fav = fav_rank.is_some();
                        let is_ign = self.hero_pool_prefs.is_ignored(hero.key);
                        let active_hit = match self.my_heroes_mode {
                            MyHeroesMode::Favorites => is_fav,
                            MyHeroesMode::Ignored => is_ign,
                        };
                        let tile_id = ui.make_persistent_id(("mh_hero_tile", hero.key));
                        let (was_hov, was_prs) = ui
                            .ctx()
                            .data(|d| d.get_temp::<(bool, bool)>(tile_id).unwrap_or((false, false)));
                        let act_t = smooth_anim_t(ui.ctx(), tile_id.with("a"), active_hit, 16.0);
                        let hov_t = smooth_anim_t(ui.ctx(), tile_id.with("h"), was_hov, 18.0);
                        let prs_t = smooth_anim_t(ui.ctx(), tile_id.with("p"), was_prs, 24.0);

                        let base_fill = palette::card_alt();
                        let active_fill = if is_ign && !is_fav {
                            blend_color(base_fill, palette::red(), 0.14)
                        } else {
                            blend_color(base_fill, theme_accent, 0.16)
                        };
                        let rest_or_hov = blend_color(base_fill, palette::hover(), hov_t);
                        let fill = blend_color(
                            blend_color(rest_or_hov, active_fill, act_t),
                            palette::press(),
                            prs_t * 0.6,
                        );

                        let active_border = if is_ign {
                            palette::red().gamma_multiply(0.75)
                        } else {
                            theme_accent.gamma_multiply(0.85)
                        };
                        let hov_border = palette::subtle();
                        let idle_border = palette::border().gamma_multiply(0.72);
                        let border = blend_color(
                            blend_color(idle_border, hov_border, hov_t),
                            active_border,
                            act_t.max(prs_t),
                        );
                        let text_col = if is_ign {
                            blend_color(palette::muted(), palette::text(), hov_t * 0.7)
                        } else {
                            blend_color(palette::text(), Color32::WHITE, hov_t * 0.5 + act_t * 0.5)
                        };

                        let resp = ui
                            .allocate_ui_with_layout(
                                Vec2::new(col_w, 34.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    egui::Frame::NONE
                                        .fill(fill)
                                        .stroke(Stroke::new(1.0_f32, border))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            let rw = (col_w - 20.0).max(60.0);
                                            ui.set_width(rw);
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(rw, 22.0),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    hero_minimap_icon_widget(
                                                        ui,
                                                        &self.meta,
                                                        &mut self.item_textures,
                                                        hero.key,
                                                        22.0,
                                                    );
                                                    ui.add_space(7.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(hero.name)
                                                                .font(heading_font(12.2))
                                                                .color(text_col),
                                                        )
                                                        .truncate(),
                                                    );
                                                    if let Some(rank) = fav_rank.filter(|_| is_fav_mode) {
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                            |ui| {
                                                                let (br, _) = ui.allocate_exact_size(
                                                                    Vec2::splat(16.0),
                                                                    egui::Sense::hover(),
                                                                );
                                                                draw_centered_circle_badge(
                                                                    ui.painter(),
                                                                    br.center(),
                                                                    8.0,
                                                                    theme_accent,
                                                                    &format!("{}", rank + 1),
                                                                    9.5,
                                                                    None,
                                                                );
                                                            },
                                                        );
                                                    } else if is_ign {
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                            |ui| {
                                                                let (ir, _) = ui.allocate_exact_size(
                                                                    Vec2::splat(13.0),
                                                                    egui::Sense::hover(),
                                                                );
                                                                draw_ban_icon(
                                                                    ui.painter(),
                                                                    ir.center(),
                                                                    4.8,
                                                                    palette::red(),
                                                                );
                                                            },
                                                        );
                                                    }
                                                },
                                            );
                                        })
                                        .response
                                },
                            )
                            .inner
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                tile_id,
                                (resp.hovered(), resp.is_pointer_button_down_on()),
                            );
                        });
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
            });
            ui.add_space(4.0);
        }

        if anim_in_flight {
            ui.ctx().request_repaint();
        }
    }

    fn render_account_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.spacing_mut().item_spacing.y = 6.0;
        let anim_time = ui.input(|i| i.time);
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();
        let custom_elapsed = self.acct_custom_anim_at.elapsed().as_secs_f32();
        ui.ctx().request_repaint();

        for &badge in &NickBadge::ALL {
            self.nick_badge_textures
                .entry(badge)
                .or_insert_with(|| build_nick_badge_texture(ctx, badge));
        }

        // 1. Account Identity Banner (optional animated background + ornate Avatar + nickname pixel badge)
        let (banner_fill, banner_border) = match self.banner_bg {
            Some(bg) => (Color32::TRANSPARENT, bg.colors().3),
            None => (palette::card(), palette::border()),
        };
        stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
            let bg_shape_idx = self.banner_bg.map(|_| ui.painter().add(egui::Shape::Noop));
            let banner_resp = egui::Frame::NONE
            .fill(banner_fill)
            .stroke(Stroke::new(1.0_f32, banner_border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(18, 12))
            .show(ui, |ui| {
                let row_w = ui.available_width();
                ui.set_width(row_w);
                ui.allocate_ui_with_layout(
                    Vec2::new(row_w, 58.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let av_anim_id = ui.make_persistent_id("acct_avatar_hov");
                        let was_av_hov = ui
                            .ctx()
                            .data(|d| d.get_temp::<bool>(av_anim_id).unwrap_or(false));
                        let av_hover_t = smooth_anim_t(ui.ctx(), av_anim_id.with("t"), was_av_hov, 16.0);

                        let (av_rect, av_resp) =
                            ui.allocate_exact_size(Vec2::splat(58.0), egui::Sense::click());
                        let av_resp = av_resp
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("ЛКМ — загрузить фото · ПКМ — сбросить");
                        ui.ctx().data_mut(|d| d.insert_temp(av_anim_id, av_resp.hovered()));

                        draw_profile_avatar(
                            ui.painter(),
                            av_rect.center(),
                            22.5,
                            self.avatar_frame,
                            self.avatar_photo_tex.as_ref(),
                            av_hover_t,
                            anim_time,
                        );
                        if av_resp.clicked() && self.avatar_picker_rx.is_none() {
                            self.avatar_picker_rx = Some(spawn_avatar_file_picker(ctx.clone()));
                        } else if av_resp.secondary_clicked() && self.avatar_photo_tex.is_some() {
                            clear_saved_avatar_photo();
                            self.avatar_photo_tex = None;
                        }

                        ui.add_space(12.0);
                        let account_name = if self.auth_username.trim().is_empty() {
                            "Аккаунт"
                        } else {
                            self.auth_username.as_str()
                        };
                        ui.label(
                            RichText::new(account_name)
                                .font(heading_font(18.5))
                                .color(if self.banner_bg.is_some() {
                                    Color32::from_rgb(244, 246, 252)
                                } else {
                                    palette::text()
                                }),
                        );
                        if let Some(badge) = self.nick_badge {
                            if let Some(tex) = self.nick_badge_textures.get(&badge) {
                                ui.add_space(2.0);
                                let (br, _) = ui.allocate_exact_size(
                                    Vec2::splat(24.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().image(
                                    tex.id(),
                                    br,
                                    egui::Rect::from_min_max(
                                        egui::Pos2::ZERO,
                                        egui::Pos2::new(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            }
                        }
                    },
                );
            })
            .response;
        if let (Some(slot), Some(bg_theme)) = (bg_shape_idx, self.banner_bg) {
            ui.painter().set(
                slot,
                build_banner_bg_shape(
                    banner_resp.rect,
                    12.0,
                    bg_theme,
                    anim_time,
                    banner_resp.hovered(),
                ),
            );
        }
        });

        // 1.5. Current Subscription Info Card directly above "Оформление профиля"
        stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
            egui::Frame::NONE
            .fill(palette::card())
            .stroke(Stroke::new(1.0_f32, palette::border()))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(18, 13))
            .show(ui, |ui| {
                let row_w = ui.available_width();
                ui.set_width(row_w);
                let is_pro = self.subscription.is_pro();
                let c = palette::crimson();

                ui.allocate_ui_with_layout(
                    Vec2::new(row_w, 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            RichText::new(if is_pro {
                                "Подписка - Pro"
                            } else {
                                "Подписка - Базовая"
                            })
                            .font(heading_font(17.5))
                            .color(palette::text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if is_pro {
                                draw_pill_badge(
                                    ui,
                                    "Полный доступ",
                                    Color32::WHITE,
                                    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 66),
                                    c,
                                );
                                if self.subscription.days_left > 0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "Осталось {}",
                                            format_days_ru(self.subscription.days_left)
                                        ))
                                        .size(13.0)
                                        .color(palette::muted()),
                                    );
                                }
                            } else {
                                draw_pill_badge(
                                    ui,
                                    "Бесплатный тариф",
                                    blend_color(palette::muted(), palette::text(), 0.25),
                                    palette::card_alt(),
                                    palette::border(),
                                );
                            }
                        });
                    },
                );
            });
        });

        // 2. "Оформление профиля" unified seamless collapsible card (same height as Subscription bar)
        stagger_reveal(ui, tab_elapsed, 2, 0.032, |ui| {
            let prof_outer_stroke = if self.account_profile_expanded {
                palette::border_crimson()
            } else {
                palette::border()
            };
            egui::Frame::NONE
            .fill(palette::card())
            .stroke(Stroke::new(1.0_f32, prof_outer_stroke))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                let outer_w = ui.available_width();
                ui.set_width(outer_w);

                let prof_resp = egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(18, 13))
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        ui.set_width(inner_w);
                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new("Оформление профиля")
                                        .font(heading_font(17.5))
                                        .color(palette::text()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (chev_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(16.0),
                                            egui::Sense::hover(),
                                        );
                                        draw_chevron_icon(
                                            ui.painter(),
                                            chev_rect.center(),
                                            self.account_profile_expanded,
                                            palette::subtle(),
                                        );
                                    },
                                );
                            },
                        );
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if prof_resp.clicked() {
                    self.account_profile_expanded = !self.account_profile_expanded;
                    if self.account_profile_expanded {
                        self.acct_custom_anim_at = Instant::now();
                    }
                }
                if self.account_profile_expanded {
                    stagger_reveal(ui, custom_elapsed, 0, 0.025, |ui| {
                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(outer_w, 1.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [div_r.left_center(), div_r.right_center()],
                            Stroke::new(1.0_f32, palette::border()),
                        );
                        egui::Frame::NONE
                        .inner_margin(egui::Margin {
                            left: 16,
                            right: 16,
                            top: 10,
                            bottom: 12,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ОБВОДКА АВАТАРА")
                                .size(10.0)
                                .color(palette::muted()),
                        );
                        if self.avatar_frame.is_some() {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let clear_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("Снять обводку")
                                                .size(10.2)
                                                .color(palette::subtle()),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if clear_resp.clicked() {
                                    self.avatar_frame = None;
                                    save_account_profile_cfg(AccountProfileCfg {
                                        frame: self.avatar_frame,
                                        banner: self.banner_bg,
                                        badge: self.nick_badge,
                                        theme: self.app_theme,
                                    });
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);

                    for (row_idx, chunk) in AvatarFrame::ALL.chunks(5).enumerate() {
                        ui.columns(chunk.len(), |cols| {
                            for (ci, &frame) in chunk.iter().enumerate() {
                                let idx = row_idx * 5 + ci;
                                let col_ui = &mut cols[ci];
                                let selected = self.avatar_frame == Some(frame);
                                let card_id = col_ui.make_persistent_id(("acct_frame_card", idx));
                                let (was_hov, was_prs) = col_ui
                                    .ctx()
                                    .data(|d| d.get_temp::<(bool, bool)>(card_id).unwrap_or((false, false)));
                                let hov_t = smooth_anim_t(col_ui.ctx(), card_id.with("h"), was_hov, 18.0);
                                let prs_t = smooth_anim_t(col_ui.ctx(), card_id.with("p"), was_prs, 24.0);

                                let base_bg = if selected {
                                    palette::card_hero()
                                } else {
                                    palette::card_alt()
                                };
                                let bg = blend_color(
                                    blend_color(base_bg, palette::hover(), hov_t),
                                    palette::press(),
                                    prs_t,
                                );
                                let border_col = if selected {
                                    frame.accent_color()
                                } else {
                                    blend_color(palette::border(), palette::subtle(), hov_t)
                                };

                                let resp = egui::Frame::NONE
                                    .fill(bg)
                                    .stroke(Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, border_col))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(egui::Margin::symmetric(6, 5))
                                    .show(col_ui, |ui| {
                                        let w = ui.available_width();
                                        ui.set_width(w);
                                        ui.vertical_centered(|ui| {
                                            let (pv_rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(44.0),
                                                egui::Sense::hover(),
                                            );
                                            draw_profile_avatar(
                                                ui.painter(),
                                                pv_rect.center(),
                                                14.5,
                                                Some(frame),
                                                self.avatar_photo_tex.as_ref(),
                                                0.0,
                                                anim_time,
                                            );
                                            ui.add_space(1.0);
                                            ui.label(
                                                RichText::new(frame.label())
                                                    .font(heading_font(11.3))
                                                    .color(if selected {
                                                        palette::text()
                                                    } else {
                                                        palette::muted()
                                                    }),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                col_ui.ctx().data_mut(|d| {
                                    d.insert_temp(card_id, (resp.hovered(), resp.is_pointer_button_down_on()))
                                });
                                if resp.clicked() {
                                    self.avatar_frame = if selected { None } else { Some(frame) };
                                    save_account_profile_cfg(AccountProfileCfg {
                                        frame: self.avatar_frame,
                                        banner: self.banner_bg,
                                        badge: self.nick_badge,
                                        theme: self.app_theme,
                                    });
                                }
                            }
                        });
                        if row_idx == 0 {
                            ui.add_space(5.0);
                        }
                    }

                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ЗНАЧОК У НИКА")
                                .size(10.0)
                                .color(palette::muted()),
                        );
                        if self.nick_badge.is_some() {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let clear_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("Снять значок")
                                                .size(10.2)
                                                .color(palette::subtle()),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if clear_resp.clicked() {
                                    self.nick_badge = None;
                                    save_account_profile_cfg(AccountProfileCfg {
                                        frame: self.avatar_frame,
                                        banner: self.banner_bg,
                                        badge: self.nick_badge,
                                        theme: self.app_theme,
                                    });
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);

                    ui.columns(NickBadge::ALL.len(), |cols| {
                        for (idx, &badge) in NickBadge::ALL.iter().enumerate() {
                            let col_ui = &mut cols[idx];
                            let selected = self.nick_badge == Some(badge);
                            let accent = badge.accent_color();
                            let card_id = col_ui.make_persistent_id(("acct_badge_card", idx));
                            let (was_hov, was_prs) = col_ui
                                .ctx()
                                .data(|d| d.get_temp::<(bool, bool)>(card_id).unwrap_or((false, false)));
                            let hov_t = smooth_anim_t(col_ui.ctx(), card_id.with("h"), was_hov, 18.0);
                            let prs_t = smooth_anim_t(col_ui.ctx(), card_id.with("p"), was_prs, 24.0);

                            let base_bg = if selected {
                                palette::card_hero()
                            } else {
                                palette::card_alt()
                            };
                            let bg = blend_color(
                                blend_color(base_bg, palette::hover(), hov_t),
                                palette::press(),
                                prs_t,
                            );
                            let border_col = if selected {
                                accent
                            } else {
                                blend_color(palette::border(), palette::subtle(), hov_t)
                            };

                            let resp = egui::Frame::NONE
                                .fill(bg)
                                .stroke(Stroke::new(if selected { 1.4_f32 } else { 1.0_f32 }, border_col))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(3, 5))
                                .show(col_ui, |ui| {
                                    let w = ui.available_width();
                                    ui.set_width(w);
                                    ui.vertical_centered(|ui| {
                                        let (icon_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(30.0),
                                            egui::Sense::hover(),
                                        );
                                        if let Some(tex) = self.nick_badge_textures.get(&badge) {
                                            ui.painter().image(
                                                tex.id(),
                                                icon_rect,
                                                egui::Rect::from_min_max(
                                                    egui::Pos2::ZERO,
                                                    egui::Pos2::new(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        }
                                        ui.add_space(2.0);
                                        // Mini "Аккаунт [badge]" preview line centered horizontally
                                        let (line_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(w, 13.0),
                                            egui::Sense::hover(),
                                        );
                                        let font = heading_font(9.2);
                                        let galley = ui.fonts(|f| {
                                            f.layout_no_wrap(
                                                "Аккаунт".to_string(),
                                                font,
                                                palette::text(),
                                            )
                                        });
                                        let total_w = galley.size().x + 3.0 + 11.0;
                                        let start_x = line_rect.center().x - total_w * 0.5;
                                        ui.painter().galley(
                                            egui::Pos2::new(
                                                start_x,
                                                line_rect.center().y - galley.size().y * 0.5,
                                            ),
                                            galley.clone(),
                                            palette::text(),
                                        );
                                        if let Some(tex) = self.nick_badge_textures.get(&badge) {
                                            let mini_rect = egui::Rect::from_min_size(
                                                egui::Pos2::new(
                                                    start_x + galley.size().x + 3.0,
                                                    line_rect.center().y - 5.5,
                                                ),
                                                Vec2::splat(11.0),
                                            );
                                            ui.painter().image(
                                                tex.id(),
                                                mini_rect,
                                                egui::Rect::from_min_max(
                                                    egui::Pos2::ZERO,
                                                    egui::Pos2::new(1.0, 1.0),
                                                ),
                                                Color32::WHITE,
                                            );
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(badge.label())
                                                    .size(9.3)
                                                    .color(if selected {
                                                        accent
                                                    } else {
                                                        palette::muted()
                                                    }),
                                            )
                                            .truncate(),
                                        );
                                    });
                                })
                                .response
                                .interact(egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            col_ui.ctx().data_mut(|d| {
                                d.insert_temp(card_id, (resp.hovered(), resp.is_pointer_button_down_on()))
                            });
                            if resp.clicked() {
                                self.nick_badge = if selected { None } else { Some(badge) };
                                save_account_profile_cfg(AccountProfileCfg {
                                    frame: self.avatar_frame,
                                    banner: self.banner_bg,
                                    badge: self.nick_badge,
                                    theme: self.app_theme,
                                });
                            }
                        }
                    });

                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ФОН ПРОФИЛЯ")
                                .size(10.0)
                                .color(palette::muted()),
                        );
                        if self.banner_bg.is_some() {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let clear_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new("Снять фон")
                                                .size(10.2)
                                                .color(palette::subtle()),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if clear_resp.clicked() {
                                    self.banner_bg = None;
                                    save_account_profile_cfg(AccountProfileCfg {
                                        frame: self.avatar_frame,
                                        banner: self.banner_bg,
                                        badge: self.nick_badge,
                                        theme: self.app_theme,
                                    });
                                }
                            });
                        }
                    });
                    ui.add_space(4.0);

                    ui.columns(BannerBackground::ALL.len(), |cols| {
                        for (idx, &bg_theme) in BannerBackground::ALL.iter().enumerate() {
                            let col_ui = &mut cols[idx];
                            let selected = self.banner_bg == Some(bg_theme);
                            let (_, _, accent, b_col) = bg_theme.colors();
                            let card_id = col_ui.make_persistent_id(("acct_bg_card", idx));
                            let was_hov = col_ui
                                .ctx()
                                .data(|d| d.get_temp::<bool>(card_id).unwrap_or(false));
                            let hov_t = smooth_anim_t(col_ui.ctx(), card_id.with("h"), was_hov, 18.0);
                            let stroke_col = if selected {
                                accent
                            } else {
                                blend_color(b_col, Color32::from_rgb(118, 122, 148), hov_t)
                            };

                            let bg_slot = col_ui.painter().add(egui::Shape::Noop);
                            let resp = egui::Frame::NONE
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, stroke_col))
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(col_ui, |ui| {
                                    let w = ui.available_width();
                                    ui.set_width(w);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w, 28.0),
                                        egui::Layout::top_down(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(bg_theme.label())
                                                    .font(heading_font(11.5))
                                                    .color(Color32::from_rgb(242, 244, 250)),
                                            );
                                            ui.label(
                                                RichText::new(if selected { "Выбран" } else { "Фон" })
                                                    .size(9.3)
                                                    .color(if selected {
                                                        accent
                                                    } else {
                                                        Color32::from_rgb(172, 178, 196)
                                                    }),
                                            );
                                        },
                                    );
                                })
                                .response
                                .interact(egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            col_ui.painter().set(
                                bg_slot,
                                build_banner_bg_shape(
                                    resp.rect,
                                    9.0,
                                    bg_theme,
                                    anim_time,
                                    resp.hovered(),
                                ),
                            );
                            col_ui.ctx().data_mut(|d| d.insert_temp(card_id, resp.hovered()));
                            if resp.clicked() {
                                self.banner_bg = if selected { None } else { Some(bg_theme) };
                                save_account_profile_cfg(AccountProfileCfg {
                                    frame: self.avatar_frame,
                                    banner: self.banner_bg,
                                    badge: self.nick_badge,
                                    theme: self.app_theme,
                                });
                            }
                        }
                    });
                        });
                    });
                }
            });
        });
        let card_inner_h = 152.0_f32;
        let compact_card = || {
            egui::Frame::NONE
                .fill(palette::card())
                .stroke(Stroke::new(1.0_f32, palette::border()))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(14, 11))
        };
        stagger_reveal(ui, tab_elapsed, 3, 0.032, |ui| {
            ui.columns(2, |cols| {
            cols[0].spacing_mut().item_spacing.y = 5.0;
            compact_card().show(&mut cols[0], |ui| {
                let cw = ui.available_width();
                ui.set_width(cw);
                ui.allocate_ui_with_layout(
                    Vec2::new(cw, card_inner_h),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.set_width(cw);
                        ui.set_height(card_inner_h);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("ПРИГЛАСИ ДРУГА")
                                .size(10.0)
                                .color(palette::muted()),
                        );
                        ui.add_space(4.0);
                        centered_wrapped_text(
                            ui,
                            "+10 дней за каждого, кто оплатит подписку",
                            heading_font(15.2),
                            palette::text(),
                            cw,
                        );
                        ui.add_space(4.0);
                        let ref_summary = if self.referral.invited_count > 0 || self.referral.rewarded_days > 0 {
                            format!(
                                "Отправь другу свою ссылку: дни придут, когда он оплатит подписку. Приглашено: {} · Бонус: +{} дн.",
                                self.referral.invited_count,
                                self.referral.rewarded_days
                            )
                        } else {
                            "Отправь другу свою ссылку: дни придут, когда он оплатит подписку.".to_string()
                        };
                        centered_wrapped_text(
                            ui,
                            &ref_summary,
                            FontId::proportional(11.4),
                            palette::muted(),
                            cw,
                        );
                        if let Some(ref err) = self.ref_error {
                            ui.add_space(4.0);
                            centered_wrapped_text(
                                ui,
                                err,
                                FontId::proportional(10.5),
                                palette::red(),
                                cw,
                            );
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                            ui.add_space(2.0);
                            let just_copied = self
                                .invite_copied_until
                                .map(|t| t > Instant::now())
                                .unwrap_or(false);
                            let ref_busy = self.ref_gen_rx.is_some();
                            let btn_lbl = if just_copied {
                                "Скопировано"
                            } else if ref_busy {
                                "Генерация..."
                            } else {
                                "Получить ссылку"
                            };
                            if accent_button(ui, btn_lbl, true).clicked() && !ref_busy {
                                self.ref_error = None;
                                if self.referral.has_signed_code() {
                                    ctx.copy_text(self.referral.resolved_link());
                                    self.invite_copied_until =
                                        Some(Instant::now() + Duration::from_millis(1600));
                                } else if !self.auth_session_token.trim().is_empty() {
                                    self.ref_gen_rx = Some(spawn_generate_referral(
                                        self.auth_session_token.clone(),
                                        ctx.clone(),
                                    ));
                                } else {
                                    let err = "Войдите в аккаунт заново для генерации ссылки"
                                        .to_string();
                                    self.ref_error = Some(err.clone());
                                    self.set_feedback(err, true);
                                }
                            }
                        });
                    },
                );
            });

            cols[1].spacing_mut().item_spacing.y = 6.0;
            compact_card().show(&mut cols[1], |ui| {
                let cw = ui.available_width();
                ui.set_width(cw);
                ui.allocate_ui_with_layout(
                    Vec2::new(cw, card_inner_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(cw);
                        ui.set_height(card_inner_h);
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
                                blend_color(
                                    Color32::TRANSPARENT,
                                    palette::hover(),
                                    hover_t,
                                ),
                                palette::press(),
                                press_t * 0.7,
                            );
                            let row_resp = egui::Frame::NONE
                                .fill(row_fill)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    let rw = ui.available_width();
                                    ui.set_width(rw);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(rw, 30.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let (box_rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(22.0),
                                                egui::Sense::hover(),
                                            );
                                            draw_account_row_icon(
                                                ui.painter(),
                                                box_rect.center(),
                                                kind,
                                                palette::text(),
                                            );
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new(title)
                                                    .font(heading_font(13.0))
                                                    .color(palette::text()),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(">")
                                                            .size(13.0)
                                                            .color(palette::subtle()),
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
                                match kind {
                                    0 => {
                                        let _ = open_url_in_browser(TELEGRAM_URL);
                                    }
                                    1 => {
                                        let url = subscriptions_url_for_user(
                                            self.app_theme.slug(),
                                            &self.auth_username,
                                            &self.auth_email,
                                        );
                                        let _ = open_url_in_browser(&url);
                                    }
                                    _ => {}
                                }
                            }
                            if idx < 2 {
                                ui.add_space(3.0);
                            }
                        }
                    },
                );
            });
            });
        });
    }

    fn render_bug_report_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let busy = self.bug_submit_rx.is_some();
        let tab_elapsed = self.tab_entered_at.elapsed().as_secs_f32();

        ui.add_space(4.0);
        let mut left_card_h = 456.0_f32;
        ui.columns(2, |cols| {
            // Left column: Bug report submission card (clean borderless dark surface)
            let col0_sz = Vec2::new(cols[0].available_width(), cols[0].available_height());
            cols[0].allocate_ui_with_layout(
                col0_sz,
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    stagger_reveal(ui, tab_elapsed, 0, 0.032, |ui| {
                        let card_resp = egui::Frame::NONE
                        .fill(palette::card())
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(22))
                        .show(ui, |ui| {
                            let inner_w = ui.available_width();
                            ui.set_width(inner_w);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            ui.vertical_centered(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new("Опишите проблему и приложите скриншоты.")
                                            .font(heading_font(16.5))
                                            .color(Color32::WHITE),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.add_space(16.0);

                            ui.label(
                                RichText::new("Раздел")
                                    .font(heading_font(12.2))
                                    .color(palette::muted()),
                            );
                            ui.add_space(4.0);

                            let cur_cat = BUG_REPORT_CATEGORIES
                                .get(self.bug_category_idx)
                                .copied()
                                .unwrap_or(BUG_REPORT_CATEGORIES[0]);
                            let (cat_rect, cat_resp) = ui.allocate_exact_size(
                                Vec2::new(inner_w, 40.0),
                                egui::Sense::click(),
                            );
                            let cat_resp = cat_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let cat_id = ui.make_persistent_id("bug_cat_trigger");
                            let (cat_fill, cat_stroke, _, _) = capsule_palette_anim(
                                ui.ctx(),
                                cat_id,
                                self.bug_cat_menu_open,
                                cat_resp.hovered(),
                                cat_resp.is_pointer_button_down_on(),
                            );
                            ui.painter().rect(
                                cat_rect,
                                CornerRadius::same(9),
                                cat_fill,
                                Stroke::new(1.0_f32, cat_stroke),
                                egui::StrokeKind::Inside,
                            );
                            let cat_galley = ui.painter().layout_no_wrap(
                                cur_cat.to_string(),
                                FontId::proportional(13.5),
                                palette::text(),
                            );
                            ui.painter().galley(
                                egui::pos2(
                                    cat_rect.left() + 12.0,
                                    cat_rect.center().y - cat_galley.size().y * 0.5,
                                ),
                                cat_galley,
                                palette::text(),
                            );
                            draw_chevron_icon(
                                ui.painter(),
                                egui::pos2(cat_rect.right() - 16.0, cat_rect.center().y),
                                self.bug_cat_menu_open,
                                palette::muted(),
                            );
                            if cat_resp.clicked() {
                                self.bug_cat_menu_open = !self.bug_cat_menu_open;
                            }

                            if self.bug_cat_menu_open {
                                let menu_w = inner_w;
                                let area_resp = egui::Area::new(egui::Id::new("bug_cat_popup"))
                                    .order(egui::Order::Foreground)
                                    .fixed_pos(egui::pos2(cat_rect.left(), cat_rect.bottom() + 4.0))
                                    .show(ctx, |ui| {
                                        egui::Frame::NONE
                                            .fill(palette::card())
                                            .stroke(Stroke::new(1.0_f32, palette::border()))
                                            .corner_radius(CornerRadius::same(10))
                                            .inner_margin(egui::Margin::same(5))
                                            .shadow(egui::epaint::Shadow {
                                                offset: [0, 6],
                                                blur: 18,
                                                spread: 0,
                                                color: Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                                            })
                                            .show(ui, |ui| {
                                                ui.set_width(menu_w - 10.0);
                                                ui.spacing_mut().item_spacing.y = 2.0;
                                                for (idx, label) in
                                                    BUG_REPORT_CATEGORIES.iter().enumerate()
                                                {
                                                    let selected = idx == self.bug_category_idx;
                                                    let (rr, rresp) = ui.allocate_exact_size(
                                                        Vec2::new(ui.available_width(), 30.0),
                                                        egui::Sense::click(),
                                                    );
                                                    let rresp = rresp.on_hover_cursor(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                    let row_fill = if selected {
                                                        palette::card_hero()
                                                    } else if rresp.hovered() {
                                                        palette::hover()
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    };
                                                    if row_fill != Color32::TRANSPARENT {
                                                        ui.painter().rect_filled(
                                                            rr,
                                                            CornerRadius::same(7),
                                                            row_fill,
                                                        );
                                                    }
                                                    let g = ui.painter().layout_no_wrap(
                                                        (*label).to_string(),
                                                        FontId::proportional(13.0),
                                                        if selected || rresp.hovered() {
                                                            palette::text()
                                                        } else {
                                                            palette::muted()
                                                        },
                                                    );
                                                    ui.painter().galley(
                                                        egui::pos2(
                                                            rr.left() + 10.0,
                                                            rr.center().y - g.size().y * 0.5,
                                                        ),
                                                        g,
                                                        palette::text(),
                                                    );
                                                    if rresp.clicked() {
                                                        self.bug_category_idx = idx;
                                                        self.bug_cat_menu_open = false;
                                                    }
                                                }
                                            });
                                    });
                                let clicked_outside = ctx.input(|i| i.pointer.any_click())
                                    && !cat_resp.hovered()
                                    && !area_resp.response.hovered();
                                if clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape))
                                {
                                    self.bug_cat_menu_open = false;
                                }
                            }

                            ui.add_space(12.0);
                            auth_input_field(
                                ui,
                                "bug_title",
                                "Кратко: что пошло не так",
                                &mut self.bug_title,
                                "Например: не появляется панель сборки в матче",
                                false,
                                None,
                                false,
                                120,
                            );

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Подробное описание")
                                    .font(heading_font(12.2))
                                    .color(palette::muted()),
                            );
                            ui.add_space(4.0);

                            let desc_te_id = ui.make_persistent_id("bug_desc_input");
                            let (desc_rect, desc_box_resp) = ui.allocate_exact_size(
                                Vec2::new(inner_w, 108.0),
                                egui::Sense::click(),
                            );
                            let desc_focus = ctx.memory(|m| m.has_focus(desc_te_id));
                            ui.painter().rect(
                                desc_rect,
                                CornerRadius::same(9),
                                if desc_focus {
                                    palette::card_alt()
                                } else if desc_box_resp.hovered() {
                                    palette::hover()
                                } else {
                                    palette::card_alt()
                                },
                                Stroke::new(
                                    1.0_f32,
                                    if desc_focus {
                                        palette::crimson()
                                    } else if desc_box_resp.hovered() {
                                        palette::subtle()
                                    } else {
                                        palette::border()
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let desc_inner = egui::Rect::from_min_max(
                                egui::pos2(desc_rect.left() + 12.0, desc_rect.top() + 8.0),
                                egui::pos2(desc_rect.right() - 10.0, desc_rect.bottom() - 8.0),
                            );
                            let mut desc_ui = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(desc_inner)
                                    .layout(egui::Layout::top_down(egui::Align::Min)),
                            );
                            let desc_resp = egui::ScrollArea::vertical()
                                .id_salt("bug_desc_scroll")
                                .max_height(desc_inner.height())
                                .show(&mut desc_ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut self.bug_description)
                                            .id(desc_te_id)
                                            .frame(false)
                                            .char_limit(2000)
                                            .desired_rows(5)
                                            .desired_width(desc_inner.width())
                                            .font(FontId::proportional(13.0))
                                            .text_color(palette::text())
                                            .hint_text(
                                                RichText::new(
                                                    "Когда возникает ошибка, какой режим экрана в Dota 2, что происходило перед этим...",
                                                )
                                                .size(12.2)
                                                .color(palette::subtle()),
                                            ),
                                    )
                                })
                                .inner;
                            if desc_box_resp.clicked() && !desc_focus {
                                desc_resp.request_focus();
                            }

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(format!(
                                    "Скриншоты (до 4 шт.){}",
                                    if self.bug_shots.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {}", self.bug_shots.len())
                                    }
                                ))
                                .font(heading_font(12.2))
                                .color(palette::muted()),
                            );
                            ui.add_space(5.0);

                            let can_add = self.bug_shots.len() < 4
                                && self.bug_prep_rx.is_none()
                                && self.bug_picker_rx.is_none();
                            let drop_h = 54.0_f32;
                            let (dz_rect, dz_resp) = ui.allocate_exact_size(
                                Vec2::new(inner_w, drop_h),
                                if can_add {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                },
                            );
                            let dz_resp = if can_add {
                                dz_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                            } else {
                                dz_resp
                            };
                            let dz_hov = can_add && dz_resp.hovered();
                            let dz_fill = if dz_hov {
                                blend_color(palette::bg(), palette::crimson(), 0.08)
                            } else {
                                palette::bg()
                            };
                            let dz_stroke_col = if dz_hov {
                                palette::crimson()
                            } else {
                                Color32::from_rgba_unmultiplied(
                                    palette::crimson().r(),
                                    palette::crimson().g(),
                                    palette::crimson().b(),
                                    105,
                                )
                            };
                            let dz_p = ui.painter();
                            dz_p.rect_filled(dz_rect, CornerRadius::same(9), dz_fill);
                            let ins = dz_rect.shrink(1.0);
                            let corners = [
                                ins.left_top(),
                                ins.right_top(),
                                ins.right_bottom(),
                                ins.left_bottom(),
                                ins.left_top(),
                            ];
                            dz_p.add(egui::Shape::dashed_line(
                                &corners,
                                Stroke::new(1.0_f32, dz_stroke_col),
                                5.0,
                                4.0,
                            ));
                            let dz_label = if self.bug_prep_rx.is_some() {
                                "Сжатие скриншота..."
                            } else if self.bug_shots.len() >= 4 {
                                "Прикреплено максимум 4 скриншота"
                            } else {
                                "Нажмите или перетащите сюда"
                            };
                            let dz_g = dz_p.layout_no_wrap(
                                dz_label.to_string(),
                                heading_font(12.4),
                                if dz_hov {
                                    Color32::WHITE
                                } else {
                                    palette::text()
                                },
                            );
                            dz_p.galley(
                                egui::pos2(
                                    dz_rect.center().x - dz_g.size().x * 0.5,
                                    dz_rect.center().y - dz_g.size().y * 0.5,
                                ),
                                dz_g,
                                palette::text(),
                            );
                            if can_add && dz_resp.clicked() {
                                self.bug_picker_rx =
                                    Some(spawn_bug_image_file_picker(ctx.clone()));
                            }

                            if !self.bug_shots.is_empty() {
                                ui.add_space(10.0);
                                let mut remove_idx: Option<usize> = None;
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    for (i, shot) in self.bug_shots.iter().enumerate() {
                                        let thumb_sz = Vec2::new(96.0, 60.0);
                                        let (tr, _) = ui.allocate_exact_size(
                                            thumb_sz,
                                            egui::Sense::hover(),
                                        );
                                        egui::Image::new((shot.thumb_tex.id(), tr.size()))
                                            .corner_radius(CornerRadius::same(7))
                                            .paint_at(ui, tr);
                                        ui.painter().rect_stroke(
                                            tr,
                                            CornerRadius::same(7),
                                            Stroke::new(1.0_f32, palette::border()),
                                            egui::StrokeKind::Inside,
                                        );
                                        let x_rect = egui::Rect::from_center_size(
                                            egui::pos2(tr.right() - 10.0, tr.top() + 10.0),
                                            Vec2::splat(16.0),
                                        );
                                        let x_resp = ui
                                            .interact(
                                                x_rect,
                                                ui.make_persistent_id(("bug_rm", i, &shot.name)),
                                                egui::Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        ui.painter().circle_filled(
                                            x_rect.center(),
                                            7.5,
                                            if x_resp.hovered() {
                                                palette::crimson()
                                            } else {
                                                Color32::from_rgba_unmultiplied(12, 13, 18, 220)
                                            },
                                        );
                                        let xg = ui.painter().layout_no_wrap(
                                            "×".to_string(),
                                            heading_font(11.0),
                                            Color32::WHITE,
                                        );
                                        ui.painter().galley(
                                            egui::pos2(
                                                x_rect.center().x - xg.size().x * 0.5,
                                                x_rect.center().y - xg.size().y * 0.5 - 0.5,
                                            ),
                                            xg,
                                            Color32::WHITE,
                                        );
                                        if x_resp.clicked() {
                                            remove_idx = Some(i);
                                        }
                                    }
                                });
                                if let Some(idx) = remove_idx {
                                    self.bug_shots.remove(idx);
                                }
                            }

                            ui.add_space(16.0);
                            let mut submit_clicked = false;
                            ui.vertical_centered(|ui| {
                                let sub_id = ui.make_persistent_id("bug_submit_btn");
                                let (s_hov, s_prs) = ui.ctx().data(|d| {
                                    d.get_temp::<(bool, bool)>(sub_id).unwrap_or((false, false))
                                });
                                let sh =
                                    smooth_anim_t(ui.ctx(), sub_id.with("h"), s_hov && !busy, 20.0);
                                let sp =
                                    smooth_anim_t(ui.ctx(), sub_id.with("p"), s_prs && !busy, 26.0);
                                let s_fill = blend_color(
                                    blend_color(palette::crimson(), palette::accent_hover(), sh),
                                    palette::accent_press(),
                                    sp,
                                );
                                let btn_sz = Vec2::new(218.0_f32.min(inner_w), 38.0);
                                let (btn_rect, sub_resp) = ui.allocate_exact_size(
                                    btn_sz,
                                    if busy {
                                        egui::Sense::hover()
                                    } else {
                                        egui::Sense::click()
                                    },
                                );
                                let sub_resp = if busy {
                                    sub_resp
                                } else {
                                    sub_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                                };
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        sub_id,
                                        (sub_resp.hovered(), sub_resp.is_pointer_button_down_on()),
                                    )
                                });
                                let p = ui.painter();
                                p.rect(
                                    btn_rect,
                                    CornerRadius::same(10),
                                    s_fill,
                                    Stroke::new(1.0_f32, palette::crimson()),
                                    egui::StrokeKind::Inside,
                                );
                                let sub_lbl = if busy {
                                    "Отправка..."
                                } else {
                                    "Отправить в поддержку"
                                };
                                let g = p.layout_no_wrap(
                                    sub_lbl.to_string(),
                                    heading_font(13.5),
                                    Color32::WHITE,
                                );
                                p.galley(
                                    egui::pos2(
                                        btn_rect.center().x - g.size().x * 0.5,
                                        btn_rect.center().y - g.size().y * 0.5,
                                    ),
                                    g,
                                    Color32::WHITE,
                                );
                                submit_clicked = sub_resp.clicked() && !busy;
                            });
                            if submit_clicked {
                                let clean_title = self.bug_title.trim();
                                let clean_desc = self.bug_description.trim();
                                if clean_title.chars().count() < 3 {
                                    self.set_feedback(
                                        "Укажите заголовок проблемы (минимум 3 символа)",
                                        true,
                                    );
                                } else if clean_desc.chars().count() < 5 {
                                    self.set_feedback(
                                        "Опишите проблему подробнее (минимум 5 символов)",
                                        true,
                                    );
                                } else {
                                    let shots: Vec<String> = self
                                        .bug_shots
                                        .iter()
                                        .map(|s| s.data_url.clone())
                                        .collect();
                                    self.bug_submit_rx = Some(spawn_submit_support_alert(
                                        self.auth_username.clone(),
                                        self.auth_email.clone(),
                                        cur_cat.to_string(),
                                        self.bug_title.clone(),
                                        self.bug_description.clone(),
                                        shots,
                                        ctx.clone(),
                                    ));
                                }
                            }
                        })
                        .response;

                    left_card_h = card_resp.rect.height();
                    });
                },
            );

            // Right column: "Мои обращения" card sized identically to the left block
            let right_inner_min = (left_card_h - 44.0).max(200.0);
            let list_h = (right_inner_min - 26.0 - 12.0).max(160.0);
            cols[1].allocate_ui_with_layout(
                Vec2::new(cols[1].available_width(), cols[1].available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    stagger_reveal(ui, tab_elapsed, 1, 0.032, |ui| {
                        egui::Frame::NONE
                        .fill(palette::card())
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::same(22))
                        .show(ui, |ui| {
                            let inner_w = ui.available_width();
                            ui.set_width(inner_w);
                            ui.set_min_height(right_inner_min);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            ui.allocate_ui_with_layout(
                                Vec2::new(inner_w, 26.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new("Мои обращения")
                                            .font(heading_font(16.5))
                                            .color(Color32::WHITE),
                                    );
                                },
                            );
                            ui.add_space(12.0);

                            egui::ScrollArea::vertical()
                                .id_salt("my_alerts_scroll")
                                .max_height(list_h)
                                .min_scrolled_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 8.0;

                                    if let Some(ref err) = self.my_alerts_error {
                                        egui::Frame::NONE
                                            .fill(blend_color(palette::card_alt(), palette::red(), 0.14))
                                            .stroke(Stroke::new(1.0_f32, palette::red()))
                                            .corner_radius(CornerRadius::same(9))
                                            .inner_margin(egui::Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width() - 24.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(err)
                                                            .size(11.8)
                                                            .color(palette::text()),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    }

                                    if self.my_alerts.is_empty() {
                                        if self.my_alerts_error.is_none() {
                                            ui.add_space(((list_h - 46.0) * 0.44).max(24.0));
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(if self.my_alerts_rx.is_some() {
                                                        "Загрузка обращений..."
                                                    } else {
                                                        "Обращений пока нет"
                                                    })
                                                    .font(heading_font(13.5))
                                                    .color(palette::muted()),
                                                );
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(
                                                        "После отправки здесь появятся темы и статусы",
                                                    )
                                                    .size(11.5)
                                                    .color(palette::subtle()),
                                                );
                                            });
                                        }
                                    } else {
                                        for (t_idx, ticket) in self.my_alerts.iter().enumerate() {
                                            stagger_reveal(ui, tab_elapsed, t_idx + 1, 0.025, |ui| {
                                            let st_norm = ticket.status.trim().to_ascii_lowercase();
                                            let (st_label, st_col) = match st_norm.as_str() {
                                                "resolved" => (
                                                    if ticket.status_label.trim().is_empty() {
                                                        "Решён"
                                                    } else {
                                                        ticket.status_label.as_str()
                                                    },
                                                    palette::green(),
                                                ),
                                                "in_progress" => (
                                                    if ticket.status_label.trim().is_empty() {
                                                        "В работе"
                                                    } else {
                                                        ticket.status_label.as_str()
                                                    },
                                                    palette::gold(),
                                                ),
                                                "new" | "" => (
                                                    if ticket.status_label.trim().is_empty() {
                                                        "Новый"
                                                    } else {
                                                        ticket.status_label.as_str()
                                                    },
                                                    palette::crimson(),
                                                ),
                                                _ => (
                                                    if ticket.status_label.trim().is_empty() {
                                                        ticket.status.as_str()
                                                    } else {
                                                        ticket.status_label.as_str()
                                                    },
                                                    palette::subtle(),
                                                ),
                                            };

                                            egui::Frame::NONE
                                                .fill(palette::card_alt())
                                                .stroke(Stroke::new(1.0_f32, palette::border()))
                                                .corner_radius(CornerRadius::same(10))
                                                .inner_margin(egui::Margin::symmetric(12, 10))
                                                .show(ui, |ui| {
                                                    let tw = ui.available_width();
                                                    ui.set_width(tw);
                                                    ui.spacing_mut().item_spacing.y = 4.0;

                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(tw, 22.0),
                                                        egui::Layout::left_to_right(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "#{} · {}",
                                                                    ticket.id, ticket.category
                                                                ))
                                                                .size(11.2)
                                                                .color(palette::muted()),
                                                            );
                                                            ui.with_layout(
                                                                egui::Layout::right_to_left(
                                                                    egui::Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(st_label)
                                                                            .font(heading_font(11.4))
                                                                            .color(st_col),
                                                                    );
                                                                },
                                                            );
                                                        },
                                                    );

                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&ticket.title)
                                                                .font(heading_font(13.5))
                                                                .color(Color32::WHITE),
                                                        )
                                                        .wrap(),
                                                    );

                                                    let desc_preview = if ticket.description.chars().count() > 150 {
                                                        let clipped: String =
                                                            ticket.description.chars().take(150).collect();
                                                        format!("{clipped}...")
                                                    } else {
                                                        ticket.description.clone()
                                                    };
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(desc_preview)
                                                                .size(11.6)
                                                                .color(palette::muted()),
                                                        )
                                                        .wrap(),
                                                    );

                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(tw, 16.0),
                                                        egui::Layout::left_to_right(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            ui.label(
                                                                RichText::new(format_unix_ts_msk(
                                                                    ticket.created_at,
                                                                ))
                                                                .size(10.8)
                                                                .color(palette::subtle()),
                                                            );
                                                            if ticket.screenshots_count > 0 {
                                                                ui.with_layout(
                                                                    egui::Layout::right_to_left(
                                                                        egui::Align::Center,
                                                                    ),
                                                                    |ui| {
                                                                        ui.label(
                                                                            RichText::new(format!(
                                                                                "Скриншоты: {}",
                                                                                ticket.screenshots_count
                                                                            ))
                                                                            .size(10.8)
                                                                            .color(palette::subtle()),
                                                                        );
                                                                    },
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        }
                                    }
                                });
                        });
                    });
                },
            );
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
            ui.label(RichText::new(title).size(12.0).color(palette::muted()));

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
                TipSeverity::Warning => palette::crimson(),
                TipSeverity::Timing => palette::gold(),
                TipSeverity::Neutral => palette::green(),
            };
            ui.label(
                RichText::new(&s.tip.headline)
                    .font(heading_font(15.0))
                    .color(accent),
            );
            wrapped_text(ui, &s.tip.detail, 11.5, palette::muted());

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for t in s.timers.iter().take(2) {
                    let col = if t.highlight {
                        palette::gold()
                    } else {
                        palette::text()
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
                    .color(palette::text()),
            );
            wrapped_text(
                ui,
                "Откройте полное окно, чтобы запустить тест или выбрать драфт.",
                11.5,
                palette::muted(),
            );
        }
    }
}

fn wrapped_text(ui: &mut egui::Ui, text: &str, size: f32, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(size).color(color)).wrap());
}

fn centered_wrapped_text(
    ui: &mut egui::Ui,
    text: &str,
    font: FontId,
    color: Color32,
    wrap_width: f32,
) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_string(),
        font,
        color,
        wrap_width.max(40.0),
    );
    job.halign = egui::Align::Center;
    ui.add(egui::Label::new(job));
}

fn setting_info_row(ui: &mut egui::Ui, key: &str, value: &str, val_color: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{key}:"))
                .size(12.0)
                .color(palette::muted()),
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

    let bg = palette::card_alt();
    let border = if focused {
        palette::crimson()
    } else if hovered {
        palette::subtle()
    } else {
        palette::border()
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
        palette::crimson()
    } else {
        palette::muted()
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
            .text_color(palette::text())
            .hint_text(RichText::new(hint).size(12.0).color(palette::subtle())),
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
            palette::text()
        } else {
            palette::muted()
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
    let pill_id = ui.make_persistent_id(("hero_pick_pill", hero_key));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(pill_id).unwrap_or((false, false)));
    let (bg, border, text_col, _) = capsule_palette_anim(ui.ctx(), pill_id, active, was_hov, was_prs);

    let font_id = FontId::proportional(11.5);
    let galley = ui.fonts(|f| f.layout_no_wrap(hero_name.to_string(), font_id, text_col));
    let icon_sz = Vec2::new(22.0, 13.0);
    let pad_x = 8.0;
    let gap = 6.0;
    let total_w = pad_x * 2.0 + icon_sz.x + gap + galley.size().x;
    let total_h = 25.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, total_h), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(pill_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    if !ui.is_rect_visible(rect) {
        return resp;
    }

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
            .rect_filled(icon_rect, CornerRadius::same(3), palette::pill_bg());
    }

    let text_pos = egui::pos2(
        icon_rect.right() + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, text_col);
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
            .rect_filled(rect, CornerRadius::same(4), palette::pill_bg());
    }
}

fn hero_minimap_icon_widget(
    ui: &mut egui::Ui,
    meta: &MetaService,
    tex_cache: &mut HashMap<String, egui::TextureHandle>,
    raw_hero_key: &str,
    size_px: f32,
) {
    let size = Vec2::splat(size_px);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let clean = normalize_hero_key(raw_hero_key);
    if !clean.is_empty() {
        let cache_key = format!("mini_{clean}");
        if !tex_cache.contains_key(&cache_key) {
            if let Some(decoded) = meta.request_hero_minimap_icon(&clean) {
                let color_img = egui::ColorImage::from_rgba_unmultiplied(
                    [decoded.w as usize, decoded.h as usize],
                    &decoded.rgba,
                );
                let handle = ui.ctx().load_texture(
                    format!("mini_tex_{clean}"),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                tex_cache.insert(cache_key.clone(), handle);
            }
        }
        if let Some(tex) = tex_cache.get(&cache_key) {
            egui::Image::new((tex.id(), size))
                .corner_radius(CornerRadius::same(4))
                .paint_at(ui, rect);
            return;
        }
    }
    if let Some(tid) = hero_icon_tex(ui, meta, tex_cache, raw_hero_key) {
        egui::Image::new((tid, size))
            .corner_radius(CornerRadius::same(4))
            .paint_at(ui, rect);
    } else {
        ui.painter()
            .circle_filled(rect.center(), size_px * 0.44, palette::pill_bg());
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
            .rect_filled(rect, CornerRadius::same(3), palette::pill_bg());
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
            palette::subtle()
        } else {
            palette::border()
        }
    });
    let text_col = accent_col.unwrap_or(palette::text());
    let fill_col = match accent_col {
        Some(c) if c != palette::text() => Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 22),
        _ => palette::card_alt(),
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
                    ui.fonts(|f| f.layout_no_wrap(text.clone(), font_id.clone(), palette::text()));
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
    ui.label(RichText::new(label).size(11.5).color(palette::muted()));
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
                        .color(palette::text()),
                );
                wrapped_text(ui, desc, 11.0, palette::muted());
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
    style.visuals = egui::Visuals::dark();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = palette::bg();
    style.visuals.window_fill = palette::bg();
    style.visuals.extreme_bg_color = palette::sidebar_bg();
    style.visuals.faint_bg_color = palette::card();
    style.visuals.widgets.noninteractive.bg_fill = palette::card();
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette::border());
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette::text());
    style.visuals.widgets.inactive.bg_fill = palette::card_alt();
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette::border());
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette::text());
    style.visuals.widgets.hovered.bg_fill = palette::hover();
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette::subtle());
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette::text());
    style.visuals.widgets.active.bg_fill = palette::active();
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette::crimson());
    style.visuals.selection.bg_fill = palette::crimson();
    style.visuals.selection.stroke = Stroke::new(1.0_f32, palette::border_crimson());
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
        .fill(palette::card())
        .stroke(Stroke::new(1.0_f32, palette::border()))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
}

fn card_frame_scroll() -> egui::Frame {
    egui::Frame::NONE
        .fill(palette::card())
        .stroke(Stroke::new(1.0_f32, palette::border()))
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
        .fill(palette::card_hero())
        .stroke(Stroke::new(1.0_f32, palette::border_crimson()))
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

fn smooth_anim_f32(ctx: &egui::Context, id: egui::Id, target: f32, speed: f32) -> f32 {
    let cur = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(target);
    let next = if (target - cur).abs() <= 0.2 {
        target
    } else {
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        let alpha = 1.0 - (-dt * speed).exp();
        let v = cur + (target - cur) * alpha;
        ctx.request_repaint();
        v
    };
    ctx.data_mut(|d| d.insert_temp(id, next));
    next
}

/// Staggered wave fade-in for blocks and list rows matching "Мои герои".
fn stagger_reveal<R>(
    ui: &mut egui::Ui,
    anim_elapsed: f32,
    idx: usize,
    step_delay: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let delay = (idx as f32 * step_delay).min(0.22);
    let raw_t = ((anim_elapsed - delay) / 0.22).clamp(0.0, 1.0);
    if raw_t < 1.0 {
        ui.ctx().request_repaint();
    }
    let ease = 1.0 - (1.0 - raw_t).powi(3);
    ui.scope(|ui| {
        ui.multiply_opacity(ease);
        add_contents(ui)
    })
    .inner
}

/// Shared unified hover/active/press color interpolation from "Мои герои".
fn capsule_palette_anim(
    ctx: &egui::Context,
    anim_id: egui::Id,
    active: bool,
    was_hov: bool,
    was_prs: bool,
) -> (Color32, Color32, Color32, Color32) {
    let act_t = smooth_anim_t(ctx, anim_id.with("a"), active, 16.0);
    let hov_t = smooth_anim_t(ctx, anim_id.with("h"), was_hov, 18.0);
    let prs_t = smooth_anim_t(ctx, anim_id.with("p"), was_prs, 24.0);

    let hov_fill = blend_color(palette::hover(), palette::toggle_on_bg(), 0.25);
    let fill = blend_color(
        blend_color(
            blend_color(palette::card_alt(), hov_fill, hov_t),
            palette::toggle_on_bg(),
            act_t,
        ),
        palette::press(),
        prs_t * 0.65,
    );
    let hov_border = blend_color(palette::subtle(), palette::crimson(), 0.58);
    let border = blend_color(
        blend_color(palette::border(), hov_border, hov_t),
        palette::crimson(),
        act_t.max(prs_t),
    );
    let txt_col = blend_color(
        blend_color(palette::muted(), palette::text(), hov_t * 0.85),
        palette::text(),
        act_t.max(prs_t),
    );
    let icon_col = blend_color(
        blend_color(
            blend_color(palette::muted(), palette::text(), 0.28),
            palette::text(),
            hov_t * 0.7,
        ),
        palette::crimson(),
        act_t.max(prs_t * 0.5),
    );
    (fill, border, txt_col, icon_col)
}

fn pts_setting_card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(palette::card())
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(14, 12))
}

fn pts_setting_icon_badge(ui: &mut egui::Ui, kind: SettingIcon, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
    let bg = if active {
        palette::toggle_on_bg()
    } else {
        palette::card_alt()
    };
    let fg = if active {
        palette::crimson()
    } else {
        blend_color(palette::muted(), palette::text(), 0.28)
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
                                .color(palette::text()),
                        )
                        .truncate(),
                    );
                    if let Some(sub) = subtitle {
                        ui.add(
                            egui::Label::new(RichText::new(sub).size(11.0).color(palette::muted()))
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
                            .color(palette::text()),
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
                        .color(palette::text()),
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
            ui.label(RichText::new(text).size(11.8).color(palette::text()));
        },
    );
}

fn animated_rounded_choice_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let anim_id = ui.make_persistent_id(("round_choice_btn", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let (fill, border, txt_col, _) =
        capsule_palette_anim(ui.ctx(), anim_id, false, was_hov, was_prs);
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).font(heading_font(12.2)).color(txt_col))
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

fn unified_capsule_button_core(
    ui: &mut egui::Ui,
    anim_id: egui::Id,
    label: &str,
    active: bool,
    icon_sz: f32,
    compact: bool,
    draw_icon: Option<&dyn Fn(&egui::Painter, egui::Pos2, Color32, Color32)>,
) -> egui::Response {
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let (fill, border, txt_col, icon_col) =
        capsule_palette_anim(ui.ctx(), anim_id, active, was_hov, was_prs);

    let (margin, gap, font_sz) = if compact {
        (egui::Margin::symmetric(8, 4), 4.0_f32, 11.3_f32)
    } else {
        (egui::Margin::symmetric(12, 6), 6.0_f32, 12.2_f32)
    };
    let resp = egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                if let Some(cb) = draw_icon {
                    let (ir, _) =
                        ui.allocate_exact_size(Vec2::splat(icon_sz), egui::Sense::hover());
                    cb(ui.painter(), ir.center(), icon_col, fill);
                }
                ui.label(RichText::new(label).font(heading_font(font_sz)).color(txt_col));
            });
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    resp
}

fn unified_capsule_button(
    ui: &mut egui::Ui,
    anim_id: egui::Id,
    label: &str,
    active: bool,
    icon_sz: f32,
    draw_icon: impl Fn(&egui::Painter, egui::Pos2, Color32, Color32),
) -> egui::Response {
    unified_capsule_button_core(ui, anim_id, label, active, icon_sz, false, Some(&draw_icon))
}

fn unified_capsule_button_compact(
    ui: &mut egui::Ui,
    anim_id: egui::Id,
    label: &str,
    active: bool,
    icon_sz: f32,
    draw_icon: impl Fn(&egui::Painter, egui::Pos2, Color32, Color32),
) -> egui::Response {
    unified_capsule_button_core(ui, anim_id, label, active, icon_sz, true, Some(&draw_icon))
}

fn unified_capsule_button_text(
    ui: &mut egui::Ui,
    anim_id: egui::Id,
    label: &str,
    active: bool,
) -> egui::Response {
    unified_capsule_button_core(ui, anim_id, label, active, 0.0, false, None)
}

fn pill_button(ui: &mut egui::Ui, text: &str, active: bool) -> egui::Response {
    let anim_id = ui.make_persistent_id(("pill_btn", text));
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let (fill, border_col, color, _) =
        capsule_palette_anim(ui.ctx(), anim_id, active, was_hov, was_prs);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 24.0);
    let h = 28.0 - prs_t * 1.0;
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).font(heading_font(11.6)).color(color))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border_col))
                .corner_radius(CornerRadius::same(16))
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
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov, 18.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs, 24.0);

    let (sec_fill, sec_border, sec_txt, _) =
        capsule_palette_anim(ui.ctx(), anim_id.with("sec"), false, was_hov, was_prs);
    let pri_fill = blend_color(
        blend_color(palette::crimson(), palette::accent_hover(), hov_t),
        palette::accent_press(),
        prs_t,
    );
    let fill = blend_color(sec_fill, pri_fill, pri_t);
    let border_col = blend_color(sec_border, palette::crimson(), pri_t.max(prs_t * 0.7));
    let txt_col = blend_color(sec_txt, Color32::WHITE, pri_t);
    let h = 30.0 - prs_t * 1.0;
    let resp = ui
        .add(
            egui::Button::new(RichText::new(text).font(heading_font(12.0)).color(txt_col))
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, border_col))
                .corner_radius(CornerRadius::same(16))
                .min_size(Vec2::new(0.0, h))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));
    resp
}

fn format_unix_ts_msk(unix_ts: u64) -> String {
    if unix_ts == 0 {
        return "—".to_string();
    }
    let msk = unix_ts.saturating_add(3 * 3600);
    let secs_day = msk % 86_400;
    let hour = secs_day / 3600;
    let min = (secs_day % 3600) / 60;
    let z = (msk / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{d:02}.{m:02} {hour:02}:{min:02}")
}

fn format_days_ru(days: u32) -> String {
    let rem100 = days % 100;
    let rem10 = days % 10;
    let unit = if (11..=14).contains(&rem100) {
        "дней"
    } else {
        match rem10 {
            1 => "день",
            2..=4 => "дня",
            _ => "дней",
        }
    };
    format!("{days} {unit}")
}

fn draw_top_accent_line(painter: &egui::Painter, rect: egui::Rect, accent: Color32) {
    let left = rect.left() + 14.0;
    let right = rect.right() - 14.0;
    if right <= left + 4.0 {
        return;
    }
    let y = rect.top() + 1.2;
    let segs = 28usize;
    let w = (right - left) / segs as f32;
    for i in 0..segs {
        let t = (i as f32 + 0.5) / segs as f32;
        let falloff = (t * std::f32::consts::PI).sin().powf(1.35);
        let alpha = (230.0 * falloff).round().clamp(0.0, 255.0) as u8;
        let col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
        let x0 = left + i as f32 * w;
        painter.line_segment(
            [egui::pos2(x0, y), egui::pos2(x0 + w + 0.5, y)],
            Stroke::new(2.0_f32, col),
        );
    }
}

fn draw_pill_badge(
    ui: &mut egui::Ui,
    text: &str,
    text_col: Color32,
    fill: Color32,
    border: Color32,
) {
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(heading_font(11.5))
                        .color(text_col),
                )
                .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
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
    None,
    Dot(Color32),
}

fn header_buy_sub_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let font_id = heading_font(12.0);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font_id, Color32::WHITE));
    let pad_x = 14.0;
    let w = pad_x * 2.0 + galley.size().x;
    let h = 29.0;

    let anim_id = ui.make_persistent_id(("hdr_buy_sub", text));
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
        blend_color(palette::crimson(), palette::accent_hover(), hov_t),
        palette::accent_press(),
        prs_t,
    );
    let draw_rect = rect.shrink2(Vec2::new(0.0, prs_t * 0.5));
    let p = ui.painter();
    p.rect_filled(draw_rect, CornerRadius::same(9), fill);
    let text_pos = egui::pos2(
        draw_rect.center().x - galley.size().x * 0.5,
        draw_rect.center().y - galley.size().y * 0.5 - 0.5,
    );
    p.galley(text_pos, galley, Color32::WHITE);
    resp
}

fn header_capsule_pill(
    ui: &mut egui::Ui,
    text: &str,
    kind: HeaderPillKind,
) -> egui::Response {
    let font_id = heading_font(11.8);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font_id, palette::text()));
    let (icon_w, gap) = match kind {
        HeaderPillKind::None => (0.0, 0.0),
        HeaderPillKind::Dot(_) => (10.0, 7.0),
    };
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
            palette::pill_bg(),
            palette::pill_hover(),
            hov_t,
        ),
        palette::pill_press(),
        prs_t,
    );
    let stroke_col = blend_color(
        palette::pill_border(),
        palette::subtle(),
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
        HeaderPillKind::None => {}
        HeaderPillKind::Dot(c) => {
            p.circle_filled(ic_center, 3.6, c);
        }
    }

    let text_pos = egui::pos2(
        rect.left() + pad_x + icon_w + gap,
        rect.center().y - galley.size().y * 0.5 - 0.5,
    );
    p.galley(text_pos, galley, palette::text());
    resp
}

fn header_update_pill(ui: &mut egui::Ui, text: &str, spinning: bool) -> egui::Response {
    let font_id = heading_font(12.2);
    let anim_id = ui.make_persistent_id("hdr_update_cta");
    let (was_hov, was_prs) = ui
        .ctx()
        .data(|d| d.get_temp::<(bool, bool)>(anim_id).unwrap_or((false, false)));
    let hov_t = smooth_anim_t(ui.ctx(), anim_id.with("h"), was_hov && !spinning, 20.0);
    let prs_t = smooth_anim_t(ui.ctx(), anim_id.with("p"), was_prs && !spinning, 26.0);

    let fill = blend_color(
        blend_color(palette::crimson(), palette::accent_hover(), hov_t),
        palette::accent_press(),
        prs_t,
    );
    let fg = contrast_fg_on(fill);
    let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font_id, fg));

    let pad_x = 13.0;
    let icon_sz = 13.0;
    let gap = 7.0;
    let w = pad_x * 2.0 + icon_sz + gap + galley.size().x;
    let h = 29.0;

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::click());
    let resp = resp.on_hover_cursor(if spinning {
        egui::CursorIcon::Default
    } else {
        egui::CursorIcon::PointingHand
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(anim_id, (resp.hovered(), resp.is_pointer_button_down_on())));

    let draw_rect = rect.shrink2(Vec2::new(0.0, prs_t * 0.5));
    let p = ui.painter();
    p.rect_filled(draw_rect, CornerRadius::same(15), fill);

    let ic = egui::pos2(draw_rect.left() + pad_x + icon_sz * 0.5, draw_rect.center().y);
    let spin_ang = if spinning {
        ui.ctx().request_repaint_after(Duration::from_millis(24));
        (ui.input(|i| i.time) as f32) * 3.6
    } else {
        hov_t * 0.65
    };
    let r = 5.2_f32;
    let stroke = Stroke::new(1.5_f32, fg);
    for base in [spin_ang, spin_ang + std::f32::consts::PI] {
        let steps = 8usize;
        let arc_span = 2.1_f32;
        let mut pts = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let a = base + (s as f32 / steps as f32) * arc_span;
            pts.push(egui::pos2(ic.x + r * a.cos(), ic.y + r * a.sin()));
        }
        p.add(egui::Shape::line(pts.clone(), stroke));
        let tip_a = base + arc_span;
        let tip = egui::pos2(ic.x + r * tip_a.cos(), ic.y + r * tip_a.sin());
        let tx = -tip_a.sin();
        let ty = tip_a.cos();
        let nx = tip_a.cos();
        let ny = tip_a.sin();
        p.line_segment(
            [tip, egui::pos2(tip.x - tx * 2.8 + nx * 1.4, tip.y - ty * 2.8 + ny * 1.4)],
            stroke,
        );
        p.line_segment(
            [tip, egui::pos2(tip.x - tx * 2.8 - nx * 1.9, tip.y - ty * 2.8 - ny * 1.9)],
            stroke,
        );
    }

    let text_offset = if galley.mesh_bounds.is_positive() {
        galley.mesh_bounds.center().y
    } else {
        galley.size().y * 0.5
    };
    let text_pos = egui::pos2(
        draw_rect.left() + pad_x + icon_sz + gap,
        draw_rect.center().y - text_offset,
    );
    p.galley(text_pos, galley, fg);
    resp
}

fn header_theme_dropdown_button(
    ui: &mut egui::Ui,
    theme: AppTheme,
    open: bool,
) -> egui::Response {
    let text = format!("Тема: {}", theme.label());
    let font_id = heading_font(11.8);
    let galley = ui.fonts(|f| f.layout_no_wrap(text, font_id, palette::text()));
    let chev_w = 10.0_f32;
    let gap = 7.0_f32;
    let pad_x = 12.0_f32;
    let w = pad_x * 2.0 + galley.size().x + gap + chev_w;
    let h = 29.0_f32;

    let anim_id = ui.make_persistent_id("hdr_theme_dropdown_btn");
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
        blend_color(palette::pill_bg(), palette::pill_hover(), hov_t.max(if open { 0.85 } else { 0.0 })),
        palette::pill_press(),
        prs_t,
    );
    let stroke_col = if open {
        palette::crimson()
    } else {
        blend_color(palette::pill_border(), palette::subtle(), hov_t)
    };
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(15),
        fill,
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );

    let text_pos = egui::pos2(
        rect.left() + pad_x,
        rect.center().y - galley.size().y * 0.5 - 0.5,
    );
    p.galley(text_pos, galley, palette::text());

    let chev_c = egui::pos2(rect.right() - pad_x - chev_w * 0.5 + 1.0, rect.center().y);
    draw_chevron_icon(p, chev_c, true, palette::muted());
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

    let ic_col = blend_color(
        palette::muted(),
        if minimize {
            palette::text()
        } else {
            palette::red()
        },
        hov_t.max(prs_t),
    );
    draw_window_control_icon(ui.painter(), rect.center(), minimize, ic_col);
    resp
}

fn render_theme_dropdown_controls(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    current_theme: AppTheme,
    theme_menu_open: &mut bool,
    area_salt: &str,
) -> (egui::Response, Option<AppTheme>) {
    let theme_resp = header_theme_dropdown_button(ui, current_theme, *theme_menu_open);
    if theme_resp.clicked() {
        *theme_menu_open = !*theme_menu_open;
    }

    let mut selected_theme: Option<AppTheme> = None;
    let menu_vis_t = smooth_anim_t(
        ctx,
        ui.make_persistent_id(("app_theme_menu_vis", area_salt)),
        *theme_menu_open,
        18.0,
    );
    if *theme_menu_open || menu_vis_t > 0.01 {
        let menu_w = 158.0_f32;
        let menu_pos = egui::pos2(
            (theme_resp.rect.right() - menu_w).max(8.0),
            theme_resp.rect.bottom() + 6.0 - (1.0 - menu_vis_t) * 6.0,
        );
        let area_resp = egui::Area::new(egui::Id::new(("app_theme_dropdown", area_salt)))
            .order(egui::Order::Foreground)
            .fixed_pos(menu_pos)
            .show(ctx, |ui| {
                ui.multiply_opacity(menu_vis_t);
                egui::Frame::NONE
                    .fill(palette::card())
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(11))
                    .inner_margin(egui::Margin::same(6))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            (96.0 * menu_vis_t).round() as u8,
                        ),
                    })
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 12.0);
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for &theme in &AppTheme::ALL {
                            let active = current_theme == theme;
                            let rw = ui.available_width();
                            let (rr, rresp) = ui.allocate_exact_size(
                                Vec2::new(rw, 30.0),
                                egui::Sense::click(),
                            );
                            let rresp = rresp.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let row_id = ui.make_persistent_id(("theme_menu_row", area_salt, theme as u8));
                            let (was_hov, _) = ui
                                .ctx()
                                .data(|d| d.get_temp::<(bool, bool)>(row_id).unwrap_or((false, false)));
                            let hov_t = smooth_anim_t(ui.ctx(), row_id.with("h"), was_hov, 20.0);
                            let act_t = smooth_anim_t(ui.ctx(), row_id.with("a"), active, 18.0);
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    row_id,
                                    (rresp.hovered(), rresp.is_pointer_button_down_on()),
                                );
                            });
                            let fill = blend_color(
                                blend_color(Color32::TRANSPARENT, palette::hover(), hov_t),
                                palette::card_hero(),
                                act_t,
                            );
                            if fill.a() > 2 {
                                ui.painter().rect_filled(rr, CornerRadius::same(7), fill);
                            }
                            if act_t > 0.02 {
                                ui.painter().rect_stroke(
                                    rr,
                                    CornerRadius::same(7),
                                    Stroke::new(
                                        1.0_f32,
                                        palette::border_crimson().gamma_multiply(act_t),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let p = ui.painter();
                            let txt_col = blend_color(palette::muted(), palette::text(), hov_t.max(act_t));
                            let galley = p.layout_no_wrap(
                                theme.label().to_string(),
                                heading_font(12.2),
                                txt_col,
                            );
                            p.galley(
                                egui::pos2(rr.left() + 12.0, rr.center().y - galley.size().y * 0.5),
                                galley,
                                txt_col,
                            );
                            if act_t > 0.05 {
                                let ck = Stroke::new(1.6_f32, palette::crimson().gamma_multiply(act_t));
                                let cx = rr.right() - 14.0;
                                let cy = rr.center().y;
                                p.line_segment(
                                    [egui::pos2(cx - 4.0, cy + 0.3), egui::pos2(cx - 1.2, cy + 3.2)],
                                    ck,
                                );
                                p.line_segment(
                                    [egui::pos2(cx - 1.2, cy + 3.2), egui::pos2(cx + 4.2, cy - 3.0)],
                                    ck,
                                );
                            }
                            if *theme_menu_open && rresp.clicked() {
                                selected_theme = Some(theme);
                            }
                        }
                    });
            });

        if *theme_menu_open
            && selected_theme.is_none()
            && ctx.input(|i| i.pointer.any_click())
            && !theme_resp.clicked()
        {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(pos) {
                    *theme_menu_open = false;
                }
            }
        }
    }
    (theme_resp, selected_theme)
}

fn auth_input_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    value: &mut String,
    hint: &str,
    is_password: bool,
    show_password: Option<&mut bool>,
    auto_focus: bool,
    max_chars: usize,
) -> (egui::Response, bool) {
    if !label.is_empty() {
        ui.label(
            RichText::new(label)
                .font(heading_font(12.2))
                .color(palette::muted()),
        );
        ui.add_space(4.0);
    }

    let te_id = ui.make_persistent_id(("auth_input", id_salt));
    let w = ui.available_width();
    let (box_rect, box_resp) =
        ui.allocate_exact_size(Vec2::new(w, 40.0), egui::Sense::click());
    let has_focus = ui.ctx().memory(|m| m.has_focus(te_id));
    let hovered = box_resp.hovered();
    let focus_t = smooth_anim_t(ui.ctx(), te_id.with("focus_anim"), has_focus, 18.0);
    let hover_t = smooth_anim_t(ui.ctx(), te_id.with("hover_anim"), hovered, 20.0);

    let fill = blend_color(
        palette::card_alt(),
        palette::hover(),
        hover_t * (1.0 - focus_t * 0.55),
    );
    let border_col = blend_color(
        blend_color(palette::border(), palette::subtle(), hover_t),
        palette::crimson(),
        focus_t,
    );

    if focus_t > 0.02 {
        ui.painter().rect_stroke(
            box_rect.expand(1.5 * focus_t),
            CornerRadius::same(10),
            Stroke::new(2.0 * focus_t, palette::crimson().gamma_multiply(0.32 * focus_t)),
            egui::StrokeKind::Outside,
        );
    }
    ui.painter().rect(
        box_rect,
        CornerRadius::same(9),
        fill,
        Stroke::new(1.0_f32 + 0.25 * focus_t, border_col),
        egui::StrokeKind::Inside,
    );

    let revealed = show_password.as_ref().map(|s| **s).unwrap_or(false);
    let right_pad = if is_password { 36.0 } else { 12.0 };
    let inner_rect = egui::Rect::from_min_max(
        egui::pos2(box_rect.left() + 12.0, box_rect.top() + 5.0),
        egui::pos2(box_rect.right() - right_pad, box_rect.bottom() - 5.0),
    );
    let mut inner_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let te_resp = inner_ui.add(
        egui::TextEdit::singleline(value)
            .id(te_id)
            .password(is_password && !revealed)
            .frame(false)
            .char_limit(max_chars)
            .font(FontId::proportional(13.5))
            .desired_width(inner_rect.width())
            .text_color(palette::text())
            .hint_text(RichText::new(hint).size(12.5).color(palette::subtle())),
    );
    if auto_focus {
        te_resp.request_focus();
    }

    let mut toggled_eye = false;
    if let Some(show_flag) = show_password {
        let eye_rect = egui::Rect::from_center_size(
            egui::pos2(box_rect.right() - 19.0, box_rect.center().y),
            Vec2::splat(26.0),
        );
        let eye_id = ui.make_persistent_id(("auth_eye", id_salt));
        let eye_resp = ui
            .interact(eye_rect, eye_id, egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let eye_hov = smooth_anim_t(ui.ctx(), eye_id.with("h"), eye_resp.hovered(), 20.0);
        let eye_col = blend_color(palette::muted(), palette::text(), eye_hov);
        draw_eye_icon(ui.painter(), eye_rect.center(), *show_flag, eye_col);
        if eye_resp.clicked() {
            *show_flag = !*show_flag;
            toggled_eye = true;
            ui.ctx().memory_mut(|m| m.request_focus(te_id));
        }
    }

    if box_resp.clicked() && !toggled_eye {
        ui.ctx().memory_mut(|m| m.request_focus(te_id));
    }

    let pressed_enter =
        (has_focus || te_resp.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
    (te_resp, pressed_enter)
}

fn draw_radial_glow(
    painter: &egui::Painter,
    center: egui::Pos2,
    glow_col: Color32,
    r_mid: f32,
    r_outer: f32,
    a_center: u8,
    a_mid: u8,
) {
    let mut glow_mesh = egui::epaint::Mesh::default();
    let segs = 48usize;
    let c_center = Color32::from_rgba_unmultiplied(glow_col.r(), glow_col.g(), glow_col.b(), a_center);
    let c_mid = Color32::from_rgba_unmultiplied(glow_col.r(), glow_col.g(), glow_col.b(), a_mid);
    let c_edge = Color32::from_rgba_unmultiplied(glow_col.r(), glow_col.g(), glow_col.b(), 0);
    glow_mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: egui::Pos2::ZERO,
        color: c_center,
    });
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        glow_mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(center.x + c * r_mid, center.y + s * r_mid),
            uv: egui::Pos2::ZERO,
            color: c_mid,
        });
    }
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        glow_mesh.vertices.push(egui::epaint::Vertex {
            pos: egui::pos2(center.x + c * r_outer, center.y + s * r_outer),
            uv: egui::Pos2::ZERO,
            color: c_edge,
        });
    }
    for i in 0..segs {
        let next = (i + 1) % segs;
        let m0 = 1 + i as u32;
        let m1 = 1 + next as u32;
        let o0 = 1 + segs as u32 + i as u32;
        let o1 = 1 + segs as u32 + next as u32;
        glow_mesh.indices.extend_from_slice(&[0, m0, m1, m0, o0, o1, m0, o1, m1]);
    }
    painter.add(egui::Shape::mesh(glow_mesh));
}

fn render_minimal_brand_top_bar(ctx: &egui::Context, id_prefix: &str) {
    egui::TopBottomPanel::top(format!("{id_prefix}_top_bar"))
        .exact_height(50.0)
        .frame(
            egui::Frame::NONE
                .fill(palette::sidebar_bg())
                .stroke(Stroke::new(1.0_f32, palette::border()))
                .inner_margin(egui::Margin::symmetric(16, 10)),
        )
        .show(ctx, |ui| {
            let drag_zone = ui.max_rect().expand2(Vec2::new(16.0, 10.0));
            let mut buttons_left = drag_zone.right();

            ui.horizontal_centered(|ui| {
                ui.label(
                    RichText::new("DotaBooster")
                        .font(heading_font(16.0))
                        .color(palette::text()),
                );
                ui.label(
                    RichText::new(format!("v{APP_VERSION}"))
                        .size(11.0)
                        .color(palette::subtle()),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if header_window_ctrl_button(ui, &format!("{id_prefix}_hdr_close"), false).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    let min_resp = header_window_ctrl_button(ui, &format!("{id_prefix}_hdr_min"), true);
                    buttons_left = min_resp.rect.left();
                    if min_resp.clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                });
            });

            let drag_strip = egui::Rect::from_min_max(
                drag_zone.left_top(),
                egui::pos2((buttons_left - 6.0).max(drag_zone.left()), drag_zone.bottom()),
            );
            if drag_strip.width() > 20.0 {
                let drag_resp = ui.interact(
                    drag_strip,
                    ui.id().with((id_prefix, "header_drag_bg")),
                    egui::Sense::drag(),
                );
                if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }
        });
}

fn render_login_window(ctx: &egui::Context, login: &mut LoginState) {
    let busy = login.pending_auth.is_some();

    render_minimal_brand_top_bar(ctx, "login");

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(palette::bg()))
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            let center = panel_rect.center();
            let now_t = ui.input(|i| i.time) as f32;
            let mode_elapsed = login.mode_anim_at.elapsed().as_secs_f32();
            ui.ctx().request_repaint_after(Duration::from_millis(24));

            // Breathing continuous radial glow behind the centered auth card in 1300x800 space
            let glow_col = palette::crimson();
            let breath = (now_t * 1.4).sin() * 0.5 + 0.5;
            draw_radial_glow(
                ui.painter(),
                center,
                glow_col,
                175.0_f32 + 18.0 * breath,
                420.0_f32 + 28.0 * breath,
                (24.0 + 10.0 * breath).round() as u8,
                (8.0 + 4.0 * breath).round() as u8,
            );

            let card_w = 420.0_f32;
            let target_card_h = match login.mode {
                AuthScreenMode::Login => 342.0_f32,
                AuthScreenMode::Register => 460.0_f32,
            };
            let card_h = smooth_anim_f32(ui.ctx(), ui.make_persistent_id("auth_card_h"), target_card_h, 14.0);
            let card_enter_t = (mode_elapsed / 0.24).clamp(0.0, 1.0);
            let card_ease = 1.0 - (1.0 - card_enter_t).powi(3);
            let y_lift = (1.0 - card_ease) * 8.0;
            let anim_center = egui::pos2(center.x, center.y + y_lift);

            let card_rect = egui::Rect::from_center_size(anim_center, Vec2::new(card_w, card_h));
            ui.painter().rect_stroke(
                card_rect.expand(1.0),
                CornerRadius::same(15),
                Stroke::new(1.0_f32, glow_col.gamma_multiply(0.14 + 0.08 * breath)),
                egui::StrokeKind::Outside,
            );
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                ui.set_clip_rect(card_rect);
                egui::Frame::NONE
                    .fill(palette::card())
                    .stroke(Stroke::new(1.0_f32, palette::border().gamma_multiply(0.65)))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(egui::Margin::symmetric(28, 24))
                    .show(ui, |ui| {
                        let inner_w = card_w - 56.0;
                        let inner_h = (card_h - 48.0).max(80.0);
                        ui.set_width(inner_w);
                        ui.set_height(inner_h);

                        ui.allocate_ui_with_layout(
                            Vec2::new(inner_w, inner_h),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.set_width(inner_w);
                                ui.spacing_mut().item_spacing.y = 0.0;

                                let heading_txt = match login.mode {
                                    AuthScreenMode::Login => "Вход",
                                    AuthScreenMode::Register => "Регистрация",
                                };
                                stagger_reveal(ui, mode_elapsed, 0, 0.04, |ui| {
                                    ui.label(
                                        RichText::new(heading_txt)
                                            .font(heading_font(22.0))
                                            .color(palette::text()),
                                    );
                                });
                                ui.add_space(16.0);

                                let mut submit_now = false;
                                let auto_focus_user = login.focus_user_once;
                                let auto_focus_pass = login.focus_password_once;
                                login.focus_user_once = false;
                                login.focus_password_once = false;

                                let target_inputs_h = match login.mode {
                                    AuthScreenMode::Login => 132.0,
                                    AuthScreenMode::Register => 256.0,
                                };
                                let inputs_h = smooth_anim_f32(
                                    ui.ctx(),
                                    ui.make_persistent_id("auth_inputs_h"),
                                    target_inputs_h,
                                    14.0,
                                );
                                ui.allocate_ui_with_layout(
                                    Vec2::new(inner_w, inputs_h),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(inner_w);
                                        ui.spacing_mut().item_spacing.y = 0.0;

                                        let mut focus_email = false;
                                        let mut focus_pass = auto_focus_pass;
                                        let mut focus_confirm = false;

                                        let user_max = if login.mode == AuthScreenMode::Login {
                                            120
                                        } else {
                                            24
                                        };
                                        let (_, enter_user) = stagger_reveal(ui, mode_elapsed, 1, 0.04, |ui| {
                                            auth_input_field(
                                                ui,
                                                if login.mode == AuthScreenMode::Login {
                                                    "login_username"
                                                } else {
                                                    "reg_username"
                                                },
                                                "Логин",
                                                &mut login.username,
                                                "Введите логин",
                                                false,
                                                None,
                                                auto_focus_user,
                                                user_max,
                                            )
                                        });
                                        if enter_user {
                                            match login.mode {
                                                AuthScreenMode::Login => {
                                                    if login.password.is_empty() {
                                                        focus_pass = true;
                                                    } else {
                                                        submit_now = true;
                                                    }
                                                }
                                                AuthScreenMode::Register => {
                                                    focus_email = true;
                                                }
                                            }
                                        }

                                        if login.mode == AuthScreenMode::Register {
                                            ui.add_space(10.0);
                                            let (email_resp, enter_email) = stagger_reveal(ui, mode_elapsed, 2, 0.04, |ui| {
                                                auth_input_field(
                                                    ui,
                                                    "reg_email",
                                                    "Почта",
                                                    &mut login.email,
                                                    "Введите почту",
                                                    false,
                                                    None,
                                                    false,
                                                    120,
                                                )
                                            });
                                            if focus_email {
                                                email_resp.request_focus();
                                            }
                                            if enter_email {
                                                focus_pass = true;
                                            }
                                        }

                                        ui.add_space(10.0);
                                        let pass_step = if login.mode == AuthScreenMode::Login { 2 } else { 3 };
                                        let (pass_resp, enter_pass) = stagger_reveal(ui, mode_elapsed, pass_step, 0.04, |ui| {
                                            auth_input_field(
                                                ui,
                                                if login.mode == AuthScreenMode::Login {
                                                    "login_password"
                                                } else {
                                                    "reg_password"
                                                },
                                                "Пароль",
                                                &mut login.password,
                                                if login.mode == AuthScreenMode::Login {
                                                    "Введите пароль"
                                                } else {
                                                    "Минимум 6 символов"
                                                },
                                                true,
                                                Some(&mut login.show_password),
                                                false,
                                                64,
                                            )
                                        });
                                        if focus_pass {
                                            pass_resp.request_focus();
                                        }
                                        if enter_pass {
                                            match login.mode {
                                                AuthScreenMode::Login => submit_now = true,
                                                AuthScreenMode::Register => focus_confirm = true,
                                            }
                                        }

                                        if login.mode == AuthScreenMode::Register {
                                            ui.add_space(10.0);
                                            let (confirm_resp, enter_confirm) = stagger_reveal(ui, mode_elapsed, 4, 0.04, |ui| {
                                                auth_input_field(
                                                    ui,
                                                    "reg_confirm_password",
                                                    "",
                                                    &mut login.confirm_password,
                                                    "Повторите пароль",
                                                    true,
                                                    Some(&mut login.show_confirm_password),
                                                    false,
                                                    64,
                                                )
                                            });
                                            if focus_confirm {
                                                confirm_resp.request_focus();
                                            }
                                            if enter_confirm {
                                                submit_now = true;
                                            }
                                        }
                                    },
                                );

                                ui.add_space(16.0);

                                let cta_id = ui.make_persistent_id(("auth_submit_cta", login.mode as u8));
                                let (was_hov, was_prs) = ui.ctx().data(|d| {
                                    d.get_temp::<(bool, bool)>(cta_id).unwrap_or((false, false))
                                });
                                let hov_t = smooth_anim_t(ui.ctx(), cta_id.with("h"), was_hov && !busy, 20.0);
                                let prs_t = smooth_anim_t(ui.ctx(), cta_id.with("p"), was_prs && !busy, 26.0);
                                let cta_fill = if busy {
                                    palette::card_alt()
                                } else {
                                    blend_color(
                                        blend_color(palette::crimson(), palette::accent_hover(), hov_t),
                                        palette::accent_press(),
                                        prs_t,
                                    )
                                };
                                let dot_step = ((now_t * 3.0) as usize) % 4;
                                let dots = &"... "[..dot_step.min(3)];
                                let cta_lbl_owned;
                                let cta_lbl: &str = match (login.mode, busy) {
                                    (AuthScreenMode::Login, true) => {
                                        cta_lbl_owned = format!("Проверка{dots}");
                                        &cta_lbl_owned
                                    }
                                    (AuthScreenMode::Login, false) => "Войти",
                                    (AuthScreenMode::Register, true) => {
                                        cta_lbl_owned = format!("Создание{dots}");
                                        &cta_lbl_owned
                                    }
                                    (AuthScreenMode::Register, false) => "Создать аккаунт",
                                };
                                let btn_step = if login.mode == AuthScreenMode::Login { 3 } else { 5 };
                                let cta_resp = stagger_reveal(ui, mode_elapsed, btn_step, 0.04, |ui| {
                                    let resp = ui
                                        .add_enabled(
                                            !busy,
                                            egui::Button::new(
                                                RichText::new(cta_lbl)
                                                    .font(heading_font(13.8))
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(cta_fill)
                                            .stroke(Stroke::new(1.0_f32, palette::crimson()))
                                            .corner_radius(CornerRadius::same(10))
                                            .min_size(Vec2::new(inner_w, 40.0)),
                                        )
                                        .on_hover_cursor(if busy {
                                            egui::CursorIcon::Default
                                        } else {
                                            egui::CursorIcon::PointingHand
                                        });
                                    if hov_t > 0.02 {
                                        ui.painter().rect_stroke(
                                            resp.rect.expand(2.5 * hov_t),
                                            CornerRadius::same(12),
                                            Stroke::new(2.0 * hov_t, palette::crimson().gamma_multiply(0.32 * hov_t)),
                                            egui::StrokeKind::Outside,
                                        );
                                    }
                                    resp
                                });
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        cta_id,
                                        (cta_resp.hovered(), cta_resp.is_pointer_button_down_on()),
                                    )
                                });
                                if cta_resp.clicked() || submit_now {
                                    match login.mode {
                                        AuthScreenMode::Login => login.start_login(ctx),
                                        AuthScreenMode::Register => login.start_register(ctx),
                                    }
                                }

                                ui.add_space(10.0);
                                let sec_id = ui.make_persistent_id(("auth_switch_btn", login.mode as u8));
                                let (r_hov, _r_prs) = ui.ctx().data(|d| {
                                    d.get_temp::<(bool, bool)>(sec_id).unwrap_or((false, false))
                                });
                                let rh = smooth_anim_t(ui.ctx(), sec_id.with("h"), r_hov && !busy, 20.0);
                                let sec_text = blend_color(
                                    Color32::from_rgb(206, 210, 222),
                                    Color32::WHITE,
                                    rh,
                                );
                                let sec_lbl = match login.mode {
                                    AuthScreenMode::Login => "Регистрация",
                                    AuthScreenMode::Register => "← Назад",
                                };
                                let sec_resp = stagger_reveal(ui, mode_elapsed, btn_step + 1, 0.04, |ui| {
                                    let resp = ui
                                        .add_enabled(
                                            !busy,
                                            egui::Button::new(
                                                RichText::new(sec_lbl)
                                                    .font(heading_font(13.8))
                                                    .color(sec_text),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(10))
                                            .min_size(Vec2::new(inner_w, 36.0)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if rh > 0.03 {
                                        let half_u = 42.0 * rh;
                                        let uy = resp.rect.bottom() - 6.0;
                                        let ucx = resp.rect.center().x;
                                        ui.painter().line_segment(
                                            [egui::pos2(ucx - half_u, uy), egui::pos2(ucx + half_u, uy)],
                                            Stroke::new(1.5_f32, palette::crimson().gamma_multiply(0.85 * rh)),
                                        );
                                    }
                                    resp
                                });
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        sec_id,
                                        (sec_resp.hovered(), sec_resp.is_pointer_button_down_on()),
                                    )
                                });
                                if sec_resp.clicked() {
                                    match login.mode {
                                        AuthScreenMode::Login => {
                                            login.switch_mode(AuthScreenMode::Register);
                                        }
                                        AuthScreenMode::Register => {
                                            login.switch_mode(AuthScreenMode::Login);
                                        }
                                    }
                                }
                            },
                        );
                    });
            });

            render_login_top_toast(ctx, panel_rect, login);
        });

    let outline = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("login_window_borderless_outline"),
    ));
    outline.rect_stroke(
        ctx.screen_rect(),
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, palette::border()),
        egui::StrokeKind::Inside,
    );
}

impl DotaBusterApp {
    fn render_updating_screen(&mut self, ctx: &egui::Context) {
        if !self.mini_mode {
            render_minimal_brand_top_bar(ctx, "updating");
        }
        let elapsed = self
            .updating_started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.25);
        let fade_in = (elapsed / 0.22).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - fade_in).powi(3);
        let now_t = ctx.input(|i| i.time) as f32;
        ctx.request_repaint_after(Duration::from_millis(16));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette::bg()))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                let center = panel_rect.center();
                let accent = palette::crimson();
                let accent_hi = palette::accent_hover();
                let breath = (now_t * 1.5).sin() * 0.5 + 0.5;
                draw_radial_glow(
                    ui.painter(),
                    center,
                    accent,
                    150.0_f32 + 16.0 * breath,
                    360.0_f32 + 24.0 * breath,
                    ((22.0 + 8.0 * breath) * ease).round() as u8,
                    ((7.0 + 3.0 * breath) * ease).round() as u8,
                );

                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(panel_rect), |ui| {
                    ui.multiply_opacity(ease);
                    ui.with_layout(
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                        |ui| {
                            let content_w = 340.0_f32.min(panel_rect.width() - 32.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(content_w, 196.0),
                                egui::Layout::top_down(egui::Align::Center),
                                |ui| {
                                    ui.set_width(content_w);
                                    ui.spacing_mut().item_spacing.y = 0.0;

                                    let ring_sz = if self.mini_mode { 76.0 } else { 108.0 };
                                    let (spin_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(ring_sz),
                                        egui::Sense::hover(),
                                    );
                                    let p = ui.painter();
                                    let c = spin_rect.center();
                                    let r = if self.mini_mode { 30.0_f32 } else { 44.0_f32 };
                                    let track_col = blend_color(palette::border(), palette::card_alt(), 0.35);
                                    p.circle_stroke(c, r, Stroke::new(3.2_f32, track_col));

                                    // Clean smooth sweeping arc in active DotaBooster theme (no inner logo)
                                    let start_angle = now_t * 2.85;
                                    let sweep = 1.68 + 0.42 * (now_t * 1.9).sin();
                                    let steps = 32usize;
                                    let mut arc_pts = Vec::with_capacity(steps + 1);
                                    for i in 0..=steps {
                                        let frac = i as f32 / steps as f32;
                                        let a = start_angle + frac * sweep;
                                        arc_pts.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
                                    }
                                    p.add(egui::Shape::line(arc_pts.clone(), Stroke::new(3.8_f32, accent_hi)));
                                    if let Some(&start_pt) = arc_pts.first() {
                                        p.circle_filled(start_pt, 1.9_f32, accent_hi);
                                    }
                                    if let Some(&tip_pt) = arc_pts.last() {
                                        p.circle_filled(tip_pt, 2.3_f32, blend_color(accent_hi, Color32::WHITE, 0.45));
                                    }

                                    ui.add_space(if self.mini_mode { 16.0 } else { 24.0 });
                                    ui.label(
                                        RichText::new("Устанавливаем обновление")
                                            .font(heading_font(if self.mini_mode { 16.5 } else { 20.0 }))
                                            .color(palette::text()),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("DotaBooster перезапустится сам")
                                            .size(if self.mini_mode { 12.0 } else { 13.5 })
                                            .color(palette::muted()),
                                    );
                                },
                            );
                        },
                    );
                });
            });
    }

    fn render_app_top_toast(&mut self, ctx: &egui::Context) {
        let Some((ref msg, is_error)) = self.feedback_msg else {
            return;
        };
        let shown_at = self.feedback_shown_at.get_or_insert_with(Instant::now);
        let screen = ctx.screen_rect();
        let anchor = egui::Rect::from_min_max(
            egui::pos2(screen.left(), screen.top() + 50.0),
            screen.right_bottom(),
        );
        if render_top_toast_banner(ctx, anchor, "main_app_top_toast", msg, is_error, Some(*shown_at))
        {
            self.clear_feedback();
        }
    }
}

fn render_login_top_toast(ctx: &egui::Context, panel_rect: egui::Rect, login: &mut LoginState) {
    let (is_error, msg) = if let Some(ref err) = login.error_msg {
        (true, err.clone())
    } else if let Some(ref info) = login.info_msg {
        (false, info.clone())
    } else {
        return;
    };
    if render_top_toast_banner(
        ctx,
        panel_rect,
        "login_top_toast",
        &msg,
        is_error,
        login.notice_shown_at,
    ) {
        login.clear_notices();
    }
}

fn render_top_toast_banner(
    ctx: &egui::Context,
    panel_rect: egui::Rect,
    id_salt: &str,
    msg: &str,
    is_error: bool,
    shown_at: Option<Instant>,
) -> bool {
    const DISPLAY_SECS: f32 = 5.0;
    const SLIDE_IN_SECS: f32 = 0.24;
    const SLIDE_OUT_SECS: f32 = 0.22;

    let elapsed = shown_at
        .map(|t| t.elapsed().as_secs_f32())
        .unwrap_or(SLIDE_IN_SECS);
    if elapsed >= DISPLAY_SECS {
        return true;
    }

    let in_t = (elapsed / SLIDE_IN_SECS).clamp(0.0, 1.0);
    let out_start = DISPLAY_SECS - SLIDE_OUT_SECS;
    let out_t = if elapsed > out_start {
        1.0 - ((elapsed - out_start) / SLIDE_OUT_SECS).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let eased_in = 1.0 - (1.0 - in_t).powi(3);
    let vis_t = eased_in * out_t;

    if elapsed < SLIDE_IN_SECS || elapsed >= out_start {
        ctx.request_repaint_after(Duration::from_millis(16));
    } else {
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    let accent = if is_error { palette::red() } else { palette::green() };
    let fill = blend_color(palette::card_alt(), accent, 0.25).gamma_multiply(vis_t.max(0.02));
    let stroke_col = accent.gamma_multiply(vis_t);
    let txt_col = if is_error {
        Color32::from_rgb(255, 224, 228)
    } else {
        Color32::from_rgb(218, 250, 234)
    }
    .gamma_multiply(vis_t);

    let y_hidden = panel_rect.top() - 48.0;
    let y_shown = panel_rect.top() + 14.0;
    let y_pos = y_hidden + (y_shown - y_hidden) * vis_t;

    let toast_w = 460.0_f32.min((panel_rect.width() - 48.0).max(240.0));
    let x_pos = panel_rect.center().x - toast_w * 0.5;
    let mut dismissed = false;

    egui::Area::new(egui::Id::new(id_salt))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(x_pos, y_pos))
        .show(ctx, |ui| {
            let toast_resp = egui::Frame::NONE
                .fill(fill)
                .stroke(Stroke::new(1.0_f32, stroke_col))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_width((toast_w - 32.0).max(160.0));
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(msg).size(12.5).color(txt_col)).wrap(),
                        );
                    });
                })
                .response;
            if toast_resp.clicked() {
                dismissed = true;
            }
        });
    dismissed
}

fn app_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("DotaBuster"))
}

fn account_profile_json_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("account_profile.json"))
}

fn account_avatar_png_path() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join("account_avatar.png"))
}

fn default_avatar_frame() -> Option<AvatarFrame> {
    Some(AvatarFrame::default())
}

fn default_banner_bg() -> Option<BannerBackground> {
    Some(BannerBackground::default())
}

fn default_nick_badge() -> Option<NickBadge> {
    Some(NickBadge::DoubleDamage)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AccountProfileCfg {
    #[serde(default = "default_avatar_frame")]
    frame: Option<AvatarFrame>,
    #[serde(default = "default_banner_bg")]
    banner: Option<BannerBackground>,
    #[serde(default = "default_nick_badge")]
    badge: Option<NickBadge>,
    #[serde(default)]
    theme: AppTheme,
}

impl Default for AccountProfileCfg {
    fn default() -> Self {
        Self {
            frame: default_avatar_frame(),
            banner: default_banner_bg(),
            badge: default_nick_badge(),
            theme: AppTheme::default(),
        }
    }
}

fn load_account_profile_cfg() -> AccountProfileCfg {
    let Some(path) = account_profile_json_path() else {
        return AccountProfileCfg::default();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return AccountProfileCfg::default();
    };
    serde_json::from_str::<AccountProfileCfg>(&raw).unwrap_or_else(|_| AccountProfileCfg {
        frame: serde_json::from_str::<AvatarFrame>(&raw).ok().or_else(default_avatar_frame),
        banner: default_banner_bg(),
        badge: default_nick_badge(),
        theme: AppTheme::default(),
    })
}

fn save_account_profile_cfg(cfg: AccountProfileCfg) {
    let Some(path) = account_profile_json_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(&cfg) {
        let _ = std::fs::write(path, json);
    }
}

fn clear_saved_avatar_photo() {
    if let Some(path) = account_avatar_png_path() {
        let _ = std::fs::remove_file(path);
    }
}

fn make_circular_avatar_color_image(rgba: &image::RgbaImage) -> (egui::ColorImage, image::RgbaImage) {
    let (w, h) = rgba.dimensions();
    let side = w.min(h).max(1);
    let ox = (w - side) / 2;
    let oy = (h - side) / 2;
    let cropped = image::imageops::crop_imm(rgba, ox, oy, side, side).to_image();
    let target = 192u32;
    let mut resized =
        image::imageops::resize(&cropped, target, target, image::imageops::FilterType::CatmullRom);
    let c = target as f32 * 0.5;
    let r = c - 1.5;
    for y in 0..target {
        for x in 0..target {
            let d = ((x as f32 + 0.5) - c).hypot((y as f32 + 0.5) - c);
            let cov = ((r + 0.8) - d).clamp(0.0, 1.0);
            let px = resized.get_pixel_mut(x, y);
            px.0[3] = ((px.0[3] as f32) * cov).round().clamp(0.0, 255.0) as u8;
        }
    }
    let color_img = egui::ColorImage::from_rgba_unmultiplied(
        [target as usize, target as usize],
        resized.as_raw(),
    );
    (color_img, resized)
}

fn load_saved_avatar_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let path = account_avatar_png_path()?;
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.into_rgba8();
    let (cimg, _) = make_circular_avatar_color_image(&img);
    Some(ctx.load_texture("account_avatar_photo", cimg, egui::TextureOptions::LINEAR))
}

fn load_and_persist_avatar_photo(
    src_path: &Path,
    ctx: &egui::Context,
) -> Result<egui::TextureHandle, String> {
    let bytes = std::fs::read(src_path)
        .map_err(|_| "Не удалось прочитать выбранный файл".to_string())?;
    let dyn_img = image::load_from_memory(&bytes)
        .map_err(|_| "Поддерживаются изображения PNG и JPG/JPEG".to_string())?;
    let rgba = dyn_img.into_rgba8();
    let (cimg, masked) = make_circular_avatar_color_image(&rgba);
    if let Some(dest) = account_avatar_png_path() {
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = image::DynamicImage::ImageRgba8(masked)
            .save_with_format(dest, image::ImageFormat::Png);
    }
    Ok(ctx.load_texture("account_avatar_photo", cimg, egui::TextureOptions::LINEAR))
}

fn spawn_avatar_file_picker(ctx: egui::Context) -> mpsc::Receiver<Option<PathBuf>> {
    spawn_image_file_picker_with_title("Выберите фото профиля", ctx)
}

fn spawn_bug_image_file_picker(ctx: egui::Context) -> mpsc::Receiver<Option<PathBuf>> {
    spawn_image_file_picker_with_title("Выберите скриншот (PNG или JPG)", ctx)
}

fn spawn_image_file_picker_with_title(
    title: &'static str,
    ctx: egui::Context,
) -> mpsc::Receiver<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let picked = open_image_file_dialog(title);
        let _ = tx.send(picked);
        ctx.request_repaint();
    });
    rx
}

#[cfg(windows)]
fn open_image_file_dialog(dialog_title: &str) -> Option<PathBuf> {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct OpenFileNameW {
        lStructSize: u32,
        hwndOwner: isize,
        hInstance: isize,
        lpstrFilter: *const u16,
        lpstrCustomFilter: *mut u16,
        nMaxCustFilter: u32,
        nFilterIndex: u32,
        lpstrFile: *mut u16,
        nMaxFile: u32,
        lpstrFileTitle: *mut u16,
        nMaxFileTitle: u32,
        lpstrInitialDir: *const u16,
        lpstrTitle: *const u16,
        Flags: u32,
        nFileOffset: u16,
        nFileExtension: u16,
        lpstrDefExt: *const u16,
        lCustData: isize,
        lpfnHook: *const std::ffi::c_void,
        lpTemplateName: *const u16,
        pvReserved: *mut std::ffi::c_void,
        dwReserved: u32,
        FlagsEx: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    let filter: Vec<u16> = "Изображения (*.png;*.jpg;*.jpeg)\0*.png;*.jpg;*.jpeg\0Все файлы (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = format!("{dialog_title}\0").encode_utf16().collect();
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        lStructSize: std::mem::size_of::<OpenFileNameW>() as u32,
        hwndOwner: 0,
        hInstance: 0,
        lpstrFilter: filter.as_ptr(),
        lpstrCustomFilter: std::ptr::null_mut(),
        nMaxCustFilter: 0,
        nFilterIndex: 1,
        lpstrFile: file_buf.as_mut_ptr(),
        nMaxFile: file_buf.len() as u32,
        lpstrFileTitle: std::ptr::null_mut(),
        nMaxFileTitle: 0,
        lpstrInitialDir: std::ptr::null(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        nFileOffset: 0,
        nFileExtension: 0,
        lpstrDefExt: std::ptr::null(),
        lCustData: 0,
        lpfnHook: std::ptr::null(),
        lpTemplateName: std::ptr::null(),
        pvReserved: std::ptr::null_mut(),
        dwReserved: 0,
        FlagsEx: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if end == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..end])))
}

#[cfg(not(windows))]
fn open_image_file_dialog(_dialog_title: &str) -> Option<PathBuf> {
    None
}
