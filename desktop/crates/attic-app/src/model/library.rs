//! Port of ui/model/LibraryModel.kt.
//!
//! The four filters, their sort and layout, the rows and tiles, and the item selected in the
//! detail pane are computed here. The screen only draws the model and sends actions.

use std::cmp::Reverse;

use attic_core::{Library, Track, strings};

use crate::{
    route::Route,
    services::{library::CoverKey, player::PlayerState, user_data::UserDataSnapshot},
};

use super::collections::{
    CollectionSong, SongLead, cover_key, group_number, mosaic_keys, song_rows,
};

/// How many artists appear before the albums when no filter is on.
pub const TOP_ARTISTS: usize = 40;

/// The chips under the Library's title. `Songs` is Android's `Downloaded` filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LibraryFilter {
    Playlists,
    Albums,
    Artists,
    Songs,
}

impl LibraryFilter {
    /// The chip's label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Playlists => strings::LIBRARY_FILTER_PLAYLISTS,
            Self::Albums => strings::LIBRARY_FILTER_ALBUMS,
            Self::Artists => strings::LIBRARY_FILTER_ARTISTS,
            Self::Songs => strings::LIBRARY_FILTER_SONGS,
        }
    }
}

/// The three orders the Songs filter offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SongSort {
    Title,
    Artist,
    Added,
}

impl SongSort {
    /// Title, Artist, Recently added, then back to Title.
    pub fn next(self) -> Self {
        match self {
            Self::Title => Self::Artist,
            Self::Artist => Self::Added,
            Self::Added => Self::Title,
        }
    }

    /// The label on the split button and in its menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::Title => strings::LIBRARY_SORT_TITLE,
            Self::Artist => strings::LIBRARY_SORT_ARTIST,
            Self::Added => strings::LIBRARY_SORT_RECENTLY_ADDED,
        }
    }
}

/// What a Library row or tile is, so a screen can word its group and lead itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryKind {
    Favourites,
    Playlist,
    Folder,
    Artist,
    Album,
}

/// The art at a row's or tile's start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryArt {
    Favourites,
    Mosaic(Vec<CoverKey>),
    Cover(Option<CoverKey>),
    Artist(Option<CoverKey>),
}

/// One row or grid tile. Its subtitle and art are ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: LibraryKind,
    pub art: LibraryArt,
    /// Only liked songs whose files are in the library are counted.
    pub song_count: usize,
    /// An album's artist, when it has one.
    pub artist: Option<String>,
    pub destination: Route,
}

/// A labelled group in the list. The first group has no label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibrarySection {
    pub label: Option<&'static str>,
    pub items: Vec<LibraryItem>,
}

/// One filter chip. Clicking the selected one clears the filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterChip {
    pub filter: LibraryFilter,
    pub label: &'static str,
    pub selected: bool,
}

/// One item in the sort menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortOption {
    pub sort: SongSort,
    pub label: &'static str,
    pub selected: bool,
}

/// The state the app keeps between frames. `build` does not change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryView {
    /// `None` shows every kind; each chip toggles itself off.
    pub filter: Option<LibraryFilter>,
    pub sort: SongSort,
    pub grid: bool,
    /// The create-playlist dialog is open.
    pub creating: bool,
}

impl Default for LibraryView {
    fn default() -> Self {
        Self {
            filter: None,
            sort: SongSort::Title,
            grid: false,
            creating: false,
        }
    }
}

/// Everything the Library screen draws, including the selected item's id and destination.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryModel {
    pub title: &'static str,
    pub view: LibraryView,
    pub chips: Vec<FilterChip>,
    pub sections: Vec<LibrarySection>,
    /// The songs under the Songs filter, in the chosen order.
    pub songs: Vec<CollectionSong>,
    pub songs_count: String,
    pub context_name: &'static str,
    pub play_keys: Vec<String>,
    pub sort_label: &'static str,
    pub sort_options: Vec<SortOption>,
    pub sort_menu_cd: &'static str,
    /// The grid button is drawn off and disabled under the Songs filter.
    pub grid_enabled: bool,
    pub grid_cd: &'static str,
    pub search_cd: &'static str,
    pub settings_cd: &'static str,
    pub shuffle_all_cd: &'static str,
    pub show_new_playlist: bool,
    pub new_playlist_cd: &'static str,
    pub new_playlist_title: &'static str,
    /// The item open beside the list, or `None` under the Songs filter or in an empty list.
    pub selected_id: Option<String>,
    pub selected_destination: Option<Route>,
    pub current_key: Option<String>,
    pub is_playing: bool,
    /// The library has no empty state of its own; these say which parts are empty.
    pub sections_empty: bool,
    pub songs_empty: bool,
}

