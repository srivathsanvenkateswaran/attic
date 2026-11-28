//! Offline tests: the control thread is driven directly with a fake engine port, so no audio
//! device is opened and every command the player would send is recorded.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use attic_analysis::effnet;
use attic_audio::{EngineCommand, EngineEvent, EngineState, NextSong, eq::BAND_COUNT};
use attic_core::{
    listen_tracker::{FINISHED, PARTIAL, REMOVED, SKIPPED},
    models::{Library, Track},
    records::{ListeningEvent, SavedQueue, SongAnalysis},
    sleep_timer::SleepChoice,
};
use attic_store::{Store, settings::TransitionMode as StoreTransitionMode};
use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::{Mutex, RwLock};

use crate::services::radio::{PlayerRadioFeed, RadioController};

use super::{
    EqPill, PlayerCommand, PlayerEvent, PlayerSources, PlayerState, RadioFeed, RadioSeed,
    RadioStart, RepeatMode,
    service::{EnginePort, PlayerCore, now_playing_fields},
};

struct FakePort {
    commands: Mutex<Vec<EngineCommand>>,
    events: (Sender<EngineEvent>, Receiver<EngineEvent>),
    state: Mutex<EngineState>,
}

impl FakePort {
    fn new() -> Self {
        let (tx, rx) = unbounded();
        Self {
            commands: Mutex::new(Vec::new()),
            events: (tx, rx),
            state: Mutex::new(EngineState::default()),
        }
    }

    fn commands(&self) -> Vec<EngineCommand> {
        self.commands.lock().clone()
    }

    fn emit(&self, event: EngineEvent) {
        let _ = self.events.0.send(event);
    }

    fn clear_commands(&self) {
        self.commands.lock().clear();
    }
}

impl EnginePort for FakePort {
    fn send(&self, command: EngineCommand) {
        self.commands.lock().push(command);
    }

    fn set_fade_curve(&self, _: attic_audio::engine::FadeCurve) {}

    fn events(&self) -> &Receiver<EngineEvent> {
        &self.events.1
    }

    fn state(&self) -> EngineState {
        self.state.lock().clone()
    }
}

#[test]
fn windows_metadata_clears_stale_fields_and_uses_a_placeholder_cover() {
    let placeholder = Path::new("/assets/attic.png");
    let fields = now_playing_fields("Song", Some("Artist"), None, None, Some(placeholder), true);
    assert_eq!(fields.title, "Song");
    assert_eq!(fields.artist, Some("Artist"));
    // souvlaki's Windows backend skips None fields, so blank text must be sent as "".
    assert_eq!(fields.album, Some(""));
    assert_eq!(fields.cover, Some(placeholder));

    let blank = now_playing_fields("Song", Some(""), Some(""), None, Some(placeholder), true);
    assert_eq!(blank.artist, Some(""));
    assert_eq!(blank.album, Some(""));
    assert_eq!(blank.cover, Some(placeholder));

    // A real cover wins over the placeholder.
    let cover = Path::new("/music/song.jpg");
    let with_cover = now_playing_fields(
        "Song",
        Some("Artist"),
        Some("Album"),
        Some(cover),
        Some(placeholder),
        true,
    );
    assert_eq!(with_cover.cover, Some(cover));

    // macOS and Linux keep sending None for values the song does not have.
    let other = now_playing_fields("Song", Some(""), Some(""), None, Some(placeholder), false);
    assert_eq!(other.artist, None);
    assert_eq!(other.album, None);
    assert_eq!(other.cover, None);
}

fn load_key(commands: &[EngineCommand]) -> Option<(String, i64, bool)> {
    commands.iter().rev().find_map(|command| match command {
        EngineCommand::Load {
            song,
            start_ms,
            play,
        } => Some((song.key.clone(), *start_ms, *play)),
        _ => None,
    })
}

fn set_next(commands: &[EngineCommand]) -> Option<NextSong> {
    commands.iter().rev().find_map(|command| match command {
        EngineCommand::SetNext(next) => next.clone(),
        _ => None,
    })
}

fn volume_commands(commands: &[EngineCommand]) -> Vec<f32> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SetVolume(volume) => Some(*volume),
            _ => None,
        })
        .collect()
}

#[derive(Default)]
struct FakeFeed {
    pool: Vec<String>,
    picks: Vec<String>,
    started: Mutex<Vec<RadioSeed>>,
    asked_for_picks: Mutex<Vec<(Vec<String>, usize)>>,
    heard: Mutex<Vec<String>>,
    dropped: Mutex<Vec<String>>,
    cross: Vec<String>,
    stops: AtomicUsize,
}

