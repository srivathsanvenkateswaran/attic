//! The menu-bar mini player, standing in for the home-screen widget in
//! `app/src/main/java/app/attic/player/widget/PlayerWidget.kt`. The item shows the current song,
//! playback controls and five recent albums; clicking an album plays it.

use attic_core::strings;
use crossbeam_channel::{Receiver, Sender, unbounded};
use muda::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem};
use thiserror::Error;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// New desktop strings, kept here so the rest of the app reads from one place.
const NOT_PLAYING: &str = "Not playing";
const SHUFFLE: &str = "Shuffle";
const REPEAT: &str = "Repeat";
const SONG_SEPARATOR: &str = " — ";

const ID_SONG: &str = "tray.song";
const ID_PLAY_PAUSE: &str = "tray.play_pause";
const ID_NEXT: &str = "tray.next";
const ID_PREVIOUS: &str = "tray.previous";
const ID_LIKE: &str = "tray.like";
const ID_SHUFFLE: &str = "tray.shuffle";
const ID_REPEAT: &str = "tray.repeat";
const ID_ALBUM_PREFIX: &str = "tray.album.";
const ID_SHOW: &str = "tray.show";
const ID_QUIT: &str = "tray.quit";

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

/// What the menu-bar item knows about playback.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrayState {
    /// The song currently loaded in the player, if any.
    pub track: Option<TrayTrack>,
    /// Whether the player is running.
    pub playing: bool,
    /// Whether shuffle is on.
    pub shuffle: bool,
    /// Whether repeat is on.
    pub repeat: bool,
    /// Whether the current song is liked.
    pub liked: bool,
    /// Albums to offer as shortcuts, most recent first. The first five are shown.
    pub recent_albums: Vec<RecentAlbum>,
}

/// The title and artist shown on the disabled song row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayTrack {
    /// Song title.
    pub title: String,
    /// Artist name.
    pub artist: String,
}

/// One album shortcut. `key` comes back in [`TrayAction::PlayAlbum`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentAlbum {
    /// Library key, returned in [`TrayAction::PlayAlbum`].
    pub key: String,
    /// Album name shown in the menu.
    pub name: String,
}

/// An action picked in the menu-bar item's menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// Toggle play and pause.
    TogglePlayback,
    /// Skip to the next song.
    Next,
    /// Return to the previous song.
    Previous,
    /// Like or unlike the current song.
    ToggleLike,
    /// Turn shuffle on or off.
    ToggleShuffle,
    /// Turn repeat on or off.
    ToggleRepeat,
    /// Play the album with this library key.
    PlayAlbum {
        /// Library key of the album to play.
        key: String,
    },
    /// Bring the app's window forward.
    Show,
    /// Quit the app.
    Quit,
}

struct TrayItems {
    song: MenuItem,
    play_pause: MenuItem,
    next: MenuItem,
    previous: MenuItem,
    like: MenuItem,
    shuffle: CheckMenuItem,
    repeat: CheckMenuItem,
    albums: [MenuItem; RECENT_ALBUMS],
    show: MenuItem,
    quit: MenuItem,
}

/// The macOS menu-bar item and its context menu.
///
/// On macOS this must be built on the main thread, after the winit event loop has started: with
/// eframe, build it in the app creator passed to `run_native`, which runs from the first
/// `StartCause::Init`. Windows needs a message loop on that thread; Linux needs the same and, for
/// tray-icon's default AppIndicator backend, GTK 3 and libappindicator installed (enable the
/// `ksni` feature to use D-Bus instead). Both muda menus and AppKit status items are main-thread
/// only on macOS; don't move this type to a worker.
///
/// The app installs one global [`MenuEvent`] handler, forwards each event to
/// [`Tray::handle_event`] (and to the application menu's handler), and reads the resulting actions
/// from [`Tray::actions`] on the main thread.
pub struct Tray {
    // Kept alive: dropping the last handle removes the status item.
    _icon: TrayIcon,
    _menu: Menu,
    items: TrayItems,
    action_tx: Sender<TrayAction>,
    action_rx: Receiver<TrayAction>,
    album_keys: [Option<String>; RECENT_ALBUMS],
    last_state: Option<TrayState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Song(String),
    PlayPause(String),
    Like(String),
    Shuffle(bool),
    Repeat(bool),
    Albums(Vec<Option<RecentAlbum>>),
}

