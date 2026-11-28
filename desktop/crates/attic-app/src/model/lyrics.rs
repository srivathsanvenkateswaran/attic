//! Port of ui/model/LyricsModel.kt.
//!
//! The service already reads files and runs lookups off the UI thread. This model turns its snapshot
//! into the states the lyrics body draws: timed lines, plain paragraphs, the download action and the
//! library-wide progress row in Settings.

use attic_core::{lrc::LyricLine, models::Library, strings};

use crate::{
    model::now_playing::{format_duration, track_view},
    services::{
        library::CoverKey,
        lyrics::{BulkStatus, LyricsSnapshot},
        player::PlayerState,
    },
};

/// The sentence under Settings › Lyrics that names where words come from.
pub const SOURCE_LABEL: &str = strings::SETTINGS_LYRICS_PRIVACY;

/// Where a timed line sits relative to the line being sung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricLineState {
    Sung,
    Current,
    Upcoming,
}

/// One timed line, with the text the screen draws and the seek point for a click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLineView {
    pub time_ms: i64,
    pub text: String,
    /// A blank line shows the music note instead of empty space.
    pub display: String,
    pub state: LyricLineState,
}

/// What the body draws for the playing song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsBody {
    /// The song's own files are being read.
    Loading,
    Synced {
        lines: Vec<LyricLineView>,
        /// The last line at or before the position, or -1 before the first.
        active: i32,
    },
    Plain {
        paragraphs: Vec<String>,
    },
    Instrumental,
    /// The sentence names why there is nothing to show.
    None {
        note: &'static str,
    },
    Error(String),
}

/// The download button beside an empty state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadAction {
    pub label: &'static str,
    pub can_download: bool,
    /// An outlined retry after a lookup that found nothing.
    pub retry: bool,
    pub downloading: bool,
}

/// The song the full-window card draws beside the lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsTrack {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub cover: CoverKey,
    pub seed: CoverKey,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub elapsed: String,
    pub total: String,
    pub playing: bool,
}

/// Everything the lyrics screen and Now Playing's lyrics card draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsModel {
    /// The current song, for the start pane's card. The side pane has no card.
    pub track: Option<LyricsTrack>,
    pub track_key: Option<String>,
    pub body: LyricsBody,
    pub active_line: i32,
    /// A lookup has run for this song, whatever it found.
    pub checked: bool,
    pub downloading: bool,
    pub has_lyrics: bool,
    pub download: DownloadAction,
    pub source_label: &'static str,
}

/// The Settings row's progress and failure text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkStatusModel {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub found: usize,
    pub failed: usize,
    pub gave_up: bool,
    pub progress: String,
    pub gave_up_note: Option<&'static str>,
    pub failure_note: Option<String>,
}

/// Split untimed text into the paragraphs Android draws.
pub fn plain_paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join("\n").trim().to_owned());
                current.clear();
            }
        } else {
            current.push(line.trim().to_owned());
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join("\n").trim().to_owned());
    }
    paragraphs.retain(|paragraph| !paragraph.is_empty());
    paragraphs
}

fn timed_lines(lines: &[LyricLine], active: i32) -> Vec<LyricLineView> {
    let active = usize::try_from(active).ok();
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let state = match active {
                Some(at) if index < at => LyricLineState::Sung,
                Some(at) if index == at => LyricLineState::Current,
                _ => LyricLineState::Upcoming,
            };
            LyricLineView {
                time_ms: line.time_ms,
                display: if line.text.trim().is_empty() {
                    strings::LYRIC_BLANK_LINE.to_owned()
                } else {
                    line.text.clone()
                },
                text: line.text.clone(),
                state,
            }
        })
        .collect()
}

