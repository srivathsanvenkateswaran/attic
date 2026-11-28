//! The cpal output stream: a lock-free ring of mixed f32 frames, read by the device callback.
//!
//! Nothing in the callback locks, allocates or touches a file. The engine's mixer thread writes
//! into the producer end; the callback pops samples and writes silence on an underrun. The host
//! is polled from the engine thread for a new default device, because cpal has no portable
//! device-change notification that works across all hosts.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

use cpal::{
    Data, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};
use thiserror::Error;

/// The format the mixer renders at, taken from the default output device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputFormat {
    pub sample_rate: u32,
    pub channels: usize,
}

/// Why an output stream could not be opened.
#[derive(Debug, Error)]
pub enum OutputError {
    #[error("no default output device is available")]
    NoDevice,
    #[error("the default output device has no usable configuration: {0}")]
    Config(String),
    #[error("cannot open the output stream: {0}")]
    Stream(String),
    #[error("the output device is no longer available: {0}")]
    DeviceLost(String),
}

/// What the engine should do after polling the host.
#[derive(Debug)]
pub enum OutputChange {
    /// The stream is still on the default device.
    None,
    /// The default device (or its format) changed while the old device was still there; the stream
    /// was reopened and playback carries on.
    Reopened(OutputFormat, Producer<f32>),
    /// The device in use went away. The stream was reopened on the new default, but playback must
    /// stay paused until the player asks for it. The reason is for the player to show.
    ReopenedPaused(OutputFormat, Producer<f32>, String),
    /// The device in use went away and no stream could be opened on the new default.
    Lost(String),
}

/// The route decision for one poll. Kept separate from the host so the case that matters here —
/// a device being removed rather than added — can be tested without an audio device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputDecision {
    Keep,
    SwitchAndKeepPlaying,
    SwitchAndPause,
    Lost,
}

/// `default_changed` is true when the default device or its format differs from the one in use.
/// `rerouted` is cpal's DeviceChanged signal: the stream's own device is gone, whether or not the
/// default has moved. `failed` is any other stream error. `previous_id_present` says whether the
/// device we were using is still listed by the host; a new default with the old device still there
/// is a device being plugged in, not one being unplugged.
fn decide_change(
    default_changed: bool,
    rerouted: bool,
    failed: bool,
    previous_id_present: bool,
) -> OutputDecision {
    // A reroute is reported both when the device in use goes away and when a new device becomes
    // the default (headphones plugged in). Only the first should pause, as Android pauses on
    // "becoming noisy": decide by whether the old device is still there.
    if rerouted {
        return if previous_id_present {
            OutputDecision::SwitchAndKeepPlaying
        } else {
            OutputDecision::SwitchAndPause
        };
    }
    if failed {
        return OutputDecision::Lost;
    }
    if !default_changed {
        return OutputDecision::Keep;
    }
    if previous_id_present {
        OutputDecision::SwitchAndKeepPlaying
    } else {
        OutputDecision::SwitchAndPause
    }
}

/// The host whose error vocabulary is being classified. Kept as data so the mapping can be tested
/// on a machine that has none of these hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AudioHost {
    /// CoreAudio and hosts that report a lost device as a plain stream error.
    Generic,
    /// WASAPI: a default-device change arrives as StreamInvalidated or DeviceNotAvailable.
    Wasapi,
    /// PipeWire with ALSA as fallback: the stream follows the default sink.
    Linux,
}

const fn current_host() -> AudioHost {
    if cfg!(target_os = "windows") {
        AudioHost::Wasapi
    } else if cfg!(target_os = "linux") {
        AudioHost::Linux
    } else {
        AudioHost::Generic
    }
}

/// How the stream callback treats one cpal error before it reaches the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorEffect {
    /// The host reports the error and recovers on its own; playback carries on.
    Ignore,
    /// The output route changed; poll the host and decide from `previous_id_present`.
    Reroute,
    /// The stream is no longer usable.
    Fail,
}

