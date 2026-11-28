//! The menu-bar mini player's own viewport.
//!
//! The status item is native; the pop-over is not. It is a borderless, always-on-top egui viewport
//! placed from the tray icon's rect, within the work area of the monitor holding that icon. The
//! tray toggles `router.mini_popover`; this module draws the viewport while that flag is set and
//! clears it on Esc, a second tray click, or focus loss after it has had focus once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use egui::Color32;
use egui::{Key, Rect, ViewportBuilder, ViewportId, pos2, vec2};
use parking_lot::Mutex;

use crate::model::shell::build_mini_player;
use crate::route::{Overlay, Route};
use crate::screens::mini_player::{MiniPlayerIntent, show as show_mini_player};

use super::AtticApp;
use super::actions::AppAction;
use super::platform;

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 273.0;
const EMPTY_HEIGHT: f32 = 208.0;
const GAP: f32 = 8.0;
/// Used until a tray rect shows where the panel is.
const DEFAULT_PANEL: f32 = 48.0;
/// A click from the tray after its focus-loss close is the mouse-up of the same click.
const REOPEN_GRACE: Duration = Duration::from_millis(250);
static HAD_FOCUS: AtomicBool = AtomicBool::new(false);
static LAST_FOCUS_LOSS: Mutex<Option<Instant>> = Mutex::new(None);

/// Which edge of a monitor the panel sits on. The tray's rect tells us; when there is no rect
/// (Wayland, some X11 panels), the desktop decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Draws the pop-over, if the tray opened it. Called from the main window's UI pass.
pub fn show(app: &mut AtticApp) {
    if !app.router.mini_popover {
        HAD_FOCUS.store(false, Ordering::Relaxed);
        return;
    }
    if LAST_FOCUS_LOSS
        .lock()
        .is_some_and(|at| at.elapsed() < REOPEN_GRACE)
    {
        log::debug!("ignoring the tray click that followed a focus-loss close");
        app.router.mini_popover = false;
        return;
    }
    *LAST_FOCUS_LOSS.lock() = None;

    let player = app.services.player.state();
    let library = app.services.library.library();
    let user_data = app.services.user_data.snapshot();
    let feed = app.services.home.snapshot();
    let model = build_mini_player(&player, &library, &user_data, &feed);
    let height = if model.albums.is_empty() {
        EMPTY_HEIGHT
    } else {
        HEIGHT
    };
    let ctx = app.ctx.clone();
    let pixels_per_point = ctx.input(|input| {
        input
            .viewport()
            .native_pixels_per_point
            .unwrap_or_else(|| ctx.zoom_factor())
    });
    let fallback = ctx.input(|input| {
        Rect::from_min_size(
            pos2(0.0, 0.0),
            input.viewport().monitor_size.unwrap_or(vec2(1280.0, 800.0)),
        )
    });
    let anchor = platform::tray_rect(pixels_per_point);
    let monitors = monitors(pixels_per_point);
    let at = placement(
        anchor,
        &monitors,
        fallback,
        vec2(WIDTH, height),
        fallback_edge(),
    );

    let covers = &app.covers;
    let open = &mut app.router.mini_popover;
    let actions = &mut app.actions;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("attic.mini.player"),
        ViewportBuilder::default()
            .with_title("Attic mini player")
            .with_inner_size(vec2(WIDTH, height))
            .with_position(at)
            .with_decorations(false)
            .with_resizable(false)
            // eframe only requests transparency; the Windows wgpu renderer often gives an opaque
            // surface, so paint square corners there instead of relying on it.
            .with_transparent(!cfg!(target_os = "windows"))
            .with_always_on_top()
            .with_taskbar(false),
        move |ui, _class| {
            let close_requested = ui.input(|input| {
                input.viewport().close_requested() || input.key_pressed(Key::Escape)
            });
            let focused = ui.input(|input| input.viewport().focused.unwrap_or(false));
            let lost_focus = HAD_FOCUS.swap(focused, Ordering::Relaxed) && !focused;
            if close_requested || lost_focus {
                *open = false;
                if lost_focus {
                    *LAST_FOCUS_LOSS.lock() = Some(Instant::now());
                }
                return;
            }

            // A pop-over opened from a tray click gets no focus on Wayland and often none on
            // Windows. Draw it all the same: an empty window is worse than one that cannot take
            // keyboard input.
            #[cfg(target_os = "windows")]
            square_corners(
                ui,
                ui.max_rect(),
                model.cover.as_ref().and_then(|key| covers.seed(key)),
            );
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    for intent in show_mini_player(ui, &model, covers) {
                        apply(intent, model.current_key.as_deref(), actions, open);
                    }
                });
        },
    );
}