impl Tray {
    /// Creates the status item and its menu. See the type docs for the thread requirements.
    pub fn new() -> Result<Self> {
        let items = TrayItems {
            song: MenuItem::with_id(ID_SONG, NOT_PLAYING, false, None),
            play_pause: MenuItem::with_id(ID_PLAY_PAUSE, strings::PLAY, true, None),
            next: MenuItem::with_id(ID_NEXT, strings::NEXT, true, None),
            previous: MenuItem::with_id(ID_PREVIOUS, strings::PREVIOUS, true, None),
            like: MenuItem::with_id(ID_LIKE, strings::FAVOURITE_ADD, true, None),
            shuffle: CheckMenuItem::with_id(ID_SHUFFLE, SHUFFLE, true, false, None),
            repeat: CheckMenuItem::with_id(ID_REPEAT, REPEAT, true, false, None),
            albums: std::array::from_fn(|i| {
                MenuItem::with_id(format!("{ID_ALBUM_PREFIX}{i}"), "", false, None)
            }),
            show: MenuItem::with_id(ID_SHOW, strings::DESKTOP_SHOW_WINDOW, true, None),
            quit: MenuItem::with_id(ID_QUIT, strings::DESKTOP_MENU_QUIT, true, None),
        };
        let menu = Menu::with_items(&[
            &items.song,
            &items.play_pause,
            &items.next,
            &items.previous,
            &items.like,
            &items.shuffle,
            &items.repeat,
            &muda::PredefinedMenuItem::separator(),
            &items.albums[0],
            &items.albums[1],
            &items.albums[2],
            &items.albums[3],
            &items.albums[4],
            &muda::PredefinedMenuItem::separator(),
            &items.show,
            &items.quit,
        ])?;

        let icon = template_icon()?;
        #[cfg(target_os = "macos")]
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(strings::APP_NAME)
            .with_icon_templated(icon)
            .build()?;
        #[cfg(not(target_os = "macos"))]
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(strings::APP_NAME)
            .with_icon(icon)
            .build()?;

        let (action_tx, action_rx) = unbounded();
        Ok(Self {
            _icon: icon,
            _menu: menu,
            items,
            action_tx,
            action_rx,
            album_keys: Default::default(),
            last_state: None,
        })
    }

    /// Updates the labels, check marks and album shortcuts that differ from the last state.
    /// Equal states do nothing: playback reports several events for one change.
    pub fn update(&mut self, state: &TrayState) {
        let changes = changes(self.last_state.as_ref(), state);
        if changes.is_empty() {
            return;
        }
        for change in changes {
            match change {
                Change::Song(text) => self.items.song.set_text(text),
                Change::PlayPause(text) => self.items.play_pause.set_text(text),
                Change::Like(text) => self.items.like.set_text(text),
                Change::Shuffle(value) => self.items.shuffle.set_checked(value),
                Change::Repeat(value) => self.items.repeat.set_checked(value),
                Change::Albums(albums) => {
                    for (slot, album) in albums.into_iter().enumerate() {
                        let item = &self.items.albums[slot];
                        match album {
                            Some(album) => {
                                item.set_text(album.name);
                                item.set_enabled(true);
                                self.album_keys[slot] = Some(album.key);
                            }
                            None => {
                                item.set_text("");
                                item.set_enabled(false);
                                self.album_keys[slot] = None;
                            }
                        }
                    }
                }
            }
        }
        self.last_state = Some(state.clone());
    }

    /// Actions produced by [`Tray::handle_event`].
    pub fn actions(&self) -> &Receiver<TrayAction> {
        &self.action_rx
    }

    /// Maps one menu event to an action and queues it on the action channel.
    /// Returns whether the event belonged to this menu.
    pub fn handle_event(&self, event: &MenuEvent) -> bool {
        let Some(action) = action_for_id(&event.id, &self.album_keys) else {
            return false;
        };
        let _ = self.action_tx.send(action);
        true
    }
}

