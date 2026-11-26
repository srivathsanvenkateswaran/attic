//! Port of data/LibraryScope.kt. Decides which audio files are songs and where a song's library
//! folder starts. On desktop `relative_path` begins with the added folder's name, so the same path
//! rules apply as to MediaStore's relative paths.

use std::collections::HashMap;

use crate::{RawTrack, title_cleaner};

/** MediaStore's own labels for an audio file. A label MediaStore left empty reads as false. */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFlags {
    pub is_music: bool,
    pub is_ringtone: bool,
    pub is_notification: bool,
    pub is_alarm: bool,
    pub is_podcast: bool,
    pub is_audiobook: bool,
    pub is_recording: bool,
}

impl Default for AudioFlags {
    fn default() -> Self {
        Self {
            is_music: true,
            is_ringtone: false,
            is_notification: false,
            is_alarm: false,
            is_podcast: false,
            is_audiobook: false,
            is_recording: false,
        }
    }
}

/** What a folder at the top of a library root stands for. */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderKind {
    /** Named after the artist of most of its songs, or holding no artist tags at all. */
    Artist,
    /** `Various Artists`: a compilation shelf whose songs credit their own performers. */
    Various,
    /** Anything else, such as `Bollywood/`, `Workout/` or `Snaptube/`: a read-only playlist. */
    Playlist,
}

/** Public folders Android creates on every volume. Each one is the start of its own library root. */
const STANDARD_FOLDERS: &[&str] = &[
    "Music",
    "Download",
    "Downloads",
    "Documents",
    "Podcasts",
    "Audiobooks",
    "Recordings",
    "Ringtones",
    "Notifications",
    "Alarms",
    "DCIM",
    "Movies",
    "Pictures",
    "Android",
];

/** Top-level folders whose files are never songs, for phones whose MediaStore leaves the labels unset. */
const NON_MUSIC_TOP: &[&str] = &[
    "Ringtones",
    "Notifications",
    "Alarms",
    "Podcasts",
    "Audiobooks",
    "Recordings",
];

/** Folders, at any depth, that hold voice messages or recorder output. */
const VOICE_FOLDERS: &[&str] = &[
    "WhatsApp Voice Notes",
    "WhatsApp Business Voice Notes",
    "Call recordings",
    "Voice Recorder",
    "Sound recorder",
    "sound_recorder",
];

/** Telegram keeps voice messages and shared songs together here; its voice messages are Opus in Ogg. */
const TELEGRAM_AUDIO: &str = "Telegram Audio";
const VOICE_EXTENSIONS: &[&str] = &["ogg", "oga", "opus"];

/** Share of a root's songs one subfolder must hold to count as a wrapper around the whole library. */
const WRAPPER_SHARE: f64 = 0.9;

const UNKNOWN_TAGS: &[&str] = &["<unknown>", "unknown", ""];

/// Whether a file is a song, from its path and MediaStore's labels.
pub fn is_song(relative_path: &str, display_name: &str, flags: &AudioFlags) -> bool {
    if !flags.is_music {
        return false;
    }
    if flags.is_ringtone || flags.is_notification || flags.is_alarm {
        return false;
    }
    if flags.is_podcast || flags.is_audiobook || flags.is_recording {
        return false;
    }
    let parts = segments(relative_path);
    if parts
        .first()
        .is_some_and(|part| NON_MUSIC_TOP.contains(&part.as_str()))
    {
        return false;
    }
    if parts
        .iter()
        .any(|part| VOICE_FOLDERS.contains(&part.as_str()))
    {
        return false;
    }
    let extension = display_name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    if parts.iter().any(|part| *part == TELEGRAM_AUDIO)
        && VOICE_EXTENSIONS.contains(&extension.as_str())
    {
        return false;
    }
    true
}

/// The library root of every row, as a path ending in `/` (or `""` for the volume root).
///
/// Songs are grouped by volume and by their standard top-level folder (`Music/`, `Download/` …);
/// songs outside any standard folder form one group at the volume root. Each group starts at that
/// folder and steps into a subfolder while the subfolder is a wrapper: it holds at least 90% of
/// the group's songs, most of them in its own subfolders rather than loose inside it, and it is
/// neither an artist folder nor `Various Artists`. So `Music/Offline/` is the root when nearly
/// everything lives in folders under it, `Music/` when artist folders sit directly in it, a
/// one-artist library in `Music/Coldplay/` keeps Coldplay as its artist folder, and a single
/// folder of loose songs such as `Download/Snaptube/` stays a folder below the root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roots {
    by_row: HashMap<(String, String, String), String>,
}

impl Roots {
    /// The root of one row, or `None` when it was not in the scanned rows.
    pub fn get(&self, row: &RawTrack) -> Option<&str> {
        self.by_row.get(&row_key(row)).map(String::as_str)
    }

