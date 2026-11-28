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

use std::{
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use rtrb::Producer;

use crate::{
    effect::{AudioEffect, EffectParam},
    output::{Output, OutputChange, OutputFormat},
};

mod mixer;

#[cfg(test)]
mod tests;

pub use mixer::{FadeCurve, equal_power};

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
    /// The output device in use went away. The engine has reopened on the new default (or lost the
    /// output entirely) and paused at the current position. Unlike [`EngineEvent::Error`], this
    /// does not name a bad song: the player shows `reason`, keeps the queue and position, and
    /// leaves playback paused until the user resumes it.
    OutputLost { reason: String },
}

/// Builds the effect chain for one voice. The app supplies the equaliser and levelling effects.
pub type EffectFactory = Arc<dyn Fn(&SongSource) -> Vec<Box<dyn AudioEffect>> + Send + Sync>;

/// Handle to the engine thread. Cheap to clone.
#[derive(Clone)]
pub struct Engine {
    commands: crossbeam_channel::Sender<EngineCommand>,
    events: crossbeam_channel::Receiver<EngineEvent>,
    state: std::sync::Arc<parking_lot::Mutex<EngineState>>,
    fade_curve: mixer::SharedFadeCurve,
}

impl Engine {
    /// Starts the engine thread on the default output device, with a ramped gain per voice.
    pub fn start() -> Self {
        let factory: EffectFactory = Arc::new(|song: &SongSource| {
            vec![Box::new(RampedGain::new(song.gain_db)) as Box<dyn AudioEffect>]
        });
        Self::start_with(factory)
    }

    /// Starts the engine thread with the effect chains the app wants on each voice.
    pub fn start_with(factory: EffectFactory) -> Self {
        let (commands, command_rx) = crossbeam_channel::unbounded();
        let (event_tx, events) = crossbeam_channel::unbounded();
        let state = Arc::new(Mutex::new(EngineState::default()));
        let fade_curve = mixer::default_fade_curve();
        let thread_state = Arc::clone(&state);
        let thread_fade = Arc::clone(&fade_curve);
        if let Err(err) = thread::Builder::new()
            .name("attic-audio".to_owned())
            .spawn(move || {
                run(command_rx, event_tx, thread_state, thread_fade, factory);
            })
        {
            log::error!("cannot start the audio thread: {err}");
        }
        Self {
            commands,
            events,
            state,
            fade_curve,
        }
    }

