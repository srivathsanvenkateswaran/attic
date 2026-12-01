//! Port of data/LibrarySearch.kt. Finds a query in song titles, artists, albums and folder
//! playlists, ignoring case and accents. Names that start with the query come first, then names
//! that contain it, then matches in the secondary text.

use crate::{Album, Artist, FolderPlaylist, Library, Track, title_cleaner};

/// The four lists the Search screen shows, best matches first in each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    pub tracks: Vec<Track>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub folders: Vec<FolderPlaylist>,
}

/// Finds a query in the library's songs, artists, albums and folder playlists.
pub fn find(library: &Library, query: &str) -> Found {
    let q = title_cleaner::searchable(query);
    Found {
        tracks: matching(
            &library.tracks,
            &q,
            |track| track.title.clone(),
            |track| {
                format!(
                    "{} {}",
                    track.artist,
                    track.album.clone().unwrap_or_default()
                )
            },
        )
        .into_iter()
        .cloned()
        .collect(),
        artists: matching(
            &library.artists,
            &q,
            |artist| artist.name.clone(),
            |_| String::new(),
        )
        .into_iter()
        .cloned()
        .collect(),
        albums: matching(
            &library.albums,
            &q,
            |album| album.name.clone(),
            |album| album.artist.clone(),
        )
        .into_iter()
        .cloned()
        .collect(),
        folders: matching(
            &library.folders,
            &q,
            |folder| folder.name.clone(),
            |_| String::new(),
        )
        .into_iter()
        .cloned()
        .collect(),
    }
}

/// Items whose name holds `q` (already [`title_cleaner::searchable`]), best matches first.
pub fn matching<'a, T, N, A>(items: &'a [T], q: &str, name: N, also: A) -> Vec<&'a T>
where
    N: Fn(&T) -> String,
    A: Fn(&T) -> String,
{
    let mut scored: Vec<(&T, u8)> = Vec::new();
    for item in items {
        let primary = title_cleaner::searchable(&name(item));
        let rank = if primary.starts_with(q) {
            0
        } else if primary.contains(q) {
            1
        } else if title_cleaner::searchable(&also(item)).contains(q) {
            2
        } else {
            continue;
        };
        scored.push((item, rank));
    }
    scored.sort_by_key(|(_, rank)| *rank);
    scored.into_iter().map(|(item, _)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_builder;
    use crate::library_scope::test_support::raw;

    #[test]
    fn titles_rank_starts_then_contains_then_secondary_text() {
        let rows = vec![
            raw(1, "Music/", "a.mp3")
                .title("Believer Song")
                .artist("Imagine Dragons")
                .album("Evolve")
                .build(),
            raw(2, "Music/", "b.mp3")
                .title("Song Believer")
                .artist("Someone Else")
                .album("Other")
                .build(),
            raw(3, "Music/", "c.mp3")
                .title("Unknown")
                .artist("Believer Band")
                .album("Other")
                .build(),
            raw(4, "Music/", "d.mp3")
                .title("Far Away")
                .artist("Nobody")
                .album("Here")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        let found = find(&lib, "Believer");
        let titles = found
            .tracks
            .iter()
            .map(|track| track.title.as_str())
            .collect::<Vec<_>>();
        assert_eq!(titles, vec!["Believer Song", "Song Believer", "Unknown"]);
    }

    #[test]
    fn search_folds_accents_and_punctuation() {
        let rows = vec![
            raw(1, "Music/", "a.mp3")
                .title("Día delÍcia")
                .artist("A")
                .album("B")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        assert_eq!(find(&lib, "dia delicia").tracks.len(), 1);
        assert_eq!(find(&lib, "DÍA").tracks.len(), 1);
    }

    #[test]
    fn folders_and_albums_are_searchable() {
        let rows = vec![
            raw(1, "Music/Bollywood/", "a.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        let found = find(&lib, "bollywood");
        assert_eq!(found.folders.len(), 1);
        assert!(found.tracks.is_empty());
        let albums = find(&lib, "Arijit");
        assert_eq!(albums.albums.len(), 1);
        assert_eq!(albums.albums[0].artist, "Arijit Singh");
    }

    #[test]
    fn matching_works_on_any_list_with_a_name() {
        let words = vec!["Kesariya", "Sakariya", "Yellow"];
        let q = title_cleaner::searchable("kesar");
        assert_eq!(
            matching(&words, &q, |word| (*word).to_string(), |_| String::new()),
            vec![&"Kesariya"]
        );
    }
}
