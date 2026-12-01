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

#[cfg(test)]
mod rc_template {
    include!("rc_template.rs");
}

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app::DebugLaunch;
use attic_store::settings::WindowSize;
use parking_lot::RwLock;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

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

/// The first window size and the smallest size it may be dragged to, both in points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct InitialWindow {
    size: WindowSize,
    min: egui::Vec2,
}

/// Fit the requested inner size into the primary monitor's work area. The frame sits outside the
/// inner size on Windows, so it is taken out before clamping. A smaller work area also lowers the
/// minimum, so a window that fits on screen can never be dragged below that screen.
fn fit_window(
    requested: WindowSize,
    work_area: Option<egui::Vec2>,
    frame: egui::Vec2,
) -> InitialWindow {
    let area =
        work_area.map(|area| egui::vec2((area.x - frame.x).max(1.0), (area.y - frame.y).max(1.0)));
    let width = area.map_or(requested.width as f32, |area| {
        (requested.width as f32).min(area.x)
    });
    let height = area.map_or(requested.height as f32, |area| {
        (requested.height as f32).min(area.y)
    });
    InitialWindow {
        size: WindowSize {
            width: width.max(1.0).round() as u32,
            height: height.max(1.0).round() as u32,
        },
        min: egui::vec2(960.0f32.min(width), 640.0f32.min(height)),
    }
}

/// Connected monitor rectangles in physical pixels, which is the unit eframe saves positions in.
fn connected_monitors(event_loop: &ActiveEventLoop) -> Vec<egui::Rect> {
    event_loop
        .available_monitors()
        .map(|monitor| {
            let size = monitor.size();
            let position = monitor.position();
            egui::Rect::from_min_size(
                egui::pos2(position.x as f32, position.y as f32),
                egui::vec2(size.width as f32, size.height as f32),
            )
        })
        .collect()
}

/// A connected monitor as winit reports it: a rectangle in physical pixels and its scale factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorInfo {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f32,
}

impl MonitorInfo {
    fn from_winit(monitor: &winit::monitor::MonitorHandle) -> Self {
        let position = monitor.position();
        let size = monitor.size();
        Self {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
            scale_factor: monitor.scale_factor() as f32,
        }
    }

    /// The rectangle in points, at the scale of the viewport placing the pop-over. Windows that
    /// report no pixel ratio fall back to the factor winit reported for this monitor.
    pub fn rect(self, pixels_per_point: f32) -> egui::Rect {
        let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
            pixels_per_point
        } else {
            self.scale_factor
        }
        .max(0.01);
        egui::Rect::from_min_size(
            egui::pos2(self.x as f32 / scale, self.y as f32 / scale),
            egui::vec2(self.width as f32 / scale, self.height as f32 / scale),
        )
    }
}

/// Published by the running event loop and read by the mini player without opening a second one.
pub type SharedMonitors = Arc<RwLock<Vec<MonitorInfo>>>;

fn monitor_infos(event_loop: &ActiveEventLoop) -> Vec<MonitorInfo> {
    event_loop
        .available_monitors()
        .map(|monitor| MonitorInfo::from_winit(&monitor))
        .collect()
}

/// The usable area of the primary monitor and the frame around the window, both in points.
/// Windows and macOS report a work area; winit 0.30 does not, so Linux keeps the 32-point panel
/// reserve used before. On the review laptop (1920x1080 at 150%) that leaves 1280x688.
fn primary_fit(event_loop: &ActiveEventLoop) -> (Option<egui::Vec2>, egui::Vec2) {
    const PANEL_RESERVE_PT: f32 = 32.0;
    let Some(monitor) = event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next())
    else {
        return (None, egui::Vec2::ZERO);
    };
    let scale = monitor.scale_factor() as f32;
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let area = match attic_platform::work_area::work_area() {
        Some(size) => Some(egui::vec2(
            size.width as f32 / scale,
            size.height as f32 / scale,
        )),
        None => {
            let size = monitor.size().to_logical::<f32>(monitor.scale_factor());
            Some(egui::vec2(
                size.width.max(1.0),
                (size.height - PANEL_RESERVE_PT).max(1.0),
            ))
        }
    };
    let frame = attic_platform::work_area::window_frame();
    (
        area,
        egui::vec2(
            frame.horizontal as f32 / scale,
            frame.vertical as f32 / scale,
        ),
    )
}

