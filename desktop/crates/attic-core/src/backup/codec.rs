//! The backup file codec (BackupCodec.kt): UTF-8 JSON, plain or gzipped.
//!
//! The top level names the format and a schema version. A reader accepts any schema up to
//! [`SCHEMA_VERSION`] and ignores fields it doesn't know, so a later version can add fields without
//! a new number. A change an older reader would misread (a field renamed, or its meaning changed)
//! raises the number; a reader refuses a number above its own.

use std::io::{Read, Write};

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use thiserror::Error;

use super::model::{
    Backup, BackupEqualiser, BackupEqualiserPreset, BackupInterests, BackupLanguage, BackupLike,
    BackupListen, BackupLyrics, BackupPlay, BackupPlaylist, BackupQueue, BackupSettings,
};

/// The format marker at the top of every file.
pub const FORMAT: &str = "attic-backup";

/// 2 added the equaliser: a version 1 reader would skip it and lose every curve, so it refuses the
/// file instead. 3 added the mood-mix picks for the same reason. Version 1 and 2 files still read.
pub const SCHEMA_VERSION: i32 = 3;

/// Refused above this. Real backups are a few megabytes.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

/// Why a file could not be read as a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BackupReadReason {
    /// Not JSON, or JSON that isn't an Attic backup.
    #[error("not an Attic backup")]
    NotABackup,
    /// An Attic backup written by a newer version, with a schema this one doesn't know.
    #[error("made by a newer version of Attic")]
    TooNew,
    /// An Attic backup that is cut short or has fields of the wrong type.
    #[error("damaged backup file")]
    Damaged,
    /// Larger than any real backup, so it is refused before it fills the memory.
    #[error("backup file is too large")]
    TooLarge,
}

/// A file that could not be read, with the underlying parser or gzip error when there was one.
#[derive(Debug, Error)]
#[error("{reason}")]
pub struct BackupReadError {
    pub reason: BackupReadReason,
    #[source]
    pub cause: Option<Box<dyn std::error::Error + Send + Sync + 'static>>,
}

impl BackupReadError {
    pub fn new(reason: BackupReadReason) -> Self {
        Self {
            reason,
            cause: None,
        }
    }

    fn with_cause(
        reason: BackupReadReason,
        cause: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            reason,
            cause: Some(Box::new(cause)),
        }
    }
}

/// Writes the file: compact JSON with the same field names and numbers the Android app writes.
///
/// Nulls are omitted, as `JSONObject.putOpt` does, so a missing field reads back as null.
pub fn encode(backup: &Backup) -> String {
    let encoded = Encoded {
        format: FORMAT,
        schema_version: SCHEMA_VERSION,
        created_at: backup.created_at,
        app_version: &backup.app_version,
        settings: &backup.settings,
        likes: &backup.likes,
        playlists: &backup.playlists,
        plays: &backup.plays,
        listens: &backup.listens,
        lyrics: &backup.lyrics,
        languages: &backup.languages,
        queue: &backup.queue,
        equaliser: EncodedEqualiser {
            songs: &backup.equaliser_songs,
            albums: backup
                .equaliser_albums
                .iter()
                .map(AlbumCurveWire::from)
                .collect(),
            presets: &backup.equaliser_presets,
        },
        interests: &backup.interests,
    };
    serde_json::to_string(&encoded).expect("serialising a backup into a String cannot fail")
}

/// Gzips a JSON string, the form carried in the platform's own backup.
pub fn gzip(text: &str) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(text.as_bytes())
        .expect("in-memory gzip writes cannot fail");
    encoder.finish().expect("in-memory gzip writes cannot fail")
}

/// Reads a backup from a file's bytes, plain or gzipped.
pub fn decode_bytes(bytes: &[u8]) -> Result<Backup, BackupReadError> {
    if bytes.len() > MAX_BYTES {
        return Err(BackupReadError::new(BackupReadReason::TooLarge));
    }
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let text = gunzip(bytes)?;
        decode_text(&text)
    } else {
        decode_text(&String::from_utf8_lossy(bytes))
    }
}