impl FakeFeed {
    fn pool(keys: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            pool: keys.iter().map(|key| (*key).to_owned()).collect(),
            ..Self::default()
        })
    }

    fn with_picks(picks: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            picks: picks.iter().map(|key| (*key).to_owned()).collect(),
            ..Self::default()
        })
    }
}

impl RadioFeed for FakeFeed {
    fn start(&self, seed: RadioSeed) -> Option<RadioStart> {
        let seed_key = match &seed {
            RadioSeed::Song { key, .. } => key.clone(),
            RadioSeed::Genre { keys, .. } | RadioSeed::Mood { keys, .. } => {
                keys.first().cloned().unwrap_or_default()
            }
        };
        self.started.lock().push(seed);
        Some(RadioStart {
            seed_key,
            context: "Radio · Test".to_owned(),
        })
    }

    fn next(&self, n: usize, exclude: &[String]) -> Vec<String> {
        let mut picks = Vec::new();
        for key in &self.pool {
            if picks.len() == n {
                break;
            }
            if !exclude.contains(key) {
                picks.push(key.clone());
            }
        }
        picks
    }

    fn smart_picks(&self, collection: Vec<String>, count: usize) -> Vec<String> {
        self.asked_for_picks.lock().push((collection, count));
        self.picks.clone()
    }

    fn played(&self, key: &str) {
        self.heard.lock().push(key.to_owned());
    }

    fn skipped(&self, key: &str) {
        self.dropped.lock().push(key.to_owned());
    }

    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }

    fn is_cross_pick(&self, key: &str) -> bool {
        self.cross.iter().any(|pick| pick == key)
    }
}

fn track(key: &str, album: Option<&str>, number: Option<i32>) -> Track {
    Track {
        key: key.to_owned(),
        media_id: 1,
        title: key.rsplit('/').next().unwrap_or(key).to_owned(),
        artist: "Artist".to_owned(),
        artist_keys: Vec::new(),
        album: album.map(str::to_owned),
        album_key: album.map(str::to_owned),
        folder: None,
        track_number: number,
        duration_ms: 240_000,
        year: None,
        date_added_sec: 0,
        genre: None,
        composer: None,
        path: PathBuf::from(format!("/music/{key}")),
    }
}

fn sources(radio: Option<Arc<dyn RadioFeed>>) -> PlayerSources {
    PlayerSources {
        curve: Arc::new(|_| Some(vec![1.0; BAND_COUNT])),
        gain: Arc::new(|_, album| if album { -3.0 } else { -1.0 }),
        eq_scope: Arc::new(|track| {
            if track.key.contains("EQ") {
                EqPill::Song
            } else {
                EqPill::None
            }
        }),
        cover: Arc::new(|track| Some(track.path.clone())),
        radio,
    }
}

struct Rig {
    core: PlayerCore,
    port: Arc<FakePort>,
    store: Store,
    snapshot: Arc<RwLock<PlayerState>>,
    #[allow(dead_code)]
    events: Receiver<super::PlayerEvent>,
}

fn rig() -> Rig {
    rig_with_feed(None)
}

fn rig_with_feed(feed: Option<Arc<dyn RadioFeed>>) -> Rig {
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    let (events, receiver) = unbounded();
    let snapshot = Arc::new(RwLock::new(PlayerState::default()));
    let library = Arc::new(RwLock::new(None));
    let core = PlayerCore::new(
        store.clone(),
        sources(feed),
        events,
        snapshot.clone(),
        library.clone(),
    );
    Rig {
        core,
        port: Arc::new(FakePort::new()),
        store,
        snapshot,
        events: receiver,
    }
}

impl Rig {
    fn state(&self) -> PlayerState {
        self.snapshot.read().clone()
    }

    fn send(&mut self, command: PlayerCommand) {
        self.core.handle_command(&*self.port, command);
    }

    fn set_library(&mut self, tracks: Vec<Track>) {
        let library = Library::new(tracks, Vec::new(), Vec::new(), Vec::new());
        self.send(PlayerCommand::SetLibrary(Arc::new(library)));
    }

    fn play(&mut self, keys: &[&str], index: usize) {
        self.send(PlayerCommand::Play {
            keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            start_index: index,
            context_name: Some("Album".to_owned()),
            position_ms: 0,
            shuffle: Some(false),
        });
    }

