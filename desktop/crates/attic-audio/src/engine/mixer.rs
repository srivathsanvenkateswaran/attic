//! The offline-capable mixer behind [`crate::Engine`]. It owns the playing voices, runs their
//! effect chains, handles transitions and writes interleaved f32 blocks. The output thread only
//! drains those blocks from a ring buffer.

use std::sync::Arc;

use parking_lot::Mutex;
use rubato::{
    Async, FixedAsync, Indexing, Resampler, SincInterpolationParameters, SincInterpolationType,
    WindowFunction, audioadapter_buffers::direct::InterleavedSlice,
};

use crate::{
    EngineCommand, EngineEvent, EngineState, SongSource, TransitionPlan,
    decode::{DecodeError, Decoder},
    effect::{AudioEffect, EffectParam},
};

/// A fade curve takes progress from 0 to 1 and returns the outgoing and incoming gains.
pub type FadeCurve = Arc<dyn Fn(f32) -> (f32, f32) + Send + Sync>;

/// A shared curve, so the engine handle can change it while the mixer thread is rendering.
pub type SharedFadeCurve = Arc<Mutex<FadeCurve>>;

/// About half a second of decoded audio is kept ready for each voice.
const AHEAD_SECONDS: f32 = 0.5;
/// Native frames decoded per chunk. The resampler asks for its own chunk size, at most this.
const DECODE_CHUNK: usize = 1024;
/// A pause or play change ramps over this many seconds.
const BUTTON_RAMP_SECONDS: f32 = 0.01;