    /// One root per row, in no particular order.
    pub fn values(&self) -> impl Iterator<Item = &str> {
        self.by_row.values().map(String::as_str)
    }

    /// The number of rows with a root.
    pub fn len(&self) -> usize {
        self.by_row.len()
    }

    /// Whether no row had a root.
    pub fn is_empty(&self) -> bool {
        self.by_row.is_empty()
    }
}

/// Finds the library root of every row. Kept as a named type so callers can ask by row without
/// repeating Android's MediaStore id (which is not stable on desktop).
pub fn roots(rows: &[RawTrack]) -> Roots {
    let mut grouped: HashMap<(String, Vec<String>), Vec<&RawTrack>> = HashMap::new();
    for row in rows {
        let group = (
            row.volume.clone(),
            group_start(&segments(&row.relative_path)),
        );
        grouped.entry(group).or_default().push(row);
    }
    let mut by_row = HashMap::with_capacity(rows.len());
    for ((_, start), group) in grouped {
        let root = descend(&start, &group);
        let root_path: String = root.iter().map(|part| format!("{part}/")).collect();
        for row in group {
            by_row.insert(row_key(row), root_path.clone());
        }
    }
    Roots { by_row }
}

fn row_key(row: &RawTrack) -> (String, String, String) {
    (
        row.volume.clone(),
        row.relative_path.clone(),
        row.display_name.clone(),
    )
}

/// The folders of `relative_path` below `root`, or empty when the song sits outside it.
pub fn path_in_root(relative_path: &str, root: &str) -> Vec<String> {
    let parts = segments(relative_path);
    let root_parts = segments(root);
    if parts.len() < root_parts.len() || parts[..root_parts.len()] != root_parts[..] {
        return Vec::new();
    }
    parts[root_parts.len()..].to_vec()
}

fn group_start(parts: &[String]) -> Vec<String> {
    match parts.first() {
        Some(first) if STANDARD_FOLDERS.contains(&first.as_str()) => vec![first.clone()],
        _ => Vec::new(),
    }
}

fn descend(start: &[String], group: &[&RawTrack]) -> Vec<String> {
    let mut root = start.to_vec();
    loop {
        let below: Vec<Vec<String>> = group
            .iter()
            .map(|row| segments(&row.relative_path))
            .filter(|parts| parts.len() > root.len() && parts[..root.len()] == root[..])
            .collect();
        let (child, count) = match most_common_child(&below, root.len()) {
            Some(found) => found,
            None => break,
        };
        if (count as f64) < (group.len() as f64) * WRAPPER_SHARE {
            break;
        }
        let in_child: Vec<&RawTrack> = group
            .iter()
            .copied()
            .filter(|row| segments(&row.relative_path).get(root.len()) == Some(&child))
            .collect();
        if is_various_artists(&child) || is_proven_artist_folder(&child, &in_child) {
            break;
        }
        let loose = in_child
            .iter()
            .filter(|row| segments(&row.relative_path).len() == root.len() + 1)
            .count();
        if loose * 2 >= in_child.len() {
            break;
        }
        root.push(child);
    }
    root
}

/// Kotlin's `maxByOrNull` keeps the first child on a tie, so a strict `>` decides the winner.
fn most_common_child(below: &[Vec<String>], depth: usize) -> Option<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for parts in below {
        let child = &parts[depth];
        match counts.iter_mut().find(|(name, _)| name == child) {
            Some((_, count)) => *count += 1,
            None => counts.push((child.clone(), 1)),
        }
    }
    let mut best: Option<(String, usize)> = None;
    for (name, count) in counts {
        if best
            .as_ref()
            .is_none_or(|(_, best_count)| count > *best_count)
        {
            best = Some((name, count));
        }
    }
    best
}

/**
 * A folder is an artist folder when most of its tagged songs credit the folder's name as artist,
 * album artist or composer, or when none of its songs has any of those tags. `Various Artists` is
 * its own kind. Any other folder is a playlist.
 */
pub fn folder_kind(name: &str, rows: &[RawTrack]) -> FolderKind {
    let borrowed: Vec<&RawTrack> = rows.iter().collect();
    folder_kind_refs(name, &borrowed)
}

/// Same rule as [`folder_kind`], for a builder that already holds borrowed rows.
pub(crate) fn folder_kind_refs(name: &str, rows: &[&RawTrack]) -> FolderKind {
    if is_various_artists(name) {
        FolderKind::Various
    } else if rows.iter().all(|row| credit_tags(row).is_empty())
        || is_proven_artist_folder(name, rows)
    {
        FolderKind::Artist
    } else {
        FolderKind::Playlist
    }
}

