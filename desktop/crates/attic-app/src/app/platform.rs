//! Native platform glue: menu bar, tray icon, system media keys and the window's traffic lights.
//!
//! All three handles are created on the main thread in `AtticApp::new`. The two global event
//! handlers are installed once and wake egui, so events are forwarded on the main thread from
//! `logic`, never from the handler itself.

use std::sync::Arc;
use std::sync::Once;

#[cfg(target_os = "windows")]
use attic_platform::media_controls::window_hwnd;
use attic_platform::menus::{MenuAction, RepeatMode as MenuRepeatMode};
use attic_platform::tray::{TrayAction, TrayState, TrayTrack};
use crossbeam_channel::Receiver;
use muda::MenuEvent;
use parking_lot::Mutex;
use tray_icon::TrayIconEvent;

#[cfg(not(target_os = "macos"))]
use crate::route::PopupMenu;
use crate::route::{Dialog, Route};
use crate::services::player::RepeatMode;

use super::AtticApp;
use super::actions::AppAction;

static CONTEXTS: Mutex<Vec<egui::Context>> = Mutex::new(Vec::new());
static MENU_EVENTS: Mutex<Vec<MenuEvent>> = Mutex::new(Vec::new());
static TRAY_EVENTS: Mutex<Vec<TrayIconEvent>> = Mutex::new(Vec::new());
/// The physical rect of the last status-item click, used to place the mini player underneath it.
static TRAY_RECT: Mutex<Option<[f64; 4]>> = Mutex::new(None);
static INSTALLED: Once = Once::new();

/// The status item's rect converted to logical points. `None` until it has been clicked once.
pub fn tray_rect(pixels_per_point: f32) -> Option<egui::Rect> {
    let [x, y, width, height] = (*TRAY_RECT.lock())?;
    let point = |value: f64| value as f32 / pixels_per_point.max(0.01);
    Some(egui::Rect::from_min_size(
        egui::pos2(point(x), point(y)),
        egui::vec2(point(width), point(height)),
    ))
}

fn wake_all() {
    for ctx in CONTEXTS.lock().iter() {
        ctx.request_repaint();
    }
}

