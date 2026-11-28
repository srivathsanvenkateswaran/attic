//! Port of ui/model/NowPlayingModel.kt.
//!
//! The state is built from the player's snapshot and the current library. The Android clock is a
//! live read of the player's position; here that read stays in the player, and the model carries the
//! position and its display strings so a screen can still poll every frame.

use std::{path::PathBuf, sync::Arc};

use attic_core::{
    models::Library,
    open_with::ExternalTrack,
    queue_order::is_external,
    sleep_timer::{SleepChoice, SleepTimerStatus},
    strings,
};

use crate::{
    model::lyrics::{self, LyricsModel},
    services::{
        library::CoverKey,
        lyrics::LyricsSnapshot,
        player::{EqPill, PlayerState, RepeatMode},
        user_data::UserDataSnapshot,
    },
};

/// The name Android's player holds for a file opened from another app is not a library key.
const RADIO_PREFIX: &str = "Radio · ";
const OLD_FAVOURITES_CONTEXT: &str = "Liked Songs";
const FIXED_CONTEXTS: [&str; 8] = [
    "Recently played",
    "Start listening",
    "Search results",
    "All songs",
    "Your top songs",
    "On repeat",
    "Haven't heard in a while",
    "Newly added",
];

/// What started playback, as far as its name tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContextKind {
    Album,
    Artist,
    Folder,
    Playlist,
    Favourites,
    Radio,
    #[default]
    Other,
}

/// A context as the header draws it. `name` is the player's saved name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextInfo {
    pub name: Option<String>,
    pub label: String,
    pub kind: ContextKind,
}

/// The song's details and the keys a cover, menu or navigation needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackView {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_key: Option<String>,
    pub folder: Option<String>,
    pub artist_keys: Vec<String>,
    /// The song's cover. A file opened from outside the library uses its path.
    pub cover: CoverKey,
    /// The key whose decoded pixels seed the cover scheme.
    pub seed: CoverKey,
    pub external: bool,
}

