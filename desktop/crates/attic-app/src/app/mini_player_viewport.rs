//! The menu-bar mini player's own viewport.
//!
//! The status item is native; the pop-over is not. It is a borderless, transparent, always-on-top
//! egui viewport placed from the tray icon's rect. The tray toggles `router.mini_popover`; this
//! module draws the viewport while that flag is set and clears it on Esc or focus loss.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Key, ViewportBuilder, ViewportId, vec2};

use crate::model::shell::build_mini_player;
use crate::route::{Overlay, Route};
use crate::screens::mini_player::{MiniPlayerIntent, show as show_mini_player};

use super::AtticApp;
use super::actions::AppAction;
use super::platform;

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 273.0;
const EMPTY_HEIGHT: f32 = 208.0;
static HAD_FOCUS: AtomicBool = AtomicBool::new(false);

/// Draws the pop-over, if the tray opened it. Called from the main window's UI pass.
pub fn show(app: &mut AtticApp) {
    if !app.router.mini_popover {
        HAD_FOCUS.store(false, Ordering::Relaxed);
        return;
    }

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
    let monitor = ctx.input(|input| input.viewport().monitor_size.unwrap_or(vec2(1280.0, 800.0)));
    let at = placement(platform::tray_rect(pixels_per_point), monitor, height);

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
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false),
        move |ui, _class| {
            let close_requested = ui.input(|input| {
                input.viewport().close_requested() || input.key_pressed(Key::Escape)
            });
            let focused = ui.input(|input| input.viewport().focused.unwrap_or(true));
            let lost_focus = HAD_FOCUS.swap(focused, Ordering::Relaxed) && !focused;
            if close_requested || lost_focus {
                *open = false;
                return;
            }
            if !focused {
                return;
            }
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

/// The pop-over sits under the status item on macOS, above the tray on Windows, and near the top
/// end corner of the work area on Linux, where the tray's position is not reported.
fn placement(anchor: Option<egui::Rect>, monitor: egui::Vec2, height: f32) -> egui::Pos2 {
    let x = match anchor {
        Some(rect) => rect.center().x - WIDTH * 0.5,
        None => monitor.x - WIDTH - 8.0,
    };
    let y = match anchor {
        Some(rect) if cfg!(target_os = "windows") => rect.min.y - height - 8.0,
        Some(rect) => rect.max.y + 4.0,
        None => 8.0,
    };
    egui::pos2(
        x.clamp(0.0, (monitor.x - WIDTH).max(0.0)),
        y.clamp(0.0, (monitor.y - height).max(0.0)),
    )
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
