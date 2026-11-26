//! The cpal output stream: a lock-free ring of mixed f32 frames, read by the device callback.
//!
//! Nothing in the callback locks, allocates or touches a file. The engine's mixer thread writes
//! into the producer end; the callback pops samples and writes silence on an underrun. The host
//! is polled from the engine thread for a new default device, because cpal has no portable
//! device-change notification that works across all hosts.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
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
    /// The default device (or its format) changed; the stream was reopened on it.
    Reopened(OutputFormat, Producer<f32>),
    /// The device in use went away.
    Lost(String),
}

/// Space for about 0.7 s of stereo audio at 48 kHz. The mixer keeps roughly half that decoded.
const RING_CAPACITY: usize = 65_536;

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
        if !rerouted && self.failed.swap(false, Ordering::AcqRel) {
            if !self.lost {
                self.lost = true;
                return OutputChange::Lost("the output stream reported a device error".to_owned());
            }
            return OutputChange::None;
        }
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
        if rerouted || id != self.device || format != self.format {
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
                    // stream. Playback resumes from the mixer's current position.
                    OutputChange::Reopened(new_format, producer)
                }
                Err(err) => {
                    self.device = id;
                    self.lost_once(&err.to_string())
                }
            }
        } else {
            OutputChange::None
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
    let sample_format = config.sample_format();
    let mut stream_config = StreamConfig {
        channels: config.channels(),
        sample_rate: config.sample_rate(),
        buffer_size: cpal::BufferSize::Default,
    };
    if let cpal::SupportedBufferSize::Range { min, max } = config.buffer_size() {
        let preferred = 256;
        stream_config.buffer_size = cpal::BufferSize::Fixed(preferred.clamp(*min, *max));
    }
    let id = device.id().ok();
    let (producer, mut consumer) = RingBuffer::<f32>::new(RING_CAPACITY);
    let failed = Arc::new(AtomicBool::new(false));
    let changed = Arc::new(AtomicBool::new(false));
    let callback_failed = Arc::clone(&failed);
    let callback_changed = Arc::clone(&changed);
    let channels = usize::from(stream_config.channels);
    let stream = device
        .build_output_stream_raw(
            stream_config,
            sample_format,
            move |data: &mut Data, _info| fill_output(data, &mut consumer, channels, sample_format),
            move |error| {
                if error.kind() == cpal::ErrorKind::DeviceChanged {
                    callback_changed.store(true, Ordering::Relaxed);
                } else {
                    callback_failed.store(true, Ordering::Relaxed);
                }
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