/// Equal-power fade: the two squared gains always sum to one.
pub fn equal_power(progress: f32) -> (f32, f32) {
    let angle = progress.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Makes the default curve handle.
pub fn default_fade_curve() -> SharedFadeCurve {
    Arc::new(Mutex::new(Arc::new(equal_power) as FadeCurve))
}

type EffectFactory = Arc<dyn Fn(&SongSource) -> Vec<Box<dyn AudioEffect>> + Send + Sync>;

struct PendingNext {
    source: SongSource,
    transition: Option<TransitionPlan>,
    voice: Option<Voice>,
}

struct Fade {
    elapsed: u64,
    frames: u64,
}

/// Renders songs into output-rate blocks. It can be driven by the engine thread or, in tests, by
/// a sink that asks for a fixed number of frames without an audio device.
pub struct Mixer {
    sample_rate: u32,
    channels: usize,
    factory: EffectFactory,
    fade_curve: SharedFadeCurve,
    current: Option<Voice>,
    outgoing: Option<Voice>,
    pending: Option<PendingNext>,
    fade: Option<Fade>,
    state: EngineState,
    volume: f32,
    wants_play: bool,
    ramp: ButtonRamp,
    pending_seek: Option<i64>,
    position_ms: i64,
    listened_ms: i64,
    device_lost: Option<String>,
    state_dirty: bool,
}

impl Mixer {
    /// Creates a mixer at the given output format. No device is needed.
    pub fn new(
        sample_rate: u32,
        channels: usize,
        factory: EffectFactory,
        fade_curve: SharedFadeCurve,
    ) -> Self {
        Self {
            sample_rate,
            channels,
            factory,
            fade_curve,
            current: None,
            outgoing: None,
            pending: None,
            fade: None,
            state: EngineState::default(),
            volume: 1.0,
            wants_play: false,
            ramp: ButtonRamp::new(sample_rate, 1.0),
            pending_seek: None,
            position_ms: 0,
            listened_ms: 0,
            device_lost: None,
            state_dirty: true,
        }
    }

    /// The current state; also written to the shared state by the engine thread.
    pub fn state(&self) -> EngineState {
        self.state.clone()
    }

    /// True if a command or event changed the state since the last call.
    pub fn take_state_dirty(&mut self) -> bool {
        std::mem::take(&mut self.state_dirty)
    }

    /// Applies one command from the player.
    pub fn command(&mut self, command: EngineCommand, events: &mut Vec<EngineEvent>) {
        match command {
            EngineCommand::Load {
                song,
                start_ms,
                play,
            } => {
                self.load(song, start_ms, play, events);
            }
            EngineCommand::SetNext(next) => {
                self.pending = next.map(|next| PendingNext {
                    source: next.song,
                    transition: next.transition,
                    voice: None,
                });
                self.prepare_pending(events);
            }
            EngineCommand::Play => {
                self.wants_play = true;
                self.ramp.target = 1.0;
                self.state.playing = true;
                self.state_dirty = true;
            }
            EngineCommand::Pause => {
                self.wants_play = false;
                self.ramp.target = 0.0;
                self.state.playing = false;
                self.state_dirty = true;
            }
            EngineCommand::Seek(ms) => {
                if self.wants_play {
                    self.ramp.target = 0.0;
                    self.pending_seek = Some(ms);
                } else {
                    self.seek(ms, events);
                }
            }
            EngineCommand::Stop => {
                self.current = None;
                self.outgoing = None;
                self.pending = None;
                self.fade = None;
                self.wants_play = false;
                self.ramp.value = 0.0;
                self.ramp.target = 0.0;
                self.state = EngineState::default();
                self.position_ms = 0;
                self.listened_ms = 0;
                self.state_dirty = true;
            }
            EngineCommand::SetVolume(volume) => {
                self.volume = volume.clamp(0.0, 1.0);
            }
            EngineCommand::SetEq { key, gains_db } => {
                self.set_effect_param(&key, EffectParam::EqGains(gains_db));
            }
            EngineCommand::SetGain { key, gain_db } => {
                self.set_effect_param(&key, EffectParam::GainDb(gain_db));
            }
        }
    }

    /// Pauses when the output device goes away. The reason is reported in an Error event and the
    /// shared state changes through `playing = false`.
    pub fn device_lost(&mut self, reason: &str, events: &mut Vec<EngineEvent>) {
        self.device_lost = Some(reason.to_owned());
        self.wants_play = false;
        self.ramp.target = 0.0;
        self.outgoing = None;
        self.fade = None;
        self.state.playing = false;
        self.state.in_transition = false;
        if let Some(key) = self.current.as_ref().map(|v| v.key.clone()) {
            events.push(EngineEvent::Error {
                key,
                message: format!("audio output stopped: {reason}"),
            });
        }
        self.state_dirty = true;
    }

    /// Reconfigures the mixer after the default device, and hence the output format, changed.
    pub fn set_output_format(
        &mut self,
        sample_rate: u32,
        channels: usize,
        events: &mut Vec<EngineEvent>,
    ) {
        if sample_rate == self.sample_rate && channels == self.channels {
            return;
        }
        self.sample_rate = sample_rate;
        self.channels = channels;
        self.ramp = ButtonRamp::new(sample_rate, self.ramp.value);
        for voice in [self.current.as_mut(), self.outgoing.as_mut()]
            .into_iter()
            .flatten()
            .chain(self.pending.iter_mut().filter_map(|p| p.voice.as_mut()))
        {
            if let Err(err) = voice.set_output_format(sample_rate, channels) {
                events.push(EngineEvent::Error {
                    key: voice.key.clone(),
                    message: err.to_string(),
                });
            }
        }
        self.state_dirty = true;
    }

    /// Renders `out.len() / channels` frames, applying transitions, effects and gain ramps.
    /// Events raised while rendering are appended to `events`.
    pub fn render_into(&mut self, out: &mut [f32], events: &mut Vec<EngineEvent>) {
        let channels = self.channels;
        let frames = out.len() / channels;
        let curve = self.fade_curve.lock().clone();
        for frame in 0..frames {
            self.check_transitions(events);
            if self.ramp.at_end()
                && let Some(ms) = self.pending_seek.take().filter(|_| self.wants_play)
            {
                self.seek(ms, events);
                self.ramp.target = 1.0;
            }
            let (out_gain, in_gain) = match self.fade.as_ref() {
                Some(fade) => curve((fade.elapsed as f32 / fade.frames as f32).min(1.0)),
                None => (1.0, 1.0),
            };
            let mut left = 0.0;
            let mut right = 0.0;
            let mut current_failed = false;
            if let Some(voice) = self.current.as_mut() {
                match voice.pull(1) {
                    Ok(samples) if !samples.is_empty() => {
                        left = samples[0] * in_gain;
                        if channels > 1 {
                            right = samples[1] * in_gain;
                        }
                    }
                    Ok(_) => {}
                    Err(message) => {
                        events.push(EngineEvent::Error {
                            key: voice.key.clone(),
                            message: message.to_string(),
                        });
                        current_failed = true;
                    }
                }
            }
            if let Some(voice) = self.outgoing.as_mut() {
                match voice.pull(1) {
                    Ok(samples) if !samples.is_empty() => {
                        left += samples[0] * out_gain;
                        if channels > 1 {
                            right += samples[1] * out_gain;
                        }
                    }
                    Ok(_) => {}
                    Err(message) => events.push(EngineEvent::Error {
                        key: voice.key.clone(),
                        message: message.to_string(),
                    }),
                }
            }
            if current_failed {
                self.promote_after_error(events);
            }
            let base = frame * channels;
            let gain = self.volume * self.ramp.value;
            out[base] = left * gain;
            if channels > 1 {
                out[base + 1] = right * gain;
            }
            for channel in 2..channels {
                out[base + channel] = 0.0;
            }
            if let Some(fade) = self.fade.as_mut() {
                fade.elapsed += 1;
                if fade.elapsed >= fade.frames {
                    self.outgoing = None;
                    self.fade = None;
                    self.state.in_transition = false;
                    self.state_dirty = true;
                }
            }
            self.ramp.advance();
            self.update_position();
            self.check_transitions(events);
            if self.current.as_ref().is_none_or(|v| v.is_exhausted())
                && self.pending.is_none()
                && self.fade.is_none()
            {
                self.finish(events);
            }
        }
        self.state.playing = self.wants_play;
    }

    fn load(&mut self, song: SongSource, start_ms: i64, play: bool, events: &mut Vec<EngineEvent>) {
        self.outgoing = None;
        self.fade = None;
        self.pending = None;
        self.device_lost = None;
        match Voice::open(
            &song,
            start_ms,
            self.sample_rate,
            self.channels,
            &self.factory,
        ) {
            Ok(mut voice) => {
                if let Err(message) = voice.ensure_ahead() {
                    events.push(EngineEvent::Error {
                        key: song.key.clone(),
                        message: message.to_string(),
                    });
                    self.current = None;
                    self.state.key = None;
                    self.state.playing = false;
                    self.wants_play = false;
                    self.state_dirty = true;
                    return;
                }
                self.current = Some(voice);
                self.listened_ms = 0;
                self.position_ms = start_ms.max(0);
                self.wants_play = play;
                self.ramp.value = if play { 1.0 } else { 0.0 };
                self.ramp.target = if play { 1.0 } else { 0.0 };
                self.state.playing = play;
                self.state.in_transition = false;
                self.state.key = Some(song.key.clone());
                self.state.duration_ms = song.duration_ms;
                self.state.position_ms = start_ms.max(0);
            }
            Err(message) => {
                events.push(EngineEvent::Error {
                    key: song.key.clone(),
                    message: message.to_string(),
                });
                self.current = None;
                self.state.key = None;
                self.state.playing = false;
                self.wants_play = false;
                self.promote_after_error(events);
            }
        }
        self.state_dirty = true;
    }

    fn promote_after_error(&mut self, events: &mut Vec<EngineEvent>) {
        if let Some(next) = self.pending.take() {
            let from = self
                .current
                .as_ref()
                .map(|v| v.key.clone())
                .unwrap_or_default();
            let voice = match next.voice {
                Some(voice) => voice,
                None => match Voice::open(
                    &next.source,
                    0,
                    self.sample_rate,
                    self.channels,
                    &self.factory,
                ) {
                    Ok(voice) => voice,
                    Err(message) => {
                        events.push(EngineEvent::Error {
                            key: next.source.key.clone(),
                            message: message.to_string(),
                        });
                        return;
                    }
                },
            };
            events.push(EngineEvent::Advanced {
                from_key: from,
                to_key: next.source.key.clone(),
                listened_ms: self.listened_ms,
            });
            self.current = Some(voice);
            self.state.key = Some(next.source.key.clone());
            self.state.duration_ms = next.source.duration_ms;
            self.state.in_transition = false;
            self.outgoing = None;
            self.fade = None;
            self.listened_ms = 0;
            self.state_dirty = true;
        } else {
            self.outgoing = None;
            self.fade = None;
        }
    }

    fn prepare_pending(&mut self, events: &mut Vec<EngineEvent>) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        if pending.voice.is_some() {
            return;
        }
        let start_ms = match &pending.transition {
            Some(plan) => plan.start_in_next_ms.max(0),
            None => 0,
        };
        match Voice::open(
            &pending.source,
            start_ms,
            self.sample_rate,
            self.channels,
            &self.factory,
        ) {
            Ok(mut voice) => {
                if let Err(message) = voice.ensure_ahead() {
                    events.push(EngineEvent::Error {
                        key: pending.source.key.clone(),
                        message: message.to_string(),
                    });
                    self.pending = None;
                    return;
                }
                pending.voice = Some(voice);
            }
            Err(message) => {
                events.push(EngineEvent::Error {
                    key: pending.source.key.clone(),
                    message: message.to_string(),
                });
                self.pending = None;
            }
        }
    }

    fn check_transitions(&mut self, events: &mut Vec<EngineEvent>) {
        let position = self
            .current
            .as_ref()
            .map(|v| v.position_offset + v.position)
            .unwrap_or(0);
        self.prepare_pending(events);
        if self.fade.is_some() {
            return;
        }
        let plan = self.pending.as_ref().and_then(|p| p.transition.clone());
        let at_end = self.current.as_ref().is_none_or(|v| v.is_exhausted());
        match &plan {
            Some(plan)
                if !at_end
                    && position
                        < (plan.start_in_current_ms.max(0) as u64
                            * u64::from(self.sample_rate))
                            / 1000 =>
            {
                return;
            }
            None if !at_end => return,
            _ => {}
        }
        let transition = plan.unwrap_or(TransitionPlan {
            start_in_current_ms: (position * 1000 / u64::from(self.sample_rate)) as i64,
            overlap_ms: 0,
            start_in_next_ms: 0,
        });
        // The song is at the planned join, or ended before it. In either case the next voice is
        // already open and decoded; a missed fade falls back to a gapless hand-off, as on Android.
        let Some(pending) = self.pending.take() else {
            return;
        };
        let Some(voice) = pending.voice else { return };
        let from_key = self
            .current
            .as_ref()
            .map(|v| v.key.clone())
            .unwrap_or_default();
        let listened_ms = self.listened_ms.max(transition.start_in_current_ms);
        events.push(EngineEvent::Advanced {
            from_key,
            to_key: pending.source.key.clone(),
            listened_ms,
        });
        let overlap_frames =
            (transition.overlap_ms.max(0) as u64 * u64::from(self.sample_rate)) / 1000;
        // The outgoing voice keeps its decoder and effect chain: it is the same voice that has
        // been playing, handed over at the exact frame the plan named.
        let outgoing = self.current.take();
        self.current = Some(voice);
        self.outgoing = None;
        self.fade = None;
        if !at_end && overlap_frames > 0 && self.wants_play {
            self.outgoing = outgoing;
            self.fade = Some(Fade {
                elapsed: 0,
                frames: overlap_frames,
            });
            self.state.in_transition = true;
        }
        self.state.key = Some(pending.source.key.clone());
        self.state.duration_ms = pending.source.duration_ms;
        self.listened_ms = 0;
        self.position_ms = 0;
        self.state_dirty = true;
    }

    fn seek(&mut self, ms: i64, events: &mut Vec<EngineEvent>) {
        for voice in [self.current.as_mut(), self.outgoing.as_mut()]
            .into_iter()
            .flatten()
            .chain(self.pending.iter_mut().filter_map(|p| p.voice.as_mut()))
        {
            if let Err(message) = voice.seek(ms) {
                events.push(EngineEvent::Error {
                    key: voice.key.clone(),
                    message: message.to_string(),
                });
            }
        }
        self.position_ms = ms.max(0);
        self.listened_ms = ms.max(0);
        self.fade = None;
        self.outgoing = None;
        self.state.position_ms = ms.max(0);
        self.state.in_transition = false;
        self.state_dirty = true;
    }

    fn set_effect_param(&mut self, key: &str, param: EffectParam) {
        for voice in [self.current.as_mut(), self.outgoing.as_mut()]
            .into_iter()
            .flatten()
            .chain(self.pending.iter_mut().filter_map(|p| p.voice.as_mut()))
        {
            if voice.key == key {
                for effect in &mut voice.effects {
                    effect.set_param(&param);
                }
            }
        }
    }

    fn update_position(&mut self) {
        if let Some(voice) = self.current.as_ref() {
            self.position_ms = voice.position_ms();
            self.listened_ms = self.position_ms;
        }
        self.state.position_ms = self.position_ms;
        self.state.key = self.current.as_ref().map(|v| v.key.clone());
        self.state.duration_ms = self
            .current
            .as_ref()
            .map(|v| {
                if v.song.duration_ms > 0 {
                    v.song.duration_ms
                } else {
                    v.decoder_duration_ms()
                }
            })
            .unwrap_or(0);
    }

    fn finish(&mut self, events: &mut Vec<EngineEvent>) {
        let Some(voice) = self.current.take() else {
            return;
        };
        let key = voice.key.clone();
        self.outgoing = None;
        self.fade = None;
        self.wants_play = false;
        self.ramp.target = 0.0;
        self.state.playing = false;
        self.state.in_transition = false;
        events.push(EngineEvent::Ended {
            key,
            listened_ms: self.listened_ms,
        });
        self.state_dirty = true;
    }
}

