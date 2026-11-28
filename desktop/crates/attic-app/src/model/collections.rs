//! Port of ui/model/CollectionModels.kt (Album, Artist, Playlist, Folder, Favourites, Genre).
//!
//! A collection's model holds the header texts, the rows and the keys an action needs. Playback and
//! dialogs stay with the app; this file only describes them.

use std::collections::HashSet;

use attic_core::{
    Album, Library, Track,
    genres::Genre,
    smart_shuffle,
    strings::{self, CONTEXT_FAVOURITES},
};

use crate::{
    route::Route,
    services::{
        library::CoverKey,
        player::{PlayerState, RadioSeed},
        user_data::UserDataSnapshot,
    },
};

/// How many of an artist's songs are listed under Top songs.
pub const POPULAR_COUNT: usize = 5;

/// A queue saved before Favourites was renamed still plays under this name.
const OLD_FAVOURITES_CONTEXT: &str = "Liked Songs";

/// What a song row shows at its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SongLead {
    /// An album's track number, without the disc prefix.
    Number(u32),
    /// A rank under Top songs, followed by a cover.
    RankedCover(usize),
    Cover,
}

/// One song in a collection's play order. `index` is where it sits in the model's `context_keys`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionSong {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub index: usize,
    pub cover: Option<CoverKey>,
    pub lead: SongLead,
    pub current: bool,
    pub playing: bool,
    /// Tooltip for the row's more button.
    pub more_cd: String,
}

/// The art in a collection's header card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectionArt {
    Cover(Option<CoverKey>),
    Artist(Option<CoverKey>),
    Mosaic(Vec<CoverKey>),
    Favourites,
}

/// The artist link under an album's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionByline {
    pub name: String,
    pub cover: Option<CoverKey>,
    /// Set when the artist is in the library, so the byline can be opened.
    pub open_artist_key: Option<String>,
}

/// Every text and cover key the header card draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectionHeader {
    pub title: String,
    pub byline: Option<CollectionByline>,
    pub meta: Vec<String>,
    /// "8 songs, 30 min", also repeated under an album's or artist's list.
    pub summary: String,
    pub art: CollectionArt,
    /// The cover whose colours the card takes, or `None` for Favourites.
    pub cover_seed: Option<CoverKey>,
}

/// The shared play controls. `keys` and `context_name` are what a play action needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayControls {
    pub context_name: String,
    pub keys: Vec<String>,
    /// False for an empty collection; the buttons are drawn disabled.
    pub enabled: bool,
    /// Shuffle is on and this collection is what is playing.
    pub shuffle_on: bool,
    /// This collection is what is playing, and it is playing.
    pub is_playing: bool,
    /// `None` where smart shuffle is not offered: only playlists and Favourites have it.
    pub smart_shuffle: Option<bool>,
    /// How many songs radio would add, from `SmartShuffle.pickCount`.
    pub smart_pick_count: usize,
    pub play_label: &'static str,
    pub pause_label: &'static str,
    /// Tooltip for the shuffle button.
    pub shuffle_cd: String,
    pub add_to_playlist_cd: String,
    pub smart_shuffle_label: &'static str,
}

/// Which missing collection is on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoneKind {
    Album,
    Artist,
    Playlist,
}

/// The missing-collection state's texts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoneState {
    pub kind: GoneKind,
    pub title: &'static str,
    pub body: &'static str,
    pub back: &'static str,
}

/// Whether the page has a collection to draw. Genres can still be loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectionState {
    Ready,
    Loading,
    Gone(GoneState),
}

/// The empty state under an empty playlist or Favourites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyState {
    pub title: &'static str,
    pub body: &'static str,
}

/// An album tile on an artist's or genre's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumTile {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<CoverKey>,
    pub destination: Route,
}

/// The radio action on a genre's card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadioInfo {
    pub seed: RadioSeed,
    pub context_name: String,
    pub cd: String,
    pub unanalysed_message: &'static str,
}

/// An album's page.
#[derive(Clone, Debug, PartialEq)]
pub struct AlbumModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    /// The count line repeated under the songs.
    pub footer: String,
}

/// An artist's page: five ranked songs, album tiles, then the rest.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtistModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    /// How many leading rows are ranked covers under Top songs.
    pub top_count: usize,
    pub albums: Vec<AlbumTile>,
    pub current_key: Option<String>,
    pub is_playing: bool,
}

/// Dialogs and the reorder mode a playlist screen can be in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistView {
    pub reordering: bool,
    pub overflow_open: bool,
    pub renaming: bool,
    pub confirming_delete: bool,
    pub adding: bool,
}

/// A user playlist's page. `playlist_id` is `None` once it has been deleted.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    pub view: PlaylistView,
    pub playlist_id: Option<i64>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    pub empty: Option<EmptyState>,
    pub can_reorder: bool,
    pub can_rename: bool,
    pub can_delete: bool,
    pub rename_title: &'static str,
    pub delete_title: String,
    pub name_label: &'static str,
    pub add_songs_title: &'static str,
    pub reorder_title: &'static str,
    /// "Long drive, 25 songs" above the reorder list.
    pub reorder_label: String,
    pub reorder_done_cd: &'static str,
    pub add_songs_cd: &'static str,
    pub reorder_cd: &'static str,
    pub options_cd: &'static str,
}

