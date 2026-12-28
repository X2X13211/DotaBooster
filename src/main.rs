#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod auth;
mod coach;
mod gsi;
mod meta;
mod overlay;
mod steam;
mod ui;
mod vision;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, ViewportBuilder};
use gsi::server::{spawn_gsi_server, SharedGsiState, DEFAULT_GSI_PORT};
use std::sync::Arc;
use ui::{DotaBoosterShell, LOGIN_WIN_H, LOGIN_WIN_W};

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/db_avatar.png")).ok()?;
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

#[cfg(windows)]
struct SingleInstanceGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let mutex_name: Vec<u16> = "Local\\DotaBoosterSingleInstance\0"
        .encode_utf16()
        .collect();
    unsafe {
        let handle = CreateMutexW(ptr::null(), 0, mutex_name.as_ptr());
        if handle.is_null() {
            // Do not block startup if OS mutex creation unexpectedly fails.
            return Some(SingleInstanceGuard(ptr::null_mut()));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            let title: Vec<u16> = "DotaBooster\0".encode_utf16().collect();
            let hwnd = FindWindowW(ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

#[cfg(not(windows))]
fn acquire_single_instance() -> Option<()> {
    Some(())
}

fn main() -> Result<(), eframe::Error> {
    let _instance_guard = match acquire_single_instance() {
        Some(guard) => guard,
        None => return Ok(()),
    };

    let shared_gsi = Arc::new(SharedGsiState::default());
    spawn_gsi_server(DEFAULT_GSI_PORT, Arc::clone(&shared_gsi));

    let mut viewport = ViewportBuilder::default()
        .with_title("DotaBooster")
        .with_decorations(false)
        .with_inner_size([LOGIN_WIN_W, LOGIN_WIN_H])
        .with_min_inner_size([LOGIN_WIN_W, LOGIN_WIN_H])
        .with_max_inner_size([LOGIN_WIN_W, LOGIN_WIN_H])
        .with_resizable(false)
        .with_maximize_button(false);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DotaBooster",
        options,
        Box::new(move |cc| {
            load_windows_fonts(&cc.egui_ctx);
            Ok(Box::new(DotaBoosterShell::new(cc, Arc::clone(&shared_gsi))))
        }),
    )
}

fn load_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("SegoeUI".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "SegoeUI".to_owned());
    }

    let heading_bytes = std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segoeui.ttf"));
    if let Ok(bytes) = heading_bytes {
        fonts
            .font_data
            .insert("SegoeUIBold".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Name("heading".into()))
            .or_default()
            .insert(0, "SegoeUIBold".to_owned());
    } else {
        let prop = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(FontFamily::Name("heading".into()), prop);
    }

    ctx.set_fonts(fonts);
}
