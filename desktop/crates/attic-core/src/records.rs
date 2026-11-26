//! The rows of Android's Room database (data/Database.kt, schema 8), as plain structs.
//!
//! `attic-store` reads and writes them with the same table and column names as
//! `app/schemas/app.attic.player.data.AtticDatabase/8.json`; every other crate uses these types and
//! never touches SQL. Times are milliseconds since the epoch unless a name says otherwise. Blobs
//! (`embedding`, `chroma`, `top`, `scores`, `intro_energy`, `outro_energy`) keep Android's byte
//! layout, so a backup or a future sync reads the same bytes on both.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Liked {
    pub track_key: String,
    pub liked_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistTrack {
    pub playlist_id: i64,
    pub track_key: String,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub track_key: String,
    pub last_played_at: i64,
    pub play_count: i32,
}

/// The queue as it stood, restored on the next launch. Keys are newline separated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedQueue {
    pub queue_keys: String,
    pub index: i32,
    pub position_ms: i64,
    pub repeat_mode: i32,
    pub shuffle: bool,
    pub base_keys: Option<String>,
    pub context_name: Option<String>,
    pub radio_seed: Option<String>,
}

/// `found == false` records a checked miss, so bulk downloads don't keep asking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub track_key: String,
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
    pub found: bool,
    pub fetched_at: i64,
    /// A `LyricsSource` id such as `lrclib`. Lyrics read from the song's files replace downloaded ones.
    pub source: String,
}

/// When a song's files were last read for lyrics. Times are file modification times in seconds;
/// `None` for the sidecar means there was no `.lrc` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalLyricsCheck {
    pub track_key: String,
    pub audio_modified_sec: i64,
    pub sidecar_modified_sec: Option<i64>,
}

/// One row per listen, kept for good.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListeningEvent {
    pub id: i64,
    pub track_key: String,
    pub started_at: i64,
    pub listened_ms: i64,
    pub duration_ms: i64,
    pub outcome: String,
    pub context_name: Option<String>,
    pub radio_cross: bool,
}

/// What analysis learned from a file. `embedding == None` records a file that couldn't be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongAnalysis {
    pub track_key: String,
    pub model_version: i32,
    pub embedding: Option<Vec<u8>>,
    pub chroma: Option<Vec<u8>>,
    pub analyzed_at: i64,
    pub embedding_norm: Option<f32>,
}

/// A song's five strongest Discogs styles, as `StyleCodec` stores them. Empty `top` = unreadable file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongStyles {
    pub track_key: String,
    pub model_version: i32,
    pub top: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongLoudness {
    pub track_key: String,
    pub version: i32,
    pub integrated_lufs: Option<f64>,
    /// 1.0 at full scale.
    pub sample_peak: Option<f64>,
    pub measured_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongMoods {
    pub track_key: String,
    pub version: i32,
    pub exact: bool,
    pub scores: Vec<u8>,
}

/// A language from your own correction or an imported file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongLanguage {
    pub track_key: String,
    pub language: String,
    pub source: String,
}

/// Where a song really starts and ends, its level and beat near both ends, its key and how busy it
/// is. `decoded_ms == None` records a file that couldn't be measured. `key` is 0–11 major, 12–23 minor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongTransitions {
    pub track_key: String,
    pub version: i32,
    pub decoded_ms: Option<i64>,
    pub audio_start_ms: Option<i64>,
    pub audio_end_ms: Option<i64>,
    pub outro_start_ms: Option<i64>,
    pub intro_bpm: Option<f64>,
    pub intro_beat_ms: Option<i64>,
    pub intro_beat_confidence: Option<f32>,
    pub outro_bpm: Option<f64>,
    pub outro_beat_ms: Option<i64>,
    pub outro_beat_confidence: Option<f32>,
    pub energy: Option<f32>,
    pub key: Option<i32>,
    pub key_confidence: Option<f32>,
    pub intro_energy: Option<Vec<u8>>,
    pub outro_energy: Option<Vec<u8>>,
    pub measured_at: i64,
}

/// What radio reads from `SongTransitions` to order picks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowTraits {
    pub track_key: String,
    pub intro_bpm: Option<f64>,
    pub intro_beat_confidence: Option<f32>,
    pub outro_bpm: Option<f64>,
    pub outro_beat_confidence: Option<f32>,
    pub energy: Option<f32>,
    pub key: Option<i32>,
    pub key_confidence: Option<f32>,
}

pub const EQ_SCOPE_SONG: &str = "song";
pub const EQ_SCOPE_ALBUM: &str = "album";

/// An equaliser curve saved for one song (`scope == "song"`, `key` = track key) or one album
/// (`scope == "album"`, `key` = album key). `gains` is the curve as `EqCurve.encode` writes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqSetting {
    pub scope: String,
    pub key: String,
    pub gains: String,
    pub saved_at: i64,
}

/// A curve saved under a name of your own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    pub id: i64,
    pub name: String,
    pub gains: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddingRow {
    pub track_key: String,
    pub embedding: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct MoodInputRow {
    pub track_key: String,
    pub embedding: Vec<u8>,
    pub embedding_norm: Option<f32>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct MoodRow {
    pub track_key: String,
    pub exact: bool,
    pub scores: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct StylesRow {
    pub track_key: String,
    pub top: Vec<u8>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsTextRow {
    pub track_key: String,
    pub plain: Option<String>,
    pub synced: Option<String>,
    pub instrumental: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct OutcomeCount {
    pub track_key: String,
    pub outcome: String,
    pub total: i32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct CrossCount {
    pub outcome: String,
    pub total: i32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct PlayCount {
    pub track_key: String,
    pub play_count: i32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct EventStart {
    pub track_key: String,
    pub started_at: i64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RecentListen {
    pub track_key: String,
    pub started_at: i64,
    pub outcome: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ListenRow {
    pub track_key: String,
    pub started_at: i64,
    pub listened_ms: i64,
    pub outcome: String,
    pub context_name: Option<String>,
}