/// Resolve a queue key against the library, keeping one-off files usable.
pub fn track_view(key: &str, library: &Library) -> TrackView {
    if let Some(track) = library.track(key) {
        return TrackView {
            key: key.to_owned(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            album_key: track.album_key.clone(),
            folder: track.folder.clone(),
            artist_keys: track.artist_keys.clone(),
            cover: CoverKey::Track(key.to_owned()),
            seed: CoverKey::Track(key.to_owned()),
            external: is_external(key),
        };
    }
    let external = is_external(key);
    let cover = if external {
        ExternalTrack::uri_of(key)
            .map(PathBuf::from)
            .map(CoverKey::Path)
    } else {
        None
    }
    .unwrap_or_else(|| CoverKey::Track(key.to_owned()));
    let title = if external {
        strings::OPEN_WITH_UNTITLED.to_owned()
    } else {
        key.to_owned()
    };
    TrackView {
        key: key.to_owned(),
        title,
        artist: String::new(),
        album: None,
        album_key: None,
        folder: None,
        artist_keys: Vec::new(),
        seed: cover.clone(),
        cover,
        external,
    }
}

/// What Favourites plays under, including the name saved by older queues.
pub fn is_favourites_context(name: Option<&str>) -> bool {
    matches!(
        name,
        Some(strings::CONTEXT_FAVOURITES | OLD_FAVOURITES_CONTEXT)
    )
}

/// Whether the name the player holds is the collection called `name`.
pub fn is_same_context(playing: Option<&str>, name: &str) -> bool {
    playing == Some(name) || (is_favourites_context(playing) && is_favourites_context(Some(name)))
}

/// Work out which kind of collection the player's name refers to.
///
/// A collection the song belongs to wins, then the owner's playlists, then any other collection of
/// that name in the library. The fixed names are always Other.
pub fn context_kind_of(
    name: Option<&str>,
    track: Option<&TrackView>,
    library: &Library,
    playlist_names: &[String],
) -> ContextKind {
    let Some(name) = name else {
        return ContextKind::Other;
    };
    if name.starts_with(RADIO_PREFIX) {
        return ContextKind::Radio;
    }
    if is_favourites_context(Some(name)) {
        return ContextKind::Favourites;
    }
    if FIXED_CONTEXTS.contains(&name) {
        return ContextKind::Other;
    }
    if let Some(track) = track {
        let album = track
            .album_key
            .as_deref()
            .and_then(|key| library.album(key))
            .map(|album| album.name.as_str())
            .or(track.album.as_deref());
        if album == Some(name) {
            return ContextKind::Album;
        }
        if track.artist_keys.iter().any(|key| {
            library
                .artist(key)
                .is_some_and(|artist| artist.name == name)
        }) {
            return ContextKind::Artist;
        }
        if track.folder.as_deref() == Some(name) {
            return ContextKind::Folder;
        }
    }
    if playlist_names.iter().any(|playlist| playlist == name) {
        return ContextKind::Playlist;
    }
    if library.albums.iter().any(|album| album.name == name) {
        return ContextKind::Album;
    }
    if library.artists.iter().any(|artist| artist.name == name) {
        return ContextKind::Artist;
    }
    if library.folders.iter().any(|folder| folder.name == name) {
        return ContextKind::Folder;
    }
    ContextKind::Other
}

/// The context's one-line label, including the shared names for Favourites and radio.
pub fn context_label(name: Option<&str>, kind: ContextKind) -> String {
    match name {
        None => strings::CONTEXT_YOUR_LIBRARY.to_owned(),
        Some(_) if kind == ContextKind::Favourites => strings::CONTEXT_FAVOURITES.to_owned(),
        Some(name) if kind == ContextKind::Radio => {
            let from = name.split_once(RADIO_PREFIX).map_or(name, |(_, rest)| rest);
            strings::fmt(strings::CONTEXT_RADIO, &[&from])
        }
        Some(name) => name.to_owned(),
    }
}

/// Android's `formatDuration`: whole seconds, clamped at zero, as `m:ss`.
pub fn format_duration(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    format!("{}:{:02}", total / 60, total % 60)
}

/// The choice as the sleep timer's rows and menu name it.
pub fn sleep_choice_label(choice: SleepChoice) -> &'static str {
    match choice {
        SleepChoice::Minutes15 => strings::SLEEP_TIMER_15,
        SleepChoice::Minutes30 => strings::SLEEP_TIMER_30,
        SleepChoice::Minutes45 => strings::SLEEP_TIMER_45,
        SleepChoice::Minutes60 => strings::SLEEP_TIMER_60,
        SleepChoice::EndOfSong => strings::SLEEP_TIMER_END_OF_SONG,
        SleepChoice::Off => strings::SLEEP_TIMER_OFF,
    }
}

/// The timer's trailing text in Now Playing's menu, recomputed from the player's position.
pub fn sleep_timer_summary(status: &SleepTimerStatus, position_ms: i64) -> Option<String> {
    match status.choice {
        SleepChoice::Off => None,
        SleepChoice::EndOfSong => Some(strings::SLEEP_TIMER_STOPS_AFTER_SONG.to_owned()),
        _ => status.remaining_ms(position_ms).map(|remaining| {
            if remaining < 60_000 {
                strings::SLEEP_TIMER_UNDER_A_MINUTE.to_owned()
            } else {
                let minutes = (remaining + 59_999) / 60_000;
                strings::fmt(strings::SLEEP_TIMER_MINUTES_LEFT, &[&minutes])
            }
        }),
    }
}

/// The header pill for a song or album setting. The player hides it for everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqualiserIndicator {
    pub scope: EqPill,
    pub label: &'static str,
    pub description: &'static str,
}

pub fn equaliser_indicator(pill: EqPill) -> Option<EqualiserIndicator> {
    match pill {
        EqPill::Song => Some(EqualiserIndicator {
            scope: pill,
            label: strings::EQUALISER_INDICATOR_SONG,
            description: strings::EQUALISER_INDICATOR_SONG_CD,
        }),
        EqPill::Album => Some(EqualiserIndicator {
            scope: pill,
            label: strings::EQUALISER_INDICATOR_ALBUM,
            description: strings::EQUALISER_INDICATOR_ALBUM_CD,
        }),
        EqPill::None | EqPill::Default => None,
    }
}