/// A folder playlist's page. There are no edit tools, menu or smart shuffle here.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    pub current_key: Option<String>,
    pub is_playing: bool,
}

/// The Favourites page, with smart shuffle behind a more button.
#[derive(Clone, Debug, PartialEq)]
pub struct LikedModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    pub overflow_open: bool,
    /// The more button is only shown with songs.
    pub menu_available: bool,
    pub options_cd: &'static str,
    pub empty: Option<EmptyState>,
}

/// A genre's page, gathered from tags and analysis across the library.
#[derive(Clone, Debug, PartialEq)]
pub struct GenreModel {
    pub state: CollectionState,
    pub header: CollectionHeader,
    pub controls: PlayControls,
    pub songs: Vec<CollectionSong>,
    pub albums: Vec<AlbumTile>,
    pub radio: Option<RadioInfo>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    pub add_to_playlist_cd: String,
    pub albums_header: &'static str,
    pub songs_header: &'static str,
}

/// Writes a count with digit grouping, as Android's `NumberFormat.getIntegerInstance` does.
pub fn group_number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// "6 songs, 26 min", "14 songs, 1 hr 13 min". Minutes are rounded down as Android does.
pub fn songs_and_duration(tracks: &[Track]) -> String {
    let count = strings::fmt(
        strings::song_count(tracks.len() as i64),
        &[&group_number(tracks.len())],
    );
    let minutes = tracks.iter().map(|track| track.duration_ms).sum::<i64>() / 60_000;
    let length = if minutes >= 60 {
        strings::fmt(
            strings::DURATION_HOURS_MINUTES,
            &[&(minutes / 60), &(minutes % 60)],
        )
    } else {
        strings::fmt(strings::DURATION_MINUTES, &[&minutes])
    };
    strings::fmt(strings::SONGS_AND_DURATION, &[&count, &length])
}

/// The cover key for one song, used wherever Android used its media id.
pub fn cover_key(track: &Track) -> CoverKey {
    CoverKey::Track(track.key.clone())
}

/// Covers from different albums, so a mosaic doesn't show the same picture four times.
pub fn mosaic_keys(tracks: &[Track]) -> Vec<CoverKey> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for track in tracks {
        let key = match &track.album_key {
            Some(album) => CoverKey::Album(album.clone()),
            None => CoverKey::Track(track.key.clone()),
        };
        if seen.insert(key.clone()) {
            out.push(key);
        }
    }
    out
}

/// Favourites played under either of the two names still count as the same collection.
pub fn is_same_context(playing: Option<&str>, name: &str) -> bool {
    match playing {
        Some(value) => {
            value == name || (is_favourites_context(value) && is_favourites_context(name))
        }
        None => false,
    }
}

fn is_favourites_context(name: &str) -> bool {
    name == CONTEXT_FAVOURITES || name == OLD_FAVOURITES_CONTEXT
}

fn play_controls(
    tracks: &[Track],
    player: &PlayerState,
    context_name: String,
    offers_smart: bool,
) -> PlayControls {
    let keys: Vec<String> = tracks.iter().map(|track| track.key.clone()).collect();
    let current = player.current_key.as_deref();
    let current_in = current.is_some_and(|key| {
        keys.iter().any(|own| own == key) || player.smart_picks.iter().any(|pick| pick == key)
    });
    let this_context = is_same_context(player.context_name.as_deref(), &context_name) && current_in;
    PlayControls {
        keys,
        enabled: !tracks.is_empty(),
        shuffle_on: player.shuffle && this_context,
        is_playing: this_context && player.playing,
        smart_shuffle: offers_smart.then_some(this_context && !player.smart_picks.is_empty()),
        smart_pick_count: smart_shuffle::pick_count(tracks.len()),
        play_label: strings::PLAY,
        pause_label: strings::PAUSE,
        shuffle_cd: strings::fmt(strings::COLLECTION_SHUFFLE_CD, &[&context_name]),
        add_to_playlist_cd: strings::fmt(strings::COLLECTION_ADD_TO_PLAYLIST_CD, &[&context_name]),
        smart_shuffle_label: strings::COLLECTION_SMART_SHUFFLE,
        context_name,
    }
}

pub(crate) fn song_rows<F>(tracks: &[Track], player: &PlayerState, lead: F) -> Vec<CollectionSong>
where
    F: Fn(&Track, usize) -> SongLead,
{
    tracks
        .iter()
        .enumerate()
        .map(|(index, track)| CollectionSong {
            key: track.key.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            index,
            cover: Some(cover_key(track)),
            lead: lead(track, index),
            current: player.current_key.as_deref() == Some(track.key.as_str()),
            playing: player.playing,
            more_cd: strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&track.title]),
        })
        .collect()
}

fn cover_rows(tracks: &[Track], player: &PlayerState) -> Vec<CollectionSong> {
    song_rows(tracks, player, |_, _| SongLead::Cover)
}

