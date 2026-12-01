//! Port of ui/model/SearchModel.kt. Browse tiles and ranked query results, built from library,
//! genre, mood-feed and player snapshots.

use std::cmp::Reverse;

use attic_core::genres::Genre;
use attic_core::{
    Album, Artist, FolderPlaylist, Library, Track, library_search, strings, title_cleaner,
};

use crate::model::moods::{self, MoodTile};
use crate::route::Route;
use crate::services::home::Feed;
use crate::services::library::CoverKey;
use crate::services::player::PlayerState;

/// A Browse tile: a folder, album, genre or mood. `cover` seeds the tile's scheme; `mosaic_ids`
/// are covers from different albums. `artist` is an album's artist, or a mood's one-line description.
#[derive(Clone, Debug, PartialEq)]
pub struct BrowseTile {
    pub title: String,
    pub cover: Option<CoverKey>,
    pub destination: Route,
    pub song_count: usize,
    /// "24 songs", from `song_count`.
    pub subtitle: String,
    pub artist: Option<String>,
    pub mosaic_ids: Vec<CoverKey>,
}

/// One thing a result row opens, with its cover and the string the Kotlin screen fills in.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultRow {
    pub title: String,
    pub subtitle: String,
    pub cover: Option<CoverKey>,
    pub mosaic_ids: Vec<CoverKey>,
    pub destination: Route,
    /// Artist rows use the round cookie cover; the others use a square cover or a mosaic.
    pub cookie: bool,
}

/// What a query found, cut to what is shown: five artists, ten albums, three genres and three moods.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub folders: Vec<FolderPlaylist>,
    pub genres: Vec<Genre>,
    pub moods: Vec<BrowseTile>,
    /// Collection rows in the order the Kotlin screen lists them: artists, albums, folders, moods, genres.
    pub rows: Vec<ResultRow>,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.artists.is_empty()
            && self.albums.is_empty()
            && self.folders.is_empty()
            && self.genres.is_empty()
            && self.moods.is_empty()
    }
}

/// The no-results copy, filled in when a query found nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct NoResults {
    pub title: String,
    pub body: String,
}

/// A screen's worth of Search state. `results` is `None` while the query is blank, when Browse shows.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchModel {
    pub query: String,
    pub results: Option<SearchResults>,
    /// Every folder, then the eight albums with most songs. The screen splits them by `destination`.
    pub tiles: Vec<BrowseTile>,
    /// Browse's Genres, one tile per genre, biggest first.
    pub genres: Vec<BrowseTile>,
    /// Browse's Moods, every mood with a mix today in the moods' fixed order.
    pub moods: Vec<BrowseTile>,
    pub no_results: Option<NoResults>,
    /// The context song rows play under.
    pub context_name: String,
    pub current_key: Option<String>,
    pub is_playing: bool,
}

fn tile(
    title: String,
    cover: Option<CoverKey>,
    destination: Route,
    tracks: &[Track],
    artist: Option<String>,
) -> BrowseTile {
    BrowseTile {
        title,
        cover,
        destination,
        song_count: tracks.len(),
        subtitle: strings::fmt(
            strings::song_count(tracks.len() as i64),
            &[&crate::model::shell::grouped(tracks.len() as i64)],
        ),
        artist,
        mosaic_ids: moods::mosaic_covers(tracks),
    }
}

fn first_cover(tracks: &[Track]) -> Option<CoverKey> {
    tracks
        .first()
        .map(|track| CoverKey::Track(track.key.clone()))
}

/// Browse tiles: every folder in library order, then the eight albums with most songs.
pub fn browse_tiles(library: &Library) -> Vec<BrowseTile> {
    let mut result: Vec<BrowseTile> = library
        .folders
        .iter()
        .map(|folder| {
            tile(
                folder.name.clone(),
                first_cover(&folder.tracks),
                Route::Folder(folder.name.clone()),
                &folder.tracks,
                None,
            )
        })
        .collect();
    let mut albums: Vec<&Album> = library.albums.iter().collect();
    albums.sort_by_key(|album| Reverse(album.tracks.len()));
    result.extend(albums.into_iter().take(8).map(|album| {
        tile(
            album.name.clone(),
            first_cover(&album.tracks),
            Route::Album(album.key.clone()),
            &album.tracks,
            Some(album.artist.clone()),
        )
    }));
    result
}