/// The buttons in the tools row and the state each draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolsRow {
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub liked: bool,
    /// A one-off file has no saved like.
    pub like_enabled: bool,
    pub queue_enabled: bool,
}

/// Which items Now Playing's menu shows for the song playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NowPlayingMenu {
    pub sleep_timer: bool,
    pub equaliser: bool,
    /// The track menu's items; a one-off file shows only the first two.
    pub track_items: bool,
    pub like: bool,
    pub go_to_album: bool,
    pub go_to_artist: bool,
    pub share: bool,
}

/// The artist card in the column fallback. The artist has to be in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistCard {
    pub key: String,
    pub name: String,
    pub cover: Option<CoverKey>,
    pub song_count: String,
}

/// The label and value pairs in the column fallback's Credits card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credits {
    pub performed_by: String,
    pub composer: Option<String>,
    pub album: Option<String>,
    pub year: Option<String>,
    pub genre: Option<String>,
}

/// Where a Smart hand-off starts, as a time and as a fraction for the seek bar's dot.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionIndicator {
    pub at_ms: i64,
    pub fraction: f32,
    pub in_progress: bool,
    pub smart: bool,
    pub to_key: String,
    pub to_title: String,
}

/// The sleep timer row's label and trailing summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepTimerState {
    pub choice: SleepChoice,
    pub label: &'static str,
    pub summary: Option<String>,
    pub set: bool,
}

/// The next cover's slice beside the playing song's cover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextPreview {
    pub key: String,
    pub title: String,
    pub cover: CoverKey,
}

/// Now Playing opens on Up next; Lyrics is the other panel in the end half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NowPlayingPanel {
    #[default]
    UpNext,
    Lyrics,
}

/// The window size that decides the layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowLayout {
    pub width: f32,
    pub height: f32,
}

impl WindowLayout {
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    /// A window wider than it is tall has the panel beside the player.
    pub fn side_by_side(&self) -> bool {
        self.width > self.height
    }

    /// Under 840 tall the line being sung is left out.
    pub fn compact(&self) -> bool {
        self.height < 840.0
    }
}

/// Everything Now Playing draws for the song playing.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlayingModel {
    /// `None` once nothing is queued, when the screen draws nothing.
    pub track: Option<TrackView>,
    pub is_playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub elapsed: String,
    pub length: String,
    pub context: ContextInfo,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub liked: bool,
    /// The first artist key, for the artist link even when that artist left the library.
    pub artist_link: Option<String>,
    pub artist_card: Option<ArtistCard>,
    pub credits: Option<Credits>,
    pub equaliser: Option<EqualiserIndicator>,
    pub transition: Option<TransitionIndicator>,
    pub sleep_timer: SleepTimerState,
    pub radio_on: bool,
    pub smart_shuffle_on: bool,
    pub current_smart_pick: bool,
    pub external: bool,
    pub next: Option<NextPreview>,
    /// The index the cover slice skips to.
    pub skip_to_index: Option<usize>,
    pub tools: ToolsRow,
    pub menu: NowPlayingMenu,
    pub layout: WindowLayout,
    pub panel: NowPlayingPanel,
    pub side_by_side: bool,
    /// `Some("")` reserves the row before the first timed line.
    pub inline_lyric: Option<String>,
    pub lyrics: LyricsModel,
}