    fn state_event(&mut self, position_ms: i64, playing: bool) {
        self.port.emit(EngineEvent::State(EngineState {
            key: self.state().current_key,
            playing,
            position_ms,
            duration_ms: self.state().duration_ms,
            in_transition: false,
        }));
        let event = self.port.events().try_recv().unwrap();
        self.core.handle_engine_event(&*self.port, event);
    }
}

fn songs(keys: &[&str]) -> Vec<Track> {
    keys.iter().map(|key| track(key, None, None)).collect()
}

#[test]
fn play_from_index_loads_that_song_and_plans_the_next() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b", "c"]));
    rig.play(&["a", "b", "c"], 1);

    let state = rig.state();
    assert_eq!(state.current_key.as_deref(), Some("b"));
    assert_eq!(state.current_index, Some(1));
    assert_eq!(state.next_key.as_deref(), Some("c"));
    assert_eq!(state.keys, ["a", "b", "c"]);
    assert_eq!(
        load_key(&rig.port.commands()),
        Some(("b".to_owned(), 0, true))
    );
    let next = set_next(&rig.port.commands()).unwrap();
    assert_eq!(next.song.key, "c");
    assert!(next.transition.is_none());
}

#[test]
fn previous_restarts_past_three_seconds_and_steps_back_before() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b", "c"]));
    rig.play(&["a", "b", "c"], 2);

    rig.state_event(5_000, true);
    rig.port.clear_commands();
    rig.send(PlayerCommand::Previous);
    let commands = rig.port.commands();
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, EngineCommand::Seek(0)))
    );
    assert!(load_key(&commands).is_none());

    rig.state_event(2_000, true);
    rig.port.clear_commands();
    rig.send(PlayerCommand::Previous);
    assert_eq!(
        load_key(&rig.port.commands()),
        Some(("b".to_owned(), 0, true))
    );
}

#[test]
fn repeat_wraps_on_all_and_loops_the_song_on_one() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b"]));
    rig.play(&["a", "b"], 1);

    rig.send(PlayerCommand::SetRepeat(RepeatMode::All));
    rig.port.clear_commands();
    rig.send(PlayerCommand::Next);
    assert_eq!(
        load_key(&rig.port.commands()),
        Some(("a".to_owned(), 0, true))
    );

    rig.send(PlayerCommand::SetRepeat(RepeatMode::One));
    rig.port.clear_commands();
    rig.send(PlayerCommand::Next);
    assert_eq!(
        load_key(&rig.port.commands()),
        Some(("b".to_owned(), 0, true))
    );
    let next = set_next(&rig.port.commands()).unwrap();
    assert_eq!(next.song.key, "b");
    assert!(next.transition.is_none());

    rig.port.emit(EngineEvent::Advanced {
        from_key: "b".to_owned(),
        to_key: "b".to_owned(),
        listened_ms: 240_000,
    });
    let event = rig.port.events().try_recv().unwrap();
    rig.core.handle_engine_event(&*rig.port, event);
    assert_eq!(rig.state().current_key.as_deref(), Some("b"));

    rig.send(PlayerCommand::SetRepeat(RepeatMode::Off));
    rig.port.clear_commands();
    rig.send(PlayerCommand::Next);
    assert!(load_key(&rig.port.commands()).is_none());
}

#[test]
fn shuffle_reorders_the_queue_and_turning_it_off_restores_the_base() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b", "c", "d", "e"]));
    rig.play(&["a", "b", "c", "d", "e"], 1);

    rig.send(PlayerCommand::SetShuffle(true));
    let shuffled = rig.state();
    assert_eq!(shuffled.current_key.as_deref(), Some("b"));
    assert_eq!(shuffled.keys[0], "b");
    let mut before = shuffled.keys.clone();
    before.sort();
    assert_eq!(before, ["a", "b", "c", "d", "e"]);

    rig.send(PlayerCommand::AddToQueue {
        keys: vec!["new".to_owned()],
    });
    rig.send(PlayerCommand::SetShuffle(false));
    let state = rig.state();
    assert_eq!(state.keys, ["a", "b", "c", "d", "e", "new"]);
    assert_eq!(state.current_key.as_deref(), Some("b"));
    assert!(!state.shuffle);
    assert!(state.base_order.is_empty());
}