/// Build the lyrics body for the song the player has selected.
///
/// A snapshot that still names another song is ignored, so a late read cannot replace the new
/// song's words. The position comes from the player and is not locked to a frame.
pub fn build(player: &PlayerState, library: &Library, snapshot: &LyricsSnapshot) -> LyricsModel {
    let current_key = player.current_key.as_deref();
    let belongs_to_current = snapshot
        .track_key
        .as_deref()
        .is_some_and(|key| Some(key) == current_key);
    let has_track = current_key.is_some();
    let checked = belongs_to_current && snapshot.checked;
    let downloading = belongs_to_current && snapshot.downloading;
    let retry = checked;
    let not_found = if checked {
        strings::LYRICS_NOT_FOUND
    } else {
        strings::DESKTOP_LYRICS_NOT_DOWNLOADED
    };

    let (body, active_line, has_lyrics) = if !belongs_to_current || !has_track {
        (LyricsBody::None { note: not_found }, -1, false)
    } else {
        match &snapshot.state {
            crate::services::lyrics::LyricsState::Loading => (LyricsBody::Loading, -1, false),
            crate::services::lyrics::LyricsState::Synced(lines) if lines.is_empty() => {
                (LyricsBody::None { note: not_found }, -1, false)
            }
            crate::services::lyrics::LyricsState::Synced(lines) => {
                let active = snapshot.active_line(player.position_ms);
                let views = timed_lines(lines, active);
                let has = !views.is_empty();
                (
                    LyricsBody::Synced {
                        lines: views,
                        active,
                    },
                    active,
                    has,
                )
            }
            crate::services::lyrics::LyricsState::Plain(text) if text.trim().is_empty() => {
                (LyricsBody::None { note: not_found }, -1, false)
            }
            crate::services::lyrics::LyricsState::Plain(text) => {
                let paragraphs = plain_paragraphs(text);
                let has = !paragraphs.is_empty();
                (LyricsBody::Plain { paragraphs }, -1, has)
            }
            crate::services::lyrics::LyricsState::Instrumental => {
                (LyricsBody::Instrumental, -1, false)
            }
            crate::services::lyrics::LyricsState::None => {
                (LyricsBody::None { note: not_found }, -1, false)
            }
            crate::services::lyrics::LyricsState::Error(message) => {
                (LyricsBody::Error(message.clone()), -1, false)
            }
        }
    };
    let instrumental = matches!(body, LyricsBody::Instrumental);
    let track = current_key.map(|key| {
        let view = track_view(key, library);
        LyricsTrack {
            key: view.key,
            title: view.title,
            artist: view.artist,
            cover: view.cover,
            seed: view.seed,
            position_ms: player.position_ms,
            duration_ms: player.duration_ms,
            elapsed: format_duration(player.position_ms),
            total: format_duration(player.duration_ms),
            playing: player.playing,
        }
    });

    LyricsModel {
        track,
        track_key: snapshot.track_key.clone(),
        body,
        active_line,
        checked,
        downloading,
        has_lyrics,
        download: DownloadAction {
            label: strings::LYRICS_DOWNLOAD,
            can_download: has_track,
            retry: retry || instrumental,
            downloading,
        },
        source_label: SOURCE_LABEL,
    }
}

