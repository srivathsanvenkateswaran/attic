//! Port of analysis/PcmDecoder.kt with symphonia in place of MediaCodec. Songs are decoded once into
//! the formats the Kotlin hands its analysers: interleaved floats at the file's own rate and channels
//! for loudness, and 16 kHz mono for the transitions and the model's mel spectrogram.

use std::path::Path;

use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as SymphoniaError,
    formats::{FormatOptions, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

use crate::dsp::{LinearResampler, to_mono};

/// Stops after this much audio, so a DJ mix of several hours can't hold analysis up.
pub const MAX_SECONDS: u64 = 45 * 60;
/// The rate TransitionMeter and the model read.
pub const SAMPLE_RATE: u32 = 16_000;
/// A long mix is judged by its first twelve minutes.
pub const MODEL_MAX_SAMPLES: usize = SAMPLE_RATE as usize * 60 * 12;

#[derive(Debug, thiserror::Error)]
pub enum PcmError {
    #[error("cannot open audio file: {0}")]
    Io(#[from] std::io::Error),
    #[error("cannot read audio file: {0}")]
    Format(String),
    #[error("audio file has no audio track")]
    NoAudioTrack,
    #[error("audio track has no sample rate or channels")]
    MissingParameters,
    #[error("unsupported audio codec: {0}")]
    Unsupported(String),
}

fn format_error(error: SymphoniaError) -> PcmError {
    match error {
        SymphoniaError::Unsupported(info) => PcmError::Unsupported(info.to_string()),
        other => PcmError::Format(other.to_string()),
    }
}

/// One decode of the first audio track. `samples` are interleaved at `sample_rate`; `mono` is the
/// whole file downmixed and resampled to 16 kHz. `length_ms` comes from the file's header, before any
/// audio, and is `None` when the header doesn't say.
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
    pub mono: Vec<f32>,
    pub length_ms: Option<i64>,
}

impl DecodedAudio {
    /// The first twelve minutes of 16 kHz mono audio, which is all the model reads.
    pub fn model_samples(&self) -> &[f32] {
        &self.mono[..self.mono.len().min(MODEL_MAX_SAMPLES)]
    }
}

/// Decodes any format Attic plays to interleaved f32 plus 16 kHz mono, stopping after the Kotlin's
/// 45-minute limit on how much audio is read.
pub fn decode(path: &Path) -> Result<DecodedAudio, PcmError> {
    let source = Box::new(std::fs::File::open(path)?);
    let stream = MediaSourceStream::new(source, Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(format_error)?;
    let track = format
        .tracks()
        .iter()
        .find(|track| {
            track
                .codec_params
                .as_ref()
                .is_some_and(|params| params.is_audio())
        })
        .ok_or(PcmError::NoAudioTrack)?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or(PcmError::MissingParameters)?;
    let header_rate = params.sample_rate.ok_or(PcmError::MissingParameters)?;
    let header_channels = params
        .channels
        .as_ref()
        .map(|channels| channels.count())
        .filter(|count| *count > 0)
        .ok_or(PcmError::MissingParameters)?;
    let length_ms = header_duration_ms(track, header_rate);
    let track_id = track.id;
    let mut decoder = attic_opus::codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(format_error)?;

    let mut samples = Vec::new();
    let mut mono = Vec::new();
    let mut resampler: Option<LinearResampler> = None;
    let mut output_format: Option<(u32, usize)> = None;
    let mut frame_limit = header_rate as u64 * MAX_SECONDS;
    let mut converted = Vec::new();
    let mut frames = 0u64;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::ResetRequired) => break,
            Err(error) => return Err(format_error(error)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::ResetRequired) => break,
            Err(error) => return Err(format_error(error)),
        };
        let spec = buffer.spec();
        let rate = if spec.rate() > 0 {
            spec.rate()
        } else {
            header_rate
        };
        let channels = if spec.channels().count() > 0 {
            spec.channels().count()
        } else {
            header_channels
        };
        let output = *output_format.get_or_insert_with(|| {
            frame_limit = rate as u64 * MAX_SECONDS;
            (rate, channels)
        });
        let resampler =
            resampler.get_or_insert_with(|| LinearResampler::new(output.0, SAMPLE_RATE));
        converted.resize(buffer.samples_interleaved(), 0.0);
        buffer.copy_to_slice_interleaved(&mut converted[..]);
        samples.extend_from_slice(&converted);
        mono.extend(resampler.push(&to_mono(&converted, output.1)));
        frames += converted.len() as u64 / output.1 as u64;
        if frames >= frame_limit {
            break;
        }
    }
    let (sample_rate, channels) = output_format.unwrap_or((header_rate, header_channels));
    Ok(DecodedAudio {
        sample_rate,
        channels,
        samples,
        mono,
        length_ms,
    })
}

