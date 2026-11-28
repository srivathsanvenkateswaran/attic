//! The control thread: queue commands in, engine commands out, a snapshot published for the UI.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use attic_audio::{
    AudioEffect, EffectParam, Engine, EngineCommand, EngineEvent, EngineState, NextSong,
    SongSource, TransitionPlan,
    engine::FadeCurve,
    eq::{BAND_COUNT, EqualiserEffect},
    levelling::{LevelTrack, LevellingEffect, album_run_follows},
    transitions::{self, TransitionMode as AudioTransitionMode},
};
#[cfg(target_os = "windows")]
use std::sync::OnceLock;

use attic_core::{
    listen_tracker::{Listen, ListenTracker, REMOVED, SKIPPED},
    models::{Library, Track},
    open_with::ExternalTrack,
    queue_order::{self, is_external},
    records::{ListeningEvent, SavedQueue, SongTransitions},
    sleep_timer::{SleepChoice, SleepTimer, SleepTimerStatus, Step as SleepStep},
    smoothed_position::SmoothedPosition,
};
use attic_platform::media_controls::{
    MediaCommand, MediaControls, PlaybackState, SeekDirection, TrackMetadata,
};
use attic_store::{Store, settings::TransitionMode as StoreTransitionMode};
use crossbeam_channel::{Receiver, Sender, select, tick, unbounded};
use log::warn;
use parking_lot::{Mutex, RwLock};
use rand::{SeedableRng, rngs::StdRng};

use super::{Queue, RepeatMode, queue::Previous};

/// Ten songs up next in a radio queue, as Android's `RADIO_UP_NEXT`.
pub const RADIO_UP_NEXT: usize = 10;

/// How often the control thread wakes for saves, the sleep timer and radio top-ups.
const TICK: Duration = Duration::from_millis(100);
const SAVE_INTERVAL: Duration = Duration::from_secs(15);
const MEDIA_SEEK_MS: i64 = 10_000;

/// Resolves the equaliser curve for one song. `None` means flat; the player sends the gains to the
/// engine, and asks this again when the setting changes.
pub type CurveSource = Arc<dyn Fn(&Track) -> Option<Vec<f32>> + Send + Sync>;

/// Resolves the levelling gain in dB for one song. The boolean says whether this song runs on from,
/// or into, the next track of the same album played in order.
pub type GainSource = Arc<dyn Fn(&Track, bool) -> f32 + Send + Sync>;

/// Which equaliser badge the Now Playing header shows for the song playing.
pub type EqScopeSource = Arc<dyn Fn(&Track) -> EqPill + Send + Sync>;

/// A cached cover file for the system's Now Playing panel.
pub type CoverPath = Arc<dyn Fn(&Track) -> Option<PathBuf> + Send + Sync>;

/// What starts a radio session. Genre and mood carry the collection radio chooses a seed from;
/// an ordinary song already has its seed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RadioSeed {
    Song {
        key: String,
        name: String,
    },
    Genre {
        key: String,
        name: String,
        keys: Vec<String>,
    },
    Mood {
        key: String,
        name: String,
        keys: Vec<String>,
    },
}

impl RadioSeed {
    /// The seed song, or the genre or mood's own key. Radio picks the song to play from `keys`.
    pub fn key(&self) -> &str {
        match self {
            Self::Song { key, .. } | Self::Genre { key, .. } | Self::Mood { key, .. } => key,
        }
    }

    /// The name radio plays under when the feed declines to choose one.
    pub fn title(&self) -> &str {
        match self {
            Self::Song { name, .. } | Self::Genre { name, .. } | Self::Mood { name, .. } => name,
        }
    }
}

/// The opening song and the context chosen by the radio feed, as Android's `startFromGenre` and
/// `startFromMood` hand back to the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioStart {
    pub seed_key: String,
    pub context: String,
}

/// The radio service the player asks for songs. `start` returns the context name to show, or `None`
/// when the feed cannot open a session. The remaining methods mirror `RadioController`: a skipped
/// song is "less like this", a played one is "heard", and a cross pick is marked in the log.
///
/// The defaults let a feed implement only what the player needs; `radio.rs` supplies the real ones.
pub trait RadioFeed: Send + Sync {
    /// Opens a session. Returns the song to play first and the name its queue plays under.
    fn start(&self, seed: RadioSeed) -> Option<RadioStart>;
    /// Up to `n` new keys, leaving out everything in `exclude`.
    fn next(&self, n: usize, exclude: &[String]) -> Vec<String>;
    /// Smart shuffle's picks for a collection, computed away from the UI thread.
    fn smart_picks(&self, _collection: Vec<String>, _count: usize) -> Vec<String> {
        Vec::new()
    }
    /// A song was heard. Called for every key already in the queue before a top-up.
    fn played(&self, key: &str);
    /// A song was skipped or removed: "less like this".
    fn skipped(&self, key: &str);
    /// Ends the session.
    fn stop(&self);
    /// Whether this song came from a cross-artist pick, for the listening log.
    fn is_cross_pick(&self, _key: &str) -> bool {
        false
    }
    /// Reopens a saved session at launch.
    fn resume(&self, _seed: &str, _context: &str) {}
    /// Takes over on the last song of an ordinary queue, returning the new context name.
    fn continue_from(&self, _key: &str, _context: Option<&str>) -> Option<String> {
        None
    }
}

/// Everything the app hands to the player. The closures run on the control or audio thread, so
/// they must be cheap and safe to share; the radio feed may do slower work in `next`.
#[derive(Clone)]
pub struct PlayerSources {
    pub curve: CurveSource,
    pub gain: GainSource,
    pub eq_scope: EqScopeSource,
    pub cover: CoverPath,
    pub radio: Option<Arc<dyn RadioFeed>>,
}

/// Which equaliser badge the Now Playing header shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EqPill {
    #[default]
    None,
    Song,
    Album,
    Default,
}

/// Everything a screen reads each frame. The snapshot is replaced, never edited in place.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerState {
    pub keys: Vec<String>,
    pub current_index: Option<usize>,
    pub current_key: Option<String>,
    pub next_key: Option<String>,
    pub playing: bool,
    /// The position as it is now, carried forward between the engine's 100 ms reports.
    pub position_ms: i64,
    pub duration_ms: i64,
    /// The pre-shuffle order, empty while shuffle is off.
    pub base_order: Vec<String>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub context_name: Option<String>,
    pub radio_on: bool,
    pub smart_shuffle_on: bool,
    pub smart_picks: Vec<String>,
    pub sleep: SleepTimerStatus,
    /// The planned hand-off from the current song, when one exists.
    pub transition: Option<TransitionInfo>,
    /// Where a Smart transition starts, for the seek bar's dot.
    pub transition_at_ms: Option<i64>,
    pub in_transition: bool,
    pub eq_pill: EqPill,
    /// The user's volume, before the sleep timer's fade.
    pub volume: f32,
    pub error: Option<String>,
    /// Changes when the player seeks, so the system's position is republished once.
    pub seek_generation: u64,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            current_index: None,
            current_key: None,
            next_key: None,
            playing: false,
            position_ms: 0,
            duration_ms: 0,
            base_order: Vec::new(),
            shuffle: false,
            repeat: RepeatMode::Off,
            context_name: None,
            radio_on: false,
            smart_shuffle_on: false,
            smart_picks: Vec::new(),
            sleep: SleepTimerStatus::default(),
            transition: None,
            transition_at_ms: None,
            in_transition: false,
            eq_pill: EqPill::None,
            volume: 1.0,
            error: None,
            seek_generation: 0,
        }
    }
}

