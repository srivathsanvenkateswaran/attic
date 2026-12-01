//! The menu-bar mini player, standing in for the home-screen widget in
//! `app/src/main/java/app/attic/player/widget/PlayerWidget.kt`.
//!
//! The status item is native: the Headroom mark as a tinted template on macOS and the coloured app
//! mark at 32 px in the Windows and Linux trays. A left click toggles the mini player,
//! which is **not** a native menu. The app draws it as a borderless, transparent, always-on-top egui
//! viewport with one 320 × 273 rounded surface; see the menu-bar mini player section of
//! `DESIGN.md` and [`TrayState`] for the model it
//! reads. This module owns the icon, the click event and the native fallback menu opened by a right
//! click (or by the only click a Linux tray delivers). The app menu's Quit row is shared with
//! [`crate::menus::AppMenu`] by using its id here.

use attic_core::strings;
use crossbeam_channel::{Receiver, Sender, unbounded};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use thiserror::Error;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, TrayIconId,
};

const ID_ICON: &str = "tray.mini";
const ID_PLAY_PAUSE: &str = "tray.play_pause";
const ID_NEXT: &str = "tray.next";
const ID_PREVIOUS: &str = "tray.previous";
const ID_SHOW_POPOVER: &str = "tray.show_popover";
const ID_OPEN: &str = "tray.open";
/// The app menu's Quit row, inserted into the fallback menu with the app menu's id so that
/// `AppMenu::handle_event`, not `Tray::handle_event`, claims the click.
const APP_QUIT_ID: &str = "menu.quit";

/// How many album shortcuts the widget draws.
pub const RECENT_ALBUMS: usize = 5;

/// Errors from creating or driving the menu-bar item.
#[derive(Debug, Error)]
pub enum TrayError {
    #[error(transparent)]
    Menu(#[from] muda::Error),
    #[error(transparent)]
    BadIcon(#[from] tray_icon::BadIcon),
    #[error(transparent)]
    Tray(#[from] tray_icon::Error),
    #[error("couldn't decode the menu-bar icon: {0}")]
    IconDecode(#[from] image::ImageError),
}

/// Result type for this module.
pub type Result<T> = std::result::Result<T, TrayError>;

/// What the menu-bar item and the app-drawn popover know about playback.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayState {
    /// The song currently loaded in the player, if any.
    pub track: Option<TrayTrack>,
    /// Whether the player is running. The popover's play button is round while paused.
    pub playing: bool,
    /// Whether the current song is liked. The heart is drawn only when the song is in the library.
    pub liked: bool,
    /// Albums to offer as shortcuts, most recent first. The app uses the first five.
    pub recent_albums: Vec<RecentAlbum>,
}

/// One song's titles, position and cover identity, for the popover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayTrack {
    /// Library key of the song, used to load its centre-cropped cover. Empty for a file opened
    /// from outside the library.
    pub key: String,
    /// Song title, drawn in `sheetHeaderTitle` on one line.
    pub title: String,
    /// Artist line, drawn in `bodyMedium` on one line.
    pub artist: String,
    /// Elapsed time, in milliseconds.
    pub position_ms: u64,
    /// Song length, in milliseconds.
    pub duration_ms: u64,
    /// Whether the song is in the library. A file from outside it has no heart.
    pub in_library: bool,
}

/// One album shortcut. `key` comes back in [`TrayAction::OpenAlbum`]; the app loads the cover from
/// it and uses `name` as the tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentAlbum {
    /// Library key of the album.
    pub key: String,
    /// Album name shown in the tooltip.
    pub name: String,
}

/// An action picked in the status item's menu, or a click on the item itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// Toggle play and pause, from the fallback menu or the popover's play button.
    TogglePlayback,
    /// Skip to the next song.
    Next,
    /// Return to the previous song.
    Previous,
    /// Like or unlike the current song, from the popover's heart.
    ToggleLike,
    /// The status item was clicked: open the popover if closed, close it if open.
    TogglePopover,
    /// "Show mini player" in the fallback menu: open the popover.
    ShowPopover,
    /// Bring the main window forward on this album's page, closing any overlay.
    OpenAlbum {
        /// Library key of the album to open.
        key: String,
    },
    /// "Open Attic": bring the main window forward as it was and close the popover.
    Show,
}