/// One tile per genre, in the service's order (biggest first).
pub fn genre_tiles(genres: &[Genre]) -> Vec<BrowseTile> {
    genres
        .iter()
        .map(|genre| {
            tile(
                genre.name.clone(),
                first_cover(&genre.tracks),
                Route::Genre(genre.key.clone()),
                &genre.tracks,
                None,
            )
        })
        .collect()
}

/// The Home and Browse mood tiles from MoodModels.kt, as Browse tiles. The mood's description is
/// the tile's `artist`, as in the Kotlin model.
pub fn mood_tiles(tiles: &[MoodTile]) -> Vec<BrowseTile> {
    tiles
        .iter()
        .map(|mood| BrowseTile {
            title: mood.name.clone(),
            cover: moods::first_cover(&mood.tracks),
            destination: Route::Mood(mood.mood.id().to_string()),
            song_count: mood.tracks.len(),
            subtitle: strings::fmt(
                strings::song_count(mood.tracks.len() as i64),
                &[&crate::model::shell::grouped(mood.tracks.len() as i64)],
            ),
            artist: Some(mood.description.clone()),
            mosaic_ids: mood.mosaic_ids.clone(),
        })
        .collect()
}

fn result_row(
    title: String,
    subtitle: String,
    cover: Option<CoverKey>,
    mosaic_ids: Vec<CoverKey>,
    destination: Route,
    cookie: bool,
) -> ResultRow {
    ResultRow {
        title,
        subtitle,
        cover,
        mosaic_ids,
        destination,
        cookie,
    }
}

/// Finds a query with the ported search ranking, then cuts each kind to what Search shows.
pub fn search(
    library: &Library,
    genres: Option<&[Genre]>,
    mood_tiles: &[BrowseTile],
    query: &str,
) -> SearchResults {
    let found = library_search::find(library, query);
    let searchable = title_cleaner::searchable(query);
    let genres_found = genres.unwrap_or_default();
    let matching_genres: Vec<&Genre> = library_search::matching(
        genres_found,
        &searchable,
        |genre| genre.name.clone(),
        |_| String::new(),
    )
    .into_iter()
    .take(3)
    .collect();
    let matching_moods = library_search::matching(
        mood_tiles,
        &searchable,
        |tile| tile.title.clone(),
        |_| String::new(),
    )
    .into_iter()
    .take(3)
    .cloned()
    .collect::<Vec<_>>();

    let mut rows = Vec::new();
    for artist in found.artists.iter().take(5) {
        rows.push(result_row(
            artist.name.clone(),
            strings::SEARCH_RESULT_ARTIST.to_string(),
            first_cover(&artist.tracks),
            Vec::new(),
            Route::Artist(artist.key.clone()),
            true,
        ));
    }
    for album in found.albums.iter().take(10) {
        rows.push(result_row(
            album.name.clone(),
            strings::fmt(strings::SEARCH_RESULT_ALBUM, &[&album.artist]),
            first_cover(&album.tracks),
            Vec::new(),
            Route::Album(album.key.clone()),
            false,
        ));
    }
    for folder in &found.folders {
        rows.push(result_row(
            folder.name.clone(),
            strings::SEARCH_RESULT_PLAYLIST.to_string(),
            None,
            moods::mosaic_covers(&folder.tracks),
            Route::Folder(folder.name.clone()),
            false,
        ));
    }
    for mood in &matching_moods {
        rows.push(result_row(
            mood.title.clone(),
            strings::SEARCH_RESULT_MOOD.to_string(),
            None,
            mood.mosaic_ids.clone(),
            mood.destination.clone(),
            false,
        ));
    }
    for genre in &matching_genres {
        rows.push(result_row(
            genre.name.clone(),
            strings::SEARCH_RESULT_GENRE.to_string(),
            None,
            moods::mosaic_covers(&genre.tracks),
            Route::Genre(genre.key.clone()),
            false,
        ));
    }

    SearchResults {
        tracks: found.tracks,
        artists: found.artists.into_iter().take(5).collect(),
        albums: found.albums.into_iter().take(10).collect(),
        folders: found.folders,
        genres: matching_genres.into_iter().cloned().collect(),
        moods: matching_moods,
        rows,
    }
}