/// Reads a backup from a JSON string, plain or with a leading byte-order mark.
pub fn decode_text(text: &str) -> Result<Backup, BackupReadError> {
    let trimmed = text.trim_start_matches('\u{feff}');
    let root: Value = match serde_json::from_str(trimmed) {
        Ok(value) => value,
        Err(_) => return Err(BackupReadError::new(failure_reason(text))),
    };
    let object = match root.as_object() {
        Some(object) => object,
        // Cut short and not JSON at all look alike to the parser; the format marker tells them apart.
        None => return Err(BackupReadError::new(failure_reason(text))),
    };
    if object.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(BackupReadError::new(BackupReadReason::NotABackup));
    }
    let version = match object.get("schemaVersion") {
        Some(Value::Number(number)) => json_number_to_i64(number),
        _ => return Err(BackupReadError::new(BackupReadReason::Damaged)),
    };
    if version < 1 {
        return Err(BackupReadError::new(BackupReadReason::Damaged));
    }
    if version > i64::from(SCHEMA_VERSION) {
        return Err(BackupReadError::new(BackupReadReason::TooNew));
    }
    let decoded: DecodedRoot = serde_json::from_value(root)
        .map_err(|e| BackupReadError::with_cause(BackupReadReason::Damaged, e))?;
    Ok(decoded.into())
}

fn failure_reason(text: &str) -> BackupReadReason {
    if text.contains("\"attic-backup\"") {
        BackupReadReason::Damaged
    } else {
        BackupReadReason::NotABackup
    }
}

fn gunzip(bytes: &[u8]) -> Result<String, BackupReadError> {
    let mut decoder = GzDecoder::new(bytes);
    let mut out = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = decoder
            .read(&mut buffer)
            .map_err(|e| BackupReadError::with_cause(BackupReadReason::Damaged, e))?;
        if count == 0 {
            break;
        }
        out.extend_from_slice(&buffer[..count]);
        if out.len() > MAX_BYTES {
            return Err(BackupReadError::new(BackupReadReason::TooLarge));
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn json_number_to_i64(number: &serde_json::Number) -> i64 {
    number
        .as_i64()
        .or_else(|| number.as_u64().map(|value| value as i64))
        .unwrap_or_else(|| number.as_f64().unwrap_or(0.0) as i64)
}

// Typed reads that behave the same on Android's org.json and on serde_json, which differ in how far
// they coerce a value of the wrong type.

pub(super) fn number_i64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Number(number) => Ok(json_number_to_i64(&number)),
        _ => Err(serde::de::Error::custom("expected a number")),
    }
}

pub(super) fn number_i32<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i32, D::Error> {
    Ok(number_i64(deserializer)? as i32)
}

pub(super) fn bool_or_false<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
}

pub(super) fn empty_list_on_null<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

pub(super) fn number_or_zero<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    Ok(match Option::<Value>::deserialize(deserializer)? {
        Some(Value::Number(number)) => json_number_to_i64(&number),
        _ => 0,
    })
}

#[derive(Serialize)]
struct Encoded<'a> {
    format: &'static str,
    #[serde(rename = "schemaVersion")]
    schema_version: i32,
    #[serde(rename = "createdAt")]
    created_at: i64,
    #[serde(rename = "appVersion", skip_serializing_if = "Option::is_none")]
    app_version: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings: &'a Option<BackupSettings>,
    likes: &'a [BackupLike],
    playlists: &'a [BackupPlaylist],
    plays: &'a [BackupPlay],
    listens: &'a [BackupListen],
    lyrics: &'a [BackupLyrics],
    languages: &'a [BackupLanguage],
    #[serde(skip_serializing_if = "Option::is_none")]
    queue: &'a Option<BackupQueue>,
    equaliser: EncodedEqualiser<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interests: &'a Option<BackupInterests>,
}

#[derive(Serialize)]
struct EncodedEqualiser<'a> {
    songs: &'a [BackupEqualiser],
    albums: Vec<AlbumCurveWire<'a>>,
    presets: &'a [BackupEqualiserPreset],
}

#[derive(Serialize)]
struct AlbumCurveWire<'a> {
    album: &'a str,
    gains: &'a str,
    #[serde(rename = "savedAt")]
    saved_at: i64,
}

impl<'a> From<&'a BackupEqualiser> for AlbumCurveWire<'a> {
    fn from(curve: &'a BackupEqualiser) -> Self {
        Self {
            album: &curve.target,
            gains: &curve.gains,
            saved_at: curve.saved_at,
        }
    }
}