fn gone(kind: GoneKind) -> GoneState {
    let title = match kind {
        GoneKind::Album => strings::COLLECTION_ALBUM_GONE,
        GoneKind::Artist => strings::COLLECTION_ARTIST_GONE,
        GoneKind::Playlist => strings::COLLECTION_PLAYLIST_GONE,
    };
    GoneState {
        kind,
        title,
        body: strings::DESKTOP_COLLECTION_GONE_BODY,
        back: strings::BACK,
    }
}

fn album_kind(album: &Album) -> &'static str {
    if album.tracks.len() == 1 {
        strings::ALBUM_KIND_SINGLE
    } else {
        strings::ALBUM_KIND_ALBUM
    }
}

fn album_meta(album: &Album) -> String {
    match album.year {
        Some(year) => strings::fmt(strings::ALBUM_KIND_YEAR, &[&album_kind(album), &year]),
        None => album_kind(album).to_string(),
    }
}

fn artist_album_tile(album: &Album) -> AlbumTile {
    let subtitle = match album.year {
        Some(year) => strings::fmt(
            strings::ARTIST_ALBUM_YEAR_KIND,
            &[&year, &album_kind(album)],
        ),
        None => album_kind(album).to_string(),
    };
    AlbumTile {
        key: album.key.clone(),
        title: album.name.clone(),
        subtitle,
        cover: album.tracks.first().map(cover_key),
        destination: Route::Album(album.key.clone()),
    }
}

fn genre_album_tile(album: &Album) -> AlbumTile {
    AlbumTile {
        key: album.key.clone(),
        title: album.name.clone(),
        subtitle: album.artist.clone(),
        cover: album.tracks.first().map(cover_key),
        destination: Route::Album(album.key.clone()),
    }
}

fn empty_header(title: String) -> CollectionHeader {
    CollectionHeader {
        title,
        byline: None,
        meta: Vec::new(),
        summary: String::new(),
        art: CollectionArt::Favourites,
        cover_seed: None,
    }
}

/// Builds the Album page. `key` is an album key; an unknown key gives the gone state.
pub fn build_album(library: &Library, player: &PlayerState, key: &str) -> AlbumModel {
    let Some(index) = library.album_by_key.get(key).copied() else {
        return AlbumModel {
            state: CollectionState::Gone(gone(GoneKind::Album)),
            header: empty_header(String::new()),
            controls: play_controls(&[], player, String::new(), false),
            songs: Vec::new(),
            current_key: player.current_key.clone(),
            is_playing: player.playing,
            footer: String::new(),
        };
    };
    let album = &library.albums[index];
    let tracks = &album.tracks;
    let first = tracks.first();
    let seed = first.map(cover_key);
    let artist = album
        .artist_key
        .as_ref()
        .and_then(|key| library.artist(key));
    let header = CollectionHeader {
        title: album.name.clone(),
        byline: Some(CollectionByline {
            name: album.artist.clone(),
            cover: artist
                .and_then(|artist| artist.tracks.first())
                .or(first)
                .map(cover_key),
            open_artist_key: artist.map(|artist| artist.key.clone()),
        }),
        meta: vec![album_meta(album), songs_and_duration(tracks)],
        summary: songs_and_duration(tracks),
        art: CollectionArt::Cover(seed.clone()),
        cover_seed: seed,
    };
    let summary = header.summary.clone();
    AlbumModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(tracks, player, album.name.clone(), false),
        songs: song_rows(tracks, player, |track, index| match track.track_number {
            Some(number) if number % 1000 > 0 => SongLead::Number((number % 1000) as u32),
            _ => SongLead::Number(index as u32 + 1),
        }),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        footer: summary,
    }
}

/// Builds the Artist page. Recent plays rank Top songs; the rest follow in library order.
pub fn build_artist(
    library: &Library,
    recent_keys: &[String],
    player: &PlayerState,
    key: &str,
) -> ArtistModel {
    let Some(index) = library.artist_by_key.get(key).copied() else {
        return ArtistModel {
            state: CollectionState::Gone(gone(GoneKind::Artist)),
            header: empty_header(String::new()),
            controls: play_controls(&[], player, String::new(), false),
            songs: Vec::new(),
            top_count: 0,
            albums: Vec::new(),
            current_key: player.current_key.clone(),
            is_playing: player.playing,
        };
    };
    let artist = &library.artists[index];
    let seed = artist.tracks.first().map(cover_key);
    let summary = songs_and_duration(&artist.tracks);
    let header = CollectionHeader {
        title: artist.name.clone(),
        byline: None,
        meta: vec![summary.clone()],
        summary,
        art: CollectionArt::Artist(seed.clone()),
        cover_seed: seed,
    };
    let rank: std::collections::HashMap<&str, usize> = recent_keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key.as_str(), index))
        .collect();
    let mut ranked = artist.tracks.clone();
    ranked.sort_by_key(|track| rank.get(track.key.as_str()).copied().unwrap_or(usize::MAX));
    ArtistModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(&ranked, player, artist.name.clone(), false),
        songs: song_rows(&ranked, player, |_track, index| {
            if index < POPULAR_COUNT {
                SongLead::RankedCover(index + 1)
            } else {
                SongLead::Cover
            }
        }),
        top_count: ranked.len().min(POPULAR_COUNT),
        albums: artist.albums.iter().map(artist_album_tile).collect(),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
    }
}

