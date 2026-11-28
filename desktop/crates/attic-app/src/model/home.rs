//! Port of ui/model/HomeModel.kt.
//!
//! Home reads the worker-built [`Feed`] and maps its keys to library tracks. Everything a screen
//! draws is already here: the carousel's captions and covers, the shelves' play contexts, the mix
//! and mood names, the Recap card's copy, and the desktop's scan, empty and folder-problem states.

use std::collections::HashSet;

use attic_core::backup::Interests;
use attic_core::models::{Album, Artist, FolderPlaylist, Library, Track};
use attic_core::strings;
use attic_radio::home_shelves;
use attic_radio::mood_mixes::{self, Mood};
use attic_radio::recap::{Recap, RecapPeriod};
use attic_radio::taste_mixes::{self, Mix};

use crate::services::home::{Feed, local_date_at};
use crate::services::library::{CoverKey, FolderState, ScanStatus};
use crate::services::player::PlayerState;
use crate::services::recap::RecapSnapshot;
use crate::services::user_data::UserDataSnapshot;

use super::shell::{
    EmptyLibrary, FolderProblem, ScanProgress, build_empty_library, build_folder_problem,
    build_scan_progress, grouped,
};

/// The filter's four segments, in the order Home draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeFilter {
    All,
    Albums,
    Artists,
    Folders,
}

impl HomeFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => strings::HOME_FILTER_ALL,
            Self::Albums => strings::HOME_FILTER_ALBUMS,
            Self::Artists => strings::HOME_FILTER_ARTISTS,
            Self::Folders => strings::HOME_FILTER_FOLDERS,
        }
    }
}

/// One song as a Home tile or row draws it. `context_name` is what playing this song reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeTrack {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub cover: CoverKey,
    pub playing: bool,
    pub context_name: String,
}

/// A shelf of songs under one header. An empty `tracks` means the section is hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SongShelf {
    pub title: &'static str,
    pub overline: Option<&'static str>,
    pub context_name: &'static str,
    pub tracks: Vec<HomeTrack>,
}

/// An album or folder in the carousel. `mosaic` holds up to four tracks from different albums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutTile {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub cover: CoverKey,
    pub mosaic: Vec<CoverKey>,
}

/// The favourites pill leads to Liked; the other two lead to an album or a folder playlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Liked,
    Album(ShortcutTile),
    Folder(ShortcutTile),
}

impl Shortcut {
    /// A stable identity for de-duplicating shortcuts.
    pub fn key(&self) -> String {
        match self {
            Self::Liked => "liked".to_owned(),
            Self::Album(tile) => format!("album:{}", tile.key),
            Self::Folder(tile) => format!("folder:{}", tile.key),
        }
    }
}

/// A song in an Instant mixes pill. `now` marks the song the playing radio started from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstantMix {
    pub key: String,
    pub title: String,
    pub cover: CoverKey,
    pub now: bool,
    pub context_name: String,
}

/// A group of songs that sound alike, named so that the name is also its play context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TasteMix {
    pub name: String,
    pub tracks: Vec<HomeTrack>,
    pub mosaic: Vec<CoverKey>,
    pub song_count: String,
}

/// One of today's mood tiles. A mix with fewer than eight songs is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoodTile {
    pub mood: Mood,
    pub name: &'static str,
    pub description: &'static str,
    pub tracks: Vec<HomeTrack>,
    pub mosaic: Vec<CoverKey>,
    pub cover: CoverKey,
    pub song_count: String,
    pub context_name: String,
}

/// An album, artist or folder tile from the sections under All.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionKind {
    Album,
    Artist,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionTile {
    pub kind: CollectionKind,
    pub key: String,
    pub name: String,
    pub subtitle: String,
    pub cover: CoverKey,
    pub mosaic: Vec<CoverKey>,
}

/// The "More from" block: an artist and the albums that belong to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spotlight {
    pub overline: &'static str,
    pub artist_key: String,
    pub artist_name: String,
    pub cover: CoverKey,
    pub albums: Vec<CollectionTile>,
}

/// The Recap card. The title already picks "so far" or "Recap" from the date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecapTeaser {
    pub title: String,
    pub body: String,
    pub minutes: i64,
    pub year: i32,
    pub year_ended: bool,
    pub mosaic: Vec<CoverKey>,
}