/// What a screen can ask the player to do. Every command is applied on the control thread.
#[derive(Debug, Clone)]
pub enum PlayerCommand {
    /// Replaces the queue with `keys`, starting at `start_index` and `position_ms`. With
    /// `shuffle` set, the current song stays first and the rest is reordered.
    Play {
        keys: Vec<String>,
        start_index: usize,
        context_name: Option<String>,
        position_ms: i64,
        shuffle: Option<bool>,
    },
    /// Plays a file opened from outside the library as a one-off, as Android's `playExternal`.
    PlayExternal {
        key: String,
    },
    /// Inserts songs directly after the one playing.
    PlayNext {
        keys: Vec<String>,
    },
    /// Adds songs at the end of the queue.
    AddToQueue {
        keys: Vec<String>,
    },
    RemoveAt {
        index: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
    /// Keeps the song playing and drops the rest, stopping radio with it.
    ClearUpNext,
    /// Jumps to a song and starts it playing.
    JumpTo {
        index: usize,
    },
    /// Changes song without changing play/pause.
    SkipTo {
        index: usize,
    },
    Next,
    Previous,
    SeekTo {
        position_ms: i64,
    },
    SeekBy {
        delta_ms: i64,
    },
    PlayPause,
    /// Starts playback of the queue that is loaded, at its current position.
    Resume,
    Pause,
    /// Pauses and keeps the position.
    Stop,
    SetShuffle(bool),
    ToggleShuffle,
    SetRepeat(RepeatMode),
    CycleRepeat,
    /// Sets and persists the user's volume, before the sleep timer's fade.
    SetVolume(f32),
    SetLibrary(Arc<Library>),
    /// Lays a collection out with radio's picks one in three.
    StartSmartShuffle {
        base_keys: Vec<String>,
        context_name: String,
        keep_current: bool,
    },
    StopSmartShuffle,
    /// Opens a radio session and plays the song the feed chose. Radio fills the rest.
    StartRadio {
        seed: RadioSeed,
    },
    StopRadio,
    SetSleepTimer(SleepChoice),
    /// Re-reads transitions, equaliser, levelling, volume and autoplay from the store.
    SettingsChanged,
    /// Requests from the system tray or MPRIS that belong to the app window.
    Raise,
    Quit,
    OpenUri(String),
}

/// The transition currently in progress, for the UI's indicator.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionInfo {
    pub from_key: String,
    pub to_key: String,
    pub plan: TransitionPlan,
    /// True for a Smart plan, which is the one marked on the seek bar.
    pub smart: bool,
}

/// Things that happen once rather than being part of the snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    TrackChanged {
        key: String,
        index: usize,
    },
    PlaybackChanged {
        playing: bool,
    },
    Seeked {
        position_ms: i64,
    },
    QueueChanged,
    SleepTimer(SleepTimerStatus),
    /// A message from a radio action, shown once as a snackbar.
    Notice(String),
    RadioChanged {
        on: bool,
        context_name: Option<String>,
    },
    EqualiserChanged(EqPill),
    Error(String),
    Raise,
    Quit,
    OpenUri(String),
}

/// A cheap, cloneable handle to the player thread.
#[derive(Clone)]
pub struct Player {
    commands: Sender<PlayerCommand>,
    state: Arc<RwLock<PlayerState>>,
    events: Arc<Receiver<PlayerEvent>>,
    library: Arc<RwLock<Option<Arc<Library>>>>,
    sources: PlayerSources,
    pump: Arc<Mutex<PumpState>>,
}

#[derive(Default)]
struct PumpState {
    key: Option<String>,
    duration_ms: i64,
    playing: Option<PlaybackState>,
    seek_generation: u64,
}

impl Player {
    /// Starts the audio engine and the player's control thread. The library arrives later through
    /// [`PlayerCommand::SetLibrary`], which also restores the saved queue.
    pub fn new(store: Store, sources: PlayerSources) -> Self {
        let (commands, command_rx) = unbounded();
        let (event_tx, events) = unbounded();
        let state = Arc::new(RwLock::new(PlayerState::default()));
        let library = Arc::new(RwLock::new(None));

        let settings = Settings::read(&store);
        let factory: attic_audio::engine::EffectFactory = Arc::new(|song: &SongSource| {
            let mut effects: Vec<Box<dyn AudioEffect>> = Vec::with_capacity(2);
            let mut eq = EqualiserEffect::new();
            if let Some(gains) = &song.eq_gains_db {
                eq.set_param(&EffectParam::EqGains(Some(gains.clone())));
            }
            effects.push(Box::new(eq));
            effects.push(Box::new(LevellingEffect::new(song.gain_db)));
            effects
        });
        let engine = Engine::start_with(factory);
        let curve: FadeCurve = Arc::new(|progress: f32| {
            (
                transitions::outgoing_gain(progress),
                transitions::incoming_gain(progress),
            )
        });
        engine.set_fade_curve(curve);
        engine.send(EngineCommand::SetVolume(settings.volume));

        let mut core = PlayerCore::new(
            store,
            sources.clone(),
            event_tx,
            state.clone(),
            library.clone(),
        );
        if let Err(err) = thread::Builder::new()
            .name("attic-player".to_owned())
            .spawn(move || core.run(command_rx, &engine))
        {
            warn!("cannot start the player thread: {err}");
        }
        // A failed spawn leaves the handle harmless: commands queue up and nothing consumes them.
        Self {
            commands,
            state,
            events: Arc::new(events),
            library,
            sources,
            pump: Arc::new(Mutex::new(PumpState::default())),
        }
    }

    /// Sends a command. Never blocks on the player thread.
    pub fn send(&self, command: PlayerCommand) {
        let _ = self.commands.send(command);
    }

    /// The latest snapshot, read without waiting for the control thread.
    pub fn state(&self) -> PlayerState {
        self.state.read().clone()
    }

    /// The event channel. One reader owns it, as with the engine's events.
    pub fn events(&self) -> &Receiver<PlayerEvent> {
        &self.events
    }