struct ButtonRamp {
    value: f32,
    target: f32,
    step: f32,
}

impl ButtonRamp {
    fn new(sample_rate: u32, value: f32) -> Self {
        Self {
            value,
            target: value,
            step: 1.0 / (sample_rate as f32 * BUTTON_RAMP_SECONDS),
        }
    }

    fn at_end(&self) -> bool {
        (self.value - self.target).abs() < f32::EPSILON
    }

    fn advance(&mut self) {
        if self.value < self.target {
            self.value = (self.value + self.step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - self.step).max(self.target);
        }
    }
}

struct ResamplerHandle {
    resampler: Async<f32>,
    input: Vec<f32>,
    output: Vec<f32>,
    input_frames: usize,
    channels: usize,
    delay_left: usize,
    flush_left: usize,
}

impl ResamplerHandle {
    fn new(from: u32, to: u32, channels: usize) -> Result<Self, DecodeError> {
        let ratio = f64::from(to) / f64::from(from);
        let params = SincInterpolationParameters::new(256, WindowFunction::BlackmanHarris2)
            .oversampling_factor(128)
            .interpolation(SincInterpolationType::Cubic);
        let resampler = Async::<f32>::new_sinc(
            ratio,
            1.0,
            &params,
            DECODE_CHUNK,
            channels,
            FixedAsync::Input,
        )
        .map_err(|err| DecodeError::Resample(err.to_string()))?;
        let input_frames = resampler.input_frames_max();
        let output_frames = resampler.output_frames_max();
        let delay = resampler.output_delay();
        Ok(Self {
            resampler,
            input: vec![0.0; input_frames * channels],
            output: vec![0.0; output_frames * channels],
            input_frames,
            channels,
            delay_left: delay,
            flush_left: 0,
        })
    }

