//! Port of data/LibraryBuilder.kt. Turns raw scan rows into the albums, artists and folder playlists
//! the app shows. Folder meaning is read below each song's library root, picked by [`super::library_scope::roots`].

use std::collections::{HashMap, HashSet};

use crate::{
    Album, Artist, FolderPlaylist, Library, RawTrack, Track,
    library_scope::{self, FolderKind},
    title_cleaner,
};

const VARIOUS_ARTISTS: &str = "Various Artists";
const UNKNOWN_ARTIST: &str = "Unknown artist";

struct Draft<'a> {
    raw: &'a RawTrack,
    top_folder: Option<String>,
    kind: Option<FolderKind>,
    title: String,
    artist: String,
    credits: Vec<String>,
    album: Option<String>,
    track_number: Option<i32>,
    /** Who the album belongs to: the album artist tag, else the artist or Various Artists folder. */
    owner: Option<String>,
    album_key: Option<String>,
}

impl Draft<'_> {
    fn is_playlist(&self) -> bool {
        self.kind == Some(FolderKind::Playlist)
    }

    fn owner_key(&self) -> Option<String> {
        self.owner.as_deref().map(title_cleaner::normalize)
    }
}

/** Builds the library from a scan. `root` fixes one library root; `None` picks one per song. */
pub fn build(rows: &[RawTrack], root: Option<&str>) -> Library {
    // A key is a path relative to its volume, so the same path on two volumes would collide.
    // Keep the primary volume's copy, which is the one a key pointed at before SD cards counted.
    let mut unique: Vec<RawTrack> = Vec::with_capacity(rows.len());
    let mut positions: HashMap<String, usize> = HashMap::with_capacity(rows.len());
    for row in rows {
        let key = track_key(row);
        match positions.get(&key) {
            Some(&index)
                if row.volume == RawTrack::PRIMARY_VOLUME
                    && unique[index].volume != RawTrack::PRIMARY_VOLUME =>
            {
                unique[index] = row.clone();
            }
            Some(_) => {}
            None => {
                positions.insert(key, unique.len());
                unique.push(row.clone());
            }
        }
    }

    let found_roots = if root.is_none() {
        Some(library_scope::roots(&unique))
    } else {
        None
    };
    let paths: Vec<Vec<String>> = unique
        .iter()
        .map(|raw| {
            let chosen = match root {
                Some(root) => root.to_string(),
                None => found_roots
                    .as_ref()
                    .and_then(|roots| roots.get(raw))
                    .unwrap_or_default()
                    .to_string(),
            };
            library_scope::path_in_root(&raw.relative_path, &chosen)
        })
        .collect();

    // A folder's kind depends on all of its songs, so it is settled before any one song is read.
    let mut by_folder: HashMap<String, Vec<&RawTrack>> = HashMap::new();
    for (raw, path) in unique.iter().zip(&paths) {
        if let Some(name) = path.first() {
            by_folder.entry(name.clone()).or_default().push(raw);
        }
    }
    let kinds: HashMap<String, FolderKind> = by_folder
        .into_iter()
        .map(|(name, rows)| {
            let kind = library_scope::folder_kind_refs(&name, &rows);
            (name, kind)
        })
        .collect();

    let mut drafts: Vec<Draft<'_>> = unique
        .iter()
        .zip(&paths)
        .map(|(raw, path_parts)| {
            let kind = path_parts.first().and_then(|name| kinds.get(name)).copied();
            draft(raw, path_parts, kind)
        })
        .collect();

    // Folder names are the most reliable spelling of an artist, so they seed the name table.
    let mut names = ArtistNames::default();
    let mut folders = HashSet::new();
    for folder in drafts
        .iter()
        .filter(|draft| draft.kind == Some(FolderKind::Artist))
        .filter_map(|draft| draft.top_folder.clone())
    {
        if folders.insert(folder.clone()) {
            names.add_folder(&folder);
        }
    }
    for name in drafts
        .iter()
        .flat_map(|draft| draft.credits.iter().cloned())
    {
        names.add_credit(&name);
    }
    let album_artists: Vec<String> = drafts
        .iter()
        .flat_map(|draft| names.owner_credits(draft.raw.album_artist.as_deref()))
        .collect();
    for name in album_artists {
        names.add_album_artist(&name);
    }

    assign_album_keys(&mut drafts);
    let junk_numbers = junk_track_number_albums(&drafts);

    let mut tracks: Vec<Track> = drafts
        .iter()
        .map(|draft| {
            let credit_keys: Vec<String> = draft
                .credits
                .iter()
                .map(|name| title_cleaner::normalize(name))
                .collect();
            let folder_key = match (draft.kind, &draft.top_folder) {
                (Some(FolderKind::Artist), Some(folder)) => Some(title_cleaner::normalize(folder)),
                _ => None,
            };
            let album_artist_keys: Vec<String> = names
                .owner_credits(draft.raw.album_artist.as_deref())
                .iter()
                .map(|name| title_cleaner::normalize(name))
                .collect();
            let mut artist_keys = folder_key
                .into_iter()
                .chain(credit_keys)
                .chain(album_artist_keys)
                .collect::<Vec<_>>();
            let mut distinct = Vec::new();
            for key in artist_keys.drain(..) {
                if !key.is_empty()
                    && key != title_cleaner::normalize(VARIOUS_ARTISTS)
                    && !distinct.contains(&key)
                {
                    distinct.push(key);
                }
            }
            Track {
                key: track_key(draft.raw),
                media_id: draft.raw.media_id,
                title: draft.title.clone(),
                artist: draft.artist.clone(),
                artist_keys: distinct,
                album: draft.album.clone(),
                album_key: draft.album_key.clone(),
                folder: draft.top_folder.clone(),
                track_number: draft.track_number.filter(|_| {
                    !draft
                        .album_key
                        .as_ref()
                        .is_some_and(|key| junk_numbers.contains(key))
                }),
                duration_ms: draft.raw.duration_ms,
                year: draft.raw.year,
                date_added_sec: draft.raw.date_added_sec,
                genre: title_cleaner::genre(draft.raw.genre.as_deref()),
                composer: library_scope::tag_or_null(draft.raw.composer.as_deref())
                    .map(|name| title_cleaner::dedupe_credits(&name)),
                path: draft.raw.path.clone(),
            }
        })
        .collect();
    tracks.sort_by(|a, b| case_insensitive(&a.title, &b.title));

    let albums = build_albums(&tracks, &drafts, &names);
    let artists = build_artists(&tracks, &albums, &names);
    let playlist_keys: HashSet<String> = drafts
        .iter()
        .filter(|draft| draft.is_playlist())
        .map(|draft| track_key(draft.raw))
        .collect();
    let mut by_playlist: HashMap<String, Vec<Track>> = HashMap::new();
    for track in tracks
        .iter()
        .filter(|track| playlist_keys.contains(&track.key))
    {
        if let Some(folder) = &track.folder {
            by_playlist
                .entry(folder.clone())
                .or_default()
                .push(track.clone());
        }
    }
    let mut folders: Vec<FolderPlaylist> = by_playlist
        .into_iter()
        .map(|(name, tracks)| FolderPlaylist { name, tracks })
        .collect();
    folders.sort_by(|a, b| a.name.cmp(&b.name));

    Library::new(tracks, albums, artists, folders)
}

