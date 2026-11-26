//! Reading a file's tags with lofty, and ReplayGain values as playback/ReplayGain.kt reads them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, TagItem};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TagError {
    #[error("cannot open {0}: {1}")]
    Open(PathBuf, #[source] lofty::error::FileParseError),
    #[error("cannot inspect {0}: {1}")]
    Probe(PathBuf, #[source] std::io::Error),
    #[error("cannot parse {0}: {1}")]
    Parse(PathBuf, #[source] lofty::error::FileParseError),
}

/// Volume levelling asked for by a file's tags. Gains are dB against ReplayGain's -18 LUFS, peaks
/// are linear with 1.0 at full scale.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplayGainTags {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
}

impl ReplayGainTags {
    pub fn is_empty(&self) -> bool {
        self.track_gain_db.is_none() && self.album_gain_db.is_none()
    }

    /// Reads the first usable group from `(tag name, value)` pairs. ReplayGain wins over Opus R128,
    /// which wins over iTunes Sound Check. Names are matched without regard to case.
    pub fn parse(fields: &[(String, String)]) -> Option<Self> {
        let mut by_name: HashMap<String, String> = HashMap::new();
        for (name, value) in fields {
            by_name
                .entry(normalize(name))
                .or_insert_with(|| value.clone());
        }

        let replay_gain = Self {
            track_gain_db: by_name
                .get("replaygain_track_gain")
                .and_then(|v| Self::decibels(v)),
            track_peak: by_name
                .get("replaygain_track_peak")
                .and_then(|v| Self::peak(v)),
            album_gain_db: by_name
                .get("replaygain_album_gain")
                .and_then(|v| Self::decibels(v)),
            album_peak: by_name
                .get("replaygain_album_peak")
                .and_then(|v| Self::peak(v)),
        };
        if !replay_gain.is_empty() {
            return Some(replay_gain);
        }

        let r128 = Self {
            track_gain_db: by_name.get("r128_track_gain").and_then(|v| Self::r128(v)),
            track_peak: None,
            album_gain_db: by_name.get("r128_album_gain").and_then(|v| Self::r128(v)),
            album_peak: None,
        };
        if !r128.is_empty() {
            return Some(r128);
        }

        by_name
            .get("itunnorm")
            .and_then(|value| Self::sound_check(value))
    }

    /// Reads a gain such as `-6.48 dB`, `+1.5dB`, `-6,48 dB` or `3 dB`. Out-of-range and garbage
    /// values give `None`.
    pub fn decibels(value: &str) -> Option<f32> {
        let number = first_number(value)?;
        let gain = number.replace(',', ".").parse::<f32>().ok()?;
        (gain.is_finite() && (-60.0..=60.0).contains(&gain)).then_some(gain)
    }

    /// Reads Sound Check's ten hex words: the first two are channel levels in thousandths and words
    /// seven and eight are peaks out of 32768.
    pub fn sound_check(value: &str) -> Option<Self> {
        let words: Vec<i64> = value.split_whitespace().filter_map(hex_word).collect();
        if words.len() < 10 {
            return None;
        }
        let level = words[0].max(words[1]);
        if level <= 0 {
            return None;
        }
        let gain = (-10.0 * (level as f64 / 1000.0).log10()) as f32;
        if !gain.is_finite() || !(-60.0..=60.0).contains(&gain) {
            return None;
        }
        let peak_words = words[6].max(words[7]);
        let peak = (peak_words > 0).then_some(peak_words as f32 / 32768.0);
        Some(Self {
            track_gain_db: Some(gain),
            track_peak: peak,
            album_gain_db: None,
            album_peak: None,
        })
    }

    fn peak(value: &str) -> Option<f32> {
        let number = first_number(value)?;
        let peak = number.replace(',', ".").parse::<f32>().ok()?;
        (peak.is_finite() && peak > 0.0 && peak < 100.0).then_some(peak)
    }

    /// Opus output gain is Q7.8 against -23 LUFS, 5 dB below ReplayGain's reference.
    fn r128(value: &str) -> Option<f32> {
        let raw = value.trim().parse::<i32>().ok()?;
        Some(raw as f32 / 256.0 + 5.0)
    }
}

/// The tag values a scan needs from one file. Absent or unreadable fields stay `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub genre: Option<String>,
    /// The raw track-number tag, which may be `3` or `3/12`.
    pub cd_track_number: Option<String>,
    pub year: Option<i32>,
    pub duration_ms: i64,
    pub replay_gain: ReplayGainTags,
}