    fn input_frames_next(&self) -> usize {
        self.resampler.input_frames_next()
    }

    fn resize(&mut self, from: u32, to: u32, channels: usize) -> Result<(), DecodeError> {
        *self = Self::new(from, to, channels)?;
        Ok(())
    }

    fn process(&mut self, frames: &[f32], eof: bool) -> Result<Vec<f32>, DecodeError> {
        let needed = self.resampler.input_frames_next();
        let count = frames.len() / self.channels;
        let mut indexing = Indexing::new();
        if count < needed {
            indexing.partial_len = Some(count);
        }
        self.input[..frames.len()].copy_from_slice(frames);
        self.input[frames.len()..].fill(0.0);
        let input = InterleavedSlice::new(&self.input, self.channels, needed)
            .map_err(|err| DecodeError::Resample(err.to_string()))?;
        let mut output = InterleavedSlice::new_mut(
            &mut self.output,
            self.channels,
            self.resampler.output_frames_max(),
        )
        .map_err(|err| DecodeError::Resample(err.to_string()))?;
        let (_consumed, produced) = self
            .resampler
            .process_into_buffer(&input, &mut output, Some(&indexing))
            .map_err(|err| DecodeError::Resample(err.to_string()))?;
        if eof && self.flush_left == 0 {
            self.flush_left = self.resampler.output_delay().div_ceil(needed).max(1) + 1;
        }
        let produced = produced * self.channels;
        let skip = self.delay_left.min(produced);
        self.delay_left -= skip;
        Ok(self.output[skip..produced].to_vec())
    }

