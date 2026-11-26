//! Port of ui/model/QueueModel.kt and QueueAction.kt.
//!
//! Rows carry the queue index an action needs. The song playing stays at its index while rows move,
//! and a song queued twice is told apart by its occurrence number. Desktop has no swipe-to-queue;
//! "Add to queue" in the track menu takes its place, and its message lives in the model.

use std::{collections::HashMap, sync::Arc};

use attic_core::{models::Library, strings};

use crate::{
    model::now_playing::{
        ContextInfo, ContextKind, TrackView, context_kind_of, context_label, format_duration,
        track_view,
    },
    services::{player::PlayerState, user_data::UserDataSnapshot},
};

/// The message a row's "Add to queue" action shows.
pub const ADDED_TO_QUEUE_MESSAGE: &str = strings::MESSAGE_ADDED_TO_QUEUE;

/// The song playing, drawn from the same view as Now Playing's header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueCurrent {
    pub track: TrackView,
    pub smart_pick: bool,
}

/// One row after the song playing. `id` stays the same when rows are dragged around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpNextRow {
    pub id: String,
    pub track: TrackView,
    pub queue_index: usize,
    /// Which copy of this song it is, starting at one.
    pub occurrence: usize,
    pub smart_pick: bool,
    pub from_radio: bool,
}

/// Radio's place in the list. Android has no separate heading; rows carry the mark instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioSection {
    pub on: bool,
    /// The name radio plays under, when it opened the session.
    pub name: Option<String>,
    pub up_next_from_radio: bool,
}

/// Everything the queue draws: the bar, the playing row, and the rows after it.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueModel {
    pub current: Option<QueueCurrent>,
    pub is_playing: bool,
    pub context: ContextInfo,
    pub up_next: Vec<UpNextRow>,
    pub up_next_label: String,
    pub can_clear: bool,
    /// Clearing radio's up next also stops radio from refilling it.
    pub clear_stops_radio: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub elapsed: String,
    pub length: String,
    pub radio: RadioSection,
    pub smart_shuffle_on: bool,
    pub added_to_queue_message: &'static str,
}

/// Build queue rows from the player's live order, which is shuffled when shuffle is on.
pub fn build(
    player: &PlayerState,
    library: &Arc<Library>,
    user_data: &UserDataSnapshot,
) -> QueueModel {
    let current_track = player
        .current_key
        .as_deref()
        .map(|key| track_view(key, library));
    let context_kind = context_kind_of(
        player.context_name.as_deref(),
        current_track.as_ref(),
        library,
        &user_data
            .playlists
            .iter()
            .map(|playlist| playlist.name.clone())
            .collect::<Vec<_>>(),
    );
    let current_index = player.current_index;
    let smart = |key: &str| player.smart_picks.iter().any(|pick| pick == key);
    let radio_on = player.radio_on || context_kind == ContextKind::Radio;
    let mut seen = HashMap::<String, usize>::new();
    let mut up_next = Vec::new();
    for (index, key) in player.keys.iter().enumerate() {
        let occurrence = seen.entry(key.clone()).or_insert(0);
        *occurrence += 1;
        if current_index.is_some_and(|current| index > current) {
            let song = track_view(key, library);
            up_next.push(UpNextRow {
                id: format!("{key}#{occurrence}"),
                queue_index: index,
                occurrence: *occurrence,
                smart_pick: smart(key),
                from_radio: radio_on,
                track: song,
            });
        }
    }
    let count = up_next.len();
    let current = current_track.map(|track| QueueCurrent {
        smart_pick: smart(&track.key),
        track,
    });

    QueueModel {
        current,
        is_playing: player.playing,
        context: ContextInfo {
            name: player.context_name.clone(),
            label: context_label(player.context_name.as_deref(), context_kind),
            kind: context_kind,
        },
        up_next_label: strings::fmt(strings::queue_up_next(count as i64), &[&(count as i64)]),
        can_clear: count > 0,
        clear_stops_radio: radio_on,
        position_ms: player.position_ms,
        duration_ms: player.duration_ms,
        elapsed: format_duration(player.position_ms),
        length: format_duration(player.duration_ms),
        radio: RadioSection {
            on: radio_on,
            name: player.context_name.clone(),
            up_next_from_radio: radio_on && count > 0,
        },
        smart_shuffle_on: player.smart_shuffle_on,
        added_to_queue_message: ADDED_TO_QUEUE_MESSAGE,
        up_next,
    }
}

/// Where dropping a row at an up-next position lands in the player's queue.
pub fn move_target(current_index: Option<usize>, up_next_position: usize) -> Option<usize> {
    current_index.map(|index| index + 1 + up_next_position)
}

