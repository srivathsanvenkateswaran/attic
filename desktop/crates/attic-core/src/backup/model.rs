//! The types a backup file holds, in the file's own terms (Backup.kt).
//!
//! A song is its library key, the file's path relative to its volume, the same key the database
//! uses. Song analysis is deliberately absent: it is derived from the audio, about 34 KB a song,
//! and runs again on its own while the device charges. Field names here are the JSON names, so the
//! file written on one platform reads on the other.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::codec::{bool_or_false, empty_list_on_null, number_i32, number_i64, number_or_zero};

/// Everything a backup file holds. Its wire shape is built in [`super::codec`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Backup {
    /// Milliseconds since the epoch.
    pub created_at: i64,
    pub app_version: Option<String>,
    pub settings: Option<BackupSettings>,
    pub likes: Vec<BackupLike>,
    pub playlists: Vec<BackupPlaylist>,
    pub plays: Vec<BackupPlay>,
    pub listens: Vec<BackupListen>,
    pub lyrics: Vec<BackupLyrics>,
    pub languages: Vec<BackupLanguage>,
    pub queue: Option<BackupQueue>,
    /// Equaliser curves saved for single songs, by song.
    pub equaliser_songs: Vec<BackupEqualiser>,
    /// Curves saved for albums, by album key: the album's name and artist as the library files them.
    pub equaliser_albums: Vec<BackupEqualiser>,
    pub equaliser_presets: Vec<BackupEqualiserPreset>,
    /// Mood-mix picks. `None` in a file from before schema 3, or with none picked.
    pub interests: Option<BackupInterests>,
}

impl Backup {
    /// Every song the backup mentions, once each. Album curves are not songs.
    pub fn songs(&self) -> BTreeSet<String> {
        let mut songs = BTreeSet::new();
        for like in &self.likes {
            songs.insert(like.song.clone());
        }
        for playlist in &self.playlists {
            for song in &playlist.songs {
                songs.insert(song.clone());
            }
        }
        for play in &self.plays {
            songs.insert(play.song.clone());
        }
        for listen in &self.listens {
            songs.insert(listen.song.clone());
        }
        for lyrics in &self.lyrics {
            songs.insert(lyrics.song.clone());
        }
        for language in &self.languages {
            songs.insert(language.song.clone());
        }
        for curve in &self.equaliser_songs {
            songs.insert(curve.target.clone());
        }
        songs
    }
}

/// Names as the app's theme and UI style spell them. `None` when absent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(rename = "uiStyle", default, skip_serializing_if = "Option::is_none")]
    pub ui_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autoplay: Option<bool>,
    #[serde(
        rename = "equaliserOn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub equaliser_on: Option<bool>,
    /// The default equaliser curve, encoded as the app stores it. Empty is flat.
    #[serde(
        rename = "equaliserDefault",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub equaliser_default: Option<String>,
}

/// A curve saved for one song or album: `target` is the song or the album key, `gains` the curve encoded.
///
/// Song curves name the target `song`; album curves name it `album` (see [`super::codec`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupEqualiser {
    #[serde(rename = "song")]
    pub target: String,
    pub gains: String,
    #[serde(rename = "savedAt", deserialize_with = "number_i64")]
    pub saved_at: i64,
}

/// A named curve of the user's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupEqualiserPreset {
    pub name: String,
    pub gains: String,
    #[serde(rename = "createdAt", deserialize_with = "number_i64")]
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupLike {
    pub song: String,
    #[serde(rename = "likedAt", deserialize_with = "number_i64")]
    pub liked_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupPlaylist {
    pub name: String,
    #[serde(rename = "createdAt", deserialize_with = "number_i64")]
    pub created_at: i64,
    pub songs: Vec<String>,
}

/// One row of the play-count summary behind "Recently played".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupPlay {
    pub song: String,
    #[serde(rename = "lastPlayedAt", deserialize_with = "number_i64")]
    pub last_played_at: i64,
    #[serde(rename = "playCount", deserialize_with = "number_i32")]
    pub play_count: i32,
}

/// One entry of the listening log that radio and Recap read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupListen {
    pub song: String,
    #[serde(rename = "startedAt", deserialize_with = "number_i64")]
    pub started_at: i64,
    #[serde(rename = "listenedMs", deserialize_with = "number_i64")]
    pub listened_ms: i64,
    #[serde(rename = "durationMs", deserialize_with = "number_i64")]
    pub duration_ms: i64,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(rename = "radioCross", default, deserialize_with = "bool_or_false")]
    pub radio_cross: bool,
}

/// Lyrics that were found. Checked misses are not kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupLyrics {
    pub song: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain: Option<String>,
    #[serde(default, deserialize_with = "bool_or_false")]
    pub instrumental: bool,
    #[serde(rename = "fetchedAt", deserialize_with = "number_i64")]
    pub fetched_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupLanguage {
    pub song: String,
    pub language: String,
    pub source: String,
}

/// Mood ids, genre keys and language codes, as the app holds them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupInterests {
    #[serde(default, deserialize_with = "empty_list_on_null")]
    pub moods: Vec<String>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    pub languages: Vec<String>,
    #[serde(rename = "updatedAt", default, deserialize_with = "number_or_zero")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupQueue {
    pub songs: Vec<String>,
    #[serde(deserialize_with = "number_i32")]
    pub index: i32,
    #[serde(rename = "positionMs", deserialize_with = "number_i64")]
    pub position_ms: i64,
    #[serde(rename = "repeatMode", deserialize_with = "number_i32")]
    pub repeat_mode: i32,
    #[serde(default, deserialize_with = "bool_or_false")]
    pub shuffle: bool,
    #[serde(rename = "baseOrder", default, skip_serializing_if = "Option::is_none")]
    pub base_order: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(rename = "radioSeed", default, skip_serializing_if = "Option::is_none")]
    pub radio_seed: Option<String>,
}

/// Moods, genres and languages picked for mood mixes, in the order they were chosen.
///
/// `updated_at` is zero until the first save. A restore may fill in a phone that has never saved
/// any picks, but never replaces picks already saved there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Interests {
    pub moods: Vec<String>,
    pub genres: Vec<String>,
    pub languages: Vec<String>,
    pub updated_at: i64,
}

impl Interests {
    pub fn is_empty(&self) -> bool {
        self.moods.is_empty() && self.genres.is_empty() && self.languages.is_empty()
    }

    /// Never saved: a restore may fill these in.
    pub fn is_unset(&self) -> bool {
        self.updated_at == 0 && self.is_empty()
    }
}