struct TrayItems {
    play_pause: MenuItem,
    next: MenuItem,
    previous: MenuItem,
    show_popover: MenuItem,
    open: MenuItem,
    quit: MenuItem,
}

/// The macOS menu-bar item, or the Windows and Linux tray icon, and its native fallback menu.
///
/// Build this on the main thread, after the winit event loop has started: with eframe, build it in
/// the app creator passed to `run_native`, which runs from the first `StartCause::Init`. Windows
/// needs a message loop on that thread. Linux uses tray-icon's KSNI backend, whose D-Bus service
/// runs on a worker thread and needs neither GTK 3 nor libappindicator; the fallback menu is drawn
/// by the app. AppKit status items and muda menus are main-thread only on macOS; don't move this
/// type to a worker.
///
/// The app installs one global [`MenuEvent`] handler and one
/// [`TrayIconEvent::set_event_handler`] handler. Both wake the event loop; the app forwards each
/// event here (and menu events to [`crate::menus::AppMenu`]) from `update` on the main thread and
/// reads actions from [`Tray::actions`]. A left click emits [`TrayAction::TogglePopover`]; a right
/// click opens the fallback menu, which the OS handles. KSNI sends a left click on activate, so the
/// mini player toggles there as it does on macOS.
pub struct Tray {
    // Kept alive: dropping the last handle removes the status item or tray icon.
    icon: TrayIcon,
    _menu: Menu,
    items: TrayItems,
    action_tx: Sender<TrayAction>,
    action_rx: Receiver<TrayAction>,
    last_state: Option<TrayState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    PlayPause(String),
    Enabled(bool),
}

/// Builds the tray, turning an error or a panic into "no tray" and a log line. A missing system
/// library on Linux or a failed AppKit call on macOS must not take the app down in eframe's
/// creation callback.
pub fn new_without_crash() -> Option<Tray> {
    no_tray_on_panic("menu-bar item", Tray::new)
}

fn no_tray_on_panic<T, E: std::fmt::Display>(
    name: &str,
    build: impl FnOnce() -> std::result::Result<T, E>,
) -> Option<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(build)) {
        Ok(Ok(tray)) => Some(tray),
        Ok(Err(error)) => {
            log::warn!("cannot build the {name}: {error}");
            None
        }
        Err(_) => {
            log::warn!("building the {name} panicked; continuing without it");
            None
        }
    }
}

impl Tray {
    /// Creates the status item and its fallback menu. See the type docs for thread requirements.
    pub fn new() -> Result<Self> {
        let items = TrayItems {
            play_pause: MenuItem::with_id(ID_PLAY_PAUSE, strings::PLAY, false, None),
            next: MenuItem::with_id(ID_NEXT, strings::NEXT, false, None),
            previous: MenuItem::with_id(ID_PREVIOUS, strings::PREVIOUS, false, None),
            show_popover: MenuItem::with_id(
                ID_SHOW_POPOVER,
                strings::DESKTOP_MINI_SHOW,
                true,
                None,
            ),
            open: MenuItem::with_id(ID_OPEN, strings::DESKTOP_MINI_OPEN, true, None),
            quit: MenuItem::with_id(APP_QUIT_ID, strings::DESKTOP_MENU_QUIT, true, None),
        };
        let menu = Menu::with_items(&[
            &items.play_pause,
            &items.next,
            &items.previous,
            &PredefinedMenuItem::separator(),
            &items.show_popover,
            &items.open,
            &items.quit,
        ])?;

        let icon = status_icon()?;
        let builder = TrayIconBuilder::new()
            .with_id(ID_ICON)
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(strings::DESKTOP_MINI_STATUS_CD)
            // Left clicks come to us as events; right clicks keep opening the native menu.
            .with_menu_on_left_click(false);
        #[cfg(target_os = "macos")]
        let icon = builder.with_icon_templated(icon).build()?;
        #[cfg(not(target_os = "macos"))]
        let icon = builder.with_icon(icon).build()?;

        let (action_tx, action_rx) = unbounded();
        Ok(Self {
            icon,
            _menu: menu,
            items,
            action_tx,
            action_rx,
            last_state: None,
        })
    }