#[test]
fn play_next_add_remove_move_and_clear_operate_on_one_list() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b", "c", "x", "y"]));
    rig.play(&["a", "b", "c"], 0);

    rig.send(PlayerCommand::PlayNext {
        keys: vec!["x".to_owned()],
    });
    assert_eq!(rig.state().keys, ["a", "x", "b", "c"]);
    rig.send(PlayerCommand::AddToQueue {
        keys: vec!["y".to_owned()],
    });
    assert_eq!(rig.state().keys, ["a", "x", "b", "c", "y"]);
    rig.send(PlayerCommand::RemoveAt { index: 1 });
    assert_eq!(rig.state().keys, ["a", "b", "c", "y"]);
    rig.send(PlayerCommand::Move { from: 3, to: 1 });
    assert_eq!(rig.state().keys, ["a", "y", "b", "c"]);
    rig.send(PlayerCommand::ClearUpNext);
    assert_eq!(rig.state().keys, ["a"]);
    assert_eq!(rig.state().current_key.as_deref(), Some("a"));
}

#[test]
fn smart_shuffle_interleaves_picks_and_takes_them_out_again() {
    let feed = FakeFeed::with_picks(&["p1", "p2", "p3"]);
    let mut rig = rig_with_feed(Some(feed.clone()));
    let keys = ["a", "b", "c", "d", "e", "f", "p1", "p2", "p3"];
    rig.set_library(songs(&keys));
    rig.play(&keys[..6], 0);

    rig.send(PlayerCommand::StartSmartShuffle {
        base_keys: keys[..6].iter().map(|key| (*key).to_owned()).collect(),
        context_name: "Playlist".to_owned(),
        keep_current: true,
    });
    assert_eq!(
        vec![(keys[..6].iter().map(|key| (*key).to_owned()).collect(), 3)],
        *feed.asked_for_picks.lock(),
        "the player asks the feed, not the UI, for picks"
    );
    let state = rig.state();
    assert_eq!(state.keys[0], "a");
    assert_eq!(state.context_name.as_deref(), Some("Playlist"));
    assert!(state.smart_shuffle_on);
    // Five of the collection after the current song: picks follow every second one, then the
    // leftover pick at the end.
    assert_eq!(state.keys[3], "p1");
    assert_eq!(state.keys[6], "p2");
    assert_eq!(state.keys[8], "p3");
    assert_eq!(state.smart_picks.len(), 3);

    rig.send(PlayerCommand::StopSmartShuffle);
    let state = rig.state();
    assert!(!state.smart_shuffle_on);
    assert!(state.smart_picks.is_empty());
    assert_eq!(state.keys.len(), 6);
    assert!(state.keys.contains(&"a".to_owned()));
    assert!(!state.keys.contains(&"p1".to_owned()));
}

#[test]
fn smart_shuffle_without_picks_shuffles_and_reports_why() {
    let mut rig = rig_with_feed(Some(FakeFeed::with_picks(&[])));
    let keys = ["a", "b", "c", "d", "e", "f"];
    rig.set_library(songs(&keys));
    rig.play(&keys, 0);

    rig.send(PlayerCommand::StartSmartShuffle {
        base_keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        context_name: "Playlist".to_owned(),
        keep_current: false,
    });
    let state = rig.state();
    assert!(state.shuffle);
    assert_eq!(6, state.keys.len());
    assert!(!state.smart_shuffle_on);
    assert_eq!(state.context_name.as_deref(), Some("Playlist"));
    let notices: Vec<String> = rig
        .events
        .try_iter()
        .filter_map(|event| match event {
            PlayerEvent::Notice(message) => Some(message),
            _ => None,
        })
        .collect();
    assert_eq!(
        vec![attic_core::strings::MESSAGE_SMART_SHUFFLE_NOTHING.to_owned()],
        notices
    );
}

#[test]
fn radio_keeps_ten_songs_up_next() {
    let feed = FakeFeed::pool(&[
        "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11",
    ]);
    let mut rig = rig_with_feed(Some(feed.clone()));
    let mut keys = vec!["seed"];
    keys.extend_from_slice(&[
        "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11",
    ]);
    rig.set_library(songs(&keys));

    rig.send(PlayerCommand::StartRadio {
        seed: RadioSeed::Song {
            key: "seed".to_owned(),
            name: "Seed".to_owned(),
        },
    });
    assert_eq!(rig.state().keys.len(), 11);
    assert_eq!(rig.state().context_name.as_deref(), Some("Radio · Test"));
    assert!(rig.state().radio_on);

    rig.port.emit(EngineEvent::Advanced {
        from_key: "seed".to_owned(),
        to_key: "r1".to_owned(),
        listened_ms: 240_000,
    });
    let event = rig.port.events().try_recv().unwrap();
    rig.core.handle_engine_event(&*rig.port, event);
    rig.core.tick(&*rig.port);
    assert_eq!(rig.state().keys.len(), 12);
    assert_eq!(rig.state().current_key.as_deref(), Some("r1"));
    assert_eq!(
        rig.state().keys.len() - rig.state().current_index.unwrap() - 1,
        10
    );
    assert!(feed.heard.lock().len() >= 10);
}