/// Reads one file without decoding audio. A broken tag leaves the other fields intact; a file that
/// cannot be parsed at all is reported as an error and the scan skips it.
pub fn read_file(path: &Path) -> Result<FileTags, TagError> {
    let options = ParseOptions::new()
        .read_cover_art(false)
        .parsing_mode(ParsingMode::BestAttempt);
    let probe = Probe::open(path)
        .map_err(|e| TagError::Open(path.to_path_buf(), e))?
        .options(options)
        .guess_file_type()
        .map_err(|e| TagError::Probe(path.to_path_buf(), e))?;
    let tagged = probe
        .read()
        .map_err(|e| TagError::Parse(path.to_path_buf(), e))?;

    let mut fields: Vec<(String, String)> = Vec::new();
    for tag in tagged.tags() {
        for item in tag.items() {
            let value = item
                .value()
                .text()
                .or_else(|| item.value().locator())
                .unwrap_or_default();
            let name = field_name(item);
            if name.is_empty() || value.is_empty() {
                continue;
            }
            fields.push((name, value.to_owned()));
        }
    }

    Ok(FileTags {
        title: first(&fields, &["title"]).map(str::to_owned),
        artist: first(&fields, &["artist", "trackartist"]).map(str::to_owned),
        album: first(&fields, &["album", "albumtitle"]).map(str::to_owned),
        album_artist: first(&fields, &["album_artist", "albumartist", "album artist"])
            .map(str::to_owned),
        composer: first(&fields, &["composer"]).map(str::to_owned),
        genre: first(&fields, &["genre"]).map(str::to_owned),
        cd_track_number: track_number(&fields),
        year: first(
            &fields,
            &[
                "date",
                "year",
                "recordingdate",
                "releasedate",
                "originaldate",
            ],
        )
        .and_then(year),
        duration_ms: i64::try_from(tagged.properties().duration().as_millis()).unwrap_or(i64::MAX),
        replay_gain: ReplayGainTags::parse(&fields).unwrap_or_default(),
    })
}

/// Lofty splits a raw `3/12` into number and total; MediaStore's CD_TRACK_NUMBER keeps both.
fn track_number(fields: &[(String, String)]) -> Option<String> {
    let number = first(fields, &["tracknumber", "track"])?;
    match first(fields, &["tracktotal"]) {
        Some(total) => Some(format!("{number}/{total}")),
        None => Some(number.to_owned()),
    }
}

/// The first value with any of the given names, in tag order.
fn first<'a>(fields: &'a [(String, String)], names: &[&str]) -> Option<&'a str> {
    fields
        .iter()
        .find_map(|(name, value)| names.contains(&name.as_str()).then_some(value.as_str()))
}

/// Maps a lofty item to the lower-case field names ReplayGain.kt and the scan use. Unknown items
/// keep their description, which is how ID3 TXXX, MP4 freeform atoms and Vorbis custom comments
/// carry their names.
fn field_name(item: &TagItem) -> String {
    let name = match item.key() {
        ItemKey::TrackTitle => "title",
        ItemKey::TrackArtist => "artist",
        ItemKey::AlbumTitle => "album",
        ItemKey::AlbumArtist => "album_artist",
        ItemKey::Composer => "composer",
        ItemKey::Genre => "genre",
        ItemKey::TrackNumber => "tracknumber",
        ItemKey::TrackTotal => "tracktotal",
        ItemKey::Year
        | ItemKey::RecordingDate
        | ItemKey::ReleaseDate
        | ItemKey::OriginalReleaseDate => "date",
        ItemKey::ReplayGainTrackGain => "replaygain_track_gain",
        ItemKey::ReplayGainTrackPeak => "replaygain_track_peak",
        ItemKey::ReplayGainAlbumGain => "replaygain_album_gain",
        ItemKey::ReplayGainAlbumPeak => "replaygain_album_peak",
        ItemKey::R128TrackGain => "r128_track_gain",
        ItemKey::R128AlbumGain => "r128_album_gain",
        // A comment frame keeps its description, which is where ID3 carries iTunNORM.
        ItemKey::Comment => item.description(),
        _ => return String::new(),
    };
    normalize(name)
}

fn normalize(name: &str) -> String {
    let name = name.trim();
    // Some MP4 taggers store the whole freeform atom name in the key.
    let name = name
        .strip_prefix("----:")
        .and_then(|rest| rest.rsplit(':').next())
        .unwrap_or(name);
    name.trim()
        .to_lowercase()
        .replace(' ', "_")
        .replace('\u{a9}', "")
}

/// The first number in `[-+]?\d+(?:[.,]\d+)?` form, as Kotlin's `NUMBER` regex finds it.
fn first_number(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        if bytes[at] == b'+' || bytes[at] == b'-' {
            at += 1;
        }
        if at >= bytes.len() || !bytes[at].is_ascii_digit() {
            at = start + 1;
            continue;
        }
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        if at + 1 < bytes.len()
            && (bytes[at] == b',' || bytes[at] == b'.')
            && bytes[at + 1].is_ascii_digit()
        {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_digit() {
                at += 1;
            }
        }
        return Some(&value[start..at]);
    }
    None
}

fn hex_word(word: &str) -> Option<i64> {
    let (negative, digits) = match word.as_bytes().first() {
        Some(b'-') => (true, &word[1..]),
        Some(b'+') => (false, &word[1..]),
        _ => (false, word),
    };
    let magnitude = i64::from_str_radix(digits, 16).ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

fn year(value: &str) -> Option<i32> {
    let digits: String = value.chars().filter(char::is_ascii_digit).take(4).collect();
    if digits.len() == 4 {
        digits.parse().ok()
    } else {
        None
    }
}
