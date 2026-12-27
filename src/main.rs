// A release build on Windows is a window, without a console beside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// MAME writes its names in capitals, and so do the types named after them.
#![allow(clippy::upper_case_acronyms)]

mod app;
mod config;
mod distro;
mod i18n;
mod mame;
mod models;
#[cfg(test)]
mod testing;
mod ui;
mod utils;

use eframe::egui::ViewportBuilder;

fn main() -> eframe::Result {
    let window = ViewportBuilder::default()
        // The name of oxmameui.desktop, which gives the window its icon on
        // Wayland.
        .with_app_id("oxmameui")
        .with_inner_size([1200.0, 800.0]);
    let options = eframe::NativeOptions {
        viewport: window,
        ..Default::default()
    };
    let start: eframe::AppCreator = Box::new(|context| Ok(Box::new(app::MameApp::new(context))));
    eframe::run_native("OxMameUI", options, start)
}