/// Decodes the bundled template so the system recolours it for light and dark menu bars.
fn template_icon() -> Result<Icon> {
    #[cfg(target_os = "macos")]
    const PNG: &[u8] = include_bytes!("../assets/tray-template-36.png");
    #[cfg(not(target_os = "macos"))]
    const PNG: &[u8] = include_bytes!("../assets/tray-template-18.png");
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

fn song_text(track: &Option<TrayTrack>) -> String {
    match track {
        Some(track) => format!("{}{}{}", track.title, SONG_SEPARATOR, track.artist),
        None => NOT_PLAYING.to_owned(),
    }
}

fn changes(old: Option<&TrayState>, new: &TrayState) -> Vec<Change> {
    let mut out = Vec::new();
    if old.is_none_or(|old| old.track != new.track) {
        out.push(Change::Song(song_text(&new.track)));
    }
    let play_pause = if new.playing {
        strings::PAUSE
    } else {
        strings::PLAY
    };
    if old.is_none_or(|old| old.playing != new.playing) {
        out.push(Change::PlayPause(play_pause.to_owned()));
    }
    let like = if new.liked {
        strings::FAVOURITE_REMOVE
    } else {
        strings::FAVOURITE_ADD
    };
    if old.is_none_or(|old| old.liked != new.liked) {
        out.push(Change::Like(like.to_owned()));
    }
    if old.is_none_or(|old| old.shuffle != new.shuffle) {
        out.push(Change::Shuffle(new.shuffle));
    }
    if old.is_none_or(|old| old.repeat != new.repeat) {
        out.push(Change::Repeat(new.repeat));
    }
    if old.is_none_or(|old| {
        old.recent_albums
            .iter()
            .take(RECENT_ALBUMS)
            .ne(new.recent_albums.iter().take(RECENT_ALBUMS))
    }) {
        let albums = (0..RECENT_ALBUMS)
            .map(|slot| new.recent_albums.get(slot).cloned())
            .collect();
        out.push(Change::Albums(albums));
    }
    out
}

fn action_for_id(id: &MenuId, album_keys: &[Option<String>; RECENT_ALBUMS]) -> Option<TrayAction> {
    match id.as_ref() {
        ID_PLAY_PAUSE => Some(TrayAction::TogglePlayback),
        ID_NEXT => Some(TrayAction::Next),
        ID_PREVIOUS => Some(TrayAction::Previous),
        ID_LIKE => Some(TrayAction::ToggleLike),
        ID_SHUFFLE => Some(TrayAction::ToggleShuffle),
        ID_REPEAT => Some(TrayAction::ToggleRepeat),
        ID_SHOW => Some(TrayAction::Show),
        ID_QUIT => Some(TrayAction::Quit),
        ID_SONG => None,
        other => {
            let slot = other.strip_prefix(ID_ALBUM_PREFIX)?.parse::<usize>().ok()?;
            let key = album_keys.get(slot)?.clone()?;
            Some(TrayAction::PlayAlbum { key })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(slot: usize, name: &str) -> RecentAlbum {
        RecentAlbum {
            key: format!("key-{slot}"),
            name: name.to_owned(),
        }
    }

    fn state() -> TrayState {
        TrayState {
            track: Some(TrayTrack {
                title: "Song".into(),
                artist: "Artist".into(),
            }),
            playing: true,
            shuffle: false,
            repeat: false,
            liked: false,
            recent_albums: vec![album(0, "Album one"), album(1, "Album two")],
        }
    }

    #[test]
    fn maps_fixed_ids_to_actions() {
        let keys = Default::default();
        let expected = [
            (ID_PLAY_PAUSE, TrayAction::TogglePlayback),
            (ID_NEXT, TrayAction::Next),
            (ID_PREVIOUS, TrayAction::Previous),
            (ID_LIKE, TrayAction::ToggleLike),
            (ID_SHUFFLE, TrayAction::ToggleShuffle),
            (ID_REPEAT, TrayAction::ToggleRepeat),
            (ID_SHOW, TrayAction::Show),
            (ID_QUIT, TrayAction::Quit),
        ];
        for (id, action) in expected {
            assert_eq!(action_for_id(&MenuId::new(id), &keys), Some(action));
        }
        assert_eq!(action_for_id(&MenuId::new(ID_SONG), &keys), None);
        assert_eq!(action_for_id(&MenuId::new("elsewhere"), &keys), None);
    }

    #[test]
    fn maps_album_ids_to_library_keys() {
        let mut keys: [Option<String>; RECENT_ALBUMS] = Default::default();
        keys[1] = Some("album-key".into());
        assert_eq!(
            action_for_id(&MenuId::new("tray.album.1"), &keys),
            Some(TrayAction::PlayAlbum {
                key: "album-key".into()
            })
        );
        assert_eq!(action_for_id(&MenuId::new("tray.album.0"), &keys), None);
        assert_eq!(action_for_id(&MenuId::new("tray.album.5"), &keys), None);
        assert_eq!(action_for_id(&MenuId::new("tray.album.x"), &keys), None);
    }

    #[test]
    fn unchanged_state_has_no_changes() {
        let state = state();
        assert!(changes(None, &state).len() > 1);
        assert!(changes(Some(&state), &state).is_empty());
    }

    #[test]
    fn only_changed_fields_produce_changes() {
        let before = state();
        let mut after = before.clone();
        after.playing = false;
        after.liked = true;
        let diff = changes(Some(&before), &after);
        assert_eq!(
            diff,
            vec![
                Change::PlayPause(strings::PLAY.to_owned()),
                Change::Like(strings::FAVOURITE_REMOVE.to_owned()),
            ]
        );
    }

    #[test]
    fn album_changes_replace_all_five_slots() {
        let before = state();
        let mut after = before.clone();
        after.recent_albums = vec![album(0, "Other")];
        let diff = changes(Some(&before), &after);
        assert_eq!(diff.len(), 1);
        let Change::Albums(albums) = &diff[0] else {
            panic!("expected album change");
        };
        assert_eq!(albums.len(), RECENT_ALBUMS);
        assert_eq!(albums[0], Some(album(0, "Other")));
        assert_eq!(albums[1], None);
    }

    #[test]
    fn song_row_uses_title_and_artist_or_not_playing() {
        assert_eq!(song_text(&state().track), "Song — Artist");
        assert_eq!(song_text(&None), NOT_PLAYING);
    }
}