/// Whether a folder name is a spelling of `Various Artists`.
pub fn is_various_artists(name: &str) -> bool {
    title_cleaner::normalize(name) == title_cleaner::normalize("Various Artists")
}

/// The tag with MediaStore's `<unknown>` placeholder and blanks read as absent.
pub fn tag_or_null(tag: Option<&str>) -> Option<String> {
    let trimmed = tag?.trim();
    if UNKNOWN_TAGS.contains(&trimmed.to_lowercase().as_str()) {
        return None;
    }
    Some(trimmed.to_string())
}

fn credit_tags(row: &RawTrack) -> Vec<String> {
    [&row.artist, &row.album_artist, &row.composer]
        .iter()
        .filter_map(|tag| tag_or_null(tag.as_deref()))
        .collect()
}

/** More than half of the folder's tagged songs credit its name, whole or as one of several. */
fn is_proven_artist_folder(name: &str, rows: &[&RawTrack]) -> bool {
    let key = title_cleaner::normalize(name);
    let tagged: Vec<Vec<String>> = rows
        .iter()
        .map(|row| credit_tags(row))
        .filter(|tags| !tags.is_empty())
        .collect();
    if tagged.is_empty() {
        return false;
    }
    let matching = tagged
        .iter()
        .filter(|tags| {
            tags.iter()
                .flat_map(|tag| {
                    let mut all = vec![tag.clone()];
                    all.extend(title_cleaner::split_credits(tag, false));
                    all
                })
                .any(|tag| title_cleaner::normalize(&tag) == key)
        })
        .count();
    matching * 2 > tagged.len()
}

