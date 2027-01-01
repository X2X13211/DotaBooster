use crate::audio::{AudioEngine, AudioMode, CueTone};
use crate::coach::wards::WardKind;
use crate::coach::{Role, TipSeverity};
use crate::meta::DecodedIcon;
use crate::ui::visuals::{AppTheme, ThemePalette};
use eframe::egui::Color32;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPosition {
    TopCenter,
    TopRight,
    AboveMinimap,
}

impl OverlayPosition {
    pub const ALL: [OverlayPosition; 3] = [
        OverlayPosition::TopCenter,
        OverlayPosition::TopRight,
        OverlayPosition::AboveMinimap,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::TopCenter => "Сверху по центру",
            Self::TopRight => "Справа сверху",
            Self::AboveMinimap => "Над миникартой",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OverlayToast {
    pub category_tag: String,
    pub title: String,
    pub severity: TipSeverity,
    pub duration: Duration,
    pub icon: Option<Arc<DecodedIcon>>,
    pub sound: Option<(CueTone, String)>,
}

#[derive(Clone, Default)]
pub struct BuildWindowItem {
    pub name: String,
    pub cost: i32,
    pub target_time: String,
    pub owned: bool,
    pub affordable: bool,
    pub is_counter: bool,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Clone, Default)]
pub struct BuildCounterPin {
    pub name: String,
    pub vs_hero: String,
    pub cost: i32,
    pub owned: bool,
    pub affordable: bool,
    pub icon: Option<Arc<DecodedIcon>>,
    pub hero_icon: Option<Arc<DecodedIcon>>,
}

#[derive(Clone, Default)]
pub struct BuildWindowData {
    pub visible: bool,
    pub stage_tag: String,
    pub role_label: String,
    pub counters: Vec<BuildCounterPin>,
    pub items: Vec<BuildWindowItem>,
    pub focus_target: String,
    pub focus_reason: String,
    pub focus_avoid: String,
    pub focus_icon: Option<Arc<DecodedIcon>>,
    pub buyback_guard_msg: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MinimapWardPin {
    pub kind: WardKind,
    pub u: f32,
    pub v: f32,
    pub remaining_secs: Option<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MinimapFriendlyWardPin {
    pub u: f32,
    pub v: f32,
    pub is_sentry: bool,
    pub remaining_secs: u16,
    pub total_secs: u16,
    pub exact_timer: bool,
}

#[derive(Clone)]
pub struct MinimapMissingHeroPin {
    pub hero_name: String,
    pub u: f32,
    pub v: f32,
    pub missing_secs: u32,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Debug, Clone)]
pub struct MinimapEnemyWardPin {
    pub u: f32,
    pub v: f32,
    pub is_sentry: bool,
    pub remaining_secs: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyPresenceStatusKind {
    Visible,
    Missing,
    Unknown,
}

#[derive(Clone)]
pub struct MinimapEnemyStripPin {
    pub hero_name: String,
    pub status: EnemyPresenceStatusKind,
    pub missing_secs: u32,
    pub icon: Option<Arc<DecodedIcon>>,
    pub scanning: bool,
}

#[derive(Debug, Clone)]
pub struct MenuOverlayData {
    pub visible: bool,
    pub role: Role,
    pub live_dot: [u8; 4],
    pub theme: AppTheme,
}

impl Default for MenuOverlayData {
    fn default() -> Self {
        Self {
            visible: false,
            role: Role::Carry,
            live_dot: [224, 70, 94, 255],
            theme: AppTheme::default(),
        }
    }
}

#[derive(Clone)]
pub struct DraftOverlayHero {
    pub key: String,
    pub name: String,
    pub fit_pct: u8,
    pub reason: String,
    pub is_favorite: bool,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Clone)]
pub struct DraftOverlayData {
    pub visible: bool,
    pub role: Role,
    pub enemies_count: usize,
    pub ours_win_pct: u8,
    pub enemy_summary: String,
    pub is_meta_fallback: bool,
    pub theme: AppTheme,
    pub heroes: Vec<DraftOverlayHero>,
}

impl Default for DraftOverlayData {
    fn default() -> Self {
        Self {
            visible: false,
            role: Role::Carry,
            enemies_count: 0,
            ours_win_pct: 50,
            enemy_summary: String::new(),
            is_meta_fallback: false,
            theme: AppTheme::default(),
            heroes: Vec::new(),
        }
    }
}

impl DraftOverlayData {
    fn visuals_equal(&self, other: &Self) -> bool {
        self.visible == other.visible
            && self.role == other.role
            && self.enemies_count == other.enemies_count
            && self.ours_win_pct == other.ours_win_pct
            && self.enemy_summary == other.enemy_summary
            && self.is_meta_fallback == other.is_meta_fallback
            && self.theme == other.theme
            && self.heroes.len() == other.heroes.len()
            && self.heroes.iter().zip(other.heroes.iter()).all(|(a, b)| {
                a.key == b.key
                    && a.name == b.name
                    && a.fit_pct == b.fit_pct
                    && a.reason == b.reason
                    && a.is_favorite == b.is_favorite
                    && a.icon.is_some() == b.icon.is_some()
            })
    }
}

#[derive(Clone, Default)]
pub struct MinimapOverlayData {
    pub in_match: bool,
    pub ward_spots: Vec<MinimapWardPin>,
    pub friendly_wards: Vec<MinimapFriendlyWardPin>,
    pub missing_heroes: Vec<MinimapMissingHeroPin>,
    pub enemy_wards: Vec<MinimapEnemyWardPin>,
    pub enemy_strip: Vec<MinimapEnemyStripPin>,
}

impl MinimapOverlayData {
    fn visuals_equal(&self, other: &Self) -> bool {
        self.in_match == other.in_match
            && self.ward_spots == other.ward_spots
            && self.friendly_wards == other.friendly_wards
            && self.missing_heroes.len() == other.missing_heroes.len()
            && self.missing_heroes.iter().zip(other.missing_heroes.iter()).all(|(a, b)| {
                a.hero_name == b.hero_name
                    && (a.u - b.u).abs() < 0.002
                    && (a.v - b.v).abs() < 0.002
                    && a.missing_secs == b.missing_secs
                    && a.icon.is_some() == b.icon.is_some()
            })
            && self.enemy_wards.len() == other.enemy_wards.len()
            && self.enemy_wards.iter().zip(other.enemy_wards.iter()).all(|(a, b)| {
                (a.u - b.u).abs() < 0.002
                    && (a.v - b.v).abs() < 0.002
                    && a.is_sentry == b.is_sentry
                    && (a.remaining_secs - b.remaining_secs).abs() < 0.12
            })
            && self.enemy_strip.len() == other.enemy_strip.len()
            && self.enemy_strip.iter().zip(other.enemy_strip.iter()).all(|(a, b)| {
                a.hero_name == b.hero_name
                    && a.status == b.status
                    && a.missing_secs == b.missing_secs
                    && a.scanning == b.scanning
                    && a.icon.is_some() == b.icon.is_some()
            })
    }
}

#[derive(Clone, Default)]
pub struct OverlayHudSnapshot {
    pub visible: bool,
    pub in_match: bool,
    pub hero_key: String,
    pub hero_level: i32,
    pub role_label: String,
    pub hp_pct: u8,
    pub mana_pct: u8,
    pub mana_casts_badge: String,
    pub next_item_badge: String,
    pub clock_label: String,
    pub timer1_label: String,
    pub timer1_hot: bool,
    pub timer2_label: String,
    pub timer2_hot: bool,
    pub status_pill: String,
    pub status_ready: bool,
    pub status_warning: bool,
    pub kda_label: String,
    pub cs_label: String,
    pub farm_badge: String,
    pub farm_severity: TipSeverity,
    pub hero_icon: Option<Arc<DecodedIcon>>,
}

impl OverlayHudSnapshot {
    fn visuals_equal(&self, other: &Self) -> bool {
        self.visible == other.visible
            && self.in_match == other.in_match
            && self.hero_key == other.hero_key
            && self.hero_level == other.hero_level
            && self.role_label == other.role_label
            && self.hp_pct == other.hp_pct
            && self.mana_pct == other.mana_pct
            && self.mana_casts_badge == other.mana_casts_badge
            && self.next_item_badge == other.next_item_badge
            && self.clock_label == other.clock_label
            && self.timer1_label == other.timer1_label
            && self.timer1_hot == other.timer1_hot
            && self.timer2_label == other.timer2_label
            && self.timer2_hot == other.timer2_hot
            && self.status_pill == other.status_pill
            && self.status_ready == other.status_ready
            && self.status_warning == other.status_warning
            && self.kda_label == other.kda_label
            && self.cs_label == other.cs_label
            && self.farm_badge == other.farm_badge
            && self.farm_severity == other.farm_severity
            && self.hero_icon.is_some() == other.hero_icon.is_some()
    }
}

impl Default for TipSeverity {
    fn default() -> Self {
        Self::Neutral
    }
}

#[derive(Clone, Default)]
pub struct BoardBuildItem {
    pub label: String,
    pub owned: bool,
    pub highlighted: bool,
    pub icon: Option<Arc<DecodedIcon>>,
}

#[derive(Clone, Default)]
pub struct BoardThreatItem {
    pub title: String,
    pub tag: String,
    pub icon: Option<Arc<DecodedIcon>>,
}

/// Full 3-column In-Game Coach Board payload (toggled via Alt+X or app button).
#[derive(Clone, Default)]
pub struct CoachBoardData {
    pub hero_kda_badge: String,
    pub advice_title: String,
    pub advice_detail: String,
    pub skill_hint: String,
    pub skill_icon: Option<Arc<DecodedIcon>>,
    pub talent_title: String,
    pub talent_detail: String,
    pub build_stage_tag: String,
    pub build_items: Vec<BoardBuildItem>,
    pub neutral_title: String,
    pub neutral_detail: String,
    pub pace_summary: String,
    pub pace_ratio: f32,
    pub cs_detail: String,
    pub farm_badge: String,
    pub farm_severity: TipSeverity,
    pub buyback_summary: String,
    pub focus_summary: String,
    pub threats: Vec<BoardThreatItem>,
    pub hide_build: bool,
    pub hide_neutral: bool,
}

#[derive(Clone, Default)]
pub struct PostGameOverlayData {
    pub visible: bool,
    pub match_won: Option<bool>,
    pub hero_name: String,
    pub role_label: String,
    pub grade: String,
    pub score_total: u8,
    pub duration_label: String,
    pub kda_label: String,
    pub gpm_xpm_label: String,
    pub cs_label: String,
    pub hero_icon: Option<Arc<DecodedIcon>>,
    pub sub_scores: [(String, u8); 4],
    pub badges: Vec<String>,
    pub takeaways: [String; 3],
    pub next_game_focus: String,
}

impl PostGameOverlayData {
    fn visuals_equal(&self, other: &Self) -> bool {
        self.visible == other.visible
            && self.match_won == other.match_won
            && self.hero_name == other.hero_name
            && self.role_label == other.role_label
            && self.grade == other.grade
            && self.score_total == other.score_total
            && self.duration_label == other.duration_label
            && self.kda_label == other.kda_label
            && self.gpm_xpm_label == other.gpm_xpm_label
            && self.cs_label == other.cs_label
            && self.hero_icon.is_some() == other.hero_icon.is_some()
            && self.sub_scores == other.sub_scores
            && self.badges == other.badges
            && self.takeaways == other.takeaways
            && self.next_game_focus == other.next_game_focus
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayHotkey {
    AltX,
    Tilde,
    F9,
}

impl OverlayHotkey {
    pub fn label(self) -> &'static str {
        match self {
            Self::AltX => "Alt + X",
            Self::Tilde => "Тильда (~)",
            Self::F9 => "F9",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::AltX => Self::Tilde,
            Self::Tilde => Self::F9,
            Self::F9 => Self::AltX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    RoshanKilled,
    ToggleBoard,
    ToggleHud,
    CycleAudio,
    MenuSelectRole(Role),
    MenuOpenApp,
    MenuStartSimMatch,
    MenuToggleBoard,
    DraftToggleFavCard(usize),
    DismissPostGame,
}

enum OverlayCmd {
    ShowToast(OverlayToast),
    ShowSkillPill(String, Option<Arc<DecodedIcon>>, Duration),
    SetHud(OverlayHudSnapshot),
    SetBoardData(CoachBoardData),
    SetBoardVisible(bool),
    SetBuildWindow(BuildWindowData),
    SetMinimapData(MinimapOverlayData),
    SetMenuData(MenuOverlayData),
    SetDraftData(DraftOverlayData),
    SetPostGameData(PostGameOverlayData),
    SetMinimapConfig {
        on_left: bool,
        large: bool,
        wards_enabled: bool,
    },
    SetTheme(AppTheme),
    SetPosition(OverlayPosition),
    SetToastsEnabled(bool),
    SetHudEnabled(bool),
    SetAudioMode(AudioMode),
    SetAppearance { scale_mul: f32, opacity: f32 },
    SetCombatState { enabled: bool, active: bool },
    SetBoardHotkey(OverlayHotkey),
}

pub struct OverlayController {
    tx: Sender<OverlayCmd>,
    hotkey_rx: Receiver<HotkeyEvent>,
}

impl OverlayController {
    pub fn new(audio: AudioEngine) -> Self {
        let (tx, rx) = mpsc::channel::<OverlayCmd>();
        let (hk_tx, hk_rx) = mpsc::channel::<HotkeyEvent>();

        #[cfg(windows)]
        std::thread::spawn(move || win32_overlay::run_overlay_loop(rx, hk_tx, audio));

        #[cfg(not(windows))]
        let _ = (rx, hk_tx, audio);

        Self {
            tx,
            hotkey_rx: hk_rx,
        }
    }

    pub fn show_toast(&self, toast: OverlayToast) {
        let _ = self.tx.send(OverlayCmd::ShowToast(toast));
    }

    pub fn show_skill_pill(&self, skill_name: &str, icon: Option<Arc<DecodedIcon>>) {
        let label = if skill_name.starts_with("Талант") || skill_name.starts_with("Прокачай:") {
            skill_name.to_string()
        } else {
            format!("Прокачай: {skill_name}")
        };
        let _ = self.tx.send(OverlayCmd::ShowSkillPill(
            label,
            icon,
            Duration::from_secs(12),
        ));
    }

    pub fn update_hud(&self, hud: OverlayHudSnapshot) {
        let _ = self.tx.send(OverlayCmd::SetHud(hud));
    }

    pub fn update_board(&self, board: CoachBoardData) {
        let _ = self.tx.send(OverlayCmd::SetBoardData(board));
    }

    pub fn update_build_window(&self, data: BuildWindowData) {
        let _ = self.tx.send(OverlayCmd::SetBuildWindow(data));
    }

    pub fn update_minimap(&self, data: MinimapOverlayData) {
        let _ = self.tx.send(OverlayCmd::SetMinimapData(data));
    }

    pub fn update_menu(&self, data: MenuOverlayData) {
        let _ = self.tx.send(OverlayCmd::SetMenuData(data));
    }

    pub fn update_draft(&self, data: DraftOverlayData) {
        let _ = self.tx.send(OverlayCmd::SetDraftData(data));
    }

    pub fn update_post_game(&self, data: PostGameOverlayData) {
        let _ = self.tx.send(OverlayCmd::SetPostGameData(data));
    }

    pub fn set_minimap_config(&self, on_left: bool, large: bool, wards_enabled: bool) {
        let _ = self.tx.send(OverlayCmd::SetMinimapConfig {
            on_left,
            large,
            wards_enabled,
        });
    }

    pub fn set_board_visible(&self, visible: bool) {
        let _ = self.tx.send(OverlayCmd::SetBoardVisible(visible));
    }

    pub fn set_theme(&self, theme: AppTheme) {
        let _ = self.tx.send(OverlayCmd::SetTheme(theme));
    }

    pub fn set_position(&self, pos: OverlayPosition) {
        let _ = self.tx.send(OverlayCmd::SetPosition(pos));
    }

    pub fn set_toasts_enabled(&self, enabled: bool) {
        let _ = self.tx.send(OverlayCmd::SetToastsEnabled(enabled));
    }

    pub fn set_hud_enabled(&self, enabled: bool) {
        let _ = self.tx.send(OverlayCmd::SetHudEnabled(enabled));
    }

    pub fn set_audio_mode(&self, mode: AudioMode) {
        let _ = self.tx.send(OverlayCmd::SetAudioMode(mode));
    }

    pub fn set_appearance(&self, scale_pct: u32, opacity_pct: u32) {
        let scale_mul = (scale_pct as f32 / 100.0).clamp(0.5, 1.5);
        let opacity = (opacity_pct as f32 / 100.0).clamp(0.25, 1.0);
        let _ = self
            .tx
            .send(OverlayCmd::SetAppearance { scale_mul, opacity });
    }

    pub fn set_board_hotkey(&self, hk: OverlayHotkey) {
        let _ = self.tx.send(OverlayCmd::SetBoardHotkey(hk));
    }

    pub fn set_combat_state(&self, enabled: bool, active: bool) {
        let _ = self.tx.send(OverlayCmd::SetCombatState { enabled, active });
    }

    pub fn poll_hotkeys(&self) -> Vec<HotkeyEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.hotkey_rx.try_recv() {
            events.push(ev);
        }
        events
    }
}

#[cfg(windows)]
mod win32_overlay {
    use super::*;
    use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC,
        ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetClientRect,
        GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsIconic,
        IsWindowVisible, PeekMessageW, RegisterClassExW, SetWindowPos, ShowWindow,
        TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, MSG, PM_REMOVE, SM_CXSCREEN,
        SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
        SW_SHOWNOACTIVATE, ULW_ALPHA, WM_HOTKEY, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const LOGICAL_W: f32 = 548.0;
    const BOARD_W: f32 = 940.0;
    const BOARD_H: f32 = 372.0;
    const BUILD_W: f32 = 382.0;
    const DOCK_W: f32 = 42.0;
    const DOCK_H: f32 = 118.0;
    const MENU_W: f32 = 356.0;
    const MENU_H_COLLAPSED: f32 = 62.0;
    const MENU_H_EXPANDED: f32 = 158.0;
    const DRAFT_W: f32 = 584.0;
    const DRAFT_H: f32 = 166.0;
    const POSTGAME_W: f32 = 576.0;
    const POSTGAME_H: f32 = 346.0;
    const HOTKEY_ROSHAN_ID: i32 = 1;
    const HOTKEY_BOARD_ID: i32 = 2;
    const DB_AVATAR_PNG: &[u8] = include_bytes!("../../assets/db_avatar.png");

    struct PostGameBridge {
        hwnd_postgame: isize,
        scale: f32,
        close_hovered: bool,
        dirty: bool,
        dismissed_clicks: u32,
    }

    #[derive(Clone, Copy)]
    enum DraftClick {
        SelectRole(Role),
        ToggleCard(usize),
    }

    struct DraftBridge {
        hwnd_draft: isize,
        scale: f32,
        role: Role,
        hovered_id: i32,
        dirty: bool,
        clicks: Vec<DraftClick>,
    }

    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    enum MenuClick {
        SelectRole(Role),
        OpenApp,
        StartSim,
        ToggleBoard,
    }

    struct MenuBridge {
        hwnd_menu: isize,
        scale: f32,
        role: Role,
        expanded: bool,
        hovered_id: i32,
        dirty: bool,
        clicks: Vec<MenuClick>,
    }

    fn load_db_avatar() -> Option<DecodedIcon> {
        let img = image::load_from_memory(DB_AVATAR_PNG).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(DecodedIcon {
            w,
            h,
            rgba: img.into_raw(),
        })
    }

    #[derive(Default)]
    struct DockBridge {
        hwnd_dock: isize,
        scale: f32,
        hovered_btn: i32,
        dirty: bool,
        clicked: Vec<u8>,
    }

    thread_local! {
        static DOCK_BRIDGE: std::cell::RefCell<DockBridge> = std::cell::RefCell::new(DockBridge {
            hwnd_dock: 0,
            scale: 1.0,
            hovered_btn: -1,
            dirty: false,
            clicked: Vec::new(),
        });
        static MENU_BRIDGE: std::cell::RefCell<MenuBridge> = std::cell::RefCell::new(MenuBridge {
            hwnd_menu: 0,
            scale: 1.0,
            role: Role::Carry,
            expanded: true,
            hovered_id: -1,
            dirty: true,
            clicks: Vec::new(),
        });
        static DRAFT_BRIDGE: std::cell::RefCell<DraftBridge> = std::cell::RefCell::new(DraftBridge {
            hwnd_draft: 0,
            scale: 1.0,
            role: Role::Carry,
            hovered_id: -1,
            dirty: true,
            clicks: Vec::new(),
        });
        static POSTGAME_BRIDGE: std::cell::RefCell<PostGameBridge> = std::cell::RefCell::new(PostGameBridge {
            hwnd_postgame: 0,
            scale: 1.0,
            close_hovered: false,
            dirty: true,
            dismissed_clicks: 0,
        });
    }

    struct ActiveToast {
        toast: OverlayToast,
        started_at: Instant,
    }

    struct ActiveSkillPill {
        label: String,
        icon: Option<Arc<DecodedIcon>>,
        started_at: Instant,
        duration: Duration,
    }

    struct Fonts {
        regular: Option<FontVec>,
        bold: Option<FontVec>,
    }

    impl Fonts {
        fn load() -> Self {
            let regular = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf")
                .ok()
                .and_then(|b| FontVec::try_from_vec(b).ok());
            let bold = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
                .ok()
                .and_then(|b| FontVec::try_from_vec(b).ok());
            Self { regular, bold }
        }

        fn regular(&self) -> Option<&FontVec> {
            self.regular.as_ref()
        }

        fn bold(&self) -> Option<&FontVec> {
            self.bold.as_ref().or(self.regular.as_ref())
        }
    }

    fn activate_toast(
        toast: OverlayToast,
        active_toast: &mut Option<ActiveToast>,
        audio: &AudioEngine,
        audio_mode: AudioMode,
    ) {
        if let Some((tone, ref text)) = toast.sound {
            audio.notify(audio_mode, tone, text);
        }
        *active_toast = Some(ActiveToast {
            toast,
            started_at: Instant::now(),
        });
    }

    pub fn run_overlay_loop(rx: Receiver<OverlayCmd>, hk_tx: Sender<HotkeyEvent>, audio: AudioEngine) {
        let fonts = Fonts::load();
        let db_avatar = load_db_avatar();

        let toast_class: Vec<u16> = "DotaBoosterOverlayWnd\0".encode_utf16().collect();
        let board_class: Vec<u16> = "DotaBoosterBoardWnd\0".encode_utf16().collect();
        let dock_class: Vec<u16> = "DotaBoosterDockWnd\0".encode_utf16().collect();
        let build_class: Vec<u16> = "DotaBoosterBuildWnd\0".encode_utf16().collect();
        let minimap_class: Vec<u16> = "DotaBoosterMinimapWnd\0".encode_utf16().collect();
        let menu_class: Vec<u16> = "DotaBoosterMenuWnd\0".encode_utf16().collect();
        let draft_class: Vec<u16> = "DotaBoosterDraftWnd\0".encode_utf16().collect();
        let postgame_class: Vec<u16> = "DotaBoosterPostGameWnd\0".encode_utf16().collect();
        let empty_title: Vec<u16> = "\0".encode_utf16().collect();
        let hinstance = unsafe { GetModuleHandleW(null_mut()) };

        for cls in [
            &toast_class,
            &board_class,
            &dock_class,
            &build_class,
            &minimap_class,
            &menu_class,
            &draft_class,
            &postgame_class,
        ] {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null_mut(),
                lpszClassName: cls.as_ptr(),
                hIconSm: null_mut(),
            };
            unsafe { RegisterClassExW(&wc) };
        }

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;
        let dock_ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        let hwnd_toast = unsafe {
            CreateWindowExW(
                ex_style,
                toast_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                504,
                196,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_board = unsafe {
            CreateWindowExW(
                ex_style,
                board_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                860,
                316,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_build = unsafe {
            CreateWindowExW(
                ex_style,
                build_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                BUILD_W as i32,
                110,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_minimap = unsafe {
            CreateWindowExW(
                ex_style,
                minimap_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                264,
                264,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_dock = unsafe {
            CreateWindowExW(
                dock_ex_style,
                dock_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                42,
                118,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_menu = unsafe {
            CreateWindowExW(
                dock_ex_style,
                menu_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                MENU_W as i32,
                MENU_H_EXPANDED as i32,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_draft = unsafe {
            CreateWindowExW(
                dock_ex_style,
                draft_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                DRAFT_W as i32,
                DRAFT_H as i32,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        let hwnd_postgame = unsafe {
            CreateWindowExW(
                dock_ex_style,
                postgame_class.as_ptr(),
                empty_title.as_ptr(),
                WS_POPUP,
                0,
                0,
                POSTGAME_W as i32,
                POSTGAME_H as i32,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

        POSTGAME_BRIDGE.with(|b| {
            let mut m = b.borrow_mut();
            m.hwnd_postgame = hwnd_postgame as isize;
            m.scale = 1.0;
            m.close_hovered = false;
            m.dirty = true;
            m.dismissed_clicks = 0;
        });

        DOCK_BRIDGE.with(|b| {
            let mut m = b.borrow_mut();
            m.hwnd_dock = hwnd_dock as isize;
            m.scale = 1.0;
            m.hovered_btn = -1;
            m.dirty = true;
            m.clicked.clear();
        });
        MENU_BRIDGE.with(|b| {
            let mut m = b.borrow_mut();
            m.hwnd_menu = hwnd_menu as isize;
            m.scale = 1.0;
            m.role = Role::Carry;
            m.expanded = true;
            m.hovered_id = -1;
            m.dirty = true;
            m.clicks.clear();
        });
        DRAFT_BRIDGE.with(|b| {
            let mut m = b.borrow_mut();
            m.hwnd_draft = hwnd_draft as isize;
            m.scale = 1.0;
            m.role = Role::Carry;
            m.hovered_id = -1;
            m.dirty = true;
            m.clicks.clear();
        });

        if hwnd_toast.is_null() {
            return;
        }

        let hk1 = unsafe {
            RegisterHotKey(hwnd_toast, HOTKEY_ROSHAN_ID, MOD_ALT | MOD_NOREPEAT, b'R' as u32)
        };
        let mut hk2 = unsafe {
            RegisterHotKey(hwnd_toast, HOTKEY_BOARD_ID, MOD_ALT | MOD_NOREPEAT, b'X' as u32)
        };

        let mut position = OverlayPosition::TopCenter;
        let mut app_theme = AppTheme::default();
        let mut toasts_enabled = true;
        let mut hud_enabled = true;
        let mut audio_mode = AudioMode::Chime;
        let mut last_unmuted_audio = AudioMode::Voice;
        let mut minimap_on_left = true;
        let mut minimap_large = false;
        let mut minimap_wards_enabled = true;
        let mut user_scale = 1.0_f32;
        let mut user_opacity = 1.0_f32;
        let mut combat_fade_enabled = true;
        let mut combat_active = false;
        let mut combat_alpha_mul = 1.0_f32;
        let mut prev_combat_byte = 255_u8;
        let mut prev_minimap_byte = 255_u8;
        let mut combat_alpha_last = Instant::now();
        let mut cur_hotkey = OverlayHotkey::AltX;
        let mut hud = OverlayHudSnapshot::default();
        let mut board_data = CoachBoardData::default();
        let mut build_win_data = BuildWindowData::default();
        let mut minimap_data = MinimapOverlayData::default();
        let mut menu_data = MenuOverlayData::default();
        let mut draft_data = DraftOverlayData::default();
        let mut postgame_data = PostGameOverlayData::default();
        let mut board_visible = false;
        let mut hud_dirty = true;
        let mut board_dirty = false;
        let mut build_dirty = false;
        let mut minimap_dirty = true;
        let mut dock_dirty = true;
        let mut menu_dirty = true;
        let mut draft_dirty = true;
        let mut postgame_dirty = false;
        let mut prev_toast_or_skill = false;
        let mut last_menu_pulse_redraw = Instant::now();
        let mut last_draft_pulse_redraw = Instant::now();
        let mut last_hud_pulse_redraw = Instant::now();
        let mut hud_anim_started = Instant::now();
        let mut active_toast: Option<ActiveToast> = None;
        let mut active_skill: Option<ActiveSkillPill> = None;
        let mut toast_queue: VecDeque<(OverlayToast, Instant)> = VecDeque::new();
        let mut toast_shown = false;
        let mut board_shown = false;
        let mut build_shown = false;
        let mut minimap_shown = false;
        let mut dock_shown = false;
        let mut menu_shown = false;
        let mut draft_shown = false;
        let mut postgame_shown = false;
        let mut menu_anim_started = Instant::now();
        let mut menu_last_frame = Instant::now();
        let mut menu_expand_anim = 1.0_f32;
        let mut menu_hover_anims = [0.0_f32; 8];
        let mut menu_role_flash_at: Option<Instant> = None;
        let mut draft_anim_started = Instant::now();
        let mut draft_last_frame = Instant::now();
        let mut draft_hover_anims = [0.0_f32; 10];
        let mut draft_role_flash_at: Option<Instant> = None;
        let mut postgame_anim_started = Instant::now();
        let mut postgame_last_frame = Instant::now();
        let mut postgame_close_hover_anim = 0.0_f32;
        let mut last_toast_topmost = Instant::now();
        let mut last_board_topmost = Instant::now();
        let mut last_build_topmost = Instant::now();
        let mut last_minimap_topmost = Instant::now();
        let mut last_dock_topmost = Instant::now();
        let mut last_menu_topmost = Instant::now();
        let mut last_draft_topmost = Instant::now();
        let mut last_postgame_topmost = Instant::now();

        loop {
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_HOTKEY {
                    match msg.wParam as i32 {
                        HOTKEY_ROSHAN_ID => {
                            let _ = hk_tx.send(HotkeyEvent::RoshanKilled);
                        }
                        HOTKEY_BOARD_ID => {
                            board_visible = !board_visible;
                            board_dirty = true;
                            let _ = hk_tx.send(HotkeyEvent::ToggleBoard);
                        }
                        _ => {}
                    }
                }
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            loop {
                match rx.try_recv() {
                    Ok(OverlayCmd::ShowToast(toast)) => {
                        if toasts_enabled {
                            let dup_active = active_toast
                                .as_ref()
                                .map(|a| a.toast.title == toast.title)
                                .unwrap_or(false);
                            let dup_queued =
                                toast_queue.iter().any(|(t, _)| t.title == toast.title);
                            if !dup_active && !dup_queued {
                                if active_toast.is_none() {
                                    activate_toast(toast, &mut active_toast, &audio, audio_mode);
                                } else if toast_queue.len() < 6 {
                                    // Never stack two toasts or fire two sounds at once: queue for next notification.
                                    let entry = (toast, Instant::now());
                                    if entry.0.severity == TipSeverity::Warning
                                        && toast_queue
                                            .front()
                                            .map(|(f, _)| f.severity != TipSeverity::Warning)
                                            .unwrap_or(true)
                                    {
                                        toast_queue.push_front(entry);
                                    } else {
                                        toast_queue.push_back(entry);
                                    }
                                }
                            }
                        }
                    }
                    Ok(OverlayCmd::ShowSkillPill(label, icon, duration)) => {
                        if toasts_enabled {
                            active_skill = Some(ActiveSkillPill {
                                label,
                                icon,
                                started_at: Instant::now(),
                                duration,
                            });
                        }
                    }
                    Ok(OverlayCmd::SetHud(new_hud)) => {
                        if !hud.visuals_equal(&new_hud) {
                            if !hud.visible && new_hud.visible {
                                hud_anim_started = Instant::now();
                            }
                            hud = new_hud;
                            hud_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetBoardData(data)) => {
                        board_data = data;
                        board_dirty = true;
                    }
                    Ok(OverlayCmd::SetBuildWindow(data)) => {
                        let changed = build_win_data.visible != data.visible
                            || build_win_data.stage_tag != data.stage_tag
                            || build_win_data.role_label != data.role_label
                            || build_win_data.focus_target != data.focus_target
                            || build_win_data.focus_reason != data.focus_reason
                            || build_win_data.focus_avoid != data.focus_avoid
                            || build_win_data.focus_icon.is_some() != data.focus_icon.is_some()
                            || build_win_data.buyback_guard_msg != data.buyback_guard_msg
                            || build_win_data.counters.len() != data.counters.len()
                            || build_win_data.counters.iter().zip(data.counters.iter()).any(|(a, b)| {
                                a.name != b.name
                                    || a.vs_hero != b.vs_hero
                                    || a.cost != b.cost
                                    || a.owned != b.owned
                                    || a.affordable != b.affordable
                                    || a.icon.is_some() != b.icon.is_some()
                                    || a.hero_icon.is_some() != b.hero_icon.is_some()
                            })
                            || build_win_data.items.len() != data.items.len()
                            || build_win_data.items.iter().zip(data.items.iter()).any(|(a, b)| {
                                a.name != b.name
                                    || a.cost != b.cost
                                    || a.target_time != b.target_time
                                    || a.owned != b.owned
                                    || a.affordable != b.affordable
                                    || a.is_counter != b.is_counter
                                    || a.icon.is_some() != b.icon.is_some()
                            });
                        build_win_data = data;
                        if changed {
                            build_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetMinimapData(data)) => {
                        if !minimap_data.visuals_equal(&data) {
                            minimap_data = data;
                            minimap_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetMenuData(data)) => {
                        if menu_data.visible != data.visible
                            || menu_data.role != data.role
                            || menu_data.live_dot != data.live_dot
                            || menu_data.theme != data.theme
                        {
                            if menu_data.role != data.role {
                                menu_role_flash_at = Some(Instant::now());
                            }
                            menu_data = data;
                            MENU_BRIDGE.with(|b| {
                                b.borrow_mut().role = menu_data.role;
                            });
                            menu_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetDraftData(data)) => {
                        if !draft_data.visuals_equal(&data) {
                            if draft_data.role != data.role {
                                draft_role_flash_at = Some(Instant::now());
                            }
                            draft_data = data;
                            DRAFT_BRIDGE.with(|b| {
                                b.borrow_mut().role = draft_data.role;
                            });
                            draft_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetPostGameData(data)) => {
                        if !postgame_data.visuals_equal(&data) {
                            postgame_data = data;
                            postgame_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetMinimapConfig {
                        on_left,
                        large,
                        wards_enabled,
                    }) => {
                        if minimap_on_left != on_left
                            || minimap_large != large
                            || minimap_wards_enabled != wards_enabled
                        {
                            minimap_on_left = on_left;
                            minimap_large = large;
                            minimap_wards_enabled = wards_enabled;
                            build_dirty = true;
                            minimap_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetBoardVisible(vis)) => {
                        if board_visible != vis {
                            board_visible = vis;
                            board_dirty = true;
                            dock_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetTheme(t)) => {
                        if app_theme != t {
                            app_theme = t;
                            hud_dirty = true;
                            board_dirty = true;
                            build_dirty = true;
                            minimap_dirty = true;
                            dock_dirty = true;
                            menu_dirty = true;
                            draft_dirty = true;
                            postgame_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetPosition(pos)) => {
                        if position != pos {
                            position = pos;
                            hud_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetToastsEnabled(en)) => {
                        if toasts_enabled != en {
                            toasts_enabled = en;
                            hud_dirty = true;
                        }
                        if !en {
                            active_toast = None;
                            active_skill = None;
                            toast_queue.clear();
                        }
                    }
                    Ok(OverlayCmd::SetHudEnabled(en)) => {
                        if hud_enabled != en {
                            hud_enabled = en;
                            hud_dirty = true;
                            dock_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetAudioMode(mode)) => {
                        if mode != AudioMode::Muted {
                            last_unmuted_audio = mode;
                        }
                        if audio_mode != mode {
                            audio_mode = mode;
                            dock_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetAppearance { scale_mul, opacity }) => {
                        if (user_scale - scale_mul).abs() > 0.001
                            || (user_opacity - opacity).abs() > 0.001
                        {
                            user_scale = scale_mul;
                            user_opacity = opacity;
                            hud_dirty = true;
                            board_dirty = true;
                            build_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetCombatState { enabled, active }) => {
                        combat_fade_enabled = enabled;
                        combat_active = active;
                    }
                    Ok(OverlayCmd::SetBoardHotkey(hk)) => {
                        if hk != cur_hotkey {
                            cur_hotkey = hk;
                            unsafe {
                                if hk2 != 0 {
                                    UnregisterHotKey(hwnd_toast, HOTKEY_BOARD_ID);
                                }
                                hk2 = match hk {
                                    OverlayHotkey::AltX => RegisterHotKey(
                                        hwnd_toast,
                                        HOTKEY_BOARD_ID,
                                        MOD_ALT | MOD_NOREPEAT,
                                        b'X' as u32,
                                    ),
                                    OverlayHotkey::Tilde => RegisterHotKey(
                                        hwnd_toast,
                                        HOTKEY_BOARD_ID,
                                        MOD_NOREPEAT,
                                        0xC0,
                                    ),
                                    OverlayHotkey::F9 => RegisterHotKey(
                                        hwnd_toast,
                                        HOTKEY_BOARD_ID,
                                        MOD_NOREPEAT,
                                        0x78,
                                    ),
                                };
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if hk1 != 0 {
                            unsafe { UnregisterHotKey(hwnd_toast, HOTKEY_ROSHAN_ID) };
                        }
                        if hk2 != 0 {
                            unsafe { UnregisterHotKey(hwnd_toast, HOTKEY_BOARD_ID) };
                        }
                        return;
                    }
                }
            }

            // Process clicks coming from the clickable floating Dock pill (Screenshot #12)
            let dock_clicks: Vec<u8> = DOCK_BRIDGE.with(|b| {
                let mut m = b.borrow_mut();
                if m.dirty {
                    dock_dirty = true;
                    m.dirty = false;
                }
                std::mem::take(&mut m.clicked)
            });
            for btn in dock_clicks {
                match btn {
                    0 => {
                        hud_enabled = !hud_enabled;
                        dock_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::ToggleHud);
                    }
                    1 => {
                        audio_mode = if audio_mode == AudioMode::Muted {
                            last_unmuted_audio
                        } else {
                            last_unmuted_audio = audio_mode;
                            AudioMode::Muted
                        };
                        dock_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::CycleAudio);
                    }
                    2 => {
                        board_visible = !board_visible;
                        board_dirty = true;
                        dock_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::ToggleBoard);
                    }
                    _ => {}
                }
            }

            // Process clicks coming from the In-Game Dota 2 Main Menu Role Pill overlay
            let menu_clicks: Vec<MenuClick> = MENU_BRIDGE.with(|b| {
                let mut m = b.borrow_mut();
                if m.dirty {
                    menu_dirty = true;
                    m.dirty = false;
                }
                std::mem::take(&mut m.clicks)
            });
            for mc in menu_clicks {
                match mc {
                    MenuClick::SelectRole(r) => {
                        menu_data.role = r;
                        menu_role_flash_at = Some(Instant::now());
                        menu_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::MenuSelectRole(r));
                    }
                    MenuClick::OpenApp => {
                        let _ = hk_tx.send(HotkeyEvent::MenuOpenApp);
                    }
                    MenuClick::StartSim => {
                        let _ = hk_tx.send(HotkeyEvent::MenuStartSimMatch);
                    }
                    MenuClick::ToggleBoard => {
                        let _ = hk_tx.send(HotkeyEvent::MenuToggleBoard);
                    }
                }
            }

            let draft_clicks: Vec<DraftClick> = DRAFT_BRIDGE.with(|b| {
                let mut m = b.borrow_mut();
                if m.dirty {
                    draft_dirty = true;
                    m.dirty = false;
                }
                std::mem::take(&mut m.clicks)
            });
            for dc in draft_clicks {
                match dc {
                    DraftClick::SelectRole(r) => {
                        draft_data.role = r;
                        draft_role_flash_at = Some(Instant::now());
                        draft_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::MenuSelectRole(r));
                    }
                    DraftClick::ToggleCard(idx) => {
                        draft_dirty = true;
                        let _ = hk_tx.send(HotkeyEvent::DraftToggleFavCard(idx));
                    }
                }
            }

            let pg_dismiss_clicks = POSTGAME_BRIDGE.with(|b| {
                let mut m = b.borrow_mut();
                if m.dirty {
                    postgame_dirty = true;
                    m.dirty = false;
                }
                let cnt = m.dismissed_clicks;
                m.dismissed_clicks = 0;
                cnt
            });
            if pg_dismiss_clicks > 0 {
                postgame_data.visible = false;
                postgame_dirty = true;
                let _ = hk_tx.send(HotkeyEvent::DismissPostGame);
            }

            if let Some(ref active) = active_toast {
                if active.started_at.elapsed() >= active.toast.duration {
                    active_toast = None;
                }
            }
            if active_toast.is_none() {
                while let Some((next_toast, queued_at)) = toast_queue.pop_front() {
                    // Skip delayed timed countdowns (e.g. queued "через 20 секунд" delayed by >4s).
                    let stale_countdown = next_toast.title.contains("через ")
                        && queued_at.elapsed() >= Duration::from_secs(4);
                    if stale_countdown {
                        continue;
                    }
                    activate_toast(next_toast, &mut active_toast, &audio, audio_mode);
                    break;
                }
            }

            if let Some(ref sk) = active_skill {
                if sk.started_at.elapsed() >= sk.duration {
                    active_skill = None;
                }
            }

            let dpi = unsafe { GetDpiForSystem() }.max(96) as f32;
            let scale = (dpi / 96.0).clamp(1.0, 2.5) * user_scale;
            let combat_dt = combat_alpha_last.elapsed().as_secs_f32().clamp(0.0, 0.1);
            combat_alpha_last = Instant::now();
            let combat_target = if combat_fade_enabled && combat_active {
                0.34_f32
            } else {
                1.0_f32
            };
            let lerp_rate = if combat_target < combat_alpha_mul { 6.5 } else { 2.4 };
            let step = (combat_dt * lerp_rate).min(1.0);
            combat_alpha_mul += (combat_target - combat_alpha_mul) * step;
            if (combat_target - combat_alpha_mul).abs() < 0.005 {
                combat_alpha_mul = combat_target;
            }
            let combat_win_alpha =
                (user_opacity * combat_alpha_mul * 255.0).round().clamp(34.0, 255.0) as u8;
            let minimap_win_alpha =
                ((0.48 + 0.52 * ((combat_alpha_mul - 0.34) / 0.66).clamp(0.0, 1.0)) * 255.0)
                    .round()
                    .clamp(120.0, 255.0) as u8;
            if combat_win_alpha != prev_combat_byte {
                prev_combat_byte = combat_win_alpha;
                hud_dirty = true;
                build_dirty = true;
                if board_visible {
                    board_dirty = true;
                }
            }
            if minimap_win_alpha != prev_minimap_byte {
                prev_minimap_byte = minimap_win_alpha;
                minimap_dirty = true;
            }
            DOCK_BRIDGE.with(|b| b.borrow_mut().scale = (dpi / 96.0).clamp(1.0, 2.5));
            MENU_BRIDGE.with(|b| b.borrow_mut().scale = (dpi / 96.0).clamp(1.0, 2.5));
            let vp = target_viewport_rect();

            // 1. Update Top Toast / Mini-HUD / Skill Pill Window
            let show_hud = hud_enabled && hud.visible;
            let show_toast = toasts_enabled && active_toast.is_some();
            let show_skill = toasts_enabled && active_skill.is_some();
            let toast_or_skill_active = show_toast || show_skill;

            if !show_hud && !show_toast && !show_skill {
                if toast_shown {
                    unsafe { ShowWindow(hwnd_toast, SW_HIDE) };
                    toast_shown = false;
                }
                prev_toast_or_skill = false;
            } else {
                if show_hud && last_hud_pulse_redraw.elapsed() >= Duration::from_millis(125) {
                    last_hud_pulse_redraw = Instant::now();
                    hud_dirty = true;
                }
                let need_topmost = !toast_shown || last_toast_topmost.elapsed() >= Duration::from_secs(2);
                let need_redraw = hud_dirty
                    || toast_or_skill_active
                    || prev_toast_or_skill != toast_or_skill_active
                    || !toast_shown
                    || need_topmost;
                prev_toast_or_skill = toast_or_skill_active;
                if need_redraw {
                    hud_dirty = false;
                    let width = (LOGICAL_W * scale).round() as i32;
                    let toast_tall = show_toast
                        && active_toast
                            .as_ref()
                            .map(|t| t.toast.title.contains('\n'))
                            .unwrap_or(false);
                    let logical_h = compute_overlay_logical_height(show_hud, show_skill, show_toast, toast_tall);
                    let height = (logical_h * scale).round() as i32;
                    let mut canvas = Canvas::new(width as usize, height as usize);
                    render_overlay_frame(
                        &mut canvas,
                        &fonts,
                        db_avatar.as_ref(),
                        scale,
                        active_toast.as_ref(),
                        active_skill.as_ref(),
                        show_hud.then_some(&hud),
                        hud_anim_started.elapsed().as_secs_f32(),
                        app_theme,
                    );
                    let (screen_x, screen_y) = compute_window_origin(position, vp, width, height, scale);
                    if need_topmost {
                        last_toast_topmost = Instant::now();
                    }
                    present_layered(
                        hwnd_toast,
                        &canvas,
                        screen_x,
                        screen_y,
                        combat_win_alpha,
                        !toast_shown,
                        need_topmost,
                    );
                    toast_shown = true;
                }
            }

            // 2. Update Centered 3-Column Coach Board Window
            if !hwnd_board.is_null() {
                if !board_visible {
                    if board_shown {
                        unsafe { ShowWindow(hwnd_board, SW_HIDE) };
                        board_shown = false;
                    }
                } else {
                    let need_topmost =
                        !board_shown || last_board_topmost.elapsed() >= Duration::from_secs(2);
                    if board_dirty || !board_shown || need_topmost {
                        if board_dirty || !board_shown {
                            board_dirty = false;
                            let bw = (BOARD_W * scale).round() as i32;
                            let bh = (BOARD_H * scale).round() as i32;
                            let mut bcanvas = Canvas::new(bw as usize, bh as usize);
                            render_coach_board(
                                &mut bcanvas,
                                &fonts,
                                db_avatar.as_ref(),
                                scale,
                                &board_data,
                                app_theme.colors(),
                            );
                            let bx = vp.0 + (vp.2 - bw) / 2;
                            let by = vp.1 + ((vp.3 as f32 * 0.24).round() as i32).max(80);
                            present_layered(
                                hwnd_board,
                                &bcanvas,
                                bx,
                                by,
                                combat_win_alpha,
                                !board_shown,
                                need_topmost,
                            );
                            board_shown = true;
                        } else {
                            unsafe {
                                SetWindowPos(
                                    hwnd_board,
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                        }
                        if need_topmost {
                            last_board_topmost = Instant::now();
                        }
                    }
                }
            }

            // 3. Horizontal In-Game Build Window aligned evenly above the Inventory
            if !hwnd_build.is_null() {
                let show_build_win = build_win_data.visible && !build_win_data.items.is_empty();
                if !show_build_win {
                    if build_shown {
                        unsafe { ShowWindow(hwnd_build, SW_HIDE) };
                        build_shown = false;
                    }
                } else {
                    let need_topmost =
                        !build_shown || last_build_topmost.elapsed() >= Duration::from_secs(2);
                    if build_dirty || !build_shown || need_topmost {
                        build_dirty = false;
                        let col_count = build_win_data.items.len().clamp(1, 5);
                        let has_counters = !build_win_data.counters.is_empty();
                        let has_footer = !build_win_data.focus_target.is_empty()
                            || !build_win_data.buyback_guard_msg.is_empty();
                        let (bx, by, bw, bh, bscale) = compute_build_window_layout_ext(
                            vp,
                            col_count,
                            has_counters,
                            has_footer,
                            minimap_on_left,
                            minimap_large,
                            user_scale,
                        );
                        let mut bcanvas = Canvas::new(bw as usize, bh as usize);
                        render_build_window(
                            &mut bcanvas,
                            &fonts,
                            bscale,
                            &build_win_data,
                            app_theme.colors(),
                        );
                        present_layered(
                            hwnd_build,
                            &bcanvas,
                            bx,
                            by,
                            combat_win_alpha,
                            !build_shown,
                            need_topmost,
                        );
                        build_shown = true;
                        if need_topmost {
                            last_build_topmost = Instant::now();
                        }
                    }
                }
            }

            // 4. Transparent Minimap Overlay (Enemy Presence Strip above minimap + Ward Spots + Missing Heroes + Enemy Wards)
            let has_enemy_strip = !minimap_data.enemy_strip.is_empty();
            let has_minimap_markers = minimap_data.in_match
                && ((minimap_wards_enabled
                    && (!minimap_data.ward_spots.is_empty()
                        || !minimap_data.friendly_wards.is_empty()))
                    || !minimap_data.missing_heroes.is_empty()
                    || !minimap_data.enemy_wards.is_empty()
                    || has_enemy_strip);
            if !hwnd_minimap.is_null() {
                if !has_minimap_markers {
                    if minimap_shown {
                        unsafe { ShowWindow(hwnd_minimap, SW_HIDE) };
                        minimap_shown = false;
                    }
                } else {
                    let need_topmost =
                        !minimap_shown || last_minimap_topmost.elapsed() >= Duration::from_secs(2);
                    let ward_animating = !minimap_data.enemy_wards.is_empty();
                    if minimap_dirty || !minimap_shown || need_topmost || ward_animating {
                        minimap_dirty = false;
                        let (mx, my, mw, mh) =
                            crate::vision::minimap_rect_in_viewport(vp, minimap_on_left, minimap_large);
                        let ms = (mw as f32 / 240.0).clamp(0.65, 1.8);
                        let strip_h = if has_enemy_strip {
                            (46.0 * ms).round() as i32
                        } else {
                            0
                        };
                        let pad_px = 14;
                        let win_w = mw + pad_px * 2;
                        let win_h = mh + pad_px * 2 + strip_h;
                        let mut mcanvas = Canvas::new(win_w as usize, win_h as usize);
                        render_minimap_overlay(
                            &mut mcanvas,
                            &fonts,
                            pad_px as f32,
                            (pad_px + strip_h) as f32,
                            mw as f32,
                            minimap_wards_enabled,
                            &minimap_data,
                            app_theme.colors(),
                        );
                        present_layered(
                            hwnd_minimap,
                            &mcanvas,
                            mx - pad_px,
                            my - pad_px - strip_h,
                            minimap_win_alpha,
                            !minimap_shown,
                            need_topmost,
                        );
                        minimap_shown = true;
                        if need_topmost {
                            last_minimap_topmost = Instant::now();
                        }
                    }
                }
            }

            // 5. Clickable 3-Button In-Game Quick Control Pill (Screenshot #12)
            let show_dock = !hwnd_dock.is_null() && (hud.in_match || board_visible);
            if !hwnd_dock.is_null() {
                if !show_dock {
                    if dock_shown {
                        unsafe { ShowWindow(hwnd_dock, SW_HIDE) };
                        dock_shown = false;
                    }
                } else {
                    let mut hovered = DOCK_BRIDGE.with(|b| b.borrow().hovered_btn);
                    if dock_shown && hovered != -1 {
                        let mut pt = POINT { x: 0, y: 0 };
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        };
                        let inside = unsafe {
                            GetCursorPos(&mut pt) != 0
                                && GetWindowRect(hwnd_dock, &mut rc) != 0
                                && pt.x >= rc.left
                                && pt.x < rc.right
                                && pt.y >= rc.top
                                && pt.y < rc.bottom
                        };
                        if !inside {
                            hovered = -1;
                            dock_dirty = true;
                            DOCK_BRIDGE.with(|b| b.borrow_mut().hovered_btn = -1);
                        }
                    }
                    let need_topmost =
                        !dock_shown || last_dock_topmost.elapsed() >= Duration::from_secs(2);
                    let dock_scale = (dpi / 96.0).clamp(1.0, 2.5);
                    if dock_dirty || !dock_shown || need_topmost {
                        dock_dirty = false;
                        let dw = (DOCK_W * dock_scale).round() as i32;
                        let dh = (DOCK_H * dock_scale).round() as i32;
                        let mut dcanvas = Canvas::new(dw as usize, dh as usize);
                        render_dock_pill(
                            &mut dcanvas,
                            db_avatar.as_ref(),
                            dock_scale,
                            hud_enabled,
                            audio_mode == AudioMode::Muted,
                            board_visible,
                            hovered,
                            app_theme.colors(),
                        );
                        let dx = vp.0 + vp.2 - dw - (14.0 * dock_scale).round() as i32;
                        let dy = vp.1 + ((vp.3 as f32 * 0.14).round() as i32).max(96);
                        present_layered(hwnd_dock, &dcanvas, dx, dy, 255, !dock_shown, need_topmost);
                        dock_shown = true;
                        if need_topmost {
                            last_dock_topmost = Instant::now();
                        }
                    }
                }
            }

            // 6. Clickable In-Game Dota 2 Main Menu Role Pill Bar
            let dota_fg = is_dota_foreground();
            let gsi_live = menu_data.live_dot[1] > 150;
            let show_menu = !hwnd_menu.is_null()
                && menu_data.visible
                && gsi_live
                && !hud.in_match
                && !draft_data.visible
                && dota_fg;
            let mut menu_animating = false;
            if !hwnd_menu.is_null() {
                if !show_menu {
                    if menu_shown {
                        unsafe { ShowWindow(hwnd_menu, SW_HIDE) };
                        menu_shown = false;
                    }
                    menu_hover_anims = [0.0; 8];
                } else {
                    let now_menu = Instant::now();
                    if !menu_shown {
                        menu_anim_started = now_menu;
                        menu_last_frame = now_menu;
                        menu_dirty = true;
                    }
                    let dt = (now_menu - menu_last_frame).as_secs_f32().clamp(0.001, 0.08);
                    menu_last_frame = now_menu;

                    let (mut menu_hovered, menu_expanded, cur_menu_role) = MENU_BRIDGE.with(|b| {
                        let m = b.borrow();
                        (m.hovered_id, m.expanded, m.role)
                    });
                    if menu_shown && menu_hovered != -1 {
                        let mut pt = POINT { x: 0, y: 0 };
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        };
                        let inside = unsafe {
                            GetCursorPos(&mut pt) != 0
                                && GetWindowRect(hwnd_menu, &mut rc) != 0
                                && pt.x >= rc.left
                                && pt.x < rc.right
                                && pt.y >= rc.top
                                && pt.y < rc.bottom
                        };
                        if !inside {
                            menu_hovered = -1;
                            menu_dirty = true;
                            MENU_BRIDGE.with(|b| b.borrow_mut().hovered_id = -1);
                        }
                    }

                    let exp_target = if menu_expanded { 1.0 } else { 0.0 };
                    let exp_step = (dt * 10.5).min(1.0);
                    let prev_exp = menu_expand_anim;
                    menu_expand_anim += (exp_target - menu_expand_anim) * exp_step;
                    if (exp_target - menu_expand_anim).abs() < 0.003 {
                        menu_expand_anim = exp_target;
                    }
                    if (menu_expand_anim - prev_exp).abs() > 0.0005 {
                        menu_dirty = true;
                    }

                    let hover_slot: Option<usize> = match menu_hovered {
                        0 => Some(0),
                        10..=13 => Some((menu_hovered - 6) as usize),
                        _ => None,
                    };
                    let hov_step = (dt * 14.0).min(1.0);
                    for (idx, h) in menu_hover_anims.iter_mut().enumerate() {
                        let tgt = if hover_slot == Some(idx) { 1.0 } else { 0.0 };
                        let prev_h = *h;
                        *h += (tgt - *h) * hov_step;
                        if (tgt - *h).abs() < 0.003 {
                            *h = tgt;
                        }
                        if (*h - prev_h).abs() > 0.0005 {
                            menu_dirty = true;
                        }
                    }

                    if let Some(flash_t) = menu_role_flash_at {
                        menu_dirty = true;
                        if flash_t.elapsed().as_secs_f32() >= 0.56 {
                            menu_role_flash_at = None;
                        }
                    }

                    let anim_secs = menu_anim_started.elapsed().as_secs_f32();
                    menu_animating = true;
                    let open_ease = ease_out_cubic((anim_secs / 0.28).clamp(0.0, 1.0));
                    let role_flash = menu_role_flash_at
                        .map(|t| (1.0 - (t.elapsed().as_secs_f32() / 0.56)).clamp(0.0, 1.0))
                        .unwrap_or(0.0);

                    let need_topmost =
                        !menu_shown || last_menu_topmost.elapsed() >= Duration::from_secs(2);
                    // Smooth 60 FPS animation loop when main menu role bar is visible.
                    let pulse_due = last_menu_pulse_redraw.elapsed() >= Duration::from_millis(16);
                    if menu_dirty || need_topmost || pulse_due {
                        menu_dirty = false;
                        last_menu_pulse_redraw = Instant::now();
                        let mscale = (dpi / 96.0).clamp(1.0, 2.5);
                        let mw = (MENU_W * mscale).round() as i32;
                        let exp_vis = ease_out_cubic(menu_expand_anim);
                        let mh_log =
                            MENU_H_COLLAPSED + (MENU_H_EXPANDED - MENU_H_COLLAPSED) * exp_vis;
                        let mh = (mh_log * mscale).round().max(1.0) as i32;
                        let mut mcanvas = Canvas::new(mw as usize, mh as usize);
                        render_in_game_menu_overlay(
                            &mut mcanvas,
                            &fonts,
                            mscale,
                            cur_menu_role,
                            menu_expanded,
                            &menu_hover_anims,
                            exp_vis,
                            anim_secs,
                            role_flash,
                            db_avatar.as_ref(),
                            menu_data.live_dot,
                            menu_data.theme.colors(),
                        );
                        let mx = vp.0 + (vp.2 - mw) / 2;
                        let base_y = vp.1 + ((48.0 * (vp.3 as f32 / 1080.0).max(0.5)).round() as i32);
                        let slide_y = ((1.0 - open_ease) * (-12.0 * mscale)).round() as i32;
                        let my = base_y + slide_y;
                        let alpha = (255.0 * open_ease).round().clamp(0.0, 255.0) as u8;
                        present_layered(hwnd_menu, &mcanvas, mx, my, alpha, !menu_shown, need_topmost);
                        menu_shown = true;
                        if need_topmost {
                            last_menu_topmost = Instant::now();
                        }
                    }
                }
            }

            // 7. In-Game Hero Pick / Draft Picker Overlay (Bottom under hero grid)
            let show_draft = !hwnd_draft.is_null() && draft_data.visible && dota_fg;
            let mut draft_animating = false;
            if !hwnd_draft.is_null() {
                if !show_draft {
                    if draft_shown {
                        unsafe { ShowWindow(hwnd_draft, SW_HIDE) };
                        draft_shown = false;
                    }
                    draft_hover_anims = [0.0; 10];
                } else {
                    let now_draft = Instant::now();
                    if !draft_shown {
                        draft_anim_started = now_draft;
                        draft_last_frame = now_draft;
                        draft_dirty = true;
                    }
                    let dt = (now_draft - draft_last_frame).as_secs_f32().clamp(0.001, 0.08);
                    draft_last_frame = now_draft;

                    let mut draft_hovered = DRAFT_BRIDGE.with(|b| b.borrow().hovered_id);
                    if draft_shown && draft_hovered != -1 {
                        let mut pt = POINT { x: 0, y: 0 };
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        };
                        let inside = unsafe {
                            GetCursorPos(&mut pt) != 0
                                && GetWindowRect(hwnd_draft, &mut rc) != 0
                                && pt.x >= rc.left
                                && pt.x < rc.right
                                && pt.y >= rc.top
                                && pt.y < rc.bottom
                        };
                        if !inside {
                            draft_hovered = -1;
                            draft_dirty = true;
                            DRAFT_BRIDGE.with(|b| b.borrow_mut().hovered_id = -1);
                        }
                    }

                    let hov_idx: Option<usize> = match draft_hovered {
                        0..=4 => Some(draft_hovered as usize),
                        10..=14 => Some((draft_hovered - 5) as usize),
                        _ => None,
                    };
                    let hov_step = (dt * 12.0).min(1.0);
                    for (idx, h) in draft_hover_anims.iter_mut().enumerate() {
                        let tgt = if hov_idx == Some(idx) { 1.0 } else { 0.0 };
                        let prev = *h;
                        *h += (tgt - *h) * hov_step;
                        if (tgt - *h).abs() < 0.005 {
                            *h = tgt;
                        }
                        if (*h - prev).abs() > 0.001 {
                            draft_dirty = true;
                            draft_animating = true;
                        }
                    }

                    if let Some(flash_t) = draft_role_flash_at {
                        draft_animating = true;
                        draft_dirty = true;
                        if flash_t.elapsed().as_secs_f32() >= 0.48 {
                            draft_role_flash_at = None;
                        }
                    }

                    let anim_secs = draft_anim_started.elapsed().as_secs_f32();
                    if anim_secs < 0.28 {
                        draft_animating = true;
                        draft_dirty = true;
                    }
                    let open_ease = ease_out_cubic((anim_secs / 0.24).clamp(0.0, 1.0));
                    let role_flash = draft_role_flash_at
                        .map(|t| (1.0 - (t.elapsed().as_secs_f32() / 0.48)).clamp(0.0, 1.0))
                        .unwrap_or(0.0);

                    let need_topmost =
                        !draft_shown || last_draft_topmost.elapsed() >= Duration::from_secs(2);
                    let pulse_due = last_draft_pulse_redraw.elapsed() >= Duration::from_millis(160);
                    if draft_dirty || need_topmost || pulse_due {
                        draft_dirty = false;
                        last_draft_pulse_redraw = Instant::now();
                        let dscale = (dpi / 96.0).clamp(1.0, 2.5);
                        DRAFT_BRIDGE.with(|b| b.borrow_mut().scale = dscale);
                        let dw = (DRAFT_W * dscale).round() as i32;
                        let dh = (DRAFT_H * dscale).round() as i32;
                        let mut dcanvas = Canvas::new(dw as usize, dh as usize);
                        render_draft_overlay(
                            &mut dcanvas,
                            &fonts,
                            dscale,
                            &draft_data,
                            &draft_hover_anims,
                            draft_hovered,
                            anim_secs,
                            role_flash,
                            db_avatar.as_ref(),
                        );
                        let dx = vp.0
                            + ((vp.2 as f32 * 0.365) - (dw as f32 * 0.5))
                                .round()
                                .clamp(12.0, (vp.2 - dw - 12).max(12) as f32) as i32;
                        let base_y = vp.1 + ((vp.3 as f32 * 0.742).round() as i32);
                        let slide_y = ((1.0 - open_ease) * (10.0 * dscale)).round() as i32;
                        let dy = (base_y + slide_y).min(vp.1 + vp.3 - dh - 8);
                        let alpha = (255.0 * open_ease).round().clamp(0.0, 255.0) as u8;
                        present_layered(
                            hwnd_draft,
                            &dcanvas,
                            dx,
                            dy,
                            alpha,
                            !draft_shown,
                            need_topmost,
                        );
                        draft_shown = true;
                        if need_topmost {
                            last_draft_topmost = Instant::now();
                        }
                    }
                }
            }

            // 8. Persistent Post-Game Summary Card Window (stays visible after match until closed)
            let show_postgame = !hwnd_postgame.is_null() && postgame_data.visible;
            let mut postgame_animating = false;
            if !hwnd_postgame.is_null() {
                if !show_postgame {
                    if postgame_shown {
                        unsafe { ShowWindow(hwnd_postgame, SW_HIDE) };
                        postgame_shown = false;
                    }
                    postgame_close_hover_anim = 0.0;
                } else {
                    let now_pg = Instant::now();
                    if !postgame_shown {
                        postgame_anim_started = now_pg;
                        postgame_last_frame = now_pg;
                        postgame_dirty = true;
                    }
                    let dt = (now_pg - postgame_last_frame).as_secs_f32().clamp(0.001, 0.08);
                    postgame_last_frame = now_pg;

                    let mut close_hov = POSTGAME_BRIDGE.with(|b| b.borrow().close_hovered);
                    if postgame_shown && close_hov {
                        let mut pt = POINT { x: 0, y: 0 };
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        };
                        let inside = unsafe {
                            GetCursorPos(&mut pt) != 0
                                && GetWindowRect(hwnd_postgame, &mut rc) != 0
                                && pt.x >= rc.left
                                && pt.x < rc.right
                                && pt.y >= rc.top
                                && pt.y < rc.bottom
                        };
                        if !inside {
                            close_hov = false;
                            postgame_dirty = true;
                            POSTGAME_BRIDGE.with(|b| b.borrow_mut().close_hovered = false);
                        }
                    }
                    let tgt_hov = if close_hov { 1.0 } else { 0.0 };
                    let prev_h = postgame_close_hover_anim;
                    postgame_close_hover_anim += (tgt_hov - postgame_close_hover_anim) * (dt * 12.0).min(1.0);
                    if (tgt_hov - postgame_close_hover_anim).abs() < 0.005 {
                        postgame_close_hover_anim = tgt_hov;
                    }
                    if (postgame_close_hover_anim - prev_h).abs() > 0.001 {
                        postgame_dirty = true;
                        postgame_animating = true;
                    }

                    let anim_secs = postgame_anim_started.elapsed().as_secs_f32();
                    if anim_secs < 0.30 {
                        postgame_animating = true;
                        postgame_dirty = true;
                    }
                    let open_ease = ease_out_cubic((anim_secs / 0.26).clamp(0.0, 1.0));
                    let need_topmost = !postgame_shown || last_postgame_topmost.elapsed() >= Duration::from_secs(2);
                    if postgame_dirty || need_topmost {
                        postgame_dirty = false;
                        let pg_scale = (dpi / 96.0).clamp(1.0, 2.5);
                        POSTGAME_BRIDGE.with(|b| b.borrow_mut().scale = pg_scale);
                        let pw = (POSTGAME_W * pg_scale).round() as i32;
                        let ph = (POSTGAME_H * pg_scale).round() as i32;
                        let mut pcanvas = Canvas::new(pw as usize, ph as usize);
                        render_postgame_overlay(
                            &mut pcanvas,
                            &fonts,
                            pg_scale,
                            &postgame_data,
                            postgame_close_hover_anim,
                            db_avatar.as_ref(),
                            app_theme.colors(),
                        );
                        let px = vp.0 + ((vp.2 - pw) / 2);
                        let slide_y = ((1.0 - open_ease) * (14.0 * pg_scale)).round() as i32;
                        let py = (vp.1 + ((vp.3 - ph) / 2) + slide_y)
                            .clamp(vp.1 + 16, (vp.1 + vp.3 - ph - 16).max(vp.1 + 16));
                        let alpha = (255.0 * open_ease).round().clamp(0.0, 255.0) as u8;
                        present_layered(
                            hwnd_postgame,
                            &pcanvas,
                            px,
                            py,
                            alpha,
                            !postgame_shown,
                            need_topmost,
                        );
                        postgame_shown = true;
                        if need_topmost {
                            last_postgame_topmost = Instant::now();
                        }
                    }
                }
            }

            let sleep_ms = if toast_or_skill_active || menu_animating || draft_animating || postgame_animating {
                15
            } else {
                26
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        const WM_ERASEBKGND: u32 = 0x0014;
        const WM_MOUSEACTIVATE: u32 = 0x0021;
        const WM_NCHITTEST: u32 = 0x0084;
        const WM_MOUSEMOVE: u32 = 0x0200;
        const WM_LBUTTONDOWN: u32 = 0x0201;
        const WM_LBUTTONUP: u32 = 0x0202;
        const WM_MOUSELEAVE: u32 = 0x02A3;
        const HTCLIENT: LRESULT = 1;
        const HTTRANSPARENT: LRESULT = -1;
        const MA_NOACTIVATE: LRESULT = 3;

        let is_dock = DOCK_BRIDGE.with(|b| b.borrow().hwnd_dock == hwnd as isize);
        let is_menu = MENU_BRIDGE.with(|b| b.borrow().hwnd_menu == hwnd as isize);
        let is_draft = DRAFT_BRIDGE.with(|b| b.borrow().hwnd_draft == hwnd as isize);
        let is_postgame = POSTGAME_BRIDGE.with(|b| b.borrow().hwnd_postgame == hwnd as isize);

        match msg {
            WM_NCHITTEST => {
                if is_dock || is_menu || is_draft || is_postgame {
                    HTCLIENT
                } else {
                    HTTRANSPARENT
                }
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE,
            WM_ERASEBKGND => 1,
            WM_MOUSEMOVE if is_dock => {
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                DOCK_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let slot = dock_hit_slot(y, m.scale);
                    if m.hovered_btn != slot {
                        m.hovered_btn = slot;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSEMOVE if is_menu => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                MENU_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let id = menu_hit_id(x, y, m.scale, m.expanded);
                    if m.hovered_id != id {
                        m.hovered_id = id;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSEMOVE if is_draft => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                DRAFT_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let id = draft_hit_id(x, y, m.scale);
                    if m.hovered_id != id {
                        m.hovered_id = id;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSEMOVE if is_postgame => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                POSTGAME_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let hov = postgame_close_hit(x, y, m.scale);
                    if m.close_hovered != hov {
                        m.close_hovered = hov;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSELEAVE if is_dock => {
                DOCK_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    if m.hovered_btn != -1 {
                        m.hovered_btn = -1;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSELEAVE if is_menu => {
                MENU_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    if m.hovered_id != -1 {
                        m.hovered_id = -1;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSELEAVE if is_draft => {
                DRAFT_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    if m.hovered_id != -1 {
                        m.hovered_id = -1;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_MOUSELEAVE if is_postgame => {
                POSTGAME_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    if m.close_hovered {
                        m.close_hovered = false;
                        m.dirty = true;
                    }
                });
                0
            }
            WM_LBUTTONDOWN if is_dock || is_menu || is_draft || is_postgame => 0,
            WM_LBUTTONUP if is_dock => {
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                DOCK_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let slot = dock_hit_slot(y, m.scale);
                    if (0..=2).contains(&slot) {
                        m.clicked.push(slot as u8);
                        m.dirty = true;
                    }
                });
                0
            }
            WM_LBUTTONUP if is_menu => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                MENU_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let id = menu_hit_id(x, y, m.scale, m.expanded);
                    match id {
                        0 => {
                            m.expanded = !m.expanded;
                            m.dirty = true;
                        }
                        1 => {
                            m.clicks.push(MenuClick::OpenApp);
                        }
                        2 => {
                            m.clicks.push(MenuClick::StartSim);
                        }
                        3 => {
                            m.clicks.push(MenuClick::ToggleBoard);
                        }
                        10..=13 => {
                            let idx = (id - 10) as usize;
                            let others: Vec<Role> =
                                Role::ALL.iter().copied().filter(|r| *r != m.role).collect();
                            if let Some(&picked) = others.get(idx) {
                                m.role = picked;
                                m.clicks.push(MenuClick::SelectRole(picked));
                                m.dirty = true;
                            }
                        }
                        _ => {}
                    }
                });
                0
            }
            WM_LBUTTONUP if is_draft => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                DRAFT_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    let id = draft_hit_id(x, y, m.scale);
                    match id {
                        0..=4 => {
                            if let Some(&picked) = Role::ALL.get(id as usize) {
                                m.role = picked;
                                m.clicks.push(DraftClick::SelectRole(picked));
                                m.dirty = true;
                            }
                        }
                        10..=14 => {
                            m.clicks.push(DraftClick::ToggleCard((id - 10) as usize));
                            m.dirty = true;
                        }
                        _ => {}
                    }
                });
                0
            }
            WM_LBUTTONUP if is_postgame => {
                let x = (lparam & 0xFFFF) as i16 as f32;
                let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
                POSTGAME_BRIDGE.with(|b| {
                    let mut m = b.borrow_mut();
                    if postgame_close_hit(x, y, m.scale) {
                        m.dismissed_clicks = m.dismissed_clicks.saturating_add(1);
                        m.dirty = true;
                    }
                });
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn draft_hit_id(x_px: f32, y_px: f32, scale: f32) -> i32 {
        let lx = x_px / scale.max(0.5);
        let ly = y_px / scale.max(0.5);
        if (6.0..=38.0).contains(&ly) {
            for i in 0..5 {
                let x0 = 90.0 + i as f32 * 76.0;
                if (x0..=(x0 + 72.0)).contains(&lx) {
                    return i as i32;
                }
            }
        }
        if (53.0..=141.0).contains(&ly) {
            for i in 0..5 {
                let x0 = 12.0 + i as f32 * 113.0;
                if (x0..=(x0 + 107.0)).contains(&lx) {
                    return 10 + i as i32;
                }
            }
        }
        -1
    }

    fn postgame_close_hit(x_px: f32, y_px: f32, scale: f32) -> bool {
        let lx = x_px / scale.max(0.5);
        let ly = y_px / scale.max(0.5);
        (POSTGAME_W - 118.0..=POSTGAME_W - 12.0).contains(&lx) && (12.0..=42.0).contains(&ly)
    }

    fn render_postgame_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        scale: f32,
        data: &PostGameOverlayData,
        close_hover_anim: f32,
        db_avatar: Option<&DecodedIcon>,
        pal: &ThemePalette,
    ) {
        let pad = 4.0 * scale;
        let w = POSTGAME_W * scale - pad * 2.0;
        let h = POSTGAME_H * scale - pad * 2.0;
        let (x0, y0) = (pad, pad);

        c.draw_card(
            x0,
            y0,
            w,
            h,
            14.0 * scale,
            c32_rgba(pal.sidebar_bg, 246),
            c32_rgba(pal.border_accent, 248),
        );

        let grade_col = match data.grade.as_str() {
            "S" => c32_rgba(pal.gold, 255),
            "A" => c32_rgba(pal.green, 255),
            "B" => [96, 178, 246, 255],
            _ => c32_rgba(pal.red, 255),
        };
        // Top glow accent bar
        c.fill_rounded_rect(
            x0 + 22.0 * scale,
            y0 + 1.0 * scale,
            w - 44.0 * scale,
            2.4 * scale,
            1.2 * scale,
            grade_col,
        );

        // Header row: Logo / Hero portrait / Title / Result / Grade / Close button
        let mut hx = x0 + 14.0 * scale;
        let hy = y0 + 14.0 * scale;
        if let Some(av) = db_avatar {
            c.blit_icon_rounded(hx, hy, 24.0 * scale, 24.0 * scale, 6.0 * scale, av, 0.96);
            hx += 30.0 * scale;
        }
        if let Some(ref hic) = data.hero_icon {
            c.blit_icon_rounded_styled(hx, hy - 1.0 * scale, 46.0 * scale, 26.0 * scale, 5.5 * scale, hic, 1.0, false);
            c.stroke_rounded_rect(hx, hy - 1.0 * scale, 46.0 * scale, 26.0 * scale, 5.5 * scale, 1.0 * scale, grade_col);
            hx += 54.0 * scale;
        }
        let header_title = format!("КАРТОЧКА МАТЧА · {}", data.hero_name);
        c.draw_text_clipped(
            fonts.bold(),
            &header_title,
            hx,
            hy + 7.5 * scale,
            13.5 * scale,
            c32_rgba(pal.text, 255),
            215.0 * scale,
        );
        let role_outcome = match data.match_won {
            Some(true) => format!("{} · ПОБЕДА · {}", data.role_label, data.duration_label),
            Some(false) => format!("{} · ПОРАЖЕНИЕ · {}", data.role_label, data.duration_label),
            None => format!("{} · МАТЧ ЗАВЕРШЁН · {}", data.role_label, data.duration_label),
        };
        let sub_col = match data.match_won {
            Some(true) => c32_rgba(pal.green, 245),
            Some(false) => c32_rgba(pal.red, 245),
            None => c32_rgba(pal.muted, 245),
        };
        c.draw_text_clipped(
            fonts.bold(),
            &role_outcome,
            hx,
            hy + 22.0 * scale,
            10.2 * scale,
            sub_col,
            230.0 * scale,
        );

        // Close button (top right)
        let close_w = 94.0 * scale;
        let close_h = 26.0 * scale;
        let close_x = x0 + w - close_w - 12.0 * scale;
        let close_y = y0 + 13.0 * scale;
        let hover_mix = close_hover_anim.clamp(0.0, 1.0);
        let close_bg = [
            (48.0 + 120.0 * hover_mix) as u8,
            (38.0 + 12.0 * hover_mix) as u8,
            (54.0 + 16.0 * hover_mix) as u8,
            238,
        ];
        c.draw_card(
            close_x,
            close_y,
            close_w,
            close_h,
            8.0 * scale,
            close_bg,
            c32_rgba(pal.red, (140.0 + 110.0 * hover_mix) as u8),
        );
        let close_lbl = "Закрыть ×";
        let clw = c.measure_text(fonts.bold(), close_lbl, 10.6 * scale);
        c.draw_text(
            fonts.bold(),
            close_lbl,
            close_x + (close_w - clw) * 0.5,
            close_y + close_h * 0.5,
            10.6 * scale,
            [248, 242, 246, 255],
        );

        // Stylized Grade pill just left of Close button
        let rank_w = 68.0 * scale;
        let rank_x = close_x - rank_w - 8.0 * scale;
        c.draw_card(
            rank_x,
            close_y,
            rank_w,
            close_h,
            8.0 * scale,
            [grade_col[0] / 5, grade_col[1] / 5, grade_col[2] / 5, 240],
            grade_col,
        );
        let rank_lbl = format!("{} · {}", data.grade, data.score_total);
        let rlw = c.measure_text(fonts.bold(), &rank_lbl, 11.2 * scale);
        c.draw_text(
            fonts.bold(),
            &rank_lbl,
            rank_x + (rank_w - rlw) * 0.5,
            close_y + close_h * 0.5,
            11.2 * scale,
            grade_col,
        );

        // Divider + 4 Compact Stat Cards
        let stats_y = y0 + 50.0 * scale;
        let stat_w = (w - 28.0 * scale - 18.0 * scale) / 4.0;
        let stat_h = 38.0 * scale;
        let stat_items = [
            ("КДА", data.kda_label.as_str(), c32_rgba(pal.text, 255)),
            ("ЭКОНОМИКА", data.gpm_xpm_label.as_str(), c32_rgba(pal.gold, 255)),
            ("КРИПЫ", data.cs_label.as_str(), [120, 206, 252, 255]),
            ("ДЛИТЕЛЬНОСТЬ", data.duration_label.as_str(), c32_rgba(pal.muted, 255)),
        ];
        for (i, (lbl, val, col)) in stat_items.iter().enumerate() {
            let sx = x0 + 14.0 * scale + i as f32 * (stat_w + 6.0 * scale);
            c.draw_card(sx, stats_y, stat_w, stat_h, 7.0 * scale, c32_rgba(pal.card_alt, 232), c32_rgba(pal.border, 190));
            c.draw_text_clipped(fonts.bold(), lbl, sx + 8.0 * scale, stats_y + 11.0 * scale, 8.2 * scale, c32_rgba(pal.muted, 235), stat_w - 14.0 * scale);
            c.draw_text_clipped(fonts.bold(), val, sx + 8.0 * scale, stats_y + 26.5 * scale, 11.2 * scale, *col, stat_w - 14.0 * scale);
        }

        // 4 Sub-score bars in a clean 2x2 grid
        let bars_y = stats_y + stat_h + 10.0 * scale;
        let bar_col_w = (w - 28.0 * scale - 10.0 * scale) / 2.0;
        for (i, (title, val)) in data.sub_scores.iter().enumerate() {
            let col_idx = i % 2;
            let row_idx = i / 2;
            let bx = x0 + 14.0 * scale + col_idx as f32 * (bar_col_w + 10.0 * scale);
            let by = bars_y + row_idx as f32 * 26.0 * scale;
            let bar_color = if *val >= 82 {
                c32_rgba(pal.green, 255)
            } else if *val >= 65 {
                c32_rgba(pal.gold, 255)
            } else {
                c32_rgba(pal.red, 255)
            };
            c.draw_text(fonts.bold(), title, bx, by + 6.0 * scale, 9.8 * scale, c32_rgba(pal.text, 240));
            let val_str = format!("{val}/100");
            let vtw = c.measure_text(fonts.bold(), &val_str, 9.6 * scale);
            c.draw_text(fonts.bold(), &val_str, bx + bar_col_w - vtw, by + 6.0 * scale, 9.6 * scale, bar_color);
            c.fill_rounded_rect(bx, by + 13.5 * scale, bar_col_w, 5.5 * scale, 2.7 * scale, [40, 38, 52, 245]);
            let fw = (bar_col_w * (*val as f32 / 100.0)).max(6.0 * scale);
            c.fill_rounded_rect(bx, by + 13.5 * scale, fw, 5.5 * scale, 2.7 * scale, bar_color);
        }

        // Achievement badges strip
        let mut cursor_y = bars_y + 56.0 * scale;
        if !data.badges.is_empty() {
            let mut bx = x0 + 14.0 * scale;
            for badge in data.badges.iter().take(4) {
                let bw = c.measure_text(fonts.bold(), badge, 9.0 * scale) + 14.0 * scale;
                if bx + bw > x0 + w - 14.0 * scale {
                    break;
                }
                let is_warn = badge.contains("Риск") || badge.contains("Застой");
                let bg = if is_warn { [58, 28, 36, 236] } else { [32, 52, 42, 236] };
                let fg = if is_warn { c32_rgba(pal.red, 255) } else { c32_rgba(pal.green, 255) };
                c.fill_rounded_rect(bx, cursor_y, bw, 17.0 * scale, 5.0 * scale, bg);
                c.draw_text(fonts.bold(), badge, bx + 7.0 * scale, cursor_y + 8.5 * scale, 9.0 * scale, fg);
                bx += bw + 6.0 * scale;
            }
            cursor_y += 24.0 * scale;
        }

        // 3 Actionable takeaways
        for line in &data.takeaways {
            c.fill_circle(x0 + 19.0 * scale, cursor_y + 7.0 * scale, 2.3 * scale, grade_col);
            c.draw_text_clipped(
                fonts.regular(),
                line,
                x0 + 27.0 * scale,
                cursor_y + 7.0 * scale,
                11.0 * scale,
                c32_rgba(pal.text, 245),
                w - 42.0 * scale,
            );
            cursor_y += 18.5 * scale;
        }

        // Bottom focus callout for next match
        let focus_y = (y0 + h - 38.0 * scale).max(cursor_y + 4.0 * scale);
        c.draw_card(
            x0 + 14.0 * scale,
            focus_y,
            w - 28.0 * scale,
            26.0 * scale,
            7.0 * scale,
            [36, 30, 48, 242],
            c32_rgba(pal.border_accent, 215),
        );
        c.draw_text_clipped(
            fonts.bold(),
            &data.next_game_focus,
            x0 + 24.0 * scale,
            focus_y + 13.0 * scale,
            10.2 * scale,
            c32_rgba(pal.gold, 255),
            w - 48.0 * scale,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_draft_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        scale: f32,
        data: &DraftOverlayData,
        hover_anims: &[f32; 10],
        hovered_id: i32,
        anim_secs: f32,
        role_flash: f32,
        db_avatar: Option<&DecodedIcon>,
    ) {
        let pal = data.theme.colors();

        // Row 1: Specular Role Selector Capsule (`y = 4..42`)
        let pill_x = 4.0 * scale;
        let pill_y = 4.0 * scale;
        let pill_w = (DRAFT_W - 8.0) * scale;
        let pill_h = 38.0 * scale;
        let shimmer_u = ((anim_secs / 3.4) % 1.0).clamp(0.0, 1.0);
        let shimmer_cx = pill_x + 28.0 * scale + (pill_w - 56.0 * scale) * shimmer_u;
        let shimmer_alpha = (1.0 - ((shimmer_u - 0.5).abs() * 2.0).powf(1.6)).clamp(0.0, 1.0);
        let top_fill = lerp_rgba(c32_rgba(pal.card_hero, 246), c32_rgba(pal.card, 246), 0.28);
        let bot_fill = c32_rgba(pal.sidebar_bg, 248);
        let border_col = lerp_rgba(c32_rgba(pal.border, 236), c32_rgba(pal.border_accent, 246), 0.65);
        let shimmer_col = lerp_rgba(c32_rgba(pal.accent_hover, 180), [255, 255, 255, 210], 0.45);
        c.draw_themed_capsule(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            19.0 * scale,
            top_fill,
            bot_fill,
            border_col,
            c32_rgba(pal.accent, 28),
            shimmer_cx,
            shimmer_alpha,
            shimmer_col,
            scale,
        );

        let av_x = pill_x + 10.0 * scale;
        let av_y = pill_y + 7.5 * scale;
        let av_sz = 23.0 * scale;
        c.fill_rounded_rect(
            av_x - 1.5 * scale,
            av_y - 1.5 * scale,
            av_sz + 3.0 * scale,
            av_sz + 3.0 * scale,
            6.5 * scale,
            c32_rgba(pal.accent, 52),
        );
        if let Some(av) = db_avatar {
            c.blit_icon_rounded(av_x, av_y, av_sz, av_sz, 5.5 * scale, av, 1.0);
        } else {
            c.fill_rounded_rect(av_x, av_y, av_sz, av_sz, 5.5 * scale, c32_rgba(pal.accent, 235));
        }

        let bar_cy = pill_y + pill_h * 0.5;
        c.draw_text_clipped(
            fonts.bold(),
            "Роль:",
            42.0 * scale,
            bar_cy,
            11.0 * scale,
            c32_rgba(pal.muted, 235),
            44.0 * scale,
        );

        // 5 Clickable Role Pills
        for (idx, &r) in Role::ALL.iter().enumerate() {
            let active = r == data.role;
            let hov = hover_anims[idx];
            let rx = (90.0 + idx as f32 * 76.0) * scale;
            let ry = pill_y + 6.0 * scale;
            let rw = 72.0 * scale;
            let rh = 26.0 * scale;

            let r_top = if active {
                lerp_rgba(c32_rgba(pal.accent, 225), c32_rgba(pal.accent_hover, 240), 0.25 + role_flash * 0.4)
            } else {
                lerp_rgba(c32_rgba(pal.pill_bg, 235), c32_rgba(pal.toggle_on_bg, 245), hov)
            };
            let r_bot = if active {
                c32_rgba(pal.accent, 200)
            } else {
                lerp_rgba(c32_rgba(pal.card_alt, 235), c32_rgba(pal.pill_hover, 245), hov)
            };
            let r_border = if active {
                c32_rgba(pal.accent_hover, 250)
            } else {
                lerp_rgba(c32_rgba(pal.pill_border, 210), c32_rgba(pal.accent, 235), hov)
            };
            c.fill_rounded_rect_grad_v(rx, ry, rw, rh, 13.0 * scale, r_top, r_bot);
            c.stroke_rounded_rect(rx, ry, rw, rh, 13.0 * scale, 1.0 * scale, r_border);

            let fg = if active {
                [255, 255, 255, 255]
            } else {
                lerp_rgba(c32_rgba(pal.text, 235), c32_rgba(pal.accent_hover, 255), hov * 0.5)
            };
            draw_canvas_role_icon(c, r, rx + 12.5 * scale, bar_cy, 0.78 * scale, fg, r_bot);
            c.draw_text_clipped(
                fonts.bold(),
                r.label(),
                rx + 22.0 * scale,
                bar_cy,
                10.5 * scale,
                fg,
                47.0 * scale,
            );
        }

        // Right Status Chip (`МЕТА ТОП-5` vs `ПРОТИВ N`)
        let badge_x = 472.0 * scale;
        let badge_y = pill_y + 7.5 * scale;
        let badge_w = 102.0 * scale;
        let badge_h = 23.0 * scale;
        let (badge_txt, badge_col) = if data.is_meta_fallback || data.enemies_count == 0 {
            ("МЕТА ТОП-5".to_string(), c32_rgba(pal.gold, 245))
        } else {
            (
                format!("ПИК {}% ({})", data.ours_win_pct, data.enemies_count),
                c32_rgba(pal.green, 245),
            )
        };
        c.fill_rounded_rect(
            badge_x,
            badge_y,
            badge_w,
            badge_h,
            11.5 * scale,
            [badge_col[0], badge_col[1], badge_col[2], 32],
        );
        c.stroke_rounded_rect(
            badge_x,
            badge_y,
            badge_w,
            badge_h,
            11.5 * scale,
            1.0 * scale,
            [badge_col[0], badge_col[1], badge_col[2], 185],
        );
        let btw = c.measure_text(fonts.bold(), &badge_txt, 10.0 * scale);
        c.draw_text_clipped(
            fonts.bold(),
            &badge_txt,
            badge_x + ((badge_w - btw).max(6.0) * 0.5),
            bar_cy,
            10.0 * scale,
            badge_col,
            badge_w - 8.0 * scale,
        );

        // Row 2: Main 5-Hero Cards Container (`y = 46..162`)
        let box_x = 4.0 * scale;
        let box_y = 46.0 * scale;
        let box_w = (DRAFT_W - 8.0) * scale;
        let box_h = 116.0 * scale;
        c.draw_card(
            box_x,
            box_y,
            box_w,
            box_h,
            13.0 * scale,
            bot_fill,
            border_col,
        );
        c.fill_rounded_rect_grad_v(
            box_x + 1.0 * scale,
            box_y + 1.0 * scale,
            box_w - 2.0 * scale,
            box_h - 2.0 * scale,
            12.0 * scale,
            top_fill,
            bot_fill,
        );
        c.stroke_rounded_rect(
            box_x,
            box_y,
            box_w,
            box_h,
            13.0 * scale,
            1.1 * scale,
            border_col,
        );

        for idx in 0..5 {
            let cx = (12.0 + idx as f32 * 113.0) * scale;
            let cy = 53.0 * scale;
            let cw = 107.0 * scale;
            let ch = 85.0 * scale;
            let hov = hover_anims[5 + idx];

            let Some(hero) = data.heroes.get(idx) else {
                c.fill_rounded_rect(cx, cy, cw, ch, 8.0 * scale, c32_rgba(pal.card_alt, 140));
                c.stroke_rounded_rect(cx, cy, cw, ch, 8.0 * scale, 1.0 * scale, c32_rgba(pal.border, 120));
                continue;
            };

            let is_top = idx == 0;
            let card_top = lerp_rgba(
                c32_rgba(pal.card_alt, 240),
                c32_rgba(pal.toggle_on_bg, 248),
                hov.max(if is_top { 0.22 } else { 0.0 }),
            );
            let card_bot = c32_rgba(pal.bg, 244);
            let card_border = if is_top {
                lerp_rgba(c32_rgba(pal.accent, 210), c32_rgba(pal.accent_hover, 255), hov)
            } else {
                lerp_rgba(c32_rgba(pal.border, 195), c32_rgba(pal.accent, 235), hov)
            };
            c.fill_rounded_rect_grad_v(cx, cy, cw, ch, 8.0 * scale, card_top, card_bot);
            c.stroke_rounded_rect(cx, cy, cw, ch, 8.0 * scale, (1.0 + 0.4 * hov) * scale, card_border);

            // Portrait image (`99x52`)
            let px = cx + 4.0 * scale;
            let py = cy + 4.0 * scale;
            let pw = 99.0 * scale;
            let ph = 52.0 * scale;
            if let Some(ref ic) = hero.icon {
                c.blit_icon_rounded(px, py, pw, ph, 6.0 * scale, ic, 1.0);
            } else {
                c.fill_rounded_rect(px, py, pw, ph, 6.0 * scale, c32_rgba(pal.pill_bg, 230));
            }

            // Rank tag top-left (`#1..#5`)
            let rank_txt = format!("#{}", idx + 1);
            let rk_bg = if is_top {
                c32_rgba(pal.accent, 235)
            } else {
                [12, 16, 26, 210]
            };
            c.fill_rounded_rect(px + 3.0 * scale, py + 3.0 * scale, 22.0 * scale, 15.0 * scale, 4.5 * scale, rk_bg);
            c.draw_text_clipped(
                fonts.bold(),
                &rank_txt,
                px + 7.0 * scale,
                py + 10.5 * scale,
                9.5 * scale,
                [255, 255, 255, 255],
                18.0 * scale,
            );

            // Favorite star top-right
            if hero.is_favorite || hov > 0.25 {
                let star_col = if hero.is_favorite {
                    c32_rgba(pal.gold, 250)
                } else {
                    [230, 236, 245, (140.0 * hov) as u8]
                };
                draw_canvas_star(c, px + pw - 9.5 * scale, py + 9.5 * scale, 5.2 * scale, star_col);
            }

            // Match Percentage Pill bottom-right of portrait (`96%`)
            let pct_txt = format!("{}%", hero.fit_pct);
            let pct_col = if hero.fit_pct >= 88 {
                c32_rgba(pal.green, 255)
            } else if hero.fit_pct >= 78 {
                c32_rgba(pal.accent_hover, 255)
            } else {
                c32_rgba(pal.text, 235)
            };
            let pct_w = 34.0 * scale;
            let pct_h = 16.0 * scale;
            let pct_x = px + pw - pct_w - 3.0 * scale;
            let pct_y = py + ph - pct_h - 3.0 * scale;
            c.fill_rounded_rect(pct_x, pct_y, pct_w, pct_h, 5.0 * scale, [10, 14, 22, 225]);
            c.stroke_rounded_rect(
                pct_x,
                pct_y,
                pct_w,
                pct_h,
                5.0 * scale,
                0.9 * scale,
                [pct_col[0], pct_col[1], pct_col[2], 190],
            );
            let ptw = c.measure_text(fonts.bold(), &pct_txt, 10.0 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &pct_txt,
                pct_x + ((pct_w - ptw).max(2.0) * 0.5),
                pct_y + pct_h * 0.5,
                10.0 * scale,
                pct_col,
                pct_w - 4.0 * scale,
            );

            // Hero name below portrait
            c.draw_text_clipped(
                fonts.bold(),
                &hero.name,
                cx + 6.0 * scale,
                cy + 67.5 * scale,
                10.8 * scale,
                c32_rgba(pal.text, 255),
                cw - 12.0 * scale,
            );

            // Proportional rating meter at card bottom (`от лучшего к неплохому`)
            let bar_x = cx + 6.0 * scale;
            let bar_y = cy + ch - 6.0 * scale;
            let bar_w = cw - 12.0 * scale;
            c.fill_rounded_rect(bar_x, bar_y, bar_w, 3.0 * scale, 1.5 * scale, c32_rgba(pal.pill_bg, 220));
            let frac = ((hero.fit_pct as f32 - 50.0) / 50.0).clamp(0.18, 1.0);
            c.fill_rounded_rect(bar_x, bar_y, bar_w * frac, 3.0 * scale, 1.5 * scale, pct_col);
        }

        // Bottom Context Strip (`hovered` hero reason or `#1` best pick / Turbo-Bots Meta tag)
        let focus_idx = if (10..=14).contains(&hovered_id) {
            (hovered_id - 10) as usize
        } else {
            0
        };
        let footer_txt = if let Some(h) = data.heroes.get(focus_idx) {
            if data.is_meta_fallback && focus_idx == 0 && hovered_id < 10 {
                format!(
                    "Пики врагов скрыты — топ-5 мета для роли «{}»: №1 {} ({}%)",
                    data.role.label(),
                    h.name,
                    h.fit_pct
                )
            } else if !data.enemy_summary.is_empty() && hovered_id < 10 {
                format!(
                    "Против {}: №1 {} ({}%) — {}",
                    data.enemy_summary, h.name, h.fit_pct, h.reason
                )
            } else {
                format!("{} ({}%) — {}", h.name, h.fit_pct, h.reason)
            }
        } else {
            format!("Подбор героев для роли «{}»", data.role.label())
        };
        c.draw_text_clipped(
            fonts.regular(),
            &footer_txt,
            14.0 * scale,
            149.5 * scale,
            10.2 * scale,
            c32_rgba(pal.muted, 240),
            (DRAFT_W - 28.0) * scale,
        );
    }

    fn menu_hit_id(x_px: f32, y_px: f32, scale: f32, expanded: bool) -> i32 {
        let lx = x_px / scale.max(0.5);
        let ly = y_px / scale.max(0.5);
        if (6.0..=56.0).contains(&ly) && (12.0..=344.0).contains(&lx) {
            return 0;
        }
        if expanded && (58.0..=152.0).contains(&ly) {
            for i in 0..4 {
                let x0 = 16.0 + i as f32 * 83.0;
                if (x0..=(x0 + 76.0)).contains(&lx) {
                    return 10 + i as i32;
                }
            }
        }
        -1
    }

    fn draw_canvas_role_icon(c: &mut Canvas, role: Role, cx: f32, cy: f32, s: f32, fg: [u8; 4], cutout: [u8; 4]) {
        match role {
            Role::Carry => {
                c.draw_line_thick(cx - 5.5 * s, cy + 5.5 * s, cx + 6.5 * s, cy - 6.5 * s, 1.8 * s, fg);
                c.draw_line_thick(cx - 4.0 * s, cy - 1.0 * s, cx + 1.0 * s, cy + 4.0 * s, 1.2 * s, fg);
                c.fill_circle(cx - 6.0 * s, cy + 6.0 * s, 1.6 * s, fg);
            }
            Role::Mid => {
                c.draw_line_thick(cx - 4.5 * s, cy - 5.0 * s, cx + 5.0 * s, cy - 5.5 * s, 1.1 * s, fg);
                c.draw_line_thick(cx + 5.0 * s, cy - 5.5 * s, cx + 5.0 * s, cy + 4.5 * s, 1.1 * s, fg);
                c.draw_line_thick(cx - 4.5 * s, cy - 5.0 * s, cx + 5.0 * s, cy + 4.5 * s, 0.7 * s, fg);
                c.draw_line_thick(cx - 6.0 * s, cy + 6.0 * s, cx + 6.2 * s, cy - 6.2 * s, 1.2 * s, fg);
                c.fill_circle(cx + 6.4 * s, cy - 6.4 * s, 1.8 * s, fg);
            }
            Role::Offlane => {
                c.fill_rounded_rect(cx - 5.8 * s, cy - 6.2 * s, 11.6 * s, 12.2 * s, 3.5 * s, fg);
                c.draw_line_thick(cx + 1.2 * s, cy - 4.2 * s, cx - 2.0 * s, cy + 0.2 * s, 1.1 * s, cutout);
                c.draw_line_thick(cx - 2.0 * s, cy + 0.2 * s, cx + 1.6 * s, cy + 0.2 * s, 1.1 * s, cutout);
                c.draw_line_thick(cx + 1.6 * s, cy + 0.2 * s, cx - 1.2 * s, cy + 4.4 * s, 1.1 * s, cutout);
            }
            Role::Support4 => {
                c.fill_rounded_rect(cx - 5.5 * s, cy + 2.5 * s, 11.0 * s, 3.6 * s, 1.8 * s, fg);
                c.fill_circle(cx - 0.5 * s, cy - 2.5 * s, 2.2 * s, fg);
                c.draw_line_thick(cx - 0.5 * s, cy - 6.2 * s, cx - 0.5 * s, cy + 1.2 * s, 0.9 * s, fg);
                c.draw_line_thick(cx - 4.2 * s, cy - 2.5 * s, cx + 3.2 * s, cy - 2.5 * s, 0.9 * s, fg);
                c.fill_circle(cx + 4.6 * s, cy - 5.2 * s, 1.4 * s, fg);
            }
            Role::Support5 => {
                c.fill_rounded_rect(cx - 5.5 * s, cy + 2.8 * s, 11.0 * s, 3.6 * s, 1.8 * s, fg);
                c.fill_circle(cx, cy - 2.2 * s, 3.4 * s, fg);
                c.fill_circle(cx, cy - 2.0 * s, 1.2 * s, cutout);
                c.draw_line_thick(cx, cy - 6.8 * s, cx, cy - 3.6 * s, 1.4 * s, fg);
            }
        }
    }

    #[inline]
    fn c32_rgba(col: Color32, alpha: u8) -> [u8; 4] {
        [col.r(), col.g(), col.b(), alpha]
    }

    #[inline]
    fn lerp_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
        let u = t.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        [
            (a[0] as f32 * inv + b[0] as f32 * u).round() as u8,
            (a[1] as f32 * inv + b[1] as f32 * u).round() as u8,
            (a[2] as f32 * inv + b[2] as f32 * u).round() as u8,
            (a[3] as f32 * inv + b[3] as f32 * u).round() as u8,
        ]
    }

    #[allow(clippy::too_many_arguments)]
    fn render_in_game_menu_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        scale: f32,
        role: Role,
        expanded: bool,
        hover_anims: &[f32; 8],
        expand_t: f32,
        anim_secs: f32,
        role_flash: f32,
        db_avatar: Option<&DecodedIcon>,
        live_dot: [u8; 4],
        pal: &ThemePalette,
    ) {
        let pill_x = 8.0 * scale;
        let pill_y = 6.0 * scale;
        let pill_w = 340.0 * scale;
        let pill_h = 50.0 * scale;
        let pill_r = 25.0 * scale;
        let cy = pill_y + pill_h * 0.5;

        // Smooth continuous orbital specular sweep + subtle theme breath
        let shimmer_u = ((anim_secs / 2.8) % 1.0).clamp(0.0, 1.0);
        let shimmer_cx = pill_x + 28.0 * scale + (pill_w - 56.0 * scale) * shimmer_u;
        let shimmer_alpha = (1.0 - ((shimmer_u - 0.5).abs() * 2.0).powf(1.5)).clamp(0.0, 1.0);
        let breath = (anim_secs * 2.2).sin() * 0.5 + 0.5;

        let top_fill = lerp_rgba(c32_rgba(pal.card_hero, 246), c32_rgba(pal.card, 246), 0.30);
        let bot_fill = c32_rgba(pal.sidebar_bg, 250);
        let border_col = lerp_rgba(
            c32_rgba(pal.border, 236),
            c32_rgba(pal.border_accent, 250),
            0.55 + 0.25 * expand_t + 0.15 * breath,
        );
        let accent_glow = c32_rgba(pal.accent, (30.0 + 18.0 * breath).round() as u8);
        let shimmer_col = lerp_rgba(c32_rgba(pal.accent_hover, 200), [255, 255, 255, 225], 0.5);

        c.draw_themed_capsule(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_r,
            top_fill,
            bot_fill,
            border_col,
            accent_glow,
            shimmer_cx,
            shimmer_alpha,
            shimmer_col,
            scale,
        );

        // Crisp DB Hex Crest with NO square backdrop behind its transparent corners
        let av_x = pill_x + 14.0 * scale;
        let av_sz = 36.0 * scale;
        let av_y = cy - av_sz * 0.5;
        let logo_scale = 1.0 + 0.03 * (anim_secs * 2.6).sin() + 0.07 * role_flash;
        let draw_sz = av_sz * logo_scale;
        let draw_x = av_x + (av_sz - draw_sz) * 0.5;
        let draw_y = av_y + (av_sz - draw_sz) * 0.5;
        if let Some(av) = db_avatar {
            c.blit_icon_rounded(draw_x, draw_y, draw_sz, draw_sz, 0.0, av, 1.0);
        } else {
            c.fill_circle(
                av_x + av_sz * 0.5,
                cy,
                av_sz * 0.45,
                c32_rgba(pal.accent, 235),
            );
        }

        // Expanding radar pulse ring around GSI live dot docked neatly at lower-right of hex logo
        let dot_x = av_x + av_sz - 2.0 * scale;
        let dot_y = av_y + av_sz - 3.0 * scale;
        let pulse_phase = (anim_secs * 0.78) % 1.0;
        let pulse_r = (3.8 + pulse_phase * 6.4) * scale;
        let pulse_a = ((1.0 - pulse_phase).powf(1.6) * 165.0).round() as u8;
        if pulse_a > 4 {
            c.stroke_circle(
                dot_x,
                dot_y,
                pulse_r,
                1.2 * scale,
                [live_dot[0], live_dot[1], live_dot[2], pulse_a],
            );
        }
        c.fill_circle(dot_x, dot_y, 4.4 * scale, bot_fill);
        c.fill_circle(dot_x, dot_y, 3.2 * scale, live_dot);

        // Large Interactive Role Selector Pill (`Logo + Role Selector` only, no extra right buttons!)
        let r_hov = hover_anims[0].max(if expanded { 0.45 } else { 0.0 });
        let rpill_x = 68.0 * scale;
        let rpill_y = pill_y + 5.5 * scale;
        let rpill_w = 266.0 * scale;
        let rpill_h = 39.0 * scale;
        let r_top = lerp_rgba(
            c32_rgba(pal.card_alt, 248),
            c32_rgba(pal.toggle_on_bg, 252),
            r_hov + 0.10 * breath,
        );
        let r_bot = lerp_rgba(c32_rgba(pal.pill_bg, 250), c32_rgba(pal.pill_hover, 252), r_hov);
        c.fill_rounded_rect_grad_v(rpill_x, rpill_y, rpill_w, rpill_h, 19.5 * scale, r_top, r_bot);
        let r_border = lerp_rgba(
            c32_rgba(pal.pill_border, 235),
            c32_rgba(pal.accent, 255),
            (0.42 + 0.35 * r_hov + role_flash * 0.9).clamp(0.0, 1.0),
        );
        c.stroke_rounded_rect(rpill_x, rpill_y, rpill_w, rpill_h, 19.5 * scale, 1.2 * scale, r_border);

        if role_flash > 0.02 {
            let fa = (role_flash * 95.0).round() as u8;
            c.fill_rounded_rect(
                rpill_x,
                rpill_y,
                rpill_w,
                rpill_h,
                19.5 * scale,
                c32_rgba(pal.accent_hover, fa),
            );
        }

        // Subtle role icon badge inside selector
        let r_icon_cx = rpill_x + 23.0 * scale;
        c.fill_circle(
            r_icon_cx,
            cy,
            13.5 * scale,
            c32_rgba(pal.accent, (36.0 + 30.0 * breath + 40.0 * r_hov).round() as u8),
        );
        let icon_fg = lerp_rgba(c32_rgba(pal.text, 255), c32_rgba(pal.accent_hover, 255), 0.30 + 0.45 * r_hov);
        draw_canvas_role_icon(c, role, r_icon_cx, cy, 1.15 * scale, icon_fg, r_bot);

        c.draw_text_clipped(
            fonts.regular(),
            "Роль:",
            rpill_x + 45.0 * scale,
            cy,
            13.0 * scale,
            c32_rgba(pal.muted, 240),
            44.0 * scale,
        );
        c.draw_text_clipped(
            fonts.bold(),
            role.label(),
            rpill_x + 88.0 * scale,
            cy,
            15.5 * scale,
            c32_rgba(pal.text, 255),
            140.0 * scale,
        );

        // Smooth rotating chevron indicator (`v` when collapsed -> `^` when expanded)
        let chev_x = rpill_x + rpill_w - 20.0 * scale;
        let chev_dir = 1.0 - 2.0 * expand_t;
        let chev_col = lerp_rgba(
            c32_rgba(pal.muted, 235),
            c32_rgba(pal.accent_hover, 255),
            r_hov.max(expand_t * 0.75),
        );
        c.draw_line_thick(
            chev_x - 4.4 * scale,
            cy - 2.0 * scale * chev_dir,
            chev_x,
            cy + 2.4 * scale * chev_dir,
            1.5 * scale,
            chev_col,
        );
        c.draw_line_thick(
            chev_x,
            cy + 2.4 * scale * chev_dir,
            chev_x + 4.4 * scale,
            cy - 2.0 * scale * chev_dir,
            1.5 * scale,
            chev_col,
        );

        // Bigger Expanded Role Dropdown Circles with silky staggered wave + aura glow
        if expand_t > 0.01 {
            let mut slot_i = 0usize;
            for &r in &Role::ALL {
                if r == role {
                    continue;
                }
                let stag = ((expand_t - slot_i as f32 * 0.065) / 0.74).clamp(0.0, 1.0);
                let item_t = ease_out_cubic(stag);
                if item_t <= 0.01 {
                    slot_i += 1;
                    continue;
                }

                let h = hover_anims[4 + slot_i];
                let float_wave = (anim_secs * 2.4 + slot_i as f32 * 0.85).sin() * 1.4 * scale;
                let slide = (1.0 - item_t) * 18.0 * scale;
                let lift = h * 3.0 * scale;
                let card_x = (16.0 + slot_i as f32 * 83.0) * scale;
                let card_w = 76.0 * scale;
                let mx = card_x + card_w * 0.5;
                let mcy = 88.0 * scale - slide - lift + float_wave;
                let circ_scale = 0.78 + 0.22 * item_t + 0.10 * h;
                let r_circ = 22.0 * circ_scale * scale;
                let alpha_mul = item_t;
                let aa = |base: u8| -> u8 { (base as f32 * alpha_mul).round().clamp(0.0, 255.0) as u8 };

                // Ambient glow aura behind each circle (stronger on hover)
                let aura_a = ((14.0 + 48.0 * h + 8.0 * breath) * alpha_mul).round() as u8;
                if aura_a > 2 {
                    c.fill_circle(
                        mx,
                        mcy,
                        r_circ + (3.5 + 3.0 * h) * scale,
                        c32_rgba(pal.accent, aura_a),
                    );
                }
                let mbg_top = lerp_rgba(c32_rgba(pal.card_hero, aa(248)), c32_rgba(pal.toggle_on_bg, aa(255)), h);
                let mbg_bot = lerp_rgba(c32_rgba(pal.sidebar_bg, aa(250)), c32_rgba(pal.pill_hover, aa(255)), h);
                let m_mid = lerp_rgba(mbg_top, mbg_bot, 0.5);
                c.fill_circle_grad_v(mx, mcy, r_circ, mbg_top, mbg_bot);
                let stroke_col = lerp_rgba(
                    c32_rgba(pal.border_accent, aa(225)),
                    c32_rgba(pal.accent_hover, aa(255)),
                    h,
                );
                c.stroke_circle(mx, mcy, r_circ, (1.25 + 0.45 * h) * scale, stroke_col);

                let icon_col = lerp_rgba(
                    c32_rgba(pal.text, aa(255)),
                    c32_rgba(pal.accent_hover, aa(255)),
                    0.22 + 0.65 * h,
                );
                draw_canvas_role_icon(c, r, mx, mcy, 1.2 * scale * circ_scale, icon_col, m_mid);

                let lp_x = card_x;
                let lp_y = 118.0 * scale - slide - lift * 0.45 + float_wave * 0.45;
                let lp_w = card_w;
                let lp_h = 24.0 * scale;
                let l_top = lerp_rgba(c32_rgba(pal.card, aa(248)), c32_rgba(pal.toggle_on_bg, aa(255)), h);
                let l_bot = lerp_rgba(c32_rgba(pal.sidebar_bg, aa(250)), c32_rgba(pal.pill_bg, aa(255)), h);
                c.fill_rounded_rect_grad_v(lp_x, lp_y, lp_w, lp_h, 12.0 * scale, l_top, l_bot);
                c.stroke_rounded_rect(
                    lp_x,
                    lp_y,
                    lp_w,
                    lp_h,
                    12.0 * scale,
                    1.0 * scale,
                    lerp_rgba(c32_rgba(pal.border, aa(220)), c32_rgba(pal.accent, aa(255)), h),
                );
                let tw = c.measure_text(fonts.bold(), r.label(), 12.0 * scale);
                c.draw_text_clipped(
                    fonts.bold(),
                    r.label(),
                    lp_x + ((lp_w - tw).max(4.0) * 0.5),
                    lp_y + lp_h * 0.5,
                    12.0 * scale,
                    c32_rgba(pal.text, aa(255)),
                    lp_w - 6.0,
                );
                slot_i += 1;
            }
        }
    }

    fn dock_hit_slot(y_px: f32, scale: f32) -> i32 {
        let ly = y_px / scale.max(0.5);
        if (0.0..40.0).contains(&ly) {
            0
        } else if (40.0..74.0).contains(&ly) {
            1
        } else if (74.0..DOCK_H).contains(&ly) {
            2
        } else {
            -1
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dock_pill(
        c: &mut Canvas,
        avatar: Option<&DecodedIcon>,
        scale: f32,
        hud_enabled: bool,
        audio_muted: bool,
        board_visible: bool,
        hovered: i32,
        pal: &ThemePalette,
    ) {
        let pad = 3.0 * scale;
        let w = DOCK_W * scale - pad * 2.0;
        let h = DOCK_H * scale - pad * 2.0;
        let card_bg = lerp_rgba(
            c32_rgba(pal.sidebar_bg, 236),
            c32_rgba(pal.card_hero, 236),
            0.35,
        );
        c.draw_card(
            pad,
            pad,
            w,
            h,
            13.0 * scale,
            card_bg,
            c32_rgba(pal.border_accent, 232),
        );

        let cx = DOCK_W * scale * 0.5;

        // 0: Eye icon (Toggle HUD)
        let y0 = 22.0 * scale;
        if hovered == 0 {
            c.fill_rounded_rect(
                pad + 4.0 * scale,
                y0 - 13.0 * scale,
                w - 8.0 * scale,
                26.0 * scale,
                7.0 * scale,
                [46, 42, 54, 210],
            );
        }
        let eye_col = if hud_enabled {
            [236, 234, 240, 250]
        } else {
            [140, 134, 150, 230]
        };
        c.stroke_circle(cx, y0, 5.5 * scale, 1.4 * scale, eye_col);
        c.fill_circle(cx, y0, 2.2 * scale, eye_col);
        if !hud_enabled {
            c.draw_line_thick(
                cx - 7.5 * scale,
                y0 - 6.0 * scale,
                cx + 7.5 * scale,
                y0 + 6.0 * scale,
                1.0 * scale,
                [224, 70, 94, 255],
            );
        }

        // 1: Speaker icon (Toggle / Cycle Sound)
        let y1 = 56.0 * scale;
        if hovered == 1 {
            c.fill_rounded_rect(
                pad + 4.0 * scale,
                y1 - 13.0 * scale,
                w - 8.0 * scale,
                26.0 * scale,
                7.0 * scale,
                [46, 42, 54, 210],
            );
        }
        let spk_col = if !audio_muted {
            [236, 234, 240, 250]
        } else {
            [140, 134, 150, 230]
        };
        c.fill_rounded_rect(cx - 7.0 * scale, y1 - 3.0 * scale, 5.0 * scale, 6.0 * scale, 1.0 * scale, spk_col);
        c.draw_line_thick(cx - 2.0 * scale, y1 - 3.0 * scale, cx + 2.5 * scale, y1 - 6.5 * scale, 1.0 * scale, spk_col);
        c.draw_line_thick(cx - 2.0 * scale, y1 + 3.0 * scale, cx + 2.5 * scale, y1 + 6.5 * scale, 1.0 * scale, spk_col);
        c.draw_line_thick(cx + 2.5 * scale, y1 - 6.5 * scale, cx + 2.5 * scale, y1 + 6.5 * scale, 1.0 * scale, spk_col);
        if audio_muted {
            c.draw_line_thick(
                cx + 4.5 * scale,
                y1 - 4.0 * scale,
                cx + 9.0 * scale,
                y1 + 4.0 * scale,
                0.9 * scale,
                [224, 70, 94, 255],
            );
        } else {
            c.draw_line_thick(cx + 5.5 * scale, y1 - 3.5 * scale, cx + 6.5 * scale, y1 + 3.5 * scale, 0.9 * scale, [68, 186, 130, 255]);
            c.draw_line_thick(cx + 8.5 * scale, y1 - 5.5 * scale, cx + 9.5 * scale, y1 + 5.5 * scale, 0.9 * scale, [68, 186, 130, 255]);
        }

        // 2: Bottom Coach Board Toggle Button with crisp DotaBooster DB hex avatar
        let btn_x = pad + 4.0 * scale;
        let btn_y = 78.0 * scale;
        let btn_w = w - 8.0 * scale;
        let btn_h = 28.0 * scale;
        let (btn_bg, btn_border) = if board_visible {
            ([40, 62, 84, 250], [88, 178, 212, 255])
        } else if hovered == 2 {
            ([42, 48, 60, 248], [116, 168, 196, 245])
        } else {
            ([28, 30, 38, 245], [64, 72, 92, 240])
        };
        c.draw_card(btn_x, btn_y, btn_w, btn_h, 7.0 * scale, btn_bg, btn_border);

        let y2 = btn_y + btn_h * 0.5;
        if let Some(av) = avatar {
            let av_sz = 21.0 * scale;
            c.blit_icon_rounded(
                cx - av_sz * 0.5,
                y2 - av_sz * 0.5,
                av_sz,
                av_sz,
                0.0,
                av,
                1.0,
            );
        } else {
            c.draw_line_thick(cx - 7.5 * scale, y2 + 1.5 * scale, cx - 3.0 * scale, y2 - 2.5 * scale, 1.3 * scale, [242, 240, 245, 255]);
            c.draw_line_thick(cx - 3.0 * scale, y2 - 2.5 * scale, cx + 3.0 * scale, y2 + 2.5 * scale, 1.3 * scale, [242, 240, 245, 255]);
            c.draw_line_thick(cx + 3.0 * scale, y2 + 2.5 * scale, cx + 7.5 * scale, y2 - 1.5 * scale, 1.3 * scale, [242, 240, 245, 255]);
        }
    }

    fn is_dota_foreground() -> bool {
        let cls_sdl: Vec<u16> = "SDL_app\0".encode_utf16().collect();
        let title_dota: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        unsafe {
            let mut hwnd = FindWindowW(cls_sdl.as_ptr(), title_dota.as_ptr());
            if hwnd.is_null() {
                hwnd = FindWindowW(std::ptr::null(), title_dota.as_ptr());
            }
            !hwnd.is_null()
                && IsWindowVisible(hwnd) != 0
                && IsIconic(hwnd) == 0
                && GetForegroundWindow() == hwnd
        }
    }

    fn target_viewport_rect() -> (i32, i32, i32, i32) {
        let cls_sdl: Vec<u16> = "SDL_app\0".encode_utf16().collect();
        let title_dota: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        unsafe {
            let mut hwnd = FindWindowW(cls_sdl.as_ptr(), title_dota.as_ptr());
            if hwnd.is_null() {
                hwnd = FindWindowW(std::ptr::null(), title_dota.as_ptr());
            }
            if !hwnd.is_null() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                let mut crc: RECT = std::mem::zeroed();
                if GetClientRect(hwnd, &mut crc) != 0 {
                    let mut pt = POINT { x: 0, y: 0 };
                    if ClientToScreen(hwnd, &mut pt) != 0 {
                        let cw = crc.right - crc.left;
                        let ch = crc.bottom - crc.top;
                        if cw >= 640 && ch >= 480 {
                            return (pt.x, pt.y, cw, ch);
                        }
                    }
                }
                let mut rc: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut rc) != 0 {
                    let w = rc.right - rc.left;
                    let h = rc.bottom - rc.top;
                    if w >= 640 && h >= 480 {
                        return (rc.left, rc.top, w, h);
                    }
                }
            }
            let screen_w = GetSystemMetrics(SM_CXSCREEN).max(1280);
            let screen_h = GetSystemMetrics(SM_CYSCREEN).max(720);
            (0, 0, screen_w, screen_h)
        }
    }

    fn compute_overlay_logical_height(
        show_hud: bool,
        show_skill: bool,
        show_toast: bool,
        toast_tall: bool,
    ) -> f32 {
        let mut h = 20.0_f32;
        if show_hud {
            h += 68.0 + 7.0;
        }
        if show_skill {
            h += 36.0 + 7.0;
        }
        if show_toast {
            h += if toast_tall { 86.0 } else { 66.0 };
        }
        h.max(66.0)
    }

    fn compute_window_origin(
        pos: OverlayPosition,
        vp: (i32, i32, i32, i32),
        win_w: i32,
        win_h: i32,
        scale: f32,
    ) -> (i32, i32) {
        let (vp_x, vp_y, vp_w, vp_h) = vp;
        let margin_x = (20.0 * scale).round() as i32;

        match pos {
            OverlayPosition::TopCenter => (vp_x + (vp_w - win_w) / 2, vp_y + (68.0 * scale).round() as i32),
            OverlayPosition::TopRight => (
                vp_x + vp_w - win_w - margin_x,
                vp_y + (68.0 * scale).round() as i32,
            ),
            OverlayPosition::AboveMinimap => {
                let minimap_reserve = (310.0 * scale).round() as i32;
                (
                    vp_x + margin_x,
                    (vp_y + vp_h - minimap_reserve - win_h).max(vp_y + 20),
                )
            }
        }
    }

    fn present_layered(
        hwnd: HWND,
        canvas: &Canvas,
        screen_x: i32,
        screen_y: i32,
        const_alpha: u8,
        first_show: bool,
        refresh_topmost: bool,
    ) {
        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc: HDC = CreateCompatibleDC(screen_dc);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: canvas.w as i32,
                    biHeight: -(canvas.h as i32),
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

            let mut bits_ptr: *mut c_void = null_mut();
            let hbitmap: HBITMAP = CreateDIBSection(
                screen_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                null_mut(),
                0,
            );

            if !hbitmap.is_null() && !bits_ptr.is_null() {
                std::ptr::copy_nonoverlapping(
                    canvas.bgra.as_ptr(),
                    bits_ptr as *mut u8,
                    canvas.bgra.len(),
                );

                let old_bmp = SelectObject(mem_dc, hbitmap as *mut c_void);
                let dst_pt = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                let src_pt = POINT { x: 0, y: 0 };
                let size = SIZE {
                    cx: canvas.w as i32,
                    cy: canvas.h as i32,
                };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: const_alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                UpdateLayeredWindow(
                    hwnd,
                    screen_dc,
                    &dst_pt,
                    &size,
                    mem_dc,
                    &src_pt,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                if first_show {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        screen_x,
                        screen_y,
                        canvas.w as i32,
                        canvas.h as i32,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else if refresh_topmost {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }

                SelectObject(mem_dc, old_bmp);
                DeleteObject(hbitmap as *mut c_void);
            }

            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_overlay_frame(
        c: &mut Canvas,
        fonts: &Fonts,
        avatar: Option<&DecodedIcon>,
        scale: f32,
        toast: Option<&ActiveToast>,
        skill: Option<&ActiveSkillPill>,
        hud: Option<&OverlayHudSnapshot>,
        anim_secs: f32,
        app_theme: AppTheme,
    ) {
        let pad = 12.0 * scale;
        let card_w = LOGICAL_W * scale - pad * 2.0;
        let mut cursor_y = pad;

        // 1. Redesigned Theme-Matched Tactical Telemetry HUD
        let pal = app_theme.colors();
        if let Some(h) = hud {
            let hud_h = 68.0 * scale;
            let top_fill = lerp_rgba(c32_rgba(pal.card_hero, 244), c32_rgba(pal.card, 244), 0.34);
            let bot_fill = c32_rgba(pal.sidebar_bg, 248);
            let rim_col = lerp_rgba(
                c32_rgba(pal.border, 226),
                c32_rgba(pal.border_accent, 250),
                0.76,
            );
            let shimmer_u = ((anim_secs / 3.8) % 1.0).clamp(0.0, 1.0);
            let shimmer_cx = pad + 32.0 * scale + (card_w - 64.0 * scale) * shimmer_u;
            let shimmer_alpha = (1.0 - ((shimmer_u - 0.5).abs() * 2.0).powf(1.5)).clamp(0.0, 1.0);
            let shimmer_col = lerp_rgba(c32_rgba(pal.accent_hover, 175), [255, 255, 255, 210], 0.45);
            c.draw_themed_capsule(
                pad,
                cursor_y,
                card_w,
                hud_h,
                14.0 * scale,
                top_fill,
                bot_fill,
                rim_col,
                c32_rgba(pal.accent, 28),
                shimmer_cx,
                shimmer_alpha,
                shimmer_col,
                scale,
            );

            // Subtle theme accent bar along left edge
            c.fill_rounded_rect(
                pad + 2.5 * scale,
                cursor_y + 11.0 * scale,
                2.5 * scale,
                hud_h - 22.0 * scale,
                1.2 * scale,
                c32_rgba(pal.accent, 230),
            );

            // Hero Avatar / Brand Crest Cluster (`x = pad + 10..42`)
            let av_x = pad + 10.0 * scale;
            let av_y = cursor_y + 8.0 * scale;
            let av_sz = 30.0 * scale;
            let hp_col = if h.hp_pct <= 35 && h.hp_pct > 0 {
                c32_rgba(pal.red, 245)
            } else if h.hp_pct <= 65 && h.hp_pct > 0 {
                c32_rgba(pal.gold, 245)
            } else {
                c32_rgba(pal.accent, 240)
            };
            c.fill_rounded_rect(
                av_x - 1.5 * scale,
                av_y - 1.5 * scale,
                av_sz + 3.0 * scale,
                av_sz + 3.0 * scale,
                8.0 * scale,
                [hp_col[0], hp_col[1], hp_col[2], 70],
            );
            c.stroke_rounded_rect(
                av_x - 1.5 * scale,
                av_y - 1.5 * scale,
                av_sz + 3.0 * scale,
                av_sz + 3.0 * scale,
                8.0 * scale,
                1.1 * scale,
                hp_col,
            );
            if let Some(ref hic) = h.hero_icon {
                c.blit_icon_rounded(av_x, av_y, av_sz, av_sz, 6.5 * scale, hic, 1.0);
                if let Some(av) = avatar {
                    let bsz = 12.0 * scale;
                    let bx = av_x + av_sz - bsz + 2.0 * scale;
                    let by = av_y + av_sz - bsz + 2.0 * scale;
                    c.fill_rounded_rect(bx - 1.0, by - 1.0, bsz + 2.0, bsz + 2.0, 3.0 * scale, c32_rgba(pal.bg, 240));
                    c.blit_icon_rounded(bx, by, bsz, bsz, 2.5 * scale, av, 1.0);
                }
            } else if let Some(av) = avatar {
                c.blit_icon_rounded(av_x, av_y, av_sz, av_sz, 6.5 * scale, av, 1.0);
            }

            // Clock + Hero Level + Live HP / Mana Micro-Bars (`x = pad + 47..110`)
            let meta_x = pad + 47.0 * scale;
            let cy1 = cursor_y + 20.0 * scale;
            let clock_txt = if h.hero_level > 0 {
                format!("{}  у.{}", h.clock_label, h.hero_level)
            } else {
                h.clock_label.clone()
            };
            c.draw_text_clipped(
                fonts.bold(),
                &clock_txt,
                meta_x,
                cursor_y + 14.5 * scale,
                11.8 * scale,
                c32_rgba(pal.gold, 255),
                74.0 * scale,
            );

            // Micro HP & Mana Bars
            let bar_w = 64.0 * scale;
            let hp_bar_y = cursor_y + 24.0 * scale;
            c.fill_rounded_rect(meta_x, hp_bar_y, bar_w, 3.5 * scale, 1.6 * scale, c32_rgba(pal.pill_bg, 230));
            let hp_frac = (h.hp_pct as f32 / 100.0).clamp(0.0, 1.0);
            if hp_frac > 0.01 {
                let fill_col = if h.hp_pct <= 35 {
                    c32_rgba(pal.red, 255)
                } else if h.hp_pct <= 65 {
                    c32_rgba(pal.gold, 255)
                } else {
                    c32_rgba(pal.green, 255)
                };
                c.fill_rounded_rect(meta_x, hp_bar_y, bar_w * hp_frac, 3.5 * scale, 1.6 * scale, fill_col);
            }
            let mp_bar_y = cursor_y + 30.0 * scale;
            c.fill_rounded_rect(meta_x, mp_bar_y, bar_w, 3.2 * scale, 1.5 * scale, c32_rgba(pal.pill_bg, 230));
            let mp_frac = (h.mana_pct as f32 / 100.0).clamp(0.0, 1.0);
            if mp_frac > 0.01 {
                c.fill_rounded_rect(meta_x, mp_bar_y, bar_w * mp_frac, 3.2 * scale, 1.5 * scale, c32_rgba(pal.blue, 245));
            }

            // Objective Timer Pill-Chips (`timer1`, `timer2`) + Status/Buyback Capsule
            let pulse = (anim_secs * 5.0).sin() * 0.5 + 0.5;
            let draw_timer_chip = |c: &mut Canvas, tx: f32, tw: f32, label: &str, hot: bool, muted: bool| {
                let ty = cursor_y + 8.5 * scale;
                let th = 22.0 * scale;
                let bg = if hot {
                    lerp_rgba(c32_rgba(pal.card_alt, 225), c32_rgba(pal.gold, 56), 0.35 + 0.35 * pulse)
                } else {
                    c32_rgba(pal.card_alt, 200)
                };
                let br = if hot {
                    lerp_rgba(c32_rgba(pal.gold, 195), c32_rgba(pal.accent_hover, 255), pulse)
                } else {
                    c32_rgba(pal.border, 175)
                };
                c.fill_rounded_rect(tx, ty, tw, th, 7.0 * scale, bg);
                c.stroke_rounded_rect(tx, ty, tw, th, 7.0 * scale, 0.95 * scale, br);
                let dot_col = if hot {
                    c32_rgba(pal.gold, 255)
                } else if muted {
                    c32_rgba(pal.muted, 210)
                } else {
                    c32_rgba(pal.accent, 235)
                };
                c.fill_circle(tx + 9.0 * scale, ty + th * 0.5, 2.7 * scale, dot_col);
                let tcol = if hot {
                    c32_rgba(pal.gold, 255)
                } else if muted {
                    c32_rgba(pal.muted, 240)
                } else {
                    c32_rgba(pal.text, 248)
                };
                c.draw_text_clipped(
                    if hot { fonts.bold() } else { fonts.regular() },
                    label,
                    tx + 16.0 * scale,
                    ty + th * 0.5,
                    11.0 * scale,
                    tcol,
                    tw - 20.0 * scale,
                );
            };

            let t1_x = pad + 118.0 * scale;
            let t_w = 132.0 * scale;
            if !h.timer1_label.is_empty() {
                draw_timer_chip(c, t1_x, t_w, &h.timer1_label, h.timer1_hot, false);
            }
            let t2_x = t1_x + t_w + 6.0 * scale;
            if !h.timer2_label.is_empty() {
                draw_timer_chip(c, t2_x, t_w, &h.timer2_label, h.timer2_hot, true);
            }

            // Right Status Capsule (Buyback OK / Deficit / Roshan)
            let st_w = 122.0 * scale;
            let st_x = pad + card_w - st_w - 10.0 * scale;
            let st_y = cursor_y + 8.5 * scale;
            let st_h = 22.0 * scale;
            let status_col = if h.status_warning {
                c32_rgba(pal.gold, 255)
            } else if h.status_ready {
                c32_rgba(pal.green, 255)
            } else if h.status_pill.contains("Рошан") {
                c32_rgba(pal.gold, 255)
            } else {
                c32_rgba(pal.red, 255)
            };
            c.fill_rounded_rect(st_x, st_y, st_w, st_h, 7.0 * scale, [status_col[0], status_col[1], status_col[2], 32]);
            c.stroke_rounded_rect(st_x, st_y, st_w, st_h, 7.0 * scale, 0.95 * scale, [status_col[0], status_col[1], status_col[2], 185]);
            let st_tw = c.measure_text(fonts.bold(), &h.status_pill, 10.8 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &h.status_pill,
                st_x + ((st_w - st_tw).max(4.0) * 0.5),
                st_y + st_h * 0.5,
                10.8 * scale,
                status_col,
                st_w - 8.0 * scale,
            );
            let _ = cy1;

            // Subtle divider line separating top objective chips from bottom telemetry row
            c.fill_rounded_rect(
                pad + 10.0 * scale,
                cursor_y + 39.0 * scale,
                card_w - 20.0 * scale,
                1.0 * scale,
                0.5 * scale,
                c32_rgba(pal.border, 190),
            );

            // Row 2: Role Badge + KDA + CS/GPM + Mana Q-Casts / Next Slot + Farm Pace Meter
            let row2_y = cursor_y + 44.0 * scale;
            let row2_h = 19.0 * scale;
            let row2_cy = row2_y + row2_h * 0.5;
            let mut rx = pad + 10.0 * scale;

            if !h.role_label.is_empty() {
                let rw = 52.0 * scale;
                c.fill_rounded_rect(rx, row2_y, rw, row2_h, 6.0 * scale, c32_rgba(pal.accent, 42));
                c.stroke_rounded_rect(rx, row2_y, rw, row2_h, 6.0 * scale, 0.85 * scale, c32_rgba(pal.accent, 195));
                let rtw = c.measure_text(fonts.bold(), &h.role_label, 10.0 * scale);
                c.draw_text_clipped(
                    fonts.bold(),
                    &h.role_label,
                    rx + ((rw - rtw).max(4.0) * 0.5),
                    row2_cy,
                    10.0 * scale,
                    c32_rgba(pal.accent_hover, 255),
                    rw - 6.0 * scale,
                );
                rx += rw + 6.0 * scale;
            }

            c.draw_text_clipped(
                fonts.bold(),
                &h.kda_label,
                rx,
                row2_cy,
                10.8 * scale,
                c32_rgba(pal.text, 252),
                96.0 * scale,
            );
            rx += 96.0 * scale;

            c.draw_text_clipped(
                fonts.regular(),
                &h.cs_label,
                rx,
                row2_cy,
                10.8 * scale,
                c32_rgba(pal.muted, 248),
                148.0 * scale,
            );
            rx += 150.0 * scale;

            // Optional Viper Q-casts or Next Item ETA Pill
            let slot_pill = if !h.mana_casts_badge.is_empty() {
                (&h.mana_casts_badge, true)
            } else {
                (&h.next_item_badge, false)
            };
            let pace_w = 114.0 * scale;
            let pace_x = pad + card_w - pace_w - 10.0 * scale;
            let avail_mid = (pace_x - rx - 6.0 * scale).max(0.0);
            if !slot_pill.0.is_empty() && avail_mid >= 54.0 * scale {
                let (bg_c, br_c, tx_c) = if slot_pill.1 {
                    (c32_rgba(pal.blue, 38), c32_rgba(pal.blue, 195), c32_rgba(pal.blue, 255))
                } else {
                    (c32_rgba(pal.card_alt, 200), c32_rgba(pal.border, 185), c32_rgba(pal.text, 238))
                };
                c.fill_rounded_rect(rx, row2_y, avail_mid, row2_h, 6.0 * scale, bg_c);
                c.stroke_rounded_rect(rx, row2_y, avail_mid, row2_h, 6.0 * scale, 0.85 * scale, br_c);
                c.draw_text_clipped(
                    fonts.bold(),
                    slot_pill.0,
                    rx + 6.0 * scale,
                    row2_cy,
                    10.0 * scale,
                    tx_c,
                    avail_mid - 10.0 * scale,
                );
            }

            // Right Farm Pace Capsule + Mini Meter
            let farm_col = match h.farm_severity {
                TipSeverity::Neutral => c32_rgba(pal.green, 255),
                TipSeverity::Timing => c32_rgba(pal.gold, 255),
                TipSeverity::Warning => c32_rgba(pal.red, 255),
            };
            c.fill_rounded_rect(pace_x, row2_y, pace_w, row2_h, 6.0 * scale, c32_rgba(pal.card_alt, 225));
            c.stroke_rounded_rect(pace_x, row2_y, pace_w, row2_h, 6.0 * scale, 0.9 * scale, [farm_col[0], farm_col[1], farm_col[2], 185]);
            let ftw = c.measure_text(fonts.bold(), &h.farm_badge, 10.4 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &h.farm_badge,
                pace_x + ((pace_w - ftw).max(4.0) * 0.5),
                row2_cy - 1.0 * scale,
                10.4 * scale,
                farm_col,
                pace_w - 8.0 * scale,
            );
            let meter_frac = match h.farm_severity {
                TipSeverity::Neutral => 0.92,
                TipSeverity::Timing => 0.58,
                TipSeverity::Warning => 0.28,
            };
            c.fill_rounded_rect(
                pace_x + 5.0 * scale,
                row2_y + row2_h - 3.2 * scale,
                (pace_w - 10.0 * scale) * meter_frac,
                2.2 * scale,
                1.0 * scale,
                farm_col,
            );

            cursor_y += hud_h + 7.0 * scale;
        }

        // 2. Skill-Up Floating Pill ("Прокачай: ..." + real Dota 2 ability icon)
        if let Some(sk) = skill {
            let elapsed = sk.started_at.elapsed().as_secs_f32();
            let total = sk.duration.as_secs_f32().max(0.5);
            let alpha = (elapsed / 0.18).clamp(0.0, 1.0).min(((total - elapsed) / 0.35).clamp(0.0, 1.0));
            let a_u8 = (alpha * 255.0).round() as u8;

            let pill_w = 436.0 * scale;
            let pill_h = 38.0 * scale;
            let pill_x = pad + (card_w - pill_w) * 0.5;
            let sk_bg = lerp_rgba(
                c32_rgba(pal.sidebar_bg, (242.0 * alpha) as u8),
                c32_rgba(pal.card_hero, (242.0 * alpha) as u8),
                0.45,
            );
            c.draw_card(
                pill_x,
                cursor_y,
                pill_w,
                pill_h,
                11.0 * scale,
                sk_bg,
                c32_rgba(pal.border_accent, (240.0 * alpha) as u8),
            );
            let icon_cy = cursor_y + pill_h * 0.5;
            if let Some(ref ic) = sk.icon {
                let frame_sz = 26.0 * scale;
                let ic_sz = 24.0 * scale;
                let fx = pill_x + 8.0 * scale;
                let fy = icon_cy - frame_sz * 0.5;
                c.fill_rounded_rect(
                    fx,
                    fy,
                    frame_sz,
                    frame_sz,
                    6.0 * scale,
                    [204, 150, 62, a_u8],
                );
                c.blit_icon_rounded(
                    fx + 1.0 * scale,
                    fy + 1.0 * scale,
                    ic_sz,
                    ic_sz,
                    5.0 * scale,
                    ic,
                    alpha,
                );
            } else {
                let icon_cx = pill_x + 21.0 * scale;
                c.fill_circle(icon_cx, icon_cy, 10.5 * scale, [232, 146, 38, a_u8]);
                c.fill_circle(icon_cx - 2.0 * scale, icon_cy - 2.0 * scale, 4.0 * scale, [255, 212, 110, a_u8]);
            }

            c.draw_text_clipped(
                fonts.bold(),
                &sk.label,
                pill_x + 42.0 * scale,
                icon_cy,
                13.5 * scale,
                [246, 244, 248, a_u8],
                pill_w - 54.0 * scale,
            );
            cursor_y += pill_h + 7.0 * scale;
        }

        // 3. Sleek Single-Line Category-Themed In-Game Toast Card
        if let Some(active) = toast {
            let elapsed = active.started_at.elapsed().as_secs_f32();
            let total = active.toast.duration.as_secs_f32().max(0.5);
            let fade_in = (elapsed / 0.20).clamp(0.0, 1.0);
            let fade_out = ((total - elapsed) / 0.42).clamp(0.0, 1.0);
            let alpha = fade_in.min(fade_out);
            let slide_y = (1.0 - ease_out_cubic(fade_in)) * (-8.0 * scale);

            let (headline_txt, sub_txt) = match active.toast.title.split_once('\n') {
                Some((h, s)) => (h, Some(s)),
                None => (active.toast.title.as_str(), None),
            };
            let toast_y = cursor_y + slide_y;
            let toast_h = if sub_txt.is_some() {
                78.0 * scale
            } else {
                58.0 * scale
            };
            let cy = toast_y + toast_h * 0.5;
            let a_u8 = (alpha * 255.0).round() as u8;

            let theme = toast_theme(
                app_theme,
                &active.toast.category_tag,
                &active.toast.title,
                active.toast.severity,
            );
            let accent = [theme.accent[0], theme.accent[1], theme.accent[2], a_u8];
            let border = [theme.border[0], theme.border[1], theme.border[2], ((245.0 * alpha) as u8)];
            let bg = [theme.bg[0], theme.bg[1], theme.bg[2], ((246.0 * alpha) as u8)];

            c.draw_card(
                pad,
                toast_y,
                card_w,
                toast_h,
                13.0 * scale,
                bg,
                border,
            );

            // Subtle inner highlight along top border matching active theme
            c.fill_rounded_rect(
                pad + 16.0 * scale,
                toast_y + 1.4 * scale,
                card_w - 32.0 * scale,
                1.0 * scale,
                0.5 * scale,
                [theme.accent[0], theme.accent[1], theme.accent[2], ((56.0 * alpha) as u8)],
            );

            // Left icon centered vertically with crisp themed portrait framing
            let badge_cx = pad + 32.0 * scale;
            let badge_r = 15.0 * scale;
            c.fill_circle(
                badge_cx,
                cy,
                19.0 * scale,
                [theme.glow[0], theme.glow[1], theme.glow[2], ((38.0 * alpha) as u8)],
            );
            if let Some(ref ic) = active.toast.icon {
                let src_aspect = ic.w as f32 / ic.h.max(1) as f32;
                let is_hero_portrait = active.toast.category_tag == "ДРАФТ"
                    || src_aspect >= 1.55
                    || ic.w == ic.h;
                let (iw, ih, irad) = if is_hero_portrait {
                    (34.0 * scale, 34.0 * scale, 8.0 * scale)
                } else {
                    let ratio = (ic.h as f32 / ic.w.max(1) as f32).clamp(0.65, 0.95);
                    let w = 34.0 * scale;
                    let h = (w * ratio).clamp(24.0 * scale, 30.0 * scale);
                    (w, h, 6.0 * scale)
                };
                let ix = badge_cx - iw * 0.5;
                let iy = cy - ih * 0.5;
                c.fill_rounded_rect(
                    ix - 1.5 * scale,
                    iy - 1.5 * scale,
                    iw + 3.0 * scale,
                    ih + 3.0 * scale,
                    irad + 1.5 * scale,
                    [theme.border[0], theme.border[1], theme.border[2], ((190.0 * alpha) as u8)],
                );
                c.blit_icon_rounded(ix, iy, iw, ih, irad, ic, alpha);
                c.stroke_rounded_rect(
                    ix - 0.5 * scale,
                    iy - 0.5 * scale,
                    iw + 1.0 * scale,
                    ih + 1.0 * scale,
                    irad + 0.5 * scale,
                    1.15 * scale,
                    [theme.accent[0], theme.accent[1], theme.accent[2], ((220.0 * alpha) as u8)],
                );
            } else {
                c.fill_circle(
                    badge_cx,
                    cy,
                    badge_r,
                    [theme.badge_bg[0], theme.badge_bg[1], theme.badge_bg[2], ((56.0 * alpha) as u8)],
                );
                c.stroke_circle(badge_cx, cy, badge_r, 1.4 * scale, accent);
                draw_toast_glyph(c, active.toast.severity, badge_cx, cy, scale, accent);
            }

            // Headline + optional concise Post-Game subline
            let text_x = pad + 58.0 * scale;
            let max_title_w = (pad + card_w - 18.0 * scale - text_x).max(60.0 * scale);
            if let Some(sub) = sub_txt {
                c.draw_text_clipped(
                    fonts.bold(),
                    headline_txt,
                    text_x,
                    toast_y + 27.0 * scale,
                    14.2 * scale,
                    [245, 244, 250, a_u8],
                    max_title_w,
                );
                c.draw_text_clipped(
                    fonts.regular(),
                    sub,
                    text_x,
                    toast_y + 51.0 * scale,
                    11.8 * scale,
                    [206, 204, 220, a_u8],
                    max_title_w,
                );
            } else {
                c.draw_text_clipped(
                    fonts.bold(),
                    headline_txt,
                    text_x,
                    cy,
                    14.8 * scale,
                    [245, 244, 250, a_u8],
                    max_title_w,
                );
            }

            // Lifetime progress bar at bottom
            let frac = (1.0 - elapsed / total).clamp(0.0, 1.0);
            let bar_x = pad + 18.0 * scale;
            let bar_y = toast_y + toast_h - 4.5 * scale;
            let bar_w = (card_w - 36.0 * scale) * frac;
            if bar_w > 1.0 {
                c.fill_rounded_rect(
                    bar_x,
                    bar_y,
                    bar_w,
                    2.4 * scale,
                    1.2 * scale,
                    [accent[0], accent[1], accent[2], ((215.0 * alpha) as u8)],
                );
            }
        }
    }

    fn draw_canvas_star(c: &mut Canvas, cx: f32, cy: f32, r_outer: f32, col: [u8; 4]) {
        let r_inner = r_outer * 0.44;
        c.fill_circle(cx, cy, r_inner * 1.15, col);
        for i in 0..5 {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * (std::f32::consts::TAU / 5.0);
            let tx = cx + ang.cos() * r_outer;
            let ty = cy + ang.sin() * r_outer;
            c.draw_line_thick(cx, cy, tx, ty, r_outer * 0.24, col);
        }
    }

    fn compute_build_window_layout(
        vp: (i32, i32, i32, i32),
        col_count: usize,
        has_counters: bool,
        minimap_on_left: bool,
        minimap_large: bool,
        user_scale: f32,
    ) -> (i32, i32, i32, i32, f32) {
        compute_build_window_layout_ext(
            vp,
            col_count,
            has_counters,
            false,
            minimap_on_left,
            minimap_large,
            user_scale,
        )
    }

    fn compute_build_window_layout_ext(
        vp: (i32, i32, i32, i32),
        col_count: usize,
        has_counters: bool,
        has_footer: bool,
        minimap_on_left: bool,
        minimap_large: bool,
        user_scale: f32,
    ) -> (i32, i32, i32, i32, f32) {
        let hud_scale = (vp.3 as f32 / 1080.0).clamp(0.65, 2.2);
        let bscale = hud_scale * user_scale.clamp(0.75, 1.25);
        let cols = col_count.clamp(1, 5);
        let tile_w = 56.0_f32;
        let gap = 6.0_f32;
        let side_pad = 10.0_f32;
        let min_w = if has_counters { 276.0 } else { 246.0 };
        let logical_bw = (side_pad * 2.0
            + cols as f32 * tile_w
            + (cols.saturating_sub(1)) as f32 * gap)
            .max(min_w);
        let logical_bh = 102.0
            + if has_counters { 34.0 } else { 0.0 }
            + if has_footer { 24.0 } else { 0.0 };
        let bw = (logical_bw * bscale).round() as i32;
        let bh = (logical_bh * bscale).round() as i32;

        // Align symmetrically directly above Dota 2's 6-slot Inventory (cx + 269*s, y_top ~ vp_h - 166*s),
        // clear of Spells/Buffs on the left and Scan/Glyph/Quickbuy/Stash/Shop on the right.
        let target_cx = (vp.0 as f32 + vp.2 as f32 * 0.5) + 269.0 * hud_scale;
        let mrect = crate::vision::minimap_rect_in_viewport(vp, minimap_on_left, minimap_large);
        let min_x = if minimap_on_left {
            (mrect.0 + mrect.2 + 12).max(vp.0 + 12)
        } else {
            vp.0 + 12
        };
        let max_x = if !minimap_on_left {
            (mrect.0 - bw - 12).min(vp.0 + vp.2 - bw - 12)
        } else {
            vp.0 + vp.2 - bw - 12
        }
        .max(min_x);
        let bx = ((target_cx - bw as f32 * 0.5).round() as i32).clamp(min_x, max_x);
        let inv_top_reserve = (176.0 * hud_scale).round() as i32;
        let by = (vp.1 + vp.3 - inv_top_reserve - bh).max(vp.1 + 52);
        (bx, by, bw, bh, bscale)
    }

    fn render_build_window(
        c: &mut Canvas,
        fonts: &Fonts,
        scale: f32,
        data: &BuildWindowData,
        pal: &ThemePalette,
    ) {
        let pad = 4.0 * scale;
        let total_w = c.w as f32 - pad * 2.0;
        let mut top_y = pad;

        if !data.counters.is_empty() {
            let bar_h = 29.0 * scale;
            c.draw_card(
                pad,
                top_y,
                total_w,
                bar_h,
                8.0 * scale,
                c32_rgba(pal.card_hero, 240),
                c32_rgba(pal.border_accent, 232),
            );

            let star_cx = pad + 13.0 * scale;
            let star_cy = top_y + bar_h * 0.5;
            draw_canvas_star(c, star_cx, star_cy, 5.2 * scale, [252, 208, 76, 255]);

            let mut cx = pad + 24.0 * scale;
            let chip_max_x = pad + total_w - 6.0 * scale;
            for ctr in data.counters.iter().take(3) {
                let item_tw = c.measure_text(fonts.bold(), &ctr.name, 9.0 * scale);
                let has_item_ic = ctr.icon.is_some();
                let has_hero_ic = ctr.hero_icon.is_some();
                let vs_fallback = if !has_hero_ic && !ctr.vs_hero.is_empty() {
                    format!(" · {}", ctr.vs_hero)
                } else {
                    String::new()
                };
                let vs_tw = if vs_fallback.is_empty() {
                    0.0
                } else {
                    c.measure_text(fonts.bold(), &vs_fallback, 8.6 * scale)
                };
                let check_w = if ctr.owned { 11.0 * scale } else { 0.0 };
                let item_ic_w = if has_item_ic { 21.0 * scale } else { 0.0 };
                let hero_ic_w = if has_hero_ic { 20.0 * scale } else { 0.0 };
                let full_chip_w = 10.0 * scale + check_w + item_ic_w + item_tw + vs_tw + hero_ic_w + 2.0 * scale;

                let use_fallback_text = cx + full_chip_w <= chip_max_x;
                let compact_chip_w = 10.0 * scale + check_w + item_ic_w + item_tw + hero_ic_w + 2.0 * scale;
                let chip_w = if use_fallback_text {
                    full_chip_w
                } else if cx + compact_chip_w <= chip_max_x {
                    compact_chip_w
                } else if cx == pad + 24.0 * scale {
                    (chip_max_x - cx).max(60.0 * scale)
                } else {
                    break;
                };

                let (cbg, ctxt) = if ctr.owned {
                    ([24, 52, 38, 238], [96, 224, 152, 255])
                } else if ctr.affordable {
                    ([32, 62, 42, 244], [120, 242, 168, 255])
                } else {
                    ([46, 36, 24, 240], [248, 202, 98, 255])
                };
                c.fill_rounded_rect(cx, top_y + 4.0 * scale, chip_w, bar_h - 8.0 * scale, 5.5 * scale, cbg);

                let mut tx = cx + 5.0 * scale;
                if ctr.owned {
                    c.draw_checkmark(tx + 3.5 * scale, star_cy, 3.6 * scale, ctxt);
                    tx += check_w;
                }
                if let Some(ref ic) = ctr.icon {
                    c.blit_icon_rounded(tx, top_y + 6.5 * scale, 18.0 * scale, 14.5 * scale, 3.0 * scale, ic, 0.96);
                    tx += item_ic_w;
                }
                let text_limit = (cx + chip_w - 4.5 * scale - hero_ic_w - tx).max(16.0 * scale);
                c.draw_text_clipped(fonts.bold(), &ctr.name, tx, star_cy, 9.0 * scale, ctxt, text_limit);
                tx += item_tw.min(text_limit);
                if use_fallback_text && !vs_fallback.is_empty() {
                    let rem = (cx + chip_w - 4.5 * scale - tx).max(0.0);
                    if rem > 6.0 {
                        c.draw_text_clipped(fonts.bold(), &vs_fallback, tx, star_cy, 8.6 * scale, [212, 208, 224, 235], rem);
                    }
                }
                if let Some(ref hic) = ctr.hero_icon {
                    let hsz = 15.5 * scale;
                    let hx = cx + chip_w - hsz - 4.0 * scale;
                    let hy_c = star_cy;
                    c.fill_circle(hx + hsz * 0.5, hy_c, hsz * 0.5 + 1.1 * scale, [234, 76, 98, 235]);
                    c.blit_icon_rounded_styled(
                        hx,
                        hy_c - hsz * 0.5,
                        hsz,
                        hsz,
                        hsz * 0.5,
                        hic,
                        0.98,
                        false,
                    );
                }
                cx += chip_w + 5.0 * scale;
            }
            top_y += bar_h + 5.0 * scale;
        }

        let card_h = (c.h as f32 - pad - top_y).max(88.0 * scale);
        c.draw_card(
            pad,
            top_y,
            total_w,
            card_h,
            10.0 * scale,
            c32_rgba(pal.sidebar_bg, 244),
            c32_rgba(pal.border_accent, 240),
        );

        let hy = top_y + 13.0 * scale;
        c.fill_circle(pad + 12.0 * scale, hy, 3.2 * scale, c32_rgba(pal.accent, 255));
        c.draw_text(
            fonts.bold(),
            "СБОРКА",
            pad + 20.0 * scale,
            hy,
            10.2 * scale,
            [242, 240, 245, 255],
        );
        if !data.stage_tag.is_empty() {
            let st_w = c.measure_text(fonts.bold(), &data.stage_tag, 8.8 * scale);
            let st_x = pad + 70.0 * scale;
            c.fill_rounded_rect(st_x, hy - 7.5 * scale, st_w + 9.0 * scale, 15.0 * scale, 4.0 * scale, [46, 36, 26, 238]);
            c.draw_text(fonts.bold(), &data.stage_tag, st_x + 4.5 * scale, hy, 8.8 * scale, [238, 184, 82, 255]);
        }
        if !data.role_label.is_empty() {
            let rw = c.measure_text(fonts.bold(), &data.role_label, 9.0 * scale);
            c.draw_text(
                fonts.bold(),
                &data.role_label,
                pad + total_w - rw - 10.0 * scale,
                hy,
                9.0 * scale,
                [158, 152, 170, 240],
            );
        }

        let visible_count = data.items.len().clamp(1, 5);
        let tile_w = 56.0 * scale;
        let tile_h = 64.0 * scale;
        let gap = 6.0 * scale;
        let row_w = visible_count as f32 * tile_w + (visible_count.saturating_sub(1)) as f32 * gap;
        let row_start_x = pad + (total_w - row_w) * 0.5;
        let row_y = top_y + 23.0 * scale;
        let first_unowned_idx = data.items.iter().position(|it| !it.owned);

        for (idx, item) in data.items.iter().take(5).enumerate() {
            let tx = row_start_x + idx as f32 * (tile_w + gap);
            let is_next = first_unowned_idx == Some(idx);

            let (tbg, tborder, sub_col) = if item.owned {
                ([24, 52, 38, 242], [58, 186, 122, 248], [96, 232, 154, 255])
            } else if item.affordable {
                ([28, 60, 44, 246], [96, 236, 164, 255], [128, 248, 182, 255])
            } else if is_next {
                ([38, 30, 32, 244], [230, 172, 78, 250], [238, 186, 86, 255])
            } else {
                ([28, 26, 34, 236], [56, 52, 68, 235], [176, 170, 192, 245])
            };

            c.draw_card(tx, row_y, tile_w, tile_h, 7.0 * scale, tbg, tborder);

            let img_w = 46.0 * scale;
            let img_h = 33.0 * scale;
            let img_x = tx + (tile_w - img_w) * 0.5;
            let img_y = row_y + 4.5 * scale;
            if let Some(ref ic) = item.icon {
                c.blit_icon_rounded(
                    img_x,
                    img_y,
                    img_w,
                    img_h,
                    4.0 * scale,
                    ic,
                    if item.owned { 0.72 } else { 1.0 },
                );
            } else {
                c.fill_rounded_rect(img_x, img_y, img_w, img_h, 4.0 * scale, [44, 40, 54, 220]);
            }

            if item.owned {
                let bx = img_x + img_w - 11.5 * scale;
                let by_b = img_y + 1.5 * scale;
                c.fill_rounded_rect(bx, by_b, 10.5 * scale, 10.5 * scale, 3.0 * scale, [48, 178, 114, 245]);
                c.draw_checkmark(bx + 5.2 * scale, by_b + 5.3 * scale, 3.2 * scale, [16, 16, 20, 255]);
            } else if item.affordable {
                c.fill_rounded_rect(img_x + img_w - 11.5 * scale, img_y + 1.5 * scale, 10.5 * scale, 10.5 * scale, 3.0 * scale, [230, 172, 78, 248]);
                c.draw_text(fonts.bold(), "$", img_x + img_w - 8.6 * scale, img_y + 6.8 * scale, 8.0 * scale, [16, 16, 20, 255]);
            }

            let ntw = c.measure_text(fonts.bold(), &item.name, 8.2 * scale).min(tile_w - 5.0 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &item.name,
                tx + ((tile_w - ntw) * 0.5),
                row_y + 44.0 * scale,
                8.2 * scale,
                [238, 236, 242, 250],
                tile_w - 5.0 * scale,
            );

            let sub_txt = if item.owned {
                "Готово".to_string()
            } else if item.affordable {
                if item.target_time.is_empty() {
                    "КУПИТЬ".to_string()
                } else {
                    format!("КУПИТЬ · {}", item.target_time)
                }
            } else if item.cost > 0 {
                if item.target_time.is_empty() {
                    format!("{}з", item.cost)
                } else {
                    format!("{} · {}", item.cost, item.target_time)
                }
            } else {
                item.target_time.clone()
            };
            let stw = c.measure_text(fonts.bold(), &sub_txt, 7.8 * scale).min(tile_w - 5.0 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &sub_txt,
                tx + ((tile_w - stw) * 0.5),
                row_y + 55.5 * scale,
                7.8 * scale,
                sub_col,
                tile_w - 5.0 * scale,
            );

            if idx + 1 < visible_count {
                let ax = tx + tile_w + gap * 0.5;
                let ay = row_y + tile_h * 0.42;
                c.draw_line_thick(ax - 1.6 * scale, ay - 3.0 * scale, ax + 1.5 * scale, ay, 0.9 * scale, [134, 128, 150, 220]);
                c.draw_line_thick(ax + 1.5 * scale, ay, ax - 1.6 * scale, ay + 3.0 * scale, 0.9 * scale, [134, 128, 150, 220]);
            }
        }

        // Bottom 3-second glance bar: Buyback Guard OR Teamfight #1 Focus Target
        let has_focus = !data.focus_target.is_empty();
        let has_bb_guard = !data.buyback_guard_msg.is_empty();
        if has_bb_guard || has_focus {
            let fy = top_y + card_h - 23.0 * scale;
            let (fbg, fborder, ftxt) = if has_bb_guard {
                ([56, 28, 32, 236], [230, 172, 78, 225], [250, 212, 112, 255])
            } else {
                ([38, 32, 24, 232], [224, 172, 76, 175], [248, 206, 98, 255])
            };
            c.fill_rounded_rect(pad + 8.0 * scale, fy, total_w - 16.0 * scale, 18.0 * scale, 5.0 * scale, fbg);
            c.stroke_rounded_rect(pad + 8.0 * scale, fy, total_w - 16.0 * scale, 18.0 * scale, 5.0 * scale, 0.8 * scale, fborder);
            let mut fx = pad + 14.0 * scale;
            let cy_f = fy + 9.0 * scale;
            if has_bb_guard {
                c.draw_text_clipped(
                    fonts.bold(),
                    &data.buyback_guard_msg,
                    fx,
                    cy_f,
                    9.0 * scale,
                    ftxt,
                    total_w - 28.0 * scale,
                );
            } else {
                if let Some(ref fic) = data.focus_icon {
                    let isz = 14.0 * scale;
                    c.blit_icon_rounded_styled(fx, cy_f - isz * 0.5, isz, isz, isz * 0.5, fic, 0.98, false);
                    fx += isz + 5.0 * scale;
                }
                let focus_line = if data.focus_avoid.is_empty() {
                    format!("Фокус №1: {} ({})", data.focus_target, data.focus_reason)
                } else {
                    format!("Фокус №1: {} ({}) · Не в {}", data.focus_target, data.focus_reason, data.focus_avoid)
                };
                c.draw_text_clipped(
                    fonts.bold(),
                    &focus_line,
                    fx,
                    cy_f,
                    8.9 * scale,
                    ftxt,
                    pad + total_w - 12.0 * scale - fx,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_minimap_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        pad_x: f32,
        pad_y: f32,
        map_sz: f32,
        wards_enabled: bool,
        data: &MinimapOverlayData,
        pal: &ThemePalette,
    ) {
        let s = (map_sz / 240.0).clamp(0.65, 1.8);

        if !data.enemy_strip.is_empty() {
            let count = data.enemy_strip.len().min(5);
            let slot_w = ((map_sz - 12.0 * s) / 5.0).max(36.0 * s);
            let gap = 4.0 * s;
            let bar_w = (count as f32 * slot_w + (count.saturating_sub(1)) as f32 * gap + 12.0 * s)
                .min(map_sz + pad_x);
            let bar_h = 40.0 * s;
            let bar_x = (pad_x + (map_sz - bar_w) * 0.5).max(2.0);
            let bar_y = (pad_y - bar_h - 4.0 * s).max(2.0);

            let strip_bg = lerp_rgba(
                c32_rgba(pal.sidebar_bg, 234),
                c32_rgba(pal.card_hero, 234),
                0.35,
            );
            c.draw_card(
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                8.0 * s,
                strip_bg,
                c32_rgba(pal.border_accent, 225),
            );

            let icon_sz = 22.0 * s;
            let step = (bar_w - 10.0 * s) / count.max(1) as f32;
            for (idx, ep) in data.enemy_strip.iter().take(5).enumerate() {
                let scx = bar_x + 5.0 * s + (idx as f32 + 0.5) * step;
                let scy = bar_y + 14.0 * s;
                let (ring_col, badge_bg, badge_col, badge_txt, gray_icon) = if ep.scanning {
                    (
                        [82, 78, 92, 195],
                        [22, 21, 28, 220],
                        [134, 130, 146, 220],
                        "···".to_string(),
                        true,
                    )
                } else {
                    match ep.status {
                        EnemyPresenceStatusKind::Visible => (
                            [64, 214, 128, 255],
                            [18, 48, 30, 238],
                            [108, 240, 162, 255],
                            "ВИДНО".to_string(),
                            false,
                        ),
                        EnemyPresenceStatusKind::Missing => {
                            let t = if ep.missing_secs >= 60 {
                                format!("{}:{:02}", ep.missing_secs / 60, ep.missing_secs % 60)
                            } else {
                                format!("{}с", ep.missing_secs)
                            };
                            (
                                [234, 68, 92, 255],
                                [54, 16, 24, 242],
                                [255, 124, 138, 255],
                                t,
                                false,
                            )
                        }
                        EnemyPresenceStatusKind::Unknown => (
                            [124, 120, 136, 215],
                            [28, 27, 34, 230],
                            [158, 154, 168, 230],
                            "—".to_string(),
                            true,
                        ),
                    }
                };

                c.fill_circle(scx, scy, icon_sz * 0.5 + 1.8 * s, ring_col);
                c.fill_circle(scx, scy, icon_sz * 0.5, [22, 20, 28, 245]);
                if let Some(ref ic) = ep.icon {
                    c.blit_icon_rounded_styled(
                        scx - icon_sz * 0.5,
                        scy - icon_sz * 0.5,
                        icon_sz,
                        icon_sz,
                        icon_sz * 0.5,
                        ic,
                        if gray_icon { 0.62 } else { 0.98 },
                        gray_icon,
                    );
                } else {
                    let short: String = ep.hero_name.chars().take(2).collect();
                    c.draw_text_clipped(
                        fonts.bold(),
                        &short,
                        scx - 6.0 * s,
                        scy,
                        8.5 * s,
                        ring_col,
                        14.0 * s,
                    );
                }

                let tw = c.measure_text(fonts.bold(), &badge_txt, 8.2 * s);
                let pw = (tw + 6.0 * s).clamp(20.0 * s, step - 2.0 * s);
                let px = scx - pw * 0.5;
                let py = bar_y + bar_h - 12.0 * s;
                c.fill_rounded_rect(px, py, pw, 10.5 * s, 3.0 * s, badge_bg);
                c.draw_text_clipped(
                    fonts.bold(),
                    &badge_txt,
                    px + ((pw - tw).max(2.0) * 0.5),
                    py + 5.2 * s,
                    8.0 * s,
                    badge_col,
                    pw - 2.0,
                );
            }
        }

        if wards_enabled {
            for fw in &data.friendly_wards {
                let cx = pad_x + fw.u.clamp(0.02, 0.98) * map_sz;
                let cy = pad_y + fw.v.clamp(0.02, 0.98) * map_sz;
                let r = 7.6 * s;
                let expiring_soon = fw.exact_timer && fw.remaining_secs <= 45;
                let base_col = if expiring_soon {
                    [255, 112, 82, 245]
                } else if fw.is_sentry {
                    [72, 178, 255, 242]
                } else {
                    [250, 210, 62, 242]
                };
                c.stroke_circle(cx, cy, r, 2.7 * s, [10, 12, 18, 175]);
                c.stroke_circle(cx, cy, r, 1.5 * s, [52, 56, 70, 165]);
                if fw.exact_timer {
                    let frac =
                        (fw.remaining_secs as f32 / fw.total_secs.max(1) as f32).clamp(0.0, 1.0);
                    c.stroke_arc_ring(cx, cy, r, 1.85 * s, frac, base_col);
                } else {
                    c.stroke_circle(
                        cx,
                        cy,
                        r,
                        1.5 * s,
                        [base_col[0], base_col[1], base_col[2], 195],
                    );
                }

                let lbl = if !fw.exact_timer {
                    if fw.is_sentry {
                        "SEN".to_string()
                    } else {
                        "OBS".to_string()
                    }
                } else if fw.remaining_secs >= 60 {
                    format!("{}:{:02}", fw.remaining_secs / 60, fw.remaining_secs % 60)
                } else {
                    format!("{}с", fw.remaining_secs)
                };
                let tw = c.measure_text(fonts.bold(), &lbl, 7.6 * s);
                let pw = (tw + 6.0 * s).max(19.0 * s);
                let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
                let py = (cy + r + 1.0 * s).min(c.h as f32 - 11.5 * s);
                c.fill_rounded_rect(px, py, pw, 10.2 * s, 2.8 * s, [12, 14, 20, 224]);
                c.draw_text_clipped(
                    fonts.bold(),
                    &lbl,
                    px + ((pw - tw).max(2.0) * 0.5),
                    py + 5.1 * s,
                    7.6 * s,
                    base_col,
                    pw - 2.0,
                );
            }

            for spot in &data.ward_spots {
                let cx = pad_x + spot.u.clamp(0.02, 0.98) * map_sz;
                let cy = pad_y + spot.v.clamp(0.02, 0.98) * map_sz;
                let (col, glow, kind_tag) = match spot.kind {
                    WardKind::Observer => ([250, 208, 56, 245], [250, 208, 56, 70], "OBS"),
                    WardKind::Sentry => ([64, 168, 255, 245], [64, 168, 255, 70], "SEN"),
                };
                c.fill_circle(cx, cy, 11.5 * s, glow);
                c.fill_circle(cx, cy, 8.2 * s, [14, 16, 22, 215]);
                c.stroke_circle(cx, cy, 8.2 * s, 2.0 * s, [col[0], col[1], col[2], 72]);
                let spot_frac = spot
                    .remaining_secs
                    .map(|rem| (rem as f32 / 30.0).clamp(0.0, 1.0))
                    .unwrap_or(1.0);
                c.stroke_arc_ring(cx, cy, 8.2 * s, 2.2 * s, spot_frac, col);
                c.draw_line_thick(cx - 4.2 * s, cy, cx, cy - 2.6 * s, 0.9 * s, col);
                c.draw_line_thick(cx, cy - 2.6 * s, cx + 4.2 * s, cy, 0.9 * s, col);
                c.draw_line_thick(cx + 4.2 * s, cy, cx, cy + 2.6 * s, 0.9 * s, col);
                c.draw_line_thick(cx, cy + 2.6 * s, cx - 4.2 * s, cy, 0.9 * s, col);
                c.fill_circle(cx, cy, 1.7 * s, col);

                let badge_txt = match spot.remaining_secs {
                    Some(rem) => format!("{kind_tag} · {rem}с"),
                    None => kind_tag.to_string(),
                };
                let tw = c.measure_text(fonts.bold(), &badge_txt, 8.4 * s);
                let pw = (tw + 8.0 * s).max(24.0 * s);
                let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
                let py = (cy + 9.5 * s).min(c.h as f32 - 13.0 * s);
                c.fill_rounded_rect(px, py, pw, 11.5 * s, 3.0 * s, [14, 16, 22, 232]);
                c.draw_text_clipped(
                    fonts.bold(),
                    &badge_txt,
                    px + ((pw - tw).max(2.0) * 0.5),
                    py + 5.8 * s,
                    8.4 * s,
                    col,
                    pw - 2.0,
                );
            }
        }

        for ew in &data.enemy_wards {
            let cx = pad_x + ew.u.clamp(0.02, 0.98) * map_sz;
            let cy = pad_y + ew.v.clamp(0.02, 0.98) * map_sz;
            let fade = (ew.remaining_secs / 0.8).clamp(0.0, 1.0);
            let a = (245.0 * fade).round() as u8;
            let (col, glow) = if ew.is_sentry {
                ([196, 108, 255, a], [196, 108, 255, ((75.0 * fade) as u8)])
            } else {
                ([242, 72, 92, a], [242, 72, 92, ((75.0 * fade) as u8)])
            };
            c.fill_circle(cx, cy, 12.0 * s, glow);
            c.fill_circle(cx, cy, 7.8 * s, [24, 12, 16, ((220.0 * fade) as u8)]);
            c.stroke_circle(cx, cy, 7.8 * s, 1.8 * s, [col[0], col[1], col[2], ((68.0 * fade) as u8)]);
            c.stroke_arc_ring(
                cx,
                cy,
                7.8 * s,
                2.0 * s,
                (ew.remaining_secs / 6.0).clamp(0.0, 1.0),
                col,
            );
            c.fill_circle(cx, cy, 2.2 * s, col);

            let rem_ceil = ew.remaining_secs.ceil().max(1.0) as u32;
            let lbl = format!("ВАРД · {rem_ceil}с");
            let tw = c.measure_text(fonts.bold(), &lbl, 8.2 * s);
            let pw = (tw + 8.0 * s).max(32.0 * s);
            let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
            let py = (cy - 20.0 * s).max(2.0);
            c.fill_rounded_rect(px, py, pw, 11.5 * s, 3.0 * s, [28, 12, 18, ((235.0 * fade) as u8)]);
            c.draw_text_clipped(
                fonts.bold(),
                &lbl,
                px + ((pw - tw).max(2.0) * 0.5),
                py + 5.8 * s,
                8.2 * s,
                col,
                pw - 2.0,
            );
        }

        for mh in &data.missing_heroes {
            let cx = pad_x + mh.u.clamp(0.02, 0.98) * map_sz;
            let cy = pad_y + mh.v.clamp(0.02, 0.98) * map_sz;
            let r = 10.5 * s;

            c.fill_circle(cx, cy, r + 2.0 * s, [224, 62, 86, 225]);
            c.fill_circle(cx, cy, r, [20, 18, 26, 235]);
            if let Some(ref ic) = mh.icon {
                let isz = r * 1.8;
                c.blit_icon_rounded(
                    cx - isz * 0.5,
                    cy - isz * 0.5,
                    isz,
                    isz,
                    isz * 0.45,
                    ic,
                    0.95,
                );
            } else {
                let short: String = mh.hero_name.chars().take(2).collect();
                c.draw_text_clipped(
                    fonts.bold(),
                    &short,
                    cx - 6.0 * s,
                    cy,
                    9.5 * s,
                    [242, 240, 245, 255],
                    14.0 * s,
                );
            }

            let sec_txt = format!("{}с", mh.missing_secs);
            let tw = c.measure_text(fonts.bold(), &sec_txt, 9.2 * s);
            let pw = (tw + 8.0 * s).max(20.0 * s);
            let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
            let py = (cy + r + 1.5 * s).min(c.h as f32 - 13.0 * s);
            c.fill_rounded_rect(px, py, pw, 12.0 * s, 3.5 * s, [18, 16, 22, 240]);
            c.draw_text_clipped(
                fonts.bold(),
                &sec_txt,
                px + 4.0 * s,
                py + 6.0 * s,
                9.2 * s,
                [250, 206, 84, 255],
                pw,
            );
        }
    }

    /// Renders the 3-column In-Game "Доска тренера".
    fn render_coach_board(
        c: &mut Canvas,
        fonts: &Fonts,
        avatar: Option<&DecodedIcon>,
        scale: f32,
        data: &CoachBoardData,
        pal: &ThemePalette,
    ) {
        let pad = 10.0 * scale;
        let w = BOARD_W * scale - pad * 2.0;
        let h = BOARD_H * scale - pad * 2.0;

        // Outer translucent themed board
        c.draw_card(
            pad,
            pad,
            w,
            h,
            14.0 * scale,
            c32_rgba(pal.sidebar_bg, 244),
            c32_rgba(pal.border_accent, 245),
        );

        // Header strip: DB Avatar + Coach Board Title + Hero KDA Pill
        let hy = pad + 21.0 * scale;
        let title_x = if let Some(av) = avatar {
            let av_sz = 22.0 * scale;
            c.blit_icon_rounded(pad + 14.0 * scale, hy - av_sz * 0.5, av_sz, av_sz, 0.0, av, 1.0);
            pad + 42.0 * scale
        } else {
            c.fill_circle(pad + 20.0 * scale, hy, 5.0 * scale, [224, 70, 94, 255]);
            pad + 32.0 * scale
        };
        c.draw_text(
            fonts.bold(),
            "Доска тренера",
            title_x,
            hy,
            14.0 * scale,
            [242, 240, 245, 255],
        );
        if !data.hero_kda_badge.is_empty() {
            let badge_x = title_x + 122.0 * scale;
            let max_badge_w = (w - (badge_x - pad) - 18.0 * scale).max(160.0 * scale);
            let txt_w = c.measure_text(fonts.bold(), &data.hero_kda_badge, 11.8 * scale);
            let badge_w = (txt_w + 22.0 * scale).clamp(90.0 * scale, max_badge_w);
            c.fill_rounded_rect(
                badge_x,
                pad + 9.0 * scale,
                badge_w,
                24.0 * scale,
                6.0 * scale,
                [32, 29, 38, 250],
            );
            c.draw_text_clipped(
                fonts.bold(),
                &data.hero_kda_badge,
                badge_x + 11.0 * scale,
                hy,
                11.8 * scale,
                [230, 172, 78, 255],
                badge_w - 20.0 * scale,
            );
        }

        let col_top = pad + 40.0 * scale;
        let col_h = h - 52.0 * scale;
        let gap = 10.0 * scale;
        let col_w = (w - 28.0 * scale - gap * 2.0) / 3.0;
        let c1_x = pad + 14.0 * scale;
        let c2_x = c1_x + col_w + gap;
        let c3_x = c2_x + col_w + gap;

        for cx in [c1_x, c2_x, c3_x] {
            c.draw_card(
                cx,
                col_top,
                col_w,
                col_h,
                10.0 * scale,
                [25, 23, 29, 244],
                [50, 45, 58, 235],
            );
        }

        // COLUMN 1: ТРЕНЕР + ПРОКАЧКА
        let mut y1 = col_top + 18.0 * scale;
        c.draw_text(
            fonts.bold(),
            "ТРЕНЕР",
            c1_x + 12.0 * scale,
            y1,
            10.5 * scale,
            [149, 143, 158, 255],
        );
        y1 += 24.0 * scale;
        c.draw_text_clipped(
            fonts.bold(),
            &data.advice_title,
            c1_x + 12.0 * scale,
            y1,
            14.5 * scale,
            [242, 240, 245, 255],
            col_w - 24.0 * scale,
        );
        y1 += 20.0 * scale;
        if !data.advice_detail.is_empty() {
            c.draw_text_wrapped(
                fonts.regular(),
                &data.advice_detail,
                c1_x + 12.0 * scale,
                y1,
                16.0 * scale,
                11.5 * scale,
                [168, 162, 180, 255],
                col_w - 24.0 * scale,
                3,
            );
        }

        let skill_block_y = col_top + col_h - 140.0 * scale;
        c.draw_text(
            fonts.bold(),
            "ПРОКАЧКА",
            c1_x + 12.0 * scale,
            skill_block_y,
            10.5 * scale,
            [149, 143, 158, 255],
        );
        let pill_y = skill_block_y + 14.0 * scale;
        c.fill_rounded_rect(
            c1_x + 12.0 * scale,
            pill_y,
            col_w - 24.0 * scale,
            34.0 * scale,
            8.0 * scale,
            [36, 33, 42, 255],
        );
        if let Some(ref ic) = data.skill_icon {
            let fsz = 24.0 * scale;
            let fx = c1_x + 18.0 * scale;
            let fy = pill_y + (34.0 * scale - fsz) * 0.5;
            c.fill_rounded_rect(fx, fy, fsz, fsz, 5.5 * scale, [204, 150, 62, 255]);
            c.blit_icon_rounded(
                fx + 1.0 * scale,
                fy + 1.0 * scale,
                22.0 * scale,
                22.0 * scale,
                4.5 * scale,
                ic,
                1.0,
            );
        } else {
            c.fill_circle(
                c1_x + 30.0 * scale,
                pill_y + 17.0 * scale,
                8.5 * scale,
                [232, 146, 38, 255],
            );
        }
        c.draw_text_clipped(
            fonts.bold(),
            &data.skill_hint,
            c1_x + 48.0 * scale,
            pill_y + 17.0 * scale,
            12.0 * scale,
            [242, 240, 245, 255],
            col_w - 60.0 * scale,
        );

        let talent_label_y = pill_y + 44.0 * scale;
        c.draw_text(
            fonts.bold(),
            "ТАЛАНТ (МАКС. ВИНРЕЙТ)",
            c1_x + 12.0 * scale,
            talent_label_y,
            10.2 * scale,
            [149, 143, 158, 255],
        );
        let talent_card_y = talent_label_y + 14.0 * scale;
        c.fill_rounded_rect(
            c1_x + 12.0 * scale,
            talent_card_y,
            col_w - 24.0 * scale,
            60.0 * scale,
            8.0 * scale,
            [32, 42, 37, 255],
        );
        c.stroke_rounded_rect(
            c1_x + 12.0 * scale,
            talent_card_y,
            col_w - 24.0 * scale,
            60.0 * scale,
            8.0 * scale,
            1.0 * scale,
            [72, 186, 122, 145],
        );
        let t_title = if data.talent_title.is_empty() {
            "Загрузка талантов героя..."
        } else {
            data.talent_title.as_str()
        };
        c.draw_text_clipped(
            fonts.bold(),
            t_title,
            c1_x + 20.0 * scale,
            talent_card_y + 18.0 * scale,
            11.8 * scale,
            [116, 232, 158, 255],
            col_w - 40.0 * scale,
        );
        if !data.talent_detail.is_empty() {
            c.draw_text_wrapped(
                fonts.regular(),
                &data.talent_detail,
                c1_x + 20.0 * scale,
                talent_card_y + 34.0 * scale,
                14.0 * scale,
                10.6 * scale,
                [214, 210, 224, 255],
                col_w - 40.0 * scale,
                2,
            );
        }

        // COLUMN 2: СБОРКА + НЕЙТРАЛКА
        let mut y2 = col_top + 18.0 * scale;
        if !data.hide_build {
            c.draw_text(
                fonts.bold(),
                "СБОРКА",
                c2_x + 12.0 * scale,
                y2,
                10.5 * scale,
                [149, 143, 158, 255],
            );
            if !data.build_stage_tag.is_empty() {
                let tw = c.measure_text(fonts.bold(), &data.build_stage_tag, 10.0 * scale);
                c.draw_text(
                    fonts.bold(),
                    &data.build_stage_tag,
                    c2_x + col_w - tw - 12.0 * scale,
                    y2,
                    10.0 * scale,
                    [230, 172, 78, 255],
                );
            }
            y2 += 18.0 * scale;

            for item in data.build_items.iter().take(5) {
                let bg = if item.owned {
                    [30, 56, 44, 240]
                } else if item.highlighted {
                    [56, 44, 28, 245]
                } else {
                    [36, 33, 42, 240]
                };
                let txt_col = if item.owned {
                    [68, 186, 130, 255]
                } else if item.highlighted {
                    [230, 172, 78, 255]
                } else {
                    [226, 224, 232, 255]
                };
                c.fill_rounded_rect(
                    c2_x + 12.0 * scale,
                    y2,
                    col_w - 24.0 * scale,
                    24.0 * scale,
                    5.0 * scale,
                    bg,
                );
                let mut txt_x = c2_x + 20.0 * scale;
                let mut max_w = col_w - 38.0 * scale;
                if let Some(ref ic) = item.icon {
                    let iw = 23.0 * scale;
                    let ih = 17.0 * scale;
                    c.blit_icon_rounded(
                        c2_x + 16.0 * scale,
                        y2 + (24.0 * scale - ih) * 0.5,
                        iw,
                        ih,
                        3.0 * scale,
                        ic,
                        1.0,
                    );
                    txt_x += 26.0 * scale;
                    max_w -= 26.0 * scale;
                }
                c.draw_text_clipped(
                    fonts.regular(),
                    &item.label,
                    txt_x,
                    y2 + 12.0 * scale,
                    11.8 * scale,
                    txt_col,
                    max_w.max(30.0),
                );
                y2 += 27.5 * scale;
            }
        }

        if !data.hide_neutral {
            let neut_y = if data.hide_build {
                y2
            } else {
                col_top + col_h - 46.0 * scale
            };
            c.draw_text_clipped(
                fonts.bold(),
                &data.neutral_title,
                c2_x + 12.0 * scale,
                neut_y,
                10.5 * scale,
                [149, 143, 158, 255],
                col_w - 24.0 * scale,
            );
            c.draw_text_clipped(
                fonts.regular(),
                &data.neutral_detail,
                c2_x + 12.0 * scale,
                neut_y + 18.0 * scale,
                11.8 * scale,
                [224, 222, 230, 255],
                col_w - 24.0 * scale,
            );
        }

        // COLUMN 3: ТЕМП ФАРМА + КРИПЫ/КДА + ВЫКУП + УГРОЗЫ ИХ ПИКА
        let mut y3 = col_top + 18.0 * scale;
        c.draw_text(
            fonts.bold(),
            "ТЕМП ФАРМА И ВЫКУП",
            c3_x + 12.0 * scale,
            y3,
            10.5 * scale,
            [149, 143, 158, 255],
        );
        if !data.farm_badge.is_empty() {
            let f_col = match data.farm_severity {
                TipSeverity::Neutral => [68, 186, 130, 255],
                TipSeverity::Timing => [230, 172, 78, 255],
                TipSeverity::Warning => [224, 70, 94, 255],
            };
            c.draw_text_clipped(
                fonts.bold(),
                &data.farm_badge,
                c3_x + col_w - 86.0 * scale,
                y3,
                10.5 * scale,
                f_col,
                74.0 * scale,
            );
        }
        y3 += 20.0 * scale;
        c.draw_text_clipped(
            fonts.bold(),
            &data.pace_summary,
            c3_x + 12.0 * scale,
            y3,
            13.0 * scale,
            [242, 240, 245, 255],
            col_w - 24.0 * scale,
        );
        y3 += 14.0 * scale;
        c.fill_rounded_rect(
            c3_x + 12.0 * scale,
            y3,
            col_w - 24.0 * scale,
            5.0 * scale,
            2.5 * scale,
            [44, 40, 52, 255],
        );
        let fill_w = ((col_w - 24.0 * scale) * data.pace_ratio.clamp(0.08, 1.0)).max(8.0);
        let bar_col = match data.farm_severity {
            TipSeverity::Neutral => [68, 186, 130, 255],
            TipSeverity::Timing => [230, 172, 78, 255],
            TipSeverity::Warning => [224, 70, 94, 255],
        };
        c.fill_rounded_rect(
            c3_x + 12.0 * scale,
            y3,
            fill_w,
            5.0 * scale,
            2.5 * scale,
            bar_col,
        );
        y3 += 18.0 * scale;
        if !data.cs_detail.is_empty() {
            c.draw_text_clipped(
                fonts.regular(),
                &data.cs_detail,
                c3_x + 12.0 * scale,
                y3,
                11.3 * scale,
                [190, 185, 202, 255],
                col_w - 24.0 * scale,
            );
            y3 += 16.0 * scale;
        }
        c.draw_text_clipped(
            fonts.regular(),
            &data.buyback_summary,
            c3_x + 12.0 * scale,
            y3,
            11.5 * scale,
            [230, 172, 78, 255],
            col_w - 24.0 * scale,
        );

        if !data.focus_summary.is_empty() {
            y3 += 14.0 * scale;
            c.fill_rounded_rect(
                c3_x + 12.0 * scale,
                y3,
                col_w - 24.0 * scale,
                20.0 * scale,
                5.0 * scale,
                [44, 34, 24, 235],
            );
            c.stroke_rounded_rect(
                c3_x + 12.0 * scale,
                y3,
                col_w - 24.0 * scale,
                20.0 * scale,
                5.0 * scale,
                0.9 * scale,
                [230, 172, 78, 170],
            );
            c.draw_text_clipped(
                fonts.bold(),
                &data.focus_summary,
                c3_x + 18.0 * scale,
                y3 + 10.0 * scale,
                10.3 * scale,
                [250, 206, 98, 255],
                col_w - 36.0 * scale,
            );
            y3 += 24.0 * scale;
        } else {
            y3 += 22.0 * scale;
        }
        c.draw_text(
            fonts.bold(),
            "УГРОЗЫ ИХ ПИКА",
            c3_x + 12.0 * scale,
            y3,
            10.5 * scale,
            [149, 143, 158, 255],
        );
        y3 += 13.0 * scale;

        if data.threats.is_empty() {
            c.draw_text_clipped(
                fonts.regular(),
                "Считываю пики врагов автоматически...",
                c3_x + 12.0 * scale,
                y3 + 12.0 * scale,
                11.3 * scale,
                [149, 143, 158, 255],
                col_w - 24.0 * scale,
            );
        } else {
            let max_y3 = col_top + col_h - 6.0 * scale;
            for th in data.threats.iter().take(5) {
                if y3 + 22.0 * scale > max_y3 {
                    break;
                }
                c.fill_rounded_rect(
                    c3_x + 12.0 * scale,
                    y3,
                    col_w - 24.0 * scale,
                    22.0 * scale,
                    5.0 * scale,
                    [36, 33, 42, 240],
                );
                let mut text_x = c3_x + 18.0 * scale;
                if let Some(ref ic) = th.icon {
                    c.blit_icon_rounded(
                        c3_x + 15.0 * scale,
                        y3 + 2.0 * scale,
                        22.0 * scale,
                        18.0 * scale,
                        3.5 * scale,
                        ic,
                        1.0,
                    );
                    text_x = c3_x + 42.0 * scale;
                }
                let tag_px = 9.5 * scale;
                let tag_w = c
                    .measure_text(fonts.bold(), &th.tag, tag_px)
                    .min(118.0 * scale)
                    .max(42.0 * scale);
                let title_w = (c3_x + col_w - tag_w - 22.0 * scale - text_x).max(40.0 * scale);
                c.draw_text_clipped(
                    fonts.regular(),
                    &th.title,
                    text_x,
                    y3 + 11.0 * scale,
                    10.8 * scale,
                    [242, 240, 245, 255],
                    title_w,
                );
                c.draw_text_clipped(
                    fonts.bold(),
                    &th.tag,
                    c3_x + col_w - 15.0 * scale - tag_w,
                    y3 + 11.0 * scale,
                    tag_px,
                    [230, 172, 78, 255],
                    tag_w + 2.0 * scale,
                );
                y3 += 24.5 * scale;
            }
        }
    }

    fn draw_toast_glyph(
        c: &mut Canvas,
        severity: TipSeverity,
        cx: f32,
        cy: f32,
        scale: f32,
        color: [u8; 4],
    ) {
        match severity {
            TipSeverity::Warning => {
                c.fill_rounded_rect(
                    cx - 1.3 * scale,
                    cy - 6.5 * scale,
                    2.6 * scale,
                    8.0 * scale,
                    1.2 * scale,
                    color,
                );
                c.fill_circle(cx, cy + 5.0 * scale, 1.6 * scale, color);
            }
            TipSeverity::Timing => {
                c.fill_rounded_rect(
                    cx - 1.0 * scale,
                    cy - 6.0 * scale,
                    2.0 * scale,
                    6.5 * scale,
                    1.0 * scale,
                    color,
                );
                c.fill_rounded_rect(
                    cx - 0.5 * scale,
                    cy - 0.8 * scale,
                    5.5 * scale,
                    2.0 * scale,
                    1.0 * scale,
                    color,
                );
            }
            TipSeverity::Neutral => {
                c.fill_circle(cx, cy, 4.5 * scale, color);
            }
        }
    }

    fn ease_out_cubic(t: f32) -> f32 {
        1.0 - (1.0 - t).powi(3)
    }

    struct ToastTheme {
        bg: [u8; 3],
        border: [u8; 3],
        accent: [u8; 3],
        badge_bg: [u8; 3],
        glow: [u8; 3],
    }

    #[inline]
    fn mix_rgb3(a: Color32, b: [u8; 3], t: f32) -> [u8; 3] {
        let u = t.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        [
            (a.r() as f32 * inv + b[0] as f32 * u).round() as u8,
            (a.g() as f32 * inv + b[1] as f32 * u).round() as u8,
            (a.b() as f32 * inv + b[2] as f32 * u).round() as u8,
        ]
    }

    fn toast_theme(
        app_theme: AppTheme,
        category_tag: &str,
        title: &str,
        severity: TipSeverity,
    ) -> ToastTheme {
        let pal = app_theme.colors();
        let tint_rgb = |c: Color32| [c.r(), c.g(), c.b()];
        let card_base = mix_rgb3(pal.card_hero, tint_rgb(pal.sidebar_bg), 0.38);

        let semantic_tint: [u8; 3] = match category_tag {
            "ЛОТОС" => mix_rgb3(pal.accent, [120, 148, 255], 0.35),
            "МУДРОСТЬ" => mix_rgb3(pal.accent, [186, 114, 255], 0.35),
            "ТЕРЗАТЕЛЬ" => mix_rgb3(pal.accent, tint_rgb(pal.blue), 0.35),
            "РУНЫ" => {
                if title.contains("воды") || title.contains("Воды") {
                    mix_rgb3(pal.accent, tint_rgb(pal.blue), 0.38)
                } else {
                    mix_rgb3(pal.accent, tint_rgb(pal.gold), 0.38)
                }
            }
            "РОШАН" | "АЕГИС" | "ВАРДЫ" => mix_rgb3(pal.accent, tint_rgb(pal.gold), 0.30),
            "СБОРКА" | "РАЗБОР" => mix_rgb3(pal.accent, tint_rgb(pal.green), 0.35),
            "ДРАФТ" | "СТАРТ" => tint_rgb(pal.accent_hover),
            _ => match severity {
                TipSeverity::Warning => mix_rgb3(pal.accent, tint_rgb(pal.red), 0.35),
                TipSeverity::Timing => mix_rgb3(pal.accent, tint_rgb(pal.gold), 0.25),
                TipSeverity::Neutral => tint_rgb(pal.accent_hover),
            },
        };

        ToastTheme {
            bg: mix_rgb3(
                Color32::from_rgb(card_base[0], card_base[1], card_base[2]),
                semantic_tint,
                0.06,
            ),
            border: mix_rgb3(pal.border_accent, semantic_tint, 0.22),
            accent: mix_rgb3(pal.accent_hover, semantic_tint, 0.28),
            badge_bg: card_base,
            glow: mix_rgb3(pal.accent, semantic_tint, 0.25),
        }
    }

    struct Canvas {
        w: usize,
        h: usize,
        bgra: Vec<u8>,
    }

    impl Canvas {
        fn new(w: usize, h: usize) -> Self {
            Self {
                w,
                h,
                bgra: vec![0u8; w * h * 4],
            }
        }

        fn blend_pixel(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
            if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || rgba[3] == 0 {
                return;
            }
            let idx = (y as usize * self.w + x as usize) * 4;
            let src_a = rgba[3] as f32 / 255.0;
            let inv_a = 1.0 - src_a;

            let dst_b = self.bgra[idx] as f32;
            let dst_g = self.bgra[idx + 1] as f32;
            let dst_r = self.bgra[idx + 2] as f32;
            let dst_a = self.bgra[idx + 3] as f32;

            self.bgra[idx] = (rgba[2] as f32 * src_a + dst_b * inv_a).clamp(0.0, 255.0) as u8;
            self.bgra[idx + 1] = (rgba[1] as f32 * src_a + dst_g * inv_a).clamp(0.0, 255.0) as u8;
            self.bgra[idx + 2] = (rgba[0] as f32 * src_a + dst_r * inv_a).clamp(0.0, 255.0) as u8;
            self.bgra[idx + 3] = (rgba[3] as f32 + dst_a * inv_a).clamp(0.0, 255.0) as u8;
        }

        fn draw_card(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            fill: [u8; 4],
            border: [u8; 4],
        ) {
            let shadow_pad = 6.0;
            let x0 = ((x - shadow_pad).floor() as i32).max(0);
            let y0 = ((y - shadow_pad).floor() as i32).max(0);
            let x1 = ((x + w + shadow_pad).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h + shadow_pad).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let hw = w * 0.5 - r;
            let hh = h * 0.5 - r;

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;

                    if dist > 0.0 && dist < shadow_pad {
                        let sh = ((1.0 - dist / shadow_pad).powi(2) * (fill[3] as f32 * 0.36)) as u8;
                        self.blend_pixel(px, py, [4, 4, 8, sh]);
                    } else if dist <= 0.5 {
                        let edge_cov = (0.5 - dist).clamp(0.0, 1.0);
                        let is_border = dist > -1.2;
                        let col = if is_border { border } else { fill };
                        let a = (col[3] as f32 * edge_cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, col: [u8; 4]) {
            let x0 = (x.floor() as i32).max(0);
            let y0 = (y.floor() as i32).max(0);
            let x1 = ((x + w).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r_eff = r.min(w * 0.5).min(h * 0.5);
            let hw = w * 0.5 - r_eff;
            let hh = h * 0.5 - r_eff;

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;
                    if dist <= 0.5 {
                        let cov = (0.5 - dist).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn fill_rounded_rect_grad_v(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            top: [u8; 4],
            bot: [u8; 4],
        ) {
            let x0 = (x.floor() as i32).max(0);
            let y0 = (y.floor() as i32).max(0);
            let x1 = ((x + w).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r_eff = r.min(w * 0.5).min(h * 0.5);
            let hw = w * 0.5 - r_eff;
            let hh = h * 0.5 - r_eff;
            let h_inv = if h > 0.5 { 1.0 / h } else { 0.0 };

            for py in y0..=y1 {
                let tv = ((py as f32 + 0.5 - y) * h_inv).clamp(0.0, 1.0);
                let col = lerp_rgba(top, bot, tv);
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;
                    if dist <= 0.5 {
                        let cov = (0.5 - dist).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn stroke_rounded_rect(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            thickness: f32,
            col: [u8; 4],
        ) {
            let x0 = ((x - 1.0).floor() as i32).max(0);
            let y0 = ((y - 1.0).floor() as i32).max(0);
            let x1 = ((x + w + 1.0).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h + 1.0).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r_eff = r.min(w * 0.5).min(h * 0.5);
            let hw = w * 0.5 - r_eff;
            let hh = h * 0.5 - r_eff;
            let half_t = thickness * 0.5;

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;
                    let edge = (half_t + 0.5 - dist.abs()).clamp(0.0, 1.0);
                    if edge > 0.0 {
                        let a = (col[3] as f32 * edge).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn draw_themed_capsule(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            top_fill: [u8; 4],
            bot_fill: [u8; 4],
            border: [u8; 4],
            glow: [u8; 4],
            shimmer_cx: f32,
            shimmer_alpha: f32,
            shimmer_col: [u8; 4],
            scale: f32,
        ) {
            let shadow_pad = 6.5 * scale;
            let x0 = ((x - shadow_pad).floor() as i32).max(0);
            let y0 = ((y - shadow_pad).floor() as i32).max(0);
            let x1 = ((x + w + shadow_pad).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h + shadow_pad).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r_eff = r.min(w * 0.5).min(h * 0.5);
            let hw = w * 0.5 - r_eff;
            let hh = h * 0.5 - r_eff;
            let h_inv = if h > 0.5 { 1.0 / h } else { 0.0 };
            let shim_half_w = 54.0 * scale;

            for py in y0..=y1 {
                let tv = ((py as f32 + 0.5 - y) * h_inv).clamp(0.0, 1.0);
                let fill = lerp_rgba(top_fill, bot_fill, tv);
                for px in x0..=x1 {
                    let fx = px as f32 + 0.5;
                    let dx = (fx - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;

                    if dist > 0.0 && dist < shadow_pad {
                        let k = 1.0 - dist / shadow_pad;
                        let sh = (k * k * (fill[3] as f32 * 0.34)) as u8;
                        self.blend_pixel(px, py, [4, 4, 8, sh]);
                        let gl = (k * k * (glow[3] as f32 * 0.55)) as u8;
                        if gl > 0 {
                            self.blend_pixel(px, py, [glow[0], glow[1], glow[2], gl]);
                        }
                    } else if dist <= 0.5 {
                        let edge_cov = (0.5 - dist).clamp(0.0, 1.0);
                        let is_border = dist > -1.3 * scale;
                        let mut col = if is_border { border } else { fill };
                        // Top-edge themed glass specular shimmer
                        if is_border && tv < 0.32 && shimmer_alpha > 0.01 {
                            let d_shim = ((fx - shimmer_cx).abs() / shim_half_w).clamp(0.0, 1.0);
                            let s_wt = (1.0 - d_shim).powf(2.0) * shimmer_alpha * (1.0 - tv / 0.32);
                            col = lerp_rgba(col, shimmer_col, (s_wt * 0.85).clamp(0.0, 1.0));
                        }
                        let a = (col[3] as f32 * edge_cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn fill_circle_grad_v(
            &mut self,
            cx: f32,
            cy: f32,
            r: f32,
            top: [u8; 4],
            bot: [u8; 4],
        ) {
            let x0 = ((cx - r - 1.0).floor() as i32).max(0);
            let y0 = ((cy - r - 1.0).floor() as i32).max(0);
            let x1 = ((cx + r + 1.0).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((cy + r + 1.0).ceil() as i32).min(self.h as i32 - 1);
            let d_inv = if r > 0.5 { 1.0 / (2.0 * r) } else { 0.0 };

            for py in y0..=y1 {
                let tv = (((py as f32 + 0.5) - (cy - r)) * d_inv).clamp(0.0, 1.0);
                let col = lerp_rgba(top, bot, tv);
                for px in x0..=x1 {
                    let d = ((px as f32 + 0.5) - cx).hypot((py as f32 + 0.5) - cy) - r;
                    if d <= 0.5 {
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
            let x0 = ((cx - r - 1.0).floor() as i32).max(0);
            let y0 = ((cy - r - 1.0).floor() as i32).max(0);
            let x1 = ((cx + r + 1.0).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((cy + r + 1.0).ceil() as i32).min(self.h as i32 - 1);

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let d = ((px as f32 + 0.5) - cx).hypot((py as f32 + 0.5) - cy) - r;
                    if d <= 0.5 {
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, thickness: f32, col: [u8; 4]) {
            let x0 = ((cx - r - thickness - 1.0).floor() as i32).max(0);
            let y0 = ((cy - r - thickness - 1.0).floor() as i32).max(0);
            let x1 = ((cx + r + thickness + 1.0).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((cy + r + thickness + 1.0).ceil() as i32).min(self.h as i32 - 1);
            let half_t = thickness * 0.5;

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let d = (((px as f32 + 0.5) - cx).hypot((py as f32 + 0.5) - cy) - r).abs()
                        - half_t;
                    if d <= 0.5 {
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn stroke_arc_ring(
            &mut self,
            cx: f32,
            cy: f32,
            r: f32,
            thickness: f32,
            frac: f32,
            col: [u8; 4],
        ) {
            let frac = frac.clamp(0.0, 1.0);
            if frac <= 0.005 {
                return;
            }
            if frac >= 0.995 {
                self.stroke_circle(cx, cy, r, thickness, col);
                return;
            }
            let sweep = frac * std::f32::consts::TAU;
            let x0 = ((cx - r - thickness - 1.0).floor() as i32).max(0);
            let y0 = ((cy - r - thickness - 1.0).floor() as i32).max(0);
            let x1 = ((cx + r + thickness + 1.0).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((cy + r + thickness + 1.0).ceil() as i32).min(self.h as i32 - 1);
            let half_t = thickness * 0.5;
            let half_pi = std::f32::consts::FRAC_PI_2;
            let tau = std::f32::consts::TAU;

            for py in y0..=y1 {
                let dy = (py as f32 + 0.5) - cy;
                for px in x0..=x1 {
                    let dx = (px as f32 + 0.5) - cx;
                    let dist_r = dx.hypot(dy);
                    let d = (dist_r - r).abs() - half_t;
                    if d <= 0.5 {
                        let mut ang = dy.atan2(dx) + half_pi;
                        if ang < 0.0 {
                            ang += tau;
                        }
                        let ang_feather = (thickness / dist_r.max(4.0)).clamp(0.03, 0.14);
                        let arc_cov = if ang <= sweep {
                            1.0
                        } else if ang - sweep < ang_feather {
                            1.0 - (ang - sweep) / ang_feather
                        } else {
                            0.0
                        };
                        if arc_cov > 0.01 {
                            let edge_cov = (0.5 - d).clamp(0.0, 1.0);
                            let a = (col[3] as f32 * edge_cov * arc_cov).round() as u8;
                            self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                        }
                    }
                }
            }
        }

        fn draw_line_thick(
            &mut self,
            x0: f32,
            y0: f32,
            x1: f32,
            y1: f32,
            half_w: f32,
            col: [u8; 4],
        ) {
            let min_x = (x0.min(x1) - half_w - 1.0).floor() as i32;
            let max_x = (x0.max(x1) + half_w + 1.0).ceil() as i32;
            let min_y = (y0.min(y1) - half_w - 1.0).floor() as i32;
            let max_y = (y0.max(y1) + half_w + 1.0).ceil() as i32;
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len_sq = (dx * dx + dy * dy).max(1e-4);

            for py in min_y.max(0)..=max_y.min(self.h as i32 - 1) {
                for px in min_x.max(0)..=max_x.min(self.w as i32 - 1) {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let t = (((fx - x0) * dx + (fy - y0) * dy) / len_sq).clamp(0.0, 1.0);
                    let d = (fx - (x0 + t * dx)).hypot(fy - (y0 + t * dy)) - half_w;
                    if d <= 0.5 {
                        let cov = (0.5 - d).clamp(0.0, 1.0);
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    }
                }
            }
        }

        fn blit_icon_rounded(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            icon: &DecodedIcon,
            alpha_mul: f32,
        ) {
            self.blit_icon_rounded_styled(x, y, w, h, r, icon, alpha_mul, false);
        }

        fn draw_checkmark(&mut self, cx: f32, cy: f32, sz: f32, col: [u8; 4]) {
            let stroke = (sz * 0.28).max(0.85);
            self.draw_line_thick(cx - sz * 0.52, cy + sz * 0.05, cx - sz * 0.10, cy + sz * 0.48, stroke, col);
            self.draw_line_thick(cx - sz * 0.10, cy + sz * 0.48, cx + sz * 0.56, cy - sz * 0.44, stroke, col);
        }

        fn blit_icon_rounded_styled(
            &mut self,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            r: f32,
            icon: &DecodedIcon,
            alpha_mul: f32,
            grayscale: bool,
        ) {
            if icon.w == 0 || icon.h == 0 || w <= 1.0 || h <= 1.0 {
                return;
            }
            let x0 = (x.floor() as i32).max(0);
            let y0 = (y.floor() as i32).max(0);
            let x1 = ((x + w).ceil() as i32).min(self.w as i32 - 1);
            let y1 = ((y + h).ceil() as i32).min(self.h as i32 - 1);

            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let r_eff = r.min(w * 0.5).min(h * 0.5);
            let hw = w * 0.5 - r_eff;
            let hh = h * 0.5 - r_eff;

            // Preserve natural aspect ratio cleanly (center-crop wide hero portraits into square circles)
            let src_aspect = icon.w as f32 / icon.h.max(1) as f32;
            let dst_aspect = w / h.max(1.0);
            let (src_x0, src_y0, src_w, src_h) = if src_aspect > dst_aspect * 1.08 {
                let cw = (icon.h as f32 * dst_aspect).min(icon.w as f32);
                ((icon.w as f32 - cw) * 0.5, 0.0, cw, icon.h as f32)
            } else if dst_aspect > src_aspect * 1.08 {
                let ch = (icon.w as f32 / dst_aspect).min(icon.h as f32);
                (0.0, (icon.h as f32 - ch) * 0.5, icon.w as f32, ch)
            } else {
                (0.0, 0.0, icon.w as f32, icon.h as f32)
            };

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;
                    if dist > 0.5 {
                        continue;
                    }
                    let cov = (0.5 - dist).clamp(0.0, 1.0) * alpha_mul.clamp(0.0, 1.0);
                    let fx = (src_x0 + (((px as f32 + 0.5) - x) / w) * src_w - 0.5)
                        .clamp(0.0, (icon.w as f32 - 1.0).max(0.0));
                    let fy = (src_y0 + (((py as f32 + 0.5) - y) / h) * src_h - 0.5)
                        .clamp(0.0, (icon.h as f32 - 1.0).max(0.0));
                    let sx0 = (fx.floor() as usize).min(icon.w as usize - 1);
                    let sy0 = (fy.floor() as usize).min(icon.h as usize - 1);
                    let sx1 = (sx0 + 1).min(icon.w as usize - 1);
                    let sy1 = (sy0 + 1).min(icon.h as usize - 1);
                    let tx = fx - sx0 as f32;
                    let ty = fy - sy0 as f32;
                    let coords = [
                        (sx0, sy0, (1.0 - tx) * (1.0 - ty)),
                        (sx1, sy0, tx * (1.0 - ty)),
                        (sx0, sy1, (1.0 - tx) * ty),
                        (sx1, sy1, tx * ty),
                    ];
                    let mut sum_a = 0.0_f32;
                    let mut sum_r = 0.0_f32;
                    let mut sum_g = 0.0_f32;
                    let mut sum_b = 0.0_f32;
                    for (sx, sy, wt) in coords {
                        let i = (sy * icon.w as usize + sx) * 4;
                        let sa = icon.rgba[i + 3] as f32 * wt;
                        sum_a += sa;
                        sum_r += icon.rgba[i] as f32 * sa;
                        sum_g += icon.rgba[i + 1] as f32 * sa;
                        sum_b += icon.rgba[i + 2] as f32 * sa;
                    }
                    if sum_a <= 0.01 {
                        continue;
                    }
                    let inv = 1.0 / sum_a;
                    let a = (sum_a * cov).round().clamp(0.0, 255.0) as u8;
                    let r_val = (sum_r * inv).round().clamp(0.0, 255.0);
                    let g_val = (sum_g * inv).round().clamp(0.0, 255.0);
                    let b_val = (sum_b * inv).round().clamp(0.0, 255.0);
                    let (ro, go, bo) = if grayscale {
                        let luma = (0.299 * r_val + 0.587 * g_val + 0.114 * b_val)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        (luma, luma, luma)
                    } else {
                        (r_val as u8, g_val as u8, b_val as u8)
                    };
                    self.blend_pixel(px, py, [ro, go, bo, a]);
                }
            }
        }

        fn draw_text(
            &mut self,
            font: Option<&FontVec>,
            text: &str,
            x: f32,
            center_y: f32,
            px_size: f32,
            col: [u8; 4],
        ) {
            self.draw_text_clipped(font, text, x, center_y, px_size, col, self.w as f32);
        }

        fn draw_text_wrapped(
            &mut self,
            font: Option<&FontVec>,
            text: &str,
            x: f32,
            start_y: f32,
            line_h: f32,
            px_size: f32,
            col: [u8; 4],
            max_width: f32,
            max_lines: usize,
        ) {
            let Some(f) = font else {
                return;
            };
            let scaled = f.as_scaled(PxScale::from(px_size));
            let space_w = scaled.h_advance(scaled.glyph_id(' '));
            let mut lines: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut cur_w = 0.0_f32;

            for word in text.split_whitespace() {
                let word_w: f32 = word.chars().map(|ch| scaled.h_advance(scaled.glyph_id(ch))).sum();
                if cur.is_empty() {
                    cur.push_str(word);
                    cur_w = word_w;
                } else if cur_w + space_w + word_w <= max_width {
                    cur.push(' ');
                    cur.push_str(word);
                    cur_w += space_w + word_w;
                } else {
                    lines.push(cur);
                    if lines.len() >= max_lines {
                        cur = String::new();
                        break;
                    }
                    cur = word.to_string();
                    cur_w = word_w;
                }
            }
            if !cur.is_empty() && lines.len() < max_lines {
                lines.push(cur);
            }
            for (i, line) in lines.into_iter().take(max_lines).enumerate() {
                self.draw_text_clipped(
                    font,
                    &line,
                    x,
                    start_y + i as f32 * line_h,
                    px_size,
                    col,
                    max_width,
                );
            }
        }

        fn measure_text(&self, font: Option<&FontVec>, text: &str, px_size: f32) -> f32 {
            let Some(font) = font else {
                return 0.0;
            };
            let scaled = font.as_scaled(PxScale::from(px_size));
            let mut w = 0.0_f32;
            let mut prev_id = None;
            for ch in text.chars() {
                let gid = scaled.glyph_id(ch);
                if let Some(prev) = prev_id {
                    w += scaled.kern(prev, gid);
                }
                w += scaled.h_advance(gid);
                prev_id = Some(gid);
            }
            w
        }

        fn draw_text_clipped(
            &mut self,
            font: Option<&FontVec>,
            text: &str,
            x: f32,
            center_y: f32,
            px_size: f32,
            col: [u8; 4],
            max_width: f32,
        ) {
            let Some(font) = font else {
                return;
            };
            let scaled = font.as_scaled(PxScale::from(px_size));
            let baseline = center_y + scaled.ascent() * 0.33;
            let mut pen_x = x;
            let mut prev_id = None;

            for ch in text.chars() {
                let gid = scaled.glyph_id(ch);
                if let Some(prev) = prev_id {
                    pen_x += scaled.kern(prev, gid);
                }
                let adv = scaled.h_advance(gid);
                if (pen_x - x) + adv > max_width {
                    break;
                }
                let glyph = gid.with_scale_and_position(px_size, point(pen_x, baseline));
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let bounds = outlined.px_bounds();
                    outlined.draw(|gx, gy, cov| {
                        let px = bounds.min.x as i32 + gx as i32;
                        let py = bounds.min.y as i32 + gy as i32;
                        let a = (col[3] as f32 * cov).round() as u8;
                        self.blend_pixel(px, py, [col[0], col[1], col[2], a]);
                    });
                }
                pen_x += adv;
                prev_id = Some(gid);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn embeds_and_draws_db_avatar_in_dock_hud_and_board() {
            let av = load_db_avatar().expect("embedded db_avatar.png should decode");
            assert_eq!((av.w, av.h), (128, 128));
            assert_eq!(av.rgba.len(), 128 * 128 * 4);

            let fonts = Fonts::load();
            let pal = AppTheme::default().colors();
            let mut dock = Canvas::new(DOCK_W as usize, DOCK_H as usize);
            render_dock_pill(&mut dock, Some(&av), 1.0, true, false, true, -1, pal);
            assert!(dock.bgra.iter().skip(3).step_by(4).any(|&a| a > 200));

            let mut board = Canvas::new(BOARD_W as usize, BOARD_H as usize);
            let data = CoachBoardData {
                hero_kda_badge: "Juggernaut · 5/1/4".to_string(),
                advice_title: "Проверь тайминги".to_string(),
                ..Default::default()
            };
            render_coach_board(&mut board, &fonts, Some(&av), 1.0, &data, pal);
            assert!(board.bgra.iter().skip(3).step_by(4).any(|&a| a > 200));

            let (bx, by, bw, bh, _) =
                compute_build_window_layout((0, 0, 1920, 1080), 5, true, true, false, 1.0);
            assert!(bx >= 1045 && bx + bw <= 1435, "bx={bx}, right={}", bx + bw);
            assert!(by + bh <= 908 && by >= 700, "by={by}, bottom={}", by + bh);

            let (_ox, oy) = compute_window_origin(OverlayPosition::TopCenter, (0, 0, 1920, 1080), 504, 80, 1.0);
            assert!(oy >= 66, "TopCenter must clear pre-horn banner: oy={oy}");

            for theme in AppTheme::ALL {
                let mut mcanvas = Canvas::new(MENU_W as usize, MENU_H_EXPANDED as usize);
                let hover_anims = [0.0, 1.0, 0.0, 0.5, 0.0, 1.0, 0.0, 0.0];
                render_in_game_menu_overlay(
                    &mut mcanvas,
                    &fonts,
                    1.0,
                    Role::Mid,
                    true,
                    &hover_anims,
                    1.0,
                    1.25,
                    0.5,
                    Some(&av),
                    [68, 186, 130, 255],
                    theme.colors(),
                );
                assert!(mcanvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));

                // Also verify draft toast renders crisp 34x34 portrait badge in active app theme
                let wide_portrait = DecodedIcon { w: 128, h: 72, rgba: vec![190; 128 * 72 * 4] };
                let active = ActiveToast {
                    toast: OverlayToast {
                        category_tag: "ДРАФТ".to_string(),
                        title: "Пик: Drow Ranger".to_string(),
                        severity: TipSeverity::Timing,
                        duration: Duration::from_secs(6),
                        icon: Some(Arc::new(wide_portrait)),
                        sound: None,
                    },
                    started_at: Instant::now() - Duration::from_millis(400),
                };
                let hud_snap = OverlayHudSnapshot {
                    visible: true,
                    in_match: true,
                    hero_key: "viper".to_string(),
                    hero_level: 7,
                    role_label: "Мид".to_string(),
                    hp_pct: 78,
                    mana_pct: 42,
                    mana_casts_badge: "Q ×4".to_string(),
                    next_item_badge: "Dragon Lance ~14м".to_string(),
                    clock_label: "05:32".to_string(),
                    timer1_label: "Руна усил. 0:28".to_string(),
                    timer1_hot: true,
                    timer2_label: "Мудрость 1:28".to_string(),
                    timer2_hot: false,
                    status_pill: "Выкуп · 210з".to_string(),
                    status_ready: true,
                    status_warning: false,
                    kda_label: "КДА 3 / 0 / 2".to_string(),
                    cs_label: "Крипы 34/6 · 495 GPM".to_string(),
                    farm_badge: "В норме +2".to_string(),
                    farm_severity: TipSeverity::Neutral,
                    hero_icon: Some(Arc::new(DecodedIcon {
                        w: 64,
                        h: 36,
                        rgba: vec![160; 64 * 36 * 4],
                    })),
                };
                let mut tcanvas = Canvas::new(LOGICAL_W as usize, 170);
                render_overlay_frame(
                    &mut tcanvas,
                    &fonts,
                    Some(&av),
                    1.0,
                    Some(&active),
                    None,
                    Some(&hud_snap),
                    1.3,
                    theme,
                );
                assert!(tcanvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));

                // Also verify Draft Picker overlay renders 5 themed hero cards with percentage badges
                let draft_data = DraftOverlayData {
                    visible: true,
                    role: Role::Mid,
                    enemies_count: 0,
                    ours_win_pct: 52,
                    enemy_summary: String::new(),
                    is_meta_fallback: true,
                    theme,
                    heroes: ["Storm Spirit", "Ember Spirit", "Puck", "Sand King", "Queen of Pain"]
                        .iter()
                        .enumerate()
                        .map(|(i, name)| DraftOverlayHero {
                            key: format!("h_{i}"),
                            name: (*name).to_string(),
                            fit_pct: (94 - i * 4) as u8,
                            reason: "Мета на роль".to_string(),
                            is_favorite: i == 0,
                            icon: Some(Arc::new(DecodedIcon {
                                w: 64,
                                h: 36,
                                rgba: vec![170; 64 * 36 * 4],
                            })),
                        })
                        .collect(),
                };
                let mut dr_canvas = Canvas::new(DRAFT_W as usize, DRAFT_H as usize);
                render_draft_overlay(
                    &mut dr_canvas,
                    &fonts,
                    1.0,
                    &draft_data,
                    &[0.0; 10],
                    -1,
                    0.8,
                    0.2,
                    Some(&av),
                );
                assert!(dr_canvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));
            }

            // Verify friendly live ward lifetime rings + enemy ward arc + 2-line PostGame toast
            let mm_data = MinimapOverlayData {
                in_match: true,
                ward_spots: vec![MinimapWardPin {
                    kind: WardKind::Observer,
                    u: 0.45,
                    v: 0.55,
                    remaining_secs: Some(18),
                }],
                friendly_wards: vec![
                    MinimapFriendlyWardPin {
                        u: 0.35,
                        v: 0.45,
                        is_sentry: false,
                        remaining_secs: 245,
                        total_secs: 360,
                        exact_timer: true,
                    },
                    MinimapFriendlyWardPin {
                        u: 0.65,
                        v: 0.60,
                        is_sentry: true,
                        remaining_secs: 30,
                        total_secs: 420,
                        exact_timer: true,
                    },
                ],
                missing_heroes: Vec::new(),
                enemy_wards: vec![MinimapEnemyWardPin {
                    u: 0.52,
                    v: 0.48,
                    is_sentry: false,
                    remaining_secs: 4.5,
                }],
                enemy_strip: Vec::new(),
            };
            let mut mm_canvas = Canvas::new(268, 268);
            render_minimap_overlay(&mut mm_canvas, &fonts, 14.0, 14.0, 240.0, true, &mm_data, pal);
            assert!(mm_canvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));

            let pg_toast = ActiveToast {
                toast: OverlayToast {
                    category_tag: "РАЗБОР".to_string(),
                    title: "Разбор Juggernaut · Оценка S · КДА 9/1/12 · 640 GPM\n10:00 крипы: 72 · Отличный контроль золота".to_string(),
                    severity: TipSeverity::Neutral,
                    duration: Duration::from_secs(7),
                    icon: Some(Arc::new(av.clone())),
                    sound: None,
                },
                started_at: Instant::now() - Duration::from_millis(500),
            };
            let mut pg_canvas = Canvas::new(LOGICAL_W as usize, 110);
            render_overlay_frame(
                &mut pg_canvas,
                &fonts,
                Some(&av),
                1.0,
                Some(&pg_toast),
                None,
                None,
                0.5,
                AppTheme::default(),
            );
            assert!(pg_canvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));

            // Verify dedicated persistent Post-Game Summary Card window + BuildWindow Focus footer
            let pg_card = PostGameOverlayData {
                visible: true,
                match_won: Some(true),
                hero_name: "Juggernaut".to_string(),
                role_label: "Керри".to_string(),
                grade: "S".to_string(),
                score_total: 92,
                duration_label: "35:45".to_string(),
                kda_label: "11 / 2 / 14".to_string(),
                gpm_xpm_label: "675 / 740".to_string(),
                cs_label: "268 / 16".to_string(),
                hero_icon: Some(Arc::new(av.clone())),
                sub_scores: [
                    ("Фарм".to_string(), 94),
                    ("Драки".to_string(), 92),
                    ("Тайминги".to_string(), 90),
                    ("Дисциплина".to_string(), 95),
                ],
                badges: vec!["Снайпер тайминга".to_string(), "Железный байбэк".to_string()],
                takeaways: [
                    "10:00 крипы: 74 · 675 GPM".to_string(),
                    "Battle Fury на 13:40 — быстрее плана".to_string(),
                    "Отличная дисциплина выкупа".to_string(),
                ],
                next_game_focus: "Цель на след. матч: реализуй Рошана сразу после BKB.".to_string(),
            };
            let mut pg_win = Canvas::new(POSTGAME_W as usize, POSTGAME_H as usize);
            render_postgame_overlay(&mut pg_win, &fonts, 1.0, &pg_card, 0.5, Some(&av), pal);
            assert!(pg_win.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));
            assert!(postgame_close_hit(POSTGAME_W - 40.0, 24.0, 1.0));
            assert!(!postgame_close_hit(40.0, 24.0, 1.0));
        }
    }
}