/// Build the Settings row from the service's library-wide progress.
pub fn build_bulk(status: &BulkStatus) -> BulkStatusModel {
    let done = status.done as i64;
    let total = status.total as i64;
    let found = status.found as i64;
    let failed = status.failed as i64;
    BulkStatusModel {
        running: status.running,
        done: status.done,
        total: status.total,
        found: status.found,
        failed: status.failed,
        gave_up: status.gave_up,
        progress: strings::fmt(strings::SETTINGS_LYRICS_PROGRESS, &[&done, &total, &found]),
        gave_up_note: status.gave_up.then_some(strings::SETTINGS_LYRICS_GAVE_UP),
        failure_note: (status.failed > 0)
            .then(|| strings::fmt(strings::settings_lyrics_failed(failed), &[&failed])),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::Arc};

    use attic_core::{
        lrc::LyricLine,
        models::{Library, Track},
        strings,
    };

    use super::*;
    use crate::services::lyrics::LyricsState as ServiceState;

    fn library() -> Arc<Library> {
        Arc::new(Library::new(
            vec![Track {
                key: "k1".to_owned(),
                media_id: 1,
                title: "Night Bus".to_owned(),
                artist: "Harbour Lights".to_owned(),
                artist_keys: vec!["harbour".to_owned()],
                album: Some("Paper Lanterns".to_owned()),
                album_key: Some("lanterns".to_owned()),
                folder: Some("Indie".to_owned()),
                track_number: Some(1),
                duration_ms: 232_000,
                year: None,
                date_added_sec: 0,
                genre: None,
                composer: None,
                path: PathBuf::from("Indie/Night Bus.mp3"),
            }],
            vec![],
            vec![],
            vec![],
        ))
    }

    fn player(position_ms: i64) -> PlayerState {
        PlayerState {
            keys: vec!["k1".to_owned()],
            current_index: Some(0),
            current_key: Some("k1".to_owned()),
            position_ms,
            duration_ms: 232_000,
            playing: true,
            ..PlayerState::default()
        }
    }

    fn snapshot(state: ServiceState) -> LyricsSnapshot {
        LyricsSnapshot {
            track_key: Some("k1".to_owned()),
            state,
            checked: true,
            downloading: false,
        }
    }

    fn lines() -> Vec<LyricLine> {
        vec![
            LyricLine {
                time_ms: 1_000,
                text: "I left the porch light on".to_owned(),
            },
            LyricLine {
                time_ms: 5_000,
                text: String::new(),
            },
            LyricLine {
                time_ms: 9_000,
                text: "every bus that turns the corner".to_owned(),
            },
        ]
    }

    #[test]
    fn synced_lines_mark_the_sung_and_current_lines() {
        let model = build(
            &player(6_000),
            &library(),
            &snapshot(ServiceState::Synced(lines())),
        );
        assert_eq!(model.active_line, 1);
        assert!(model.has_lyrics);
        assert!(matches!(&model.body, LyricsBody::Synced { .. }));
        if let LyricsBody::Synced { lines, active } = &model.body {
            assert_eq!(*active, 1);
            assert_eq!(lines[0].state, LyricLineState::Sung);
            assert_eq!(lines[1].state, LyricLineState::Current);
            assert_eq!(lines[2].state, LyricLineState::Upcoming);
            assert_eq!(lines[1].display, strings::LYRIC_BLANK_LINE);
            assert_eq!(lines[1].time_ms, 5_000);
            assert_eq!(lines[2].text, "every bus that turns the corner");
        }
    }

    #[test]
    fn the_card_track_comes_from_the_player_and_library() {
        let model = build(&player(78_000), &library(), &snapshot(ServiceState::None));
        let track = model.track.expect("a current song");
        assert_eq!(track.key, "k1");
        assert_eq!(track.title, "Night Bus");
        assert_eq!(track.artist, "Harbour Lights");
        assert_eq!(track.cover, CoverKey::Track("k1".to_owned()));
        assert_eq!(track.seed, CoverKey::Track("k1".to_owned()));
        assert_eq!(track.position_ms, 78_000);
        assert_eq!(track.duration_ms, 232_000);
        assert_eq!(track.elapsed, "1:18");
        assert_eq!(track.total, "3:52");
        assert!(track.playing);
    }

    #[test]
    fn no_line_is_current_before_the_first_stamp() {
        let model = build(
            &player(0),
            &library(),
            &snapshot(ServiceState::Synced(lines())),
        );
        assert_eq!(model.active_line, -1);
        assert!(matches!(&model.body, LyricsBody::Synced { .. }));
        if let LyricsBody::Synced { lines, .. } = &model.body {
            assert!(
                lines
                    .iter()
                    .all(|line| line.state == LyricLineState::Upcoming)
            );
        }
    }

    #[test]
    fn plain_lyrics_are_split_into_paragraphs() {
        let model = build(
            &player(0),
            &library(),
            &snapshot(ServiceState::Plain(
                "First verse\n  \nSecond verse\nnext line".to_owned(),
            )),
        );
        assert!(model.has_lyrics);
        assert_eq!(
            model.body,
            LyricsBody::Plain {
                paragraphs: vec![
                    "First verse".to_owned(),
                    "Second verse\nnext line".to_owned()
                ],
            }
        );
    }

    #[test]
    fn empty_states_name_the_reason_and_the_download_action() {
        let none = build(&player(0), &library(), &snapshot(ServiceState::None));
        assert_eq!(
            none.body,
            LyricsBody::None {
                note: strings::LYRICS_NOT_FOUND
            }
        );
        assert!(none.download.retry);
        assert!(none.download.can_download);
        assert_eq!(none.source_label, strings::SETTINGS_LYRICS_PRIVACY);

        let instrumental = build(
            &player(0),
            &library(),
            &snapshot(ServiceState::Instrumental),
        );
        assert_eq!(instrumental.body, LyricsBody::Instrumental);
        assert!(instrumental.download.retry);

        let mut unchecked = snapshot(ServiceState::None);
        unchecked.checked = false;
        let never = build(&player(0), &library(), &unchecked);
        assert_eq!(
            never.body,
            LyricsBody::None {
                note: strings::DESKTOP_LYRICS_NOT_DOWNLOADED
            }
        );
        assert!(!never.download.retry);

        let error = build(
            &player(0),
            &library(),
            &snapshot(ServiceState::Error("lrclib failed".to_owned())),
        );
        assert_eq!(error.body, LyricsBody::Error("lrclib failed".to_owned()));
    }

    #[test]
    fn downloading_keeps_the_previous_note_and_stale_snapshots_are_ignored() {
        let mut busy = snapshot(ServiceState::None);
        busy.downloading = true;
        let model = build(&player(0), &library(), &busy);
        assert!(model.download.downloading);
        assert!(model.downloading);
        assert_eq!(
            model.body,
            LyricsBody::None {
                note: strings::LYRICS_NOT_FOUND
            }
        );

        let mut stale = snapshot(ServiceState::Synced(lines()));
        stale.track_key = Some("old".to_owned());
        let model = build(&player(6_000), &library(), &stale);
        assert_eq!(model.active_line, -1);
        assert!(!model.has_lyrics);
        assert!(model.download.can_download);
    }

    #[test]
    fn loading_and_no_song_are_separate_states() {
        let loading = build(&player(0), &library(), &snapshot(ServiceState::Loading));
        assert_eq!(loading.body, LyricsBody::Loading);
        let empty = PlayerState {
            current_key: None,
            ..PlayerState::default()
        };
        let no_song = build(&empty, &library(), &snapshot(ServiceState::Synced(lines())));
        assert_eq!(
            no_song.body,
            LyricsBody::None {
                note: strings::DESKTOP_LYRICS_NOT_DOWNLOADED
            }
        );
        assert!(!no_song.download.can_download);
    }

    #[test]
    fn bulk_status_builds_the_settings_strings() {
        let running = BulkStatus {
            running: true,
            done: 7,
            total: 10,
            found: 5,
            failed: 0,
            gave_up: false,
        };
        let model = build_bulk(&running);
        assert!(model.running);
        assert_eq!(model.progress, "Checked 7 of 10, found 5");
        assert_eq!(model.gave_up_note, None);
        assert_eq!(model.failure_note, None);

        let stopped = BulkStatus {
            running: false,
            done: 10,
            total: 10,
            found: 8,
            failed: 1,
            gave_up: true,
        };
        let model = build_bulk(&stopped);
        assert_eq!(model.gave_up_note, Some(strings::SETTINGS_LYRICS_GAVE_UP));
        assert_eq!(
            model.failure_note.as_deref(),
            Some("1 song couldn't be checked. Download again to retry them.")
        );
    }
}