/// Everything Home draws for one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct HomeModel {
    pub filter: HomeFilter,
    pub is_empty: bool,
    pub shortcuts: Vec<Shortcut>,
    /// Grouped count for the favourites pill, which shows zero too.
    pub favourite_count: String,
    pub favourite_unit: &'static str,
    pub wrapped: Option<RecapTeaser>,
    pub speed_dial: Vec<InstantMix>,
    pub taste_mixes: Vec<TasteMix>,
    pub moods: Vec<MoodTile>,
    pub ask_for_moods: bool,
    pub recent_tracks: SongShelf,
    pub on_repeat: SongShelf,
    pub not_lately: SongShelf,
    pub newly_added: SongShelf,
    pub start_listening: SongShelf,
    pub folders: Vec<CollectionTile>,
    pub biggest_albums: Vec<CollectionTile>,
    pub biggest_artists: Vec<CollectionTile>,
    pub spotlight: Option<Spotlight>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    /// The song a playing radio started from, if radio is playing.
    pub radio_seed_key: Option<String>,
    /// Set while a folder is missing but the library still has music: Home's first card.
    pub folder_problem: Option<FolderProblem>,
    /// Set in place of the page when no library has been published and a scan runs.
    pub scan: Option<ScanProgress>,
    /// Set in place of the page when the library has no songs.
    pub empty: Option<EmptyLibrary>,
}

/// The snapshots and session values Home reads in one frame.
pub struct HomeInputs<'a> {
    pub library: &'a Library,
    pub feed: &'a Feed,
    pub user_data: &'a UserDataSnapshot,
    pub player: &'a PlayerState,
    pub recap: &'a RecapSnapshot,
    pub interests: &'a Interests,
    pub mood_prompt_dismissed: bool,
    pub filter: HomeFilter,
    /// The song a playing radio started from, from the radio snapshot's published seed.
    pub radio_seed_key: Option<&'a str>,
    /// Local clock in epoch milliseconds, for the Recap card's year and the 24 December wording.
    pub now_ms: i64,
    pub folders: &'a [FolderState],
    pub scan: &'a ScanStatus,
}

const MIN_SHELF: usize = home_shelves::MIN_SONGS;
const SHORTCUT_COUNT: usize = 6;

