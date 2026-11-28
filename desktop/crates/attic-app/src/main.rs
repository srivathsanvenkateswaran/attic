//! Attic for desktop: the window, the app state and the screens.

// The skeleton declares routes and services before every screen uses them.
#![allow(dead_code)]

mod app;
mod covers;
mod model;
mod route;
mod screens;
mod services;
mod shell;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Attic")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([960.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Attic",
        options,
        Box::new(|cc| Ok(Box::new(app::AtticApp::new(cc)))),
    )
}