/// On Windows and KDE the panel is at the bottom, so an unknown tray goes near the bottom end.
/// GNOME's shell has no Status Notifier Item host by default and reports no icon rect; placing the
/// pop-over at the top end keeps it clear of the shell's own top bar and any dash at the bottom.
fn fallback_edge() -> PanelEdge {
    let bottom_panel = cfg!(target_os = "windows")
        || (cfg!(target_os = "linux")
            && std::env::var("XDG_CURRENT_DESKTOP")
                .is_ok_and(|desktop| desktop.to_ascii_lowercase().contains("kde")));
    if bottom_panel {
        PanelEdge::Bottom
    } else {
        PanelEdge::Top
    }
}

/// winit knows every monitor's position and size; eframe's viewport info only carries the size of
/// the monitor the window is on. Query once when the tray opens a pop-over. Positions from winit
/// are physical pixels, so divide by the same factor the tray rect uses.
fn monitors(pixels_per_point: f32) -> Vec<Rect> {
    static CACHE: Mutex<Option<(Instant, Vec<[f32; 4]>)>> = Mutex::new(None);
    let mut cache = CACHE.lock();
    let refresh = cache
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(5));
    if refresh {
        let found = query_monitors();
        *cache = Some((Instant::now(), found));
    }
    cache
        .as_ref()
        .into_iter()
        .flat_map(|(_, monitors)| monitors.iter())
        .map(|[x, y, width, height]| {
            Rect::from_min_size(
                pos2(x / pixels_per_point, y / pixels_per_point),
                vec2(width / pixels_per_point, height / pixels_per_point),
            )
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn query_monitors() -> Vec<[f32; 4]> {
    // The menu-bar item lives on the primary monitor, and macOS must not open a second event loop.
    Vec::new()
}

#[cfg(not(target_os = "macos"))]
fn query_monitors() -> Vec<[f32; 4]> {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::WindowId;

    struct Probe(std::sync::mpsc::Sender<Vec<[f32; 4]>>);

    impl ApplicationHandler for Probe {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let monitors = event_loop
                .available_monitors()
                .map(|monitor| {
                    let position = monitor.position();
                    let size = monitor.size();
                    [
                        position.x as f32,
                        position.y as f32,
                        size.width as f32,
                        size.height as f32,
                    ]
                })
                .collect();
            let _ = self.0.send(monitors);
            event_loop.exit();
        }

        fn window_event(
            &mut self,
            _event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            _event: WindowEvent,
        ) {
        }
    }

    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::spawn(move || {
        if let Ok(event_loop) = EventLoop::new() {
            let mut probe = Probe(tx);
            let _ = event_loop.run_app(&mut probe);
        }
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default()
}

/// The work area is the monitor minus the panel. With a tray rect the panel's edge and thickness
/// come from where the icon sits; without one the desktop's default edge and thickness are used.
fn work_area(
    anchor: Option<Rect>,
    monitors: &[Rect],
    fallback: Rect,
    fallback_edge: PanelEdge,
) -> Rect {
    let monitor = anchor
        .and_then(|rect| monitor_containing(rect, monitors))
        .or_else(|| monitors.first().copied())
        .unwrap_or(fallback);
    let Some(anchor) = anchor else {
        return shrink(monitor, fallback_edge, DEFAULT_PANEL);
    };

    let centre = anchor.center();
    let edges = [
        (PanelEdge::Top, centre.y - monitor.min.y),
        (PanelEdge::Bottom, monitor.max.y - centre.y),
        (PanelEdge::Left, centre.x - monitor.min.x),
        (PanelEdge::Right, monitor.max.x - centre.x),
    ];
    let Some((edge, distance)) = edges.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)) else {
        return monitor;
    };
    // A status item well inside the screen is not on a panel edge; leave the monitor alone.
    if distance > 96.0 {
        return monitor;
    }
    let thickness = match edge {
        PanelEdge::Top => anchor.max.y - monitor.min.y,
        PanelEdge::Bottom => monitor.max.y - anchor.min.y,
        PanelEdge::Left => anchor.max.x - monitor.min.x,
        PanelEdge::Right => monitor.max.x - anchor.min.x,
    }
    .clamp(24.0, 96.0);
    shrink(monitor, edge, thickness)
}

fn monitor_containing(anchor: Rect, monitors: &[Rect]) -> Option<Rect> {
    let centre = anchor.center();
    monitors
        .iter()
        .copied()
        .find(|monitor| monitor.contains(centre))
        .or_else(|| {
            monitors.iter().copied().min_by_key(|monitor| {
                let delta = centre - monitor.center();
                (delta.x.abs() + delta.y.abs()) as i64
            })
        })
}

fn shrink(rect: Rect, edge: PanelEdge, thickness: f32) -> Rect {
    let min = match edge {
        PanelEdge::Top => pos2(rect.min.x, rect.min.y + thickness),
        PanelEdge::Left => pos2(rect.min.x + thickness, rect.min.y),
        _ => rect.min,
    };
    let max = match edge {
        PanelEdge::Bottom => pos2(rect.max.x, rect.max.y - thickness),
        PanelEdge::Right => pos2(rect.max.x - thickness, rect.max.y),
        _ => rect.max,
    };
    Rect::from_min_max(min, max)
}

/// Pure placement: the pop-over goes next to the tray icon, or near the chosen corner when the
/// desktop reports no icon rect, then stays inside that monitor's work area.
fn placement(
    anchor: Option<Rect>,
    monitors: &[Rect],
    fallback: Rect,
    size: egui::Vec2,
    fallback_edge: PanelEdge,
) -> egui::Pos2 {
    let work = work_area(anchor, monitors, fallback, fallback_edge);
    let edge = match anchor {
        Some(rect) => {
            let centre = rect.center();
            let edges = [
                (PanelEdge::Top, centre.y - work.min.y),
                (PanelEdge::Bottom, work.max.y - centre.y),
                (PanelEdge::Left, centre.x - work.min.x),
                (PanelEdge::Right, work.max.x - centre.x),
            ];
            edges
                .into_iter()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(PanelEdge::Bottom, |(edge, _)| edge)
        }
        None => fallback_edge,
    };
    let at = match (anchor, edge) {
        (Some(rect), PanelEdge::Top) => pos2(rect.center().x - size.x * 0.5, rect.max.y + GAP),
        (Some(rect), PanelEdge::Bottom) => {
            pos2(rect.center().x - size.x * 0.5, rect.min.y - size.y - GAP)
        }
        (Some(rect), PanelEdge::Left) => pos2(rect.max.x + GAP, rect.center().y - size.y * 0.5),
        (Some(rect), PanelEdge::Right) => {
            pos2(rect.min.x - size.x - GAP, rect.center().y - size.y * 0.5)
        }
        (None, PanelEdge::Top) => pos2(work.max.x - size.x - GAP, work.min.y + GAP),
        (None, PanelEdge::Bottom) => pos2(work.max.x - size.x - GAP, work.max.y - size.y - GAP),
        (None, PanelEdge::Left) => pos2(work.min.x + GAP, work.max.y - size.y - GAP),
        (None, PanelEdge::Right) => pos2(work.max.x - size.x - GAP, work.max.y - size.y - GAP),
    };
    pos2(
        at.x.clamp(work.min.x, (work.max.x - size.x).max(work.min.x)),
        at.y.clamp(work.min.y, (work.max.y - size.y).max(work.min.y)),
    )
}

#[cfg(target_os = "windows")]
fn square_corners(ui: &mut egui::Ui, rect: Rect, seed: Option<Color32>) {
    let app = attic_kit::scheme(ui);
    let surface = match seed {
        Some(seed) => {
            attic_kit::Scheme::from_seed(seed, attic_kit::scheme_is_dark(&app))
                .surface_container_high
        }
        None => app.surface_container_high,
    };
    let radius = attic_kit::shapes::EXTRA_LARGE;
    let corners = [
        Rect::from_min_size(rect.min, vec2(radius, radius)),
        Rect::from_min_size(pos2(rect.max.x - radius, rect.min.y), vec2(radius, radius)),
        Rect::from_min_size(pos2(rect.min.x, rect.max.y - radius), vec2(radius, radius)),
        Rect::from_min_size(
            pos2(rect.max.x - radius, rect.max.y - radius),
            vec2(radius, radius),
        ),
    ];
    for corner in corners {
        ui.painter().rect_filled(corner, 0, surface);
    }
}

fn apply(
    intent: MiniPlayerIntent,
    current_key: Option<&str>,
    actions: &mut Vec<AppAction>,
    open: &mut bool,
) {
    match intent {
        MiniPlayerIntent::PlayPause => actions.push(AppAction::TogglePlayPause),
        MiniPlayerIntent::Next => actions.push(AppAction::Next),
        MiniPlayerIntent::Previous => actions.push(AppAction::Previous),
        MiniPlayerIntent::Like(_) => {
            if let Some(key) = current_key {
                actions.push(AppAction::ToggleLike {
                    key: key.to_owned(),
                });
            }
        }
        MiniPlayerIntent::NowPlaying => {
            actions.push(AppAction::OpenOverlay(Overlay::NowPlaying));
            raise(actions, open);
        }
        MiniPlayerIntent::OpenAlbum(key) => {
            actions.push(AppAction::Navigate(Route::Album(key)));
            raise(actions, open);
        }
        MiniPlayerIntent::OpenAttic => raise(actions, open),
    }
}

/// ShowWindow is dispatched from the main window, so its Focus command raises the main viewport.
fn raise(actions: &mut Vec<AppAction>, open: &mut bool) {
    actions.push(AppAction::ShowWindow);
    *open = false;
}

#[cfg(test)]
mod tests {
    use super::{GAP, HEIGHT, PanelEdge, WIDTH, placement, shrink, work_area};
    use egui::{Rect, pos2, vec2};

    fn monitor(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(width, height))
    }

    #[test]
    fn a_monitor_to_the_left_is_used_with_its_own_origin() {
        let monitors = [
            monitor(0.0, 0.0, 1280.0, 800.0),
            monitor(-1920.0, 0.0, 1920.0, 1080.0),
        ];
        let anchor = Some(monitor(-1800.0, 1030.0, 32.0, 32.0));
        let at = placement(
            anchor,
            &monitors,
            monitor(0.0, 0.0, 1280.0, 800.0),
            vec2(WIDTH, HEIGHT),
            PanelEdge::Bottom,
        );
        assert_eq!(at.x, -1920.0);
        assert!(at.y >= 0.0 && at.y + HEIGHT <= 1030.0);
        assert!(monitors[1].contains(at));
    }

    #[test]
    fn a_taskbar_on_top_puts_the_popover_below_the_icon() {
        let monitors = [monitor(0.0, 0.0, 1280.0, 800.0)];
        let anchor = Some(monitor(100.0, 0.0, 32.0, 32.0));
        let at = placement(
            anchor,
            &monitors,
            monitors[0],
            vec2(WIDTH, HEIGHT),
            PanelEdge::Top,
        );
        assert_eq!(at.x, 0.0);
        assert_eq!(at.y, 32.0 + GAP);
        assert!(at.y >= 32.0);
    }

    #[test]
    fn a_taskbar_on_the_left_puts_the_popover_beside_the_icon() {
        let monitors = [monitor(0.0, 0.0, 1280.0, 800.0)];
        let anchor = Some(monitor(0.0, 400.0, 32.0, 32.0));
        let at = placement(
            anchor,
            &monitors,
            monitors[0],
            vec2(WIDTH, HEIGHT),
            PanelEdge::Bottom,
        );
        assert_eq!(at.x, 32.0 + GAP);
        assert_eq!(at.y, 400.0 + 16.0 - HEIGHT * 0.5);
    }

    #[test]
    fn scale_factors_are_applied_before_clamping() {
        // 2560 x 1440 physical at 2x, with a 64 px tray icon at the bottom right.
        let monitors = [monitor(0.0, 0.0, 1280.0, 720.0)];
        let anchor = Some(monitor(1248.0, 688.0, 16.0, 16.0));
        let at = placement(
            anchor,
            &monitors,
            monitors[0],
            vec2(WIDTH, HEIGHT),
            PanelEdge::Bottom,
        );
        assert_eq!(at.x, 1280.0 - WIDTH);
        assert_eq!(at.y, 688.0 - HEIGHT - GAP);
    }

    #[test]
    fn no_tray_rect_uses_the_bottom_or_top_end_of_the_work_area() {
        let monitors = [monitor(0.0, 0.0, 1280.0, 800.0)];
        let bottom = placement(
            None,
            &monitors,
            monitors[0],
            vec2(WIDTH, HEIGHT),
            PanelEdge::Bottom,
        );
        let top = placement(
            None,
            &monitors,
            monitors[0],
            vec2(WIDTH, HEIGHT),
            PanelEdge::Top,
        );
        assert_eq!(
            bottom,
            pos2(1280.0 - WIDTH - GAP, 800.0 - 48.0 - HEIGHT - GAP)
        );
        assert_eq!(top, pos2(1280.0 - WIDTH - GAP, 48.0 + GAP));
    }

    #[test]
    fn the_work_area_excludes_the_panel_found_from_the_tray() {
        let monitors = [monitor(0.0, 0.0, 1280.0, 800.0)];
        let area = work_area(
            Some(monitor(100.0, 752.0, 32.0, 32.0)),
            &monitors,
            monitors[0],
            PanelEdge::Top,
        );
        assert_eq!(area, monitor(0.0, 0.0, 1280.0, 752.0));
        assert_eq!(
            shrink(monitors[0], PanelEdge::Left, 40.0),
            monitor(40.0, 0.0, 1240.0, 800.0)
        );
    }
}