/// Builds a user playlist's page. Missing files are left out; the saved order is kept.
pub fn build_playlist(
    library: &Library,
    user_data: &UserDataSnapshot,
    player: &PlayerState,
    view: &PlaylistView,
    id: i64,
) -> PlaylistModel {
    let Some(playlist) = user_data.playlist(id) else {
        return PlaylistModel {
            state: CollectionState::Gone(gone(GoneKind::Playlist)),
            header: empty_header(String::new()),
            controls: play_controls(&[], player, String::new(), true),
            songs: Vec::new(),
            view: view.clone(),
            playlist_id: None,
            current_key: player.current_key.clone(),
            is_playing: player.playing,
            empty: None,
            can_reorder: false,
            can_rename: false,
            can_delete: false,
            rename_title: strings::DIALOG_RENAME_PLAYLIST_TITLE,
            delete_title: String::new(),
            name_label: strings::DIALOG_PLAYLIST_NAME_LABEL,
            add_songs_title: strings::ADD_SONGS_TITLE,
            reorder_title: strings::PLAYLIST_REORDER_CD,
            reorder_label: String::new(),
            reorder_done_cd: strings::PLAYLIST_REORDER_DONE_CD,
            add_songs_cd: strings::PLAYLIST_ADD_SONGS_CD,
            reorder_cd: strings::PLAYLIST_REORDER_CD,
            options_cd: strings::COLLECTION_OPTIONS_CD,
        };
    };
    let tracks: Vec<Track> = playlist
        .track_keys
        .iter()
        .filter_map(|key| library.track(key).cloned())
        .collect();
    let seed = tracks.first().map(cover_key);
    let summary = songs_and_duration(&tracks);
    let header = CollectionHeader {
        title: playlist.name.clone(),
        byline: None,
        meta: vec![summary.clone()],
        summary,
        art: CollectionArt::Mosaic(mosaic_keys(&tracks)),
        cover_seed: seed,
    };
    PlaylistModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(&tracks, player, playlist.name.clone(), true),
        songs: cover_rows(&tracks, player),
        view: view.clone(),
        playlist_id: Some(playlist.id),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        empty: tracks.is_empty().then_some(EmptyState {
            title: strings::PLAYLIST_EMPTY_TITLE,
            body: strings::DESKTOP_PLAYLIST_EMPTY_BODY,
        }),
        can_reorder: tracks.len() > 1,
        can_rename: true,
        can_delete: true,
        rename_title: strings::DIALOG_RENAME_PLAYLIST_TITLE,
        delete_title: strings::fmt(strings::DIALOG_DELETE_PLAYLIST_TITLE, &[&playlist.name]),
        name_label: strings::DIALOG_PLAYLIST_NAME_LABEL,
        add_songs_title: strings::ADD_SONGS_TITLE,
        reorder_title: strings::PLAYLIST_REORDER_CD,
        reorder_label: strings::fmt(
            strings::ADD_SONGS_SUBTITLE,
            &[
                &playlist.name,
                &strings::fmt(
                    strings::song_count(tracks.len() as i64),
                    &[&group_number(tracks.len())],
                ),
            ],
        ),
        reorder_done_cd: strings::PLAYLIST_REORDER_DONE_CD,
        add_songs_cd: strings::PLAYLIST_ADD_SONGS_CD,
        reorder_cd: strings::PLAYLIST_REORDER_CD,
        options_cd: strings::COLLECTION_OPTIONS_CD,
    }
}

/// Builds a read-only folder playlist's page.
pub fn build_folder(library: &Library, player: &PlayerState, name: &str) -> FolderModel {
    let Some(folder) = library.folders.iter().find(|folder| folder.name == name) else {
        return FolderModel {
            state: CollectionState::Gone(gone(GoneKind::Playlist)),
            header: empty_header(String::new()),
            controls: play_controls(&[], player, String::new(), false),
            songs: Vec::new(),
            current_key: player.current_key.clone(),
            is_playing: player.playing,
        };
    };
    let seed = folder.tracks.first().map(cover_key);
    let summary = songs_and_duration(&folder.tracks);
    let header = CollectionHeader {
        title: folder.name.clone(),
        byline: None,
        meta: vec![
            strings::DESKTOP_FOLDER_SUBTITLE.to_string(),
            summary.clone(),
        ],
        summary,
        art: CollectionArt::Mosaic(mosaic_keys(&folder.tracks)),
        cover_seed: seed,
    };
    FolderModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(&folder.tracks, player, folder.name.clone(), false),
        songs: cover_rows(&folder.tracks, player),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
    }
}