fn classify_error(kind: cpal::ErrorKind, host: AudioHost) -> ErrorEffect {
    match kind {
        cpal::ErrorKind::DeviceChanged => ErrorEffect::Reroute,
        // ALSA sends every xrun to the callback and then calls prepare() itself. A denied
        // real-time promotion only costs latency. Neither means the stream was lost.
        cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied => ErrorEffect::Ignore,
        // WASAPI never rebinds its IAudioClient, so it reports a route change this way instead of
        // sending DeviceChanged. PipeWire reports a removed default sink as DeviceNotAvailable.
        // These errors mean something else on the other hosts.
        cpal::ErrorKind::StreamInvalidated if host == AudioHost::Wasapi => ErrorEffect::Reroute,
        cpal::ErrorKind::DeviceNotAvailable
            if matches!(host, AudioHost::Wasapi | AudioHost::Linux) =>
        {
            ErrorEffect::Reroute
        }
        _ => ErrorEffect::Fail,
    }
}

/// Log the first transient error and then at most one every two seconds. A device that keeps
/// underrunning can call the callback hundreds of times a second.
const TRANSIENT_LOG_INTERVAL_MS: u64 = 2_000;

fn transient_due(last_ms: u64, now_ms: u64) -> bool {
    last_ms == 0 || now_ms.wrapping_sub(last_ms) >= TRANSIENT_LOG_INTERVAL_MS
}

#[derive(Clone)]
struct TransientLogs {
    started: Instant,
    xrun_ms: Arc<AtomicU64>,
    realtime_ms: Arc<AtomicU64>,
}

impl TransientLogs {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            xrun_ms: Arc::new(AtomicU64::new(0)),
            realtime_ms: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Called from the audio callback. Zero means nothing has been logged; stored times are offset
    /// by one so the first event cannot collide with that sentinel.
    fn report(&self, kind: cpal::ErrorKind) {
        let (slot, message) = match kind {
            cpal::ErrorKind::Xrun => (
                &self.xrun_ms,
                "audio output had a buffer underrun; the device recovered",
            ),
            cpal::ErrorKind::RealtimeDenied => (
                &self.realtime_ms,
                "audio output could not get real-time scheduling; glitches are more likely",
            ),
            _ => return,
        };
        let now = self.started.elapsed().as_millis().min(u64::MAX as u128 - 1) as u64 + 1;
        let last = slot.load(Ordering::Relaxed);
        if transient_due(last, now)
            && slot
                .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            log::warn!("{message}");
        }
    }
}

/// The buffer sizes to try, in order. The host rejects a fixed size more often than it rejects
/// its own default, so every host gets a fallback. ALSA's short periods tend to xrun, so Linux
/// starts with the host's choice and only then tries a larger fixed size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BufferSizeChoice {
    Fixed(u32),
    Default,
}

fn buffer_choices(range: Option<(u32, u32)>) -> Vec<BufferSizeChoice> {
    #[cfg(target_os = "linux")]
    {
        let mut choices = vec![BufferSizeChoice::Default];
        let allows_1024 = match range {
            Some((min, max)) => (min..=max).contains(&1_024),
            None => true,
        };
        if allows_1024 {
            choices.push(BufferSizeChoice::Fixed(1_024));
        }
        choices
    }
    #[cfg(not(target_os = "linux"))]
    {
        let fixed = match range {
            Some((min, max)) => 256_u32.clamp(min, max),
            None => 256,
        };
        vec![BufferSizeChoice::Fixed(fixed), BufferSizeChoice::Default]
    }
}

/// Space for about 0.7 s of stereo audio at 48 kHz. The mixer keeps roughly half that decoded.
const RING_CAPACITY: usize = 65_536;

const DEVICE_DISCONNECTED: &str = "the output device was disconnected";

/// An output stream and the state needed to notice changes to the system's default device.
pub struct Output {
    host: cpal::Host,
    stream: Option<Stream>,
    format: OutputFormat,
    device: Option<cpal::DeviceId>,
    failed: Arc<AtomicBool>,
    changed: Arc<AtomicBool>,
    lost: bool,
}