fn playlist_subtitle(count: usize) -> String {
    strings::fmt(
        strings::library_playlist_subtitle(count as i64),
        &[&group_number(count)],
    )
}

fn item_id(kind: LibraryKind, raw: &str) -> String {
    let prefix = match kind {
        LibraryKind::Favourites => "liked",
        LibraryKind::Playlist => "p",
        LibraryKind::Folder => "f",
        LibraryKind::Artist => "r",
        LibraryKind::Album => "a",
    };
    format!("{prefix}{raw}")
}

fn liked_item(library: &Library, user_data: &UserDataSnapshot) -> LibraryItem {
    let count = user_data
        .liked_keys
        .iter()
        .filter(|key| library.track(key).is_some())
        .count();
    LibraryItem {
        id: item_id(LibraryKind::Favourites, ""),
        title: strings::FAVOURITES.to_string(),
        subtitle: playlist_subtitle(count),
        kind: LibraryKind::Favourites,
        art: LibraryArt::Favourites,
        song_count: count,
        artist: None,
        destination: Route::Liked,
    }
}

fn playlist_items(library: &Library, user_data: &UserDataSnapshot) -> Vec<LibraryItem> {
    user_data
        .playlists
        .iter()
        .map(|playlist| {
            let tracks: Vec<Track> = playlist
                .track_keys
                .iter()
                .filter_map(|key| library.track(key).cloned())
                .collect();
            LibraryItem {
                id: item_id(LibraryKind::Playlist, &playlist.id.to_string()),
                title: playlist.name.clone(),
                subtitle: playlist_subtitle(tracks.len()),
                kind: LibraryKind::Playlist,
                art: LibraryArt::Mosaic(mosaic_keys(&tracks)),
                song_count: tracks.len(),
                artist: None,
                destination: Route::Playlist(playlist.id),
            }
        })
        .collect()
}

fn folder_items(library: &Library) -> Vec<LibraryItem> {
    library
        .folders
        .iter()
        .map(|folder| LibraryItem {
            id: item_id(LibraryKind::Folder, &folder.name),
            title: folder.name.clone(),
            subtitle: playlist_subtitle(folder.tracks.len()),
            kind: LibraryKind::Folder,
            art: LibraryArt::Mosaic(mosaic_keys(&folder.tracks)),
            song_count: folder.tracks.len(),
            artist: None,
            destination: Route::Folder(folder.name.clone()),
        })
        .collect()
}

fn recency_order<T>(
    groups: &mut [T],
    tracks: fn(&T) -> &[Track],
    rank: &std::collections::HashMap<&str, usize>,
) {
    groups.sort_by_key(|group| {
        tracks(group)
            .iter()
            .map(|track| rank.get(track.key.as_str()).copied().unwrap_or(usize::MAX))
            .min()
            .unwrap_or(usize::MAX)
    });
}

fn album_items(
    library: &Library,
    rank: &std::collections::HashMap<&str, usize>,
) -> Vec<LibraryItem> {
    let mut albums: Vec<&attic_core::Album> = library.albums.iter().collect();
    recency_order(
        &mut albums,
        |album: &&attic_core::Album| &album.tracks,
        rank,
    );
    albums
        .into_iter()
        .map(|album| LibraryItem {
            id: item_id(LibraryKind::Album, &album.key),
            title: album.name.clone(),
            subtitle: strings::fmt(strings::LIBRARY_ALBUM_SUBTITLE, &[&album.artist]),
            kind: LibraryKind::Album,
            art: LibraryArt::Cover(album.tracks.first().map(cover_key)),
            song_count: album.tracks.len(),
            artist: Some(album.artist.clone()),
            destination: Route::Album(album.key.clone()),
        })
        .collect()
}

