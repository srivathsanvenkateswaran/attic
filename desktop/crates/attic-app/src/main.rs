//! Attic for desktop: the window, the app state and the screens.

// Release builds on Windows are GUI apps: no console window behind the player.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod covers;
mod model;
mod route;
mod screens;
mod services;
mod shell;

use std::path::Path;
use std::sync::Arc;

use app::DebugLaunch;
use attic_store::settings::WindowSize;

/// The 256 px app icon, decoded to the RGBA bytes egui expects.
fn window_icon() -> Option<Arc<egui::IconData>> {
    const PNG: &[u8] =
        include_bytes!("../../../packaging/linux/icons/hicolor/256x256/apps/attic.png");
    let image = image::load_from_memory(PNG).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }))
}

/// Release builds keep a bounded log for bug reports; debug builds keep writing to the terminal.
fn init_logging(data_dir: Option<&Path>) {
    let mut builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    #[cfg(not(debug_assertions))]
    if let Some(dir) = data_dir {
        let path = dir.join("attic.log");
        match LogFile::new(path.clone()) {
            Ok(log) => {
                eprintln!("Writing the log to {}", path.display());
                builder.target(env_logger::Target::Pipe(Box::new(log)));
            }
            Err(error) => eprintln!("cannot open log {}: {error}", path.display()),
        }
    }
    #[cfg(debug_assertions)]
    let _ = data_dir;
    builder.init();
}

/// One log file plus one previous generation, capped at 1 MiB each. `env_logger` serialises writes.
#[cfg(not(debug_assertions))]
struct LogFile {
    file: Option<std::fs::File>,
    path: std::path::PathBuf,
    bytes: u64,
}

#[cfg(not(debug_assertions))]
impl LogFile {
    const MAX_BYTES: u64 = 1024 * 1024;

    fn new(path: std::path::PathBuf) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        let bytes = file.metadata()?.len();
        Ok(Self {
            file: Some(file),
            path,
            bytes,
        })
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        // Windows cannot rename a file that is still open.
        drop(self.file.take());
        let previous = self.path.with_extension("log.1");
        let _ = std::fs::remove_file(&previous);
        if std::fs::rename(&self.path, &previous).is_err() {
            // A volume that refuses the rename still gets a bounded log.
            eprintln!(
                "could not rotate {} to {}",
                self.path.display(),
                previous.display()
            );
        }
        self.file = Some(
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&self.path)?,
        );
        self.bytes = 0;
        Ok(())
    }
}

#[cfg(not(debug_assertions))]
impl std::io::Write for LogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.bytes + buf.len() as u64 > Self::MAX_BYTES {
            self.rotate()?;
        }
        let file = self.file.as_mut().expect("log file is open");
        file.write_all(buf)?;
        self.bytes += buf.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self.file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

fn main() -> eframe::Result<()> {
    let data = attic_platform::paths::data_dir().ok();
    init_logging(data.as_deref());

    if !app::open_files::start("app.attic.desktop") {
        return Ok(());
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let debug = DebugLaunch::parse(&args);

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
        // Wayland matches this against attic.desktop; eframe also uses it for storage_dir.
        .with_app_id("attic")
        .with_inner_size([size.width as f32, size.height as f32])
        .with_min_inner_size([960.0, 640.0])
        .with_drag_and_drop(true);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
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
