//! Opus decoding for symphonia, backed by a statically linked libopus.
//!
//! Symphonia's Ogg demuxer emits Opus packets and puts the `OpusHead` in the codec parameters'
//! extra data. This decoder reads that header for the channel mapping, pre-skip and output gain,
//! decodes packets at 48 kHz, and trims the delay and padding the demuxer marks on the packets.

use std::sync::LazyLock;

use symphonia::core::{
    audio::{
        AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, GenericAudioBufferRef, layouts,
    },
    codecs::{
        CodecInfo,
        audio::{
            AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
            well_known::CODEC_ID_OPUS,
        },
        registry::{CodecRegistry, RegisterableAudioDecoder, SupportedAudioCodec},
    },
    errors::{Error, Result, decode_error, unsupported_error},
    packet::PacketRef,
    units::{Duration, Timestamp},
};
use symphonia_adapter_libopus::OpusDecoder as LibopusDecoder;

/// Maximum decoded frame size at 48 kHz: 120 ms of audio.
const MAX_FRAMES: usize = 5760;
/// A codec registry with symphonia's enabled codecs plus Opus. Use this wherever Attic opens an
/// audio file instead of `symphonia::default::get_codecs()`.
pub fn codecs() -> &'static CodecRegistry {
    static REGISTRY: LazyLock<CodecRegistry> = LazyLock::new(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<OpusDecoder>();
        registry
    });
    &REGISTRY
}

/// The `OpusHead` fields needed to decode and present a stream.
#[derive(Debug, Clone)]
struct Header {
    channels: usize,
    pre_skip: usize,
    gain_db: f32,
    streams: usize,
    coupled: usize,
    mapping: Vec<u8>,
}

fn parse_header(extra: &[u8]) -> Result<Header> {
    if extra.len() < 19 || &extra[..8] != b"OpusHead" {
        return decode_error("opus: missing or invalid identification header");
    }
    if extra[8] > 15 {
        return unsupported_error("opus: unsupported mapping version");
    }
    let channels = usize::from(extra[9]);
    if channels == 0 {
        return decode_error("opus: zero channels");
    }
    let pre_skip = usize::from(u16::from_le_bytes([extra[10], extra[11]]));
    let gain_db = f32::from(i16::from_le_bytes([extra[16], extra[17]])) / 256.0;
    let family = extra[18];
    let (streams, coupled, mapping) = match family {
        0 => match channels {
            1 => (1, 0, vec![0]),
            2 => (1, 1, vec![0, 1]),
            _ => return unsupported_error("opus: invalid channel count for mapping family 0"),
        },
        1 => {
            if extra.len() < 21 + channels {
                return decode_error("opus: truncated channel mapping");
            }
            let streams = usize::from(extra[19]);
            let coupled = usize::from(extra[20]);
            if streams == 0 || coupled > streams {
                return decode_error("opus: invalid stream counts");
            }
            (streams, coupled, extra[21..21 + channels].to_vec())
        }
        _ => return unsupported_error("opus: unsupported channel mapping family"),
    };
    Ok(Header {
        channels,
        pre_skip,
        gain_db,
        streams,
        coupled,
        mapping,
    })
}

/// Splits one Opus packet into its elementary streams. Family 0 has a single stream and uses the
/// whole packet; family 1 prefixes every stream but the last with its length (RFC 7845, §5.1).
fn split_packet<'a>(packet: &'a [u8], streams: usize, out: &mut Vec<&'a [u8]>) -> Result<()> {
    out.clear();
    if streams == 1 {
        out.push(packet);
        return Ok(());
    }
    let mut rest = packet;
    for _ in 0..streams - 1 {
        let (len, prefix) = match rest.first() {
            Some(&first) if first < 252 => (usize::from(first), 1),
            Some(&first) if rest.len() >= 2 => (usize::from(first) + 4 * usize::from(rest[1]), 2),
            Some(_) | None => return decode_error("opus: truncated multistream packet"),
        };
        if prefix + len > rest.len() {
            return decode_error("opus: invalid multistream packet length");
        }
        out.push(&rest[prefix..prefix + len]);
        rest = &rest[prefix + len..];
    }
    out.push(rest);
    Ok(())
}

/// A symphonia `AudioDecoder` for Opus-in-Ogg streams.
pub struct OpusDecoder {
    params: AudioCodecParameters,
    opts: AudioDecoderOptions,
    /// One libopus decoder per elementary stream. Coupled streams decode two channels.
    decoders: Vec<Box<dyn AudioDecoder>>,
    stream_channels: Vec<usize>,
    sub_packets: Vec<Vec<f32>>,
    buffer: AudioBuffer<f32>,
    interleaved: Vec<f32>,
    header: Header,
    gain: f32,
    /// Samples still to discard from the front of the stream.
    skip_remaining: usize,
}