fn artist_items(
    library: &Library,
    rank: &std::collections::HashMap<&str, usize>,
) -> Vec<LibraryItem> {
    let mut artists: Vec<&attic_core::Artist> = library.artists.iter().collect();
    recency_order(
        &mut artists,
        |artist: &&attic_core::Artist| &artist.tracks,
        rank,
    );
    artists
        .into_iter()
        .map(|artist| LibraryItem {
            id: item_id(LibraryKind::Artist, &artist.key),
            title: artist.name.clone(),
            subtitle: strings::LIBRARY_ARTIST_SUBTITLE.to_string(),
            kind: LibraryKind::Artist,
            art: LibraryArt::Artist(artist.tracks.first().map(cover_key)),
            song_count: artist.tracks.len(),
            artist: None,
            destination: Route::Artist(artist.key.clone()),
        })
        .collect()
}

fn section(label: Option<&'static str>, items: Vec<LibraryItem>) -> Option<LibrarySection> {
    (!items.is_empty()).then_some(LibrarySection { label, items })
}

fn sorted_songs(library: &Library, sort: SongSort) -> Vec<Track> {
    match sort {
        SongSort::Title => library.tracks.clone(),
        SongSort::Artist => {
            let mut songs = library.tracks.clone();
            songs.sort_by(|left, right| {
                left.artist.to_lowercase().cmp(&right.artist.to_lowercase())
            });
            songs
        }
        SongSort::Added => {
            let mut songs = library.tracks.clone();
            songs.sort_by_key(|track| Reverse(track.date_added_sec));
            songs
        }
    }
}

