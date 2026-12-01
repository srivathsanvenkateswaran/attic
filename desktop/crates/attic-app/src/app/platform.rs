//! Native platform glue: menu bar, tray icon, system media keys and the window's traffic lights.
//!
//! All three handles are created on the main thread in `AtticApp::new`. The two global event
//! handlers are installed once and wake egui, so events are forwarded on the main thread from
//! `logic`, never from the handler itself.

use std::sync::Arc;
use std::sync::Once;

use attic_core::strings;
use attic_platform::menus::{MenuAction, RepeatMode as MenuRepeatMode};
use attic_platform::tray::{TrayAction, TrayState, TrayTrack};
use crossbeam_channel::Receiver;
use muda::MenuEvent;
use parking_lot::Mutex;
use tray_icon::TrayIconEvent;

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

/// KSNI reports an empty rect for clicks it cannot locate. Keep that out of `TRAY_RECT` so the
/// mini player falls back to the desktop's panel edge instead of anchoring at (0, 0).
fn remember_tray_rect(x: f64, y: f64, width: f64, height: f64) {
    *TRAY_RECT.lock() = (width > 0.0 && height > 0.0).then_some([x, y, width, height]);
}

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
            remember_tray_rect(
                rect.position.x,
                rect.position.y,
                rect.size.width as f64,
                rect.size.height as f64,
            );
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

/// The commands that bring the main window back. `Focus` alone leaves a hidden or minimised
/// window away on Windows and X11; macOS ignores the first two harmlessly.
pub fn show_window_commands() -> [egui::ViewportCommand; 3] {
    [
        egui::ViewportCommand::Visible(true),
        egui::ViewportCommand::Minimized(false),
        egui::ViewportCommand::Focus,
    ]
}

/// Raise, un-hide and un-minimise the main window, in that order.
pub fn show_main_window(ctx: &egui::Context) {
    for command in show_window_commands() {
        ctx.send_viewport_cmd(command);
    }
}

/// The system a decision is made for. Passed into the pure rules so they run in the macOS tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Macos,
    Windows,
    Linux,
}

impl System {
    pub(crate) fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// What one window close request does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseResult {
    Hide,
    Quit,
}

/// Closing a window hides it on Windows and Linux only when a tray can bring it back. A Quit
/// already underway never gets cancelled, and macOS keeps its own close behaviour.
pub(crate) fn close_result(system: System, quitting: bool, tray_present: bool) -> CloseResult {
    match system {
        System::Macos => CloseResult::Quit,
        System::Windows | System::Linux => {
            if quitting || !tray_present {
                CloseResult::Quit
            } else {
                CloseResult::Hide
            }
        }
    }
}

/// Handles the OS close request in the same egui pass that reported it. Sending `CancelClose`
/// there is what stops eframe from ending the app; hiding alone would leave an invisible app.
pub(crate) fn handle_close_request(app: &mut AtticApp, ctx: &egui::Context) {
    if !ctx.input(|input| input.viewport().close_requested()) {
        return;
    }
    if close_result(System::current(), app.quitting, app.tray.is_some()) == CloseResult::Hide {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        app.window_hidden = true;
        set_tray_hidden_hint(app, true);
    }
}

/// Brings the window back from the tray, a relaunch, a file open or a media key, and clears the
/// hidden-state hint from the tray tooltip.
pub(crate) fn reveal_window(app: &mut AtticApp) {
    show_main_window(&app.ctx);
    app.window_hidden = false;
    set_tray_hidden_hint(app, false);
}

/// A hidden window has no snackbar, so the tray tooltip carries the hint while it is hidden.
fn set_tray_hidden_hint(app: &mut AtticApp, hidden: bool) {
    if let Some(tray) = &app.tray {
        let tooltip = if hidden {
            strings::DESKTOP_MINI_HIDDEN_HINT
        } else {
            strings::DESKTOP_MINI_STATUS_CD
        };
        tray.set_tooltip(Some(tooltip));
    }
}

/// Maps a native menu command to the action the dispatcher understands.
pub fn menu_action(action: MenuAction, current_key: Option<&str>) -> Option<AppAction> {
    Some(match action {
        MenuAction::About => AppAction::OpenDialog(Dialog::About),
        MenuAction::Settings => AppAction::SelectTab(crate::route::Tab::Settings),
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
    fn an_empty_tray_rect_is_not_an_anchor() {
        remember_tray_rect(0.0, 0.0, 0.0, 0.0);
        assert_eq!(tray_rect(1.0), None);

        remember_tray_rect(20.0, 30.0, 24.0, 24.0);
        assert_eq!(
            tray_rect(2.0),
            Some(egui::Rect::from_min_size(
                egui::pos2(10.0, 15.0),
                egui::vec2(12.0, 12.0)
            ))
        );

        remember_tray_rect(0.0, 0.0, 0.0, 0.0);
        assert_eq!(tray_rect(1.0), None);
    }

    #[test]
    fn showing_the_window_unhides_unminimises_then_focuses() {
        assert_eq!(
            show_window_commands(),
            [
                egui::ViewportCommand::Visible(true),
                egui::ViewportCommand::Minimized(false),
                egui::ViewportCommand::Focus,
            ]
        );
    }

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
    fn closing_hides_only_where_a_tray_can_restore_the_window() {
        assert_eq!(close_result(System::Macos, false, true), CloseResult::Quit);
        assert_eq!(
            close_result(System::Windows, false, true),
            CloseResult::Hide
        );
        assert_eq!(close_result(System::Linux, false, true), CloseResult::Hide);
        assert_eq!(
            close_result(System::Windows, false, false),
            CloseResult::Quit
        );
        assert_eq!(close_result(System::Linux, false, false), CloseResult::Quit);
        assert_eq!(close_result(System::Windows, true, true), CloseResult::Quit);
        assert_eq!(close_result(System::Linux, true, true), CloseResult::Quit);
        assert_eq!(close_result(System::Macos, false, false), CloseResult::Quit);
    }

    #[test]
    fn tray_commands_map_to_actions() {
        assert_eq!(
            tray_action(TrayAction::Show, None),
            Some(AppAction::ShowWindow)
        );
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
