//! Decoding one song to interleaved f32 PCM with symphonia.
//!
//! Gapless trimming is left on: symphonia drops the encoder delay and padding that MP3 and AAC
//! add, so two files joined at a sample boundary really do meet at that boundary. Seeking is
//! accurate to one decoded frame: the demuxer lands on a packet at or before the requested time
//! and the frames before the target are discarded here.

use std::path::Path;

use symphonia::core::codecs::audio::{AudioCodecId, AudioDecoder, AudioDecoderOptions, well_known};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};
use thiserror::Error;

/// A file could not be opened, identified or decoded.
#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("cannot open the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot read the file: {0}")]
    Format(#[from] SymphoniaError),
    #[error("no audio track in the file")]
    NoAudioTrack,
    #[error("the audio track has no sample rate")]
    NoSampleRate,
    #[error("the audio track has no channel layout")]
    NoChannels,
    #[error("{0} is not decoded by this build of symphonia")]
    UnsupportedCodec(String),
    #[error("a frame has no samples")]
    EmptyFrame,
    #[error("resampling failed: {0}")]
    Resample(String),
}

/// A streaming decoder for one file. Frames are handed out in native-channel interleaved f32;
/// [`Decoder::read`] maps them onto whatever channel count the output uses.
pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    sample_rate: u32,
    channels: usize,
    frames: u64,
    ready: Vec<f32>,
    ready_offset: usize,
    scratch: Vec<f32>,
    mapped: Vec<f32>,
    position_frames: u64,
    eof: bool,
}

impl Decoder {
    /// Opens `path`, picks its default audio track and prepares a gapless decoder.
    pub fn open(path: &Path) -> Result<Self, DecodeError> {
        let source = std::fs::File::open(path)?;
        let mut hint = symphonia::core::formats::probe::Hint::new();
        if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(extension);
        }
        let stream = MediaSourceStream::new(Box::new(source), Default::default());
        let format_opts = FormatOptions::default().prebuild_seek_index(true);
        let format = symphonia::default::get_probe().probe(
            &hint,
            stream,
            format_opts,
            MetadataOptions::default(),
        )?;
        let (track_id, time_base, num_frames, duration, params) = {
            let track = format
                .default_track(TrackType::Audio)
                .ok_or(DecodeError::NoAudioTrack)?;
            let params = track
                .codec_params
                .as_ref()
                .and_then(|p| p.audio())
                .ok_or(DecodeError::NoAudioTrack)?
                .clone();
            (
                track.id,
                track.time_base,
                track.num_frames,
                track.duration,
                params,
            )
        };
        if params.codec == well_known::CODEC_ID_OPUS {
            return Err(DecodeError::UnsupportedCodec("Opus".to_owned()));
        }
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&params, &AudioDecoderOptions::default().gapless(true))
            .map_err(|_| DecodeError::UnsupportedCodec(describe_codec(params.codec)))?;
        let sample_rate = params.sample_rate.ok_or(DecodeError::NoSampleRate)?;
        let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(0);
        if channels == 0 {
            return Err(DecodeError::NoChannels);
        }
        let frames = track_frames(num_frames, duration, time_base, sample_rate);
        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            sample_rate,
            channels,
            frames,
            ready: Vec::new(),
            ready_offset: 0,
            scratch: Vec::new(),
            mapped: Vec::new(),
            position_frames: 0,
            eof: false,
        })
    }

    /// The file's decoded sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The number of channels in the decoded stream.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The playable frame count, excluding encoder delay and padding.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The playable duration in milliseconds.
    pub fn duration_ms(&self) -> i64 {
        ms_from_frames(self.frames, self.sample_rate)
    }

    /// The frame the next call to [`Decoder::read`] will return.
    pub fn position_frames(&self) -> u64 {
        self.position_frames
    }

    /// True once every playable frame has been handed out.
    pub fn is_eof(&self) -> bool {
        self.eof && self.ready_offset >= self.ready.len()
    }

    /// Reads up to `frames` frames, mapped to `out_channels` interleaved channels.
    ///
    /// The returned slice is valid until the next call to `read` or `seek`.
    pub fn read(&mut self, frames: usize, out_channels: usize) -> Result<&[f32], DecodeError> {
        if frames == 0 || out_channels == 0 || self.is_eof() {
            return Ok(&[]);
        }
        self.fill(frames)?;
        let available = (self.ready.len() - self.ready_offset) / self.channels;
        let count = frames.min(available);
        let start = self.ready_offset;
        let end = start + count * self.channels;
        let native = &self.ready[start..end];
        self.mapped = map_channels(native, self.channels, out_channels);
        self.ready_offset = end;
        self.position_frames += count as u64;
        if self.ready_offset > 0 && self.ready_offset == self.ready.len() {
            self.ready.clear();
            self.ready_offset = 0;
        }
        Ok(&self.mapped)
    }

    /// Moves to `frames` from the start of the playable audio. The read after this call starts
    /// exactly at that frame, even when the demuxer could only seek to an earlier packet.
    pub fn seek(&mut self, frames: u64, out_channels: usize) -> Result<(), DecodeError> {
        let target = frames.min(self.frames);
        let seconds = target as f64 / f64::from(self.sample_rate);
        let time = Time::try_from_secs_f64(seconds).ok_or(DecodeError::EmptyFrame)?;
        let seeked = self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(self.track_id),
            },
        )?;
        self.decoder.reset();
        self.ready.clear();
        self.ready_offset = 0;
        self.scratch.clear();
        self.position_frames = 0;
        self.eof = false;
        let actual = self.frame_from_timestamp(seeked.actual_ts);
        if actual < target {
            let skip = (target - actual) as usize;
            let mut left = skip;
            while left > 0 {
                let n = left.min(4096);
                let got = self.read(n, out_channels)?.len() / out_channels.max(1);
                if got == 0 {
                    break;
                }
                left -= got;
            }
        }
        self.position_frames = target;
        Ok(())
    }

    fn frame_from_timestamp(&self, ts: symphonia::core::units::Timestamp) -> u64 {
        match self.time_base {
            Some(base) => {
                let seconds = base
                    .calc_time(ts)
                    .map(|time| time.as_nanos() as f64 / 1_000_000_000.0)
                    .unwrap_or(0.0);
                (seconds * f64::from(self.sample_rate)).round().max(0.0) as u64
            }
            None => ts.get().max(0) as u64,
        }
    }

    fn fill(&mut self, frames: usize) -> Result<(), DecodeError> {
        let have = (self.ready.len() - self.ready_offset) / self.channels;
        if have >= frames || self.eof {
            return Ok(());
        }
        let mut failures = 0;
        while have < frames && !self.eof {
            let packet = match self.format.next_packet()? {
                Some(packet) => packet,
                None => {
                    self.eof = true;
                    break;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buffer) => {
                    failures = 0;
                    let channels = buffer.spec().channels().count();
                    let count = buffer.frames();
                    if channels == 0 || count == 0 {
                        continue;
                    }
                    self.scratch.resize(count * channels, 0.0);
                    buffer.copy_to_slice_interleaved::<f32, _>(&mut self.scratch);
                    let samples = map_channels(&self.scratch, channels, self.channels);
                    self.ready.extend_from_slice(&samples);
                }
                Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => {
                    failures += 1;
                    if failures > 64 {
                        return Err(DecodeError::Format(SymphoniaError::DecodeError(
                            "too many undecodable packets in a row",
                        )));
                    }
                }
                Err(SymphoniaError::ResetRequired) => self.decoder.reset(),
                Err(err) => return Err(DecodeError::Format(err)),
            }
        }
        Ok(())
    }
}