fn segments(path: &str) -> Vec<String> {
    path.split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::path::PathBuf;

    use crate::RawTrack;

    /// Builds a raw row with the tags a test sets and everything else left at Android's defaults.
    pub(crate) struct RawBuilder {
        track: RawTrack,
    }

    pub(crate) fn raw(id: i64, path: &str, file: &str) -> RawBuilder {
        RawBuilder {
            track: RawTrack {
                media_id: id,
                display_name: file.to_string(),
                relative_path: path.to_string(),
                title: None,
                artist: None,
                album: None,
                cd_track_number: None,
                duration_ms: 200_000,
                year: None,
                date_added_sec: 0,
                volume: RawTrack::PRIMARY_VOLUME.to_string(),
                album_artist: None,
                composer: None,
                genre: None,
                path: PathBuf::new(),
                modified_sec: 0,
                size_bytes: 0,
            },
        }
    }

    impl RawBuilder {
        pub(crate) fn title(mut self, value: &str) -> Self {
            self.track.title = Some(value.to_string());
            self
        }

        pub(crate) fn artist(mut self, value: &str) -> Self {
            self.track.artist = Some(value.to_string());
            self
        }

        pub(crate) fn album(mut self, value: &str) -> Self {
            self.track.album = Some(value.to_string());
            self
        }

        pub(crate) fn track(mut self, value: &str) -> Self {
            self.track.cd_track_number = Some(value.to_string());
            self
        }

        pub(crate) fn album_artist(mut self, value: &str) -> Self {
            self.track.album_artist = Some(value.to_string());
            self
        }

        pub(crate) fn composer(mut self, value: &str) -> Self {
            self.track.composer = Some(value.to_string());
            self
        }

        pub(crate) fn genre(mut self, value: &str) -> Self {
            self.track.genre = Some(value.to_string());
            self
        }

        pub(crate) fn volume(mut self, value: &str) -> Self {
            self.track.volume = value.to_string();
            self
        }

        pub(crate) fn build(self) -> RawTrack {
            self.track
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::raw;
    use super::*;
    use crate::library_builder;

    #[test]
    fn a_folder_named_after_most_of_its_songs_artist_is_an_artist_folder() {
        let rows = vec![
            raw(1, "Music/Arijit Singh/", "a.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .build(),
            raw(2, "Music/Arijit Singh/", "b.mp3")
                .title("Tum Hi Ho")
                .artist("Arijit Singh")
                .album("Aashiqui 2")
                .build(),
            raw(3, "Music/Arijit Singh/", "c.mp3")
                .title("Apna Bana Le")
                .artist("Sachin-Jigar")
                .album("Bhediya")
                .build(),
        ];
        assert_eq!(folder_kind("Arijit Singh", &rows), FolderKind::Artist);
    }

    #[test]
    fn a_folder_whose_name_only_some_songs_credit_is_a_playlist() {
        let rows = vec![
            raw(1, "Music/Arijit Singh/", "a.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .build(),
            raw(2, "Music/Arijit Singh/", "b.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Evolve")
                .build(),
            raw(3, "Music/Arijit Singh/", "c.mp3")
                .title("Levitating")
                .artist("Dua Lipa")
                .album("Future Nostalgia")
                .build(),
        ];
        assert_eq!(folder_kind("Arijit Singh", &rows), FolderKind::Playlist);
    }

    #[test]
    fn album_artist_and_composer_tags_count_as_crediting_the_folder() {
        let by_album_artist = vec![
            raw(1, "Music/Pritam/Jawan/", "a.mp3")
                .title("Chaleya")
                .artist("Arijit Singh, Shilpa Rao")
                .album("Jawan")
                .album_artist("Pritam")
                .build(),
            raw(2, "Music/Pritam/Jawan/", "b.mp3")
                .title("Zinda Banda")
                .artist("Anirudh")
                .album("Jawan")
                .album_artist("Pritam")
                .build(),
        ];
        assert_eq!(folder_kind("Pritam", &by_album_artist), FolderKind::Artist);
        let by_composer = vec![
            raw(1, "Music/Ilaiyaraaja/", "a.mp3")
                .title("Ilaya Nila")
                .artist("S. P. Balasubrahmanyam")
                .album("Payanangal")
                .composer("Ilaiyaraaja")
                .build(),
            raw(2, "Music/Ilaiyaraaja/", "b.mp3")
                .title("Raja Raja Chozhan")
                .artist("K. J. Yesudas")
                .album("Rettai Vaal")
                .composer("Ilaiyaraaja")
                .build(),
        ];
        assert_eq!(folder_kind("Ilaiyaraaja", &by_composer), FolderKind::Artist);
    }

    #[test]
    fn a_folder_with_no_artist_tags_at_all_is_an_artist_folder() {
        let rows = vec![
            raw(1, "Music/Coldplay/", "Yellow.mp3").build(),
            raw(2, "Music/Coldplay/", "Fix You.mp3")
                .title("Fix You")
                .artist("<unknown>")
                .build(),
        ];
        assert_eq!(folder_kind("Coldplay", &rows), FolderKind::Artist);
    }

    #[test]
    fn various_artists_is_neither_an_artist_nor_a_playlist() {
        let rows = vec![
            raw(1, "Music/Various Artists/Tamasha/", "a.mp3")
                .title("Matargashti")
                .artist("Mohit Chauhan")
                .album("Tamasha")
                .build(),
        ];
        assert_eq!(folder_kind("Various Artists", &rows), FolderKind::Various);
        let lib = library_builder::build(&rows, None);
        assert!(lib.folders.is_empty());
        assert_eq!(
            vec!["Mohit Chauhan"],
            lib.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!("Various Artists", lib.albums[0].artist);
    }

    #[test]
    fn themed_folders_in_a_strangers_library_become_playlists_not_artists() {
        let rows = vec![
            raw(1, "Music/Bollywood/", "Kesariya.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .build(),
            raw(2, "Music/Bollywood/", "Chaleya.mp3")
                .title("Chaleya")
                .artist("Arijit Singh, Shilpa Rao")
                .album("Jawan")
                .build(),
            raw(3, "Music/Bollywood/", "Jhoome Jo Pathaan.mp3")
                .title("Jhoome Jo Pathaan")
                .artist("Vishal-Shekhar")
                .album("Pathaan")
                .build(),
            raw(4, "Music/Workout/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Evolve")
                .build(),
            raw(5, "Music/Workout/", "Till I Collapse.mp3")
                .title("Till I Collapse")
                .artist("Eminem")
                .album("The Eminem Show")
                .build(),
            raw(6, "Music/Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec![("Bollywood", 3), ("Workout", 2)],
            lib.folders
                .iter()
                .map(|f| (f.name.as_str(), f.tracks.len()))
                .collect::<Vec<_>>()
        );
        let names = lib
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>();
        assert!(!names.contains(&"Bollywood"));
        assert!(!names.contains(&"Workout"));
        for name in ["Arijit Singh", "Coldplay", "Eminem", "Imagine Dragons"] {
            assert!(names.contains(&name));
        }
        let kesariya = lib.tracks.iter().find(|t| t.title == "Kesariya").unwrap();
        assert_eq!(kesariya.album.as_deref(), Some("Brahmastra"));
        assert_eq!(kesariya.artist, "Arijit Singh");
    }

    #[test]
    fn a_downloaders_folder_next_to_other_downloads_is_a_playlist() {
        let rows = vec![
            raw(1, "Download/", "Levitating.mp3")
                .title("Levitating")
                .artist("Dua Lipa")
                .album("Download")
                .build(),
            raw(2, "Download/Snaptube/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Snaptube")
                .build(),
            raw(3, "Download/Snaptube/", "Shape of You.mp3")
                .title("Ed Sheeran - Shape of You")
                .artist("Ed Sheeran")
                .album("Snaptube")
                .build(),
        ];
        let found = roots(&rows);
        assert_eq!(found.get(&rows[1]), Some("Download/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec!["Snaptube"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        assert!(!lib.artists.iter().any(|a| a.name == "Snaptube"));
        assert!(lib.albums.iter().all(|a| a.name != "Snaptube"));
    }

    #[test]
    fn a_folder_of_loose_songs_holding_the_whole_library_stays_a_playlist() {
        let rows = vec![
            raw(1, "Download/Snaptube/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Snaptube")
                .build(),
            raw(2, "Download/Snaptube/", "Shape of You.mp3")
                .title("Ed Sheeran - Shape of You")
                .artist("Ed Sheeran")
                .album("Snaptube")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Download/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec!["Snaptube"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec!["Ed Sheeran"],
            lib.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_album_less_song_in_a_playlist_folder_gets_no_bare_uploader_page() {
        let rows = vec![
            raw(1, "Music/Gym/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Gym")
                .build(),
            raw(2, "Music/Gym/", "Lose Yourself.mp3")
                .title("Eminem - Lose Yourself (Official Video)")
                .artist("EminemVEVO")
                .album("Gym")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        let believer = lib.tracks.iter().find(|t| t.title == "Believer").unwrap();
        assert_eq!(believer.artist, "Imagine Dragons");
        let lose = lib
            .tracks
            .iter()
            .find(|t| t.title == "Lose Yourself")
            .unwrap();
        assert_eq!(lose.artist, "Eminem");
        assert_eq!(
            vec!["Eminem"],
            lib.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_wrapper_around_artist_folders_is_the_root() {
        let rows = vec![
            raw(1, "Music/Songs/Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .build(),
            raw(2, "Music/Songs/Adele/25/", "Hello.mp3")
                .title("Hello")
                .artist("Adele")
                .album("25")
                .build(),
            raw(3, "Music/Songs/Gym/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Gym")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Music/Songs/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec!["Gym"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec!["Adele", "Coldplay"],
            lib.artists
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn untagged_songs_in_a_playlist_folder_keep_the_cleaned_filename() {
        let rows = vec![
            raw(1, "Music/Bollywood/", "Gulabi [kTpyO8iwlSY].mp3").build(),
            raw(2, "Music/Bollywood/", "Kesariya.mp3")
                .title("Kesariya")
                .artist("Arijit Singh")
                .album("Brahmastra")
                .build(),
        ];
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec!["Bollywood"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        let gulabi = lib.tracks.iter().find(|t| t.title == "Gulabi").unwrap();
        assert_eq!(gulabi.artist, "Unknown artist");
        assert!(gulabi.album.is_none());
        assert!(gulabi.artist_keys.is_empty());
    }

    /**
     * The shape of the owner's library under Music/Offline: artist folders whose album artist tag is
     * the folder's name, a composer's soundtrack folder whose songs credit only the singers,
     * Various Artists, and four folders of YouTube downloads whose tags name many artists and no
     * album artist. As in the real library, most songs in each of those four carry an artist tag.
     */
    fn owner_library(volume: &str) -> Vec<RawTrack> {
        vec![
            raw(
                1,
                "Music/Offline/A. R. Rahman/Roja/",
                "01 Kadhal Rojave.m4a",
            )
            .title("Kadhal Rojave")
            .artist("A. R. Rahman")
            .album("Roja")
            .album_artist("A. R. Rahman")
            .volume(volume)
            .build(),
            raw(
                2,
                "Music/Offline/A. R. Rahman/Roja/",
                "02 Chinna Chinna Aasai.m4a",
            )
            .title("Chinna Chinna Aasai")
            .artist("A. R. Rahman")
            .album("Roja")
            .album_artist("A. R. Rahman")
            .volume(volume)
            .build(),
            raw(3, "Music/Offline/Coldplay/Parachutes/", "05 Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .album_artist("Coldplay")
                .volume(volume)
                .build(),
            raw(4, "Music/Offline/Coldplay/Parachutes/", "06 Trouble.mp3")
                .title("Trouble")
                .artist("Coldplay")
                .album("Parachutes")
                .volume(volume)
                .build(),
            raw(
                5,
                "Music/Offline/Shashwat Sachdev/Dhurandhar/",
                "03 Gehra Hua.mp3",
            )
            .title("Gehra Hua")
            .artist("Arijit Singh")
            .album("Dhurandhar")
            .album_artist("Shashwat Sachdev")
            .volume(volume)
            .build(),
            raw(
                6,
                "Music/Offline/Shashwat Sachdev/Dhurandhar/",
                "08 Lutt Le Gaya.mp3",
            )
            .title("Lutt Le Gaya")
            .artist("Simran Choudhary")
            .album("Dhurandhar")
            .album_artist("Shashwat Sachdev")
            .volume(volume)
            .build(),
            raw(7, "Music/Offline/Various Artists/Tamasha/", "a.mp3")
                .title("Agar Tum Saath Ho")
                .artist("Alka Yagnik & Arijit Singh")
                .album("Tamasha")
                .album_artist("Various Artists")
                .volume(volume)
                .build(),
            raw(8, "Music/Offline/English/", "The Nights [kTpyO8iwlSY].mp3")
                .title("Avicii - The Nights")
                .artist("Avicii")
                .album("English")
                .volume(volume)
                .build(),
            raw(9, "Music/Offline/English/", "Wake Me Up [kTpyO8iwlSY].mp3")
                .title("Avicii - Wake Me Up")
                .artist("Avicii")
                .album("English")
                .volume(volume)
                .build(),
            raw(10, "Music/Offline/Hindi/", "Gulabi [kTpyO8iwlSY].mp3")
                .volume(volume)
                .build(),
            raw(11, "Music/Offline/Hindi/", "Kesariya [kTpyO8iwlSY].mp3")
                .title("Kesariya")
                .artist("T-Series")
                .album("Hindi")
                .volume(volume)
                .build(),
            raw(12, "Music/Offline/Tamil/", "Song [kTpyO8iwlSY].mp3")
                .title("Song")
                .artist("Anirudh")
                .album("Tamil")
                .volume(volume)
                .build(),
            raw(13, "Music/Offline/Phonk/", "Soul [kTpyO8iwlSY].mp3")
                .title("KORDHELL - SOUL")
                .artist("KORDHELL")
                .album("Phonk")
                .volume(volume)
                .build(),
            raw(14, "Music/Offline/Phonk/", "Lost [kTpyO8iwlSY].mp3")
                .title("Lost")
                .volume(volume)
                .build(),
        ]
    }

    #[test]
    fn owner_library_detects_music_offline_as_the_root_and_builds_the_same_library() {
        let rows = owner_library(RawTrack::PRIMARY_VOLUME);
        let found = roots(&rows);
        assert!(found.values().all(|root| root == "Music/Offline/"));
        let fixed = library_builder::build(&rows, Some("Music/Offline/"));
        let detected = library_builder::build(&rows, None);
        assert_eq!(fixed.tracks, detected.tracks);
        assert_eq!(fixed.albums, detected.albums);
        assert_eq!(fixed.artists, detected.artists);
        assert_eq!(fixed.folders, detected.folders);

        let lib = detected;
        assert_eq!(
            vec!["English", "Hindi", "Phonk", "Tamil"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec![2, 2, 2, 1],
            lib.folders
                .iter()
                .map(|f| f.tracks.len())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec![
                "A. R. Rahman",
                "Alka Yagnik",
                "Arijit Singh",
                "Avicii",
                "Coldplay",
                "KORDHELL",
                "Shashwat Sachdev",
                "Simran Choudhary"
            ],
            artist_names(&lib)
        );
        assert_eq!(
            vec![
                ("Dhurandhar", "Shashwat Sachdev"),
                ("Parachutes", "Coldplay"),
                ("Roja", "A. R. Rahman"),
                ("Tamasha", "Various Artists"),
            ],
            lib.albums
                .iter()
                .map(|a| (a.name.as_str(), a.artist.as_str()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec!["parachutes|coldplay"],
            lib.albums
                .iter()
                .filter(|a| a.name == "Parachutes")
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            2,
            lib.albums
                .iter()
                .find(|a| a.name == "Parachutes")
                .unwrap()
                .tracks
                .len()
        );
        assert_eq!(
            "Music/Offline/Coldplay/Parachutes/05 Yellow.mp3",
            lib.tracks.iter().find(|t| t.title == "Yellow").unwrap().key
        );
    }

    fn artist_names(lib: &crate::Library) -> Vec<&str> {
        lib.artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect()
    }

    #[test]
    fn the_owners_library_is_the_same_whether_or_not_album_artist_tags_are_read() {
        let tagged = owner_library(RawTrack::PRIMARY_VOLUME);
        let untagged: Vec<RawTrack> = owner_library(RawTrack::PRIMARY_VOLUME)
            .into_iter()
            .map(|mut row| {
                if !row.relative_path.contains("Shashwat") {
                    row.album_artist = None;
                }
                row
            })
            .collect();
        let a = library_builder::build(&tagged, None);
        let b = library_builder::build(&untagged, None);
        assert_eq!(a.folders, b.folders);
        assert_eq!(
            a.artists
                .iter()
                .map(|artist| (&artist.key, &artist.name))
                .collect::<Vec<_>>(),
            b.artists
                .iter()
                .map(|artist| (&artist.key, &artist.name))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            a.albums
                .iter()
                .map(|album| (&album.key, &album.artist))
                .collect::<Vec<_>>(),
            b.albums
                .iter()
                .map(|album| (&album.key, &album.artist))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_stray_file_next_to_the_owners_folder_leaves_the_root_alone() {
        let stray = raw(15, "Music/", "voice memo.mp3")
            .title("Memo")
            .album("Music")
            .build();
        let mut rows = owner_library(RawTrack::PRIMARY_VOLUME);
        rows.push(stray);
        let found = roots(&rows);
        assert_eq!(found.get(&rows[0]), Some("Music/Offline/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(
            vec!["English", "Hindi", "Phonk", "Tamil"],
            lib.folders
                .iter()
                .map(|f| f.name.as_str())
                .collect::<Vec<_>>()
        );
        assert!(!artist_names(&lib).contains(&"Offline"));
        assert!(
            lib.tracks
                .iter()
                .find(|t| t.title == "Memo")
                .unwrap()
                .folder
                .is_none()
        );
    }

    #[test]
    fn a_flat_music_folder_is_the_root_and_tags_supply_the_artists() {
        let rows = vec![
            raw(1, "Music/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .build(),
            raw(2, "Music/", "Hello.mp3")
                .title("Hello")
                .artist("Adele")
                .album("25")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Music/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(vec!["Adele", "Coldplay"], artist_names(&lib));
        assert!(lib.folders.is_empty());
        assert!(lib.tracks.iter().all(|track| track.folder.is_none()));
    }

    #[test]
    fn artist_folders_directly_in_music_make_music_the_root() {
        let rows = vec![
            raw(1, "Music/Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .album("Parachutes")
                .build(),
            raw(2, "Music/Adele/25/", "Hello.mp3")
                .title("Hello")
                .album("25")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Music/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(vec!["Adele", "Coldplay"], artist_names(&lib));
        let yellow = lib.tracks.iter().find(|t| t.title == "Yellow").unwrap();
        assert_eq!(yellow.artist, "Coldplay");
    }

    #[test]
    fn a_one_artist_library_keeps_its_artist_folder() {
        let rows = vec![
            raw(1, "Music/Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .build(),
            raw(2, "Music/Coldplay/X&Y/", "Fix You.mp3")
                .title("Fix You")
                .artist("Coldplay")
                .album("X&Y")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Music/"));
        let lib = library_builder::build(&rows, None);
        assert_eq!(vec!["Coldplay"], artist_names(&lib));
        assert_eq!(
            vec!["Parachutes", "X&Y"],
            lib.albums
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_wrapper_folder_around_artist_folders_becomes_the_root() {
        let rows = vec![
            raw(1, "Music/My Songs/Coldplay/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .build(),
            raw(2, "Music/My Songs/Adele/", "Hello.mp3")
                .title("Hello")
                .artist("Adele")
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root == "Music/My Songs/"));
        assert!(!artist_names(&library_builder::build(&rows, None)).contains(&"My Songs"));
    }

    #[test]
    fn download_is_its_own_root_and_never_becomes_an_artist() {
        let rows = vec![
            raw(1, "Music/Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .artist("Coldplay")
                .album("Parachutes")
                .build(),
            raw(2, "Music/Adele/25/", "Hello.mp3")
                .title("Hello")
                .artist("Adele")
                .album("25")
                .build(),
            raw(3, "Download/", "Levitating.mp3")
                .title("Levitating")
                .artist("Dua Lipa")
                .album("Download")
                .build(),
            raw(4, "Download/", "Believer.mp3")
                .title("Believer")
                .artist("Imagine Dragons")
                .album("Download")
                .build(),
        ];
        let found = roots(&rows);
        assert_eq!(found.get(&rows[0]), Some("Music/"));
        assert_eq!(found.get(&rows[2]), Some("Download/"));
        let lib = library_builder::build(&rows, None);
        let names = artist_names(&lib);
        assert!(!names.contains(&"Music"));
        assert!(!names.contains(&"Download"));
        assert!(names.contains(&"Dua Lipa"));
        assert!(lib.albums.iter().all(|album| album.name != "Download"));
    }

    #[test]
    fn an_sd_card_gets_its_own_root_and_does_not_move_the_phones() {
        let card = "64e4-1ef6";
        let mut rows = owner_library(RawTrack::PRIMARY_VOLUME);
        rows.push(
            raw(15, "Music/Eminem/Recovery/", "Not Afraid.mp3")
                .title("Not Afraid")
                .artist("Eminem")
                .album("Recovery")
                .volume(card)
                .build(),
        );
        rows.push(
            raw(16, "Music/Adele/25/", "Hello.mp3")
                .title("Hello")
                .artist("Adele")
                .album("25")
                .volume(card)
                .build(),
        );
        let found = roots(&rows);
        assert_eq!(found.get(&rows[0]), Some("Music/Offline/"));
        assert_eq!(found.get(rows.last().unwrap()), Some("Music/"));
        assert!(artist_names(&library_builder::build(&rows, None)).contains(&"Eminem"));
    }

    #[test]
    fn artist_folders_at_the_top_of_an_sd_card_use_the_card_itself_as_the_root() {
        let card = "64e4-1ef6";
        let rows = vec![
            raw(1, "Coldplay/Parachutes/", "Yellow.mp3")
                .title("Yellow")
                .album("Parachutes")
                .volume(card)
                .build(),
            raw(2, "Adele/25/", "Hello.mp3")
                .title("Hello")
                .album("25")
                .volume(card)
                .build(),
        ];
        assert!(roots(&rows).values().all(|root| root.is_empty()));
        assert_eq!(
            vec!["Adele", "Coldplay"],
            artist_names(&library_builder::build(&rows, None))
        );
    }

    #[test]
    fn the_same_path_on_two_volumes_is_one_song_and_the_phones_copy_wins() {
        let on_card = raw(1, "Music/Offline/English/", "a.mp3")
            .title("A")
            .artist("Avicii")
            .album("English")
            .volume("64e4-1ef6")
            .build();
        let on_phone = raw(2, "Music/Offline/English/", "a.mp3")
            .title("A")
            .artist("Avicii")
            .album("English")
            .build();
        let lib = library_builder::build(&[on_card, on_phone], None);
        assert_eq!(lib.tracks.len(), 1);
        assert_eq!(lib.tracks[0].media_id, 2);
    }

    #[test]
    fn mediastore_labels_for_ringtones_alerts_recordings_and_podcasts_exclude_a_file() {
        let flags = AudioFlags::default();
        assert!(is_song("Music/", "a.mp3", &flags));
        for excluded in [
            AudioFlags {
                is_music: false,
                ..flags
            },
            AudioFlags {
                is_ringtone: true,
                ..flags
            },
            AudioFlags {
                is_notification: true,
                ..flags
            },
            AudioFlags {
                is_alarm: true,
                ..flags
            },
            AudioFlags {
                is_recording: true,
                ..flags
            },
            AudioFlags {
                is_podcast: true,
                ..flags
            },
            AudioFlags {
                is_audiobook: true,
                ..flags
            },
        ] {
            assert!(!is_song("Music/", "a.mp3", &excluded));
        }
    }

    #[test]
    fn standard_ringtone_and_recording_folders_are_excluded_even_without_labels() {
        let flags = AudioFlags::default();
        assert!(!is_song("Ringtones/", "Bell.ogg", &flags));
        assert!(!is_song("Notifications/", "Ping.ogg", &flags));
        assert!(!is_song("Alarms/", "Wake.mp3", &flags));
        assert!(!is_song(
            "Recordings/Voice Recorder/",
            "Lecture.m4a",
            &flags
        ));
        assert!(is_song(
            "Music/Live Recordings/",
            "Yellow (Live).mp3",
            &flags
        ));
    }

    #[test]
    fn voice_notes_are_excluded_and_songs_shared_in_chats_are_kept() {
        let flags = AudioFlags::default();
        assert!(!is_song(
            "Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Voice Notes/202347/",
            "PTT-20261120-WA0003.opus",
            &flags,
        ));
        assert!(!is_song(
            "Android/media/com.whatsapp.w4b/WhatsApp Business/Media/WhatsApp Business Voice Notes/202347/",
            "PTT-20261120-WA0001.opus",
            &flags,
        ));
        assert!(is_song(
            "Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Audio/",
            "AUD-20261120-WA0002.mp3",
            &flags,
        ));
        assert!(!is_song("Telegram/Telegram Audio/", "4_5823.ogg", &flags));
        assert!(is_song("Telegram/Telegram Audio/", "Kesariya.mp3", &flags));
        assert!(!is_song(
            "Recordings/Call recordings/",
            "Call with Amma.m4a",
            &flags
        ));
    }

    #[test]
    fn a_path_outside_its_root_has_no_folder_parts() {
        assert_eq!(
            path_in_root("Music/Offline/English/", "Music/Offline/"),
            vec!["English"]
        );
        assert!(path_in_root("Music/", "Music/Offline/").is_empty());
        assert!(path_in_root("Music/Other/", "Music/Offline/").is_empty());
        assert_eq!(
            path_in_root("Coldplay/Parachutes/", ""),
            vec!["Coldplay", "Parachutes"]
        );
    }
}