    fn flush(&mut self) -> Result<Option<Vec<f32>>, DecodeError> {
        if self.flush_left == 0 {
            return Ok(None);
        }
        self.flush_left -= 1;
        let zeros = vec![0.0; self.input_frames * self.channels];
        self.process(&zeros, false).map(Some)
    }
}

struct Voice {
    key: String,
    song: SongSource,
    decoder: Decoder,
    effects: Vec<Box<dyn AudioEffect>>,
    resampler: Option<ResamplerHandle>,
    rendered: Vec<f32>,
    rendered_offset: usize,
    channels: usize,
    sample_rate: u32,
    native_rate: u32,
    start_frame_native: u64,
    position_offset: u64,
    position: u64,
    exhausted: bool,
}

impl Voice {
    fn open(
        song: &SongSource,
        start_ms: i64,
        sample_rate: u32,
        channels: usize,
        factory: &EffectFactory,
    ) -> Result<Self, DecodeError> {
        let mut decoder = Decoder::open(&song.path)?;
        let start_frame = (start_ms.max(0) as u64 * u64::from(decoder.sample_rate())) / 1000;
        if start_frame > 0 {
            decoder.seek(start_frame, channels)?;
        }
        let native_rate = decoder.sample_rate();
        let resampler = if native_rate == sample_rate {
            None
        } else {
            Some(ResamplerHandle::new(native_rate, sample_rate, channels)?)
        };
        let mut effects = factory(song);
        for effect in &mut effects {
            effect.configure(sample_rate, channels);
            effect.reset();
        }
        Ok(Self {
            key: song.key.clone(),
            song: song.clone(),
            decoder,
            effects,
            resampler,
            rendered: Vec::new(),
            rendered_offset: 0,
            channels,
            sample_rate,
            native_rate,
            start_frame_native: start_frame,
            position_offset: 0,
            position: 0,
            exhausted: false,
        })
    }

