use crate::coach::TipSeverity;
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
    pub kda_label: String,
    pub cs_label: String,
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

#[derive(Debug, Clone, Default)]
pub struct BoardThreatItem {
    pub title: String,
    pub tag: String,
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
}

enum OverlayCmd {
    ShowToast(OverlayToast),
    ShowSkillPill(String, Option<Arc<DecodedIcon>>, Duration),
    SetHud(OverlayHudSnapshot),
    SetBoardData(CoachBoardData),
    SetBoardVisible(bool),
    SetPosition(OverlayPosition),
    SetToastsEnabled(bool),
    SetHudEnabled(bool),
    SetAudioMuted(bool),
    SetAppearance { scale_mul: f32, opacity: f32 },
    SetBoardHotkey(OverlayHotkey),
}

pub struct OverlayController {
    tx: Sender<OverlayCmd>,
    hotkey_rx: Receiver<HotkeyEvent>,
}

impl OverlayController {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<OverlayCmd>();
        let (hk_tx, hk_rx) = mpsc::channel::<HotkeyEvent>();

        #[cfg(windows)]
        std::thread::spawn(move || win32_overlay::run_overlay_loop(rx, hk_tx));

        #[cfg(not(windows))]
        let _ = (rx, hk_tx);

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

    pub fn set_audio_muted(&self, muted: bool) {
        let _ = self.tx.send(OverlayCmd::SetAudioMuted(muted));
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
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetCursorPos,
        GetSystemMetrics, GetWindowRect, IsIconic, IsWindowVisible, PeekMessageW, RegisterClassExW,
        SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, HWND_TOPMOST, MSG,
        PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_HOTKEY, WNDCLASSEXW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_POPUP,
    };

    const LOGICAL_W: f32 = 504.0;
    const BOARD_W: f32 = 860.0;
    const BOARD_H: f32 = 316.0;
    const DOCK_W: f32 = 42.0;
    const DOCK_H: f32 = 118.0;
    const HOTKEY_ROSHAN_ID: i32 = 1;
    const HOTKEY_BOARD_ID: i32 = 2;
    const DB_AVATAR_PNG: &[u8] = include_bytes!("../../assets/db_avatar.png");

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