fn header_duration_ms(track: &symphonia::core::formats::Track, rate: u32) -> Option<i64> {
    track
        .duration
        .and_then(|duration| {
            track
                .time_base
                .and_then(|time_base| time_base.calc_duration(duration))
        })
        .map(|time| time.as_millis() as i64)
        .or_else(|| {
            track
                .num_frames
                .map(|frames| (frames as f64 * 1000.0 / rate as f64) as i64)
        })
}

/// Convenience for callers that only need the whole file's 16 kHz mono copy.
pub fn decode_mono(path: &Path) -> Result<Vec<f32>, PcmError> {
    Ok(decode(path)?.mono)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn check_tone(name: &str, channels: usize) {
        let decoded = decode(&fixture(name)).unwrap();
        assert_eq!(channels, decoded.channels, "{name}: channels");
        assert_eq!(16_000, decoded.sample_rate, "{name}: rate");
        assert!(decoded.samples.len() > 12_000, "{name}: too few samples");
        let frames = decoded.samples.len() / channels;
        assert!(
            frames.abs_diff(decoded.mono.len()) <= 2,
            "{name}: {} frames against {} mono samples",
            frames,
            decoded.mono.len()
        );
        assert!(decoded.length_ms.unwrap_or(0) > 900, "{name}: duration");
        let crossings = decoded
            .mono
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count();
        // A 440 Hz tone crosses zero 880 times a second; codecs add a little delay or padding.
        assert!(
            (760..=1020).contains(&crossings),
            "{name}: {crossings} zero crossings"
        );
        assert!(decoded.model_samples().len() <= decoded.mono.len());
    }

    #[test]
    fn decodes_mp3() {
        check_tone("tone.mp3", 1);
    }

    #[test]
    fn decodes_m4a_aac() {
        check_tone("tone.m4a", 1);
    }

    #[test]
    fn decodes_alac() {
        check_tone("tone-alac.m4a", 1);
    }

    #[test]
    fn decodes_flac() {
        check_tone("tone.flac", 1);
    }

    #[test]
    fn decodes_ogg_vorbis() {
        // The local Vorbis encoder only writes two channels.
        check_tone("tone.ogg", 2);
    }

    #[test]
    fn decodes_opus() {
        let decoded = decode(&fixture("tone-mono.opus")).unwrap();
        // Opus decodes at its native 48 kHz; the mono copy is still resampled to 16 kHz.
        assert_eq!(1, decoded.channels);
        assert_eq!(48_000, decoded.sample_rate);
        assert!(decoded.samples.len() > 40_000, "too few samples");
        assert!(decoded.mono.len() > 15_000, "too few mono samples");
        assert!(decoded.length_ms.unwrap_or(0) > 900, "duration");
        let crossings = decoded
            .mono
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count();
        assert!(
            (760..=1020).contains(&crossings),
            "{crossings} zero crossings"
        );
    }

    #[test]
    fn decodes_wav() {
        check_tone("tone.wav", 1);
    }

    #[test]
    fn decodes_stereo_aiff_to_mono() {
        check_tone("tone-stereo.aiff", 2);
    }

    #[test]
    fn an_unreadable_file_is_an_error() {
        assert!(
            decode(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("Cargo.toml")
                    .as_path()
            )
            .is_err()
        );
    }
}
