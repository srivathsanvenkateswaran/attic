//! Port of data/EmbeddedLyrics.kt and data/LocalLyricsFinder.kt: lyrics inside song tags and
//! `.lrc` files beside songs. No network and no database here; callers save the text and the times
//! it was read at.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use attic_core::records::LocalLyricsCheck;
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::mpeg::MpegFile;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, TagType};

/// What went wrong while reading a song's lyrics files.
#[derive(Debug, thiserror::Error)]
pub enum LyricsFileError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot read the tags of {path}: {source}")]
    Tags {
        path: PathBuf,
        #[source]
        source: lofty::error::FileParseError,
    },
}

/// Result of a lyrics file read.
pub type Result<T> = std::result::Result<T, LyricsFileError>;

/// Lyrics stored in an audio file's tags. `synced` is LRC text, ready for a lyric line parser.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EmbeddedLyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
}

impl EmbeddedLyrics {
    /// No lyrics found.
    pub const NONE: Self = Self {
        synced: None,
        plain: None,
    };

    /// True when neither kind of lyrics was found.
    pub fn is_empty(&self) -> bool {
        self.synced.is_none() && self.plain.is_none()
    }
}

/// Descriptions ffmpeg and other taggers use for a text frame holding lyrics.
const TEXT_KEYS: &[&str] = &["LYRICS", "UNSYNCEDLYRICS", "UNSYNCED LYRICS", "USLT"];

/// A long song's LRC is a few kilobytes. Anything past this isn't lyrics.
pub const MAX_SIDECAR_BYTES: usize = 512 * 1024;

/// Lyrics read from a song's files, with the times used for the next unchanged-file check.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalLyricsFiles {
    pub check: LocalLyricsCheck,
    pub sidecar: Option<String>,
    pub embedded: EmbeddedLyrics,
}

/// Reads both the `.lrc` file beside `path` and the song's own tags.
pub fn read_local(track_key: &str, path: &Path) -> Result<LocalLyricsFiles> {
    let check = local_lyrics_check(track_key, path)?;
    let sidecar = find_sidecar(path)
        .map(|sidecar| read_sidecar(&sidecar))
        .transpose()?
        .flatten();
    let embedded = embedded_lyrics(path)?;
    Ok(LocalLyricsFiles {
        check,
        sidecar,
        embedded,
    })
}

/// Finds lyrics in the tags of `path`: ID3 `SYLT`/`USLT`, MP4 `©lyr`, and Vorbis comments.
pub fn embedded_lyrics(path: &Path) -> Result<EmbeddedLyrics> {
    let is_mp3 = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3"));
    if is_mp3 && let Some(id3) = id3_tag(path)? {
        return Ok(from_id3(&id3));
    }
    from_generic_tags(path)
}

