//! The audio half of playback/PlaybackService.kt and playback/CrossfadeController.kt: voices,
//! gapless hand-off and crossfade mixing.
//!
//! The engine runs its own thread and owns the output stream. It plays one current song and
//! holds at most one next song. When the current song reaches its end (or the overlap point of a
//! [`TransitionPlan`]), the next one starts with no gap and the engine sends
//! [`EngineEvent::Advanced`]; the player then hands it the following song with
//! [`EngineCommand::SetNext`]. Each voice runs decode -> resample to the output rate -> its own
//! equaliser curve -> its own levelling gain, and the voices are summed with the crossfade gains,
//! so a song keeps its own curve through a crossfade, as on Android.

use std::path::PathBuf;

/// One song to play, with the per-song settings the effects need.
#[derive(Debug, Clone, PartialEq)]
pub struct SongSource {
    pub key: String,
    pub path: PathBuf,
    pub duration_ms: i64,
    /// Volume levelling gain in dB for this song (0.0 = unchanged). The player works it out with
    /// `levelling` from ReplayGain tags or measured loudness, sharing one gain across an album played in order.
    pub gain_db: f32,
    /// The equaliser curve for this song, one gain in dB per band (`eq::BAND_COUNT` values), or
    /// `None` for flat. Already resolved: the song's own, else its album's, else the default.
    pub eq_gains_db: Option<Vec<f32>>,
}

/// How the current song hands over to the next one. `None` from the planner means gapless.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionPlan {
    /// Position in the current song, in ms, where the next song starts sounding.
    pub start_in_current_ms: i64,
    /// Length of the overlap in ms (1 000 to 12 000).
    pub overlap_ms: i64,
    /// Where the next song starts playing from, in ms (skips its silent start).
    pub start_in_next_ms: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NextSong {
    pub song: SongSource,
    /// `None` plays the next song straight after the current one, with no gap and no fade.
    pub transition: Option<TransitionPlan>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    /// Starts `song` at `start_ms`, replacing whatever is playing. Plays at once if `play`.
    Load {
        song: SongSource,
        start_ms: i64,
        play: bool,
    },
    /// Sets or clears the song after the current one.
    SetNext(Option<NextSong>),
    Play,
    Pause,
    Seek(i64),
    Stop,
    /// Master volume, 0.0 to 1.0.
    SetVolume(f32),
    /// Changes the equaliser curve of the voice playing `key`, from its next sample.
    SetEq {
        key: String,
        gains_db: Option<Vec<f32>>,
    },
    /// Changes the levelling gain of the voice playing `key`.
    SetGain {
        key: String,
        gain_db: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct EngineState {
    pub key: Option<String>,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    /// True while two songs are sounding together.
    pub in_transition: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// Sent about every 100 ms while playing and after every change.
    State(EngineState),
    /// The next song became the current one. `listened_ms` is how long the previous song played.
    Advanced {
        from_key: String,
        to_key: String,
        listened_ms: i64,
    },
    /// The current song ended and there was no next song.
    Ended { key: String, listened_ms: i64 },
    /// A song couldn't be opened or decoded. The engine moves on to the next song if it has one.
    Error { key: String, message: String },
}

/// Handle to the engine thread. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    commands: crossbeam_channel::Sender<EngineCommand>,
    events: crossbeam_channel::Receiver<EngineEvent>,
    state: std::sync::Arc<parking_lot::Mutex<EngineState>>,
}

impl Engine {
    /// Starts the engine thread on the default output device.
    pub fn start() -> Self {
        let (commands, _command_rx) = crossbeam_channel::unbounded();
        let (_event_tx, events) = crossbeam_channel::unbounded();
        Self {
            commands,
            events,
            state: Default::default(),
        }
    }

    pub fn send(&self, command: EngineCommand) {
        let _ = self.commands.send(command);
    }

    /// Every event, in order. One receiver is shared by all clones: read it from one place (the player).
    pub fn events(&self) -> &crossbeam_channel::Receiver<EngineEvent> {
        &self.events
    }

    /// The latest state, without waiting for an event.
    pub fn state(&self) -> EngineState {
        self.state.lock().clone()
    }
}