fn unit(values: Vec<f32>) -> Vec<f32> {
    let norm: f32 = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    values.into_iter().map(|value| value / norm).collect()
}

#[test]
fn genre_radio_keeps_ten_songs_from_the_genre_s_sound() {
    let indie: Vec<String> = (0..12).map(|index| format!("indie-{index}")).collect();
    let other: Vec<String> = (0..3).map(|index| format!("other-{index}")).collect();
    let mut all = indie.clone();
    all.extend(other.iter().cloned());
    // Twelve directions inside a 40-degree cap, so no two are close enough to count as the same
    // song. The other songs sit behind the genre, away from its centre.
    let vectors: Vec<Vec<f32>> = vec![
        vec![0.1393, 0.0, 0.9903],
        vec![-0.177, 0.1622, 0.9708],
        vec![0.027, -0.3072, 0.9513],
        vec![0.2209, 0.2881, 0.9318],
        vec![-0.4033, -0.0713, 0.9123],
        vec![0.3801, -0.2418, 0.8928],
        vec![-0.1265, 0.4705, 0.8733],
        vec![-0.24, -0.462, 0.8538],
        vec![0.5179, 0.1891, 0.8343],
        vec![-0.5359, 0.2212, 0.8148],
        vec![0.2569, -0.5491, 0.7953],
        vec![0.1888, 0.6021, 0.7758],
        unit(vec![0.0, 0.0, -1.0]),
        unit(vec![0.1, 0.0, -1.0]),
        unit(vec![-0.1, 0.1, -1.0]),
    ];
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    for (index, key) in all.iter().enumerate() {
        let vector = effnet::to_bytes(&vectors[index]);
        store
            .save_analysis(&SongAnalysis {
                track_key: key.clone(),
                model_version: 1,
                embedding: Some(vector),
                chroma: Some(vec![index as u8; 36]),
                analyzed_at: 0,
                embedding_norm: None,
            })
            .unwrap();
    }
    let all_refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let library = Arc::new(Library::new(
        songs(&all_refs),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ));
    let radio = RadioController::new(
        store,
        Arc::new(move || Arc::clone(&library)),
        Arc::new(|_| Vec::new()),
    );
    let feed = Arc::new(PlayerRadioFeed::new(radio));
    let mut rig = rig_with_feed(Some(feed));
    rig.set_library(songs(&all_refs));

    rig.send(PlayerCommand::StartRadio {
        seed: RadioSeed::Genre {
            key: "indie".to_owned(),
            name: "Indie".to_owned(),
            keys: indie.clone(),
        },
    });
    let state = rig.state();
    assert_eq!(state.context_name.as_deref(), Some("Radio · Indie"));
    assert!(state.radio_on);
    assert_eq!(
        11,
        state.keys.len(),
        "the seed and ten songs from its sound"
    );
    assert!(
        state.keys.iter().all(|key| indie.contains(key)),
        "no song outside the genre was queued"
    );
}

#[test]
fn saved_queue_round_trips_and_restores_without_a_missing_song() {
    let entity = SavedQueue {
        queue_keys: "a\nb\nc".to_owned(),
        index: 1,
        position_ms: 12_345,
        repeat_mode: RepeatMode::All.value(),
        shuffle: false,
        base_keys: None,
        context_name: Some("Album".to_owned()),
        radio_seed: None,
    };
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    store.save_queue(&entity).unwrap();
    assert_eq!(store.saved_queue().unwrap().unwrap(), entity);

    let (events, _) = unbounded();
    let snapshot = Arc::new(RwLock::new(PlayerState::default()));
    let library = Arc::new(RwLock::new(None));
    let mut core = PlayerCore::new(
        store.clone(),
        sources(None),
        events,
        snapshot.clone(),
        library.clone(),
    );
    let port = Arc::new(FakePort::new());
    let lib = Library::new(songs(&["a", "c"]), Vec::new(), Vec::new(), Vec::new());
    core.handle_command(&*port, PlayerCommand::SetLibrary(Arc::new(lib)));

    let state = snapshot.read().clone();
    assert_eq!(state.keys, ["a", "c"]);
    assert_eq!(state.current_key.as_deref(), Some("a"));
    assert_eq!(state.context_name.as_deref(), Some("Album"));
    assert_eq!(state.repeat, RepeatMode::All);
    assert!(!state.playing);
    assert_eq!(load_key(&port.commands()), Some(("a".to_owned(), 0, false)));
}