#[derive(Deserialize)]
struct DecodedRoot {
    #[serde(rename = "createdAt", deserialize_with = "number_i64")]
    created_at: i64,
    #[serde(rename = "appVersion", default)]
    app_version: Option<String>,
    #[serde(default)]
    settings: Option<BackupSettings>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    likes: Vec<BackupLike>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    playlists: Vec<BackupPlaylist>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    plays: Vec<BackupPlay>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    listens: Vec<BackupListen>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    lyrics: Vec<BackupLyrics>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    languages: Vec<BackupLanguage>,
    #[serde(default)]
    queue: Option<BackupQueue>,
    #[serde(default)]
    equaliser: Option<DecodedEqualiser>,
    #[serde(default)]
    interests: Option<BackupInterests>,
}

#[derive(Deserialize)]
struct DecodedEqualiser {
    #[serde(default, deserialize_with = "empty_list_on_null")]
    songs: Vec<BackupEqualiser>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    albums: Vec<AlbumCurveWireOwned>,
    #[serde(default, deserialize_with = "empty_list_on_null")]
    presets: Vec<BackupEqualiserPreset>,
}

#[derive(Deserialize)]
struct AlbumCurveWireOwned {
    album: String,
    gains: String,
    #[serde(rename = "savedAt", deserialize_with = "number_i64")]
    saved_at: i64,
}