/// Builds the Search screen's state from the snapshots it reads.
pub fn build(
    library: &Library,
    feed: &Feed,
    genres: Option<&[Genre]>,
    player: &PlayerState,
    query: &str,
) -> SearchModel {
    let genre_tiles = genres.map(genre_tiles).unwrap_or_default();
    let mood_tiles = mood_tiles(&moods::mood_tiles(&feed.mood_mixes, library));
    let results = (!query.trim().is_empty()).then(|| search(library, genres, &mood_tiles, query));
    let no_results = results
        .as_ref()
        .filter(|results| results.is_empty())
        .map(|_| NoResults {
            title: strings::fmt(strings::SEARCH_NO_RESULTS_TITLE, &[&query]),
            body: strings::SEARCH_NO_RESULTS_BODY.to_string(),
        });
    SearchModel {
        query: query.to_string(),
        results,
        tiles: browse_tiles(library),
        genres: genre_tiles,
        moods: mood_tiles,
        no_results,
        context_name: strings::CONTEXT_SEARCH_RESULTS.to_string(),
        current_key: player.current_key.clone(),
        is_playing: player.playing,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::RawTrack;
    use attic_core::genres::Genre;
    use attic_core::library_builder;
    use attic_core::title_cleaner;
    use attic_radio::mood_mixes::{Mix, Mood};

    use super::*;

    fn raw(id: i64, path: &str, file: &str, title: &str, artist: &str, album: &str) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: path.to_string(),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            cd_track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: None,
            composer: None,
            genre: None,
            path: PathBuf::new(),
            modified_sec: 0,
            size_bytes: 0,
        }
    }

    fn library(rows: &[RawTrack]) -> Library {
        library_builder::build(rows, Some("Music"))
    }

    fn mood_mix(keys: Vec<String>) -> Mix {
        Mix {
            mood: Mood::Chill,
            keys,
        }
    }

    fn feed_with_mix(keys: Vec<String>) -> Feed {
        Feed {
            mood_mixes: vec![mood_mix(keys)],
            ..Feed::default()
        }
    }

    fn genre(name: &str, tracks: Vec<Track>) -> Genre {
        Genre {
            key: title_cleaner::normalize(name),
            name: name.to_string(),
            tracks,
            albums: Vec::new(),
        }
    }

    #[test]
    fn a_large_folder_groups_its_song_count() {
        let rows: Vec<RawTrack> = (0..1234)
            .map(|i| {
                raw(
                    i + 1,
                    "Music/Carvaan/",
                    &format!("{i}.mp3"),
                    &format!("Song {i}"),
                    "Mira",
                    "Album",
                )
            })
            .collect();
        let library = library(&rows);
        let tiles = browse_tiles(&library);
        assert_eq!(tiles[0].subtitle, "1,234 songs");
    }

    #[test]
    fn blank_query_shows_folders_moods_genres_and_biggest_albums() {
        let rows = vec![
            raw(1, "Music/Bollywood/", "a.mp3", "Song A", "Mira", "Small"),
            raw(2, "Music/Bollywood/", "b.mp3", "Song B", "Mira", "Big"),
            raw(3, "Music/Bollywood/", "c.mp3", "Song C", "Mira", "Big"),
            raw(4, "Music/Bollywood/", "d.mp3", "Song D", "Mira", "Big"),
            raw(5, "Music/Bollywood/", "e.mp3", "Song E", "Mira", "Big"),
            raw(6, "Music/Bollywood/", "f.mp3", "Song F", "Mira", "Big"),
            raw(7, "Music/Bollywood/", "g.mp3", "Song G", "Mira", "Big"),
            raw(8, "Music/Bollywood/", "h.mp3", "Song H", "Mira", "Big"),
        ];
        let library = library(&rows);
        let keys = library.tracks.iter().map(|t| t.key.clone()).collect();
        let feed = feed_with_mix(keys);
        let genres = vec![genre("Indie", library.tracks[..7].to_vec())];
        let model = build(
            &library,
            &feed,
            Some(&genres),
            &PlayerState::default(),
            "   ",
        );

        assert_eq!(model.query, "   ");
        assert!(model.results.is_none());
        assert!(model.no_results.is_none());
        assert_eq!(model.tiles.len(), 3);
        assert_eq!(model.tiles[0].title, "Bollywood");
        assert_eq!(
            model.tiles[0].destination,
            Route::Folder("Bollywood".to_string())
        );
        assert_eq!(model.tiles[0].song_count, 8);
        assert_eq!(model.tiles[0].subtitle, "8 songs");
        assert_eq!(model.tiles[1].title, "Big");
        assert_eq!(model.tiles[2].title, "Small");
        assert_eq!(model.tiles[1].artist.as_deref(), Some("Mira"));
        assert_eq!(model.genres.len(), 1);
        assert_eq!(
            model.genres[0].destination,
            Route::Genre("indie".to_string())
        );
        assert_eq!(model.moods.len(), 1);
        assert_eq!(model.moods[0].title, "Chill");
        assert_eq!(
            model.moods[0].cover,
            Some(CoverKey::Track(library.tracks[0].key.clone()))
        );
        assert_eq!(model.moods[0].artist.as_deref(), Some("Slow and easy"));
        assert_eq!(model.moods[0].destination, Route::Mood("chill".to_string()));
        assert_eq!(model.moods[0].song_count, 8);
        assert_eq!(model.context_name, "Search results");
    }

    #[test]
    fn query_cuts_kinds_and_keeps_ranking() {
        let mut rows = vec![
            raw(
                1,
                "Music/Artists/",
                "a.mp3",
                "Believer One",
                "Believer Band",
                "Believer Album",
            ),
            raw(
                2,
                "Music/Artists/",
                "b.mp3",
                "Song Believer",
                "Someone",
                "Other",
            ),
            raw(
                3,
                "Music/Artists/",
                "c.mp3",
                "Far Away",
                "Believer Too",
                "Other",
            ),
        ];
        for i in 4..12 {
            rows.push(raw(
                i,
                "Music/Artists/",
                &format!("{i}.mp3"),
                &format!("Believer Song {i}"),
                "Someone",
                &format!("Believer Album {i}"),
            ));
        }
        let library = library(&rows);
        let genres: Vec<Genre> = (0..5)
            .map(|i| genre(&format!("Believer Genre {i}"), library.tracks.clone()))
            .collect();
        let keys = library.tracks.iter().map(|t| t.key.clone()).collect();
        let feed = feed_with_mix(keys);
        let model = build(
            &library,
            &feed,
            Some(&genres),
            &PlayerState::default(),
            "Believer",
        );
        let results = model.results.as_ref().expect("a query has results");

        assert_eq!(results.tracks[0].title, "Believer One");
        assert!(results.tracks[1].title.starts_with("Believer Song"));
        assert!(
            results
                .tracks
                .iter()
                .any(|track| track.title == "Song Believer")
        );
        assert_eq!(
            results.tracks.last().map(|track| track.title.as_str()),
            Some("Far Away")
        );
        assert_eq!(results.artists.len(), 2);
        assert!(results.albums.len() <= 10);
        assert_eq!(results.genres.len(), 3);
        assert!(
            results.moods.is_empty(),
            "moods match their names, not the query's songs"
        );
        assert_eq!(
            results.rows.len(),
            2 + results.albums.len() + results.folders.len() + 3
        );
        assert_eq!(results.rows[0].title, "Believer Band");
        assert_eq!(results.rows[0].subtitle, "Artist");
        assert!(results.rows[0].cookie);
        assert_eq!(
            results.rows[0].destination,
            Route::Artist(results.artists[0].key.clone())
        );
        assert_eq!(
            results.rows[2].subtitle,
            strings::fmt(strings::SEARCH_RESULT_ALBUM, &[&results.albums[0].artist])
        );
        assert_eq!(
            results.rows[2].destination,
            Route::Album(results.albums[0].key.clone())
        );
        assert!(
            results
                .rows
                .iter()
                .any(|row| row.subtitle == "Genre" && row.title == "Believer Genre 0")
        );
        assert!(!results.is_empty());
    }

    #[test]
    fn mood_results_match_names_and_stop_at_three() {
        let rows: Vec<RawTrack> = (1..=8)
            .map(|i| {
                raw(
                    i,
                    "Music/Songs/",
                    &format!("{i}.mp3"),
                    "Album",
                    "Artist",
                    "Album",
                )
            })
            .collect();
        let library = library(&rows);
        let keys = library
            .tracks
            .iter()
            .map(|track| track.key.clone())
            .collect::<Vec<_>>();
        let feed = Feed {
            mood_mixes: Mood::ALL
                .into_iter()
                .map(|mood| Mix {
                    mood,
                    keys: keys.clone(),
                })
                .collect(),
            ..Feed::default()
        };
        let model = build(&library, &feed, None, &PlayerState::default(), "c");
        let results = model.results.as_ref().expect("a query has results");

        assert_eq!(results.moods.len(), 3);
        assert_eq!(results.moods[0].title, "Chill");
        assert_eq!(results.moods[1].title, "Energetic");
        assert_eq!(results.moods[2].title, "Focus");
        assert_eq!(
            results
                .rows
                .iter()
                .filter(|row| row.subtitle == "Mood")
                .count(),
            3
        );
        assert!(
            results
                .rows
                .iter()
                .any(|row| row.subtitle == "Mood" && row.title == "Chill")
        );
    }

    #[test]
    fn no_results_shows_the_query_in_the_title() {
        let library = library(&[raw(1, "Music/", "a.mp3", "Song", "Artist", "Album")]);
        let model = build(
            &library,
            &Feed::default(),
            None,
            &PlayerState::default(),
            "lantrens",
        );
        let results = model.results.as_ref().expect("a query has results");
        let no_results = model.no_results.as_ref().expect("nothing matched");

        assert!(results.is_empty());
        assert_eq!(no_results.title, "No results for “lantrens”");
        assert_eq!(no_results.body, "Check the spelling, or try fewer words.");
        assert_eq!(
            model.tiles.len(),
            1,
            "Browse tiles are built even for a no-results query"
        );
        assert!(model.genres.is_empty());
        assert!(model.moods.is_empty());
    }

    #[test]
    fn accents_and_secondary_text_match_genres_and_moods() {
        let rows = vec![raw(1, "Music/", "a.mp3", "Día delicia", "Artist", "Album")];
        let library = library(&rows);
        let genres = vec![genre("Día especial", library.tracks.clone())];
        let keys = library.tracks.iter().map(|t| t.key.clone()).collect();
        let mut feed = feed_with_mix(keys);
        feed.mood_mixes[0].mood = Mood::Happy;
        let model = build(
            &library,
            &feed,
            Some(&genres),
            &PlayerState::default(),
            "dia",
        );
        let results = model.results.as_ref().expect("a query has results");

        assert_eq!(results.tracks.len(), 1);
        assert_eq!(results.genres.len(), 1);
        assert!(results.moods.is_empty(), "the Happy mix is not named dia");
    }

    #[test]
    fn player_snapshot_marks_the_current_result() {
        let rows = vec![raw(1, "Music/", "a.mp3", "Song", "Artist", "Album")];
        let library = library(&rows);
        let player = PlayerState {
            current_key: Some(library.tracks[0].key.clone()),
            playing: true,
            ..PlayerState::default()
        };
        let model = build(&library, &Feed::default(), None, &player, "Song");

        assert_eq!(model.current_key, player.current_key);
        assert!(model.is_playing);
    }
}