#[test]
fn listening_events_record_skipped_finished_and_removed() {
    let mut rig = rig();
    rig.core.set_test_clocks(0, 1_000);
    rig.set_library(songs(&["a", "b", "c"]));
    rig.play(&["a", "b", "c"], 0);

    // Twenty of 240 seconds heard, then moving on: skipped.
    rig.core.set_test_clocks(0, 21_000);
    rig.send(PlayerCommand::Next);
    let events = rig.store.all_events().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].track_key, "a");
    assert_eq!(events[0].outcome, SKIPPED);
    assert_eq!(events[0].context_name.as_deref(), Some("Album"));
    assert!(!events[0].radio_cross);

    // A hundred of 240 seconds heard, then moving on: partial.
    rig.core.set_test_clocks(0, 141_000);
    rig.send(PlayerCommand::Next);
    let events = rig.store.all_events().unwrap();
    assert_eq!(events[1].outcome, PARTIAL);

    // The engine ending the song itself is always finished.
    rig.port.emit(EngineEvent::Advanced {
        from_key: "c".to_owned(),
        to_key: "c".to_owned(),
        listened_ms: 240_000,
    });
    let event = rig.port.events().try_recv().unwrap();
    rig.core.set_test_clocks(0, 361_000);
    rig.core.handle_engine_event(&*rig.port, event);
    let events = rig.store.all_events().unwrap();
    assert_eq!(events[2].outcome, FINISHED);

    // Removing the song playing writes a removed outcome.
    rig.core.set_test_clocks(0, 371_000);
    rig.send(PlayerCommand::RemoveAt { index: 2 });
    let events = rig.store.all_events().unwrap();
    assert_eq!(events[3].outcome, REMOVED);
}

#[test]
fn a_listen_past_the_play_threshold_is_logged_with_the_library_key() {
    let key = "albums/artist - tone.mp3";
    let started_at = 1_763_000_000_000;
    let mut rig = rig();
    rig.core.set_test_clocks(0, started_at);
    rig.set_library(vec![track(key, None, None)]);
    rig.play(&[key], 0);

    // Drive the tracker's clock instead of waiting thirty seconds.
    rig.core.set_test_clocks(0, started_at + 40_000);
    rig.send(PlayerCommand::Pause);

    let events = rig.store.all_events().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].track_key, key);
    assert_eq!(events[0].started_at, started_at);
    assert_eq!(events[0].listened_ms, 40_000);
    assert_eq!(rig.store.listens().unwrap().len(), 1);

    // The Recap counts a skipped listen of forty seconds as a play.
    let library = Library::new(
        vec![track(key, None, None)],
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let recap = attic_radio::recap::recap(
        attic_radio::recap::RecapPeriod::AllTime,
        &rig.store.listens().unwrap(),
        &library,
        &Default::default(),
        started_at + 40_000,
    );
    assert_eq!(1, recap.plays);
}

#[test]
fn a_cross_pick_is_marked_in_the_listening_log() {
    let mut feed = FakeFeed::pool(&[]);
    Arc::get_mut(&mut feed).unwrap().cross.push("a".to_owned());
    let mut rig = rig_with_feed(Some(feed));
    rig.core.set_test_clocks(0, 1_000);
    rig.set_library(songs(&["a", "b"]));
    rig.play(&["a", "b"], 0);
    rig.core.set_test_clocks(0, 11_000);
    rig.send(PlayerCommand::Next);
    let events: Vec<ListeningEvent> = rig.store.all_events().unwrap();
    assert_eq!(events[0].track_key, "a");
    assert!(events[0].radio_cross);
}

