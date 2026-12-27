#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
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
use ui::DotaBusterApp;

fn main() -> Result<(), eframe::Error> {
    let shared_gsi = Arc::new(SharedGsiState::default());
    spawn_gsi_server(DEFAULT_GSI_PORT, Arc::clone(&shared_gsi));

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("DotaBuster")
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size([360.0, 160.0]),
        ..Default::default()
    };

    eframe::run_native(
        "DotaBuster",
        options,
        Box::new(move |cc| {
            load_windows_fonts(&cc.egui_ctx);
            Ok(Box::new(DotaBusterApp::new(cc, Arc::clone(&shared_gsi))))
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