    fn set_output_format(&mut self, sample_rate: u32, channels: usize) -> Result<(), DecodeError> {
        let old_rate = self.sample_rate;
        let frame = self.start_frame_native
            + ((self.position_offset + self.position) * u64::from(self.native_rate))
                / u64::from(old_rate);
        self.decoder.seek(frame, channels)?;
        self.position_offset =
            (self.position_offset * u64::from(sample_rate)) / u64::from(old_rate);
        self.sample_rate = sample_rate;
        self.channels = channels;
        self.rendered.clear();
        self.rendered_offset = 0;
        self.position = 0;
        self.exhausted = false;
        self.resampler = if self.native_rate == sample_rate {
            None
        } else {
            Some(ResamplerHandle::new(
                self.native_rate,
                sample_rate,
                channels,
            )?)
        };
        for effect in &mut self.effects {
            effect.configure(sample_rate, channels);
            effect.reset();
        }
        Ok(())
    }

    fn seek(&mut self, ms: i64) -> Result<(), DecodeError> {
        let native =
            self.start_frame_native + (ms.max(0) as u64 * u64::from(self.native_rate)) / 1000;
        self.decoder.seek(native, self.channels)?;
        self.position_offset = (ms.max(0) as u64 * u64::from(self.sample_rate)) / 1000;
        self.rendered.clear();
        self.rendered_offset = 0;
        self.position = 0;
        self.exhausted = false;
        if let Some(resampler) = self.resampler.as_mut() {
            let rate = self.sample_rate;
            resampler.resize(self.native_rate, rate, self.channels)?;
        }
        for effect in &mut self.effects {
            effect.reset();
        }
        Ok(())
    }