fn track_key(row: &RawTrack) -> String {
    format!("{}{}", row.relative_path, row.display_name)
}

fn case_insensitive(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

fn draft<'a>(raw: &'a RawTrack, path_parts: &[String], kind: Option<FolderKind>) -> Draft<'a> {
    let top_folder = path_parts.first().cloned();
    let is_playlist = kind == Some(FolderKind::Playlist);

    let tag_title_raw = raw
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(title_cleaner::strip_youtube_id);
    let tag_artist = library_scope::tag_or_null(raw.artist.as_deref());

    // MediaStore fills a missing album with the parent folder's name, so that is not a real tag.
    let parent_folder = match path_parts.last() {
        Some(last) => last.clone(),
        None => {
            let trimmed = raw.relative_path.trim_matches('/');
            trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
        }
    };
    let tag_album = library_scope::tag_or_null(raw.album.as_deref());
    let album_is_placeholder = tag_album.is_none()
        || (path_parts.len() <= 1 && tag_album.as_deref() == Some(parent_folder.as_str()));
    let album = if !album_is_placeholder {
        tag_album
    } else if path_parts.len() >= 2 {
        Some(path_parts[1].clone())
    } else {
        None
    };

    let file_title = title_cleaner::title_from_filename(&raw.display_name);
    // MediaStore also fills a missing title, with the raw filename stem. Treat that as no tag.
    let stem = raw
        .display_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(&raw.display_name);
    let tag_stem = title_cleaner::strip_youtube_id(stem);
    let tag_title = tag_title_raw.filter(|title| title != &tag_stem);
    let folder_artist = if kind == Some(FolderKind::Artist) {
        top_folder.clone()
    } else {
        None
    };

    let (title, artist, credits) = if album.is_none() && is_playlist {
        let rip = title_cleaner::parse_rip(
            tag_title.as_deref().unwrap_or(&file_title),
            tag_artist.as_deref(),
        );
        (
            rip.title,
            rip.artist.unwrap_or_else(|| UNKNOWN_ARTIST.to_string()),
            rip.credits,
        )
    } else {
        let tag_credits = tag_artist
            .as_deref()
            .map(|artist| title_cleaner::split_credits(artist, false))
            .unwrap_or_default();
        let mut names = tag_credits.clone();
        if let Some(folder) = &folder_artist {
            names.push(folder.clone());
        }
        let title =
            title_cleaner::strip_artist_prefix(tag_title.as_deref().unwrap_or(&file_title), &names);
        let artist = match tag_artist.as_deref() {
            Some(artist) => title_cleaner::dedupe_credits(artist),
            None => folder_artist.unwrap_or_else(|| UNKNOWN_ARTIST.to_string()),
        };
        (title, artist, tag_credits)
    };

    // Some rips tag every song as track 63, so a number past any real soundtrack's length is noise.
    let tagged_number = raw
        .cd_track_number
        .as_deref()
        .map(|value| {
            value
                .split_once('/')
                .map(|(number, _)| number)
                .unwrap_or(value)
        })
        .map(str::trim)
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|number| (1..=40).contains(number));
    let track_number =
        tagged_number.or_else(|| title_cleaner::track_number_from_filename(&raw.display_name));

    let album_artist = library_scope::tag_or_null(raw.album_artist.as_deref());
    let owner = album_artist.or_else(|| {
        if matches!(kind, Some(FolderKind::Artist | FolderKind::Various)) {
            top_folder.clone()
        } else {
            None
        }
    });

    Draft {
        raw,
        top_folder,
        kind,
        title,
        artist,
        credits,
        album,
        track_number,
        owner,
        album_key: None,
    }
}

