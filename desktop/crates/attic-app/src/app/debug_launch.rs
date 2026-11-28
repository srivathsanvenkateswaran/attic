//! Launch arguments for running the app without touching it, for checks and screenshots. They are
//! harmless in release builds.
//!
//! - `--attic-folder PATH` add a music folder without opening the native picker. Repeatable.
//! - `--attic-play N` play song N of the library once the first scan finishes.
//! - `--attic-seed-listens N` append N realistic listens for scanned fixture songs, through the
//!   store's listening-log API. For screenshots; no song is played.
//! - `--attic-screen NAME` open a tab, route, overlay, dialog or menu. `story` reaches the Recap
//!   story, `firstrun`, `scanning`, `empty` and `drop` the window states, and `songmenu:KEY` the
//!   song menu. `miniproplayer` opens the menu-bar pop-over. Dialog names include `newplaylist`,
//!   `addtoplaylist`, `deleteplaylist`, `addsongs:ID`, `language:KEY`, `share:KEY`, `sleeptimer`,
//!   `equaliserdialog`, `about` and `restore`, `restored`.
//! - `--attic-theme light|dark|system` override the stored theme for this run.
//! - `--attic-size WxH` open the window at this size, clamped to the minimum.
//! - `--attic-screenshot PATH` save one PNG of the loaded app to PATH, then close the window.
//! - `--attic-wait MS` hold the screenshot back by MS milliseconds, on top of the settle time.

use std::path::PathBuf;

use attic_core::{
    listen_tracker::{FINISHED, SKIPPED},
    models::Library,
    records::ListeningEvent,
};
use attic_store::{
    Store,
    settings::{ThemeMode, WindowSize},
};

use crate::services::home::now_millis;

use crate::route::{Dialog, Overlay, PopupMenu, Route, Tab};

/// Where `--attic-screen` should leave the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchScreen {
    Tab(Tab),
    Route(Route),
    Overlay(Overlay),
    Dialog(Dialog),
    Menu(PopupMenu),
    Window(WindowDebug),
}

/// A window state the launch flag can show without changing the stored library flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowDebug {
    FirstRun,
    Scanning,
    Empty,
    Drop,
}

/// Parsed launch arguments. Unknown arguments are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugLaunch {
    pub folders: Vec<PathBuf>,
    pub play: Option<usize>,
    pub seed_listens: Option<usize>,
    pub screen: Option<LaunchScreen>,
    pub mini_player: bool,
    pub theme: Option<ThemeMode>,
    pub size: Option<WindowSize>,
    pub screenshot: Option<PathBuf>,
    pub wait_ms: u64,
}

impl DebugLaunch {
    pub fn parse(args: &[String]) -> Self {
        let mut launch = Self::default();
        let mut index = 0;
        while index < args.len() {
            let arg = args[index].as_str();
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (arg, None),
            };
            let value = |index: &mut usize| -> Option<String> {
                if let Some(inline) = inline.clone() {
                    return Some(inline);
                }
                let next = args.get(*index + 1)?.clone();
                *index += 1;
                Some(next)
            };
            match name {
                "--attic-folder" => {
                    if let Some(path) = value(&mut index) {
                        launch.folders.push(PathBuf::from(path));
                    }
                }
                "--attic-play" => {
                    if let Some(number) = value(&mut index) {
                        launch.play = number.parse().ok();
                    }
                }
                "--attic-seed-listens" => {
                    if let Some(number) = value(&mut index) {
                        launch.seed_listens = number.parse().ok();
                    }
                }
                "--attic-screen" => {
                    if let Some(name) = value(&mut index) {
                        if name == "miniproplayer" {
                            launch.mini_player = true;
                        } else {
                            launch.screen = screen(&name);
                        }
                    }
                }
                "--attic-theme" => {
                    if let Some(name) = value(&mut index) {
                        launch.theme = match name.to_ascii_lowercase().as_str() {
                            "light" => Some(ThemeMode::Light),
                            "dark" => Some(ThemeMode::Dark),
                            "system" => Some(ThemeMode::System),
                            _ => None,
                        };
                    }
                }
                "--attic-size" => {
                    if let Some(text) = value(&mut index) {
                        launch.size = size(&text);
                    }
                }
                "--attic-screenshot" => {
                    if let Some(path) = value(&mut index) {
                        launch.screenshot = Some(PathBuf::from(path));
                    }
                }
                "--attic-wait" => {
                    if let Some(text) = value(&mut index) {
                        launch.wait_ms = text.parse().unwrap_or(0);
                    }
                }
                _ => {}
            }
            index += 1;
        }
        launch
    }
}