    fn position_ms(&self) -> i64 {
        ((self.position_offset + self.position) as f64 * 1000.0 / f64::from(self.sample_rate))
            .round() as i64
    }

    fn decoder_duration_ms(&self) -> i64 {
        self.decoder.duration_ms()
    }

    fn is_exhausted(&self) -> bool {
        self.exhausted && self.rendered_offset >= self.rendered.len()
    }

    fn available(&self) -> usize {
        (self.rendered.len() - self.rendered_offset) / self.channels
    }

    /// Keeps half a second of output-rate frames decoded and ready.
    fn ensure_ahead(&mut self) -> Result<(), DecodeError> {
        let ahead = (self.sample_rate as f32 * AHEAD_SECONDS) as usize;
        while self.available() < ahead && !self.exhausted {
            self.render_chunk()?;
        }
        Ok(())
    }

    fn render_chunk(&mut self) -> Result<(), DecodeError> {
        if let Some(resampler) = self.resampler.as_mut() {
            let needed = resampler.input_frames_next() * self.channels;
            let decoded = self.decoder.read(needed / self.channels, self.channels)?;
            let eof = decoded.len() < needed;
            if eof && resampler.flush_left > 0 {
                match resampler.flush()? {
                    Some(flushed) if !flushed.is_empty() => {
                        self.rendered.extend_from_slice(&flushed)
                    }
                    _ => self.exhausted = true,
                }
                return Ok(());
            }
            let resampled = resampler.process(decoded, eof)?;
            if resampled.is_empty() && eof {
                self.exhausted = true;
            } else {
                self.rendered.extend_from_slice(&resampled);
            }
        } else {
            let decoded = self.decoder.read(DECODE_CHUNK, self.channels)?;
            if decoded.is_empty() {
                self.exhausted = true;
            } else {
                self.rendered.extend_from_slice(decoded);
            }
        }
        Ok(())
    }

    fn pull(&mut self, frames: usize) -> Result<&[f32], DecodeError> {
        if self.rendered_offset > 0 && self.rendered_offset == self.rendered.len() {
            self.rendered.clear();
            self.rendered_offset = 0;
        }
        if frames > 0 {
            self.ensure_ahead()?;
        }
        let available = self.available();
        let count = frames.min(available);
        let start = self.rendered_offset;
        let end = start + count * self.channels;
        {
            let block = &mut self.rendered[start..end];
            for effect in &mut self.effects {
                effect.process(block);
            }
        }
        self.rendered_offset = end;
        self.position += count as u64;
        Ok(&self.rendered[start..end])
    }
}