    pub fn run_overlay_loop(rx: Receiver<OverlayCmd>, hk_tx: Sender<HotkeyEvent>) {
        let fonts = Fonts::load();
        let db_avatar = load_db_avatar();

        let toast_class: Vec<u16> = "DotaBoosterOverlayWnd\0".encode_utf16().collect();
        let board_class: Vec<u16> = "DotaBoosterBoardWnd\0".encode_utf16().collect();
        let dock_class: Vec<u16> = "DotaBoosterDockWnd\0".encode_utf16().collect();
        let empty_title: Vec<u16> = "\0".encode_utf16().collect();
        let hinstance = unsafe { GetModuleHandleW(null_mut()) };

        for cls in [&toast_class, &board_class, &dock_class] {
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
        DOCK_BRIDGE.with(|b| {
            let mut m = b.borrow_mut();
            m.hwnd_dock = hwnd_dock as isize;
            m.scale = 1.0;
            m.hovered_btn = -1;
            m.dirty = true;
            m.clicked.clear();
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
        let mut audio_muted = false;
        let mut user_scale = 1.0_f32;
        let mut user_opacity = 1.0_f32;
        let mut cur_hotkey = OverlayHotkey::AltX;
        let mut hud = OverlayHudSnapshot::default();
        let mut board_data = CoachBoardData::default();
        let mut board_visible = false;
        let mut board_dirty = false;
        let mut dock_dirty = true;
        let mut active_toast: Option<ActiveToast> = None;
        let mut active_skill: Option<ActiveSkillPill> = None;
        let mut toast_queue: VecDeque<OverlayToast> = VecDeque::new();
        let mut toast_shown = false;
        let mut board_shown = false;
        let mut dock_shown = false;
        let mut last_toast_topmost = Instant::now();
        let mut last_board_topmost = Instant::now();
        let mut last_dock_topmost = Instant::now();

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
                            if toast.severity == TipSeverity::Warning || active_toast.is_none() {
                                active_toast = Some(ActiveToast {
                                    toast,
                                    started_at: Instant::now(),
                                });
                            } else if toast_queue.len() < 4 {
                                toast_queue.push_back(toast);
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
                    Ok(OverlayCmd::SetAudioMuted(m)) => {
                        if audio_muted != m {
                            audio_muted = m;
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
                        audio_muted = !audio_muted;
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

            if let Some(ref active) = active_toast {
                if active.started_at.elapsed() >= active.toast.duration {
                    active_toast = toast_queue.pop_front().map(|toast| ActiveToast {
                        toast,
                        started_at: Instant::now(),
                    });
                }
            } else if let Some(next_toast) = toast_queue.pop_front() {
                active_toast = Some(ActiveToast {
                    toast: next_toast,
                    started_at: Instant::now(),
                });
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
            let vp = target_viewport_rect();

            // 1. Update Top Toast / Mini-HUD / Skill Pill Window
            let show_hud = hud_enabled && hud.visible;
            let show_toast = toasts_enabled && active_toast.is_some();
            let show_skill = toasts_enabled && active_skill.is_some();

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

            // 3. Clickable 3-Button In-Game Quick Control Pill (Screenshot #12)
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
                            audio_muted,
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

            let sleep_ms = if show_toast || show_skill { 16 } else { 70 };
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

        match msg {
            WM_NCHITTEST => {
                if is_dock {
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
            WM_LBUTTONDOWN if is_dock => 0,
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
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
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

    fn target_viewport_rect() -> (i32, i32, i32, i32) {
        let cls_sdl: Vec<u16> = "SDL_app\0".encode_utf16().collect();
        let title_dota: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        unsafe {
            let mut hwnd = FindWindowW(cls_sdl.as_ptr(), title_dota.as_ptr());
            if hwnd.is_null() {
                hwnd = FindWindowW(std::ptr::null(), title_dota.as_ptr());
            }
            if !hwnd.is_null() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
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
            h += 58.0 + 7.0;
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
            OverlayPosition::TopCenter => (vp_x + (vp_w - win_w) / 2, vp_y + (52.0 * scale).round() as i32),
            OverlayPosition::TopRight => (
                vp_x + vp_w - win_w - margin_x,
                vp_y + (52.0 * scale).round() as i32,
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
    ) {
        let pad = 12.0 * scale;
        let card_w = LOGICAL_W * scale - pad * 2.0;
        let mut cursor_y = pad;

        // 1. Compact In-Game Mini-HUD strip (Avatar + Timers + Live KDA / Creeps / Farm Pace)
        if let Some(h) = hud {
            let hud_h = 58.0 * scale;
            c.draw_card(
                pad,
                cursor_y,
                card_w,
                hud_h,
                10.0 * scale,
                [17, 16, 20, 236],
                [58, 50, 64, 240],
            );

            // Top Row: Brand DB Avatar + Match Clock + 2 Timers + Buyback/Roshan status
            let cy1 = cursor_y + 17.0 * scale;
            let mut x = pad + 11.0 * scale;
            if let Some(av) = avatar {
                let av_sz = 20.0 * scale;
                c.blit_icon_rounded(x, cy1 - av_sz * 0.5, av_sz, av_sz, 0.0, av, 1.0);
                x += 25.0 * scale;
            }

            c.draw_text(
                fonts.bold(),
                &h.clock_label,
                x,
                cy1,
                13.0 * scale,
                [230, 172, 78, 255],
            );
            x += 48.0 * scale;

            let t1_col = if h.timer1_hot {
                [230, 172, 78, 255]
            } else {
                [236, 234, 240, 245]
            };
            c.draw_text_clipped(
                fonts.regular(),
                &h.timer1_label,
                x,
                cy1,
                12.0 * scale,
                t1_col,
                122.0 * scale,
            );
            x += 124.0 * scale;

            let t2_col = if h.timer2_hot {
                [230, 172, 78, 255]
            } else {
                [168, 163, 178, 235]
            };
            c.draw_text_clipped(
                fonts.regular(),
                &h.timer2_label,
                x,
                cy1,
                12.0 * scale,
                t2_col,
                122.0 * scale,
            );

            let status_col = if h.status_ready {
                [68, 186, 130, 255]
            } else {
                [224, 70, 94, 255]
            };
            let right_x = pad + card_w - 130.0 * scale;
            c.draw_text_clipped(
                fonts.bold(),
                &h.status_pill,
                right_x,
                cy1,
                11.6 * scale,
                status_col,
                118.0 * scale,
            );

            // Subtle divider line between timers & farm telemetry row
            c.fill_rounded_rect(
                pad + 12.0 * scale,
                cursor_y + 32.0 * scale,
                card_w - 24.0 * scale,
                1.0 * scale,
                0.5 * scale,
                [46, 42, 54, 220],
            );

            // Bottom Row: KDA + Last Hits / Denies / GPM + Farm Pace Rating
            let cy2 = cursor_y + 45.0 * scale;
            c.draw_text_clipped(
                fonts.bold(),
                &h.kda_label,
                pad + 14.0 * scale,
                cy2,
                11.5 * scale,
                [236, 234, 240, 250],
                128.0 * scale,
            );
            c.draw_text_clipped(
                fonts.regular(),
                &h.cs_label,
                pad + 148.0 * scale,
                cy2,
                11.5 * scale,
                [188, 182, 200, 245],
                205.0 * scale,
            );
            let farm_col = match h.farm_severity {
                TipSeverity::Neutral => [68, 186, 130, 255],
                TipSeverity::Timing => [230, 172, 78, 255],
                TipSeverity::Warning => [224, 70, 94, 255],
            };
            c.draw_text_clipped(
                fonts.bold(),
                &h.farm_badge,
                pad + card_w - 122.0 * scale,
                cy2,
                11.5 * scale,
                farm_col,
                110.0 * scale,
            );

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
                "Укажи врагов во вкладке Драфт",
                c3_x + 12.0 * scale,
                y3 + 12.0 * scale,
                11.5 * scale,
                [149, 143, 158, 255],
                col_w - 24.0 * scale,
            );
        } else {
            for th in data.threats.iter().take(3) {
                c.fill_rounded_rect(
                    c3_x + 12.0 * scale,
                    y3,
                    col_w - 24.0 * scale,
                    24.0 * scale,
                    5.0 * scale,
                    [36, 33, 42, 240],
                );
                c.draw_text_clipped(
                    fonts.regular(),
                    &th.title,
                    c3_x + 20.0 * scale,
                    y3 + 12.0 * scale,
                    11.5 * scale,
                    [242, 240, 245, 255],
                    col_w - 94.0 * scale,
                );
                c.draw_text_clipped(
                    fonts.bold(),
                    &th.tag,
                    c3_x + col_w - 66.0 * scale,
                    y3 + 12.0 * scale,
                    10.0 * scale,
                    [230, 172, 78, 255],
                    54.0 * scale,
                );
                y3 += 28.0 * scale;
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

            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = ((px as f32 + 0.5) - cx).abs() - hw;
                    let dy = ((py as f32 + 0.5) - cy).abs() - hh;
                    let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r_eff;
                    if dist > 0.5 {
                        continue;
                    }
                    let cov = (0.5 - dist).clamp(0.0, 1.0) * alpha_mul.clamp(0.0, 1.0);
                    let fx = ((((px as f32 + 0.5) - x) / w) * icon.w as f32 - 0.5)
                        .clamp(0.0, (icon.w as f32 - 1.0).max(0.0));
                    let fy = ((((py as f32 + 0.5) - y) / h) * icon.h as f32 - 0.5)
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
                    self.blend_pixel(
                        px,
                        py,
                        [
                            (sum_r * inv).round().clamp(0.0, 255.0) as u8,
                            (sum_g * inv).round().clamp(0.0, 255.0) as u8,
                            (sum_b * inv).round().clamp(0.0, 255.0) as u8,
                            a,
                        ],
                    );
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
    }
}
