//! Port of data/LrcParser.kt and data/LyricsPriority.kt: LRC text rules and the order local
//! lyrics are preferred in. No file reads or network calls; the caller supplies the text.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::records::Lyrics;

/// One timed lyric line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub time_ms: i64,
    pub text: String,
}

/// Lyrics stored in an audio file's tags. `synced` is LRC text, ready for [`LrcParser::parse`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedLyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
}

impl EmbeddedLyrics {
    /// An audio file with no lyrics in its tags.
    pub const NONE: Self = Self {
        synced: None,
        plain: None,
    };

    /// An audio file with no lyrics in its tags.
    pub fn none() -> Self {
        Self::NONE
    }

    /// True when neither kind of lyrics was found.
    pub fn is_empty(&self) -> bool {
        self.synced.is_none() && self.plain.is_none()
    }
}

/// One candidate from the lyrics service.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsCandidate {
    pub track_name: String,
    pub artist_name: String,
    pub duration_sec: f64,
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub instrumental: bool,
}

/// Where a song's saved lyrics came from. Stored in [`Lyrics::source`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsSource {
    Lrclib,
    /// A `.lrc` file with the song's name, in the song's folder.
    Sidecar,
    /// The audio file's own tags.
    Embedded,
}

impl LyricsSource {
    /// The id saved in the lyrics row.
    pub fn id(self) -> &'static str {
        match self {
            Self::Lrclib => "lrclib",
            Self::Sidecar => "sidecar",
            Self::Embedded => "embedded",
        }
    }

    /// The source for a saved id; an unknown id means a download.
    pub fn of(id: &str) -> Self {
        match id {
            "sidecar" => Self::Sidecar,
            "embedded" => Self::Embedded,
            _ => Self::Lrclib,
        }
    }
}

/// Lyrics found on the phone, before they are saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLyrics {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub source: LyricsSource,
}

/// What to do with a song's saved lyrics row after looking at its files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsUpdate {
    Keep,
    Save(LocalLyrics),
    /// The file that gave the saved lyrics no longer has them.
    Remove,
}

static STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[([0-9]{1,3}):([0-9]{2})(?:[.:]([0-9]{1,3}))?\]").expect("valid stamp regex")
});

/// `[offset:+250]`: milliseconds to move every line earlier, or later when negative.
static OFFSET_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*\[offset:\s*([+-]?[0-9]+)\s*\]").expect("valid offset regex")
});

/// Word timings from enhanced LRC, `<00:12.34>`, which the app doesn't show.
static WORD_STAMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<[0-9]{1,3}:[0-9]{2}(?:[.:][0-9]{1,3})?>").expect("valid word stamp regex")
});

/// An ID tag on its own line: `[ar:Someone]`, `[length: 03:20]`, `[#comment]`.
static ID_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*\[(?:[a-zA-Z]+:[^\]]*|#[^\]]*)\]\s*$").expect("valid ID tag regex")
});

/// Kotlin's `lineSequence`: splits on `\r\n`, `\n` and `\r`, and does not yield a trailing empty line.
fn line_sequence(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        match rest.find(['\n', '\r']) {
            Some(at) => {
                let line = &rest[..at];
                let after = &rest[at + 1..];
                rest = if rest.as_bytes()[at] == b'\r' && after.starts_with('\n') {
                    &after[1..]
                } else {
                    after
                };
                Some(line)
            }
            None => {
                let line = rest;
                rest = "";
                Some(line)
            }
        }
    })
}

/// Reads "[00:27.68] words" lines, including several stamps on one line. Blank lines are
/// instrumental gaps. ID tags such as `[ar:…]` and `[length:…]` are skipped, and `[offset:…]`
/// shifts every line.
pub struct LrcParser;