fn id3_tag(path: &Path) -> Result<Option<Id3v2Tag>> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let mut file = File::open(path).map_err(|source| LyricsFileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let mpeg = MpegFile::read_from(&mut file, options).map_err(|source| LyricsFileError::Tags {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(mpeg.id3v2().cloned())
}

fn from_id3(tag: &Id3v2Tag) -> EmbeddedLyrics {
    let mut sylt = None;
    let mut texts = Vec::new();
    for frame in tag {
        match frame {
            Frame::Binary(frame) if matches!(frame.id().as_str(), "SYLT" | "SLT") => {
                if sylt.is_none() {
                    sylt = sylt_to_lrc(&frame.data);
                }
            }
            Frame::UnsynchronizedText(frame) if matches!(frame.id().as_str(), "USLT" | "ULT") => {
                texts.push(frame.content.as_ref().trim_end_matches('\0').to_string());
            }
            Frame::UserText(frame) if is_text_description(&frame.description) => {
                texts.push(frame.content.to_string());
            }
            _ => {}
        }
    }
    choose(sylt, texts)
}

fn from_generic_tags(path: &Path) -> Result<EmbeddedLyrics> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tagged = Probe::open(path)
        .and_then(|probe| probe.options(options).read())
        .map_err(|source| LyricsFileError::Tags {
            path: path.to_path_buf(),
            source,
        })?;
    let mut texts = Vec::new();
    for tag in tagged.tags() {
        if tag.tag_type() == TagType::Id3v2 {
            continue;
        }
        for item in tag.items() {
            if matches!(item.key(), ItemKey::Lyrics | ItemKey::UnsyncLyrics)
                && let Some(text) = item.value().text()
            {
                texts.push(text.to_string());
            }
        }
    }
    Ok(choose(None, texts))
}

fn is_text_description(description: &str) -> bool {
    TEXT_KEYS.contains(&description.to_ascii_uppercase().as_str())
}

fn choose(sylt: Option<String>, texts: Vec<String>) -> EmbeddedLyrics {
    let cleaned: Vec<String> = texts
        .iter()
        .map(|text| clean(text))
        .filter(|text| !text.is_empty())
        .collect();
    let synced = sylt
        .filter(|lrc| is_synced(lrc))
        .or_else(|| cleaned.iter().find(|text| is_synced(text)).cloned());
    let plain = cleaned.iter().find(|text| !is_synced(text)).cloned();
    EmbeddedLyrics { synced, plain }
}

/// Old Mac taggers end lines with a bare carriage return.
fn clean(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    normalized
        .trim_matches(|c| matches!(c, '\0' | ' ' | '\n' | '\t'))
        .to_string()
}

/// True when a line starts with an LRC timestamp, the test Kotlin's `LrcParser.isSynced` uses.
pub fn is_synced(text: &str) -> bool {
    text.lines().any(|line| leading_stamps(line.as_bytes()) > 0)
}

fn leading_stamps(bytes: &[u8]) -> usize {
    let mut at = 0;
    let mut found = 0;
    loop {
        while at < bytes.len() && bytes[at] == b' ' {
            at += 1;
        }
        match stamp_end(bytes, at) {
            Some(end) => {
                found += 1;
                at = end;
            }
            None => return found,
        }
    }
}

/// End offset of `[mm:ss]`, `[mm:ss.fff]` or `[mm:ss:fff]` at `at`, if it is there.
fn stamp_end(bytes: &[u8], at: usize) -> Option<usize> {
    if bytes.get(at) != Some(&b'[') {
        return None;
    }
    let mut i = at + 1;
    let start_minute = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() && i - start_minute < 3 {
        i += 1;
    }
    if i == start_minute || bytes.get(i) != Some(&b':') {
        return None;
    }
    i += 1;
    let start_second = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() && i - start_second < 2 {
        i += 1;
    }
    if i - start_second != 2 {
        return None;
    }
    if matches!(bytes.get(i), Some(b'.' | b':')) {
        i += 1;
        let start_frac = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() && i - start_frac < 3 {
            i += 1;
        }
        if i == start_frac {
            return None;
        }
    }
    (bytes.get(i) == Some(&b']')).then_some(i + 1)
}

const UTF_8: u8 = 3;
const UTF_16: u8 = 1;
const UTF_16_BE: u8 = 2;
const TIMESTAMPS_MS: u8 = 2;

/// Decodes an ID3 `USLT` body: encoding, language, description, then the lyrics.
pub fn uslt_text(data: &[u8]) -> Option<String> {
    if data.len() < 4 {
        return None;
    }
    let encoding = data[0];
    let description_end = terminator(data, 4, encoding);
    let start = description_end + terminator_size(encoding);
    if start > data.len() {
        return None;
    }
    let text = decode_text(&data[start..], encoding);
    let text = text.trim_end_matches('\0').to_string();
    (!text.trim().is_empty()).then_some(text)
}

/// Converts an ID3 `SYLT` body into LRC text, the way `Id3LyricsFrames.sylt` does.
///
/// Timestamps are MPEG frames in some files; those can't be turned into time and return `None`.
/// Word-by-word entries without line breaks share the line started by the last entry that had one.
pub fn sylt_to_lrc(data: &[u8]) -> Option<String> {
    if data.len() < 6 || data[4] != TIMESTAMPS_MS {
        return None;
    }
    let encoding = data[0];
    let mut at = terminator(data, 6, encoding) + terminator_size(encoding);
    let mut entries = Vec::new();
    let mut big_endian = true;
    while at < data.len() {
        let end = terminator(data, at, encoding);
        if end + terminator_size(encoding) + 4 > data.len() {
            break;
        }
        let mut from = at;
        if encoding == UTF_16 && end - at >= 2 {
            match (data[at], data[at + 1]) {
                (0xFF, 0xFE) => {
                    big_endian = false;
                    from += 2;
                }
                (0xFE, 0xFF) => {
                    big_endian = true;
                    from += 2;
                }
                _ => {}
            }
        }
        let text = if encoding == UTF_16 {
            decode_utf16(&data[from..end], Some(big_endian))
        } else {
            decode_text(&data[from..end], encoding)
        };
        let time_at = end + terminator_size(encoding);
        let time = u32::from_be_bytes(data[time_at..time_at + 4].try_into().ok()?);
        entries.push((text, u64::from(time)));
        at = time_at + 4;
    }
    if entries.is_empty() {
        return None;
    }
    let breaks_mark_lines = entries
        .iter()
        .any(|(text, _)| text.contains('\n') || text.contains('\r'));
    let mut lines: Vec<(u64, String)> = Vec::new();
    for (text, time) in entries {
        let starts_line = !breaks_mark_lines
            || lines.is_empty()
            || text.starts_with('\n')
            || text.starts_with('\r');
        let words = if breaks_mark_lines {
            text.replace(['\r', '\n'], "")
        } else {
            text.replace('\r', "").replace('\n', " ")
        };
        if starts_line {
            lines.push((time, words.trim_start().to_string()));
        } else if let Some(last) = lines.last_mut() {
            last.1.push_str(&words);
        }
    }
    Some(
        lines
            .iter()
            .map(|(time, words)| format!("{}{}", stamp(*time), words.trim()))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn stamp(ms: u64) -> String {
    format!(
        "[{:02}:{:02}.{:03}]",
        ms / 60_000,
        ms / 1000 % 60,
        ms % 1000
    )
}

fn terminator_size(encoding: u8) -> usize {
    if matches!(encoding, UTF_16 | UTF_16_BE) {
        2
    } else {
        1
    }
}

/// Offset of the string terminator at or after `from`, or the end of `data`.
fn terminator(data: &[u8], from: usize, encoding: u8) -> usize {
    if terminator_size(encoding) == 1 {
        return data[from.min(data.len())..]
            .iter()
            .position(|&byte| byte == 0)
            .map_or(data.len(), |offset| from + offset);
    }
    let mut at = from;
    while at + 1 < data.len() {
        if data[at] == 0 && data[at + 1] == 0 {
            return at;
        }
        at += 2;
    }
    data.len()
}

fn decode_text(bytes: &[u8], encoding: u8) -> String {
    match encoding {
        UTF_16 => decode_utf16(bytes, None),
        UTF_16_BE => decode_utf16(bytes, Some(true)),
        UTF_8 => String::from_utf8_lossy(bytes).into_owned(),
        _ => bytes.iter().map(|&byte| byte as char).collect(),
    }
}

/// `Some` fixes the byte order; `None` reads a BOM and falls back to big endian.
fn decode_utf16(bytes: &[u8], byte_order: Option<bool>) -> String {
    let big_endian = byte_order.unwrap_or(!matches!(bytes, [0xFF, 0xFE, ..]));
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if big_endian {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                u16::from_le_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
        .trim_start_matches('\u{feff}')
        .to_string()
}

/// The `.lrc` file with the same name as `audio` in the same folder, if there is one.
pub fn find_sidecar(audio: &Path) -> Option<PathBuf> {
    let stem = audio.file_stem()?.to_str()?.to_ascii_lowercase();
    let folder = audio.parent()?;
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                return false;
            };
            let Some((file_stem, extension)) = name.rsplit_once('.') else {
                return false;
            };
            extension.eq_ignore_ascii_case("lrc") && file_stem.to_ascii_lowercase() == stem
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Reads at most [`MAX_SIDECAR_BYTES`] from an `.lrc` file, as UTF-8 or Windows-1252.
pub fn read_sidecar(path: &Path) -> Result<Option<String>> {
    let mut file = File::open(path).map_err(|source| LyricsFileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let mut bytes = vec![0; MAX_SIDECAR_BYTES];
    let read = file
        .read(&mut bytes)
        .map_err(|source| LyricsFileError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    bytes.truncate(read);
    Ok(Some(decode_lrc(&bytes)))
}

fn decode_lrc(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
                other => other as char,
            })
            .collect(),
    }
}

const WINDOWS_1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{8d}', '\u{017d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{9d}', '\u{017e}', '\u{0178}',
];

/// When the song's files were last read: the audio's time and its `.lrc` file's time.
pub fn local_lyrics_check(track_key: &str, path: &Path) -> Result<LocalLyricsCheck> {
    let metadata = fs::metadata(path).map_err(|source| LyricsFileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let sidecar_modified_sec = find_sidecar(path)
        .and_then(|sidecar| fs::metadata(sidecar).ok())
        .map(|metadata| modified_time(&metadata));
    Ok(LocalLyricsCheck {
        track_key: track_key.to_string(),
        audio_modified_sec: modified_time(&metadata),
        sidecar_modified_sec,
    })
}

/// True when neither the song nor its `.lrc` file has changed since the last read.
pub fn is_unchanged(saved: &LocalLyricsCheck, current: &LocalLyricsCheck) -> bool {
    saved.audio_modified_sec == current.audio_modified_sec
        && saved.sidecar_modified_sec == current.sidecar_modified_sec
}

/// True when a saved check is missing or the files have changed since it was made.
pub fn needs_read(saved: Option<&LocalLyricsCheck>, current: &LocalLyricsCheck) -> bool {
    saved.is_none_or(|saved| !is_unchanged(saved, current))
}

fn modified_time(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs() as i64)
}