/// Opens the application menu from the rail's mark on Windows and Linux.
///
/// The screen task calls this from the mark's click handler with eframe's `Frame` and the mark's
/// position in logical points relative to the window. Windows shows the native menu at that point
/// through `AppMenu::show_as_popup`; Linux has no muda popup on X11 or Wayland and opens the in-app
/// rail menu instead. On macOS the menu is in the menu bar, so this does nothing.
pub fn show_app_menu(app: &mut AtticApp, frame: &eframe::Frame, position: egui::Vec2) {
    #[cfg(target_os = "macos")]
    let _ = app;
    #[cfg(target_os = "windows")]
    if let (Some(menu), Some(hwnd)) = (&app.menu, window_hwnd(frame)) {
        menu.show_as_popup(
            hwnd,
            muda::dpi::Position::new(position.x as f64, position.y as f64),
        );
        return;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (frame, position);
    #[cfg(not(target_os = "macos"))]
    app.actions.push(AppAction::OpenMenu(PopupMenu::Rail));
}

/// Installs the one global menu and tray handler, and registers this app's context for wake-ups.
pub fn install_handlers(ctx: &egui::Context) {
    CONTEXTS.lock().push(ctx.clone());
    INSTALLED.call_once(|| {
        MenuEvent::set_event_handler(Some(Arc::new(|event| {
            MENU_EVENTS.lock().push(event);
            wake_all();
        })));
        TrayIconEvent::set_event_handler(Some(|event| {
            TRAY_EVENTS.lock().push(event);
            wake_all();
        }));
    });
}

/// Forwards queued native events to the menu and tray, then turns their actions into app actions.
/// Returns the menu actions received, so the keyboard handler can skip duplicate accelerators.
pub fn pump_events(app: &mut AtticApp) {
    let events: Vec<MenuEvent> = MENU_EVENTS.lock().drain(..).collect();
    for event in events {
        let mut claimed = false;
        if let Some(menu) = &app.menu
            && menu.handle_event(&event)
        {
            claimed = true;
        }
        if let Some(tray) = &app.tray
            && tray.handle_event(&event)
        {
            claimed = true;
        }
        if !claimed {
            log::debug!("an unrelated menu item was clicked");
        }
    }

    let events: Vec<TrayIconEvent> = TRAY_EVENTS.lock().drain(..).collect();
    for event in events {
        if let TrayIconEvent::Click { rect, .. } = &event {
            *TRAY_RECT.lock() = Some([
                rect.position.x,
                rect.position.y,
                rect.size.width as f64,
                rect.size.height as f64,
            ]);
        }
        if let Some(tray) = &app.tray {
            tray.handle_icon_event(&event);
        }
    }

    let mut from_menu = Vec::new();
    if let Some(menu) = &app.menu {
        from_menu.extend(drain(menu.actions()));
    }
    let current_key = app.services.player.state().current_key;
    for action in &from_menu {
        if let Some(app_action) = menu_action(*action, current_key.as_deref()) {
            app.actions.push(app_action);
        }
    }
    app.menu_seen.extend(from_menu);

    if let Some(tray) = &app.tray {
        for action in drain(tray.actions()) {
            if let Some(app_action) =
                tray_action(action, app.services.player.state().current_key.as_deref())
            {
                app.actions.push(app_action);
            }
        }
    }
}

fn drain<T>(rx: &Receiver<T>) -> Vec<T> {
    let mut out = Vec::new();
    while let Ok(item) = rx.try_recv() {
        out.push(item);
    }
    out
}

/// Maps a native menu command to the action the dispatcher understands.
pub fn menu_action(action: MenuAction, current_key: Option<&str>) -> Option<AppAction> {
    Some(match action {
        MenuAction::About => AppAction::OpenDialog(Dialog::About),
        MenuAction::Settings => AppAction::Navigate(Route::Settings),
        MenuAction::Hide => AppAction::HideApp,
        MenuAction::HideOthers => AppAction::HideOthers,
        MenuAction::ShowAll => AppAction::ShowAll,
        MenuAction::Services => AppAction::OpenServices,
        MenuAction::Quit => AppAction::Quit,
        MenuAction::AddMusicFolder => AppAction::AddMusicFolder,
        MenuAction::RescanLibrary => AppAction::RescanLibrary,
        MenuAction::NewPlaylist => AppAction::OpenDialog(Dialog::NewPlaylist),
        MenuAction::BackUp => AppAction::BackUp,
        MenuAction::Restore => AppAction::Restore,
        MenuAction::CloseWindow => AppAction::CloseWindow,
        MenuAction::Undo
        | MenuAction::Redo
        | MenuAction::Cut
        | MenuAction::Copy
        | MenuAction::Paste
        | MenuAction::SelectAll => return None,
        MenuAction::Find => AppAction::SearchFocus,
        MenuAction::PlayPause => AppAction::TogglePlayPause,
        MenuAction::Next => AppAction::Next,
        MenuAction::Previous => AppAction::Previous,
        MenuAction::SeekForward => AppAction::SeekBy { delta_ms: 10_000 },
        MenuAction::SeekBack => AppAction::SeekBy { delta_ms: -10_000 },
        MenuAction::ToggleShuffle => AppAction::ToggleShuffle,
        MenuAction::Repeat(mode) => AppAction::SetRepeat { mode: repeat(mode) },
        MenuAction::StepRepeat => AppAction::CycleRepeat,
        MenuAction::ToggleLike => AppAction::ToggleLike {
            key: current_key?.to_owned(),
        },
        MenuAction::VolumeUp => AppAction::VolumeUp,
        MenuAction::VolumeDown => AppAction::VolumeDown,
        MenuAction::ToggleMute => AppAction::ToggleMute,
        MenuAction::Equaliser => AppAction::OpenDialog(Dialog::Equaliser),
        MenuAction::SleepTimer => AppAction::OpenDialog(Dialog::SleepTimer),
        MenuAction::Home => AppAction::SelectTab(crate::route::Tab::Home),
        MenuAction::Search => AppAction::SearchFocus,
        MenuAction::Library => AppAction::SelectTab(crate::route::Tab::Library),
        MenuAction::NowPlaying => AppAction::ToggleOverlay(crate::route::Overlay::NowPlaying),
        MenuAction::UpNext => AppAction::ToggleOverlay(crate::route::Overlay::Queue),
        MenuAction::Lyrics => AppAction::ToggleOverlay(crate::route::Overlay::Lyrics),
        MenuAction::Recap => AppAction::OpenOverlay(crate::route::Overlay::Recap),
        MenuAction::ActualSize => AppAction::ZoomReset,
        MenuAction::ZoomIn => AppAction::ZoomIn,
        MenuAction::ZoomOut => AppAction::ZoomOut,
        MenuAction::ToggleFullScreen => AppAction::ToggleFullScreen,
        MenuAction::Minimize => AppAction::MinimizeWindow,
        MenuAction::ZoomWindow => AppAction::ZoomWindow,
        MenuAction::ShowWindow => AppAction::ShowWindow,
        MenuAction::BringAllToFront => AppAction::BringAllToFront,
        MenuAction::HelpSite => AppAction::OpenUrl(super::actions::HELP_URL.to_owned()),
        MenuAction::Privacy => AppAction::OpenUrl(super::actions::PRIVACY_URL.to_owned()),
        MenuAction::Licences => AppAction::Navigate(Route::Licences),
        MenuAction::Report => AppAction::OpenUrl(super::actions::ISSUES_URL.to_owned()),
    })
}

fn repeat(mode: MenuRepeatMode) -> RepeatMode {
    match mode {
        MenuRepeatMode::Off => RepeatMode::Off,
        MenuRepeatMode::All => RepeatMode::All,
        MenuRepeatMode::One => RepeatMode::One,
    }
}

/// Maps a tray click or fallback-menu item to an app action.
pub fn tray_action(action: TrayAction, current_key: Option<&str>) -> Option<AppAction> {
    Some(match action {
        TrayAction::TogglePlayback => AppAction::TogglePlayPause,
        TrayAction::Next => AppAction::Next,
        TrayAction::Previous => AppAction::Previous,
        TrayAction::ToggleLike => AppAction::ToggleLike {
            key: current_key?.to_owned(),
        },
        TrayAction::TogglePopover => AppAction::ToggleMiniPopover,
        TrayAction::ShowPopover => AppAction::ShowPopover,
        TrayAction::OpenAlbum { key } => {
            return Some(AppAction::Navigate(Route::Album(key)));
        }
        TrayAction::Show => AppAction::ShowWindow,
    })
}

/// Pushes the player and library state into the native menu and tray every frame.
pub fn sync_state(app: &mut AtticApp, recap_available: bool) {
    let state = app.services.player.state();
    if let Some(menu) = &mut app.menu {
        menu.set_has_queue(!state.keys.is_empty());
        menu.set_playing(state.playing);
        menu.set_shuffle(state.shuffle);
        menu.set_repeat(match state.repeat {
            RepeatMode::Off => MenuRepeatMode::Off,
            RepeatMode::All => MenuRepeatMode::All,
            RepeatMode::One => MenuRepeatMode::One,
        });
        menu.set_recap_available(recap_available);
        let liked = state
            .current_key
            .as_deref()
            .is_some_and(|key| app.services.user_data.snapshot().is_liked(key));
        menu.set_liked(liked);
    }

    if let Some(tray) = &mut app.tray {
        let snapshot = app.services.user_data.snapshot();
        let library = app.services.library.library();
        let track = state.current_key.as_deref().and_then(|key| {
            let found = library.track(key)?;
            Some(TrayTrack {
                key: key.to_owned(),
                title: found.title.clone(),
                artist: found.artist.clone(),
                position_ms: state.position_ms.max(0) as u64,
                duration_ms: state.duration_ms.max(0) as u64,
                in_library: true,
            })
        });
        tray.update(&TrayState {
            track,
            playing: state.playing,
            liked: state
                .current_key
                .as_deref()
                .is_some_and(|key| snapshot.is_liked(key)),
            recent_albums: Vec::new(), // filled in by the Home and tray pop-over screens
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_commands_map_to_actions() {
        assert_eq!(
            menu_action(MenuAction::PlayPause, None),
            Some(AppAction::TogglePlayPause)
        );
        assert_eq!(
            menu_action(MenuAction::Repeat(MenuRepeatMode::One), None),
            Some(AppAction::SetRepeat {
                mode: RepeatMode::One,
            })
        );
        assert_eq!(
            menu_action(MenuAction::NewPlaylist, None),
            Some(AppAction::OpenDialog(Dialog::NewPlaylist))
        );
        assert_eq!(menu_action(MenuAction::Undo, None), None);
        assert_eq!(
            menu_action(MenuAction::ToggleLike, Some("song")),
            Some(AppAction::ToggleLike { key: "song".into() })
        );
        assert_eq!(menu_action(MenuAction::ToggleLike, None), None);
    }

    #[test]
    fn tray_commands_map_to_actions() {
        assert_eq!(
            tray_action(TrayAction::TogglePlayback, None),
            Some(AppAction::TogglePlayPause)
        );
        assert_eq!(
            tray_action(TrayAction::ToggleLike, Some("song")),
            Some(AppAction::ToggleLike { key: "song".into() })
        );
        assert_eq!(tray_action(TrayAction::ToggleLike, None), None);
        assert_eq!(
            tray_action(
                TrayAction::OpenAlbum {
                    key: "album".into()
                },
                None
            ),
            Some(AppAction::Navigate(Route::Album("album".into())))
        );
    }
}