#[test]
fn end_of_song_fades_and_pauses_without_a_transition() {
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    store
        .set_transition_mode(StoreTransitionMode::Crossfade)
        .unwrap();
    store.set_crossfade_seconds(6).unwrap();
    let (events, _) = unbounded();
    let snapshot = Arc::new(RwLock::new(PlayerState::default()));
    let library = Arc::new(RwLock::new(None));
    let mut core = PlayerCore::new(
        store,
        sources(None),
        events,
        snapshot.clone(),
        library.clone(),
    );
    let port = Arc::new(FakePort::new());
    let lib = Library::new(songs(&["a", "b"]), Vec::new(), Vec::new(), Vec::new());
    core.handle_command(&*port, PlayerCommand::SetLibrary(Arc::new(lib)));
    core.handle_command(
        &*port,
        PlayerCommand::Play {
            keys: vec!["a".to_owned(), "b".to_owned()],
            start_index: 0,
            context_name: None,
            position_ms: 0,
            shuffle: Some(false),
        },
    );
    // A crossfade is planned until the timer is set to stop at the end of this song.
    assert!(set_next(&port.commands()).unwrap().transition.is_some());
    core.handle_command(&*port, PlayerCommand::SetSleepTimer(SleepChoice::EndOfSong));
    let last = set_next(&port.commands()).unwrap();
    assert!(last.transition.is_none());

    // 2.5 s of a 240 s song left: a quarter of the user's volume.
    let state = EngineState {
        key: Some("a".to_owned()),
        playing: true,
        position_ms: 237_500,
        duration_ms: 240_000,
        in_transition: false,
    };
    port.emit(EngineEvent::State(state));
    let event = port.events().try_recv().unwrap();
    core.handle_engine_event(&*port, event);
    port.clear_commands();
    core.tick(&*port);
    let volumes = volume_commands(&port.commands());
    assert!((volumes[0] - 0.25).abs() < 1e-6, "{volumes:?}");

    port.emit(EngineEvent::Ended {
        key: "a".to_owned(),
        listened_ms: 240_000,
    });
    let event = port.events().try_recv().unwrap();
    port.clear_commands();
    core.handle_engine_event(&*port, event);
    let commands = port.commands();
    assert!(commands.contains(&EngineCommand::Pause));
    assert_eq!(volume_commands(&commands).last(), Some(&1.0));
    let state = snapshot.read().clone();
    assert_eq!(state.sleep.choice, SleepChoice::Off);
    assert!(!state.playing);
}

#[test]
fn transition_plan_skips_an_album_in_order_but_not_two_albums() {
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    store
        .set_transition_mode(StoreTransitionMode::Crossfade)
        .unwrap();
    store.set_crossfade_seconds(6).unwrap();
    let (events, _) = unbounded();
    let snapshot = Arc::new(RwLock::new(PlayerState::default()));
    let library = Arc::new(RwLock::new(None));
    let mut core = PlayerCore::new(store, sources(None), events, snapshot, library.clone());
    let port = Arc::new(FakePort::new());
    let a1 = track("a1", Some("Album"), Some(1));
    let a2 = track("a2", Some("Album"), Some(2));
    let b1 = track("b1", Some("Other"), Some(1));
    let lib = Library::new(vec![a1, a2, b1], Vec::new(), Vec::new(), Vec::new());
    core.handle_command(&*port, PlayerCommand::SetLibrary(Arc::new(lib)));

    core.handle_command(
        &*port,
        PlayerCommand::Play {
            keys: vec!["a1".to_owned(), "a2".to_owned()],
            start_index: 0,
            context_name: None,
            position_ms: 0,
            shuffle: Some(false),
        },
    );
    assert!(set_next(&port.commands()).unwrap().transition.is_none());

    port.clear_commands();
    core.handle_command(
        &*port,
        PlayerCommand::Play {
            keys: vec!["a1".to_owned(), "b1".to_owned()],
            start_index: 0,
            context_name: None,
            position_ms: 0,
            shuffle: Some(false),
        },
    );
    let plan = set_next(&port.commands()).unwrap().transition.unwrap();
    assert_eq!(plan.overlap_ms, 6_000);
    assert_eq!(plan.start_in_current_ms, 234_000);
}