/// A row can only move within up next; the song playing cannot cross or be crossed.
pub fn can_move(from: usize, to: usize, current_index: Option<usize>, queue_len: usize) -> bool {
    let Some(current) = current_index else {
        return false;
    };
    from > current && to > current && from < queue_len && to < queue_len && from != to
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::{
        models::{Album, Artist, FolderPlaylist, Library, Track},
        strings,
    };

    use super::*;

    fn song(key: &str, title: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 1,
            title: title.to_owned(),
            artist: "Khan Saab".to_owned(),
            artist_keys: vec!["khan".to_owned()],
            album: Some("Dhurandhar".to_owned()),
            album_key: Some("revenge".to_owned()),
            folder: Some("Hindi".to_owned()),
            track_number: Some(1),
            duration_ms: 201_500,
            year: Some(2026),
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("Hindi/song.mp3"),
        }
    }

    fn library() -> Arc<Library> {
        let first = song("k1", "Jaan Se Guzarte Hain");
        Arc::new(Library::new(
            vec![
                first.clone(),
                song("k2", "Tum Hi Ho"),
                song("k3", "Porch Light"),
            ],
            vec![Album {
                key: "revenge".into(),
                name: "Dhurandhar".into(),
                artist: "Khan Saab".into(),
                artist_key: Some("khan".into()),
                tracks: vec![first],
                year: None,
            }],
            vec![Artist {
                key: "khan".into(),
                name: "Khan Saab".into(),
                tracks: vec![],
                albums: vec![],
            }],
            vec![FolderPlaylist {
                name: "Hindi".into(),
                tracks: vec![],
            }],
        ))
    }

    fn player(keys: &[&str]) -> PlayerState {
        PlayerState {
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            current_index: Some(0),
            current_key: keys.first().map(|key| (*key).to_owned()),
            next_key: keys.get(1).map(|key| (*key).to_owned()),
            playing: true,
            position_ms: 65_000,
            duration_ms: 201_500,
            smart_picks: vec!["k3".to_owned()],
            ..PlayerState::default()
        }
    }

    #[test]
    fn rows_keep_their_queue_index_and_tell_duplicates_apart() {
        let model = build(
            &player(&["k1", "k2", "k2", "k3"]),
            &library(),
            &UserDataSnapshot::default(),
        );
        assert_eq!(model.up_next.len(), 3);
        assert_eq!(model.up_next[0].id, "k2#1");
        assert_eq!(model.up_next[0].queue_index, 1);
        assert_eq!(model.up_next[0].occurrence, 1);
        assert_eq!(model.up_next[1].id, "k2#2");
        assert_eq!(model.up_next[1].queue_index, 2);
        assert_eq!(model.up_next[2].id, "k3#1");
        assert_eq!(model.up_next[2].queue_index, 3);
        assert!(model.up_next[2].smart_pick);
        assert!(!model.up_next[0].smart_pick);
        assert_eq!(model.up_next_label, "Up next, 3 songs");
        assert_eq!(model.elapsed, "1:05");
        assert_eq!(model.length, "3:21");
        assert!(model.can_clear);
    }

    #[test]
    fn the_playing_row_and_context_come_from_the_same_snapshot() {
        let mut state = player(&["k1", "k2"]);
        state.context_name = Some("Dhurandhar".to_owned());
        state.radio_on = false;
        let model = build(&state, &library(), &UserDataSnapshot::default());
        let current = model.current.expect("a playing song");
        assert_eq!(current.track.title, "Jaan Se Guzarte Hain");
        assert_eq!(
            current.track.cover,
            crate::services::library::CoverKey::Track("k1".into())
        );
        assert!(!current.smart_pick);
        assert_eq!(model.context.kind, ContextKind::Album);
        assert_eq!(model.context.label, "Dhurandhar");
        assert!(!model.radio.on);
        assert_eq!(
            model.added_to_queue_message,
            strings::MESSAGE_ADDED_TO_QUEUE
        );
    }

    #[test]
    fn radio_marks_every_row_after_the_song_playing() {
        let mut state = player(&["k1", "k2"]);
        state.context_name = Some("Radio · Yellow".to_owned());
        let model = build(&state, &library(), &UserDataSnapshot::default());
        assert!(model.radio.on);
        assert_eq!(model.radio.name.as_deref(), Some("Radio · Yellow"));
        assert!(model.radio.up_next_from_radio);
        assert!(model.clear_stops_radio);
        assert!(model.up_next.iter().all(|row| row.from_radio));
        assert_eq!(model.context.kind, ContextKind::Radio);
        assert_eq!(model.context.label, "Radio · Yellow");
    }

    #[test]
    fn smart_shuffle_marks_the_playing_song_and_its_picks() {
        let mut state = player(&["k3", "k1"]);
        state.current_index = Some(0);
        state.smart_shuffle_on = true;
        let model = build(&state, &library(), &UserDataSnapshot::default());
        assert!(model.current.expect("a song").smart_pick);
        assert!(!model.up_next[0].smart_pick);
        assert!(model.smart_shuffle_on);
    }

    #[test]
    fn an_empty_queue_has_no_rows_or_clear() {
        let model = build(
            &PlayerState::default(),
            &library(),
            &UserDataSnapshot::default(),
        );
        assert!(model.current.is_none());
        assert!(model.up_next.is_empty());
        assert!(!model.can_clear);
        assert_eq!(model.up_next_label, "Up next, 0 songs");
        assert_eq!(model.elapsed, "0:00");
    }

    #[test]
    fn a_file_opened_from_outside_the_library_still_gets_a_row() {
        let key = attic_core::open_with::ExternalTrack::new(std::path::Path::new("/tmp/A.mp3")).key;
        let model = build(
            &player(&[&key, "k1"]),
            &library(),
            &UserDataSnapshot::default(),
        );
        let current = model.current.as_ref().expect("a song");
        assert!(current.track.external);
        assert_eq!(current.track.title, "Audio file");
        assert_eq!(model.up_next[0].track.title, "Jaan Se Guzarte Hain");
    }

    #[test]
    fn move_actions_cannot_cross_the_playing_song() {
        assert_eq!(move_target(Some(2), 0), Some(3));
        assert_eq!(move_target(None, 0), None);
        assert!(can_move(3, 4, Some(2), 5));
        assert!(!can_move(2, 3, Some(2), 5));
        assert!(!can_move(3, 2, Some(2), 5));
        assert!(!can_move(3, 3, Some(2), 5));
        assert!(!can_move(3, 4, Some(2), 4));
        assert!(!can_move(3, 4, None, 5));
    }
}