/// Parses one screen name. A key after `:` is kept as given; a bad playlist id is ignored.
pub fn screen(name: &str) -> Option<LaunchScreen> {
    let (name, key) = name.split_once(':').unwrap_or((name, ""));
    let tab = match name {
        "home" => Some(Tab::Home),
        "search" => Some(Tab::Search),
        "library" => Some(Tab::Library),
        _ => None,
    };
    if let Some(tab) = tab {
        return Some(LaunchScreen::Tab(tab));
    }
    let route = match name {
        "album" => Some(Route::Album(key.to_owned())),
        "artist" => Some(Route::Artist(key.to_owned())),
        "folder" => Some(Route::Folder(key.to_owned())),
        "genre" => Some(Route::Genre(key.to_owned())),
        "mood" => Some(Route::Mood(key.to_owned())),
        "playlist" => key.parse::<i64>().ok().map(Route::Playlist),
        "liked" => Some(Route::Liked),
        "settings" => Some(Route::Settings),
        "equaliser" => Some(Route::Equaliser),
        "recap" => Some(Route::Wrapped),
        "licences" => Some(Route::Licences),
        "interests" => Some(Route::Interests),
        _ => None,
    };
    if let Some(route) = route {
        return Some(LaunchScreen::Route(route));
    }
    match name {
        "nowplaying" => Some(LaunchScreen::Overlay(Overlay::NowPlaying)),
        "queue" => Some(LaunchScreen::Overlay(Overlay::Queue)),
        "lyrics" => Some(LaunchScreen::Overlay(Overlay::Lyrics)),
        "story" => Some(LaunchScreen::Overlay(Overlay::Recap)),
        "newplaylist" => Some(LaunchScreen::Dialog(Dialog::NewPlaylist)),
        "addtoplaylist" => Some(LaunchScreen::Dialog(Dialog::PlaylistPicker {
            keys: vec![key.to_owned()],
        })),
        "deleteplaylist" => Some(LaunchScreen::Dialog(Dialog::DeletePlaylist {
            id: key.parse().unwrap_or(0),
            name: "Fixture playlist".to_owned(),
        })),
        "addsongs" => Some(LaunchScreen::Dialog(Dialog::AddSongs {
            id: key.parse().unwrap_or(0),
        })),
        "language" => Some(LaunchScreen::Dialog(Dialog::Language {
            key: key.to_owned(),
            current: None,
        })),
        "share" => Some(LaunchScreen::Dialog(Dialog::Share {
            key: key.to_owned(),
        })),
        "sleeptimer" => Some(LaunchScreen::Dialog(Dialog::SleepTimer)),
        "equaliserdialog" => Some(LaunchScreen::Dialog(Dialog::Equaliser)),
        "about" => Some(LaunchScreen::Dialog(Dialog::About)),
        "restore" => Some(LaunchScreen::Dialog(Dialog::RestoreConfirm {
            summary: crate::services::backup::BackupSummary {
                created_at: 1_795_392_000_000,
                likes: 3,
                playlists: 2,
                plays: 42,
                lyrics: 7,
            },
        })),
        "restored" => Some(LaunchScreen::Dialog(Dialog::RestoreResult {
            report: attic_core::backup::RestoreReport {
                likes_added: 3,
                playlists_added: 1,
                listens_added: 12,
                lyrics_added: 4,
                songs_matched: 7,
                songs_missing: 1,
                ..Default::default()
            },
        })),
        "songmenu" => Some(LaunchScreen::Menu(PopupMenu::Track {
            key: key.to_owned(),
        })),
        "firstrun" => Some(LaunchScreen::Window(WindowDebug::FirstRun)),
        "scanning" => Some(LaunchScreen::Window(WindowDebug::Scanning)),
        "empty" => Some(LaunchScreen::Window(WindowDebug::Empty)),
        "drop" => Some(LaunchScreen::Window(WindowDebug::Drop)),
        _ => None,
    }
}

/// Parses `WxH` with a lower or upper case x.
fn size(text: &str) -> Option<WindowSize> {
    let (width, height) = text.split_once(['x', 'X'])?;
    let width = width.parse().ok()?;
    let height = height.parse().ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some(WindowSize { width, height })
}

