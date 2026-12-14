#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod engine;
mod model;
mod monitor;
mod persistence;
mod visual;
mod updater;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 820.0])
            .with_min_inner_size([1040.0, 700.0])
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