impl From<DecodedRoot> for Backup {
    fn from(root: DecodedRoot) -> Self {
        let equaliser = root.equaliser.unwrap_or(DecodedEqualiser {
            songs: Vec::new(),
            albums: Vec::new(),
            presets: Vec::new(),
        });
        Self {
            created_at: root.created_at,
            app_version: root.app_version,
            settings: root.settings,
            likes: root.likes,
            playlists: root.playlists,
            plays: root.plays,
            listens: root.listens,
            lyrics: root.lyrics,
            languages: root.languages,
            queue: root.queue,
            equaliser_songs: equaliser.songs,
            equaliser_albums: equaliser
                .albums
                .into_iter()
                .map(|curve| BackupEqualiser {
                    target: curve.album,
                    gains: curve.gains,
                    saved_at: curve.saved_at,
                })
                .collect(),
            equaliser_presets: equaliser.presets,
            interests: root.interests,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Backup {
        Backup {
            created_at: 1_795_000_000_000,
            app_version: Some("1.0.0".into()),
            settings: Some(BackupSettings {
                theme: Some("Light".into()),
                ui_style: Some("Comfort".into()),
                autoplay: Some(false),
                equaliser_on: Some(true),
                equaliser_default: Some("6,4,0,0,-2,0,-1,-5,5,1".into()),
            }),
            likes: vec![BackupLike {
                song: "Music/Hindi/Kabira.mp3".into(),
                liked_at: 1_790_000_000_000,
            }],
            playlists: vec![
                BackupPlaylist {
                    name: "Late drive".into(),
                    created_at: 1_780_000_000_000,
                    songs: vec![
                        "Music/Hindi/Kabira.mp3".into(),
                        "Music/English/Viva La Vida.mp3".into(),
                    ],
                },
                BackupPlaylist {
                    name: "Empty".into(),
                    created_at: 1_781_000_000_000,
                    songs: Vec::new(),
                },
            ],
            plays: vec![BackupPlay {
                song: "Music/Hindi/Kabira.mp3".into(),
                last_played_at: 1_794_000_000_000,
                play_count: 214,
            }],
            listens: vec![
                BackupListen {
                    song: "Music/Hindi/Kabira.mp3".into(),
                    started_at: 1_794_000_000_000,
                    listened_ms: 180_000,
                    duration_ms: 240_000,
                    outcome: "finished".into(),
                    context: Some("Late drive".into()),
                    radio_cross: false,
                },
                BackupListen {
                    song: "Music/English/Viva La Vida.mp3".into(),
                    started_at: 1_794_000_300_000,
                    listened_ms: 9_000,
                    duration_ms: 242_000,
                    outcome: "skipped".into(),
                    context: None,
                    radio_cross: true,
                },
            ],
            lyrics: vec![
                BackupLyrics {
                    song: "Music/Hindi/Kabira.mp3".into(),
                    synced: Some("[00:01.00] Pehli line \"quoted\"\n[00:05.00] दूसरी".into()),
                    plain: None,
                    instrumental: false,
                    fetched_at: 1_793_000_000_000,
                },
                BackupLyrics {
                    song: "Music/Phonk/GHOST!.mp3".into(),
                    synced: None,
                    plain: None,
                    instrumental: true,
                    fetched_at: 1_793_000_000_001,
                },
            ],
            languages: vec![BackupLanguage {
                song: "Music/Hindi/Kabira.mp3".into(),
                language: "hi".into(),
                source: "manual".into(),
            }],
            queue: Some(BackupQueue {
                songs: vec![
                    "Music/Hindi/Kabira.mp3".into(),
                    "Music/English/Viva La Vida.mp3".into(),
                ],
                index: 1,
                position_ms: 107_000,
                repeat_mode: 2,
                shuffle: true,
                base_order: Some(vec![
                    "Music/English/Viva La Vida.mp3".into(),
                    "Music/Hindi/Kabira.mp3".into(),
                ]),
                context: Some("Late drive".into()),
                radio_seed: None,
            }),
            equaliser_songs: vec![BackupEqualiser {
                target: "Music/Hindi/Kabira.mp3".into(),
                gains: "-1.5,-3,-3,1.5,3.75,3.75,3,1.5,0,-1.5".into(),
                saved_at: 1_794_100_000_000,
            }],
            equaliser_albums: vec![BackupEqualiser {
                target: "monsoon tapes|kavya".into(),
                gains: "5.5,4.25,3.5,2.5,1.25,0,0,0,0,0".into(),
                saved_at: 1_794_200_000_000,
            }],
            equaliser_presets: vec![BackupEqualiserPreset {
                name: "Car \"loud\"".into(),
                gains: "3,3,0,0,0,0,0,0,2,2".into(),
                created_at: 1_794_300_000_000,
            }],
            interests: Some(BackupInterests {
                moods: vec!["chill".into(), "focus".into()],
                genres: vec!["hip hop".into()],
                languages: vec!["ta".into(), "en".into()],
                updated_at: 1_795_000_000_000,
            }),
        }
    }

    // Written by hand from the fields BackupCodec.kt puts, in the order it puts them. Android's
    // writer uses the same compact JSON, the same field names and the same omitted nulls.
    const EXPECTED_JSON: &str = concat!(
        r#"{"format":"attic-backup","schemaVersion":3,"createdAt":1795000000000,"appVersion":"1.0.0","#,
        r#""settings":{"theme":"Light","uiStyle":"Comfort","autoplay":false,"equaliserOn":true,"equaliserDefault":"6,4,0,0,-2,0,-1,-5,5,1"},"#,
        r#""likes":[{"song":"Music/Hindi/Kabira.mp3","likedAt":1790000000000}],"#,
        r#""playlists":[{"name":"Late drive","createdAt":1780000000000,"songs":["Music/Hindi/Kabira.mp3","Music/English/Viva La Vida.mp3"]},{"name":"Empty","createdAt":1781000000000,"songs":[]}],"#,
        r#""plays":[{"song":"Music/Hindi/Kabira.mp3","lastPlayedAt":1794000000000,"playCount":214}],"#,
        r#""listens":[{"song":"Music/Hindi/Kabira.mp3","startedAt":1794000000000,"listenedMs":180000,"durationMs":240000,"outcome":"finished","context":"Late drive","radioCross":false},{"song":"Music/English/Viva La Vida.mp3","startedAt":1794000300000,"listenedMs":9000,"durationMs":242000,"outcome":"skipped","radioCross":true}],"#,
        r#""lyrics":[{"song":"Music/Hindi/Kabira.mp3","synced":"[00:01.00] Pehli line \"quoted\"\n[00:05.00] दूसरी","instrumental":false,"fetchedAt":1793000000000},{"song":"Music/Phonk/GHOST!.mp3","instrumental":true,"fetchedAt":1793000000001}],"#,
        r#""languages":[{"song":"Music/Hindi/Kabira.mp3","language":"hi","source":"manual"}],"#,
        r#""queue":{"songs":["Music/Hindi/Kabira.mp3","Music/English/Viva La Vida.mp3"],"index":1,"positionMs":107000,"repeatMode":2,"shuffle":true,"baseOrder":["Music/English/Viva La Vida.mp3","Music/Hindi/Kabira.mp3"],"context":"Late drive"},"#,
        r#""equaliser":{"songs":[{"song":"Music/Hindi/Kabira.mp3","gains":"-1.5,-3,-3,1.5,3.75,3.75,3,1.5,0,-1.5","savedAt":1794100000000}],"albums":[{"album":"monsoon tapes|kavya","gains":"5.5,4.25,3.5,2.5,1.25,0,0,0,0,0","savedAt":1794200000000}],"presets":[{"name":"Car \"loud\"","gains":"3,3,0,0,0,0,0,0,2,2","createdAt":1794300000000}]},"#,
        r#""interests":{"moods":["chill","focus"],"genres":["hip hop"],"languages":["ta","en"],"updatedAt":1795000000000}}"#,
    );

    fn assert_reason(reason: BackupReadReason, text: &str) {
        match decode_text(text) {
            Err(error) => assert_eq!(reason, error.reason),
            Ok(_) => panic!("expected {reason} for {text}"),
        }
    }

    #[test]
    fn round_trip_keeps_everything() {
        assert_eq!(full(), decode_text(&encode(&full())).unwrap());
    }

    #[test]
    fn gzipped_copy_reads_the_same() {
        assert_eq!(full(), decode_bytes(&gzip(&encode(&full()))).unwrap());
    }

    #[test]
    fn encoded_json_matches_the_android_fields() {
        assert_eq!(EXPECTED_JSON, encode(&full()));
        assert_eq!(full(), decode_text(EXPECTED_JSON).unwrap());
    }

    #[test]
    fn plain_bytes_with_byte_order_mark_read() {
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend_from_slice(encode(&full()).as_bytes());
        assert_eq!(full(), decode_bytes(&bytes).unwrap());
    }

    #[test]
    fn empty_backup_round_trips() {
        let empty = Backup {
            created_at: 1,
            ..Default::default()
        };
        assert_eq!(empty, decode_text(&encode(&empty)).unwrap());
    }

    #[test]
    fn file_starts_with_format_and_version() {
        let text = encode(&full());
        assert!(text.contains("\"format\":\"attic-backup\""));
        assert!(text.contains("\"schemaVersion\":3"));
    }

    #[test]
    fn missing_sections_and_unknown_fields_are_fine() {
        let backup = decode_text(
            r#"{"format":"attic-backup","schemaVersion":1,"createdAt":5,"addedLater":{"x":1},
               "likes":[{"song":"a.mp3","likedAt":2,"rating":5}]}"#,
        )
        .unwrap();
        assert_eq!(
            vec![BackupLike {
                song: "a.mp3".into(),
                liked_at: 2
            }],
            backup.likes
        );
        assert!(backup.playlists.is_empty());
        assert!(backup.queue.is_none());
        assert!(backup.settings.is_none());
    }

    #[test]
    fn version_one_backup_still_reads_with_no_equaliser() {
        let backup = decode_text(
            r#"{"format":"attic-backup","schemaVersion":1,"createdAt":5,"settings":{"theme":"Dark","autoplay":true},
               "likes":[{"song":"a.mp3","likedAt":2}]}"#,
        )
        .unwrap();
        assert_eq!(
            vec![BackupLike {
                song: "a.mp3".into(),
                liked_at: 2
            }],
            backup.likes
        );
        assert_eq!(
            Some(BackupSettings {
                theme: Some("Dark".into()),
                ui_style: None,
                autoplay: Some(true),
                equaliser_on: None,
                equaliser_default: None,
            }),
            backup.settings
        );
        assert!(backup.equaliser_songs.is_empty());
        assert!(backup.equaliser_albums.is_empty());
        assert!(backup.equaliser_presets.is_empty());
    }