/// Writes listens for the scanned fixture songs through the same store call the player uses.
/// The ages are spread across the week, month, year and older log so every Recap period has data.
pub fn seed_listens(store: &Store, library: &Library, count: usize) {
    let keys: Vec<String> = library
        .tracks
        .iter()
        .map(|track| track.key.clone())
        .collect();
    if keys.is_empty() {
        return;
    }
    let now = now_millis();
    for index in 0..count {
        let key = keys[index % keys.len()].clone();
        let days_ago = match index {
            0..=5 => (index / 2) as i64,
            6..=8 => (10 + index - 6) as i64,
            9..=10 => (120 + index - 9) as i64,
            _ => 500,
        };
        let listened_ms = if index % 4 == 3 { 40_000 } else { 180_000 };
        let event = ListeningEvent {
            id: 0,
            track_key: key,
            started_at: now - days_ago * 86_400_000 - i64::from((index % 3) as i32) * 3_600_000,
            listened_ms,
            duration_ms: 240_000,
            outcome: if listened_ms == 180_000 {
                FINISHED.to_owned()
            } else {
                SKIPPED.to_owned()
            },
            context_name: None,
            radio_cross: false,
        };
        if let Err(error) = store.insert_event(&event) {
            log::warn!("cannot seed a listening event: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn parses_all_launch_arguments() {
        let launch = DebugLaunch::parse(&args(&[
            "--attic-folder",
            "/tmp/music",
            "--attic-folder=/tmp/other",
            "--attic-play",
            "7",
            "--attic-seed-listens",
            "12",
            "--attic-screen",
            "album:KEY",
            "--attic-theme",
            "light",
            "--attic-size",
            "1600x1000",
            "--attic-screenshot",
            "/tmp/shot.png",
            "--attic-wait",
            "900",
            "--unknown",
        ]));
        assert_eq!(
            launch.folders,
            vec![PathBuf::from("/tmp/music"), PathBuf::from("/tmp/other")]
        );
        assert_eq!(launch.play, Some(7));
        assert_eq!(launch.seed_listens, Some(12));
        assert_eq!(
            launch.screen,
            Some(LaunchScreen::Route(Route::Album("KEY".into())))
        );
        assert_eq!(launch.theme, Some(ThemeMode::Light));
        assert_eq!(
            launch.size,
            Some(WindowSize {
                width: 1600,
                height: 1000
            })
        );
        assert_eq!(launch.screenshot, Some(PathBuf::from("/tmp/shot.png")));
        assert_eq!(launch.wait_ms, 900);
    }

    #[test]
    fn the_mini_player_screen_opens_the_pop_over() {
        let launch = DebugLaunch::parse(&args(&["--attic-screen", "miniproplayer"]));
        assert!(launch.mini_player);
        assert_eq!(launch.screen, None);
    }

    #[test]
    fn seeded_listens_land_in_the_store_with_library_keys() {
        let store = attic_store::open(std::path::Path::new(":memory:")).unwrap();
        let library = attic_core::models::Library::new(
            vec![attic_core::models::Track {
                key: "albums/artist - tone.mp3".to_owned(),
                media_id: 7,
                title: "tone".to_owned(),
                artist: "artist".to_owned(),
                artist_keys: Vec::new(),
                album: None,
                album_key: None,
                folder: None,
                track_number: None,
                duration_ms: 240_000,
                year: None,
                date_added_sec: 0,
                genre: None,
                composer: None,
                path: PathBuf::from("albums/artist - tone.mp3"),
            }],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        seed_listens(&store, &library, 3);
        let events = store.all_events().unwrap();
        assert_eq!(3, events.len());
        assert!(
            events
                .iter()
                .all(|event| event.track_key == library.tracks[0].key)
        );
        assert!(events.iter().all(|event| event.listened_ms >= 30_000));
    }

    #[test]
    fn bad_values_are_ignored_without_a_panic() {
        let launch = DebugLaunch::parse(&args(&[
            "--attic-play",
            "many",
            "--attic-size",
            "0x800",
            "--attic-screen",
            "playlist:nope",
            "--attic-theme",
            "orange",
        ]));
        assert_eq!(launch.play, None);
        assert_eq!(launch.size, None);
        assert_eq!(launch.screen, None);
        assert_eq!(launch.theme, None);
    }

    #[test]
    fn screen_names_map_to_routes_tabs_and_overlays() {
        assert_eq!(screen("library"), Some(LaunchScreen::Tab(Tab::Library)));
        assert_eq!(
            screen("playlist:12"),
            Some(LaunchScreen::Route(Route::Playlist(12)))
        );
        assert_eq!(screen("recap"), Some(LaunchScreen::Route(Route::Wrapped)));
        assert_eq!(
            screen("nowplaying"),
            Some(LaunchScreen::Overlay(Overlay::NowPlaying))
        );
        assert!(matches!(
            screen("restore"),
            Some(LaunchScreen::Dialog(Dialog::RestoreConfirm { .. }))
        ));
        assert!(matches!(
            screen("restored"),
            Some(LaunchScreen::Dialog(Dialog::RestoreResult { .. }))
        ));
        assert_eq!(screen("elsewhere"), None);
    }
}