    /// Drains media-key commands, publishes changes and seeks to the system. `MediaControls` is
    /// kept on the main thread, where macOS registers its handlers; the player never takes it.
    pub fn pump_media_controls(&self, controls: &mut MediaControls) {
        while let Some(command) = controls.try_recv_command() {
            match command {
                MediaCommand::Play => self.send(PlayerCommand::Resume),
                MediaCommand::Pause => self.send(PlayerCommand::Pause),
                MediaCommand::Toggle => self.send(PlayerCommand::PlayPause),
                MediaCommand::Next => self.send(PlayerCommand::Next),
                MediaCommand::Previous => self.send(PlayerCommand::Previous),
                MediaCommand::Stop => self.send(PlayerCommand::Stop),
                MediaCommand::Seek(direction) => self.send(PlayerCommand::SeekBy {
                    delta_ms: direction_ms(direction) * MEDIA_SEEK_MS,
                }),
                MediaCommand::SeekBy { direction, offset } => {
                    let ms = i64::try_from(offset.as_millis()).unwrap_or(i64::MAX);
                    self.send(PlayerCommand::SeekBy {
                        delta_ms: direction_ms(direction) * ms.min(i64::MAX / 2),
                    });
                }
                MediaCommand::SetPosition(position) => self.send(PlayerCommand::SeekTo {
                    position_ms: i64::try_from(position.as_millis()).unwrap_or(i64::MAX),
                }),
                MediaCommand::SetVolume(volume) => {
                    self.send(PlayerCommand::SetVolume(volume.clamp(0.0, 1.0) as f32));
                }
                MediaCommand::SetShuffle(enabled) => self.send(PlayerCommand::SetShuffle(enabled)),
                MediaCommand::Raise => self.send(PlayerCommand::Raise),
                MediaCommand::Quit => self.send(PlayerCommand::Quit),
                MediaCommand::OpenUri(uri) => self.send(PlayerCommand::OpenUri(uri)),
                _ => {}
            }
        }

        let snapshot = self.state();
        let track = snapshot
            .current_key
            .as_deref()
            .and_then(|key| resolve_key(key, self.library.read().as_ref()));
        let title = track
            .as_ref()
            .map(|track| track.title.clone())
            .unwrap_or_else(|| "Audio file".to_owned());
        let artist = track
            .as_ref()
            .map(|track| track.artist.clone())
            .filter(|s| !s.is_empty());
        let album = track
            .as_ref()
            .and_then(|track| track.album.clone())
            .filter(|s| !s.is_empty());
        let duration =
            (snapshot.duration_ms > 0).then(|| Duration::from_millis(snapshot.duration_ms as u64));
        let cover = track.as_ref().and_then(|track| (self.sources.cover)(track));
        let fields = now_playing_fields(
            &title,
            artist.as_deref(),
            album.as_deref(),
            cover.as_deref(),
            placeholder_cover(),
            cfg!(target_os = "windows"),
        );

        let mut pump = self.pump.lock();
        if pump.key != snapshot.current_key || pump.duration_ms != snapshot.duration_ms {
            let metadata = TrackMetadata {
                title: Some(fields.title),
                artist: fields.artist,
                album: fields.album,
                duration,
                cover: fields.cover,
            };
            if let Err(err) = controls.set_metadata(metadata) {
                warn!("cannot publish Now Playing metadata: {err}");
            }
            pump.key = snapshot.current_key.clone();
            pump.duration_ms = snapshot.duration_ms;
        }
        let wanted = if snapshot.current_key.is_none() {
            PlaybackState::Stopped
        } else if snapshot.playing {
            PlaybackState::Playing
        } else {
            PlaybackState::Paused
        };
        if pump.playing != Some(wanted) {
            if let Err(err) = controls.set_state(wanted) {
                warn!("cannot publish playback state: {err}");
            }
            pump.playing = Some(wanted);
        }
        if pump.seek_generation != snapshot.seek_generation {
            if let Err(err) =
                controls.set_position(Duration::from_millis(snapshot.position_ms.max(0) as u64))
            {
                warn!("cannot publish the seek position: {err}");
            }
            pump.seek_generation = snapshot.seek_generation;
        }
    }
}

/// The fields sent to the system Now Playing panel. On Windows all of them are sent: souvlaki only
/// overwrites fields that are `Some`, so leaving one out keeps the previous song's value in the
/// flyout.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct NowPlayingFields<'a> {
    pub(super) title: &'a str,
    pub(super) artist: Option<&'a str>,
    pub(super) album: Option<&'a str>,
    pub(super) cover: Option<&'a Path>,
}

/// Chooses the metadata fields for one song. The `windows` flag carries the decision as data so it
/// can be checked on every development machine.
pub(super) fn now_playing_fields<'a>(
    title: &'a str,
    artist: Option<&'a str>,
    album: Option<&'a str>,
    cover: Option<&'a Path>,
    placeholder: Option<&'a Path>,
    windows: bool,
) -> NowPlayingFields<'a> {
    let artist = artist.filter(|value| !value.is_empty());
    let album = album.filter(|value| !value.is_empty());
    if windows {
        NowPlayingFields {
            title,
            artist: Some(artist.unwrap_or("")),
            album: Some(album.unwrap_or("")),
            cover: cover.or(placeholder),
        }
    } else {
        NowPlayingFields {
            title,
            artist,
            album,
            cover,
        }
    }
}

/// The app icon, written once into the cache folder so souvlaki can pass it to SMTC as a file URL.
#[cfg(target_os = "windows")]
fn placeholder_cover() -> Option<&'static Path> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        let dir = attic_platform::paths::cache_dir().ok()?;
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("attic-media-cover.png");
        std::fs::write(
            &path,
            include_bytes!("../../../../../packaging/macos/Attic1024.png"),
        )
        .ok()?;
        Some(path)
    })
    .as_deref()
}

#[cfg(not(target_os = "windows"))]
fn placeholder_cover() -> Option<&'static Path> {
    None
}

fn direction_ms(direction: SeekDirection) -> i64 {
    match direction {
        SeekDirection::Forward => 1,
        SeekDirection::Backward => -1,
    }
}

impl PlayerCommand {
    fn is_media_request(&self) -> bool {
        matches!(self, Self::Raise | Self::Quit | Self::OpenUri(_))
    }
}

/// The seam to the audio engine. Tests drive the same control thread with a fake port.
pub(super) trait EnginePort: Send + Sync {
    fn send(&self, command: EngineCommand);
    fn set_fade_curve(&self, curve: FadeCurve);
    fn events(&self) -> &Receiver<EngineEvent>;
    fn state(&self) -> EngineState;
}

impl EnginePort for Engine {
    fn send(&self, command: EngineCommand) {
        Engine::send(self, command);
    }

    fn set_fade_curve(&self, curve: FadeCurve) {
        Engine::set_fade_curve(self, curve);
    }

    fn events(&self) -> &Receiver<EngineEvent> {
        Engine::events(self)
    }

    fn state(&self) -> EngineState {
        Engine::state(self)
    }
}

#[derive(Debug, Clone, Copy)]
struct Settings {
    mode: AudioTransitionMode,
    seconds: i32,
    volume: f32,
    equaliser_on: bool,
    levelling_on: bool,
    autoplay: bool,
}

impl Settings {
    fn read(store: &Store) -> Self {
        let transitions = store
            .transition_setting()
            .unwrap_or_else(|_| attic_store::settings::TransitionSetting::new_install());
        let mode = match transitions.mode {
            StoreTransitionMode::Off => AudioTransitionMode::Off,
            StoreTransitionMode::Crossfade => AudioTransitionMode::Crossfade,
            StoreTransitionMode::Smart => AudioTransitionMode::Smart,
        };
        Self {
            mode,
            seconds: transitions.seconds,
            volume: store.volume().unwrap_or(1.0) as f32,
            equaliser_on: store.equaliser_on().unwrap_or(false),
            levelling_on: store.volume_levelling().unwrap_or(true),
            autoplay: store.autoplay().unwrap_or(true),
        }
    }
}

/// The player thread. It owns the queue, the listen tracker and the sleep timer. `port` is passed
/// in so the thread can be driven offline in tests without an audio device.
pub(super) struct PlayerCore {
    store: Store,
    sources: PlayerSources,
    events: Sender<PlayerEvent>,
    snapshot: Arc<RwLock<PlayerState>>,
    library: Arc<RwLock<Option<Arc<Library>>>>,
    queue: Queue,
    listens: ListenTracker,
    sleep: SleepTimer,
    settings: Settings,
    transitions: HashMap<String, SongTransitions>,
    engine_state: EngineState,
    smoothed: SmoothedPosition,
    clock: Instant,
    clock_override: Option<i64>,
    wall_override: Option<i64>,
    next_sleep_check: Option<Instant>,
    last_save: Instant,
    last_recorded: Option<String>,
    last_playing: bool,
    radio_on: bool,
    radio_context: Option<String>,
    restore_pending: bool,
    seek_generation: u64,
    error: Option<String>,
}