/// Builds Favourites. Liked keys whose files are missing are kept out of the list.
pub fn build_liked(
    library: &Library,
    user_data: &UserDataSnapshot,
    player: &PlayerState,
    overflow_open: bool,
) -> LikedModel {
    let tracks: Vec<Track> = user_data
        .liked_keys
        .iter()
        .filter_map(|key| library.track(key).cloned())
        .collect();
    let summary = songs_and_duration(&tracks);
    let header = CollectionHeader {
        title: strings::FAVOURITES.to_string(),
        byline: None,
        meta: vec![summary.clone()],
        summary,
        art: CollectionArt::Favourites,
        cover_seed: None,
    };
    LikedModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(&tracks, player, CONTEXT_FAVOURITES.to_string(), true),
        songs: cover_rows(&tracks, player),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        overflow_open,
        menu_available: !tracks.is_empty(),
        options_cd: strings::FAVOURITES_OPTIONS_CD,
        empty: tracks.is_empty().then_some(EmptyState {
            title: strings::FAVOURITES_EMPTY_TITLE,
            body: strings::DESKTOP_FAVOURITES_EMPTY_BODY,
        }),
    }
}

/// Builds a genre page. `genres` is `None` until the index has been built.
pub fn build_genre(genres: Option<&[Genre]>, player: &PlayerState, key: &str) -> GenreModel {
    let empty = GenreModel {
        state: CollectionState::Loading,
        header: empty_header(String::new()),
        controls: play_controls(&[], player, String::new(), false),
        songs: Vec::new(),
        albums: Vec::new(),
        radio: None,
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        add_to_playlist_cd: String::new(),
        albums_header: strings::ARTIST_ALBUMS,
        songs_header: strings::LIBRARY_FILTER_SONGS,
    };
    let Some(genres) = genres else {
        return empty;
    };
    let Some(genre) = genres.iter().find(|genre| genre.key == key) else {
        return GenreModel {
            state: CollectionState::Gone(gone_for_genre()),
            ..empty
        };
    };
    let seed = genre.tracks.first().map(cover_key);
    let summary = songs_and_duration(&genre.tracks);
    let header = CollectionHeader {
        title: genre.name.clone(),
        byline: None,
        meta: vec![strings::GENRE_SUBTITLE.to_string(), summary.clone()],
        summary,
        art: CollectionArt::Mosaic(mosaic_keys(&genre.tracks)),
        cover_seed: seed,
    };
    GenreModel {
        state: CollectionState::Ready,
        header,
        controls: play_controls(&genre.tracks, player, genre.name.clone(), false),
        songs: cover_rows(&genre.tracks, player),
        albums: genre.albums.iter().map(genre_album_tile).collect(),
        radio: Some(RadioInfo {
            seed: RadioSeed::Genre {
                key: genre.key.clone(),
                name: genre.name.clone(),
                keys: genre.tracks.iter().map(|track| track.key.clone()).collect(),
            },
            context_name: strings::fmt(strings::CONTEXT_RADIO, &[&genre.name]),
            cd: strings::fmt(strings::COLLECTION_RADIO_CD, &[&genre.name]),
            unanalysed_message: strings::MESSAGE_GENRE_RADIO_UNANALYSED,
        }),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        add_to_playlist_cd: strings::fmt(strings::COLLECTION_ADD_TO_PLAYLIST_CD, &[&genre.name]),
        albums_header: strings::ARTIST_ALBUMS,
        songs_header: strings::LIBRARY_FILTER_SONGS,
    }
}

