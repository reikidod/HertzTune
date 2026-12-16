#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod engine;
mod model;
mod monitor;
mod persistence;
mod visual;
mod updater;
mod nvidia;
mod benchmark;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1100.0, 720.0])
            .with_title("HertzTune"),
        ..Default::default()
    };
    eframe::run_native(
        "HertzTune",
        options,
        Box::new(|cc| {
            app::configure_theme(&cc.egui_ctx);
            Ok(Box::new(app::HertzTuneApp::new()))
        }),
    )
}
