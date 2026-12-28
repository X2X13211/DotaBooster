use crate::audio::{AudioEngine, AudioMode, CueTone};
use crate::coach::wards::WardKind;
use crate::coach::{Role, TipSeverity};
use crate::meta::DecodedIcon;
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
}

#[derive(Debug, Clone)]
pub struct MinimapWardPin {
    pub kind: WardKind,
    pub u: f32,
    pub v: f32,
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
}

impl Default for MenuOverlayData {
    fn default() -> Self {
        Self {
            visible: false,
            role: Role::Carry,
            live_dot: [224, 70, 94, 255],
        }
    }
}

#[derive(Clone, Default)]
pub struct MinimapOverlayData {
    pub in_match: bool,
    pub ward_spots: Vec<MinimapWardPin>,
    pub missing_heroes: Vec<MinimapMissingHeroPin>,
    pub enemy_wards: Vec<MinimapEnemyWardPin>,
    pub enemy_strip: Vec<MinimapEnemyStripPin>,
}

#[derive(Debug, Clone, Default)]
pub struct OverlayHudSnapshot {
    pub visible: bool,
    pub in_match: bool,
    pub clock_label: String,
    pub timer1_label: String,
    pub timer1_hot: bool,
    pub timer2_label: String,
    pub timer2_hot: bool,
    pub status_pill: String,
    pub status_ready: bool,
    pub farm_badge: String,
    pub farm_severity: TipSeverity,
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
    pub threats: Vec<BoardThreatItem>,
    pub hide_build: bool,
    pub hide_neutral: bool,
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
    SetMinimapConfig {
        on_left: bool,
        large: bool,
        wards_enabled: bool,
    },
    SetPosition(OverlayPosition),
    SetToastsEnabled(bool),
    SetHudEnabled(bool),
    SetAudioMode(AudioMode),
    SetAppearance { scale_mul: f32, opacity: f32 },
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
        let _ = self.tx.send(OverlayCmd::ShowSkillPill(
            format!("Прокачай: {skill_name}"),
            icon,
            Duration::from_secs(8),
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

    const LOGICAL_W: f32 = 504.0;
    const BOARD_W: f32 = 860.0;
    const BOARD_H: f32 = 340.0;
    const BUILD_W: f32 = 382.0;
    const DOCK_W: f32 = 42.0;
    const DOCK_H: f32 = 118.0;
    const MENU_W: f32 = 282.0;
    const MENU_H_COLLAPSED: f32 = 46.0;
    const MENU_H_EXPANDED: f32 = 116.0;
    const HOTKEY_ROSHAN_ID: i32 = 1;
    const HOTKEY_BOARD_ID: i32 = 2;
    const DB_AVATAR_PNG: &[u8] = include_bytes!("../../assets/db_avatar.png");

    #[derive(Clone, Copy)]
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
        let empty_title: Vec<u16> = "\0".encode_utf16().collect();
        let hinstance = unsafe { GetModuleHandleW(null_mut()) };

        for cls in [
            &toast_class,
            &board_class,
            &dock_class,
            &build_class,
            &minimap_class,
            &menu_class,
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
                282,
                116,
                null_mut(),
                null_mut(),
                hinstance,
                null_mut(),
            )
        };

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
        let mut toasts_enabled = true;
        let mut hud_enabled = true;
        let mut audio_mode = AudioMode::Chime;
        let mut minimap_on_left = true;
        let mut minimap_large = false;
        let mut minimap_wards_enabled = true;
        let mut user_scale = 1.0_f32;
        let mut user_opacity = 1.0_f32;
        let mut cur_hotkey = OverlayHotkey::AltX;
        let mut hud = OverlayHudSnapshot::default();
        let mut board_data = CoachBoardData::default();
        let mut build_win_data = BuildWindowData::default();
        let mut minimap_data = MinimapOverlayData::default();
        let mut menu_data = MenuOverlayData::default();
        let mut board_visible = false;
        let mut board_dirty = false;
        let mut build_dirty = false;
        let mut dock_dirty = true;
        let mut menu_dirty = true;
        let mut active_toast: Option<ActiveToast> = None;
        let mut active_skill: Option<ActiveSkillPill> = None;
        let mut toast_queue: VecDeque<OverlayToast> = VecDeque::new();
        let mut toast_shown = false;
        let mut board_shown = false;
        let mut build_shown = false;
        let mut minimap_shown = false;
        let mut dock_shown = false;
        let mut menu_shown = false;
        let anim_start = Instant::now();
        let mut hud_shown_at: Option<Instant> = None;
        let mut build_shown_at: Option<Instant> = None;
        let mut strip_shown_at: Option<Instant> = None;
        let mut last_toast_topmost = Instant::now();
        let mut last_board_topmost = Instant::now();
        let mut last_build_topmost = Instant::now();
        let mut last_build_vp: (i32, i32, i32, i32) = (0, 0, 0, 0);
        let mut last_minimap_topmost = Instant::now();
        let mut last_dock_topmost = Instant::now();
        let mut last_menu_topmost = Instant::now();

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
                            let dup_queued = toast_queue.iter().any(|t| t.title == toast.title);
                            if !dup_active && !dup_queued {
                                if active_toast.is_none() {
                                    activate_toast(toast, &mut active_toast, &audio, audio_mode);
                                } else if toast_queue.len() < 6 {
                                    // Never stack two toasts or fire two sounds at once: queue for next notification.
                                    if toast.severity == TipSeverity::Warning
                                        && toast_queue
                                            .front()
                                            .map(|f| f.severity != TipSeverity::Warning)
                                            .unwrap_or(true)
                                    {
                                        toast_queue.push_front(toast);
                                    } else {
                                        toast_queue.push_back(toast);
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
                        hud = new_hud;
                    }
                    Ok(OverlayCmd::SetBoardData(data)) => {
                        board_data = data;
                        board_dirty = true;
                    }
                    Ok(OverlayCmd::SetBuildWindow(data)) => {
                        let changed = build_win_data.visible != data.visible
                            || build_win_data.stage_tag != data.stage_tag
                            || build_win_data.role_label != data.role_label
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
                        minimap_data = data;
                    }
                    Ok(OverlayCmd::SetMenuData(data)) => {
                        if menu_data.visible != data.visible
                            || menu_data.role != data.role
                            || menu_data.live_dot != data.live_dot
                        {
                            menu_data = data;
                            MENU_BRIDGE.with(|b| {
                                b.borrow_mut().role = menu_data.role;
                            });
                            menu_dirty = true;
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
                        }
                    }
                    Ok(OverlayCmd::SetBoardVisible(vis)) => {
                        if board_visible != vis {
                            board_visible = vis;
                            board_dirty = true;
                            dock_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetPosition(pos)) => {
                        position = pos;
                    }
                    Ok(OverlayCmd::SetToastsEnabled(en)) => {
                        toasts_enabled = en;
                        if !en {
                            active_toast = None;
                            active_skill = None;
                            toast_queue.clear();
                        }
                    }
                    Ok(OverlayCmd::SetHudEnabled(en)) => {
                        if hud_enabled != en {
                            hud_enabled = en;
                            dock_dirty = true;
                        }
                    }
                    Ok(OverlayCmd::SetAudioMode(mode)) => {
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
                            board_dirty = true;
                            build_dirty = true;
                        }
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
                            AudioMode::Chime
                        } else {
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

            if let Some(ref active) = active_toast {
                if active.started_at.elapsed() >= active.toast.duration {
                    active_toast = None;
                    if let Some(next_toast) = toast_queue.pop_front() {
                        activate_toast(next_toast, &mut active_toast, &audio, audio_mode);
                    }
                }
            } else if let Some(next_toast) = toast_queue.pop_front() {
                activate_toast(next_toast, &mut active_toast, &audio, audio_mode);
            }

            if let Some(ref sk) = active_skill {
                if sk.started_at.elapsed() >= sk.duration {
                    active_skill = None;
                }
            }

            let dpi = unsafe { GetDpiForSystem() }.max(96) as f32;
            let scale = (dpi / 96.0).clamp(1.0, 2.5) * user_scale;
            let win_alpha = (user_opacity * 255.0).round().clamp(40.0, 255.0) as u8;
            DOCK_BRIDGE.with(|b| b.borrow_mut().scale = (dpi / 96.0).clamp(1.0, 2.5));
            MENU_BRIDGE.with(|b| b.borrow_mut().scale = (dpi / 96.0).clamp(1.0, 2.5));
            let vp = target_viewport_rect();

            // 1. Update Top Toast / Mini-HUD / Skill Pill Window
            let show_hud = hud_enabled && hud.visible;
            let show_toast = toasts_enabled && active_toast.is_some();
            let show_skill = toasts_enabled && active_skill.is_some();

            let anim_t = anim_start.elapsed().as_secs_f32();
            if show_hud {
                hud_shown_at.get_or_insert_with(Instant::now);
            } else {
                hud_shown_at = None;
            }
            let hud_reveal = hud_shown_at
                .map(|t0| ease_out_cubic((t0.elapsed().as_secs_f32() / 0.26).clamp(0.0, 1.0)))
                .unwrap_or(1.0);

            if !show_hud && !show_toast && !show_skill {
                if toast_shown {
                    unsafe { ShowWindow(hwnd_toast, SW_HIDE) };
                    toast_shown = false;
                }
            } else {
                let width = (LOGICAL_W * scale).round() as i32;
                let logical_h = compute_overlay_logical_height(show_hud, show_skill, show_toast);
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
                    anim_t,
                    hud_reveal,
                );
                let (screen_x, screen_y) = compute_window_origin(position, vp, width, height, scale);
                let need_topmost = !toast_shown || last_toast_topmost.elapsed() >= Duration::from_secs(2);
                if need_topmost {
                    last_toast_topmost = Instant::now();
                }
                present_layered(
                    hwnd_toast,
                    &canvas,
                    screen_x,
                    screen_y,
                    win_alpha,
                    !toast_shown,
                    need_topmost,
                );
                toast_shown = true;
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
                            );
                            let bx = vp.0 + (vp.2 - bw) / 2;
                            let by = vp.1 + ((vp.3 as f32 * 0.24).round() as i32).max(80);
                            present_layered(
                                hwnd_board,
                                &bcanvas,
                                bx,
                                by,
                                win_alpha,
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

            // 3. Translucent Horizontal In-Game Build Window aligned evenly above the Inventory
            let show_build_win = build_win_data.visible && !build_win_data.items.is_empty();
            if !hwnd_build.is_null() {
                if !show_build_win {
                    build_shown_at = None;
                    if build_shown {
                        unsafe { ShowWindow(hwnd_build, SW_HIDE) };
                        build_shown = false;
                    }
                } else {
                    let b_t0 = build_shown_at.get_or_insert_with(Instant::now);
                    let b_reveal =
                        ease_out_cubic((b_t0.elapsed().as_secs_f32() / 0.28).clamp(0.0, 1.0));
                    if vp != last_build_vp {
                        last_build_vp = vp;
                        build_dirty = true;
                    }
                    let need_topmost =
                        !build_shown || last_build_topmost.elapsed() >= Duration::from_secs(2);
                    // Smoothly animate pulse/shimmer while build bar is visible
                    if build_dirty || !build_shown || need_topmost || show_build_win {
                        build_dirty = false;
                        let col_count = build_win_data.items.len().clamp(1, 5);
                        let has_counters = !build_win_data.counters.is_empty();
                        let (bx, by, bw, bh, bscale) = compute_build_window_layout(
                            vp,
                            col_count,
                            has_counters,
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
                            anim_t,
                            b_reveal,
                        );
                        let build_alpha = ((win_alpha as f32) * 0.90).round().clamp(50.0, 226.0) as u8;
                        present_layered(
                            hwnd_build,
                            &bcanvas,
                            bx,
                            by,
                            build_alpha,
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
            if has_enemy_strip {
                strip_shown_at.get_or_insert_with(Instant::now);
            } else {
                strip_shown_at = None;
            }
            let strip_elapsed = strip_shown_at
                .map(|t0| t0.elapsed().as_secs_f32())
                .unwrap_or(1.0);
            let has_minimap_markers = minimap_data.in_match
                && ((minimap_wards_enabled && !minimap_data.ward_spots.is_empty())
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
                    let (mx, my, mw, mh) =
                        crate::vision::minimap_rect_in_viewport(vp, minimap_on_left, minimap_large);
                    let ms = (mw as f32 / 240.0).clamp(0.65, 1.8);
                    let strip_h = if has_enemy_strip {
                        (50.0 * ms).round() as i32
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
                        anim_t,
                        strip_elapsed,
                    );
                    let need_topmost =
                        !minimap_shown || last_minimap_topmost.elapsed() >= Duration::from_secs(2);
                    present_layered(
                        hwnd_minimap,
                        &mcanvas,
                        mx - pad_px,
                        my - pad_px - strip_h,
                        255,
                        !minimap_shown,
                        need_topmost,
                    );
                    minimap_shown = true;
                    if need_topmost {
                        last_minimap_topmost = Instant::now();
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
            let show_menu = !hwnd_menu.is_null() && menu_data.visible && gsi_live && !hud.in_match && dota_fg;
            if !hwnd_menu.is_null() {
                if !show_menu {
                    if menu_shown {
                        unsafe { ShowWindow(hwnd_menu, SW_HIDE) };
                        menu_shown = false;
                    }
                } else {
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
                    let need_topmost =
                        !menu_shown || last_menu_topmost.elapsed() >= Duration::from_secs(2);
                    let mscale = (dpi / 96.0).clamp(1.0, 2.5);
                    if menu_dirty || !menu_shown || need_topmost {
                        menu_dirty = false;
                        let mw = (MENU_W * mscale).round() as i32;
                        let mh_log = if menu_expanded {
                            MENU_H_EXPANDED
                        } else {
                            MENU_H_COLLAPSED
                        };
                        let mh = (mh_log * mscale).round() as i32;
                        let mut mcanvas = Canvas::new(mw as usize, mh as usize);
                        render_in_game_menu_overlay(
                            &mut mcanvas,
                            &fonts,
                            mscale,
                            cur_menu_role,
                            menu_expanded,
                            menu_hovered,
                            db_avatar.as_ref(),
                            menu_data.live_dot,
                        );
                        let mx = vp.0 + (vp.2 - mw) / 2;
                        let my = vp.1 + ((56.0 * (vp.3 as f32 / 1080.0).max(0.5)).round() as i32);
                        present_layered(hwnd_menu, &mcanvas, mx, my, 255, !menu_shown, need_topmost);
                        menu_shown = true;
                        if need_topmost {
                            last_menu_topmost = Instant::now();
                        }
                    }
                }
            }

            let sleep_ms = if show_toast || show_skill || has_minimap_markers || show_hud || show_build_win || show_menu {
                28
            } else {
                80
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

        match msg {
            WM_NCHITTEST => {
                if is_dock || is_menu {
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
            WM_LBUTTONDOWN if is_dock || is_menu => 0,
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
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn menu_hit_id(x_px: f32, y_px: f32, scale: f32, expanded: bool) -> i32 {
        let lx = x_px / scale.max(0.5);
        let ly = y_px / scale.max(0.5);
        if (6.0..=40.0).contains(&ly) {
            if (47.0..=145.0).contains(&lx) {
                return 0;
            }
            if (150.0..=180.0).contains(&lx) {
                return 1;
            }
            if (186.0..=216.0).contains(&lx) {
                return 2;
            }
            if (222.0..=252.0).contains(&lx) {
                return 3;
            }
        }
        if expanded && (48.0..=114.0).contains(&ly) {
            for i in 0..4 {
                let x0 = 15.0 + i as f32 * 65.0;
                if (x0..=(x0 + 58.0)).contains(&lx) {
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

    fn render_in_game_menu_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        scale: f32,
        role: Role,
        expanded: bool,
        hovered: i32,
        db_avatar: Option<&DecodedIcon>,
        live_dot: [u8; 4],
    ) {
        let pill_w = 272.0 * scale;
        let pill_h = 42.0 * scale;
        let pill_x = 5.0 * scale;
        let pill_y = 2.0 * scale;

        c.draw_card(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            21.0 * scale,
            [20, 19, 24, 244],
            [56, 52, 66, 238],
        );

        let cy = pill_y + pill_h * 0.5;
        if let Some(av) = db_avatar {
            c.blit_icon_rounded(
                pill_x + 10.0 * scale,
                cy - 13.0 * scale,
                26.0 * scale,
                26.0 * scale,
                6.0 * scale,
                av,
                1.0,
            );
            c.fill_circle(pill_x + 34.0 * scale, cy + 10.0 * scale, 3.2 * scale, live_dot);
        } else {
            c.fill_circle(pill_x + 23.0 * scale, cy, 9.0 * scale, [224, 70, 94, 245]);
        }

        let rpill_x = 47.0 * scale;
        let rpill_y = pill_y + 6.0 * scale;
        let rpill_w = 98.0 * scale;
        let rpill_h = 30.0 * scale;
        let rpill_bg = if expanded || hovered == 0 {
            [58, 56, 65, 250]
        } else {
            [46, 44, 52, 248]
        };
        c.fill_rounded_rect(rpill_x, rpill_y, rpill_w, rpill_h, 15.0 * scale, rpill_bg);
        draw_canvas_role_icon(
            c,
            role,
            rpill_x + 17.0 * scale,
            cy,
            scale,
            [246, 245, 250, 255],
            rpill_bg,
        );
        c.draw_text_clipped(
            fonts.bold(),
            role.label(),
            rpill_x + 31.0 * scale,
            cy,
            13.0 * scale,
            [246, 245, 250, 255],
            62.0 * scale,
        );

        let btn_centers = [(1, 165.0), (2, 201.0), (3, 237.0)];
        for (bid, bx_log) in btn_centers {
            let bx = bx_log * scale;
            let bg = if hovered == bid {
                [56, 54, 66, 250]
            } else {
                [38, 37, 44, 248]
            };
            c.fill_circle(bx, cy, 15.0 * scale, bg);
            let fg = [242, 240, 246, 255];
            match bid {
                1 => {
                    c.stroke_circle(bx - 2.0 * scale, cy - 2.2 * scale, 2.5 * scale, 1.1 * scale, fg);
                    c.draw_line_thick(bx - 5.2 * scale, cy + 4.4 * scale, bx + 1.2 * scale, cy + 4.4 * scale, 1.0 * scale, fg);
                    c.stroke_circle(bx + 3.2 * scale, cy - 2.6 * scale, 2.0 * scale, 1.0 * scale, fg);
                }
                2 => {
                    c.fill_rounded_rect(bx - 6.0 * scale, cy - 3.6 * scale, 12.0 * scale, 7.2 * scale, 3.0 * scale, fg);
                    c.draw_line_thick(bx - 3.6 * scale, cy, bx - 1.2 * scale, cy, 0.9 * scale, bg);
                    c.draw_line_thick(bx - 2.4 * scale, cy - 1.2 * scale, bx - 2.4 * scale, cy + 1.2 * scale, 0.9 * scale, bg);
                    c.fill_circle(bx + 2.8 * scale, cy - 0.6 * scale, 1.1 * scale, bg);
                }
                _ => {
                    c.draw_line_thick(bx - 4.4 * scale, cy + 4.4 * scale, bx + 4.2 * scale, cy + 4.4 * scale, 0.9 * scale, fg);
                    c.draw_line_thick(bx - 4.4 * scale, cy - 4.2 * scale, bx - 4.4 * scale, cy + 4.4 * scale, 0.9 * scale, fg);
                    c.draw_line_thick(bx, cy, bx + 4.6 * scale, cy - 4.6 * scale, 1.0 * scale, fg);
                    c.fill_circle(bx + 4.6 * scale, cy - 4.6 * scale, 1.4 * scale, fg);
                }
            }
        }

        if expanded {
            let mut slot_i = 0usize;
            for &r in &Role::ALL {
                if r == role {
                    continue;
                }
                let mx = (15.0 + slot_i as f32 * 65.0 + 29.0) * scale;
                let mcy = 68.0 * scale;
                let hid = 10 + slot_i as i32;
                let mbg = if hovered == hid {
                    [44, 42, 54, 248]
                } else {
                    [20, 19, 24, 244]
                };
                c.fill_circle(mx, mcy, 18.0 * scale, mbg);
                c.stroke_circle(mx, mcy, 18.0 * scale, 1.0 * scale, [52, 48, 62, 235]);
                draw_canvas_role_icon(c, r, mx, mcy, scale, [246, 245, 250, 255], mbg);

                let lp_x = (15.0 + slot_i as f32 * 65.0) * scale;
                let lp_y = 90.0 * scale;
                let lp_w = 58.0 * scale;
                let lp_h = 19.0 * scale;
                let lbg = if hovered == hid {
                    [42, 40, 50, 248]
                } else {
                    [18, 17, 22, 246]
                };
                c.fill_rounded_rect(lp_x, lp_y, lp_w, lp_h, 9.5 * scale, lbg);
                let tw = c.measure_text(fonts.bold(), r.label(), 10.5 * scale);
                c.draw_text_clipped(
                    fonts.bold(),
                    r.label(),
                    lp_x + ((lp_w - tw).max(4.0) * 0.5),
                    lp_y + lp_h * 0.5,
                    10.5 * scale,
                    [246, 245, 250, 255],
                    lp_w - 4.0,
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

    fn render_dock_pill(
        c: &mut Canvas,
        avatar: Option<&DecodedIcon>,
        scale: f32,
        hud_enabled: bool,
        audio_muted: bool,
        board_visible: bool,
        hovered: i32,
    ) {
        let pad = 3.0 * scale;
        let w = DOCK_W * scale - pad * 2.0;
        let h = DOCK_H * scale - pad * 2.0;
        c.draw_card(
            pad,
            pad,
            w,
            h,
            13.0 * scale,
            [18, 16, 20, 232],
            [92, 74, 48, 232],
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

    fn compute_overlay_logical_height(show_hud: bool, show_skill: bool, show_toast: bool) -> f32 {
        let mut h = 20.0_f32;
        if show_hud {
            h += 42.0 + 7.0;
        }
        if show_skill {
            h += 36.0 + 7.0;
        }
        if show_toast {
            h += 66.0;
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

    fn render_overlay_frame(
        c: &mut Canvas,
        fonts: &Fonts,
        avatar: Option<&DecodedIcon>,
        scale: f32,
        toast: Option<&ActiveToast>,
        skill: Option<&ActiveSkillPill>,
        hud: Option<&OverlayHudSnapshot>,
        anim_t: f32,
        hud_reveal: f32,
    ) {
        let pad = 12.0 * scale;
        let card_w = LOGICAL_W * scale - pad * 2.0;
        let mut cursor_y = pad;

        // 1. Compact In-Game Mini-HUD strip (Avatar + Timers + Farm Pace + Buyback / Roshan)
        if let Some(h) = hud {
            let reveal = hud_reveal.clamp(0.0, 1.0);
            let slide_y = (1.0 - reveal) * (-6.0 * scale);
            let hud_h = 42.0 * scale;
            let px_sz = 11.0 * scale;
            let chip_h = 26.0 * scale;
            let chip_y = cursor_y + slide_y + 8.0 * scale;
            let chip_cy = chip_y + chip_h * 0.5;
            let chip_r = 7.5 * scale;
            let gap = 5.0 * scale;
            let inner_pad = 7.0 * scale;
            let pulse = 0.5 + 0.5 * (anim_t * 3.4).sin();

            // Measure each chip upfront so the pill fits its essential telemetry tightly without clipping
            struct HudChip {
                text: String,
                bold: bool,
                with_avatar: bool,
                with_check: bool,
                bg: [u8; 4],
                border: [u8; 4],
                fg: [u8; 4],
                desired_w: f32,
            }

            let mut chips: Vec<HudChip> = Vec::with_capacity(5);
            let av_w = if avatar.is_some() { 22.0 * scale } else { 0.0 };
            let clock_tw = c.measure_text(fonts.bold(), &h.clock_label, 11.8 * scale);
            chips.push(HudChip {
                text: h.clock_label.clone(),
                bold: true,
                with_avatar: avatar.is_some(),
                with_check: false,
                bg: [30, 38, 62, (244.0 * reveal) as u8],
                border: [112, 186, 255, (228.0 * reveal) as u8],
                fg: [255, 214, 102, (255.0 * reveal) as u8],
                desired_w: av_w + clock_tw + 14.0 * scale,
            });

            if !h.timer1_label.is_empty() {
                let tw = c.measure_text(fonts.bold(), &h.timer1_label, px_sz);
                let (bg, border, fg) = if h.timer1_hot {
                    let b_a = ((210.0 + 45.0 * pulse) * reveal) as u8;
                    ([72, 46, 16, (246.0 * reveal) as u8], [255, 206, 78, b_a], [255, 240, 164, (255.0 * reveal) as u8])
                } else {
                    ([24, 36, 58, (238.0 * reveal) as u8], [84, 134, 214, (218.0 * reveal) as u8], [238, 246, 255, (255.0 * reveal) as u8])
                };
                chips.push(HudChip {
                    text: h.timer1_label.clone(),
                    bold: h.timer1_hot,
                    with_avatar: false,
                    with_check: false,
                    bg,
                    border,
                    fg,
                    desired_w: tw + 14.0 * scale,
                });
            }

            if !h.timer2_label.is_empty() {
                let tw = c.measure_text(fonts.bold(), &h.timer2_label, px_sz);
                let (bg, border, fg) = if h.timer2_hot {
                    let b_a = ((210.0 + 45.0 * pulse) * reveal) as u8;
                    ([72, 46, 16, (246.0 * reveal) as u8], [255, 206, 78, b_a], [255, 240, 164, (255.0 * reveal) as u8])
                } else {
                    ([30, 32, 60, (236.0 * reveal) as u8], [116, 124, 208, (216.0 * reveal) as u8], [220, 228, 255, (252.0 * reveal) as u8])
                };
                chips.push(HudChip {
                    text: h.timer2_label.clone(),
                    bold: h.timer2_hot,
                    with_avatar: false,
                    with_check: false,
                    bg,
                    border,
                    fg,
                    desired_w: tw + 14.0 * scale,
                });
            }

            if !h.farm_badge.is_empty() {
                let tw = c.measure_text(fonts.bold(), &h.farm_badge, px_sz);
                let (bg, border, fg) = match h.farm_severity {
                    TipSeverity::Neutral => ([18, 58, 46, (244.0 * reveal) as u8], [64, 222, 154, (238.0 * reveal) as u8], [138, 255, 202, (255.0 * reveal) as u8]),
                    TipSeverity::Timing => ([64, 44, 18, (244.0 * reveal) as u8], [246, 186, 74, (238.0 * reveal) as u8], [255, 228, 144, (255.0 * reveal) as u8]),
                    TipSeverity::Warning => ([70, 22, 36, (244.0 * reveal) as u8], [242, 84, 112, (238.0 * reveal) as u8], [255, 184, 198, (255.0 * reveal) as u8]),
                };
                chips.push(HudChip {
                    text: h.farm_badge.clone(),
                    bold: true,
                    with_avatar: false,
                    with_check: false,
                    bg,
                    border,
                    fg,
                    desired_w: tw + 14.0 * scale,
                });
            }

            if !h.status_pill.is_empty() {
                let tw = c.measure_text(fonts.bold(), &h.status_pill, px_sz);
                let is_pre_horn = h.status_pill == "До горна" || h.status_pill == "Нет данных";
                let is_rosh = h.status_pill.contains("Рошан");
                let check_extra = if h.status_ready { 12.0 * scale } else { 0.0 };
                let (bg, border, fg) = if h.status_ready {
                    let b_a = ((216.0 + 38.0 * pulse) * reveal) as u8;
                    ([16, 66, 46, (248.0 * reveal) as u8], [72, 242, 164, b_a], [146, 255, 204, (255.0 * reveal) as u8])
                } else if is_pre_horn {
                    ([22, 48, 74, (242.0 * reveal) as u8], [86, 188, 250, (236.0 * reveal) as u8], [166, 230, 255, (255.0 * reveal) as u8])
                } else if is_rosh {
                    ([72, 40, 16, (248.0 * reveal) as u8], [250, 172, 66, (248.0 * reveal) as u8], [255, 220, 140, (255.0 * reveal) as u8])
                } else {
                    ([74, 22, 38, (248.0 * reveal) as u8], [246, 88, 118, (248.0 * reveal) as u8], [255, 190, 202, (255.0 * reveal) as u8])
                };
                chips.push(HudChip {
                    text: h.status_pill.clone(),
                    bold: true,
                    with_avatar: false,
                    with_check: h.status_ready,
                    bg,
                    border,
                    fg,
                    desired_w: tw + 14.0 * scale + check_extra,
                });
            }

            let raw_chips_w: f32 = chips.iter().map(|ch| ch.desired_w).sum::<f32>()
                + gap * (chips.len().saturating_sub(1)) as f32;
            let needed_w = raw_chips_w + inner_pad * 2.0;
            let hud_w = needed_w.clamp(240.0 * scale, card_w);
            let hud_x = pad + (card_w - hud_w) * 0.5;
            let hud_y = cursor_y + slide_y;

            // Sleek dark obsidian HUD capsule with animated dual gradient sheen
            c.draw_card(
                hud_x,
                hud_y,
                hud_w,
                hud_h,
                12.0 * scale,
                [14, 18, 30, (236.0 * reveal) as u8],
                [98, 156, 236, (232.0 * reveal) as u8],
            );
            let sheen_w = (hud_w - 28.0 * scale).max(20.0);
            c.fill_rounded_rect(
                hud_x + 14.0 * scale,
                hud_y + 1.5 * scale,
                sheen_w * 0.52,
                1.8 * scale,
                0.9 * scale,
                [84, 212, 255, (215.0 * reveal) as u8],
            );
            c.fill_rounded_rect(
                hud_x + 14.0 * scale + sheen_w * 0.52,
                hud_y + 1.5 * scale,
                sheen_w * 0.48,
                1.8 * scale,
                0.9 * scale,
                [250, 194, 78, (215.0 * reveal) as u8],
            );
            let sweep = (anim_t * 0.42).fract();
            let glint_w = 52.0 * scale;
            let gx = hud_x + 14.0 * scale + sweep * (sheen_w - glint_w).max(0.0);
            c.fill_rounded_rect(
                gx,
                hud_y + 1.4 * scale,
                glint_w.min(sheen_w),
                2.0 * scale,
                1.0 * scale,
                [255, 255, 255, (145.0 * reveal) as u8],
            );

            let avail_for_chips = (hud_w - inner_pad * 2.0 - gap * (chips.len().saturating_sub(1)) as f32).max(60.0);
            let raw_sum: f32 = chips.iter().map(|ch| ch.desired_w).sum::<f32>().max(1.0);
            let width_scale = (avail_for_chips / raw_sum).min(1.0);

            let mut cx = hud_x + inner_pad;
            for ch in &chips {
                let cw = (ch.desired_w * width_scale).max(26.0 * scale);
                c.draw_card(cx, chip_y, cw, chip_h, chip_r, ch.bg, ch.border);

                let mut tx = cx + 7.0 * scale;
                if ch.with_avatar {
                    if let Some(av) = avatar {
                        let av_sz = 18.0 * scale;
                        c.blit_icon_rounded(
                            cx + 5.0 * scale,
                            chip_cy - av_sz * 0.5,
                            av_sz,
                            av_sz,
                            4.0 * scale,
                            av,
                            reveal,
                        );
                        tx = cx + 5.0 * scale + av_sz + 4.0 * scale;
                    }
                } else if ch.with_check {
                    c.draw_checkmark(cx + 10.5 * scale, chip_cy, 4.2 * scale, ch.fg);
                    tx = cx + 17.5 * scale;
                }
                let fnt = if ch.bold { fonts.bold() } else { fonts.regular() };
                let fsz = if ch.with_avatar { 11.8 * scale } else { px_sz };
                let max_tw = (cx + cw - 5.0 * scale - tx).max(12.0 * scale);
                c.draw_text_clipped(fnt, &ch.text, tx, chip_cy, fsz, ch.fg, max_tw);
                cx += cw + gap;
            }

            cursor_y += hud_h + 7.0 * scale;
        }

        // 2. Skill-Up Floating Pill ("Прокачай: ..." + real Dota 2 ability icon)
        if let Some(sk) = skill {
            let elapsed = sk.started_at.elapsed().as_secs_f32();
            let total = sk.duration.as_secs_f32().max(0.5);
            let alpha = (elapsed / 0.18).clamp(0.0, 1.0).min(((total - elapsed) / 0.35).clamp(0.0, 1.0));
            let a_u8 = (alpha * 255.0).round() as u8;

            let pill_w = 294.0 * scale;
            let pill_h = 36.0 * scale;
            let pill_x = pad + (card_w - pill_w) * 0.5;
            c.draw_card(
                pill_x,
                cursor_y,
                pill_w,
                pill_h,
                11.0 * scale,
                [18, 17, 23, ((242.0 * alpha) as u8)],
                [186, 134, 52, ((240.0 * alpha) as u8)],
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

            let toast_y = cursor_y + slide_y;
            let toast_h = 58.0 * scale;
            let cy = toast_y + toast_h * 0.5;
            let a_u8 = (alpha * 255.0).round() as u8;

            let theme = toast_theme(
                &active.toast.category_tag,
                &active.toast.title,
                active.toast.severity,
            );
            let accent = [theme.accent[0], theme.accent[1], theme.accent[2], a_u8];
            let border = [theme.border[0], theme.border[1], theme.border[2], ((245.0 * alpha) as u8)];
            let bg = [theme.bg[0], theme.bg[1], theme.bg[2], ((244.0 * alpha) as u8)];

            c.draw_card(
                pad,
                toast_y,
                card_w,
                toast_h,
                13.0 * scale,
                bg,
                border,
            );

            // Subtle inner highlight along top border
            c.fill_rounded_rect(
                pad + 16.0 * scale,
                toast_y + 1.4 * scale,
                card_w - 32.0 * scale,
                1.0 * scale,
                0.5 * scale,
                [theme.accent[0], theme.accent[1], theme.accent[2], ((48.0 * alpha) as u8)],
            );

            // Left icon centered vertically with subtle glow (clean pill without vertical side bar or badge label)
            let badge_cx = pad + 32.0 * scale;
            let badge_r = 14.5 * scale;
            c.fill_circle(
                badge_cx,
                cy,
                17.5 * scale,
                [theme.glow[0], theme.glow[1], theme.glow[2], ((34.0 * alpha) as u8)],
            );
            if let Some(ref ic) = active.toast.icon {
                let (iw, ih) = if ic.w == ic.h {
                    (31.0 * scale, 31.0 * scale)
                } else {
                    let ratio = (ic.h as f32 / ic.w.max(1) as f32).clamp(0.5, 0.95);
                    let w = 36.0 * scale;
                    let h = (w * ratio).clamp(19.0 * scale, 28.0 * scale);
                    (w, h)
                };
                c.blit_icon_rounded(
                    badge_cx - iw * 0.5,
                    cy - ih * 0.5,
                    iw,
                    ih,
                    5.0 * scale,
                    ic,
                    alpha,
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

            // Single headline vertically centered opposite the left icon
            let text_x = pad + 58.0 * scale;
            let max_title_w = (pad + card_w - 18.0 * scale - text_x).max(60.0 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &active.toast.title,
                text_x,
                cy,
                14.8 * scale,
                [245, 244, 250, a_u8],
                max_title_w,
            );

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
        let logical_bh = 102.0 + if has_counters { 34.0 } else { 0.0 };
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
        anim_t: f32,
        reveal: f32,
    ) {
        let rev = reveal.clamp(0.0, 1.0);
        let pad = 4.0 * scale;
        let total_w = c.w as f32 - pad * 2.0;
        let mut top_y = pad + (1.0 - rev) * (7.0 * scale);
        let pulse = 0.5 + 0.5 * (anim_t * 3.8).sin();

        if !data.counters.is_empty() {
            let bar_h = 29.0 * scale;
            c.draw_card(
                pad,
                top_y,
                total_w,
                bar_h,
                8.0 * scale,
                [16, 15, 24, (94.0 * rev) as u8],
                [214, 166, 78, ((160.0 + 40.0 * pulse) * rev) as u8],
            );

            let star_cx = pad + 13.0 * scale;
            let star_cy = top_y + bar_h * 0.5;
            draw_canvas_star(c, star_cx, star_cy, 5.2 * scale, [252, 208, 76, (245.0 * rev) as u8]);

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

                // Try full chip first; if 2nd/3rd has fallback text and won't fit completely, try item+hero icon only; else stop cleanly before clipping.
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
                    ([22, 54, 38, (132.0 * rev) as u8], [116, 238, 172, (250.0 * rev) as u8])
                } else if ctr.affordable {
                    ([24, 60, 42, (142.0 * rev) as u8], [134, 248, 182, (255.0 * rev) as u8])
                } else {
                    ([30, 26, 24, (124.0 * rev) as u8], [250, 208, 108, (252.0 * rev) as u8])
                };
                c.fill_rounded_rect(cx, top_y + 4.0 * scale, chip_w, bar_h - 8.0 * scale, 5.5 * scale, cbg);

                let mut tx = cx + 5.0 * scale;
                if ctr.owned {
                    c.draw_checkmark(tx + 3.5 * scale, star_cy, 3.6 * scale, ctxt);
                    tx += check_w;
                }
                if let Some(ref ic) = ctr.icon {
                    c.blit_icon_rounded(tx, top_y + 6.5 * scale, 18.0 * scale, 14.5 * scale, 3.0 * scale, ic, 0.92 * rev);
                    tx += item_ic_w;
                }
                let text_limit = (cx + chip_w - 4.5 * scale - hero_ic_w - tx).max(16.0 * scale);
                c.draw_text_clipped(fonts.bold(), &ctr.name, tx, star_cy, 9.0 * scale, ctxt, text_limit);
                tx += item_tw.min(text_limit);
                if use_fallback_text && !vs_fallback.is_empty() {
                    let rem = (cx + chip_w - 4.5 * scale - tx).max(0.0);
                    if rem > 6.0 {
                        c.draw_text_clipped(fonts.bold(), &vs_fallback, tx, star_cy, 8.6 * scale, [212, 208, 224, (235.0 * rev) as u8], rem);
                    }
                }
                if let Some(ref hic) = ctr.hero_icon {
                    let hsz = 15.5 * scale;
                    let hx = cx + chip_w - hsz - 4.0 * scale;
                    let hy_c = star_cy;
                    c.fill_circle(hx + hsz * 0.5, hy_c, hsz * 0.5 + 1.1 * scale, [234, 76, 98, (235.0 * rev) as u8]);
                    c.blit_icon_rounded_styled(
                        hx,
                        hy_c - hsz * 0.5,
                        hsz,
                        hsz,
                        hsz * 0.5,
                        hic,
                        0.96 * rev,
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
            [12, 13, 20, (92.0 * rev) as u8],
            [114, 128, 178, (165.0 * rev) as u8],
        );
        // Subtle animated top rim highlight
        let bw_inner = (total_w - 24.0 * scale).max(20.0);
        c.fill_rounded_rect(
            pad + 12.0 * scale,
            top_y + 1.2 * scale,
            bw_inner,
            1.4 * scale,
            0.7 * scale,
            [102, 188, 248, (105.0 * rev) as u8],
        );

        let hy = top_y + 13.0 * scale;
        c.fill_circle(pad + 12.0 * scale, hy, 4.4 * scale, [232, 74, 98, ((70.0 + 75.0 * pulse) * rev) as u8]);
        c.fill_circle(pad + 12.0 * scale, hy, 3.0 * scale, [236, 78, 102, (245.0 * rev) as u8]);
        c.draw_text(
            fonts.bold(),
            "СБОРКА",
            pad + 20.0 * scale,
            hy,
            10.2 * scale,
            [246, 244, 250, (252.0 * rev) as u8],
        );
        if !data.stage_tag.is_empty() {
            let st_w = c.measure_text(fonts.bold(), &data.stage_tag, 8.8 * scale);
            let st_x = pad + 70.0 * scale;
            c.fill_rounded_rect(st_x, hy - 7.5 * scale, st_w + 9.0 * scale, 15.0 * scale, 4.0 * scale, [40, 32, 24, (134.0 * rev) as u8]);
            c.draw_text(fonts.bold(), &data.stage_tag, st_x + 4.5 * scale, hy, 8.8 * scale, [242, 192, 92, (250.0 * rev) as u8]);
        }
        if !data.role_label.is_empty() {
            let rw = c.measure_text(fonts.bold(), &data.role_label, 9.0 * scale);
            c.draw_text(
                fonts.bold(),
                &data.role_label,
                pad + total_w - rw - 10.0 * scale,
                hy,
                9.0 * scale,
                [192, 190, 210, (242.0 * rev) as u8],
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
                ([18, 44, 32, (92.0 * rev) as u8], [66, 196, 128, (195.0 * rev) as u8], [118, 244, 174, (255.0 * rev) as u8])
            } else if item.affordable {
                let b_a = ((188.0 + 62.0 * pulse) * rev) as u8;
                ([22, 58, 40, (118.0 * rev) as u8], [102, 244, 172, b_a], [140, 252, 192, (255.0 * rev) as u8])
            } else if is_next {
                let b_a = ((182.0 + 58.0 * pulse) * rev) as u8;
                ([38, 30, 22, (104.0 * rev) as u8], [240, 184, 82, b_a], [248, 204, 106, (255.0 * rev) as u8])
            } else {
                ([20, 22, 30, (82.0 * rev) as u8], [86, 86, 114, (152.0 * rev) as u8], [198, 192, 214, (245.0 * rev) as u8])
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
                    if item.owned { 0.62 * rev } else { 0.90 * rev },
                );
            } else {
                c.fill_rounded_rect(img_x, img_y, img_w, img_h, 4.0 * scale, [40, 38, 52, (105.0 * rev) as u8]);
            }

            if (is_next || item.affordable) && !item.owned {
                let glint = (anim_t * 0.7).fract();
                let gx = img_x + glint * (img_w - 10.0 * scale);
                c.fill_rounded_rect(gx, img_y, 10.0 * scale, 1.5 * scale, 0.7 * scale, [255, 250, 220, ((110.0 + 90.0 * pulse) * rev) as u8]);
            }

            if item.owned {
                let bx = img_x + img_w - 11.5 * scale;
                let by_b = img_y + 1.5 * scale;
                c.fill_rounded_rect(bx, by_b, 10.5 * scale, 10.5 * scale, 3.0 * scale, [52, 196, 122, (240.0 * rev) as u8]);
                c.draw_checkmark(bx + 5.2 * scale, by_b + 5.3 * scale, 3.2 * scale, [12, 18, 16, (255.0 * rev) as u8]);
            } else if item.affordable {
                c.fill_rounded_rect(img_x + img_w - 11.5 * scale, img_y + 1.5 * scale, 10.5 * scale, 10.5 * scale, 3.0 * scale, [238, 182, 74, (240.0 * rev) as u8]);
                c.draw_text(fonts.bold(), "$", img_x + img_w - 8.6 * scale, img_y + 6.8 * scale, 8.0 * scale, [14, 14, 18, (255.0 * rev) as u8]);
            }

            let ntw = c.measure_text(fonts.bold(), &item.name, 8.2 * scale).min(tile_w - 5.0 * scale);
            c.draw_text_clipped(
                fonts.bold(),
                &item.name,
                tx + ((tile_w - ntw) * 0.5),
                row_y + 44.0 * scale,
                8.2 * scale,
                [244, 242, 248, (252.0 * rev) as u8],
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
                let a_col = if is_next {
                    [246, 200, 96, ((180.0 + 60.0 * pulse) * rev) as u8]
                } else {
                    [164, 160, 186, (195.0 * rev) as u8]
                };
                c.draw_line_thick(ax - 1.6 * scale, ay - 3.0 * scale, ax + 1.5 * scale, ay, 0.9 * scale, a_col);
                c.draw_line_thick(ax + 1.5 * scale, ay, ax - 1.6 * scale, ay + 3.0 * scale, 0.9 * scale, a_col);
            }
        }
    }

    fn render_minimap_overlay(
        c: &mut Canvas,
        fonts: &Fonts,
        pad_x: f32,
        pad_y: f32,
        map_sz: f32,
        wards_enabled: bool,
        data: &MinimapOverlayData,
        anim_t: f32,
        strip_elapsed: f32,
    ) {
        let s = (map_sz / 240.0).clamp(0.65, 1.8);
        let sonar_t = (anim_t * 0.9).fract();

        if !data.enemy_strip.is_empty() {
            let count = data.enemy_strip.len().min(5);
            let slot_w = ((map_sz - 12.0 * s) / 5.0).max(38.0 * s);
            let gap = 4.0 * s;
            let bar_w = (count as f32 * slot_w + (count.saturating_sub(1)) as f32 * gap + 12.0 * s)
                .min(map_sz + pad_x);
            let bar_h = 44.0 * s;
            let strip_rev = ease_out_cubic((strip_elapsed / 0.34).clamp(0.0, 1.0));
            let slide_y = (1.0 - strip_rev) * (8.0 * s);
            let bar_x = (pad_x + (map_sz - bar_w) * 0.5).max(2.0);
            let bar_y = (pad_y - bar_h - 4.0 * s + slide_y).max(2.0);

            c.draw_card(
                bar_x,
                bar_y,
                bar_w,
                bar_h,
                9.5 * s,
                [14, 15, 22, (238.0 * strip_rev) as u8],
                [86, 114, 168, (226.0 * strip_rev) as u8],
            );
            // Glass top highlight sheen
            c.fill_rounded_rect(
                bar_x + 12.0 * s,
                bar_y + 1.2 * s,
                (bar_w - 24.0 * s).max(16.0),
                1.3 * s,
                0.65 * s,
                [122, 206, 255, (140.0 * strip_rev) as u8],
            );

            let icon_sz = 25.0 * s;
            let step = (bar_w - 10.0 * s) / count.max(1) as f32;
            let pulse = 0.5 + 0.5 * (anim_t * 3.6).sin();
            for (idx, ep) in data.enemy_strip.iter().take(5).enumerate() {
                let item_rev = ease_out_cubic(
                    ((strip_elapsed - idx as f32 * 0.04) / 0.24).clamp(0.0, 1.0),
                );
                let scx = bar_x + 5.0 * s + (idx as f32 + 0.5) * step;
                let scy = bar_y + 15.5 * s;
                let (ring_col, badge_bg, badge_col, badge_txt, gray_icon, icon_alpha) = if ep.scanning {
                    (
                        [116, 120, 138, (225.0 * item_rev) as u8],
                        [28, 28, 38, (235.0 * item_rev) as u8],
                        [182, 188, 208, (240.0 * item_rev) as u8],
                        "···".to_string(),
                        true,
                        0.74 * item_rev,
                    )
                } else {
                    match ep.status {
                        EnemyPresenceStatusKind::Visible => (
                            [68, 226, 136, ((215.0 + 40.0 * pulse) * item_rev) as u8],
                            [18, 52, 34, (242.0 * item_rev) as u8],
                            [120, 248, 174, (255.0 * item_rev) as u8],
                            "ВИДНО".to_string(),
                            false,
                            0.98 * item_rev,
                        ),
                        EnemyPresenceStatusKind::Missing => {
                            let t = if ep.missing_secs >= 60 {
                                format!("{}:{:02}", ep.missing_secs / 60, ep.missing_secs % 60)
                            } else {
                                format!("{}с", ep.missing_secs)
                            };
                            let urgency = if ep.missing_secs >= 12 {
                                (205.0 + 50.0 * pulse) * item_rev
                            } else {
                                245.0 * item_rev
                            };
                            (
                                [240, 72, 98, urgency.round() as u8],
                                [60, 16, 26, (246.0 * item_rev) as u8],
                                [255, 138, 152, (255.0 * item_rev) as u8],
                                t,
                                false,
                                0.96 * item_rev,
                            )
                        }
                        EnemyPresenceStatusKind::Unknown => (
                            [158, 168, 190, (242.0 * item_rev) as u8],
                            [38, 42, 56, (242.0 * item_rev) as u8],
                            [220, 226, 240, (255.0 * item_rev) as u8],
                            "—".to_string(),
                            true,
                            0.88 * item_rev,
                        ),
                    }
                };

                if !ep.scanning && matches!(ep.status, EnemyPresenceStatusKind::Visible) {
                    c.fill_circle(scx, scy, icon_sz * 0.5 + 3.2 * s, [64, 224, 132, ((24.0 + 26.0 * pulse) * item_rev) as u8]);
                } else if !ep.scanning && matches!(ep.status, EnemyPresenceStatusKind::Missing) && ep.missing_secs >= 10 {
                    c.fill_circle(scx, scy, icon_sz * 0.5 + 3.2 * s, [242, 68, 96, ((22.0 + 28.0 * pulse) * item_rev) as u8]);
                }
                c.fill_circle(scx, scy, icon_sz * 0.5 + 1.8 * s, ring_col);
                c.fill_circle(scx, scy, icon_sz * 0.5, [28, 30, 42, (248.0 * item_rev) as u8]);
                if let Some(ref ic) = ep.icon {
                    c.blit_icon_rounded_styled(
                        scx - icon_sz * 0.5,
                        scy - icon_sz * 0.5,
                        icon_sz,
                        icon_sz,
                        icon_sz * 0.5,
                        ic,
                        icon_alpha,
                        gray_icon,
                    );
                } else {
                    let placeholder = if ep.scanning {
                        "?".to_string()
                    } else {
                        ep.hero_name.chars().take(2).collect()
                    };
                    let ptw = c.measure_text(fonts.bold(), &placeholder, 9.0 * s);
                    c.draw_text_clipped(
                        fonts.bold(),
                        &placeholder,
                        scx - (ptw * 0.5),
                        scy,
                        9.0 * s,
                        ring_col,
                        icon_sz,
                    );
                }

                let tw = c.measure_text(fonts.bold(), &badge_txt, 8.2 * s);
                let pw = (tw + 6.0 * s).clamp(20.0 * s, step - 2.0 * s);
                let px = scx - pw * 0.5;
                let py = bar_y + bar_h - 12.0 * s;
                c.fill_rounded_rect(px, py, pw, 10.5 * s, 3.5 * s, badge_bg);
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
            let glow_pulse = 0.5 + 0.5 * (anim_t * 2.8).sin();
            for spot in &data.ward_spots {
                let cx = pad_x + spot.u.clamp(0.02, 0.98) * map_sz;
                let cy = pad_y + spot.v.clamp(0.02, 0.98) * map_sz;
                let (col, glow, tag) = match spot.kind {
                    WardKind::Observer => ([250, 208, 56, 245], [250, 208, 56, (56.0 + 36.0 * glow_pulse) as u8], "OBS"),
                    WardKind::Sentry => ([64, 168, 255, 245], [64, 168, 255, (56.0 + 36.0 * glow_pulse) as u8], "SEN"),
                };
                c.fill_circle(cx, cy, (10.5 + 2.5 * glow_pulse) * s, glow);
                c.fill_circle(cx, cy, 8.2 * s, [14, 16, 22, 215]);
                c.stroke_circle(cx, cy, 8.2 * s, 2.0 * s, col);
                c.draw_line_thick(cx - 4.2 * s, cy, cx, cy - 2.6 * s, 0.9 * s, col);
                c.draw_line_thick(cx, cy - 2.6 * s, cx + 4.2 * s, cy, 0.9 * s, col);
                c.draw_line_thick(cx + 4.2 * s, cy, cx, cy + 2.6 * s, 0.9 * s, col);
                c.draw_line_thick(cx, cy + 2.6 * s, cx - 4.2 * s, cy, 0.9 * s, col);
                c.fill_circle(cx, cy, 1.7 * s, col);

                let tw = c.measure_text(fonts.bold(), tag, 8.5 * s);
                let pw = (tw + 8.0 * s).max(24.0 * s);
                let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
                let py = (cy + 9.5 * s).min(c.h as f32 - 13.0 * s);
                c.fill_rounded_rect(px, py, pw, 11.5 * s, 3.0 * s, [14, 16, 22, 232]);
                c.draw_text_clipped(fonts.bold(), tag, px + 4.0 * s, py + 5.8 * s, 8.5 * s, col, pw);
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
            // Expanding ping ring for live spotted enemy ward
            let ping_r = (8.0 + sonar_t * 10.0) * s;
            let ping_a = ((1.0 - sonar_t) * 190.0 * fade).round() as u8;
            c.stroke_circle(cx, cy, ping_r, 1.2 * s, [col[0], col[1], col[2], ping_a]);
            c.fill_circle(cx, cy, 12.0 * s, glow);
            c.fill_circle(cx, cy, 7.5 * s, [24, 12, 16, ((220.0 * fade) as u8)]);
            c.stroke_circle(cx, cy, 7.5 * s, 1.8 * s, col);
            c.fill_circle(cx, cy, 2.2 * s, col);

            let lbl = "ВАРД";
            let tw = c.measure_text(fonts.bold(), lbl, 8.4 * s);
            let pw = (tw + 8.0 * s).max(28.0 * s);
            let px = (cx - pw * 0.5).clamp(2.0, c.w as f32 - pw - 2.0);
            let py = (cy - 20.0 * s).max(2.0);
            c.fill_rounded_rect(px, py, pw, 12.0 * s, 3.0 * s, [28, 12, 18, ((235.0 * fade) as u8)]);
            c.draw_text_clipped(fonts.bold(), lbl, px + 4.0 * s, py + 5.5 * s, 8.4 * s, col, pw);
            let rem_frac = (ew.remaining_secs / 6.0).clamp(0.0, 1.0);
            c.fill_rounded_rect(px + 2.0 * s, py + 9.5 * s, ((pw - 4.0 * s) * rem_frac).max(2.0), 1.5 * s, 0.7 * s, col);
        }

        for mh in &data.missing_heroes {
            let cx = pad_x + mh.u.clamp(0.02, 0.98) * map_sz;
            let cy = pad_y + mh.v.clamp(0.02, 0.98) * map_sz;
            let r = 10.5 * s;

            // Smoothly expanding crimson sonar pulse on confirmed MIA positions
            let radar_r = r + 1.5 * s + sonar_t * 7.5 * s;
            let radar_a = ((1.0 - sonar_t) * 185.0).round() as u8;
            c.stroke_circle(cx, cy, radar_r, 1.3 * s, [238, 68, 96, radar_a]);
            c.fill_circle(cx, cy, r + 2.0 * s, [224, 62, 86, 225]);
            c.fill_circle(cx, cy, r, [20, 18, 26, 235]);
            if let Some(ref ic) = mh.icon {
                let isz = r * 1.85;
                c.blit_icon_rounded(
                    cx - isz * 0.5,
                    cy - isz * 0.5,
                    isz,
                    isz,
                    isz * 0.5,
                    ic,
                    0.96,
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
    ) {
        let pad = 10.0 * scale;
        let w = BOARD_W * scale - pad * 2.0;
        let h = BOARD_H * scale - pad * 2.0;

        // Outer translucent obsidian board
        c.draw_card(
            pad,
            pad,
            w,
            h,
            14.0 * scale,
            [17, 16, 21, 244],
            [68, 56, 74, 245],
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

        let skill_block_y = col_top + col_h - 68.0 * scale;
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
            36.0 * scale,
            8.0 * scale,
            [36, 33, 42, 255],
        );
        if let Some(ref ic) = data.skill_icon {
            let fsz = 24.0 * scale;
            let fx = c1_x + 18.0 * scale;
            let fy = pill_y + (36.0 * scale - fsz) * 0.5;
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
                pill_y + 18.0 * scale,
                9.0 * scale,
                [232, 146, 38, 255],
            );
        }
        c.draw_text_clipped(
            fonts.bold(),
            &data.skill_hint,
            c1_x + 48.0 * scale,
            pill_y + 18.0 * scale,
            12.2 * scale,
            [242, 240, 245, 255],
            col_w - 60.0 * scale,
        );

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

        y3 += 22.0 * scale;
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
                let title_w = (c3_x + col_w - 72.0 * scale - text_x).max(40.0 * scale);
                c.draw_text_clipped(
                    fonts.regular(),
                    &th.title,
                    text_x,
                    y3 + 11.0 * scale,
                    11.0 * scale,
                    [242, 240, 245, 255],
                    title_w,
                );
                c.draw_text_clipped(
                    fonts.bold(),
                    &th.tag,
                    c3_x + col_w - 66.0 * scale,
                    y3 + 11.0 * scale,
                    9.8 * scale,
                    [230, 172, 78, 255],
                    54.0 * scale,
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

    fn toast_theme(category_tag: &str, title: &str, severity: TipSeverity) -> ToastTheme {
        match category_tag {
            "ЛОТОС" => ToastTheme {
                bg: [18, 21, 46],
                border: [110, 114, 245],
                accent: [148, 152, 255],
                badge_bg: [86, 92, 232],
                glow: [110, 118, 255],
            },
            "МУДРОСТЬ" => ToastTheme {
                bg: [30, 16, 46],
                border: [168, 86, 245],
                accent: [204, 128, 255],
                badge_bg: [144, 62, 224],
                glow: [182, 92, 255],
            },
            "ТЕРЗАТЕЛЬ" => ToastTheme {
                bg: [15, 24, 38],
                border: [58, 162, 238],
                accent: [94, 202, 255],
                badge_bg: [36, 134, 214],
                glow: [76, 184, 255],
            },
            "РУНЫ" => {
                if title.contains("воды") || title.contains("Воды") {
                    ToastTheme {
                        bg: [15, 28, 40],
                        border: [62, 184, 238],
                        accent: [96, 216, 255],
                        badge_bg: [40, 148, 206],
                        glow: [76, 198, 255],
                    }
                } else {
                    ToastTheme {
                        bg: [26, 20, 16],
                        border: [188, 136, 52],
                        accent: [240, 186, 88],
                        badge_bg: [176, 124, 42],
                        glow: [238, 178, 74],
                    }
                }
            }
            "РОШАН" | "АЕГИС" => ToastTheme {
                bg: [33, 19, 17],
                border: [212, 114, 52],
                accent: [246, 164, 78],
                badge_bg: [184, 88, 38],
                glow: [236, 132, 54],
            },
            "ВАРДЫ" => ToastTheme {
                bg: [16, 26, 38],
                border: [74, 168, 245],
                accent: [250, 208, 72],
                badge_bg: [48, 122, 204],
                glow: [64, 168, 255],
            },
            "ДРАФТ" => ToastTheme {
                bg: [32, 17, 24],
                border: [194, 66, 92],
                accent: [236, 92, 116],
                badge_bg: [174, 48, 74],
                glow: [224, 74, 98],
            },
            "СБОРКА" => ToastTheme {
                bg: [16, 28, 24],
                border: [54, 158, 114],
                accent: [76, 204, 146],
                badge_bg: [38, 128, 88],
                glow: [68, 188, 134],
            },
            _ => match severity {
                TipSeverity::Warning => ToastTheme {
                    bg: [32, 17, 23],
                    border: [172, 56, 76],
                    accent: [230, 82, 104],
                    badge_bg: [158, 42, 64],
                    glow: [224, 70, 94],
                },
                TipSeverity::Timing => ToastTheme {
                    bg: [25, 21, 18],
                    border: [162, 122, 56],
                    accent: [234, 178, 84],
                    badge_bg: [152, 112, 46],
                    glow: [230, 172, 78],
                },
                TipSeverity::Neutral => ToastTheme {
                    bg: [18, 25, 23],
                    border: [56, 136, 98],
                    accent: [76, 196, 140],
                    badge_bg: [42, 114, 80],
                    glow: [68, 186, 130],
                },
            },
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
            let mut dock = Canvas::new(DOCK_W as usize, DOCK_H as usize);
            render_dock_pill(&mut dock, Some(&av), 1.0, true, false, true, -1);
            assert!(dock.bgra.iter().skip(3).step_by(4).any(|&a| a > 200));

            let mut board = Canvas::new(BOARD_W as usize, BOARD_H as usize);
            let data = CoachBoardData {
                hero_kda_badge: "Juggernaut · 5/1/4".to_string(),
                advice_title: "Проверь тайминги".to_string(),
                ..Default::default()
            };
            render_coach_board(&mut board, &fonts, Some(&av), 1.0, &data);
            assert!(board.bgra.iter().skip(3).step_by(4).any(|&a| a > 200));
        }

        #[test]
        fn build_window_is_aligned_above_inventory_and_translucent() {
            let (bx, by, bw, bh, bscale) =
                compute_build_window_layout((0, 0, 1920, 1080), 5, true, true, false, 1.0);
            // Centered above Inventory (1920/2 + 269 = 1229): cleanly right of buffs (<=1040) and left of shop/stash (>=1470)
            assert!(bx >= 1045 && bx + bw <= 1435, "bx={bx}, right={}", bx + bw);
            // Sits strictly above Inventory top border (~914px) with >=10px gap
            assert!(by + bh <= 908 && by >= 700, "by={by}, bottom={}", by + bh);

            let fonts = Fonts::load();
            let bdata = BuildWindowData {
                visible: true,
                stage_tag: "Early".to_string(),
                role_label: "Мид".to_string(),
                items: vec![
                    BuildWindowItem {
                        name: "Power Treads".to_string(),
                        cost: 1400,
                        target_time: "8м".to_string(),
                        ..Default::default()
                    },
                    BuildWindowItem {
                        name: "Blink".to_string(),
                        cost: 2250,
                        target_time: "14м".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let (_, _, bw3, bh3, sc3) =
                compute_build_window_layout((0, 0, 1920, 1080), 2, false, true, false, 1.0);
            assert!((bscale - 1.0).abs() < 0.01);
            let mut bcanvas = Canvas::new(bw3 as usize, bh3 as usize);
            render_build_window(&mut bcanvas, &fonts, sc3, &bdata, 0.0, 1.0);
            // Background interior pixel (below header row, outside tiles) must be translucent (alpha <= 115)
            let bg_sample_a = bcanvas.bgra[((20 * bw3 as usize) + (bw3 as usize / 2)) * 4 + 3];
            assert!(bg_sample_a > 40 && bg_sample_a <= 115, "alpha={bg_sample_a}");
        }

        #[test]
        fn top_hud_clears_before_horn_banner_and_renders_vibrant_chips() {
            let av = load_db_avatar().expect("embedded db_avatar.png should decode");
            let fonts = Fonts::load();
            let (_ox, oy) = compute_window_origin(OverlayPosition::TopCenter, (0, 0, 1920, 1080), 504, 80, 1.0);
            assert!(oy >= 66, "TopCenter must sit below Dota's DO GORNA banner: oy={oy}");

            let hud_h = compute_overlay_logical_height(true, false, false);
            let mut canvas = Canvas::new(LOGICAL_W as usize, hud_h as usize);
            let hud = OverlayHudSnapshot {
                visible: true,
                in_match: true,
                clock_label: "14:20".to_string(),
                timer1_label: "Руны 0:40".to_string(),
                timer1_hot: true,
                timer2_label: "Мудрость 6:40".to_string(),
                timer2_hot: false,
                status_pill: "Выкуп ОК · 360з".to_string(),
                status_ready: true,
                farm_badge: "Хорошо +6".to_string(),
                farm_severity: TipSeverity::Neutral,
                ..Default::default()
            };
            render_overlay_frame(&mut canvas, &fonts, Some(&av), 1.0, None, None, Some(&hud), 0.25, 1.0);
            assert!(canvas.bgra.iter().skip(3).step_by(4).any(|&a| a > 220));
        }
    }
}