fn position_on_any_monitor(position: egui::Pos2, monitors: &[egui::Rect]) -> bool {
    monitors.iter().any(|monitor| monitor.contains(position))
}

/// Monitor data available only while the event loop is running.
#[derive(Default)]
struct Hints {
    work_area: Option<egui::Vec2>,
    frame: egui::Vec2,
    monitors: Vec<egui::Rect>,
}

/// Publishes monitor data to the app, then hands every callback to eframe unchanged.
struct Launcher<'app> {
    hints: Arc<Mutex<Hints>>,
    monitors: SharedMonitors,
    last_monitor_refresh: Instant,
    app: eframe::EframeWinitApplication<'app>,
}

impl Launcher<'_> {
    fn refresh_monitors(&mut self, event_loop: &ActiveEventLoop) {
        *self.monitors.write() = monitor_infos(event_loop);
        self.last_monitor_refresh = Instant::now();
    }
}

impl ApplicationHandler<eframe::UserEvent> for Launcher<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let mut hints = self.hints.lock().expect("hints mutex");
        hints.monitors = connected_monitors(event_loop);
        (hints.work_area, hints.frame) = primary_fit(event_loop);
        drop(hints);
        self.refresh_monitors(event_loop);
        self.app.resumed(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.app.new_events(event_loop, cause);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: eframe::UserEvent) {
        self.app.user_event(event_loop, event);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        // winit 0.30 has no monitor-change event. A scale change, a move or a resize means the
        // display setup may have changed, so re-read it, at most twice a second while dragging.
        if matches!(
            event,
            WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
        ) && self.last_monitor_refresh.elapsed() >= Duration::from_millis(500)
        {
            self.refresh_monitors(event_loop);
        }
        self.app.window_event(event_loop, window_id, event);
    }

    fn device_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        device_id: DeviceId,
        event: DeviceEvent,
    ) {
        self.app.device_event(event_loop, device_id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.app.about_to_wait(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.app.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.app.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.app.memory_warning(event_loop);
    }
}

fn main() -> eframe::Result<()> {
    let data = attic_platform::paths::data_dir().ok();
    init_logging(data.as_deref());

    if !app::open_files::start("app.attic.desktop") {
        return Ok(());
    }

    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let debug = DebugLaunch::parse(&args);

    let saved_size = data
        .as_ref()
        .and_then(|dir| attic_store::Store::open(&dir.join("attic.db")).ok())
        .and_then(|store| store.window_size().ok().flatten());
    let requested = debug.size.or(saved_size).unwrap_or(WindowSize {
        width: 1280,
        height: 800,
    });

    let event_loop =
        winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    let hints = Arc::new(Mutex::new(Hints::default()));
    let monitors: SharedMonitors = Arc::new(RwLock::new(Vec::new()));
    let launch_size = Arc::new(Mutex::new(Some(requested)));

    // eframe applies this hook after it restores the saved window settings and before it creates
    // the window, so the monitor data from the first resumed event is available here.
    let hook_hints = Arc::clone(&hints);
    let hook_size = Arc::clone(&launch_size);
    let exact_debug_size = debug.size.is_some();
    let fit_on_resume = move |mut builder: egui::ViewportBuilder| {
        let hints = hook_hints.lock().expect("hints mutex");
        if !exact_debug_size
            && let Some(area) = hints.work_area
            && let Some(size) = builder.inner_size
        {
            let fitted = fit_window(
                WindowSize {
                    width: size.x.round().max(1.0) as u32,
                    height: size.y.round().max(1.0) as u32,
                },
                Some(area),
                hints.frame,
            );
            builder = builder
                .with_inner_size([fitted.size.width as f32, fitted.size.height as f32])
                .with_min_inner_size(fitted.min);
            *hook_size.lock().expect("size mutex") = Some(fitted.size);
        }
        if let Some(position) = builder.position
            && !position_on_any_monitor(position, &hints.monitors)
        {
            log::info!("saved window position {position:?} is off screen; ignoring it");
            builder.position = None;
        }
        builder
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Attic")
        // Wayland matches this against attic.desktop; eframe also uses it for storage_dir.
        .with_app_id("attic")
        .with_inner_size([requested.width as f32, requested.height as f32])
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
        persistence_path: data.as_ref().map(|dir| dir.join("window.ron")),
        window_builder: Some(Box::new(fit_on_resume)),
        ..Default::default()
    };
    let app_size = Arc::clone(&launch_size);
    let app_monitors = Arc::clone(&monitors);
    let app = eframe::create_native(
        "Attic",
        options,
        Box::new(move |cc| {
            let size = app_size.lock().expect("size mutex").unwrap_or(requested);
            Ok(Box::new(app::AtticApp::new(
                cc,
                debug.clone(),
                Some(size),
                Arc::clone(&app_monitors),
            )?))
        }),
        &event_loop,
    );
    let mut launcher = Launcher {
        hints,
        monitors,
        last_monitor_refresh: Instant::now(),
        app,
    };
    event_loop.run_app(&mut launcher)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_default_size_without_a_monitor() {
        let fitted = fit_window(
            WindowSize {
                width: 1280,
                height: 800,
            },
            None,
            egui::Vec2::ZERO,
        );
        assert_eq!(
            fitted,
            InitialWindow {
                size: WindowSize {
                    width: 1280,
                    height: 800
                },
                min: egui::vec2(960.0, 640.0),
            }
        );
    }

    #[test]
    fn reserves_the_taskbar_and_the_window_frame() {
        // A 1280x720 screen leaves 672 pt above Windows 11's 48 pt taskbar. The frame is 12 pt of
        // side borders and a 31 pt title bar, which eframe's inner size does not include.
        let fitted = fit_window(
            WindowSize {
                width: 1280,
                height: 800,
            },
            Some(egui::vec2(1280.0, 672.0)),
            egui::vec2(12.0, 31.0),
        );
        assert_eq!(
            fitted.size,
            WindowSize {
                width: 1268,
                height: 641
            }
        );
        assert_eq!(fitted.min, egui::vec2(960.0, 640.0));
    }

    #[test]
    fn fits_a_150_percent_laptop_work_area() {
        let fitted = fit_window(
            WindowSize {
                width: 1280,
                height: 800,
            },
            Some(egui::vec2(1280.0, 688.0)),
            egui::Vec2::ZERO,
        );
        assert_eq!(
            fitted.size,
            WindowSize {
                width: 1280,
                height: 688
            }
        );
        assert_eq!(fitted.min, egui::vec2(960.0, 640.0));
    }

    #[test]
    fn lowers_the_minimum_on_a_125_percent_laptop() {
        let fitted = fit_window(
            WindowSize {
                width: 1280,
                height: 800,
            },
            Some(egui::vec2(1093.0, 614.0)),
            egui::Vec2::ZERO,
        );
        assert_eq!(
            fitted.size,
            WindowSize {
                width: 1093,
                height: 614
            }
        );
        assert_eq!(fitted.min, egui::vec2(960.0, 614.0));
    }

    #[test]
    fn keeps_a_size_that_already_fits() {
        let fitted = fit_window(
            WindowSize {
                width: 1024,
                height: 600,
            },
            Some(egui::vec2(1280.0, 688.0)),
            egui::Vec2::ZERO,
        );
        assert_eq!(
            fitted.size,
            WindowSize {
                width: 1024,
                height: 600
            }
        );
        assert_eq!(fitted.min, egui::vec2(960.0, 600.0));
    }

    #[test]
    fn monitor_rects_convert_physical_pixels_at_the_viewport_scale() {
        let monitor = MonitorInfo {
            x: -3840,
            y: 0,
            width: 3840,
            height: 2160,
            scale_factor: 2.0,
        };
        assert_eq!(
            monitor.rect(2.0),
            egui::Rect::from_min_size(egui::pos2(-1920.0, 0.0), egui::vec2(1920.0, 1080.0))
        );
        assert_eq!(monitor.rect(0.0), monitor.rect(2.0));
    }

    #[test]
    fn ignores_a_saved_position_off_every_connected_monitor() {
        let monitors = [
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0)),
            egui::Rect::from_min_size(egui::pos2(1920.0, 0.0), egui::vec2(1280.0, 800.0)),
        ];
        assert!(position_on_any_monitor(
            egui::pos2(2100.0, 100.0),
            &monitors
        ));
        assert!(!position_on_any_monitor(
            egui::pos2(3400.0, 100.0),
            &monitors
        ));
        assert!(!position_on_any_monitor(egui::pos2(0.0, 0.0), &[]));
    }
}