/// Builds every Home section from the feed and the snapshots. No I/O: covers are keys the screen
/// asks the library service for.
pub fn build_home(inputs: &HomeInputs<'_>) -> HomeModel {
    let library = inputs.library;
    let current_key = inputs.player.current_key.as_deref();
    let is_empty = library.tracks.is_empty();

    let recent: Vec<&Track> = inputs
        .feed
        .recent
        .iter()
        .take(12)
        .filter_map(|key| library.track(key))
        .collect();
    let shortcuts = build_shortcuts(&recent, library);

    let speed_dial = inputs
        .feed
        .speed_dial
        .iter()
        .filter_map(|key| library.track(key))
        .map(|track| {
            let title = track.title.clone();
            InstantMix {
                context_name: strings::fmt(strings::CONTEXT_RADIO, &[&title]),
                key: track.key.clone(),
                title,
                cover: CoverKey::Track(track.key.clone()),
                now: inputs.radio_seed_key == Some(track.key.as_str()),
            }
        })
        .collect();

    let taste_mixes = build_taste_mixes(&inputs.feed.mixes, library);
    let moods = build_moods(inputs.feed, library);
    let ask_for_moods =
        !moods.is_empty() && !inputs.mood_prompt_dismissed && inputs.interests.is_unset();
    let wrapped = build_wrapped(inputs);

    let biggest_albums = biggest_albums(library);
    let biggest_artists = biggest_artists(library);
    let spotlight = biggest_artists.iter().find_map(|artist| {
        library
            .artist(&artist.key)
            .filter(|full| full.albums.len() >= 2)
            .map(|full| Spotlight {
                overline: strings::HOME_MORE_FROM,
                artist_key: full.key.clone(),
                artist_name: full.name.clone(),
                cover: full
                    .tracks
                    .first()
                    .map(|track| CoverKey::Track(track.key.clone()))
                    .unwrap_or_else(|| CoverKey::Album(artist.key.clone())),
                albums: full.albums.iter().map(album_tile).collect(),
            })
    });

    let favourite_count = library
        .tracks
        .iter()
        .filter(|track| inputs.user_data.is_liked(&track.key))
        .count() as i64;
    let scan = if inputs.scan.running && is_empty {
        Some(build_scan_progress(inputs.scan))
    } else {
        None
    };

    HomeModel {
        filter: inputs.filter,
        is_empty,
        shortcuts,
        favourite_count: grouped(favourite_count),
        favourite_unit: strings::home_favourites_unit(favourite_count),
        wrapped,
        speed_dial,
        taste_mixes,
        moods,
        ask_for_moods,
        recent_tracks: shelf(
            strings::HOME_RECENTLY_PLAYED,
            None,
            strings::CONTEXT_RECENTLY_PLAYED,
            &recent,
            current_key,
        ),
        on_repeat: shelf(
            strings::HOME_ON_REPEAT,
            None,
            strings::HOME_ON_REPEAT,
            &keys_tracks(&inputs.feed.shelves.on_repeat, library),
            current_key,
        ),
        not_lately: shelf(
            strings::HOME_NOT_LATELY,
            None,
            strings::HOME_NOT_LATELY,
            &keys_tracks(&inputs.feed.shelves.not_lately, library),
            current_key,
        ),
        newly_added: shelf(
            strings::HOME_NEWLY_ADDED,
            None,
            strings::HOME_NEWLY_ADDED,
            &keys_tracks(&inputs.feed.shelves.newly_added, library),
            current_key,
        ),
        start_listening: shelf(
            strings::HOME_START_LISTENING,
            Some(strings::HOME_START_LISTENING_OVERLINE),
            strings::CONTEXT_START_LISTENING,
            &keys_tracks(&inputs.feed.start_listening, library),
            current_key,
        ),
        folders: library.folders.iter().map(folder_tile).collect(),
        biggest_albums,
        biggest_artists,
        spotlight,
        current_key: inputs.player.current_key.clone(),
        is_playing: inputs.player.playing,
        radio_seed_key: inputs.radio_seed_key.map(str::to_owned),
        folder_problem: build_folder_problem(inputs.folders, library),
        scan,
        empty: if is_empty && !inputs.scan.running {
            Some(build_empty_library(inputs.folders, library))
        } else {
            None
        },
    }
}

/// Maps feed keys to tracks in the feed's order, leaving out songs no longer in the library.
fn keys_tracks<'a>(keys: &[String], library: &'a Library) -> Vec<&'a Track> {
    keys.iter().filter_map(|key| library.track(key)).collect()
}