/**
 * Same album name under one owner is one album, where the owner is the album artist tag or else
 * the artist folder. The album artist comes first so a compilation filed under each performer's
 * folder stays one album. A song with no owner, such as a single in a playlist folder, joins the
 * one owned album of that name, so "Yeh Jawaani Hai Deewani" in Hindi/ merges with the full album.
 */
fn assign_album_keys(drafts: &mut [Draft<'_>]) {
    for draft in drafts.iter_mut() {
        if let (Some(album), Some(owner_key)) = (draft.album.as_deref(), draft.owner_key()) {
            draft.album_key = Some(format!("{}|{}", title_cleaner::normalize(album), owner_key));
        }
    }
    let mut keys_by_name: HashMap<String, Vec<String>> = HashMap::new();
    for draft in drafts.iter() {
        if let (Some(album), Some(key)) = (draft.album.as_deref(), draft.album_key.as_deref()) {
            let keys = keys_by_name
                .entry(title_cleaner::normalize(album))
                .or_default();
            if !keys.iter().any(|candidate| candidate == key) {
                keys.push(key.to_string());
            }
        }
    }
    for draft in drafts.iter_mut() {
        if draft.album.is_some() && draft.owner.is_none() {
            let name = title_cleaner::normalize(draft.album.as_deref().unwrap_or_default());
            let single = keys_by_name.get(&name).and_then(|keys| {
                if keys.len() == 1 {
                    Some(keys[0].clone())
                } else {
                    None
                }
            });
            draft.album_key = Some(single.unwrap_or_else(|| format!("{name}|")));
        }
    }
}

/** A number shared across a whole album says nothing about order. */
fn junk_track_number_albums(drafts: &[Draft<'_>]) -> HashSet<String> {
    let mut by_album: HashMap<String, Vec<i32>> = HashMap::new();
    for draft in drafts.iter().filter(|draft| draft.album_key.is_some()) {
        if let Some(number) = draft.track_number {
            by_album
                .entry(draft.album_key.clone().unwrap_or_default())
                .or_default()
                .push(number);
        }
    }
    by_album
        .into_iter()
        .filter(|(_, numbers)| {
            numbers.len() > 1 && numbers.iter().all(|number| *number == numbers[0])
        })
        .map(|(key, _)| key)
        .collect()
}

fn build_albums(tracks: &[Track], drafts: &[Draft<'_>], names: &ArtistNames) -> Vec<Album> {
    let draft_by_key: HashMap<String, &Draft<'_>> = drafts
        .iter()
        .map(|draft| (track_key(draft.raw), draft))
        .collect();
    let mut by_album: HashMap<String, Vec<&Track>> = HashMap::new();
    for track in tracks.iter().filter(|track| track.album_key.is_some()) {
        by_album
            .entry(track.album_key.clone().unwrap_or_default())
            .or_default()
            .push(track);
    }
    let mut albums: Vec<Album> = by_album
        .into_iter()
        .map(|(key, list)| {
            let mut ordered: Vec<Track> = list.iter().map(|track| (*track).clone()).collect();
            ordered.sort_by(|a, b| {
                match (a.track_number, b.track_number) {
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (Some(x), Some(y)) => x.cmp(&y),
                    (None, None) => std::cmp::Ordering::Equal,
                }
                .then_with(|| case_insensitive(&a.title, &b.title))
            });

            let owner = list
                .iter()
                .filter_map(|track| draft_by_key.get(track.key.as_str()))
                .find_map(|draft| draft.owner.clone());
            let owner_key = owner.as_deref().map(title_cleaner::normalize);
            let various_key = title_cleaner::normalize(VARIOUS_ARTISTS);
            let is_various = owner_key.as_deref() == Some(various_key.as_str());
            // "Pritam, Arijit Singh" as album artist: the album shows both and opens Pritam's page.
            let owner_credits = names.owner_credits(owner.as_deref());
            let lead_key = owner_credits
                .first()
                .map(|name| title_cleaner::normalize(name));
            let artist = if is_various {
                VARIOUS_ARTISTS.to_string()
            } else if owner_credits.len() == 1 {
                lead_key
                    .as_ref()
                    .and_then(|key| names.display(key))
                    .unwrap_or_else(|| owner_credits[0].clone())
            } else if owner.is_some() {
                title_cleaner::dedupe_credits(owner.as_deref().unwrap_or_default())
            } else {
                list[0].artist.clone()
            };
            Album {
                key,
                name: list[0].album.clone().unwrap_or_default(),
                artist,
                artist_key: if is_various { None } else { lead_key },
                tracks: ordered,
                year: list.iter().filter_map(|track| track.year).max(),
            }
        })
        .collect();
    albums.sort_by_key(|album| album.name.to_lowercase());
    albums
}

fn build_artists(tracks: &[Track], albums: &[Album], names: &ArtistNames) -> Vec<Artist> {
    let mut tracks_by_artist: HashMap<String, Vec<Track>> = HashMap::new();
    for track in tracks {
        for key in &track.artist_keys {
            tracks_by_artist
                .entry(key.clone())
                .or_default()
                .push(track.clone());
        }
    }
    let mut artists: Vec<Artist> = tracks_by_artist
        .into_iter()
        .filter_map(|(key, list)| {
            let name = names.display(&key)?;
            let own: HashSet<&str> = list
                .iter()
                .filter_map(|track| track.album_key.as_deref())
                .collect();
            let mut artist_albums: Vec<Album> = albums
                .iter()
                .filter(|album| own.contains(album.key.as_str()))
                .cloned()
                .collect();
            artist_albums.sort_by(|a, b| {
                let a_lead = a.artist_key.as_deref() == Some(key.as_str());
                let b_lead = b.artist_key.as_deref() == Some(key.as_str());
                b_lead
                    .cmp(&a_lead)
                    .then_with(|| b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0)))
            });
            Some(Artist {
                key,
                name,
                tracks: list,
                albums: artist_albums,
            })
        })
        .collect();
    artists.sort_by_key(|artist| artist.name.to_lowercase());
    artists
}

/** Picks one spelling per artist across "A.R. RAHMAN", "A.R. Rahman" and the folder name. */
#[derive(Default)]
struct ArtistNames {
    folders: HashMap<String, String>,
    credits: HashMap<String, HashMap<String, usize>>,
    album_artists: HashMap<String, String>,
}

impl ArtistNames {
    fn add_folder(&mut self, name: &str) {
        self.folders
            .insert(title_cleaner::normalize(name), name.to_string());
    }

    /**
     * The artists an album artist tag or owner folder names. A name an artist folder already
     * spells stays whole, so a "Simon & Garfunkel" folder isn't split in two. Various Artists
     * names nobody.
     */
    fn owner_credits(&self, owner: Option<&str>) -> Vec<String> {
        let name = match library_scope::tag_or_null(owner) {
            Some(name) => name,
            None => return Vec::new(),
        };
        let credits = if self.folders.contains_key(&title_cleaner::normalize(&name)) {
            vec![name]
        } else {
            title_cleaner::split_credits(&name, false)
        };
        credits
            .into_iter()
            .filter(|credit| {
                title_cleaner::normalize(credit) != title_cleaner::normalize(VARIOUS_ARTISTS)
            })
            .collect()
    }

    fn add_credit(&mut self, name: &str) {
        let key = title_cleaner::normalize(name);
        if key.is_empty() || key == title_cleaner::normalize(VARIOUS_ARTISTS) {
            return;
        }
        *self
            .credits
            .entry(key)
            .or_default()
            .entry(name.to_string())
            .or_default() += 1;
    }

    /** Only names an artist no folder or song credit spells, such as a soundtrack's composer. */
    fn add_album_artist(&mut self, name: &str) {
        self.album_artists
            .entry(title_cleaner::normalize(name))
            .or_insert_with(|| name.to_string());
    }

    fn display(&self, key: &str) -> Option<String> {
        if let Some(folder) = self.folders.get(key) {
            // "--" is a filename stand-in for a character a folder can't hold, as in "Axwell -- Ingrosso".
            if !folder.contains("--") {
                return Some(folder.clone());
            }
        }
        let best = self.credits.get(key).and_then(|counts| {
            counts
                .iter()
                .min_by(|(a_name, a_count), (b_name, b_count)| {
                    (a_name.to_uppercase() == a_name.as_str())
                        .cmp(&(b_name.to_uppercase() == b_name.as_str()))
                        .then_with(|| b_count.cmp(a_count))
                        .then_with(|| a_name.cmp(b_name))
                })
                .map(|(name, _)| name.clone())
        });
        best.or_else(|| self.folders.get(key).cloned())
            .or_else(|| self.album_artists.get(key).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library_scope::test_support::RawBuilder;

    fn raw(id: i64, path: &str, file: &str) -> RawBuilder {
        crate::library_scope::test_support::raw(id, &format!("Music/Offline/{path}"), file)
    }

    /** These tests are about tag cleanup, so they fix the owner's root instead of detecting one. */
    fn build(rows: &[RawTrack]) -> Library {
        super::build(rows, Some("Music/Offline/"))
    }

    fn rip(path: &str, title: &str, artist: &str) -> Track {
        let rows = vec![
            raw(1, &format!("{path}/"), "x [kTpyO8iwlSY].mp3")
                .title(title)
                .artist(artist)
                .album(path)
                .build(),
        ];
        build(&rows).tracks.into_iter().next().unwrap()
    }

    fn titles(lib: &Library) -> Vec<&str> {
        lib.tracks
            .iter()
            .map(|track| track.title.as_str())
            .collect()
    }

    fn artist_names(lib: &Library) -> Vec<&str> {
        lib.artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect()
    }

    #[test]
    fn strips_only_eleven_character_youtube_ids() {
        assert_eq!(
            title_cleaner::strip_youtube_id("Gulabi [kTpyO8iwlSY]"),
            "Gulabi"
        );
        assert_eq!(
            title_cleaner::strip_youtube_id("Sapphire [Remix]"),
            "Sapphire [Remix]"
        );
        assert_eq!(
            title_cleaner::strip_youtube_id("X [Official Video]"),
            "X [Official Video]"
        );
    }

    #[test]
    fn missing_tags_fall_back_to_the_cleaned_filename_and_folder_artist() {
        let rows = vec![
            raw(1, "Coldplay/Parachutes/", "05 Yellow [kTpyO8iwlSY].mp3")
                .artist("<unknown>")
                .album("Parachutes")
                .build(),
        ];
        let track = &build(&rows).tracks[0];
        assert_eq!(track.title, "Yellow");
        assert_eq!(track.artist, "Coldplay");
        assert_eq!(track.track_number, Some(5));
    }

    #[test]
    fn title_that_mediastore_copied_from_the_filename_is_cleaned_like_a_filename() {
        let rows = vec![
            raw(1, "Test Artist/Test Album/", "07 Fallback Song.mp3")
                .title("07 Fallback Song")
                .artist("<unknown>")
                .album("Test Album")
                .build(),
        ];
        let track = &build(&rows).tracks[0];
        assert_eq!(track.title, "Fallback Song");
        assert_eq!(track.artist, "Test Artist");
        assert_eq!(track.track_number, Some(7));
    }

    #[test]
    fn untagged_file_in_a_themed_folder_has_unknown_artist_and_no_album() {
        let rows = vec![
            raw(1, "Hindi/", "Gulabi [kTpyO8iwlSY].mp3").build(),
            raw(2, "Hindi/", "Kesariya [kTpyO8iwlSY].mp3")
                .title("Kesariya")
                .artist("T-Series")
                .build(),
        ];
        let lib = build(&rows);
        assert_eq!(
            vec!["Hindi"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        let gulabi = lib
            .tracks
            .iter()
            .find(|track| track.title == "Gulabi")
            .unwrap();
        assert_eq!(gulabi.artist, "Unknown artist");
        assert!(gulabi.album.is_none());
        assert!(gulabi.artist_keys.is_empty());
    }

    #[test]
    fn album_placeholder_from_mediastore_is_not_an_album() {
        let rows = vec![
            raw(1, "English/", "a.mp3")
                .title("Avicii - The Nights")
                .artist("Avicii")
                .album("English")
                .build(),
        ];
        let lib = build(&rows);
        assert!(lib.albums.is_empty());
        assert_eq!(
            vec!["English"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn themed_folders_are_playlists_not_artists() {
        let rows = vec![
            raw(1, "English/", "a.mp3")
                .title("Avicii - The Nights")
                .artist("Avicii")
                .album("English")
                .build(),
            raw(2, "Phonk/", "b.mp3")
                .title("KORDHELL - SOUL")
                .artist("KORDHELL")
                .album("Phonk")
                .build(),
        ];
        let lib = build(&rows);
        assert_eq!(
            vec!["English", "Phonk"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        let names = artist_names(&lib);
        assert!(!names.contains(&"English"));
        assert!(!names.contains(&"Phonk"));
        assert!(names.contains(&"Avicii"));
    }

    #[test]
    fn various_artists_is_not_an_artist_but_its_performers_are() {
        let rows = vec![
            raw(1, "Various Artists/Tamasha/", "x.mp3")
                .title("AGAR TUM SAATH HO")
                .artist("Alka Yagnik & Arijit Singh")
                .album("Tamasha")
                .build(),
        ];
        let lib = build(&rows);
        assert_eq!(vec!["Alka Yagnik", "Arijit Singh"], artist_names(&lib));
        assert_eq!("Various Artists", lib.albums[0].artist);
        assert!(lib.albums[0].artist_key.is_none());
    }

    #[test]
    fn artist_spellings_merge_and_folder_name_wins() {
        let rows = vec![
            raw(1, "A. R. Rahman/Roja/", "a.mp3")
                .title("Song")
                .artist("A. R. Rahman & Naresh Iyer")
                .album("Roja")
                .build(),
            raw(2, "Hindi/", "b.mp3")
                .title("Other")
                .artist("RASHID ALI, A.R. RAHMAN")
                .album("Jaane Tu")
                .build(),
            raw(3, "Tamil/", "c.mp3")
                .title("Third")
                .artist("A.R. Rahman, Sid Sriram")
                .album("Pathu Thala")
                .build(),
        ];
        let lib = build(&rows);
        let key = title_cleaner::normalize("A R Rahman");
        let rahman = lib.artists.iter().find(|artist| artist.key == key).unwrap();
        assert_eq!("A. R. Rahman", rahman.name);
        assert_eq!(3, rahman.tracks.len());
    }

    #[test]
    fn folder_stand_in_characters_defer_to_the_tagged_artist_spelling() {
        let rows = vec![
            raw(1, "Axwell -- Ingrosso/More Than You Know/", "a.mp3")
                .title("More Than You Know")
                .artist("Axwell /\\ Ingrosso, Sebastian Ingrosso")
                .album("More Than You Know")
                .build(),
        ];
        let lib = build(&rows);
        assert!(artist_names(&lib).contains(&"Axwell /\\ Ingrosso"));
        assert_eq!("Axwell /\\ Ingrosso", lib.albums[0].artist);
    }

    #[test]
    fn themed_single_joins_the_full_album_of_the_same_name() {
        let rows = vec![
            raw(1, "Various Artists/Yeh Jawaani Hai Deewani/", "a.mp3")
                .title("Balam Pichkari")
                .artist("Vishal Dadlani")
                .album("Yeh Jawaani Hai Deewani")
                .build(),
            raw(2, "Hindi/", "b [pnJriqNxpcc].mp3")
                .title("Subhanallah")
                .artist("Pritam, Sreeram")
                .album("Yeh Jawaani Hai Deewani")
                .build(),
        ];
        let lib = build(&rows);
        assert_eq!(1, lib.albums.len());
        assert_eq!(2, lib.albums[0].tracks.len());
        assert_eq!("Various Artists", lib.albums[0].artist);
    }

    #[test]
    fn album_sorts_by_track_number_and_ignores_a_junk_number_shared_by_all() {
        let rows = vec![
            raw(1, "S/D/", "11 Ramba Ho.mp3")
                .title("Ramba Ho")
                .artist("M")
                .album("D")
                .track("11")
                .build(),
            raw(2, "S/D/", "05 Run.mp3")
                .title("Run")
                .artist("R")
                .album("D")
                .track("5")
                .build(),
        ];
        assert_eq!(
            vec!["Run", "Ramba Ho"],
            build(&rows).albums[0]
                .tracks
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>()
        );

        let junk = vec![
            raw(1, "H/A/", "b.mp3")
                .title("B")
                .artist("H")
                .album("A")
                .track("7")
                .build(),
            raw(2, "H/A/", "a.mp3")
                .title("A")
                .artist("H")
                .album("A")
                .track("7")
                .build(),
        ];
        let tracks = &build(&junk).albums[0].tracks;
        assert_eq!(
            vec!["A", "B"],
            tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>()
        );
        assert!(tracks[0].track_number.is_none());
    }

    #[test]
    fn track_number_past_any_real_album_length_is_discarded() {
        let rows = vec![
            raw(1, "H/A/", "a.mp3")
                .title("A")
                .artist("H")
                .album("A")
                .track("63")
                .build(),
        ];
        assert!(build(&rows).tracks[0].track_number.is_none());
    }

    #[test]
    fn feat_in_an_artist_tag_splits_credits_and_repeated_names_are_dropped() {
        let rows = vec![
            raw(1, "The Weeknd/Starboy/", "a.mp3")
                .title("Die For You")
                .artist("The Weeknd feat. Anitta")
                .album("Starboy")
                .build(),
            raw(2, "Hindi/", "b.mp3")
                .title("Ajab Si")
                .artist("Vishal-Shekhar, K.K., Vishal-Shekhar")
                .album("Om Shanti Om")
                .build(),
        ];
        let lib = build(&rows);
        let names = artist_names(&lib);
        assert!(names.contains(&"The Weeknd"));
        assert!(names.contains(&"Anitta"));
        let ajab = lib.tracks.iter().find(|t| t.title == "Ajab Si").unwrap();
        assert_eq!(ajab.artist, "Vishal-Shekhar, K.K.");
    }

    #[test]
    fn tagged_title_drops_a_redundant_artist_prefix_but_keeps_real_dashes() {
        let rows = vec![
            raw(1, "OneRepublic/Top Gun/", "a.mp3")
                .title("OneRepublic - I Ain't Worried")
                .artist("OneRepublic")
                .album("Top Gun")
                .build(),
            raw(2, "S/D/", "b.mp3")
                .title("Run Down the City - Monica")
                .artist("Reble")
                .album("D")
                .build(),
        ];
        let lib = build(&rows);
        let titles = titles(&lib);
        assert!(titles.contains(&"I Ain't Worried"));
        assert!(titles.contains(&"Run Down the City - Monica"));
    }

    #[test]
    fn rip_title_artist_replaces_uploader_channel() {
        let track = rip(
            "English",
            "Coldplay - Hymn For The Weekend (Lyrics)",
            "DopeMusic",
        );
        assert_eq!(track.title, "Hymn For The Weekend");
        assert_eq!(track.artist, "Coldplay");
    }

    #[test]
    fn rip_removes_video_noise_and_keeps_meaningful_brackets() {
        assert_eq!(
            rip(
                "English",
                "Coldplay - The Scientist (Official 4K Video)",
                "Coldplay"
            )
            .title,
            "The Scientist"
        );
        assert_eq!(
            rip("English", "ARIANA GRANDE - STEP ON UP(LYRICS)", "VIBES").title,
            "STEP ON UP"
        );
        assert_eq!(
            rip(
                "English",
                "Shakira - Waka Waka (This Time for Africa) (The Official 2010 FIFA World Cup™ Song)",
                "Shakira",
            )
            .title,
            "Waka Waka (This Time for Africa) (The Official 2010 FIFA World Cup™ Song)"
        );
        assert_eq!(
            rip(
                "English",
                "Ed Sheeran - Celestial (Steerner Remix)",
                "Steerner"
            )
            .title,
            "Celestial (Steerner Remix)"
        );
    }

    #[test]
    fn rip_credits_collaborators_and_featured_artists() {
        let rows = vec![
            raw(1, "English/", "a.mp3")
                .title("Sean Paul - No Lie ft. Dua Lipa")
                .artist("Sean Paul")
                .album("English")
                .build(),
            raw(2, "Phonk/", "b.mp3")
                .title("KORDHELL x DUDEPLAYA - SOUL")
                .artist("KORDHELL")
                .album("Phonk")
                .build(),
            raw(3, "English/", "c.mp3")
                .title("Charlie Puth - We Don't Talk Anymore (feat. Selena Gomez) [Official Video]")
                .artist("Charlie Puth")
                .album("English")
                .build(),
        ];
        let lib = build(&rows);
        let names = artist_names(&lib);
        for name in [
            "Sean Paul",
            "Dua Lipa",
            "KORDHELL",
            "DUDEPLAYA",
            "Charlie Puth",
            "Selena Gomez",
        ] {
            assert!(names.contains(&name));
        }
        let charlie = lib
            .tracks
            .iter()
            .find(|t| t.artist == "Charlie Puth")
            .unwrap();
        assert_eq!(charlie.title, "We Don't Talk Anymore (feat. Selena Gomez)");
    }

    #[test]
    fn uploader_on_the_right_means_song_on_the_left() {
        let nada = rip("Phonk", "Nada Nada - Jmilton", "Jmilton");
        assert_eq!(nada.title, "Nada Nada");
        assert_eq!(nada.artist, "Jmilton");
        let dia = rip(
            "English",
            "DIA DELÍCIA - NAKAMA (Official Music Video)",
            "Nakama",
        );
        assert_eq!(dia.title, "DIA DELÍCIA");
        assert_eq!(dia.artist, "Nakama");
    }

    #[test]
    fn pipe_separated_film_uploads_take_the_song_and_keep_the_tag_artist() {
        let track = rip(
            "Tamil",
            "Maryan - Sonapareeya Video | Dhanush, Parvathy Menon | Rahman",
            "SonyMusicSouthVEVO",
        );
        assert_eq!(track.title, "Sonapareeya");
        assert_eq!(track.artist, "SonyMusicSouthVEVO");
        assert!(track.artist_keys.is_empty());
        assert_eq!(
            rip(
                "Tamil",
                "Illuminati|Aavesham|Jithu Madhavan",
                "Think Music India"
            )
            .title,
            "Illuminati"
        );
        assert_eq!(
            rip(
                "Tamil",
                "The Life of Ram Video Song | 96 | Vijay Sethupathi",
                "Think Music India"
            )
            .title,
            "The Life of Ram"
        );
        assert_eq!(
            rip(
                "Tamil",
                "Kabali Songs | Maya Nadhi Video Song | Rajinikanth",
                "Think Music India"
            )
            .title,
            "Maya Nadhi"
        );
        assert_eq!(
            rip(
                "Tamil",
                "K For Krishna - Video Song | Guruvayoorambala Nadayil",
                "Saregama Malayalam"
            )
            .title,
            "K For Krishna"
        );
    }

    #[test]
    fn uploader_channels_without_a_parsed_artist_never_become_browsable_artists() {
        let rows = vec![
            raw(1, "Phonk/", "a.mp3")
                .title("miguel phonk")
                .artist("Adrenaline Rush 🅥 ")
                .album("Phonk")
                .build(),
        ];
        let lib = build(&rows);
        assert!(lib.artists.is_empty());
        assert_eq!(lib.tracks[0].artist, "Adrenaline Rush 🅥");
    }

    #[test]
    fn key_is_the_stable_path_and_not_the_media_id() {
        let rows = vec![
            raw(7, "Hindi/", "G.mp3")
                .title("G")
                .artist("A")
                .album("Hindi")
                .build(),
        ];
        assert_eq!(build(&rows).tracks[0].key, "Music/Offline/Hindi/G.mp3");
    }

    #[test]
    fn a_compilation_filed_under_each_performers_folder_is_one_album_by_its_album_artist() {
        let rows = vec![
            raw(1, "Arijit Singh/Aashiqui 2/", "a.mp3")
                .title("Tum Hi Ho")
                .artist("Arijit Singh")
                .album("Aashiqui 2")
                .album_artist("Various Artists")
                .build(),
            raw(2, "Ankit Tiwari/Aashiqui 2/", "b.mp3")
                .title("Sunn Raha Hai")
                .artist("Ankit Tiwari")
                .album("Aashiqui 2")
                .album_artist("Various Artists")
                .build(),
        ];
        let lib = build(&rows);
        let album = &lib.albums[0];
        assert_eq!(2, album.tracks.len());
        assert_eq!("Various Artists", album.artist);
        assert!(album.artist_key.is_none());
        assert_eq!(vec!["Ankit Tiwari", "Arijit Singh"], artist_names(&lib));
    }

    #[test]
    fn without_an_album_artist_the_same_album_name_under_two_artist_folders_stays_two_albums() {
        let rows = vec![
            raw(1, "Queen/Greatest Hits/", "a.mp3")
                .title("Bohemian Rhapsody")
                .artist("Queen")
                .album("Greatest Hits")
                .build(),
            raw(2, "ABBA/Greatest Hits/", "b.mp3")
                .title("Dancing Queen")
                .artist("ABBA")
                .album("Greatest Hits")
                .build(),
        ];
        let lib = build(&rows);
        let mut artists = lib
            .albums
            .iter()
            .map(|album| album.artist.as_str())
            .collect::<Vec<_>>();
        artists.sort_unstable();
        assert_eq!(vec!["ABBA", "Queen"], artists);
    }

    #[test]
    fn loose_songs_group_into_albums_by_album_artist() {
        let rows = vec![
            raw(1, "", "a.mp3")
                .title("Bohemian Rhapsody")
                .artist("Queen")
                .album("Greatest Hits")
                .album_artist("Queen")
                .build(),
            raw(2, "", "b.mp3")
                .title("Dancing Queen")
                .artist("ABBA")
                .album("Greatest Hits")
                .album_artist("ABBA")
                .build(),
            raw(3, "", "c.mp3")
                .title("Waterloo")
                .artist("ABBA")
                .album("Greatest Hits")
                .album_artist("ABBA")
                .build(),
            raw(4, "", "d.mp3")
                .title("Chaleya")
                .artist("Arijit Singh, Shilpa Rao")
                .album("Jawan")
                .album_artist("Anirudh Ravichander")
                .build(),
        ];
        let rows: Vec<RawTrack> = rows
            .into_iter()
            .map(|mut row| {
                row.relative_path = "Music/".to_string();
                row
            })
            .collect();
        let lib = super::build(&rows, None);
        let mut hits = lib
            .albums
            .iter()
            .filter(|album| album.name == "Greatest Hits")
            .map(|album| (album.artist.as_str(), album.tracks.len()))
            .collect::<Vec<_>>();
        hits.sort_unstable();
        assert_eq!(vec![("ABBA", 2), ("Queen", 1)], hits);
        let jawan = lib
            .albums
            .iter()
            .find(|album| album.name == "Jawan")
            .unwrap();
        assert_eq!("Anirudh Ravichander", jawan.artist);
        let key = jawan.artist_key.as_ref().unwrap();
        assert_eq!("Anirudh Ravichander", lib.artist(key).unwrap().name);
        let chaleya = lib
            .tracks
            .iter()
            .find(|track| track.title == "Chaleya")
            .unwrap();
        assert_eq!(chaleya.artist, "Arijit Singh, Shilpa Rao");
    }

    #[test]
    fn an_album_artist_naming_several_people_shows_them_all_and_links_the_first() {
        let rows = vec![RawTrack {
            relative_path: "Music/".to_string(),
            ..raw(1, "", "a.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .album_artist("Pritam, Arijit Singh")
                .build()
        }];
        let lib = super::build(&rows, None);
        let album = &lib.albums[0];
        assert_eq!("Pritam, Arijit Singh", album.artist);
        assert_eq!(Some(title_cleaner::normalize("Pritam")), album.artist_key);
    }

    #[test]
    fn an_album_artist_that_spells_an_artist_folder_is_not_split_at_its_ampersand() {
        let rows = vec![
            raw(1, "Simon & Garfunkel/Bookends/", "a.mp3")
                .title("America")
                .artist("Simon & Garfunkel")
                .album("Bookends")
                .album_artist("Simon & Garfunkel")
                .build(),
        ];
        let lib = build(&rows);
        let album = &lib.albums[0];
        assert_eq!("Simon & Garfunkel", album.artist);
        assert_eq!(
            Some(title_cleaner::normalize("Simon & Garfunkel")),
            album.artist_key
        );
        assert_eq!("bookends|simongarfunkel", album.key);
    }

    #[test]
    fn genre_and_composer_come_from_the_tags_and_youtube_categories_are_dropped() {
        let rows = vec![
            raw(1, "Coldplay/Parachutes/", "a.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .genre("Alternative Rock")
                .composer("Chris Martin, Guy Berryman, Chris Martin")
                .build(),
            raw(2, "Coldplay/Parachutes/", "b.mp3")
                .title("Trouble")
                .artist("Coldplay")
                .album("Parachutes")
                .genre("Music")
                .build(),
            raw(3, "Coldplay/Parachutes/", "c.mp3")
                .title("Shiver")
                .artist("Coldplay")
                .album("Parachutes")
                .genre("People & Blogs")
                .composer("<unknown>")
                .build(),
        ];
        let lib = build(&rows);
        let yellow = lib
            .tracks
            .iter()
            .find(|track| track.title == "Yellow")
            .unwrap();
        assert_eq!(yellow.genre.as_deref(), Some("Alternative Rock"));
        assert_eq!(
            yellow.composer.as_deref(),
            Some("Chris Martin, Guy Berryman")
        );
        assert!(
            lib.tracks
                .iter()
                .find(|t| t.title == "Trouble")
                .unwrap()
                .genre
                .is_none()
        );
        let shiver = lib.tracks.iter().find(|t| t.title == "Shiver").unwrap();
        assert!(shiver.genre.is_none());
        assert!(shiver.composer.is_none());
    }

    #[test]
    fn desktop_copies_the_file_path_onto_every_track() {
        let mut row = raw(1, "Coldplay/Parachutes/", "05 Yellow.mp3")
            .title("Yellow")
            .artist("Coldplay")
            .album("Parachutes")
            .build();
        row.path = std::path::PathBuf::from("/music/Parachutes/05 Yellow.mp3");
        let lib = build(std::slice::from_ref(&row));
        assert_eq!(lib.tracks[0].path, row.path);
    }
}