    #[test]
    fn equaliser_songs_count_among_the_backups_songs() {
        let songs = full().songs();
        assert!(songs.contains("Music/Hindi/Kabira.mp3"));
        assert!(!songs.contains("monsoon tapes|kavya"));
    }

    #[test]
    fn newer_schema_is_refused() {
        assert_reason(
            BackupReadReason::TooNew,
            r#"{"format":"attic-backup","schemaVersion":4,"createdAt":5}"#,
        );
    }

    #[test]
    fn version_one_and_two_files_still_read_and_have_no_picks() {
        let backup = decode_text(r#"{"format":"attic-backup","schemaVersion":1,"createdAt":5,"likes":[{"song":"a","likedAt":2}]}"#).unwrap();
        assert!(backup.interests.is_none());
        assert_eq!(1, backup.likes.len());
    }

    #[test]
    fn picks_with_missing_lists_read_as_empty() {
        let backup = decode_text(r#"{"format":"attic-backup","schemaVersion":3,"createdAt":5,"interests":{"moods":["party"]}}"#).unwrap();
        assert_eq!(
            Some(BackupInterests {
                moods: vec!["party".into()],
                genres: Vec::new(),
                languages: Vec::new(),
                updated_at: 0,
            }),
            backup.interests
        );
    }

    #[test]
    fn no_picks_writes_no_section() {
        let mut backup = full();
        backup.interests = None;
        assert!(!encode(&backup).contains("interests"));
    }

    #[test]
    fn bad_schema_number_is_damaged() {
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":0,"createdAt":5}"#,
        );
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","createdAt":5}"#,
        );
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":"3","createdAt":5}"#,
        );
    }

    #[test]
    fn other_json_is_not_a_backup() {
        assert_reason(BackupReadReason::NotABackup, r#"{"playlists":[]}"#);
        assert_reason(BackupReadReason::NotABackup, "[1,2,3]");
        assert_reason(BackupReadReason::NotABackup, "ID3\u{3} not json at all");
        assert_reason(BackupReadReason::NotABackup, "");
    }

    #[test]
    fn truncated_file_is_damaged() {
        let text = encode(&full());
        let half = text.chars().count() / 2;
        let cut = text
            .char_indices()
            .nth(half)
            .map_or(text.len(), |(index, _)| index);
        assert_reason(BackupReadReason::Damaged, &text[..cut]);
    }

    #[test]
    fn wrong_types_are_damaged() {
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":1,"createdAt":5,"likes":[{"song":7,"likedAt":2}]}"#,
        );
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":1,"createdAt":5,"likes":{"song":"a"}}"#,
        );
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":1,"createdAt":"yesterday"}"#,
        );
    }

    #[test]
    fn broken_gzip_is_damaged() {
        let zipped = gzip(&encode(&full()));
        assert_reason_bytes(BackupReadReason::Damaged, &zipped[..zipped.len() / 2]);
    }

    #[test]
    fn oversized_file_is_refused() {
        assert_reason_bytes(BackupReadReason::TooLarge, &vec![0u8; MAX_BYTES + 1]);
    }

    #[test]
    fn expanded_gzip_is_refused_before_it_fills_the_memory() {
        let zipped = gzip(&"a".repeat(MAX_BYTES + 1));
        assert_reason_bytes(BackupReadReason::TooLarge, &zipped);
    }

    #[test]
    fn floats_and_non_numbers_follow_the_kotlin_reads() {
        let backup = decode_text(
            r#"{"format":"attic-backup","schemaVersion":3.9,"createdAt":5.7,"likes":[{"song":"a","likedAt":2.9,"x":1}],
               "interests":{"updatedAt":"not a number"}}"#,
        )
        .unwrap();
        assert_eq!(5, backup.created_at);
        assert_eq!(2, backup.likes[0].liked_at);
        assert_eq!(0, backup.interests.unwrap().updated_at);
        assert_reason(
            BackupReadReason::Damaged,
            r#"{"format":"attic-backup","schemaVersion":0.9,"createdAt":5}"#,
        );
    }

    #[test]
    fn null_booleans_and_lists_read_as_defaults() {
        let backup = decode_text(
            r#"{"format":"attic-backup","schemaVersion":3,"createdAt":5,"likes":null,
               "listens":[{"song":"a","startedAt":1,"listenedMs":2,"durationMs":3,"outcome":"x","radioCross":null}],
               "lyrics":[{"song":"a","synced":null,"instrumental":null,"fetchedAt":4}],
               "queue":{"songs":["a"],"index":0,"positionMs":0,"repeatMode":0,"shuffle":null,"baseOrder":null},
               "interests":{"moods":null,"genres":["pop"]}}"#,
        )
        .unwrap();
        assert!(backup.likes.is_empty());
        assert!(!backup.listens[0].radio_cross);
        assert!(!backup.lyrics[0].instrumental);
        assert!(!backup.queue.as_ref().unwrap().shuffle);
        assert!(backup.queue.as_ref().unwrap().base_order.is_none());
        assert!(backup.interests.unwrap().moods.is_empty());
    }

    fn assert_reason_bytes(reason: BackupReadReason, bytes: &[u8]) {
        match decode_bytes(bytes) {
            Err(error) => assert_eq!(reason, error.reason),
            Ok(_) => panic!("expected {reason} for {} bytes", bytes.len()),
        }
    }
}
