#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod engine;
mod model;
mod maintenance;
mod monitor;
mod persistence;
mod ram;
mod updater;
pub mod visual;

fn main() -> eframe::Result<()> {
    let icon = image::load_from_memory(include_bytes!("../assets/hertztune.png"))
        .expect("embedded icon is a valid PNG")
        .to_rgba8();
    let (width, height) = icon.dimensions();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1100.0, 720.0])
            .with_title("HertzTune")
            .with_icon(egui::IconData {
                rgba: icon.into_raw(),
                width,
                height,
            }),
        ..Default::default()
    };
    eframe::run_native(
        "HertzTune",
        options,
        Box::new(|cc| {
            app::configure_theme(&cc.egui_ctx);
            Ok(Box::new(app::HertzTuneApp::new(&cc.egui_ctx)))
        }),
    )
}
