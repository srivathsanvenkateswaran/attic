//! Port of data/Models.kt. The shapes every crate shares.
//!
//! Desktop has no MediaStore. `media_id` is the song's index in the latest scan, used only as a
//! cheap handle inside one run; saved data always refers to a song by [`Track::key`], which is
//! `relative_path + display_name`, the same rule as Android's `Track.key` (see LibraryBuilder.kt).
//! `relative_path` starts with the added music folder's own name and ends with `/`, so adding a
//! folder called `Music` gives the same keys as the phone's `Music/` files.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One audio file as the scan read it, before any cleanup. `None` fields were absent from the tags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawTrack {
    pub media_id: i64,
    /// The file name with its extension, such as `01 Song.mp3`.
    pub display_name: String,
    /// The folder path from the music folder's name down, ending with `/`, such as `Music/Artist/Album/`.
    pub relative_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// The raw track-number tag, such as `3` or `3/12`.
    pub cd_track_number: Option<String>,
    pub duration_ms: i64,
    pub year: Option<i32>,
    /// When the file arrived: its creation time, else its modification time, in seconds since the epoch.
    pub date_added_sec: i64,
    /// Which music folder the file is under. Plays the part of Android's MediaStore volume.
    pub volume: String,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub genre: Option<String>,
    /// Desktop only: the absolute path of the file.
    pub path: PathBuf,
    /// Desktop only: the file's modification time in seconds, for rescans and lyric checks.
    pub modified_sec: i64,
    /// Desktop only: the file's size in bytes.
    pub size_bytes: u64,
}

impl RawTrack {
    pub const PRIMARY_VOLUME: &'static str = "external_primary";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// Survives a rescan, unlike `media_id`, so saved data refers to tracks by this.
    pub key: String,
    pub media_id: i64,
    pub title: String,
    pub artist: String,
    pub artist_keys: Vec<String>,
    pub album: Option<String>,
    pub album_key: Option<String>,
    pub folder: Option<String>,
    pub track_number: Option<i32>,
    pub duration_ms: i64,
    pub year: Option<i32>,
    pub date_added_sec: i64,
    /// The genre tag, minus the YouTube category names some downloaders write there.
    pub genre: Option<String>,
    pub composer: Option<String>,
    /// Desktop only: the absolute path of the file, for playback, covers and analysis.
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub key: String,
    pub name: String,
    pub artist: String,
    pub artist_key: Option<String>,
    pub tracks: Vec<Track>,
    pub year: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Artist {
    pub key: String,
    pub name: String,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
}

/// A folder at the top of a library root that isn't an artist's, such as `Bollywood/`, shown as a read-only playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderPlaylist {
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub folders: Vec<FolderPlaylist>,
    pub track_by_key: std::collections::HashMap<String, usize>,
    pub album_by_key: std::collections::HashMap<String, usize>,
    pub artist_by_key: std::collections::HashMap<String, usize>,
}

impl Library {
    pub fn new(
        tracks: Vec<Track>,
        albums: Vec<Album>,
        artists: Vec<Artist>,
        folders: Vec<FolderPlaylist>,
    ) -> Self {
        let track_by_key = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.key.clone(), i))
            .collect();
        let album_by_key = albums
            .iter()
            .enumerate()
            .map(|(i, a)| (a.key.clone(), i))
            .collect();
        let artist_by_key = artists
            .iter()
            .enumerate()
            .map(|(i, a)| (a.key.clone(), i))
            .collect();
        Self {
            tracks,
            albums,
            artists,
            folders,
            track_by_key,
            album_by_key,
            artist_by_key,
        }
    }
    pub fn track(&self, key: &str) -> Option<&Track> {
        self.track_by_key.get(key).map(|&i| &self.tracks[i])
    }
    pub fn album(&self, key: &str) -> Option<&Album> {
        self.album_by_key.get(key).map(|&i| &self.albums[i])
    }
    pub fn artist(&self, key: &str) -> Option<&Artist> {
        self.artist_by_key.get(key).map(|&i| &self.artists[i])
    }
}