fn song(track: &Track, context: &str, current_key: Option<&str>) -> HomeTrack {
    HomeTrack {
        key: track.key.clone(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        cover: CoverKey::Track(track.key.clone()),
        playing: current_key == Some(track.key.as_str()),
        context_name: context.to_owned(),
    }
}

/// A shelf below four songs is empty and hides, as `List<Track>.orHidden` does on Android.
fn shelf(
    title: &'static str,
    overline: Option<&'static str>,
    context_name: &'static str,
    tracks: &[&Track],
    current_key: Option<&str>,
) -> SongShelf {
    let tracks = if tracks.len() >= MIN_SHELF {
        tracks
            .iter()
            .map(|track| song(track, context_name, current_key))
            .collect()
    } else {
        Vec::new()
    };
    SongShelf {
        title,
        overline,
        context_name,
        tracks,
    }
}

/// Cover keys from different albums, so a mosaic doesn't show the same picture four times.
fn mosaic(tracks: &[&Track]) -> Vec<CoverKey> {
    let mut seen = HashSet::new();
    tracks
        .iter()
        .filter(|track| seen.insert(track.album_key.clone().unwrap_or_else(|| track.key.clone())))
        .map(|track| CoverKey::Track(track.key.clone()))
        .collect()
}

fn count(n: usize) -> String {
    strings::fmt(strings::song_count(n as i64), &[&grouped(n as i64)])
}

fn album_shortcut(album: &Album) -> ShortcutTile {
    let subtitle = match album.year {
        Some(year) => strings::fmt(strings::HOME_HERO_ALBUM_SUBTITLE, &[&album.artist, &year]),
        None => album.artist.clone(),
    };
    ShortcutTile {
        key: album.key.clone(),
        title: album.name.clone(),
        subtitle,
        cover: CoverKey::Album(album.key.clone()),
        mosaic: Vec::new(),
    }
}

fn folder_shortcut(folder: &FolderPlaylist) -> ShortcutTile {
    ShortcutTile {
        key: folder.name.clone(),
        title: folder.name.clone(),
        subtitle: count(folder.tracks.len()),
        cover: folder
            .tracks
            .first()
            .map(|track| CoverKey::Track(track.key.clone()))
            .unwrap_or_else(|| CoverKey::Path(std::path::PathBuf::from(&folder.name))),
        mosaic: mosaic(&folder.tracks.iter().take(4).collect::<Vec<_>>()),
    }
}

fn album_tile(album: &Album) -> CollectionTile {
    CollectionTile {
        kind: CollectionKind::Album,
        key: album.key.clone(),
        name: album.name.clone(),
        subtitle: album.artist.clone(),
        cover: CoverKey::Album(album.key.clone()),
        mosaic: mosaic(&album.tracks.iter().take(4).collect::<Vec<_>>()),
    }
}

fn folder_tile(folder: &FolderPlaylist) -> CollectionTile {
    let tile = folder_shortcut(folder);
    CollectionTile {
        kind: CollectionKind::Folder,
        key: tile.key,
        name: tile.title,
        subtitle: tile.subtitle,
        cover: tile.cover,
        mosaic: tile.mosaic,
    }
}

fn biggest_albums(library: &Library) -> Vec<CollectionTile> {
    let mut albums: Vec<&Album> = library.albums.iter().collect();
    albums.sort_by_key(|album| std::cmp::Reverse(album.tracks.len()));
    albums.into_iter().take(14).map(album_tile).collect()
}

fn biggest_artists(library: &Library) -> Vec<CollectionTile> {
    let mut artists: Vec<&Artist> = library.artists.iter().collect();
    artists.sort_by_key(|artist| std::cmp::Reverse(artist.tracks.len()));
    artists
        .into_iter()
        .take(14)
        .map(|artist| CollectionTile {
            kind: CollectionKind::Artist,
            key: artist.key.clone(),
            name: artist.name.clone(),
            subtitle: String::new(),
            cover: artist
                .tracks
                .first()
                .map(|track| CoverKey::Track(track.key.clone()))
                .unwrap_or_else(|| CoverKey::Path(std::path::PathBuf::from(&artist.key))),
            mosaic: mosaic(&artist.tracks.iter().take(4).collect::<Vec<_>>()),
        })
        .collect()
}

/// Liked first, then the album or folder of each recent song, then the biggest albums.
fn build_shortcuts(recent: &[&Track], library: &Library) -> Vec<Shortcut> {
    let mut result = vec![Shortcut::Liked];
    let mut seen = HashSet::from(["liked".to_owned()]);
    for track in recent {
        if result.len() >= SHORTCUT_COUNT {
            break;
        }
        let album = track
            .album_key
            .as_deref()
            .and_then(|key| library.album(key));
        let folder = track
            .folder
            .as_deref()
            .and_then(|name| library.folders.iter().find(|folder| folder.name == name));
        let chosen = if album.is_some_and(|album| album.tracks.len() > 1) {
            album.map(album_shortcut).map(Shortcut::Album)
        } else if let Some(folder) = folder {
            Some(Shortcut::Folder(folder_shortcut(folder)))
        } else {
            album.map(album_shortcut).map(Shortcut::Album)
        };
        if let Some(shortcut) = chosen
            && seen.insert(shortcut.key())
        {
            result.push(shortcut);
        }
    }
    for album in library.albums.iter() {
        if result.len() >= SHORTCUT_COUNT {
            break;
        }
        let shortcut = Shortcut::Album(album_shortcut(album));
        if seen.insert(shortcut.key()) {
            result.push(shortcut);
        }
    }
    result
}

fn mix_name(names: &[&str], number: usize) -> String {
    match names.len() {
        0 => strings::fmt(strings::HOME_MIX_NAME_NUMBERED, &[&number]),
        1 => strings::fmt(strings::HOME_MIX_NAME_ONE, &[&names[0]]),
        _ => strings::fmt(strings::HOME_MIX_NAME_TWO, &[&names[0], &names[1]]),
    }
}

/// The day's taste mixes, narrowed to songs still on the computer and named distinctly.
fn build_taste_mixes(mixes: &[Mix], library: &Library) -> Vec<TasteMix> {
    let names = taste_mixes::name_artists(mixes);
    let mut used = HashSet::new();
    mixes
        .iter()
        .enumerate()
        .filter_map(|(index, mix)| {
            let tracks = keys_tracks(&mix.keys, library);
            if tracks.len() < MIN_SHELF {
                return None;
            }
            let artist_names: Vec<&str> = names[index]
                .iter()
                .filter_map(|key| library.artist(key).map(|artist| artist.name.as_str()))
                .collect();
            let mut name = mix_name(&artist_names, index + 1);
            // Two mixes from one artist would read alike; the second takes the numbered name.
            if used.contains(&name) {
                name = mix_name(&[], index + 1);
            }
            used.insert(name.clone());
            Some(TasteMix {
                name: name.clone(),
                song_count: count(tracks.len()),
                tracks: tracks
                    .iter()
                    .map(|track| song(track, &name, None))
                    .collect(),
                mosaic: mosaic(&tracks),
            })
        })
        .collect()
}

/// The day's mood mixes narrowed to the listener's picks, with their names and play contexts.
fn build_moods(feed: &Feed, library: &Library) -> Vec<MoodTile> {
    mood_mixes::for_home(&feed.mood_mixes, &feed.mood_picks)
        .into_iter()
        .filter_map(|mix| {
            let tracks = keys_tracks(&mix.keys, library);
            if tracks.len() < mood_mixes::MIN_SONGS {
                return None;
            }
            let (name, description) = match mix.mood {
                Mood::Chill => (strings::MOOD_CHILL, strings::MOOD_CHILL_BODY),
                Mood::Happy => (strings::MOOD_HAPPY, strings::MOOD_HAPPY_BODY),
                Mood::Energetic => (strings::MOOD_ENERGETIC, strings::MOOD_ENERGETIC_BODY),
                Mood::Focus => (strings::MOOD_FOCUS, strings::MOOD_FOCUS_BODY),
                Mood::Party => (strings::MOOD_PARTY, strings::MOOD_PARTY_BODY),
                Mood::Melancholy => (strings::MOOD_MELANCHOLY, strings::MOOD_MELANCHOLY_BODY),
                Mood::Romantic => (strings::MOOD_ROMANTIC, strings::MOOD_ROMANTIC_BODY),
            };
            let context_name = strings::fmt(strings::MOOD_CONTEXT, &[&name]);
            Some(MoodTile {
                mood: mix.mood,
                name,
                description,
                tracks: tracks
                    .iter()
                    .map(|track| song(track, &context_name, None))
                    .collect(),
                cover: CoverKey::Track(tracks[0].key.clone()),
                mosaic: mosaic(&tracks),
                song_count: count(tracks.len()),
                context_name,
            })
        })
        .collect()
}

/// The card is loaded only while it would be on screen: All, with listening logged and a Recap.
fn build_wrapped(inputs: &HomeInputs<'_>) -> Option<RecapTeaser> {
    if inputs.library.tracks.is_empty()
        || inputs.filter != HomeFilter::All
        || inputs.recap.listen_count <= 0
    {
        return None;
    }
    let recap: &Recap = inputs
        .recap
        .recaps
        .iter()
        .find(|(period, _)| *period == RecapPeriod::Year)
        .map(|(_, recap)| recap)?;
    if recap.is_empty() {
        return None;
    }
    let (year, month, day) = local_date_at(inputs.now_ms);
    let year_ended = month == 12 && day >= 24;
    let title = strings::fmt(
        if year_ended {
            strings::HOME_RECAP_TITLE_YEAR
        } else {
            strings::HOME_RECAP_TITLE_SO_FAR
        },
        &[&year],
    );
    let minutes = recap.minutes();
    let mosaic = recap
        .top_songs
        .iter()
        .filter_map(|song: &attic_radio::recap::RankedSong| inputs.library.track(&song.key))
        .map(|track| CoverKey::Track(track.key.clone()))
        .collect();
    Some(RecapTeaser {
        title,
        body: strings::fmt(strings::HOME_RECAP_BODY, &[&grouped(minutes)]),
        minutes,
        year,
        year_ended,
        mosaic,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::RawTrack;
    use attic_core::library_builder;
    use attic_radio::recap::{RankedSong, Recap};

    use crate::services::home::{epoch_day_of, local_midnight_of_day};
    use crate::services::library::{ScanPhase, ScanStatus};

    use super::*;

    fn raw(id: i64, folder: &str, album: Option<&str>, artist: &str) -> RawTrack {
        let name = format!("{:02} Song.mp3", id);
        RawTrack {
            media_id: id,
            display_name: name.clone(),
            relative_path: format!("Music/{folder}/{name}"),
            title: Some(format!("{:02} Song", id)),
            artist: Some(artist.to_owned()),
            album: album.map(str::to_owned),
            cd_track_number: Some(id.to_string()),
            duration_ms: 180_000,
            year: album.map(|_| 2025),
            date_added_sec: 1_700_000_000,
            volume: RawTrack::PRIMARY_VOLUME.to_owned(),
            album_artist: None,
            composer: None,
            genre: None,
            path: PathBuf::from(format!("/music/{folder}/{name}")),
            modified_sec: 1_700_000_000,
            size_bytes: 1_000,
        }
    }

    /// Five songs by one artist across two albums, five by another, and four in a folder playlist.
    fn library() -> Library {
        let mut rows = Vec::new();
        for id in 1..=3 {
            rows.push(raw(
                id,
                "Mira Okafor",
                Some("Paper Lanterns"),
                "Mira Okafor",
            ));
        }
        for id in 4..=5 {
            rows.push(raw(id, "Mira Okafor", Some("Glasshouse"), "Mira Okafor"));
        }
        for id in 6..=10 {
            rows.push(raw(id, "Kavya Raman", Some("Blue Hour"), "Kavya Raman"));
        }
        for id in 11..=14 {
            rows.push(raw(id, "Bollywood/Bollywood Hits", None, "Arijit Singh"));
        }
        library_builder::build(&rows, Some("Music"))
    }

    fn recap(minutes: i64) -> RecapSnapshot {
        RecapSnapshot {
            recaps: vec![(
                RecapPeriod::Year,
                Recap {
                    listened_ms: minutes * 60_000,
                    plays: 4,
                    song_count: 2,
                    artist_count: 1,
                    top_songs: Vec::new(),
                    top_artists: Vec::new(),
                    languages: Vec::new(),
                    hours: [0; 24],
                    days_listened: 1,
                    longest_streak: 1,
                    biggest_day: None,
                    on_repeat: None,
                    discoveries: 0,
                    radio_share: 0.0,
                    first_listen: None,
                    logged_since: None,
                },
            )],
            listen_count: 4,
            day: 0,
        }
    }

    struct Fixture {
        lib: Library,
        feed: Feed,
        user: UserDataSnapshot,
        player: PlayerState,
        snapshot: RecapSnapshot,
        interests: Interests,
        folders: Vec<crate::services::library::FolderState>,
        scan: ScanStatus,
        now_ms: i64,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                lib: library(),
                feed: Feed::default(),
                user: UserDataSnapshot::default(),
                player: PlayerState::default(),
                snapshot: recap(18_420),
                interests: Interests::default(),
                folders: Vec::new(),
                scan: ScanStatus {
                    phase: ScanPhase::Done,
                    done: true,
                    ..ScanStatus::default()
                },
                now_ms: local_midnight_of_day(epoch_day_of(2026, 6, 1)),
            }
        }

        fn build(&self) -> HomeModel {
            build_home(&HomeInputs {
                library: &self.lib,
                feed: &self.feed,
                user_data: &self.user,
                player: &self.player,
                recap: &self.snapshot,
                interests: &self.interests,
                mood_prompt_dismissed: false,
                filter: HomeFilter::All,
                radio_seed_key: None,
                now_ms: self.now_ms,
                folders: &self.folders,
                scan: &self.scan,
            })
        }
    }

    #[test]
    fn shelves_map_feed_keys_in_order_and_hide_below_four() {
        let mut fixture = Fixture::new();
        let keys: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(5)
            .map(|t| t.key.clone())
            .collect();
        fixture.feed.shelves.on_repeat = keys[..4].to_vec();
        fixture.feed.shelves.not_lately = keys[..3].to_vec();
        fixture.feed.shelves.newly_added = keys[..5].to_vec();
        fixture.player.current_key = Some(keys[2].clone());

        let model = fixture.build();
        assert_eq!(model.on_repeat.tracks.len(), 4);
        assert_eq!(model.on_repeat.tracks[0].key, keys[0]);
        assert_eq!(model.on_repeat.context_name, strings::HOME_ON_REPEAT);
        assert!(model.on_repeat.tracks[2].playing);
        assert!(model.not_lately.tracks.is_empty());
        assert_eq!(model.newly_added.tracks.len(), 5);
        assert_eq!(model.newly_added.title, strings::HOME_NEWLY_ADDED);
    }

    #[test]
    fn shortcuts_start_with_liked_then_recent_places_then_biggest_albums() {
        let mut fixture = Fixture::new();
        let recent: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(3)
            .map(|t| t.key.clone())
            .collect();
        fixture.feed.recent = recent.clone();
        fixture.user.liked.insert(recent[0].clone());
        fixture.user.liked.insert(fixture.lib.tracks[9].key.clone());

        let model = fixture.build();
        assert!(matches!(model.shortcuts.first(), Some(Shortcut::Liked)));
        assert!(matches!(model.shortcuts.get(1), Some(Shortcut::Album(_))));
        assert_eq!(model.shortcuts.len(), 5);
        assert!(model.shortcuts.len() <= SHORTCUT_COUNT);
        assert_eq!(model.favourite_count, "2");
        assert_eq!(model.favourite_unit, "songs");
        assert!(matches!(model.shortcuts.last(), Some(Shortcut::Album(_))));
    }

    #[test]
    fn mixes_are_named_from_artists_and_drop_small_or_missing_songs() {
        let mut fixture = Fixture::new();
        let first: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(4)
            .map(|t| t.key.clone())
            .collect();
        let second: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .skip(5)
            .take(4)
            .map(|t| t.key.clone())
            .collect();
        let artist = fixture
            .lib
            .artists
            .iter()
            .find(|artist| artist.name == "Mira Okafor")
            .expect("the fixture has a Mira Okafor artist")
            .key
            .clone();
        fixture.feed.mixes = vec![
            Mix {
                keys: first.clone(),
                artist_keys: vec![artist.clone()],
            },
            Mix {
                keys: second.clone(),
                artist_keys: vec![artist],
            },
            Mix {
                keys: vec!["gone".to_owned()],
                artist_keys: Vec::new(),
            },
        ];

        let model = fixture.build();
        assert_eq!(model.taste_mixes.len(), 2);
        assert_eq!(model.taste_mixes[0].name, "Mix: Mira Okafor and more");
        assert_eq!(model.taste_mixes[1].name, "Mix 2");
        assert_eq!(model.taste_mixes[0].song_count, "4 songs");
        assert_eq!(
            model.taste_mixes[0].tracks[0].context_name,
            model.taste_mixes[0].name
        );
    }

    #[test]
    fn moods_follow_picks_and_the_prompt_only_shows_when_unset() {
        let mut fixture = Fixture::new();
        let keys: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(8)
            .map(|t| t.key.clone())
            .collect();
        fixture.feed.mood_picks.moods = vec![Mood::Chill, Mood::Party];
        fixture.feed.mood_mixes = vec![
            attic_radio::mood_mixes::Mix {
                mood: Mood::Party,
                keys: keys[..3].to_vec(),
            },
            attic_radio::mood_mixes::Mix {
                mood: Mood::Chill,
                keys: keys.clone(),
            },
        ];

        let model = fixture.build();
        assert_eq!(model.moods.len(), 1);
        assert_eq!(model.moods[0].name, strings::MOOD_CHILL);
        assert_eq!(model.moods[0].context_name, "Chill mood mix");
        assert_eq!(model.moods[0].song_count, "8 songs");
        assert!(model.ask_for_moods);

        fixture.interests.updated_at = 1;
        assert!(!fixture.build().ask_for_moods);
    }

    #[test]
    fn the_recap_card_words_itself_from_the_date() {
        let mut fixture = Fixture::new();
        let keys: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(2)
            .map(|t| t.key.clone())
            .collect();
        if let Some((_, value)) = fixture.snapshot.recaps.first_mut() {
            value.top_songs = keys
                .iter()
                .map(|key| RankedSong {
                    key: key.clone(),
                    plays: 2,
                    listened_ms: 0,
                })
                .collect();
        }

        let so_far = fixture.build().wrapped.expect("the card should show");
        assert_eq!(so_far.title, "Your 2026 so far");
        assert_eq!(
            so_far.body,
            "18,420 minutes. See your top songs and cards to share."
        );
        assert_eq!(so_far.mosaic.len(), 2);

        fixture.now_ms = local_midnight_of_day(epoch_day_of(2026, 12, 24));
        let year = fixture.build().wrapped.expect("the card should show");
        assert_eq!(year.title, "Your 2026 Recap");
        assert!(year.year_ended);
    }

    #[test]
    fn instant_mixes_mark_the_radio_seed_and_start_listening_has_a_context() {
        let mut fixture = Fixture::new();
        let keys: Vec<String> = fixture
            .lib
            .tracks
            .iter()
            .take(4)
            .map(|t| t.key.clone())
            .collect();
        fixture.feed.speed_dial = keys.clone();
        fixture.feed.start_listening = keys.clone();

        let model = build_home(&HomeInputs {
            library: &fixture.lib,
            feed: &fixture.feed,
            user_data: &fixture.user,
            player: &fixture.player,
            recap: &fixture.snapshot,
            interests: &fixture.interests,
            mood_prompt_dismissed: false,
            filter: HomeFilter::All,
            radio_seed_key: Some(keys[1].as_str()),
            now_ms: fixture.now_ms,
            folders: &fixture.folders,
            scan: &fixture.scan,
        });
        assert_eq!(model.speed_dial.len(), 4);
        assert!(model.speed_dial[1].now);
        assert!(!model.speed_dial[0].now);
        assert_eq!(model.radio_seed_key.as_deref(), Some(keys[1].as_str()));
        assert_eq!(model.speed_dial[0].context_name, "Radio · Song");
        assert_eq!(
            model.start_listening.context_name,
            strings::CONTEXT_START_LISTENING
        );
        assert_eq!(model.start_listening.tracks.len(), 4);
    }

    #[test]
    fn sections_and_states_follow_the_library_and_scan() {
        let mut fixture = Fixture::new();
        let model = fixture.build();
        assert_eq!(model.folders.len(), 1);
        assert_eq!(model.folders[0].name, "Bollywood");
        assert_eq!(model.folders[0].subtitle, "4 songs");
        assert_eq!(model.biggest_albums.len(), 4);
        assert_eq!(model.biggest_artists.len(), 3);
        assert!(model.spotlight.is_some());
        assert!(model.empty.is_none() && model.scan.is_none());
        assert_eq!(model.current_key, None);
        assert!(!model.is_playing);

        fixture.lib = Library::default();
        fixture.scan = ScanStatus {
            running: true,
            phase: ScanPhase::Listing,
            ..ScanStatus::default()
        };
        let scanning = fixture.build();
        assert!(scanning.scan.is_some() && scanning.empty.is_none());
        assert_eq!(
            scanning.scan.as_ref().expect("scan").title,
            strings::ONBOARDING_SCANNING
        );

        fixture.scan.running = false;
        let empty = fixture.build();
        assert!(empty.empty.is_some() && empty.scan.is_none());
        assert_eq!(
            empty.empty.as_ref().expect("empty").title,
            strings::DESKTOP_EMPTY_NO_FOLDERS_TITLE
        );
    }

    #[test]
    fn a_missing_folder_with_music_shows_as_a_card() {
        let mut fixture = Fixture::new();
        fixture.folders.push(crate::services::library::FolderState {
            path: PathBuf::from("/music/Hindi"),
            volume: String::new(),
            missing: true,
            denied: false,
            songs: 0,
        });
        let model = fixture.build();
        let card = model.folder_problem.expect("a card for the missing folder");
        assert_eq!(card.title, "Can't find Hindi");
        assert_eq!(model.empty, None);
    }

    #[test]
    fn filter_labels_come_from_the_shared_strings() {
        assert_eq!(HomeFilter::All.label(), strings::HOME_FILTER_ALL);
        assert_eq!(HomeFilter::Albums.label(), strings::HOME_FILTER_ALBUMS);
        assert_eq!(HomeFilter::Artists.label(), strings::HOME_FILTER_ARTISTS);
        assert_eq!(HomeFilter::Folders.label(), strings::HOME_FILTER_FOLDERS);
    }
}