/// Builds the Library model from the library, the user's data and the player's snapshot.
/// `recent_keys` are most-recently played first; `previous_selection` is the item last open under
/// this filter, or `None` when nothing has been opened yet.
pub fn build(
    library: &Library,
    user_data: &UserDataSnapshot,
    player: &PlayerState,
    recent_keys: &[String],
    view: &LibraryView,
    previous_selection: Option<&str>,
) -> LibraryModel {
    let rank: std::collections::HashMap<&str, usize> = recent_keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key.as_str(), index))
        .collect();
    let lists = liked_item(library, user_data);
    let playlists = playlist_items(library, user_data);
    let folders = folder_items(library);
    let artists = artist_items(library, &rank);
    let albums = album_items(library, &rank);

    let sections: Vec<LibrarySection> = match view.filter {
        Some(LibraryFilter::Playlists) => {
            let mut group = vec![lists];
            group.extend(playlists);
            group.extend(folders);
            section(None, group).into_iter().collect()
        }
        Some(LibraryFilter::Albums) => section(None, albums).into_iter().collect(),
        Some(LibraryFilter::Artists) => section(None, artists).into_iter().collect(),
        Some(LibraryFilter::Songs) => Vec::new(),
        None => {
            let mut out = Vec::new();
            if let Some(section) = section(None, vec![lists]) {
                out.push(section);
            }
            if let Some(section) = section(None, playlists) {
                out.push(section);
            }
            if let Some(section) = section(None, folders) {
                out.push(section);
            }
            if let Some(section) = section(
                Some(strings::LIBRARY_FILTER_ARTISTS),
                artists.into_iter().take(TOP_ARTISTS).collect(),
            ) {
                out.push(section);
            }
            if let Some(section) = section(Some(strings::LIBRARY_FILTER_ALBUMS), albums) {
                out.push(section);
            }
            out
        }
    };

    let songs = if view.filter == Some(LibraryFilter::Songs) {
        sorted_songs(library, view.sort)
    } else {
        Vec::new()
    };
    let play_keys: Vec<String> = songs.iter().map(|track| track.key.clone()).collect();
    let rows = song_rows(&songs, player, |_, _| SongLead::Cover);
    let songs_count = strings::fmt(
        strings::song_count(songs.len() as i64),
        &[&group_number(songs.len())],
    );

    let openable: Vec<&LibraryItem> = sections
        .iter()
        .flat_map(|section| section.items.iter())
        .collect();
    let selected = if view.filter == Some(LibraryFilter::Songs) {
        None
    } else {
        openable
            .iter()
            .find(|item| previous_selection.is_some_and(|id| item.id == id))
            .or_else(|| openable.first())
            .copied()
    };
    let selected_id = selected.map(|item| item.id.clone());
    let selected_destination = selected.map(|item| item.destination.clone());

    let chips = [
        LibraryFilter::Playlists,
        LibraryFilter::Albums,
        LibraryFilter::Artists,
        LibraryFilter::Songs,
    ]
    .into_iter()
    .map(|filter| FilterChip {
        filter,
        label: filter.label(),
        selected: view.filter == Some(filter),
    })
    .collect();
    let sort_options = [SongSort::Title, SongSort::Artist, SongSort::Added]
        .into_iter()
        .map(|sort| SortOption {
            sort,
            label: sort.label(),
            selected: sort == view.sort,
        })
        .collect();
    let sections_empty = sections.is_empty();

    LibraryModel {
        title: strings::LIBRARY_TITLE,
        view: *view,
        chips,
        sections,
        songs: rows,
        songs_count,
        context_name: strings::CONTEXT_ALL_SONGS,
        play_keys,
        sort_label: view.sort.label(),
        sort_options,
        sort_menu_cd: strings::LIBRARY_SORT_MENU_CD,
        grid_enabled: view.filter != Some(LibraryFilter::Songs),
        grid_cd: if view.grid && view.filter != Some(LibraryFilter::Songs) {
            strings::LIBRARY_SHOW_LIST_CD
        } else {
            strings::LIBRARY_SHOW_GRID_CD
        },
        search_cd: strings::LIBRARY_SEARCH_CD,
        settings_cd: strings::SETTINGS,
        shuffle_all_cd: strings::LIBRARY_SHUFFLE_ALL_CD,
        show_new_playlist: view.filter.is_none() || view.filter == Some(LibraryFilter::Playlists),
        new_playlist_cd: strings::PLAYLIST_PICKER_NEW,
        new_playlist_title: strings::PLAYLIST_PICKER_NEW,
        selected_id,
        selected_destination,
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        sections_empty,
        songs_empty: songs.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::services::user_data::UserPlaylist;
    use attic_core::{RawTrack, library_builder};

    use super::*;

    fn raw(
        id: i64,
        path: &str,
        file: &str,
        title: &str,
        artist: &str,
        album: &str,
        added: i64,
    ) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: format!("Music/{path}"),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            cd_track_number: Some("1".into()),
            duration_ms: 180_000,
            year: Some(2025),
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
                10,
            ),
            raw(
                2,
                "Mira Okafor/Paper Lanterns/",
                "02 Porch.mp3",
                "Porch Light",
                "Mira Okafor",
                "Paper Lanterns",
                30,
            ),
            raw(
                3,
                "Iravu Rail/Salt/",
                "01 Salt.mp3",
                "Salt in the Air",
                "Iravu Rail",
                "Salt",
                20,
            ),
        ];
        library_builder::build(&rows, Some("Music"))
    }

    fn data(lib: &Library) -> UserDataSnapshot {
        let mut data = UserDataSnapshot::default();
        data.liked_keys.push(lib.tracks[0].key.clone());
        data.liked.insert(lib.tracks[0].key.clone());
        data.liked_keys.push("restored favourite".into());
        data.playlists.push(UserPlaylist {
            id: 7,
            name: "Long drive".into(),
            track_keys: vec![lib.tracks[1].key.clone(), "missing".into()],
        });
        data
    }

    fn filter(filter: Option<LibraryFilter>) -> LibraryView {
        LibraryView {
            filter,
            ..LibraryView::default()
        }
    }

    #[test]
    fn the_new_playlist_button_uses_the_android_label() {
        let lib = library();
        let model = build(
            &lib,
            &UserDataSnapshot::default(),
            &PlayerState::default(),
            &[],
            &filter(None),
            None,
        );
        assert_eq!(model.new_playlist_title, strings::PLAYLIST_PICKER_NEW);
        assert_eq!(model.new_playlist_cd, strings::PLAYLIST_PICKER_NEW);
    }

    #[test]
    fn playlists_list_favourites_playlists_and_folders_with_counted_subtitles() {
        let lib = library();
        let data = data(&lib);
        let model = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &filter(Some(LibraryFilter::Playlists)),
            None,
        );
        let items: Vec<&LibraryItem> = model.sections.iter().flat_map(|s| s.items.iter()).collect();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "liked");
        assert_eq!(items[0].subtitle, "Playlist, 1 song");
        assert_eq!(items[0].title, strings::FAVOURITES);
        assert_eq!(items[0].destination, Route::Liked);
        assert_eq!(items[0].art, LibraryArt::Favourites);
        assert_eq!(items[1].id, "p7");
        assert_eq!(items[1].title, "Long drive");
        assert_eq!(items[1].subtitle, "Playlist, 1 song");
        assert_eq!(items[1].song_count, 1);
        assert_eq!(items[1].destination, Route::Playlist(7));
        assert!(matches!(items[1].art, LibraryArt::Mosaic(_)));
        assert_eq!(model.selected_id.as_deref(), Some("liked"));
        assert_eq!(model.selected_destination, Some(Route::Liked));
        assert!(model.show_new_playlist && model.grid_enabled && !model.view.creating);
    }

    #[test]
    fn albums_and_artists_follow_recent_plays() {
        let lib = library();
        let data = data(&lib);
        let recent = vec![lib.tracks[2].key.clone()];
        let albums = build(
            &lib,
            &data,
            &PlayerState::default(),
            &recent,
            &filter(Some(LibraryFilter::Albums)),
            None,
        );
        let names: Vec<&str> = albums.sections[0]
            .items
            .iter()
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(names, vec!["Salt", "Paper Lanterns"]);
        assert_eq!(albums.sections[0].items[0].subtitle, "Album, Iravu Rail");
        assert_eq!(
            albums.sections[0].items[0].artist.as_deref(),
            Some("Iravu Rail")
        );
        assert_eq!(
            albums.sections[0].items[0].destination,
            Route::Album(lib.albums[1].key.clone())
        );
        assert!(matches!(
            albums.sections[0].items[0].art,
            LibraryArt::Cover(Some(_))
        ));

        let artists = build(
            &lib,
            &data,
            &PlayerState::default(),
            &recent,
            &filter(Some(LibraryFilter::Artists)),
            None,
        );
        let names: Vec<&str> = artists.sections[0]
            .items
            .iter()
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(names, vec!["Iravu Rail", "Mira Okafor"]);
        assert_eq!(
            artists.sections[0].items[0].subtitle,
            strings::LIBRARY_ARTIST_SUBTITLE
        );
        assert!(matches!(
            artists.sections[0].items[0].art,
            LibraryArt::Artist(Some(_))
        ));
    }

    #[test]
    fn no_filter_groups_kinds_with_labelled_sections() {
        let lib = library();
        let data = data(&lib);
        let model = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &filter(None),
            None,
        );
        let labels: Vec<Option<&str>> =
            model.sections.iter().map(|section| section.label).collect();
        assert_eq!(
            labels,
            vec![
                None,
                None,
                Some(strings::LIBRARY_FILTER_ARTISTS),
                Some(strings::LIBRARY_FILTER_ALBUMS)
            ]
        );
        assert_eq!(model.sections[2].items.len(), 2);
        assert_eq!(model.sections[3].items.len(), 2);
        assert_eq!(model.selected_id.as_deref(), Some("liked"));
        assert_ne!(model.selected_destination, Some(Route::Playlist(7)));
    }

    #[test]
    fn songs_filter_sorts_by_title_artist_and_added() {
        let lib = library();
        let data = data(&lib);
        let by_title = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &filter(Some(LibraryFilter::Songs)),
            None,
        );
        let titles: Vec<&str> = by_title
            .songs
            .iter()
            .map(|song| song.title.as_str())
            .collect();
        assert_eq!(titles, vec!["Lights", "Porch Light", "Salt in the Air"]);
        assert_eq!(by_title.songs_count, "3 songs");
        assert!(!by_title.songs_empty && by_title.sections_empty);
        assert_eq!(by_title.songs[0].more_cd, "More options for Lights");
        assert_eq!(by_title.context_name, strings::CONTEXT_ALL_SONGS);
        assert_eq!(
            by_title.play_keys,
            by_title
                .songs
                .iter()
                .map(|song| song.key.clone())
                .collect::<Vec<_>>()
        );
        assert!(by_title.selected_id.is_none() && by_title.selected_destination.is_none());
        assert!(!by_title.grid_enabled && !by_title.show_new_playlist);

        let by_artist = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &LibraryView {
                sort: SongSort::Artist,
                filter: Some(LibraryFilter::Songs),
                ..LibraryView::default()
            },
            None,
        );
        let artists: Vec<&str> = by_artist
            .songs
            .iter()
            .map(|song| song.artist.as_str())
            .collect();
        assert_eq!(artists, vec!["Iravu Rail", "Mira Okafor", "Mira Okafor"]);
        assert_eq!(by_artist.sort_label, strings::LIBRARY_SORT_ARTIST);
        assert!(by_artist.sort_options[1].selected);

        let by_added = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &LibraryView {
                sort: SongSort::Added,
                filter: Some(LibraryFilter::Songs),
                ..LibraryView::default()
            },
            None,
        );
        let titles: Vec<&str> = by_added
            .songs
            .iter()
            .map(|song| song.title.as_str())
            .collect();
        assert_eq!(titles, vec!["Porch Light", "Salt in the Air", "Lights"]);
        assert_eq!(SongSort::Title.next(), SongSort::Artist);
        assert_eq!(SongSort::Artist.next(), SongSort::Added);
        assert_eq!(SongSort::Added.next(), SongSort::Title);
    }

    #[test]
    fn selection_keeps_the_last_open_item_or_falls_back_to_the_first() {
        let lib = library();
        let data = data(&lib);
        let view = filter(Some(LibraryFilter::Playlists));
        let remembered = build(&lib, &data, &PlayerState::default(), &[], &view, Some("p7"));
        assert_eq!(remembered.selected_id.as_deref(), Some("p7"));
        assert_eq!(remembered.selected_destination, Some(Route::Playlist(7)));
        let gone = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &view,
            Some("p999"),
        );
        assert_eq!(gone.selected_id.as_deref(), Some("liked"));
    }

    #[test]
    fn grid_and_creating_flags_come_from_the_view() {
        let lib = library();
        let data = data(&lib);
        let view = LibraryView {
            grid: true,
            creating: true,
            ..filter(Some(LibraryFilter::Artists))
        };
        let model = build(&lib, &data, &PlayerState::default(), &[], &view, None);
        assert!(model.view.grid && model.view.creating);
        assert_eq!(model.grid_cd, strings::LIBRARY_SHOW_LIST_CD);
        assert!(!model.show_new_playlist);
        let grid = filter(Some(LibraryFilter::Songs));
        let songs = build(
            &lib,
            &data,
            &PlayerState::default(),
            &[],
            &LibraryView { grid: true, ..grid },
            None,
        );
        assert_eq!(songs.grid_cd, strings::LIBRARY_SHOW_GRID_CD);
    }

    #[test]
    fn playing_song_is_marked_and_empty_library_still_lists_favourites() {
        let lib = library();
        let data = data(&lib);
        let player = PlayerState {
            current_key: Some(lib.tracks[0].key.clone()),
            playing: true,
            ..PlayerState::default()
        };
        let model = build(
            &lib,
            &data,
            &player,
            &[],
            &filter(Some(LibraryFilter::Songs)),
            None,
        );
        assert!(model.songs[0].current && model.songs[0].playing);
        assert!(!model.songs[1].current);
        assert_eq!(model.current_key, player.current_key);
        assert!(model.is_playing);

        let empty = Library::default();
        let empty_model = build(
            &empty,
            &UserDataSnapshot::default(),
            &PlayerState::default(),
            &[],
            &filter(None),
            None,
        );
        assert_eq!(empty_model.sections.len(), 1);
        assert_eq!(
            empty_model.sections[0].items[0].subtitle,
            "Playlist, 0 songs"
        );
        assert_eq!(empty_model.selected_id.as_deref(), Some("liked"));

        let empty_songs = build(
            &empty,
            &UserDataSnapshot::default(),
            &PlayerState::default(),
            &[],
            &filter(Some(LibraryFilter::Songs)),
            None,
        );
        assert_eq!(empty_songs.songs_count, "0 songs");
        assert!(empty_songs.songs_empty && empty_songs.play_keys.is_empty());
    }
}