impl PlayerCore {
    pub(super) fn new(
        store: Store,
        sources: PlayerSources,
        events: Sender<PlayerEvent>,
        snapshot: Arc<RwLock<PlayerState>>,
        library: Arc<RwLock<Option<Arc<Library>>>>,
    ) -> Self {
        let settings = Settings::read(&store);
        let transitions = store
            .transitions(attic_analysis::transition_meter::TRANSITIONS_VERSION)
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.track_key.clone(), row))
            .collect();
        let restore_pending = store.saved_queue().ok().flatten().is_some();
        Self {
            store,
            sources,
            events,
            snapshot,
            library,
            queue: Queue::new(),
            listens: ListenTracker::new(),
            sleep: SleepTimer::new(),
            settings,
            transitions,
            engine_state: EngineState::default(),
            smoothed: SmoothedPosition::new(),
            clock: Instant::now(),
            clock_override: None,
            wall_override: None,
            next_sleep_check: None,
            last_save: Instant::now(),
            last_recorded: None,
            last_playing: false,
            radio_on: false,
            radio_context: None,
            restore_pending,
            seek_generation: 0,
            error: None,
        }
    }

    /// Fixes both clocks for the offline tests; neither affects production code.
    #[cfg(test)]
    pub(super) fn set_test_clocks(&mut self, elapsed_ms: i64, wall_ms: i64) {
        self.clock_override = Some(elapsed_ms);
        self.wall_override = Some(wall_ms);
    }

    fn run(&mut self, commands: Receiver<PlayerCommand>, port: &dyn EnginePort) {
        let engine_events = port.events();
        let ticker = tick(TICK);
        loop {
            select! {
                recv(commands) -> message => match message {
                    Ok(command) => self.handle_command(port, command),
                    Err(_) => break,
                },
                recv(engine_events) -> message => match message {
                    Ok(event) => self.handle_engine_event(port, event),
                    Err(_) => break,
                },
                recv(ticker) -> _ => self.tick(port),
            }
        }
    }

    /// Monotonic milliseconds, for the sleep timer and position smoothing.
    fn clock_ms(&self) -> i64 {
        self.clock_override
            .unwrap_or_else(|| self.clock.elapsed().as_millis().min(i64::MAX as u128) as i64)
    }

    /// Wall-clock milliseconds, for history and the listening log.
    fn wall_ms(&self) -> i64 {
        self.wall_override.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_millis().min(i64::MAX as u128) as i64)
                .unwrap_or(0)
        })
    }

    fn rng(&self) -> StdRng {
        let seed = (self.clock_ms() as u64)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(self.wall_ms() as u64);
        StdRng::seed_from_u64(seed)
    }

    fn library(&self) -> Option<Arc<Library>> {
        self.library.read().clone()
    }

    /// A library track, or a synthetic one for a file opened from another app. The key of an
    /// external track carries the path, so it can be rebuilt without the OS's URI grant.
    fn resolve(&self, key: &str) -> Option<Track> {
        if is_external(key) {
            let uri = ExternalTrack::uri_of(key)?;
            let path = PathBuf::from(uri);
            let title = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Audio file".to_owned());
            return Some(Track {
                key: key.to_owned(),
                media_id: -1,
                title,
                artist: String::new(),
                artist_keys: Vec::new(),
                album: None,
                album_key: None,
                folder: None,
                track_number: None,
                duration_ms: 0,
                year: None,
                date_added_sec: 0,
                genre: None,
                composer: None,
                path,
            });
        }
        self.library()
            .and_then(|library| library.track(key).cloned())
    }

    fn current_track(&self) -> Option<Track> {
        self.queue.current_key().and_then(|key| self.resolve(key))
    }

    fn next_key(&self) -> Option<String> {
        if self.queue.repeat() == RepeatMode::One {
            self.queue.current_key().map(str::to_owned)
        } else {
            self.queue.next_key().map(str::to_owned)
        }
    }

    fn level_track(&self, key: &str) -> Option<LevelTrack> {
        self.resolve(key).map(|track| LevelTrack {
            key: track.key,
            album_key: track.album_key,
            track_number: track.track_number,
        })
    }

    /// Whether the current song runs from or into the next track of one album in order. Keeps an
    /// album run gapless and levels it from one album gain.
    fn album_run(&self) -> bool {
        let index = self.queue.current_index().unwrap_or(0);
        let before = index
            .checked_sub(1)
            .and_then(|i| self.queue.key_at(i))
            .and_then(|key| self.level_track(key));
        let current = self
            .queue
            .current_key()
            .and_then(|key| self.level_track(key));
        let after = self
            .queue
            .keys()
            .get(index + 1)
            .and_then(|key| self.level_track(key));
        album_run_follows(before.as_ref(), current.as_ref())
            || album_run_follows(current.as_ref(), after.as_ref())
    }

    /// The equaliser gains for a song already resolved from the library.
    fn eq_gains(&self, track: &Track) -> Option<Vec<f32>> {
        if !self.settings.equaliser_on || is_external(&track.key) {
            return None;
        }
        let gains = (self.sources.curve)(track)?;
        let gains = if gains.len() == BAND_COUNT {
            gains
        } else {
            return None;
        };
        (gains.iter().any(|gain| *gain != 0.0)).then_some(gains)
    }

    fn gain_db(&self, track: &Track) -> f32 {
        if !self.settings.levelling_on || is_external(&track.key) {
            return 0.0;
        }
        (self.sources.gain)(track, self.album_run())
    }

    fn eq_pill(&self, track: &Track) -> EqPill {
        if !self.settings.equaliser_on || is_external(&track.key) {
            EqPill::None
        } else {
            (self.sources.eq_scope)(track)
        }
    }

    fn song_source(&self, key: &str) -> Option<SongSource> {
        let track = self.resolve(key)?;
        Some(SongSource {
            key: key.to_owned(),
            path: track.path.clone(),
            duration_ms: track.duration_ms,
            gain_db: self.gain_db(&track),
            eq_gains_db: self.eq_gains(&track),
        })
    }

    /// Hands the engine the current song and plans the one after it.
    fn load_current(&mut self, port: &dyn EnginePort, position_ms: i64, play: bool) {
        let position = position_ms.max(0);
        for _ in 0..self.queue.len().saturating_add(1) {
            let Some(key) = self.queue.current_key().map(str::to_owned) else {
                port.send(EngineCommand::Stop);
                self.engine_state = EngineState::default();
                self.smoothed.reset();
                self.publish();
                return;
            };
            if let Some(song) = self.song_source(&key) {
                self.finish_listen(false);
                port.send(EngineCommand::Load {
                    song,
                    start_ms: position,
                    play,
                });
                self.engine_state.position_ms = position;
                self.engine_state.playing = play;
                self.smoothed.reset();
                self.listens
                    .start(key.clone(), self.current_duration(), self.wall_ms());
                self.listens.playing(play, self.wall_ms());
                self.record_play_if_new(play);
                self.plan(port);
                self.publish();
                self.emit(PlayerEvent::TrackChanged {
                    key,
                    index: self.queue.current_index().unwrap_or(0),
                });
                return;
            }
            // A song that left the library is skipped rather than left in the queue.
            let index = self.queue.current_index().unwrap_or(0);
            self.queue.remove(index);
        }
        port.send(EngineCommand::Stop);
        self.publish();
    }

    fn current_duration(&self) -> i64 {
        self.current_track().map_or(0, |track| track.duration_ms)
    }

    /// Builds the next voice and its transition. Re-run after any queue, repeat or setting change.
    fn plan(&mut self, port: &dyn EnginePort) {
        let current_key = self.queue.current_key().map(str::to_owned);
        let next_key = self.next_key();
        let current = current_key.as_deref();
        let next = next_key.as_deref();
        let current_level = current.and_then(|key| self.level_track(key));
        let next_level = next.and_then(|key| self.level_track(key));
        let duration = current_level
            .as_ref()
            .map_or(0, |_| self.current_duration());
        let next_duration = next
            .and_then(|key| self.resolve(key))
            .map(|track| track.duration_ms);
        let outgoing = current.and_then(|key| self.transitions.get(key));
        let incoming = next.and_then(|key| self.transitions.get(key));
        let transition = transitions::plan_detail(
            self.settings.mode,
            self.settings.seconds,
            current_level.as_ref(),
            next_level.as_ref(),
            duration,
            next_duration,
            self.queue.repeat() == RepeatMode::One,
            self.sleep.choice() == SleepChoice::EndOfSong,
            outgoing,
            incoming,
        );
        let next_song = next_key.as_deref().and_then(|key| self.song_source(key));
        port.send(EngineCommand::SetNext(next_song.map(|song| NextSong {
            song,
            transition: transition.as_ref().map(|plan| plan.to_plan()),
        })));
        let smart_plan = transition
            .as_ref()
            .filter(|plan| plan.kind == transitions::Kind::Smart);
        let mark = smart_plan.map(|plan| (current_key.clone(), plan.fade_start_ms));
        let info = match (transition.as_ref(), &current_key, &next_key) {
            (Some(transition), Some(from), Some(to)) => Some(TransitionInfo {
                from_key: from.clone(),
                to_key: to.clone(),
                plan: transition.to_plan(),
                smart: smart_plan.is_some(),
            }),
            _ => None,
        };
        let mut state = self.snapshot.write();
        state.transition = info;
        state.transition_at_ms =
            mark.and_then(|(key, at)| (key == state.current_key).then_some(at));
    }

    /// Sends a change to the voice playing now, without reloading it.
    fn apply_effect_changes(&self, port: &dyn EnginePort) {
        let Some(key) = self.queue.current_key().map(str::to_owned) else {
            return;
        };
        let gains = self
            .current_track()
            .as_ref()
            .and_then(|track| self.eq_gains(track));
        let gain = self
            .current_track()
            .map_or(0.0, |track| self.gain_db(&track));
        port.send(EngineCommand::SetEq {
            key: key.clone(),
            gains_db: gains,
        });
        port.send(EngineCommand::SetGain { key, gain_db: gain });
    }

    /// Applies the user's volume multiplied by the sleep timer's fade.
    fn apply_volume(&self, port: &dyn EnginePort, factor: f32) {
        port.send(EngineCommand::SetVolume(
            (self.settings.volume * factor).clamp(0.0, 1.0),
        ));
    }

    fn after_queue_change(&mut self, port: &dyn EnginePort) {
        self.plan(port);
        self.save_queue();
        self.publish();
        self.emit(PlayerEvent::QueueChanged);
    }

    fn publish(&mut self) {
        let now = self.clock_ms();
        let position = self.smoothed.add(now, self.engine_state.position_ms.max(0));
        let mut state = self.snapshot.write();
        let transition = state.transition.clone();
        let transition_at_ms = state.transition_at_ms;
        *state = PlayerState {
            keys: self.queue.keys().to_vec(),
            current_index: self.queue.current_index(),
            current_key: self.queue.current_key().map(str::to_owned),
            next_key: self.next_key(),
            playing: self.engine_state.playing && self.queue.current_key().is_some(),
            position_ms: position,
            duration_ms: self.current_duration(),
            base_order: self.queue.base_order().unwrap_or_default().to_vec(),
            shuffle: self.queue.shuffle(),
            repeat: self.queue.repeat(),
            context_name: self.queue.context().map(str::to_owned),
            radio_on: self.radio_on,
            smart_shuffle_on: self.queue.smart_shuffle_on(),
            smart_picks: self.queue.smart_picks().iter().cloned().collect(),
            sleep: self.sleep.status(),
            in_transition: self.engine_state.in_transition,
            transition,
            transition_at_ms,
            eq_pill: self
                .current_track()
                .as_ref()
                .map_or(EqPill::None, |track| self.eq_pill(track)),
            volume: self.settings.volume,
            error: self.error.clone(),
            seek_generation: self.seek_generation,
        };
        let playing = state.playing;
        drop(state);
        if playing != self.last_playing {
            self.last_playing = playing;
            self.emit(PlayerEvent::PlaybackChanged { playing });
        }
    }

    fn emit(&self, event: PlayerEvent) {
        let _ = self.events.send(event);
    }

    pub(super) fn handle_command(&mut self, port: &dyn EnginePort, command: PlayerCommand) {
        if command.is_media_request() {
            match command {
                PlayerCommand::Raise => self.emit(PlayerEvent::Raise),
                PlayerCommand::Quit => self.emit(PlayerEvent::Quit),
                PlayerCommand::OpenUri(uri) => self.emit(PlayerEvent::OpenUri(uri)),
                _ => {}
            }
            return;
        }
        match command {
            PlayerCommand::Play {
                keys,
                start_index,
                context_name,
                position_ms,
                shuffle,
            } => {
                if keys.is_empty() {
                    return;
                }
                let shuffled = shuffle.unwrap_or(self.queue.shuffle());
                self.queue
                    .order_new(keys, start_index, shuffled, &mut self.rng());
                self.set_context(context_name);
                self.queue.set_radio_seed(None);
                self.load_current(port, position_ms, true);
                self.after_queue_change(port);
            }
            PlayerCommand::PlayExternal { key } => {
                if is_external(&key) && self.resolve(&key).is_some() {
                    if self.queue.current_key() == Some(key.as_str()) {
                        self.seek_to(port, 0);
                        port.send(EngineCommand::Play);
                    } else {
                        self.queue.play_next(vec![key.clone()]);
                        let index = self.queue.current_index().unwrap_or(0) + 1;
                        self.queue.set_current(index);
                        self.load_current(port, 0, true);
                        self.after_queue_change(port);
                    }
                }
            }
            PlayerCommand::PlayNext { keys } => {
                self.queue.play_next(keys);
                self.after_queue_change(port);
            }
            PlayerCommand::AddToQueue { keys } => {
                self.queue.add(keys);
                self.after_queue_change(port);
            }
            PlayerCommand::RemoveAt { index } => {
                let Some((key, was_playing)) = self.queue.remove(index) else {
                    return;
                };
                if was_playing {
                    if let Some(listen) = self.listens.finish(false, self.wall_ms()) {
                        self.write_listen(listen, Some(REMOVED));
                    }
                    self.load_current(port, 0, self.last_playing);
                } else if !is_external(&key) {
                    self.feed_skipped(&key);
                    if self.radio_on {
                        self.write_removed_zero(&key);
                    }
                }
                self.after_queue_change(port);
            }
            PlayerCommand::Move { from, to } => {
                if self.queue.move_item(from, to) {
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::ClearUpNext => {
                let removed = self.queue.clear_up_next();
                if self.radio_on {
                    self.stop_radio();
                }
                for key in &removed {
                    self.feed_skipped(key);
                }
                self.after_queue_change(port);
            }
            PlayerCommand::JumpTo { index } => {
                if index < self.queue.len() {
                    self.queue.set_current(index);
                    self.load_current(port, 0, true);
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::SkipTo { index } => {
                if index < self.queue.len() {
                    self.queue.set_current(index);
                    self.load_current(port, 0, self.engine_state.playing);
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::Next => {
                // With repeat one, Media3's Next restarts the same song.
                let index = self.queue.next_index().or_else(|| {
                    (self.queue.repeat() == RepeatMode::One)
                        .then(|| self.queue.current_index())
                        .flatten()
                });
                if let Some(index) = index {
                    self.queue.set_current(index);
                    self.load_current(port, 0, true);
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::Previous => {
                match self.queue.previous_index(self.engine_state.position_ms) {
                    Previous::Restart => {
                        self.seek_to(port, 0);
                        port.send(EngineCommand::Play);
                    }
                    Previous::Index(index) => {
                        self.queue.set_current(index);
                        self.load_current(port, 0, true);
                    }
                    Previous::None => {}
                }
            }
            PlayerCommand::SeekTo { position_ms } => self.seek_to(port, position_ms),
            PlayerCommand::SeekBy { delta_ms } => {
                let target = self
                    .engine_state
                    .position_ms
                    .saturating_add(delta_ms)
                    .max(0);
                self.seek_to(port, target);
            }
            PlayerCommand::PlayPause => {
                if self.engine_state.playing {
                    self.set_playing(port, false);
                } else {
                    self.set_playing(port, true);
                }
            }
            PlayerCommand::Resume => self.set_playing(port, true),
            PlayerCommand::Pause | PlayerCommand::Stop => self.set_playing(port, false),
            PlayerCommand::SetShuffle(enabled) => {
                if let Some(ordered) = self.queue.set_shuffle(enabled, &mut self.rng()) {
                    self.queue.set_items(ordered.items, ordered.start_index);
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::ToggleShuffle => {
                let enabled = !self.queue.shuffle();
                if let Some(ordered) = self.queue.set_shuffle(enabled, &mut self.rng()) {
                    self.queue.set_items(ordered.items, ordered.start_index);
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::SetRepeat(repeat) => {
                self.queue.set_repeat(repeat);
                self.after_queue_change(port);
            }
            PlayerCommand::CycleRepeat => {
                self.queue.cycle_repeat();
                self.after_queue_change(port);
            }
            PlayerCommand::SetVolume(volume) => {
                let volume = if volume.is_nan() {
                    1.0
                } else {
                    volume.clamp(0.0, 1.0)
                };
                self.settings.volume = volume;
                if let Err(err) = self.store.set_volume(volume as f64) {
                    warn!("cannot save the volume: {err}");
                }
                let factor = self.sleep_factor();
                self.apply_volume(port, factor);
                self.publish();
            }
            PlayerCommand::SetLibrary(library) => {
                let first = self.library().is_none();
                *self.library.write() = Some(library);
                if first && self.restore_pending {
                    self.restore_pending = false;
                    self.restore_saved(port);
                } else {
                    self.prune_missing(port);
                    self.plan(port);
                    self.publish();
                }
            }
            PlayerCommand::StartSmartShuffle {
                base_keys,
                context_name,
                keep_current,
            } => {
                let base: Vec<String> = base_keys
                    .into_iter()
                    .filter(|key| self.resolve(key).is_some())
                    .collect();
                if base.is_empty() {
                    return;
                }
                // The feed blocks on the radio worker, so picks are asked for here, not in a frame.
                let count = attic_core::smart_shuffle::pick_count(base.len());
                let picks: Vec<String> = self
                    .sources
                    .radio
                    .as_ref()
                    .map(|feed| feed.smart_picks(base.clone(), count))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|key| self.resolve(key).is_some())
                    .collect();
                if picks.is_empty() {
                    // Android says so and shuffles the collection without radio's picks.
                    self.set_context(Some(context_name));
                    self.queue.set_radio_seed(None);
                    if keep_current {
                        if self.queue.set_shuffle(true, &mut self.rng()).is_some() {
                            self.load_current(port, 0, true);
                        }
                    } else {
                        self.queue.order_new(base, 0, true, &mut self.rng());
                        self.load_current(port, 0, true);
                    }
                    self.after_queue_change(port);
                    self.emit(PlayerEvent::Notice(
                        attic_core::strings::MESSAGE_SMART_SHUFFLE_NOTHING.to_owned(),
                    ));
                    return;
                }
                let ordered = self
                    .queue
                    .start_smart(base, picks, keep_current, &mut self.rng());
                self.set_context(Some(context_name));
                if ordered.start_index != self.queue.current_index().unwrap_or(0)
                    || self.queue.current_key().is_none()
                {
                    self.load_current(port, 0, true);
                }
                self.after_queue_change(port);
            }
            PlayerCommand::StopSmartShuffle => {
                if self.queue.smart_shuffle_on() {
                    self.queue.stop_smart();
                    self.after_queue_change(port);
                }
            }
            PlayerCommand::StartRadio { seed } => {
                let Some(feed) = self.sources.radio.clone() else {
                    return;
                };
                let Some(opening) = feed.start(seed) else {
                    return;
                };
                if self.resolve(&opening.seed_key).is_none() {
                    feed.stop();
                    return;
                }
                self.set_context(Some(opening.context.clone()));
                self.queue.set_radio_seed(Some(opening.seed_key.clone()));
                self.queue
                    .order_new(vec![opening.seed_key], 0, false, &mut self.rng());
                self.radio_on = true;
                self.radio_context = Some(opening.context.clone());
                self.load_current(port, 0, true);
                self.after_queue_change(port);
                self.top_up_radio(port);
                self.emit(PlayerEvent::RadioChanged {
                    on: true,
                    context_name: Some(opening.context),
                });
            }
            PlayerCommand::StopRadio => {
                self.stop_radio();
                self.publish();
            }
            PlayerCommand::SetSleepTimer(choice) => {
                self.sleep.set(choice, self.clock_ms());
                self.next_sleep_check = Some(Instant::now());
                self.plan(port);
                self.emit(PlayerEvent::SleepTimer(self.sleep.status()));
                self.publish();
            }
            PlayerCommand::SettingsChanged => {
                self.settings = Settings::read(&self.store);
                self.transitions = self
                    .store
                    .transitions(attic_analysis::transition_meter::TRANSITIONS_VERSION)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|row| (row.track_key.clone(), row))
                    .collect();
                let pill = self
                    .current_track()
                    .as_ref()
                    .map_or(EqPill::None, |track| self.eq_pill(track));
                self.apply_effect_changes(port);
                self.apply_volume(port, self.sleep_factor());
                self.plan(port);
                self.publish();
                self.emit(PlayerEvent::EqualiserChanged(pill));
            }
            PlayerCommand::Raise | PlayerCommand::Quit | PlayerCommand::OpenUri(_) => {}
        }
    }

    fn set_context(&mut self, context: Option<String>) {
        if self.queue.context() != context.as_deref() && self.radio_on {
            self.stop_radio();
        }
        self.queue.set_context(context);
    }

    fn seek_to(&mut self, port: &dyn EnginePort, position_ms: i64) {
        let position = position_ms.max(0);
        port.send(EngineCommand::Seek(position));
        self.engine_state.position_ms = position;
        self.smoothed.reset();
        self.seek_generation = self.seek_generation.wrapping_add(1);
        self.publish();
        self.emit(PlayerEvent::Seeked {
            position_ms: position,
        });
    }

    fn set_playing(&mut self, port: &dyn EnginePort, playing: bool) {
        if !playing && self.engine_state.playing {
            self.finish_listen(false);
        }
        if playing && !self.engine_state.playing && self.sleep.resumed(self.clock_ms()) {
            self.end_sleep_timer(port);
        }
        port.send(if playing {
            EngineCommand::Play
        } else {
            EngineCommand::Pause
        });
        self.engine_state.playing = playing;
        self.listens.playing(playing, self.wall_ms());
        self.record_play_if_new(playing);
        if playing {
            self.plan(port);
        }
        self.publish();
    }

    pub(super) fn handle_engine_event(&mut self, port: &dyn EnginePort, event: EngineEvent) {
        match event {
            EngineEvent::State(state) => {
                let changed_track = state.key != self.engine_state.key;
                self.engine_state = state.clone();
                self.smoothed.add(self.clock_ms(), state.position_ms.max(0));
                self.listens.playing(state.playing, self.wall_ms());
                if state.playing {
                    self.record_play_if_new(true);
                    self.top_up_radio(port);
                }
                self.publish();
                if changed_track {
                    self.plan(port);
                }
            }
            EngineEvent::Advanced {
                from_key,
                to_key,
                listened_ms,
            } => {
                let _ = from_key;
                self.finish_listen(true);
                if let Some(feed) = &self.sources.radio {
                    feed.played(&to_key);
                }
                self.queue.advance_to(Some(&to_key));
                self.engine_state.key = Some(to_key.clone());
                self.engine_state.position_ms = listened_ms.max(0);
                self.smoothed.reset();
                self.listens
                    .start(to_key.clone(), self.current_duration(), self.wall_ms());
                self.listens
                    .playing(self.engine_state.playing, self.wall_ms());
                self.record_play_if_new(self.engine_state.playing);
                self.plan(port);
                self.publish();
                self.emit(PlayerEvent::TrackChanged {
                    key: to_key,
                    index: self.queue.current_index().unwrap_or(0),
                });
            }
            EngineEvent::Ended {
                key: _,
                listened_ms,
            } => {
                self.finish_listen(true);
                if self.sleep.song_ended() {
                    // Pause before replanning: the restored crossfade must not start the next song.
                    port.send(EngineCommand::Pause);
                    self.end_sleep_timer(port);
                    self.engine_state.playing = false;
                    self.publish();
                    return;
                }
                if let Some(index) = self.queue.next_index() {
                    self.queue.set_current(index);
                    self.load_current(port, 0, true);
                    self.after_queue_change(port);
                    return;
                }
                if self.settings.autoplay && !self.radio_on {
                    let current = self.queue.current_key().map(str::to_owned);
                    let context = self.queue.context().map(str::to_owned);
                    let name = current.as_deref().and_then(|key| {
                        self.sources
                            .radio
                            .as_ref()
                            .and_then(|feed| feed.continue_from(key, context.as_deref()))
                    });
                    if let Some(name) = name {
                        self.radio_on = true;
                        self.radio_context = Some(name.clone());
                        self.set_context(Some(name.clone()));
                        self.top_up_radio(port);
                        self.emit(PlayerEvent::RadioChanged {
                            on: true,
                            context_name: Some(name),
                        });
                        if let Some(index) = self.queue.next_index() {
                            self.queue.set_current(index);
                            self.load_current(port, 0, true);
                            self.after_queue_change(port);
                            return;
                        }
                    }
                }
                self.engine_state.playing = false;
                self.engine_state.position_ms = listened_ms.max(0);
                port.send(EngineCommand::Pause);
                self.publish();
            }
            EngineEvent::OutputLost { reason } => {
                // The engine has already stopped and kept the position. Treat it as a pause:
                // finish the listen, let the UI show the reason, and leave the queue alone.
                self.error = Some(reason.clone());
                self.set_playing(port, false);
                self.emit(PlayerEvent::Error(reason));
            }
            EngineEvent::Error { key, message } => {
                self.error = Some(message.clone());
                self.emit(PlayerEvent::Error(message));
                let Some(index) = self.queue.keys().iter().position(|item| item == &key) else {
                    return;
                };
                let was_playing = self.queue.current_index() == Some(index);
                if was_playing && let Some(listen) = self.listens.finish(false, self.wall_ms()) {
                    self.write_listen(listen, Some(REMOVED));
                }
                self.queue.remove(index);
                if was_playing {
                    self.load_current(port, 0, self.engine_state.playing);
                }
                self.after_queue_change(port);
            }
        }
    }

    pub(super) fn tick(&mut self, port: &dyn EnginePort) {
        let now = Instant::now();
        if self.next_sleep_check.is_some_and(|at| now >= at) {
            self.next_sleep_check = None;
            self.step_sleep_timer(port);
        }
        if self.engine_state.playing {
            self.top_up_radio(port);
            if now.duration_since(self.last_save) >= SAVE_INTERVAL {
                self.last_save = now;
                self.save_queue();
            }
        }
    }

    /// The sleep timer's factor on the user's volume, read without stepping the timer.
    fn sleep_factor(&self) -> f32 {
        use attic_core::sleep_timer::volume_for;
        let status = self.sleep.status();
        match status.choice {
            SleepChoice::EndOfSong => self.song_remaining_ms().map_or(1.0, volume_for),
            SleepChoice::Off => 1.0,
            _ => status
                .ends_at_elapsed_ms
                .map_or(1.0, |end| volume_for(end - self.clock_ms())),
        }
    }

    fn song_remaining_ms(&self) -> Option<i64> {
        let duration = self.current_duration();
        (duration > 0).then(|| (duration - self.engine_state.position_ms).max(0))
    }

    fn step_sleep_timer(&mut self, port: &dyn EnginePort) {
        let step = self.sleep.step(self.clock_ms(), self.song_remaining_ms());
        match step {
            SleepStep::Play {
                volume,
                next_check_ms,
            } => {
                self.apply_volume(port, volume);
                self.next_sleep_check =
                    Some(Instant::now() + Duration::from_millis(next_check_ms.max(0) as u64));
            }
            SleepStep::Pause => {
                port.send(EngineCommand::Pause);
                self.engine_state.playing = false;
                self.end_sleep_timer(port);
                self.publish();
            }
            SleepStep::Idle => {
                self.apply_volume(port, 1.0);
            }
        }
    }

    fn end_sleep_timer(&mut self, port: &dyn EnginePort) {
        self.next_sleep_check = None;
        self.apply_volume(port, 1.0);
        self.plan(port);
        self.emit(PlayerEvent::SleepTimer(self.sleep.status()));
    }

    /// Tells radio a song was skipped or removed. The feed ignores keys it doesn't know.
    fn feed_skipped(&self, key: &str) {
        if !is_external(key)
            && let Some(feed) = &self.sources.radio
        {
            feed.skipped(key);
        }
    }

    /// Keeps ten songs up next while a radio session is playing, as Android's `fillRadioQueue`.
    fn top_up_radio(&mut self, port: &dyn EnginePort) {
        let Some(feed) = self.sources.radio.clone() else {
            return;
        };
        if !self.radio_on || self.radio_context.is_none() || !self.engine_state.playing {
            return;
        }
        let current = self.queue.current_index().unwrap_or(0);
        let upcoming = self.queue.len().saturating_sub(current.saturating_add(1));
        if upcoming >= RADIO_UP_NEXT {
            return;
        }
        let in_queue: Vec<String> = self.queue.keys().to_vec();
        for key in &in_queue {
            feed.played(key);
        }
        let picks = feed.next(RADIO_UP_NEXT - upcoming, &in_queue);
        let mut added = false;
        for key in picks {
            if self.resolve(&key).is_some() && !in_queue.contains(&key) {
                self.queue.add(vec![key]);
                added = true;
            }
        }
        if added {
            self.after_queue_change(port);
        }
    }

    fn stop_radio(&mut self) {
        if let Some(feed) = &self.sources.radio {
            feed.stop();
        }
        self.radio_on = false;
        self.radio_context = None;
        self.queue.set_radio_seed(None);
        self.emit(PlayerEvent::RadioChanged {
            on: false,
            context_name: None,
        });
    }

    /// Android logs a removed up-next radio song as a listen of zero length, so "less like this"
    /// is recorded as a removal rather than as a play.
    fn write_removed_zero(&self, key: &str) {
        let event = ListeningEvent {
            id: 0,
            track_key: key.to_owned(),
            started_at: self.wall_ms(),
            listened_ms: 0,
            duration_ms: 0,
            outcome: REMOVED.to_owned(),
            context_name: self.queue.context().map(str::to_owned),
            radio_cross: self
                .sources
                .radio
                .as_ref()
                .is_some_and(|feed| feed.is_cross_pick(key)),
        };
        if let Err(err) = self.store.insert_event(&event) {
            warn!("cannot write the removal: {err}");
        }
    }

    fn finish_listen(&mut self, automatic: bool) {
        if let Some(listen) = self.listens.finish(automatic, self.wall_ms()) {
            self.write_listen(listen, None);
        }
    }

    fn write_listen(&self, listen: Listen, outcome_override: Option<&str>) {
        if is_external(&listen.key) {
            return;
        }
        let outcome = outcome_override.unwrap_or(&listen.outcome);
        if outcome == SKIPPED {
            self.feed_skipped(&listen.key);
        }
        let cross = self
            .sources
            .radio
            .as_ref()
            .is_some_and(|feed| feed.is_cross_pick(&listen.key));
        let event = ListeningEvent {
            id: 0,
            track_key: listen.key,
            started_at: listen.started_at,
            listened_ms: listen.listened_ms,
            duration_ms: listen.duration_ms,
            outcome: outcome.to_owned(),
            context_name: self.queue.context().map(str::to_owned),
            radio_cross: cross,
        };
        if let Err(err) = self.store.insert_event(&event) {
            warn!("cannot write the listening log: {err}");
        }
    }

    fn record_play_if_new(&mut self, playing: bool) {
        if !playing {
            return;
        }
        let Some(key) = self.queue.current_key().map(str::to_owned) else {
            return;
        };
        if is_external(&key) || self.last_recorded.as_deref() == Some(key.as_str()) {
            return;
        }
        self.last_recorded = Some(key.clone());
        if let Err(err) = self.store.record_play(&key, self.wall_ms()) {
            warn!("cannot record a play: {err}");
        }
    }

    fn save_queue(&self) {
        let index = self.queue.current_index().map_or(-1, |index| index as i32);
        let Some(saved) =
            queue_order::without_external(self.queue.keys(), index, self.engine_state.position_ms)
        else {
            return;
        };
        let base = self.queue.base_order().map(|base| {
            base.iter()
                .filter(|key| !is_external(key))
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        });
        let entity = SavedQueue {
            queue_keys: saved.keys.join("\n"),
            index: saved.index,
            position_ms: saved.position_ms,
            repeat_mode: self.queue.repeat().value(),
            shuffle: self.queue.shuffle(),
            base_keys: base,
            context_name: self.queue.context().map(str::to_owned),
            radio_seed: self.queue.radio_seed().map(str::to_owned),
        };
        if let Err(err) = self.store.save_queue(&entity) {
            warn!("cannot save the queue: {err}");
        }
    }

    /// Drops keys that are no longer in the library. External one-offs stay until they are played.
    fn prune_missing(&mut self, port: &dyn EnginePort) {
        let keep: Vec<String> = self
            .queue
            .keys()
            .iter()
            .filter(|key| is_external(key) || self.resolve(key).is_some())
            .cloned()
            .collect();
        if keep.len() == self.queue.len() {
            return;
        }
        let current = self.queue.current_key().map(str::to_owned);
        let index = current
            .as_deref()
            .and_then(|key| keep.iter().position(|item| item == key))
            .unwrap_or(0);
        self.queue.set_items(keep, index);
        self.load_current(port, 0, self.engine_state.playing);
        self.after_queue_change(port);
    }

    fn restore_saved(&mut self, port: &dyn EnginePort) {
        let Some(saved) = self.store.saved_queue().ok().flatten() else {
            return;
        };
        let raw: Vec<String> = saved
            .queue_keys
            .split('\n')
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect();
        let keys: Vec<String> = raw
            .iter()
            .filter(|key| self.resolve(key).is_some())
            .cloned()
            .collect();
        if keys.is_empty() {
            return;
        }
        let current = usize::try_from(saved.index)
            .ok()
            .and_then(|index| raw.get(index));
        let index = current
            .and_then(|key| keys.iter().position(|item| item == key))
            .unwrap_or(0);
        let position = if current.is_some_and(|key| keys.iter().any(|item| item == key)) {
            saved.position_ms.max(0)
        } else {
            0
        };
        let base: Vec<String> = saved
            .base_keys
            .as_deref()
            .unwrap_or_default()
            .split('\n')
            .filter(|key| !key.is_empty())
            .filter(|key| self.resolve(key).is_some())
            .map(str::to_owned)
            .collect();
        let picks: std::collections::HashSet<String> = keys
            .iter()
            .filter(|key| !base.contains(key))
            .cloned()
            .collect();
        self.queue.restore_saved(
            keys,
            index,
            saved.shuffle,
            (!base.is_empty()).then_some(base),
            picks,
            RepeatMode::of(saved.repeat_mode),
        );
        self.queue.set_context(saved.context_name.clone());
        self.queue.set_radio_seed(saved.radio_seed.clone());
        if let (Some(seed), Some(context)) =
            (saved.radio_seed.as_deref(), saved.context_name.as_deref())
            && let Some(feed) = &self.sources.radio
        {
            feed.resume(seed, context);
            self.radio_on = true;
            self.radio_context = Some(context.to_owned());
        }
        self.load_current(port, position, false);
        self.after_queue_change(port);
    }
}

/// Rebuilds the synthetic track for an external key, shared with the media-control pump.
fn resolve_key(key: &str, library: Option<&Arc<Library>>) -> Option<Track> {
    if is_external(key) {
        let uri = ExternalTrack::uri_of(key)?;
        let path = Path::new(uri);
        return Some(Track {
            key: key.to_owned(),
            media_id: -1,
            title: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Audio file".to_owned()),
            artist: String::new(),
            artist_keys: Vec::new(),
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 0,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: path.to_path_buf(),
        });
    }
    library.and_then(|library| library.track(key).cloned())
}
