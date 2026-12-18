#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod hardware;
mod cleanup;
mod engine;
mod journal;
mod memory;
mod maintenance;
mod model;
mod monitor;
mod persistence;
mod ram;
mod registry;
mod startup;
mod system_info;
mod tweaks;
mod updater;
pub mod visual;

fn main() -> eframe::Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("hertztune=info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([1100.0, 720.0])
        .with_title("HertzTune");

    match image::load_from_memory(include_bytes!("../assets/hertztune.png")) {
        Ok(decoded) => {
            let icon = decoded.to_rgba8();
            let (width, height) = icon.dimensions();
            viewport = viewport.with_icon(egui::IconData {
                rgba: icon.into_raw(),
                width,
                height,
            });
        }
        Err(error) => {
            tracing::warn!(error = %error, "embedded application icon could not be decoded");
        }
    }

    let options = eframe::NativeOptions {
        viewport,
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