    /// Updates the fallback menu's Play/Pause title and enabled state. The rest of `state` is the
    /// model the app reads when it draws the popover; it is stored so equal updates do no work.
    pub fn update(&mut self, state: &TrayState) {
        for change in changes(self.last_state.as_ref(), state) {
            match change {
                Change::PlayPause(text) => self.items.play_pause.set_text(text),
                Change::Enabled(enabled) => {
                    self.items.play_pause.set_enabled(enabled);
                    self.items.next.set_enabled(enabled);
                    self.items.previous.set_enabled(enabled);
                }
            }
        }
        self.last_state = Some(state.clone());
    }

    /// Changes the icon's tooltip. The app uses this to say that playback continues while the
    /// window is hidden. All three tray backends support it.
    pub fn set_tooltip(&self, tooltip: Option<&str>) {
        if let Err(error) = self.icon.set_tooltip(tooltip) {
            log::warn!("cannot change the tray tooltip: {error}");
        }
    }

    /// Actions produced by [`Tray::handle_event`] and [`Tray::handle_icon_event`].
    pub fn actions(&self) -> &Receiver<TrayAction> {
        &self.action_rx
    }

    /// Maps one menu event to an action and queues it on the action channel.
    /// Returns whether the event belonged to this fallback menu.
    pub fn handle_event(&self, event: &MenuEvent) -> bool {
        let Some(action) = action_for_id(&event.id) else {
            return false;
        };
        let _ = self.action_tx.send(action);
        true
    }

    /// Maps a click on the status item to an action. Returns whether the event was a left click on
    /// this item; right clicks are left to the OS, which opens the fallback menu.
    pub fn handle_icon_event(&self, event: &TrayIconEvent) -> bool {
        let Some(action) = action_for_icon_event(self.icon.id(), event) else {
            return false;
        };
        let _ = self.action_tx.send(action);
        true
    }
}

/// Decodes the bundled mark. macOS gets a template the system tints; Windows and Linux get the
/// coloured 32 px icon, so it stays legible on both light and dark panels.
fn status_icon() -> Result<Icon> {
    #[cfg(target_os = "macos")]
    const PNG: &[u8] = include_bytes!("../assets/tray-template-36.png");
    #[cfg(not(target_os = "macos"))]
    const PNG: &[u8] = include_bytes!("../assets/tray-32.png");
    let decoded = image::load_from_memory(PNG)?.to_rgba8();
    let (width, height) = decoded.dimensions();
    // The 36 px PNG is the 18 pt mark at 2x, for Retina menu bars.
    let scale = if cfg!(target_os = "macos") { 2.0 } else { 1.0 };
    Ok(Icon::from_rgba_with_scale(
        decoded.into_raw(),
        width,
        height,
        scale,
    )?)
}

fn changes(old: Option<&TrayState>, new: &TrayState) -> Vec<Change> {
    let mut out = Vec::new();
    let play_pause = if new.playing {
        strings::PAUSE
    } else {
        strings::PLAY
    };
    if old.is_none_or(|old| old.playing != new.playing) {
        out.push(Change::PlayPause(play_pause.to_owned()));
    }
    if old.is_none_or(|old| old.track.is_some() != new.track.is_some()) {
        out.push(Change::Enabled(new.track.is_some()));
    }
    out
}

fn action_for_id(id: &MenuId) -> Option<TrayAction> {
    match id.as_ref() {
        ID_PLAY_PAUSE => Some(TrayAction::TogglePlayback),
        ID_NEXT => Some(TrayAction::Next),
        ID_PREVIOUS => Some(TrayAction::Previous),
        ID_SHOW_POPOVER => Some(TrayAction::ShowPopover),
        ID_OPEN => Some(TrayAction::Show),
        // The app menu's Quit row belongs to AppMenu, which maps its id to MenuAction::Quit.
        APP_QUIT_ID => None,
        _ => None,
    }
}

