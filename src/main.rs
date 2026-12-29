#![windows_subsystem = "windows"]

mod app;
mod catalog;
mod cfg;
mod crosshair;
mod keys;
mod steam;
mod store;
mod vdf;

use eframe::egui;
use std::path::PathBuf;

/// `ConfigCenter.exe [Steam folder]` opens a folder other than the installed Steam.
fn main() -> eframe::Result {
    let root = std::env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ConfigCenter")
            .with_inner_size([980.0, 700.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("ConfigCenter", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, root)))))
}