/// Build the model from the snapshots a frame already holds.
pub fn build(
    player: &PlayerState,
    library: &Arc<Library>,
    user_data: &UserDataSnapshot,
    lyrics: &LyricsSnapshot,
    layout: WindowLayout,
    panel: NowPlayingPanel,
) -> NowPlayingModel {
    let lyrics_model = lyrics::build(player, library, lyrics);
    let track = player
        .current_key
        .as_deref()
        .map(|key| track_view(key, library));
    let context_kind = context_kind_of(
        player.context_name.as_deref(),
        track.as_ref(),
        library,
        &user_data
            .playlists
            .iter()
            .map(|playlist| playlist.name.clone())
            .collect::<Vec<_>>(),
    );
    let current_index = player.current_index;
    let external = track.as_ref().is_some_and(|track| track.external);
    let liked = track
        .as_ref()
        .is_some_and(|track| !track.external && user_data.is_liked(&track.key));
    let artist_card = track.as_ref().and_then(|track| {
        track
            .artist_keys
            .iter()
            .find_map(|key| library.artist(key))
            .map(|artist| ArtistCard {
                key: artist.key.clone(),
                name: artist.name.clone(),
                cover: artist.tracks.first().map(|song| {
                    if is_external(&song.key) {
                        CoverKey::Path(song.path.clone())
                    } else {
                        CoverKey::Track(song.key.clone())
                    }
                }),
                song_count: strings::fmt(
                    strings::now_playing_artist_songs(artist.tracks.len() as i64),
                    &[&(artist.tracks.len() as i64)],
                ),
            })
    });
    let credits = track.as_ref().map(|track| {
        let library_track = library.track(&track.key);
        Credits {
            performed_by: track.artist.clone(),
            composer: library_track.and_then(|song| song.composer.clone()),
            album: track.album.clone(),
            year: library_track
                .and_then(|song| song.year)
                .map(|y| y.to_string()),
            genre: library_track.and_then(|song| song.genre.clone()),
        }
    });
    let next = player.next_key.as_deref().map(|key| {
        let song = track_view(key, library);
        NextPreview {
            key: song.key.clone(),
            title: song.title.clone(),
            cover: song.cover,
        }
    });
    let transition = match (&player.transition_at_ms, &player.transition) {
        (Some(at_ms), Some(info))
            if info.from_key == player.current_key.as_deref().unwrap_or_default() =>
        {
            let to_key = info.to_key.clone();
            Some(TransitionIndicator {
                at_ms: *at_ms,
                fraction: if player.duration_ms > 0 {
                    (*at_ms as f32 / player.duration_ms as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                },
                in_progress: player.in_transition,
                smart: info.smart,
                to_title: track_view(&to_key, library).title,
                to_key,
            })
        }
        _ => None,
    };
    let side_by_side = layout.side_by_side();
    let inline_lyric = if side_by_side && !layout.compact() && panel == NowPlayingPanel::UpNext {
        match &lyrics_model.body {
            lyrics::LyricsBody::Synced { lines, active } => {
                let index = usize::try_from(*active).ok();
                Some(
                    index
                        .and_then(|at| lines.get(at))
                        .map_or(String::new(), |line| line.text.clone()),
                )
            }
            _ => None,
        }
    } else {
        None
    };
    let artist_link = track
        .as_ref()
        .and_then(|track| track.artist_keys.first().cloned());
    let current_smart_pick = track
        .as_ref()
        .is_some_and(|track| player.smart_picks.iter().any(|key| key == &track.key));
    let menu = NowPlayingMenu {
        sleep_timer: true,
        equaliser: true,
        track_items: !external,
        like: !external,
        go_to_album: track
            .as_ref()
            .and_then(|track| track.album_key.as_deref())
            .is_some_and(|key| library.album(key).is_some()),
        go_to_artist: track.as_ref().is_some_and(|track| {
            track
                .artist_keys
                .iter()
                .any(|key| library.artist(key).is_some())
        }),
        share: !external,
    };

    NowPlayingModel {
        track,
        is_playing: player.playing,
        position_ms: player.position_ms,
        duration_ms: player.duration_ms,
        elapsed: format_duration(player.position_ms),
        length: format_duration(player.duration_ms),
        context: ContextInfo {
            name: player.context_name.clone(),
            label: context_label(player.context_name.as_deref(), context_kind),
            kind: context_kind,
        },
        shuffle: player.shuffle,
        repeat: player.repeat,
        liked,
        artist_link,
        artist_card,
        credits,
        equaliser: if external {
            None
        } else {
            equaliser_indicator(player.eq_pill)
        },
        transition,
        sleep_timer: SleepTimerState {
            choice: player.sleep.choice,
            label: sleep_choice_label(player.sleep.choice),
            summary: sleep_timer_summary(&player.sleep, player.position_ms),
            set: player.sleep.choice != SleepChoice::Off,
        },
        radio_on: player.radio_on,
        smart_shuffle_on: player.smart_shuffle_on,
        current_smart_pick,
        external,
        next,
        skip_to_index: current_index
            .and_then(|index| (index + 1 < player.keys.len()).then_some(index + 1)),
        tools: ToolsRow {
            shuffle: player.shuffle,
            repeat: player.repeat,
            liked,
            like_enabled: !external,
            queue_enabled: true,
        },
        menu,
        layout,
        panel,
        side_by_side,
        inline_lyric,
        lyrics: lyrics_model,
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use attic_core::{
        lrc::LyricLine,
        models::{Album, Artist, FolderPlaylist, Library, Track},
        sleep_timer::SleepTimerStatus,
    };

    use super::*;
    use crate::services::lyrics::LyricsState;

    fn song(key: &str, title: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 1,
            title: title.to_owned(),
            artist: "Khan Saab".to_owned(),
            artist_keys: vec!["khan".to_owned()],
            album: Some("Dhurandhar".to_owned()),
            album_key: Some("revenge".to_owned()),
            folder: Some("Hindi".to_owned()),
            track_number: Some(1),
            duration_ms: 201_500,
            year: Some(2026),
            date_added_sec: 0,
            genre: Some("Fusion".to_owned()),
            composer: Some("Shashwat".to_owned()),
            path: PathBuf::from("Hindi/song.mp3"),
        }
    }

    fn library() -> Arc<Library> {
        let first = song("k1", "Jaan Se Guzarte Hain");
        let other = song("k2", "Tum Hi Ho");
        Arc::new(Library::new(
            vec![first.clone(), other.clone()],
            vec![
                Album {
                    key: "revenge".into(),
                    name: "Dhurandhar".into(),
                    artist: "Khan Saab".into(),
                    artist_key: Some("khan".into()),
                    tracks: vec![first.clone()],
                    year: Some(2026),
                },
                Album {
                    key: "tum".into(),
                    name: "Tum Hi Ho".into(),
                    artist: "Khan Saab".into(),
                    artist_key: Some("khan".into()),
                    tracks: vec![other.clone()],
                    year: None,
                },
            ],
            vec![Artist {
                key: "khan".into(),
                name: "Khan Saab".into(),
                tracks: vec![first, other],
                albums: vec![],
            }],
            vec![FolderPlaylist {
                name: "Hindi".into(),
                tracks: vec![],
            }],
        ))
    }

    fn player(keys: &[&str]) -> PlayerState {
        PlayerState {
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            current_index: Some(0),
            current_key: keys.first().map(|key| (*key).to_owned()),
            next_key: keys.get(1).map(|key| (*key).to_owned()),
            playing: true,
            duration_ms: 201_500,
            ..PlayerState::default()
        }
    }

    fn user_data() -> UserDataSnapshot {
        UserDataSnapshot {
            liked_keys: vec!["k1".into()],
            liked: ["k1".to_owned()].into_iter().collect(),
            ..UserDataSnapshot::default()
        }
    }

    fn lyrics() -> LyricsSnapshot {
        LyricsSnapshot {
            track_key: Some("k1".into()),
            state: LyricsState::Synced(vec![
                LyricLine {
                    time_ms: 1_000,
                    text: "first".into(),
                },
                LyricLine {
                    time_ms: 5_000,
                    text: "second".into(),
                },
            ]),
            checked: true,
            downloading: false,
        }
    }

    fn build_model() -> NowPlayingModel {
        build(
            &player(&["k1", "k2"]),
            &library(),
            &user_data(),
            &lyrics(),
            WindowLayout::new(1280.0, 800.0),
            NowPlayingPanel::UpNext,
        )
    }

    #[test]
    fn context_kind_matches_the_kotlin_rules() {
        let library = library();
        let track = track_view("k1", &library);
        let kind = |name: Option<&str>, playlists: &[String]| {
            context_kind_of(name, Some(&track), &library, playlists)
        };
        assert_eq!(kind(Some("Radio · Yellow"), &[]), ContextKind::Radio);
        assert_eq!(kind(Some("Favourites"), &[]), ContextKind::Favourites);
        assert_eq!(kind(Some("Liked Songs"), &[]), ContextKind::Favourites);
        assert_eq!(kind(Some("Recently played"), &[]), ContextKind::Other);
        assert_eq!(kind(None, &[]), ContextKind::Other);
        assert_eq!(kind(Some("Dhurandhar"), &[]), ContextKind::Album);
        assert_eq!(kind(Some("Khan Saab"), &[]), ContextKind::Artist);
        assert_eq!(kind(Some("Hindi"), &[]), ContextKind::Folder);
        assert_eq!(kind(Some("Tum Hi Ho"), &[]), ContextKind::Album);
        assert_eq!(
            kind(Some("Road trip"), &["Road trip".to_owned()]),
            ContextKind::Playlist
        );
        assert_eq!(kind(Some("Something else"), &[]), ContextKind::Other);
    }

    #[test]
    fn old_and_new_favourites_names_are_the_same_context() {
        assert!(is_favourites_context(Some("Favourites")));
        assert!(is_favourites_context(Some("Liked Songs")));
        assert!(is_same_context(Some("Liked Songs"), "Favourites"));
        assert!(is_same_context(Some("Hindi"), "Hindi"));
        assert!(!is_same_context(Some("Liked Songs"), "Hindi"));
        assert!(!is_same_context(None, "Favourites"));
        assert_eq!(
            context_label(Some("Radio · Yellow"), ContextKind::Radio),
            "Radio · Yellow"
        );
        assert_eq!(
            context_label(Some("Favourites"), ContextKind::Favourites),
            "Favourites"
        );
        assert_eq!(context_label(None, ContextKind::Other), "Your library");
    }

    #[test]
    fn times_and_sleep_summary_use_androids_words() {
        assert_eq!(format_duration(-1), "0:00");
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65_400), "1:05");
        let off = SleepTimerStatus::default();
        assert_eq!(sleep_timer_summary(&off, 0), None);
        let end = SleepTimerStatus {
            choice: SleepChoice::EndOfSong,
            ends_at_elapsed_ms: None,
        };
        assert_eq!(
            sleep_timer_summary(&end, 0).as_deref(),
            Some("After this song")
        );
        let minutes = SleepTimerStatus {
            choice: SleepChoice::Minutes30,
            ends_at_elapsed_ms: Some(1_800_000),
        };
        assert_eq!(
            sleep_timer_summary(&minutes, 0).as_deref(),
            Some("30 min left")
        );
        assert_eq!(
            sleep_timer_summary(&minutes, 1_799_000).as_deref(),
            Some("Less than a minute left")
        );
        assert_eq!(sleep_choice_label(SleepChoice::Minutes45), "45 minutes");
    }

    #[test]
    fn the_model_carries_the_song_covers_flags_and_next_song() {
        let model = build_model();
        let track = model.track.as_ref().expect("a current song");
        assert_eq!(track.title, "Jaan Se Guzarte Hain");
        assert_eq!(track.artist, "Khan Saab");
        assert_eq!(track.album.as_deref(), Some("Dhurandhar"));
        assert_eq!(track.cover, CoverKey::Track("k1".into()));
        assert_eq!(track.seed, track.cover);
        assert_eq!(model.elapsed, "0:00");
        assert_eq!(model.length, "3:21");
        assert!(model.liked);
        assert!(model.is_playing);
        assert!(model.tools.like_enabled);
        assert_eq!(model.tools.repeat, RepeatMode::Off);
        assert_eq!(model.artist_link.as_deref(), Some("khan"));
        assert_eq!(model.artist_card.as_ref().unwrap().name, "Khan Saab");
        assert_eq!(
            model.artist_card.as_ref().unwrap().song_count,
            "2 songs in your library"
        );
        assert_eq!(
            model.credits.as_ref().unwrap().year.as_deref(),
            Some("2026")
        );
        assert_eq!(model.next.as_ref().unwrap().title, "Tum Hi Ho");
        assert_eq!(model.skip_to_index, Some(1));
        assert_eq!(model.sleep_timer.label, "Off");
        assert!(model.menu.track_items);
        assert!(model.menu.go_to_album);
    }

    #[test]
    fn a_one_off_file_has_no_saved_user_data_or_track_menu() {
        let key = ExternalTrack::new(Path::new("/tmp/Porch Light.mp3")).key;
        let mut state = player(&[&key]);
        state.eq_pill = EqPill::Song;
        let model = build(
            &state,
            &library(),
            &user_data(),
            &LyricsSnapshot::default(),
            WindowLayout::new(1280.0, 800.0),
            NowPlayingPanel::UpNext,
        );
        let track = model.track.as_ref().expect("a current song");
        assert!(track.external);
        assert_eq!(track.title, "Audio file");
        assert_eq!(
            track.cover,
            CoverKey::Path(PathBuf::from("/tmp/Porch Light.mp3"))
        );
        assert_eq!(track.seed, track.cover);
        assert!(model.external);
        assert!(!model.liked);
        assert!(!model.tools.like_enabled);
        assert!(!model.menu.track_items);
        assert!(!model.menu.like);
        assert!(!model.menu.share);
        assert!(model.equaliser.is_none());
    }

    #[test]
    fn the_equaliser_pill_only_shows_a_song_or_album_setting() {
        assert_eq!(equaliser_indicator(EqPill::None), None);
        assert_eq!(equaliser_indicator(EqPill::Default), None);
        let song = equaliser_indicator(EqPill::Song).expect("a song pill");
        assert_eq!(song.label, "This song");
        let album = equaliser_indicator(EqPill::Album).expect("an album pill");
        assert_eq!(album.label, "This album");
    }

    #[test]
    fn the_transition_marks_the_current_song() {
        let mut state = player(&["k1", "k2"]);
        state.duration_ms = 200_000;
        state.position_ms = 60_000;
        state.in_transition = true;
        state.transition_at_ms = Some(180_000);
        state.transition = Some(crate::services::player::TransitionInfo {
            from_key: "k1".into(),
            to_key: "k2".into(),
            plan: attic_audio::TransitionPlan {
                start_in_current_ms: 180_000,
                overlap_ms: 6_000,
                start_in_next_ms: 0,
            },
            smart: true,
        });
        let model = build(
            &state,
            &library(),
            &user_data(),
            &lyrics(),
            WindowLayout::new(1280.0, 800.0),
            NowPlayingPanel::UpNext,
        );
        let mark = model.transition.expect("a planned hand-off");
        assert_eq!(mark.at_ms, 180_000);
        assert!((mark.fraction - 0.9).abs() < 0.0001);
        assert!(mark.in_progress);
        assert!(mark.smart);
        assert_eq!(mark.to_key, "k2");
        assert_eq!(mark.to_title, "Tum Hi Ho");
    }

    #[test]
    fn the_inline_lyric_needs_a_tall_window_and_the_queue_panel() {
        let tall = WindowLayout::new(1600.0, 1000.0);
        let wide_short = WindowLayout::new(1280.0, 800.0);
        let mut state = player(&["k1"]);
        state.position_ms = 2_000;
        let model = build(
            &state,
            &library(),
            &user_data(),
            &lyrics(),
            tall,
            NowPlayingPanel::UpNext,
        );
        assert!(model.side_by_side);
        assert_eq!(model.inline_lyric.as_deref(), Some("first"));
        let short = build(
            &state,
            &library(),
            &user_data(),
            &lyrics(),
            wide_short,
            NowPlayingPanel::UpNext,
        );
        assert_eq!(short.inline_lyric, None);
        let lyrics_panel = build(
            &state,
            &library(),
            &user_data(),
            &lyrics(),
            tall,
            NowPlayingPanel::Lyrics,
        );
        assert_eq!(lyrics_panel.inline_lyric, None);
        let tall_column = build(
            &state,
            &library(),
            &user_data(),
            &lyrics(),
            WindowLayout::new(960.0, 1200.0),
            NowPlayingPanel::UpNext,
        );
        assert!(!tall_column.side_by_side);
        let before_first_line = build(
            &player(&["k1"]),
            &library(),
            &user_data(),
            &lyrics(),
            tall,
            NowPlayingPanel::UpNext,
        );
        assert_eq!(before_first_line.inline_lyric.as_deref(), Some(""));
    }
}