fn action_for_icon_event(own_id: &TrayIconId, event: &TrayIconEvent) -> Option<TrayAction> {
    let TrayIconEvent::Click {
        id,
        button,
        button_state,
        ..
    } = event
    else {
        return None;
    };
    if id != own_id || *button_state != MouseButtonState::Up {
        return None;
    }
    match button {
        MouseButton::Left => Some(TrayAction::TogglePopover),
        // Right clicks open the native menu in the OS. Middle clicks do nothing in the spec.
        MouseButton::Right | MouseButton::Middle => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tray_icon::dpi::PhysicalPosition;

    fn click(id: &str, button: MouseButton, state: MouseButtonState) -> TrayIconEvent {
        TrayIconEvent::Click {
            id: TrayIconId::new(id),
            position: PhysicalPosition::new(0.0, 0.0),
            rect: Default::default(),
            button,
            button_state: state,
        }
    }

    fn state(track: bool, playing: bool) -> TrayState {
        TrayState {
            track: track.then(|| TrayTrack {
                key: "song-key".into(),
                title: "Song".into(),
                artist: "Artist".into(),
                position_ms: 12_000,
                duration_ms: 180_000,
                in_library: true,
            }),
            playing,
            liked: false,
            recent_albums: Vec::new(),
        }
    }

    #[test]
    fn a_failed_or_panicking_builder_leaves_no_tray() {
        assert_eq!(
            no_tray_on_panic("test item", || -> std::result::Result<u8, &str> {
                Err("not available")
            }),
            None
        );
        assert_eq!(
            no_tray_on_panic("test item", || -> std::result::Result<u8, &str> {
                panic!("missing library")
            }),
            None
        );
        assert_eq!(
            no_tray_on_panic("test item", || -> std::result::Result<u8, &str> { Ok(7) }),
            Some(7)
        );
    }

    #[test]
    fn maps_fallback_menu_ids_to_actions() {
        let expected = [
            (ID_PLAY_PAUSE, TrayAction::TogglePlayback),
            (ID_NEXT, TrayAction::Next),
            (ID_PREVIOUS, TrayAction::Previous),
            (ID_SHOW_POPOVER, TrayAction::ShowPopover),
            (ID_OPEN, TrayAction::Show),
        ];
        for (id, action) in expected {
            assert_eq!(action_for_id(&MenuId::new(id)), Some(action));
        }
        assert_eq!(action_for_id(&MenuId::new(APP_QUIT_ID)), None);
        assert_eq!(action_for_id(&MenuId::new("elsewhere")), None);
    }

    #[test]
    fn left_click_toggles_the_popover() {
        let id = TrayIconId::new(ID_ICON);
        let left_up = click(ID_ICON, MouseButton::Left, MouseButtonState::Up);
        assert_eq!(
            action_for_icon_event(&id, &left_up),
            Some(TrayAction::TogglePopover)
        );
        assert_eq!(
            action_for_icon_event(
                &id,
                &click(ID_ICON, MouseButton::Left, MouseButtonState::Down)
            ),
            None
        );
        assert_eq!(
            action_for_icon_event(
                &id,
                &click(ID_ICON, MouseButton::Right, MouseButtonState::Up)
            ),
            None
        );
        assert_eq!(
            action_for_icon_event(
                &id,
                &click("elsewhere", MouseButton::Left, MouseButtonState::Up)
            ),
            None
        );
        assert_eq!(
            action_for_icon_event(
                &id,
                &TrayIconEvent::Leave {
                    id: id.clone(),
                    rect: Default::default(),
                    position: PhysicalPosition::new(0.0, 0.0)
                }
            ),
            None
        );
    }

    #[test]
    fn fallback_menu_tracks_play_state_and_queue() {
        let before = state(true, false);
        assert_eq!(
            changes(None, &before),
            vec![
                Change::PlayPause(strings::PLAY.to_owned()),
                Change::Enabled(true)
            ]
        );
        let mut after = before.clone();
        after.playing = true;
        assert_eq!(
            changes(Some(&before), &after),
            vec![Change::PlayPause(strings::PAUSE.to_owned())]
        );
        after.track = None;
        assert_eq!(
            changes(Some(&before), &after),
            vec![
                Change::PlayPause(strings::PAUSE.to_owned()),
                Change::Enabled(false)
            ]
        );
        assert!(changes(Some(&after), &after).is_empty());
    }
}