impl LrcParser {
    pub fn parse(lrc: &str) -> Vec<LyricLine> {
        let offset_ms = line_sequence(lrc)
            .find_map(|line| OFFSET_TAG.captures(line))
            .and_then(|captures| captures.get(1))
            .and_then(|value| value.as_str().parse::<i64>().ok())
            .unwrap_or(0);

        let mut lines: Vec<LyricLine> = line_sequence(lrc)
            .flat_map(|raw| {
                let stamps = Self::leading_stamps(raw);
                let start = stamps.last().and_then(|c| c.get(0)).map_or(0, |m| m.end());
                let text = WORD_STAMP.replace_all(&raw[start..], "").trim().to_string();
                stamps.into_iter().map(move |stamp| {
                    let minutes = group(&stamp, 1);
                    let seconds = group(&stamp, 2);
                    let fraction = stamp.get(3).map_or(0, |value| {
                        let mut padded = value.as_str().to_string();
                        while padded.len() < 3 {
                            padded.push('0');
                        }
                        padded[..3].parse::<i64>().unwrap_or(0)
                    });
                    let at = minutes * 60_000 + seconds * 1000 + fraction - offset_ms;
                    LyricLine {
                        time_ms: at.max(0),
                        text: text.clone(),
                    }
                })
            })
            .collect();
        lines.sort_by_key(|line| line.time_ms);
        lines
    }

    /// Untimed LRC text without its ID tags, or `None` when nothing else is left.
    pub fn plain_text(text: &str) -> Option<String> {
        let kept: Vec<&str> = line_sequence(text)
            .filter(|line| !ID_TAG.is_match(line))
            .collect();
        let trimmed = kept.join("\n");
        let trimmed = trimmed.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    }

    /// True when `text` has at least one timed line, so it should be shown as synced lyrics.
    pub fn is_synced(text: &str) -> bool {
        line_sequence(text).any(|line| !Self::leading_stamps(line).is_empty())
    }

    /// The stamps at the start of a line, before its words. A stamp after the words doesn't time the line.
    fn leading_stamps(line: &str) -> Vec<Captures<'_>> {
        let mut found = Vec::new();
        let mut at = 0;
        loop {
            while at < line.len() && line.as_bytes()[at] == b' ' {
                at += 1;
            }
            let Some(captures) = STAMP.captures_at(line, at) else {
                break;
            };
            let Some(whole) = captures.get(0) else { break };
            if whole.start() != at {
                break;
            }
            at = whole.end();
            found.push(captures);
        }
        found
    }

    /// The line being sung at `position_ms`, or -1 before the first line.
    pub fn line_at(lines: &[LyricLine], position_ms: i64) -> i32 {
        let mut low = 0isize;
        let mut high = lines.len() as isize - 1;
        let mut found = -1isize;
        while low <= high {
            let mid = (low + high) / 2;
            if lines[mid as usize].time_ms <= position_ms {
                found = mid;
                low = mid + 1;
            } else {
                high = mid - 1;
            }
        }
        found as i32
    }
}

fn group(captures: &Captures, index: usize) -> i64 {
    captures
        .get(index)
        .and_then(|value| value.as_str().parse::<i64>().ok())
        .unwrap_or(0)
}

fn is_null_or_blank(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|text| text.trim().is_empty())
}

/// Picks the best match from a lyrics service's results.
pub struct LyricsMatcher;

impl LyricsMatcher {
    /// Search results can be other songs with similar words, so length has to agree. YouTube rips
    /// run a little long, which is why the gap isn't tighter. Synced lyrics beat plain, then
    /// closest length.
    pub fn best(candidates: &[LyricsCandidate], duration_ms: i64) -> Option<&LyricsCandidate> {
        const MAX_DURATION_GAP_SEC: f64 = 12.0;
        let seconds = duration_ms as f64 / 1000.0;
        let mut kept: Vec<&LyricsCandidate> = candidates
            .iter()
            .filter(|candidate| {
                !is_null_or_blank(&candidate.synced)
                    || !is_null_or_blank(&candidate.plain)
                    || candidate.instrumental
            })
            .filter(|candidate| (candidate.duration_sec - seconds).abs() <= MAX_DURATION_GAP_SEC)
            .collect();
        kept.sort_by(|a, b| {
            is_null_or_blank(&a.synced)
                .cmp(&is_null_or_blank(&b.synced))
                .then_with(|| {
                    (a.duration_sec - seconds)
                        .abs()
                        .total_cmp(&(b.duration_sec - seconds).abs())
                })
        });
        kept.first().copied()
    }
}

/// The order lyrics are taken in:
/// 1. a synced `.lrc` next to the song,
/// 2. synced lyrics in the file's tags (`SYLT`, or LRC text in `USLT` / `©lyr`),
/// 3. plain lyrics in the file's tags (`USLT` / `©lyr`),
/// 4. a `.lrc` next to the song with no timestamps,
/// 5. lyrics already downloaded from LRCLIB,
/// 6. a new LRCLIB download, which only happens when the user asks.
pub struct LyricsPriority;