fn gone_for_genre() -> GoneState {
    GoneState {
        kind: GoneKind::Playlist,
        title: strings::COLLECTION_GENRE_GONE,
        body: strings::DESKTOP_COLLECTION_GONE_BODY,
        back: strings::BACK,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::{RawTrack, library_builder};

    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn raw(
        id: i64,
        path: &str,
        file: &str,
        title: &str,
        artist: &str,
        album: &str,
        year: Option<i32>,
        number: &str,
        added: i64,
    ) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: format!("Music/{path}"),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            cd_track_number: Some(number.to_string()),
            duration_ms: 180_000,
            year,
            date_added_sec: added,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: Some(artist.to_string()),
            composer: None,
            genre: None,
            path: PathBuf::from(format!("/music/{file}")),
            modified_sec: 0,
            size_bytes: 0,
        }
    }

    fn library() -> Library {
        let rows = vec![
            raw(
                1,
                "Mira Okafor/Paper Lanterns/",
                "01 Lights.mp3",
                "Lights",
                "Mira Okafor",
                "Paper Lanterns",
                Some(2025),
                "3",
                10,
            ),
            raw(
                2,
                "Mira Okafor/Paper Lanterns/",
                "02 Porch.mp3",
                "Porch Light",
                "Mira Okafor",
                "Paper Lanterns",
                Some(2025),
                "2",
                20,
            ),
            raw(
                3,
                "Mira Okafor/Paper Lanterns/",
                "03 Moth.mp3",
                "Moth Letters",
                "Mira Okafor",
                "Paper Lanterns",
                Some(2025),
                "3",
                30,
            ),
            raw(
                4,
                "Iravu Rail/Salt/",
                "01 Salt.mp3",
                "Salt in the Air",
                "Iravu Rail",
                "Salt",
                None,
                "1",
                40,
            ),
        ];
        library_builder::build(&rows, Some("Music"))
    }

    fn player() -> PlayerState {
        PlayerState::default()
    }

    fn playing(keys: &[&str], current: &str, context: &str) -> PlayerState {
        PlayerState {
            keys: keys.iter().map(|key| key.to_string()).collect(),
            current_key: Some(current.to_string()),
            context_name: Some(context.to_string()),
            playing: true,
            ..PlayerState::default()
        }
    }

    #[test]
    fn formats_counts_and_durations_like_android() {
        assert_eq!(group_number(1_204), "1,204");
        assert_eq!(group_number(42), "42");
        let lib = library();
        assert_eq!(
            songs_and_duration(lib.albums[0].tracks.as_slice()),
            "3 songs, 9 min"
        );
        assert_eq!(songs_and_duration(&[]), "0 songs, 0 min");
        let long: Vec<RawTrack> = (1..=21)
            .map(|id| {
                raw(
                    id,
                    "A/B/",
                    &format!("{id:02} Song.mp3"),
                    &format!("Song {id}"),
                    "A",
                    "B",
                    None,
                    &id.to_string(),
                    0,
                )
            })
            .collect();
        let lib = library_builder::build(&long, Some("Music"));
        assert_eq!(songs_and_duration(&lib.tracks), "21 songs, 1 hr 3 min");
    }

    #[test]
    fn album_has_numbered_rows_byline_and_summary() {
        let lib = library();
        let key = lib.albums[0].key.clone();
        let model = build_album(&lib, &player(), &key);
        assert_eq!(model.state, CollectionState::Ready);
        assert_eq!(model.header.title, "Paper Lanterns");
        assert_eq!(model.header.meta[0], "Album • 2025");
        assert_eq!(model.header.meta[1], "3 songs, 9 min");
        assert_eq!(model.footer, model.header.summary);
        let artist_key = lib
            .artists
            .iter()
            .find(|artist| artist.name == "Mira Okafor")
            .unwrap()
            .key
            .clone();
        assert_eq!(
            model
                .header
                .byline
                .as_ref()
                .and_then(|b| b.open_artist_key.as_deref()),
            Some(artist_key.as_str())
        );
        assert_eq!(
            model
                .songs
                .iter()
                .map(|song| &song.lead)
                .collect::<Vec<_>>(),
            vec![
                &SongLead::Number(2),
                &SongLead::Number(3),
                &SongLead::Number(3)
            ]
        );
        assert_eq!(model.songs[1].more_cd, "More options for Lights");
        assert_eq!(model.controls.context_name, "Paper Lanterns");
        assert_eq!(model.controls.keys.len(), 3);
        assert_eq!(model.controls.shuffle_cd, "Shuffle Paper Lanterns");
        assert_eq!(
            model.controls.add_to_playlist_cd,
            "Add Paper Lanterns to a playlist"
        );
        assert_eq!(model.controls.play_label, "Play");
        assert_eq!(model.controls.pause_label, "Pause");
        assert_eq!(model.controls.smart_shuffle, None);
    }

    #[test]
    fn album_kind_alone_without_a_year_and_missing_album_is_gone() {
        let lib = library();
        let single = lib.albums[1].clone();
        let model = build_album(&lib, &player(), &single.key);
        assert_eq!(model.header.meta[0], "Single");
        assert_eq!(model.songs[0].lead, SongLead::Number(1));
        assert_eq!(model.footer, "1 song, 3 min");
        let mut album = lib.albums[0].clone();
        album.tracks[0].track_number = Some(1003);
        let with_disc = Library::new(
            album.tracks.clone(),
            vec![album.clone()],
            lib.artists.clone(),
            lib.folders.clone(),
        );
        let disc_model = build_album(&with_disc, &player(), &album.key);
        assert_eq!(disc_model.songs[0].lead, SongLead::Number(3));
        let gone = build_album(&lib, &player(), "no such album");
        assert!(matches!(gone.state, CollectionState::Gone(_)));
        assert!(gone.songs.is_empty());
        assert!(!gone.controls.enabled);
    }

    #[test]
    fn album_marks_the_playing_row_and_takes_artist_cover() {
        let lib = library();
        let album = lib.albums[0].clone();
        let key = album.tracks[1].key.clone();
        let mut state = playing(
            &album
                .tracks
                .iter()
                .map(|track| track.key.as_str())
                .collect::<Vec<_>>(),
            &key,
            &album.name,
        );
        state.smart_picks.push("extra".into());
        state.shuffle = true;
        let model = build_album(&lib, &state, &album.key);
        assert_eq!(model.current_key.as_deref(), Some(key.as_str()));
        assert!(model.songs[1].current);
        assert!(model.songs[1].playing);
        assert!(!model.songs[0].current);
        assert!(model.controls.is_playing);
        assert!(model.controls.shuffle_on);
        assert_eq!(model.header.cover_seed, Some(cover_key(&album.tracks[0])));
    }

    #[test]
    fn artist_ranks_top_songs_from_recent_plays() {
        let lib = library();
        let artist = lib
            .artists
            .iter()
            .find(|a| a.name == "Mira Okafor")
            .unwrap();
        let recent = vec![artist.tracks[2].key.clone(), artist.tracks[1].key.clone()];
        let model = build_artist(&lib, &recent, &player(), &artist.key);
        assert_eq!(model.header.title, "Mira Okafor");
        assert_eq!(model.header.meta, vec!["3 songs, 9 min"]);
        assert_eq!(
            model
                .songs
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>(),
            vec![
                artist.tracks[2].key.as_str(),
                artist.tracks[1].key.as_str(),
                artist.tracks[0].key.as_str(),
            ]
        );
        assert_eq!(model.songs[0].lead, SongLead::RankedCover(1));
        assert_eq!(model.controls.keys[0], artist.tracks[2].key);
        assert_eq!(model.top_count, 3);
        assert_eq!(model.albums.len(), 1);
        assert_eq!(model.albums[0].subtitle, "2025 • Album");
    }

    #[test]
    fn artist_uses_covers_past_top_five_and_missing_artist_is_gone() {
        let rows: Vec<RawTrack> = (1..=7)
            .map(|id| {
                raw(
                    id,
                    "Mira Okafor/Paper Lanterns/",
                    &format!("{id:02} Song.mp3"),
                    &format!("Song {id}"),
                    "Mira Okafor",
                    "Paper Lanterns",
                    Some(2025),
                    "1",
                    id,
                )
            })
            .collect();
        let lib = library_builder::build(&rows, Some("Music"));
        let artist = &lib.artists[0];
        let model = build_artist(&lib, &[], &player(), &artist.key);
        assert_eq!(model.songs.len(), 7);
        assert!(
            model.songs[..5]
                .iter()
                .all(|song| matches!(song.lead, SongLead::RankedCover(_)))
        );
        assert!(
            model.songs[5..]
                .iter()
                .all(|song| song.lead == SongLead::Cover)
        );
        assert_eq!(model.songs[5].index, 5);
        let gone = build_artist(&lib, &[], &player(), "gone");
        assert!(matches!(gone.state, CollectionState::Gone(_)));
    }

    #[test]
    fn playlist_keeps_saved_order_and_offers_rename_delete_and_smart_shuffle() {
        let lib = library();
        let mut data = UserDataSnapshot::default();
        let keys = vec![
            lib.tracks[2].key.clone(),
            "missing".into(),
            lib.tracks[0].key.clone(),
        ];
        data.playlists
            .push(crate::services::user_data::UserPlaylist {
                id: 7,
                name: "Long drive".into(),
                track_keys: keys.clone(),
            });
        let view = PlaylistView::default();
        let model = build_playlist(&lib, &data, &player(), &view, 7);
        assert_eq!(model.playlist_id, Some(7));
        assert_eq!(model.header.title, "Long drive");
        assert_eq!(model.header.summary, "2 songs, 6 min");
        assert_eq!(model.controls.keys, vec![keys[0].clone(), keys[2].clone()]);
        assert_eq!(model.controls.smart_shuffle, Some(false));
        assert_eq!(model.controls.smart_pick_count, 1);
        assert!(model.can_reorder && model.can_rename && model.can_delete);
        assert_eq!(model.delete_title, "Delete Long drive?");
        assert_eq!(model.reorder_label, "Long drive, 2 songs");
        assert_eq!(model.rename_title, "Rename playlist");
        assert!(model.empty.is_none());
        assert!(matches!(model.header.art, CollectionArt::Mosaic(_)));
    }

    #[test]
    fn playlist_rename_delete_and_reorder_availability_follow_the_view() {
        let lib = library();
        let mut data = UserDataSnapshot::default();
        data.playlists
            .push(crate::services::user_data::UserPlaylist {
                id: 8,
                name: "Empty".into(),
                track_keys: Vec::new(),
            });
        let view = PlaylistView {
            reordering: true,
            overflow_open: true,
            renaming: true,
            confirming_delete: true,
            adding: true,
        };
        let model = build_playlist(&lib, &data, &player(), &view, 8);
        assert_eq!(model.view, view);
        assert!(!model.controls.enabled);
        assert!(!model.can_reorder);
        assert_eq!(model.empty.unwrap().title, strings::PLAYLIST_EMPTY_TITLE);
        assert_eq!(model.controls.smart_shuffle, Some(false));
        let gone = build_playlist(&lib, &data, &player(), &view, 99);
        assert!(matches!(gone.state, CollectionState::Gone(_)));
        assert!(!gone.can_rename && !gone.can_delete && !gone.can_reorder);
        assert_eq!(gone.playlist_id, None);
    }

    #[test]
    fn folder_is_read_only_and_liked_keeps_newest_first() {
        let rows = vec![
            raw(
                10, "English/", "a.mp3", "Nights", "Avicii", "English", None, "1", 1,
            ),
            raw(
                11,
                "English/",
                "b.mp3",
                "Hey Brother",
                "Avicii",
                "English",
                None,
                "2",
                2,
            ),
        ];
        let lib = library_builder::build(&rows, Some("Music"));
        assert_eq!(lib.folders.len(), 1);
        let folder = build_folder(&lib, &player(), "English");
        assert_eq!(folder.header.meta[0], strings::DESKTOP_FOLDER_SUBTITLE);
        assert_eq!(folder.header.meta[1], "2 songs, 6 min");
        assert_eq!(folder.controls.smart_shuffle, None);
        assert_eq!(folder.controls.context_name, "English");
        assert_eq!(folder.songs.len(), 2);

        let mut data = UserDataSnapshot {
            liked_keys: vec![
                lib.tracks[1].key.clone(),
                "gone".into(),
                lib.tracks[0].key.clone(),
            ],
            ..UserDataSnapshot::default()
        };
        data.liked.insert(lib.tracks[0].key.clone());
        let liked = build_liked(&lib, &data, &player(), false);
        assert_eq!(liked.header.title, "Favourites");
        assert_eq!(liked.controls.context_name, CONTEXT_FAVOURITES);
        assert_eq!(liked.controls.smart_shuffle, Some(false));
        assert_eq!(
            liked
                .songs
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>(),
            vec![lib.tracks[1].key.as_str(), lib.tracks[0].key.as_str()]
        );
        assert!(liked.menu_available);
        assert_eq!(liked.header.cover_seed, None);
        assert!(liked.empty.is_none());
    }

    #[test]
    fn empty_liked_disables_the_menu_and_shows_the_desktop_body() {
        let lib = library();
        let model = build_liked(&lib, &UserDataSnapshot::default(), &player(), true);
        assert!(model.overflow_open);
        assert!(!model.menu_available);
        assert!(!model.controls.enabled);
        assert_eq!(model.header.summary, "0 songs, 0 min");
        let empty = model.empty.unwrap();
        assert_eq!(empty.title, strings::FAVOURITES_EMPTY_TITLE);
        assert_eq!(empty.body, strings::DESKTOP_FAVOURITES_EMPTY_BODY);
    }

    #[test]
    fn smart_shuffle_matches_favourites_under_the_old_name_and_smart_picks() {
        let lib = library();
        let data = UserDataSnapshot {
            liked_keys: vec![lib.tracks[0].key.clone()],
            ..UserDataSnapshot::default()
        };
        let mut state = playing(
            &[lib.tracks[0].key.as_str()],
            &lib.tracks[0].key,
            "Liked Songs",
        );
        state.smart_picks.push("extra".into());
        let model = build_liked(&lib, &data, &state, false);
        assert!(model.controls.is_playing);
        assert_eq!(model.controls.smart_shuffle, Some(true));
        let other = build_liked(&lib, &data, &player(), false);
        assert_eq!(other.controls.smart_shuffle, Some(false));
        assert!(!other.controls.is_playing);
        assert!(is_same_context(Some("Liked Songs"), CONTEXT_FAVOURITES));
        assert!(!is_same_context(Some("All songs"), CONTEXT_FAVOURITES));
    }

    fn genre(tracks: Vec<Track>, albums: Vec<Album>) -> Genre {
        Genre {
            key: "indie".into(),
            name: "Indie".into(),
            tracks,
            albums,
        }
    }

    #[test]
    fn genre_lists_albums_songs_and_radio() {
        let lib = library();
        let genre = genre(lib.tracks.clone(), vec![lib.albums[0].clone()]);
        let model = build_genre(Some(std::slice::from_ref(&genre)), &player(), "indie");
        assert_eq!(model.state, CollectionState::Ready);
        assert_eq!(model.header.title, "Indie");
        assert_eq!(model.header.meta[0], strings::GENRE_SUBTITLE);
        assert_eq!(model.header.meta[1], "4 songs, 12 min");
        assert_eq!(model.songs.len(), 4);
        assert_eq!(model.albums.len(), 1);
        assert_eq!(model.albums[0].subtitle, "Mira Okafor");
        let radio = model.radio.unwrap();
        assert_eq!(radio.context_name, "Radio · Indie");
        assert_eq!(radio.cd, "Start radio from Indie");
        assert_eq!(radio.seed.key(), "indie");
        assert_eq!(model.add_to_playlist_cd, "Add Indie to a playlist");
    }

    #[test]
    fn genre_loading_and_gone_are_distinct() {
        let lib = library();
        let loading = build_genre(None, &player(), "indie");
        assert_eq!(loading.state, CollectionState::Loading);
        assert!(loading.songs.is_empty());
        let genre = genre(lib.tracks.clone(), Vec::new());
        let gone = build_genre(Some(std::slice::from_ref(&genre)), &player(), "other");
        assert!(matches!(gone.state, CollectionState::Gone(_)));
        if let CollectionState::Gone(state) = gone.state {
            assert_eq!(state.title, strings::COLLECTION_GENRE_GONE);
            assert_eq!(state.body, strings::DESKTOP_COLLECTION_GONE_BODY);
        }
    }
}