impl Output {
    /// Opens a stream on the current default device and returns the ring's producer.
    pub fn open() -> Result<(Self, OutputFormat, Producer<f32>), OutputError> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or(OutputError::NoDevice)?;
        let (stream, format, producer, device_id, failed, changed) = build(&device)?;
        Ok((
            Self {
                host,
                stream: Some(stream),
                format,
                device: device_id,
                failed,
                changed,
                lost: false,
            },
            format,
            producer,
        ))
    }

    /// The rate and channel count the mixer must render at.
    pub fn format(&self) -> OutputFormat {
        self.format
    }

    /// True when the device callback reported that the stream is no longer usable.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Checks whether the system default has moved or the current device has gone.
    pub fn poll(&mut self) -> OutputChange {
        let rerouted = self.changed.swap(false, Ordering::AcqRel);
        let failed = self.failed.swap(false, Ordering::AcqRel);
        let current = match self.host.default_output_device() {
            Some(device) => device,
            None => return self.lost_once("no default output device"),
        };
        let id = current.id().ok();
        let config = match current.default_output_config() {
            Ok(config) => config,
            Err(err) => return self.lost_once(&err.to_string()),
        };
        let format = OutputFormat {
            sample_rate: config.sample_rate(),
            channels: usize::from(config.channels()),
        };
        let default_changed = id != self.device || format != self.format;
        let previous_id_present = self.device.as_ref().is_none_or(|previous| {
            self.host.output_devices().is_ok_and(|mut devices| {
                devices.any(|device| device.id().ok().as_ref() == Some(previous))
            })
        });
        let decision = decide_change(default_changed, rerouted, failed, previous_id_present);
        match decision {
            OutputDecision::Keep => OutputChange::None,
            OutputDecision::Lost => self.lost_once("the output stream reported a device error"),
            OutputDecision::SwitchAndKeepPlaying | OutputDecision::SwitchAndPause => {
                let pause = decision == OutputDecision::SwitchAndPause;
                self.stream.take();
                match build(&current) {
                    Ok((stream, new_format, producer, device_id, failed, changed)) => {
                        self.stream = Some(stream);
                        self.format = new_format;
                        self.device = device_id;
                        self.failed = failed;
                        self.changed = changed;
                        self.lost = false;
                        // The callback now owns a fresh ring; the old producer was dropped with the
                        // stream. A removed device leaves the mixer paused at its current position;
                        // a newly plugged-in one carries on playing.
                        if pause {
                            OutputChange::ReopenedPaused(
                                new_format,
                                producer,
                                DEVICE_DISCONNECTED.to_owned(),
                            )
                        } else {
                            OutputChange::Reopened(new_format, producer)
                        }
                    }
                    Err(err) => {
                        self.device = id;
                        self.lost_once(&err.to_string())
                    }
                }
            }
        }
    }

    fn lost_once(&mut self, reason: &str) -> OutputChange {
        if self.lost {
            OutputChange::None
        } else {
            self.lost = true;
            OutputChange::Lost(reason.to_owned())
        }
    }
}

type BuiltStream = (
    Stream,
    OutputFormat,
    Producer<f32>,
    Option<cpal::DeviceId>,
    Arc<AtomicBool>,
    Arc<AtomicBool>,
);

fn build(device: &cpal::Device) -> Result<BuiltStream, OutputError> {
    let config = device
        .default_output_config()
        .map_err(|e| OutputError::Config(e.to_string()))?;
    let range = match config.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => Some((*min, *max)),
        cpal::SupportedBufferSize::Unknown => None,
    };
    let mut last_error = None;
    for choice in buffer_choices(range) {
        match try_build(device, &config, choice) {
            Ok(built) => return Ok(built),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error.unwrap_or_else(|| OutputError::Stream("no usable buffer size".to_owned())))
}

fn try_build(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    choice: BufferSizeChoice,
) -> Result<BuiltStream, OutputError> {
    let buffer_size = match choice {
        BufferSizeChoice::Fixed(frames) => cpal::BufferSize::Fixed(frames),
        BufferSizeChoice::Default => cpal::BufferSize::Default,
    };
    let sample_format = config.sample_format();
    let stream_config = StreamConfig {
        channels: config.channels(),
        sample_rate: config.sample_rate(),
        buffer_size,
    };
    let id = device.id().ok();
    let (producer, mut consumer) = RingBuffer::<f32>::new(RING_CAPACITY);
    let failed = Arc::new(AtomicBool::new(false));
    let changed = Arc::new(AtomicBool::new(false));
    let callback_failed = Arc::clone(&failed);
    let callback_changed = Arc::clone(&changed);
    let callback_transient = TransientLogs::new();
    let channels = usize::from(stream_config.channels);
    let stream = device
        .build_output_stream_raw(
            stream_config,
            sample_format,
            move |data: &mut Data, _info| fill_output(data, &mut consumer, channels, sample_format),
            move |error| match classify_error(error.kind(), current_host()) {
                ErrorEffect::Ignore => callback_transient.report(error.kind()),
                ErrorEffect::Reroute => callback_changed.store(true, Ordering::Relaxed),
                ErrorEffect::Fail => callback_failed.store(true, Ordering::Relaxed),
            },
            None,
        )
        .map_err(|e| OutputError::Stream(e.to_string()))?;
    stream
        .play()
        .map_err(|e| OutputError::Stream(e.to_string()))?;
    let format = OutputFormat {
        sample_rate: config.sample_rate(),
        channels,
    };
    Ok((stream, format, producer, id, failed, changed))
}