impl LyricsPriority {
    /// The best lyrics found in a sidecar `.lrc` and the audio file's tags, if there are any.
    pub fn local(sidecar: Option<&str>, embedded: &EmbeddedLyrics) -> Option<LocalLyrics> {
        let sidecar_text = sidecar.and_then(|raw| {
            let stripped = raw.strip_prefix('\u{feff}').unwrap_or(raw);
            let normalized = stripped.replace("\r\n", "\n").replace('\r', "\n");
            let trimmed = normalized.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
        if let Some(text) = sidecar_text.as_deref()
            && !LrcParser::parse(text).is_empty()
        {
            return Some(LocalLyrics {
                synced: Some(text.to_string()),
                plain: None,
                source: LyricsSource::Sidecar,
            });
        }
        if let Some(synced) = embedded.synced.as_deref() {
            return Some(LocalLyrics {
                synced: Some(synced.to_string()),
                plain: embedded.plain.clone(),
                source: LyricsSource::Embedded,
            });
        }
        if let Some(plain) = embedded.plain.as_deref() {
            return Some(LocalLyrics {
                synced: None,
                plain: Some(plain.to_string()),
                source: LyricsSource::Embedded,
            });
        }
        if let Some(text) = sidecar_text.as_deref()
            && !LrcParser::is_synced(text)
        {
            return LrcParser::plain_text(text).map(|plain| LocalLyrics {
                synced: None,
                plain: Some(plain),
                source: LyricsSource::Sidecar,
            });
        }
        None
    }

    /// Local lyrics replace anything saved; saved LRCLIB lyrics stay when there are none.
    pub fn update(local: Option<&LocalLyrics>, saved: Option<&Lyrics>) -> LyricsUpdate {
        if let Some(local) = local {
            let unchanged = saved.is_some_and(|saved| {
                saved.found
                    && LyricsSource::of(&saved.source) == local.source
                    && saved.synced.as_deref() == local.synced.as_deref()
                    && saved.plain.as_deref() == local.plain.as_deref()
            });
            return if unchanged {
                LyricsUpdate::Keep
            } else {
                LyricsUpdate::Save(local.clone())
            };
        }
        if saved.is_some_and(|saved| LyricsSource::of(&saved.source) != LyricsSource::Lrclib) {
            LyricsUpdate::Remove
        } else {
            LyricsUpdate::Keep
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stamps_including_centiseconds_and_repeated_lines() {
        let lines = LrcParser::parse(
            "[00:27.68] Come up\n[01:02][01:30.5]Chorus\nno stamp here\n[ar:Coldplay]",
        );
        assert_eq!(
            vec![27_680, 62_000, 90_500],
            lines.iter().map(|line| line.time_ms).collect::<Vec<_>>()
        );
        assert_eq!(
            vec!["Come up", "Chorus", "Chorus"],
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn finds_the_line_being_sung() {
        let lines = [
            LyricLine {
                time_ms: 1000,
                text: "a".into(),
            },
            LyricLine {
                time_ms: 2000,
                text: "b".into(),
            },
            LyricLine {
                time_ms: 3000,
                text: "c".into(),
            },
        ];
        assert_eq!(-1, LrcParser::line_at(&lines, 500));
        assert_eq!(0, LrcParser::line_at(&lines, 1000));
        assert_eq!(1, LrcParser::line_at(&lines, 2999));
        assert_eq!(2, LrcParser::line_at(&lines, 99_000));
        assert_eq!(-1, LrcParser::line_at(&[], 100));
    }

    fn candidate(duration: f64, synced: Option<&str>, plain: Option<&str>) -> LyricsCandidate {
        LyricsCandidate {
            track_name: "t".into(),
            artist_name: "a".into(),
            duration_sec: duration,
            synced: synced.map(str::to_string),
            plain: plain.map(str::to_string),
            instrumental: false,
        }
    }

    #[test]
    fn matcher_rejects_other_songs_by_length_and_prefers_synced() {
        let plain_close = candidate(200.0, None, Some("p"));
        let synced_far = candidate(208.0, Some("s"), None);
        let wrong_song = candidate(400.0, Some("s"), None);
        let all = [plain_close.clone(), synced_far.clone(), wrong_song.clone()];
        assert_eq!(Some(&synced_far), LyricsMatcher::best(&all, 200_000));
        assert_eq!(None, LyricsMatcher::best(&[wrong_song], 200_000));
        assert_eq!(
            None,
            LyricsMatcher::best(&[candidate(200.0, None, None)], 200_000)
        );
    }

    #[test]
    fn offset_tag_moves_every_line_earlier_or_later_when_negative() {
        assert_eq!(
            vec![500, 1500],
            LrcParser::parse("[offset:+500]\n[00:01.00]a\n[00:02.00]b")
                .iter()
                .map(|line| line.time_ms)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            vec![1250],
            LrcParser::parse("[offset:-250]\n[00:01.00]a")
                .iter()
                .map(|line| line.time_ms)
                .collect::<Vec<_>>()
        );
        // A line can't start before the song does.
        assert_eq!(
            vec![0],
            LrcParser::parse("[offset:5000]\n[00:01.00]a")
                .iter()
                .map(|line| line.time_ms)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn several_stamps_on_one_line_make_one_line_each_in_time_order() {
        let lines = LrcParser::parse("[00:30.00][00:10.00]Chorus\n[00:20.00]Verse");
        assert_eq!(
            vec![10_000, 20_000, 30_000],
            lines.iter().map(|line| line.time_ms).collect::<Vec<_>>()
        );
        assert_eq!(
            vec!["Chorus", "Verse", "Chorus"],
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn id_tags_and_word_timings_are_left_out_of_the_text() {
        let lrc = "[ti:Song]\n[ar:Someone]\n[al:Album]\n[by:me]\n[length: 03:20]\n[re:tool]\n[00:01.50]<00:01.50>Hello <00:02.00>there";
        assert_eq!(
            vec![LyricLine {
                time_ms: 1500,
                text: "Hello there".into()
            }],
            LrcParser::parse(lrc)
        );
    }

    #[test]
    fn text_counts_as_synced_only_with_a_leading_stamp() {
        assert!(LrcParser::is_synced("[ar:x]\n[00:01.00]words"));
        assert!(!LrcParser::is_synced("[Chorus]\nwords"));
        assert!(!LrcParser::is_synced("[ar:Someone]\n[ti:Song]"));
        assert!(!LrcParser::is_synced("words at [00:01.00]"));
    }

    #[test]
    fn plain_text_drops_id_tags_and_blank_edges() {
        assert_eq!(
            Some("one\ntwo".into()),
            LrcParser::plain_text("[ar:x]\n\none\n[#note]\ntwo\n")
        );
        assert_eq!(None, LrcParser::plain_text("[ar:Someone]\n[ti:Song]"));
    }

    #[test]
    fn bare_carriage_returns_are_line_breaks() {
        let lines = LrcParser::parse("[00:01.00]a\r[00:02.00]b\r\n[00:03.00]c");
        assert_eq!(
            vec![1000, 2000, 3000],
            lines.iter().map(|line| line.time_ms).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_synced_lrc_file_beats_everything_in_the_tags() {
        let synced_sidecar = "[00:01.00]From the lrc file";
        let synced_tag = EmbeddedLyrics {
            synced: Some("[00:05.00]From the tag".into()),
            plain: Some("Plain from the tag".into()),
        };
        assert_eq!(
            Some(LocalLyrics {
                synced: Some(synced_sidecar.into()),
                plain: None,
                source: LyricsSource::Sidecar
            }),
            LyricsPriority::local(Some(synced_sidecar), &synced_tag)
        );
    }

    #[test]
    fn synced_tags_beat_plain_tags_which_beat_an_untimed_lrc_file() {
        let synced_tag = EmbeddedLyrics {
            synced: Some("[00:05.00]From the tag".into()),
            plain: Some("Plain from the tag".into()),
        };
        let plain_tag = EmbeddedLyrics {
            synced: None,
            plain: Some("Plain from the tag".into()),
        };
        assert_eq!(
            Some(LocalLyrics {
                synced: synced_tag.synced.clone(),
                plain: synced_tag.plain.clone(),
                source: LyricsSource::Embedded
            }),
            LyricsPriority::local(None, &synced_tag)
        );
        assert_eq!(
            Some(LocalLyrics {
                synced: synced_tag.synced.clone(),
                plain: synced_tag.plain.clone(),
                source: LyricsSource::Embedded
            }),
            LyricsPriority::local(Some("just words"), &synced_tag)
        );
        assert_eq!(
            Some(LocalLyrics {
                synced: None,
                plain: plain_tag.plain.clone(),
                source: LyricsSource::Embedded
            }),
            LyricsPriority::local(Some("just words"), &plain_tag)
        );
        assert_eq!(
            Some(LocalLyrics {
                synced: None,
                plain: Some("just words".into()),
                source: LyricsSource::Sidecar
            }),
            LyricsPriority::local(Some("\u{feff}just words\r\n"), &EmbeddedLyrics::none())
        );
        assert_eq!(
            None,
            LyricsPriority::local(Some(" \n"), &EmbeddedLyrics::none())
        );
        assert_eq!(
            None,
            LyricsPriority::local(Some("[ar:Someone]"), &EmbeddedLyrics::none())
        );
    }

    fn saved(
        source: LyricsSource,
        synced: Option<&str>,
        plain: Option<&str>,
        found: bool,
    ) -> Lyrics {
        Lyrics {
            track_key: "k".into(),
            synced: synced.map(str::to_string),
            plain: plain.map(str::to_string),
            instrumental: false,
            found,
            fetched_at: 0,
            source: source.id().to_string(),
        }
    }

    #[test]
    fn local_lyrics_replace_downloaded_ones_and_downloaded_ones_stay_when_there_are_none() {
        let local = LocalLyrics {
            synced: Some("[00:01.00]line".into()),
            plain: None,
            source: LyricsSource::Sidecar,
        };
        assert_eq!(
            LyricsUpdate::Save(local.clone()),
            LyricsPriority::update(
                Some(&local),
                Some(&saved(LyricsSource::Lrclib, None, Some("p"), true))
            )
        );
        assert_eq!(
            LyricsUpdate::Save(local.clone()),
            LyricsPriority::update(
                Some(&local),
                Some(&saved(LyricsSource::Lrclib, None, Some("p"), false))
            )
        );
        assert_eq!(
            LyricsUpdate::Save(local.clone()),
            LyricsPriority::update(Some(&local), None)
        );
        assert_eq!(
            LyricsUpdate::Keep,
            LyricsPriority::update(
                None,
                Some(&saved(LyricsSource::Lrclib, None, Some("p"), true))
            )
        );
        assert_eq!(LyricsUpdate::Keep, LyricsPriority::update(None, None));
    }

    #[test]
    fn file_lyrics_are_removed_when_the_file_loses_them_and_kept_when_unchanged() {
        assert_eq!(
            LyricsUpdate::Remove,
            LyricsPriority::update(
                None,
                Some(&saved(LyricsSource::Sidecar, None, Some("p"), true))
            )
        );
        assert_eq!(
            LyricsUpdate::Remove,
            LyricsPriority::update(
                None,
                Some(&saved(LyricsSource::Embedded, None, Some("p"), true))
            )
        );
        let same = LocalLyrics {
            synced: None,
            plain: Some("p".into()),
            source: LyricsSource::Embedded,
        };
        assert_eq!(
            LyricsUpdate::Keep,
            LyricsPriority::update(
                Some(&same),
                Some(&saved(LyricsSource::Embedded, None, Some("p"), true))
            )
        );
        let moved = LocalLyrics {
            synced: Some("[00:01.00]line".into()),
            plain: None,
            source: LyricsSource::Sidecar,
        };
        assert_eq!(
            LyricsUpdate::Save(moved.clone()),
            LyricsPriority::update(
                Some(&moved),
                Some(&saved(LyricsSource::Embedded, None, Some("p"), true))
            )
        );
    }

    #[test]
    fn unknown_source_ids_are_downloads() {
        assert_eq!(LyricsSource::Lrclib, LyricsSource::of("lrclib"));
        assert_eq!(LyricsSource::Sidecar, LyricsSource::of("sidecar"));
        assert_eq!(LyricsSource::Embedded, LyricsSource::of("embedded"));
        assert_eq!(LyricsSource::Lrclib, LyricsSource::of("something else"));
        assert_eq!("sidecar", LyricsSource::Sidecar.id());
    }
}
