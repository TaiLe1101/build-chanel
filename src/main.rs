#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod app;
pub mod app_settings;
pub mod logger;
pub mod models;
pub mod services;
pub mod storage;
pub mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let win = app_settings::WINDOW_CONFIG;
    let mut viewport = egui::ViewportBuilder::default()
        .with_decorations(win.decorations)
        .with_maximized(win.start_maximized)
        .with_resizable(true)
        .with_inner_size(win.default_size)
        .with_min_inner_size(win.min_size)
        .with_title(win.title);

    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/icon_256x256.png"))
    {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        win.title,
        options,
        Box::new(|cc| Ok(Box::new(app::AutoYouTubeApp::new(cc)))),
    )
}