fn fill_output(
    data: &mut Data,
    consumer: &mut Consumer<f32>,
    channels: usize,
    format: SampleFormat,
) {
    match format {
        SampleFormat::I8 => fill_typed(data.as_slice_mut::<i8>(), consumer, channels),
        SampleFormat::I16 => fill_typed(data.as_slice_mut::<i16>(), consumer, channels),
        SampleFormat::I24 => fill_typed(data.as_slice_mut::<cpal::I24>(), consumer, channels),
        SampleFormat::I32 => fill_typed(data.as_slice_mut::<i32>(), consumer, channels),
        SampleFormat::I64 => fill_typed(data.as_slice_mut::<i64>(), consumer, channels),
        SampleFormat::U8 => fill_typed(data.as_slice_mut::<u8>(), consumer, channels),
        SampleFormat::U16 => fill_typed(data.as_slice_mut::<u16>(), consumer, channels),
        SampleFormat::U24 => fill_typed(data.as_slice_mut::<cpal::U24>(), consumer, channels),
        SampleFormat::U32 => fill_typed(data.as_slice_mut::<u32>(), consumer, channels),
        SampleFormat::U64 => fill_typed(data.as_slice_mut::<u64>(), consumer, channels),
        SampleFormat::F32 => fill_typed(data.as_slice_mut::<f32>(), consumer, channels),
        SampleFormat::F64 => fill_typed(data.as_slice_mut::<f64>(), consumer, channels),
        _ => {
            if let Some(samples) = data.as_slice_mut::<f32>() {
                samples.fill(0.0);
            }
        }
    }
}