#[test]
fn a_smart_transition_publishes_the_seek_bar_mark() {
    let store = attic_store::open(Path::new(":memory:")).unwrap();
    store
        .set_transition_mode(StoreTransitionMode::Smart)
        .unwrap();
    for key in ["a", "b"] {
        store
            .save_transitions(&attic_core::records::SongTransitions {
                track_key: key.to_owned(),
                version: 1,
                decoded_ms: Some(240_000),
                audio_start_ms: Some(0),
                audio_end_ms: Some(240_000),
                outro_start_ms: Some(230_000),
                intro_bpm: None,
                intro_beat_ms: None,
                intro_beat_confidence: None,
                outro_bpm: None,
                outro_beat_ms: None,
                outro_beat_confidence: None,
                energy: Some(0.5),
                key: None,
                key_confidence: None,
                intro_energy: Some(Vec::new()),
                outro_energy: Some(Vec::new()),
                measured_at: 0,
            })
            .unwrap();
    }
    let (events, _) = unbounded();
    let snapshot = Arc::new(RwLock::new(PlayerState::default()));
    let library = Arc::new(RwLock::new(None));
    let mut core = PlayerCore::new(
        store,
        sources(None),
        events,
        snapshot.clone(),
        library.clone(),
    );
    let port = Arc::new(FakePort::new());
    let lib = Library::new(songs(&["a", "b"]), Vec::new(), Vec::new(), Vec::new());
    core.handle_command(&*port, PlayerCommand::SetLibrary(Arc::new(lib)));
    core.handle_command(
        &*port,
        PlayerCommand::Play {
            keys: vec!["a".to_owned(), "b".to_owned()],
            start_index: 0,
            context_name: None,
            position_ms: 0,
            shuffle: Some(false),
        },
    );
    let state = snapshot.read().clone();
    let info = state.transition.unwrap();
    assert!(info.smart);
    assert_eq!(state.transition_at_ms, Some(info.plan.start_in_current_ms));
    assert!((1_000..=6_000).contains(&info.plan.overlap_ms));
    assert_eq!(info.from_key, "a");
    assert_eq!(info.to_key, "b");
}

#[test]
fn external_files_play_once_and_are_never_saved_or_logged() {
    let mut rig = rig();
    rig.set_library(songs(&["a"]));
    let key = "external:/Users/me/Downloads/song.mp3";
    rig.send(PlayerCommand::PlayExternal {
        key: key.to_owned(),
    });

    let state = rig.state();
    assert_eq!(state.current_key.as_deref(), Some(key));
    assert_eq!(state.keys, [key.to_owned()]);
    let (loaded, _, _) = load_key(&rig.port.commands()).unwrap();
    assert_eq!(loaded, key);

    rig.send(PlayerCommand::AddToQueue {
        keys: vec!["a".to_owned()],
    });
    rig.send(PlayerCommand::Next);
    let saved = rig.store.saved_queue().unwrap().unwrap();
    assert_eq!(saved.queue_keys, "a");
    assert!(!saved.queue_keys.contains("external:"));
    let events = rig.store.all_events().unwrap();
    assert!(
        events.iter().all(|event| event.track_key != key),
        "an external file must not enter the listening log"
    );
}

#[test]
fn settings_changes_reach_the_playing_voice() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b"]));
    rig.play(&["a", "b"], 0);
    rig.port.clear_commands();
    rig.send(PlayerCommand::SettingsChanged);
    let commands = rig.port.commands();
    assert!(
        commands
            .iter()
            .any(|command| matches!(command, EngineCommand::SetEq { key, .. } if key == "a"))
    );
    assert!(commands.iter().any(
        |command| matches!(command, EngineCommand::SetGain { key, gain_db: -1.0 } if key == "a")
    ));
    assert_eq!(volume_commands(&commands).last(), Some(&1.0));
}

#[test]
fn output_loss_pauses_without_dropping_the_song() {
    let mut rig = rig();
    rig.set_library(songs(&["a", "b"]));
    rig.play(&["a", "b"], 0);
    rig.state_event(12_000, true);
    let position = rig.state().position_ms;
    assert!(rig.state().playing);
    rig.port.clear_commands();

    let reason = "the output device was disconnected";
    rig.port.emit(EngineEvent::OutputLost {
        reason: reason.to_owned(),
    });
    let event = rig.port.events().try_recv().unwrap();
    rig.core.handle_engine_event(&*rig.port, event);

    let state = rig.state();
    assert!(!state.playing);
    assert_eq!(state.position_ms, position);
    assert_eq!(state.current_key.as_deref(), Some("a"));
    assert_eq!(state.keys, ["a", "b"]);
    assert_eq!(state.error.as_deref(), Some(reason));
    assert!(rig.port.commands().contains(&EngineCommand::Pause));
    let events: Vec<_> = rig.events.try_iter().collect();
    assert!(events.contains(&PlayerEvent::PlaybackChanged { playing: false }));
    assert!(events.contains(&PlayerEvent::Error(reason.to_owned())));
}