impl OpusDecoder {
    /// Builds a decoder from the Ogg Opus codec parameters.
    pub fn try_new(params: &AudioCodecParameters, opts: &AudioDecoderOptions) -> Result<Self> {
        if params.codec != CODEC_ID_OPUS {
            return unsupported_error("opus: wrong codec");
        }
        let extra = params
            .extra_data
            .as_deref()
            .ok_or(Error::DecodeError("opus: missing identification header"))?;
        let header = parse_header(extra)?;
        let channels = params
            .channels
            .clone()
            .filter(|channels| channels.count() == header.channels)
            .ok_or(Error::DecodeError(
                "opus: channel count disagrees with the header",
            ))?;

        let mut decoders = Vec::with_capacity(header.streams);
        let mut stream_channels = Vec::with_capacity(header.streams);
        let mut sub_packets = Vec::with_capacity(header.streams);
        for stream in 0..header.streams {
            let width = if stream < header.coupled { 2 } else { 1 };
            let layout = if width == 2 {
                layouts::CHANNEL_LAYOUT_STEREO
            } else {
                layouts::CHANNEL_LAYOUT_MONO
            };
            // No extra data here: the sub-decoders must not trim the pre-skip themselves.
            let mut sub_params = AudioCodecParameters::new();
            sub_params
                .for_codec(CODEC_ID_OPUS)
                .with_sample_rate(48_000)
                .with_channels(layout);
            let decoder = LibopusDecoder::try_registry_new(&sub_params, opts)?;
            decoders.push(decoder);
            stream_channels.push(width);
            sub_packets.push(vec![0.0; MAX_FRAMES * width]);
        }

        let gain = 10.0_f32.powf(header.gain_db / 20.0);
        let skip_remaining = if opts.gapless { header.pre_skip } else { 0 };
        Ok(Self {
            params: params.clone(),
            opts: *opts,
            decoders,
            stream_channels,
            sub_packets,
            buffer: AudioBuffer::new(AudioSpec::new(48_000, channels), MAX_FRAMES),
            interleaved: vec![0.0; MAX_FRAMES * header.channels],
            header,
            gain,
            skip_remaining,
        })
    }

    fn stream_for_slot(&self, slot: u8) -> Option<(usize, usize)> {
        let slot = usize::from(slot);
        let coupled_slots = 2 * self.header.coupled;
        if slot < coupled_slots {
            Some((slot / 2, slot % 2))
        } else {
            let stream = self.header.coupled + slot - coupled_slots;
            (stream < self.decoders.len()).then_some((stream, 0))
        }
    }
}

impl AudioDecoder for OpusDecoder {
    fn reset(&mut self) {
        for decoder in &mut self.decoders {
            decoder.reset();
        }
        self.buffer.clear();
        // A seek lands on a packet, and the demuxer's timestamp for that packet is in the same
        // encoded-timeline units as the stream start. Discard the pre-skip again so the first
        // sample handed out after the seek is the one the timestamp names.
        self.skip_remaining = if self.opts.gapless {
            self.header.pre_skip
        } else {
            0
        };
    }

    fn codec_info(&self) -> &CodecInfo {
        &SUPPORTED[0].info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        if packet.data.is_empty() {
            self.buffer.clear();
            return decode_error("opus: an empty packet is packet loss");
        }
        let mut parts = Vec::with_capacity(self.header.streams);
        if let Err(err) = split_packet(packet.data, self.header.streams, &mut parts) {
            self.buffer.clear();
            return Err(err);
        }
        let mut frames = None;
        for (stream, part) in parts.iter().enumerate() {
            if part.is_empty() {
                self.buffer.clear();
                return decode_error("opus: a stream is missing from the packet");
            }
            let sub = PacketRef::new(0, Timestamp::ZERO, Duration::ZERO, part);
            let decoded = match self.decoders[stream].decode_ref(&sub) {
                Ok(decoded) => decoded,
                Err(_) => {
                    self.buffer.clear();
                    return decode_error("opus: undecodable packet");
                }
            };
            let count = decoded.frames();
            if count == 0 || count > MAX_FRAMES || frames.is_some_and(|first| first != count) {
                self.buffer.clear();
                return decode_error("opus: inconsistent stream lengths");
            }
            frames = Some(count);
            let width = self.stream_channels[stream];
            let n = count * width;
            decoded.copy_to_slice_interleaved::<f32, _>(&mut self.sub_packets[stream][..n]);
        }

        let Some(frames) = frames else {
            self.buffer.clear();
            return decode_error("opus: packet decoded no samples");
        };
        let channels = self.header.channels;
        for (channel, &slot) in self.header.mapping.iter().enumerate() {
            let Some((stream, source)) = self.stream_for_slot(slot) else {
                for sample in self.interleaved[channel..frames * channels]
                    .iter_mut()
                    .step_by(channels)
                {
                    *sample = 0.0;
                }
                continue;
            };
            let width = self.stream_channels[stream];
            let src = &self.sub_packets[stream];
            for frame in 0..frames {
                self.interleaved[frame * channels + channel] =
                    src[frame * width + source] * self.gain;
            }
        }

        self.buffer.clear();
        self.buffer.render_uninit(Some(frames));
        for channel in 0..channels {
            let plane = self
                .buffer
                .plane_mut(channel)
                .ok_or(Error::DecodeError("opus: missing audio plane"))?;
            for (frame, dst) in plane.iter_mut().enumerate() {
                *dst = self.interleaved[frame * channels + channel];
            }
        }

        if self.opts.gapless {
            let mut start = usize::try_from(packet.trim_start.get()).unwrap_or(0);
            let skip = self.skip_remaining.min(frames);
            self.skip_remaining -= skip;
            start = start.saturating_add(skip).min(frames);
            let end = usize::try_from(packet.trim_end.get())
                .unwrap_or(0)
                .min(frames - start);
            self.buffer.trim(start, end);
        }
        Ok(self.buffer.as_generic_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buffer.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for OpusDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>> {
        Ok(Box::new(Self::try_new(params, opts)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        &SUPPORTED
    }
}

static SUPPORTED: [SupportedAudioCodec; 1] = [SupportedAudioCodec {
    id: CODEC_ID_OPUS,
    info: CodecInfo {
        short_name: "opus",
        long_name: "Opus",
        profiles: &[],
    },
}];

#[cfg(test)]
mod tests;