fn fill_typed<T: SizedSample + FromSample<f32>>(
    samples: Option<&mut [T]>,
    consumer: &mut Consumer<f32>,
    _channels: usize,
) {
    if let Some(samples) = samples {
        for sample in samples {
            *sample = T::from_sample(consumer.pop().unwrap_or(0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AudioHost, BufferSizeChoice, ErrorEffect, OutputDecision, TRANSIENT_LOG_INTERVAL_MS,
        buffer_choices, classify_error, decide_change, transient_due,
    };

    #[test]
    fn a_removed_device_pauses_but_a_new_one_keeps_playing() {
        assert_eq!(
            decide_change(false, false, false, true),
            OutputDecision::Keep
        );
        assert_eq!(
            decide_change(true, false, false, true),
            OutputDecision::SwitchAndKeepPlaying
        );
        assert_eq!(
            decide_change(true, false, false, false),
            OutputDecision::SwitchAndPause
        );
        // A reroute while the old device is still listed is a new device taking over (headphones
        // plugged in): keep playing. A reroute after the old device went away pauses.
        assert_eq!(
            decide_change(true, true, false, true),
            OutputDecision::SwitchAndKeepPlaying
        );
        assert_eq!(
            decide_change(false, true, false, true),
            OutputDecision::SwitchAndKeepPlaying
        );
        assert_eq!(
            decide_change(true, true, false, false),
            OutputDecision::SwitchAndPause
        );
        // Any other stream error stops playback; it does not silently move to another device.
        assert_eq!(decide_change(true, false, true, true), OutputDecision::Lost);
        assert_eq!(
            decide_change(false, false, true, false),
            OutputDecision::Lost
        );
        // cpal's device-change signal wins over an accompanying stream error.
        assert_eq!(
            decide_change(true, true, true, false),
            OutputDecision::SwitchAndPause
        );
    }

    #[test]
    fn stream_errors_are_classified_before_they_reach_the_engine() {
        let host = AudioHost::Generic;
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceChanged, host),
            ErrorEffect::Reroute
        );
        // ALSA reports every xrun to the callback before it prepares the device itself, and a
        // denied real-time promotion leaves the stream usable. Neither may stop playback.
        assert_eq!(
            classify_error(cpal::ErrorKind::Xrun, host),
            ErrorEffect::Ignore
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::RealtimeDenied, host),
            ErrorEffect::Ignore
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::BackendError, host),
            ErrorEffect::Fail
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceNotAvailable, host),
            ErrorEffect::Fail
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::StreamInvalidated, host),
            ErrorEffect::Fail
        );
    }

    #[test]
    fn wasapi_device_changes_reroute_instead_of_failing() {
        // WASAPI never sends DeviceChanged. A new default arrives as StreamInvalidated and the
        // removal of the last default as DeviceNotAvailable; both take the reroute path so
        // `previous_id_present` decides between carrying on and pausing.
        assert_eq!(
            classify_error(cpal::ErrorKind::StreamInvalidated, AudioHost::Wasapi),
            ErrorEffect::Reroute
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceNotAvailable, AudioHost::Wasapi),
            ErrorEffect::Reroute
        );
        // Those errors keep their old meaning on hosts where they are not route changes.
        assert_eq!(
            classify_error(cpal::ErrorKind::StreamInvalidated, AudioHost::Generic),
            ErrorEffect::Fail
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceNotAvailable, AudioHost::Generic),
            ErrorEffect::Fail
        );
        assert_eq!(
            decide_change(false, true, false, true),
            OutputDecision::SwitchAndKeepPlaying
        );
        assert_eq!(
            decide_change(false, true, false, false),
            OutputDecision::SwitchAndPause
        );
    }

    #[test]
    fn pipewire_device_removal_reroutes_instead_of_failing() {
        // With cpal's pipewire feature on Linux the host follows the default sink. A change of
        // default arrives as DeviceChanged and its removal as DeviceNotAvailable. Both must take
        // the reroute path so a plugged-in device keeps playing and an unplugged one pauses.
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceChanged, AudioHost::Linux),
            ErrorEffect::Reroute
        );
        assert_eq!(
            classify_error(cpal::ErrorKind::DeviceNotAvailable, AudioHost::Linux),
            ErrorEffect::Reroute
        );
        // A PipeWire xrun still does not fail the stream.
        assert_eq!(
            classify_error(cpal::ErrorKind::Xrun, AudioHost::Linux),
            ErrorEffect::Ignore
        );
        assert_eq!(
            decide_change(false, true, false, true),
            OutputDecision::SwitchAndKeepPlaying
        );
        assert_eq!(
            decide_change(false, true, false, false),
            OutputDecision::SwitchAndPause
        );
    }

    #[test]
    fn transient_output_errors_are_logged_at_most_every_two_seconds() {
        assert!(transient_due(0, 0));
        assert!(!transient_due(1, TRANSIENT_LOG_INTERVAL_MS));
        assert!(transient_due(1, TRANSIENT_LOG_INTERVAL_MS + 1));
        assert!(!transient_due(
            TRANSIENT_LOG_INTERVAL_MS,
            TRANSIENT_LOG_INTERVAL_MS + 1
        ));
    }

    #[test]
    fn buffer_choices_follow_the_host() {
        let choices = buffer_choices(Some((128, 2_048)));
        #[cfg(target_os = "linux")]
        assert_eq!(
            choices,
            vec![BufferSizeChoice::Default, BufferSizeChoice::Fixed(1_024)]
        );
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            choices,
            vec![BufferSizeChoice::Fixed(256), BufferSizeChoice::Default]
        );
    }

    #[test]
    fn buffer_choices_fit_a_narrow_range_and_always_offer_a_fallback() {
        let narrow = buffer_choices(Some((512, 512)));
        #[cfg(target_os = "linux")]
        assert_eq!(narrow, vec![BufferSizeChoice::Default]);
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            narrow,
            vec![BufferSizeChoice::Fixed(512), BufferSizeChoice::Default]
        );

        let unknown = buffer_choices(None);
        #[cfg(target_os = "linux")]
        assert_eq!(
            unknown,
            vec![BufferSizeChoice::Default, BufferSizeChoice::Fixed(1_024)]
        );
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            unknown,
            vec![BufferSizeChoice::Fixed(256), BufferSizeChoice::Default]
        );
    }
}