fn track_frames(
    count: Option<u64>,
    duration: Option<symphonia::core::units::Duration>,
    time_base: Option<TimeBase>,
    sample_rate: u32,
) -> u64 {
    if let Some(count) = count {
        return count;
    }
    match (duration, time_base) {
        (Some(duration), Some(base)) => {
            let seconds = base
                .calc_duration(duration)
                .map(|time| time.as_nanos() as f64 / 1_000_000_000.0)
                .unwrap_or(0.0);
            (seconds * f64::from(sample_rate)).round().max(0.0) as u64
        }
        _ => 0,
    }
}

fn ms_from_frames(frames: u64, sample_rate: u32) -> i64 {
    (frames as f64 * 1000.0 / f64::from(sample_rate)).round() as i64
}

fn describe_codec(codec: AudioCodecId) -> String {
    format!("codec {codec}")
}

/// Maps source channels onto the destination layout. Mono is duplicated, a downmix averages or
/// combines speakers by their standard order, and a surround stream folded to stereo keeps the
/// front and centre channels audible without overflowing.
fn map_channels(input: &[f32], from: usize, to: usize) -> Vec<f32> {
    if from == 0 || to == 0 {
        return Vec::new();
    }
    if from == to {
        return input.to_vec();
    }
    let frames = input.len() / from;
    let mut output = vec![0.0; frames * to];
    for frame in 0..frames {
        let src = &input[frame * from..(frame + 1) * from];
        let dst = &mut output[frame * to..(frame + 1) * to];
        for (out_index, sample) in dst.iter_mut().enumerate() {
            *sample = mix_sample(src, from, out_index, to);
        }
    }
    output
}

fn mix_sample(src: &[f32], from: usize, out_index: usize, to: usize) -> f32 {
    if from == 1 {
        return src[0];
    }
    if to == 1 {
        return src.iter().copied().sum::<f32>() / from as f32;
    }
    if from == 2 {
        let left = src[0];
        let right = src[1];
        return match out_index {
            0 => left,
            1 => right,
            2 => 0.5 * (left + right),
            3 => 0.25 * (left + right),
            i if i % 2 == 0 => 0.5 * left,
            _ => 0.5 * right,
        };
    }
    // Standard speaker order: left, right, centre, LFE, rear left, rear right, ...
    let left = source_channel(src, from, 0);
    let right = source_channel(src, from, 1);
    match out_index {
        0 => {
            left + 0.7079 * source_channel(src, from, 2)
                + 0.5 * source_channel(src, from, 4)
                + 0.3536 * source_channel(src, from, 3)
        }
        1 => {
            right
                + 0.7079 * source_channel(src, from, 2)
                + 0.5 * source_channel(src, from, 5)
                + 0.3536 * source_channel(src, from, 3)
        }
        2 => source_channel(src, from, 2),
        3 => source_channel(src, from, 3),
        i => source_channel(src, from, i),
    }
}

fn source_channel(src: &[f32], from: usize, index: usize) -> f32 {
    if index >= from { 0.0 } else { src[index] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_is_duplicated_and_stereo_is_averaged() {
        assert_eq!(
            map_channels(&[0.25, -0.5], 1, 2),
            vec![0.25, 0.25, -0.5, -0.5]
        );
        let mono = map_channels(&[0.8, 0.4], 2, 1);
        assert!((mono[0] - 0.6).abs() < 1e-6);
        assert_eq!(map_channels(&[1.0, 2.0], 2, 2), vec![1.0, 2.0]);
    }

    #[test]
    fn surround_folds_to_stereo_without_losing_the_centre() {
        let frames = map_channels(&[1.0, 0.0, 0.5, 0.0, 0.0, 0.0], 6, 2);
        assert!((frames[0] - 1.353_95).abs() < 1e-5);
        assert!((frames[1] - 0.353_95).abs() < 1e-5);
    }
}