    /// Replaces the crossfade curve used from the next transition on. Progress runs 0 to 1 and
    /// the pair is the outgoing and incoming gain.
    pub fn set_fade_curve(&self, curve: FadeCurve) {
        *self.fade_curve.lock() = curve;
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

const BLOCK_FRAMES: usize = 512;
const STATE_INTERVAL: Duration = Duration::from_millis(100);
const DEVICE_POLL_INTERVAL: Duration = Duration::from_millis(250);
const FALLBACK_FORMAT: OutputFormat = OutputFormat {
    sample_rate: 48_000,
    channels: 2,
};

fn run(
    commands: crossbeam_channel::Receiver<EngineCommand>,
    events: crossbeam_channel::Sender<EngineEvent>,
    state: Arc<Mutex<EngineState>>,
    fade_curve: mixer::SharedFadeCurve,
    factory: EffectFactory,
) {
    let mut output: Option<Output> = None;
    let mut producer: Option<Producer<f32>> = None;
    let format = match Output::open() {
        Ok((out, opened_format, ring)) => {
            output = Some(out);
            producer = Some(ring);
            opened_format
        }
        Err(err) => {
            log::warn!("audio output is unavailable: {err}");
            FALLBACK_FORMAT
        }
    };
    let mut sink = mixer::Mixer::new(format.sample_rate, format.channels, factory, fade_curve);
    let mut block = vec![0.0; BLOCK_FRAMES * format.channels];
    let mut raised = Vec::new();
    let mut last_state = Instant::now();
    let mut last_poll = Instant::now();
    let mut pending_state = false;

    loop {
        match commands.recv_timeout(Duration::from_millis(10)) {
            Ok(command) => {
                sink.command(command, &mut raised);
                pending_state = true;
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }

        if last_poll.elapsed() >= DEVICE_POLL_INTERVAL {
            last_poll = Instant::now();
            if let Some(change) = output.as_mut().map(Output::poll) {
                let reaction =
                    apply_output_change(&mut sink, change, &mut producer, &mut block, &mut raised);
                pending_state |= reaction.state_due;
                if reaction.close_output {
                    // Keep polling so the stream can be reopened. Leaving it in place would leave
                    // the producer pointing at a ring no callback reads any more.
                    output = None;
                }
            } else if let Ok((out, new_format, ring)) = Output::open() {
                sink.set_output_format(new_format.sample_rate, new_format.channels, &mut raised);
                producer = Some(ring);
                output = Some(out);
                block.resize(BLOCK_FRAMES * new_format.channels, 0.0);
                pending_state = true;
            }
        }

        let ready = producer.as_ref().is_some_and(|p| p.slots() >= block.len());
        if ready {
            sink.render_into(&mut block, &mut raised);
            if let Some(producer) = producer.as_mut() {
                for sample in &block {
                    let _ = producer.push(*sample);
                }
            }
        }

        for event in raised.drain(..) {
            if matches!(event, EngineEvent::State(_)) {
                continue;
            }
            let _ = events.send(event);
            pending_state = true;
        }
        pending_state |= sink.take_state_dirty();
        if pending_state || (sink.state().playing && last_state.elapsed() >= STATE_INTERVAL) {
            let snapshot = sink.state();
            *state.lock() = snapshot.clone();
            let _ = events.send(EngineEvent::State(snapshot));
            last_state = Instant::now();
            pending_state = false;
        }
    }
}

/// What the engine does with the output after one host poll. Kept as data so the reaction to a lost
/// stream can be checked without opening a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OutputReaction {
    /// A state snapshot is due.
    state_due: bool,
    /// The stream was lost and must be dropped so the next poll reopens it.
    close_output: bool,
}

/// Applies one host-route change. Shared with the tests so the engine's reaction to a lost device
/// can be checked without opening an output stream.
fn apply_output_change(
    sink: &mut mixer::Mixer,
    change: OutputChange,
    producer: &mut Option<Producer<f32>>,
    block: &mut Vec<f32>,
    raised: &mut Vec<EngineEvent>,
) -> OutputReaction {
    match change {
        OutputChange::None => OutputReaction {
            state_due: false,
            close_output: false,
        },
        OutputChange::Reopened(format, ring) => {
            sink.set_output_format(format.sample_rate, format.channels, raised);
            *producer = Some(ring);
            block.resize(BLOCK_FRAMES * format.channels, 0.0);
            OutputReaction {
                state_due: true,
                close_output: false,
            }
        }
        OutputChange::ReopenedPaused(format, ring, reason) => {
            sink.set_output_format(format.sample_rate, format.channels, raised);
            sink.output_lost(&reason, raised);
            *producer = Some(ring);
            block.resize(BLOCK_FRAMES * format.channels, 0.0);
            OutputReaction {
                state_due: true,
                close_output: false,
            }
        }
        OutputChange::Lost(reason) => {
            sink.output_lost(&reason, raised);
            *producer = None;
            OutputReaction {
                state_due: true,
                close_output: true,
            }
        }
    }
}

/// A gain that ramps changes over 20 ms, used by `Engine::start()` for `gain_db`.
struct RampedGain {
    target: f32,
    current: f32,
    step: f32,
}

impl RampedGain {
    fn new(gain_db: f32) -> Self {
        let target = db_to_gain(gain_db);
        Self {
            target,
            current: target,
            step: 0.0,
        }
    }
}

impl AudioEffect for RampedGain {
    fn configure(&mut self, sample_rate: u32, _channels: usize) {
        self.step = 1.0 / (sample_rate as f32 * 0.02);
    }

    fn process(&mut self, frames: &mut [f32]) {
        if self.current < self.target {
            self.current = (self.current + self.step).min(self.target);
        } else if self.current > self.target {
            self.current = (self.current - self.step).max(self.target);
        }
        for sample in frames {
            *sample *= self.current;
        }
    }

    fn reset(&mut self) {
        self.current = self.target;
    }

    fn set_param(&mut self, param: &EffectParam) {
        if let EffectParam::GainDb(db) = param {
            self.target = db_to_gain(*db);
        }
    }
}

fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}
