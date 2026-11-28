//! Attic for desktop: the window, the app state and the screens.

// Routes, services and models are merged before the screens; keep them available while the screen
// tasks land.
#![allow(dead_code)]

mod app;
mod covers;
mod model;
mod route;
mod screens;
mod services;
mod shell;

use app::DebugLaunch;
use attic_store::settings::WindowSize;

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    if !app::open_files::start("app.attic.desktop") {
        return Ok(());
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let debug = DebugLaunch::parse(&args);

    let data = attic_platform::paths::data_dir().ok();
    let persistence_path = data.as_ref().map(|dir| dir.join("window.ron"));
    let saved_size = data
        .as_ref()
        .and_then(|dir| attic_store::Store::open(&dir.join("attic.db")).ok())
        .and_then(|store| store.window_size().ok().flatten());
    let size = debug.size.or(saved_size).unwrap_or(WindowSize {
        width: 1280,
        height: 800,
    });

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Attic")
        .with_inner_size([size.width as f32, size.height as f32])
        .with_min_inner_size([960.0, 640.0])
        .with_drag_and_drop(true);
    if cfg!(target_os = "macos") {
        // Full-size content, a transparent title bar and no title text leave the 28 point strip to
        // the shell. The traffic lights stay at the start of that strip.
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        persistence_path,
        ..Default::default()
    };
    let launch_size = Some(WindowSize {
        width: size.width.max(960),
        height: size.height.max(640),
    });

    eframe::run_native(
        "Attic",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::AtticApp::new(
                cc,
                debug.clone(),
                launch_size,
            )?))
        }),
    )
}
