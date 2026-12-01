use std::{path::Path, path::PathBuf, time::Instant};

use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
    packet::PacketRef,
    units::{Duration, Timestamp},
};

use super::{OpusDecoder, codecs, parse_header};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/audio")
        .join(name)
}

/// Reads the 32-bit float WAV ffmpeg wrote as the reference decode.
fn read_reference(path: &Path) -> (u32, usize, Vec<f32>) {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let mut pos = 12;
    let mut rate = 0;
    let mut channels = 0;
    let mut samples = Vec::new();
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &bytes[pos + 8..pos + 8 + len];
        match id {
            b"fmt " => {
                assert_eq!(
                    u16::from_le_bytes(body[..2].try_into().unwrap()),
                    3,
                    "not float WAV"
                );
                channels = usize::from(u16::from_le_bytes(body[2..4].try_into().unwrap()));
                rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            }
            b"data" => {
                samples = body
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f32::from_le_bytes(*c))
                    .collect();
            }
            _ => (),
        }
        pos += 8 + len + (len & 1);
    }
    assert!(rate > 0 && channels > 0 && !samples.is_empty());
    (rate, channels, samples)
}

fn open(path: &Path) -> Box<dyn FormatReader> {
    let mut hint = Hint::new();
    hint.with_extension("opus");
    let stream = MediaSourceStream::new(
        Box::new(std::fs::File::open(path).unwrap()),
        Default::default(),
    );
    symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .unwrap()
}

fn decode_all(path: &Path) -> (u32, usize, Vec<f32>) {
    let mut format = open(path);
    let (track_id, params) = {
        let track = format.default_track(TrackType::Audio).unwrap();
        (
            track.id,
            track
                .codec_params
                .as_ref()
                .unwrap()
                .audio()
                .unwrap()
                .clone(),
        )
    };
    let mut decoder = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .unwrap();
    let mut samples = Vec::new();
    while let Some(packet) = format.next_packet().unwrap() {
        if packet.track_id != track_id {
            continue;
        }
        let buffer = decoder.decode(&packet).unwrap();
        let mut block = vec![0.0; buffer.samples_interleaved()];
        buffer.copy_to_slice_interleaved::<f32, _>(&mut block);
        samples.extend_from_slice(&block);
    }
    (
        params.sample_rate.unwrap(),
        params.channels.unwrap().count(),
        samples,
    )
}

fn snr(actual: &[f32], expected: &[f32]) -> f64 {
    let signal: f64 = expected.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
    let noise: f64 = actual
        .iter()
        .zip(expected)
        .map(|(a, e)| {
            let d = f64::from(*a) - f64::from(*e);
            d * d
        })
        .sum();
    if noise == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (signal / noise).log10()
    }
}

/// Best SNR for an offset of at most one 20 ms frame, and that offset in frames.
fn aligned_snr(actual: &[f32], expected: &[f32], channels: usize) -> (f64, isize) {
    let mut best = (f64::NEG_INFINITY, 0isize);
    for offset in -960..=960 {
        let (a, e) = if offset >= 0 {
            (&actual[offset as usize * channels..], expected)
        } else {
            (actual, &expected[-offset as usize * channels..])
        };
        let n = a.len().min(e.len());
        if n == 0 {
            continue;
        }
        let value = snr(&a[..n], &e[..n]);
        if value > best.0 {
            best = (value, offset);
        }
    }
    best
}

fn compare(name: &str, reference: &str, channels: usize) {
    let (rate, got_channels, decoded) = decode_all(&fixture(name));
    let (ref_rate, ref_channels, expected) = read_reference(&fixture(reference));
    assert_eq!(rate, 48_000, "{name}: sample rate");
    assert_eq!(got_channels, channels, "{name}: channels");
    assert_eq!(
        (ref_rate, ref_channels),
        (rate, channels),
        "{reference}: format"
    );
    let frames = decoded.len() / channels;
    let ref_frames = expected.len() / channels;
    let delta = frames.abs_diff(ref_frames);
    assert!(delta <= 960, "{name}: {frames} frames against {ref_frames}");
    let (value, offset) = aligned_snr(&decoded, &expected, channels);
    println!("{name}: {value:.2} dB SNR at {offset} frames, {frames} vs {ref_frames} frames");
    assert!(value > 40.0, "{name}: {value:.2} dB SNR");
}

#[test]
fn mono_matches_ffmpeg() {
    compare("tone-mono.opus", "tone-mono-ref.wav", 1);
}

#[test]
fn stereo_matches_ffmpeg() {
    compare("tone-stereo.opus", "tone-stereo-ref.wav", 2);
}

#[test]
fn seek_lands_at_the_requested_frame() {
    let target = 9600;
    // libopus rebuilds its prediction state after a reset. Let it settle before comparing.
    let warmup = 9600;
    let mut format = open(&fixture("tone-long-stereo.opus"));
    let (track_id, params) = {
        let track = format.default_track(TrackType::Audio).unwrap();
        (
            track.id,
            track
                .codec_params
                .as_ref()
                .unwrap()
                .audio()
                .unwrap()
                .clone(),
        )
    };
    let mut decoder = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .unwrap();
    let time = symphonia::core::units::Time::try_from_secs_f64(target as f64 / 48_000.0).unwrap();
    let seeked = format
        .seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(track_id),
            },
        )
        .unwrap();
    decoder.reset();
    let base = seeked.actual_ts.get().max(0) as usize;
    let skip = target - base + warmup;
    let mut seek_samples = Vec::new();
    while seek_samples.len() < (skip + 960) * 2 {
        let Some(packet) = format.next_packet().unwrap() else {
            break;
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = decoder.decode(&packet).unwrap();
        let mut block = vec![0.0; buffer.samples_interleaved()];
        buffer.copy_to_slice_interleaved::<f32, _>(&mut block);
        seek_samples.extend_from_slice(&block);
    }
    let (_, _, all) = decode_all(&fixture("tone-long-stereo.opus"));
    let value = snr(
        &seek_samples[skip * 2..(skip + 960) * 2],
        &all[(target + warmup) * 2..(target + warmup + 960) * 2],
    );
    println!("seek to {target}: {value:.2} dB SNR after a {warmup}-frame pre-roll");
    assert!(value > 40.0, "seek: {value:.2} dB SNR");
}

#[test]
fn empty_packet_is_packet_loss() {
    let (_, params) = {
        let format = open(&fixture("tone-mono.opus"));
        let track = format.default_track(TrackType::Audio).unwrap();
        (
            track.id,
            track
                .codec_params
                .as_ref()
                .unwrap()
                .audio()
                .unwrap()
                .clone(),
        )
    };
    let mut decoder = OpusDecoder::try_new(&params, &AudioDecoderOptions::default()).unwrap();
    let packet = PacketRef::new(1, Timestamp::ZERO, Duration::ZERO, &[]);
    assert!(decoder.decode_ref(&packet).is_err());
}

#[test]
fn family_one_mapping_is_supported() {
    let mut header = b"OpusHead".to_vec();
    header.extend_from_slice(&[
        1, // version
        2, // channels
        0x38, 0x01, // pre-skip 312
        0x80, 0xbb, 0, 0, // 48 kHz
        0, 0, // gain
        1, // mapping family
        2, // streams
        0, // coupled streams
        0, 1, // output channels: left, right
    ]);
    let parsed = parse_header(&header).unwrap();
    assert_eq!(parsed.channels, 2);
    assert_eq!(parsed.pre_skip, 312);
    assert_eq!(
        (parsed.streams, parsed.coupled, &parsed.mapping[..]),
        (2, 0, &[0, 1][..])
    );
}

#[test]
fn bad_headers_are_rejected() {
    assert!(parse_header(b"not an opus header").is_err());
    let mut header = b"OpusHead".to_vec();
    header.extend_from_slice(&[1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
    assert!(parse_header(&header).is_err(), "family 2");
    header[9] = 3;
    header[18] = 0;
    assert!(parse_header(&header).is_err(), "three channels in family 0");
}

#[test]
#[ignore = "benchmark; set ATTIC_OPUS_BENCH_FILE to a one-minute Opus file"]
fn decode_speed_file() {
    let path = std::env::var("ATTIC_OPUS_BENCH_FILE").expect("set ATTIC_OPUS_BENCH_FILE");
    let start = Instant::now();
    let (rate, channels, samples) = decode_all(Path::new(&path));
    let elapsed = start.elapsed();
    let frames = samples.len() / channels;
    let seconds = frames as f64 / f64::from(rate);
    println!(
        "{frames} frames at {rate} Hz in {:.2}s: {:.1}x realtime",
        elapsed.as_secs_f64(),
        seconds / elapsed.as_secs_f64()
    );
}

#[test]
#[ignore = "benchmark; run with --ignored --nocapture in release mode"]
fn decode_speed_one_minute() {
    let mut format = open(&fixture("tone-mono.opus"));
    let (track_id, params) = {
        let track = format.default_track(TrackType::Audio).unwrap();
        (
            track.id,
            track
                .codec_params
                .as_ref()
                .unwrap()
                .audio()
                .unwrap()
                .clone(),
        )
    };
    let packet = loop {
        let packet = format.next_packet().unwrap().unwrap();
        if packet.track_id == track_id {
            break packet.data;
        }
    };
    let mut decoder = OpusDecoder::try_new(&params, &AudioDecoderOptions::default()).unwrap();
    let packet_ref = PacketRef::new(track_id, Timestamp::ZERO, Duration::new(960), &packet);
    let packets = 3000; // 60 seconds of 20 ms packets
    let start = Instant::now();
    for _ in 0..packets {
        decoder.decode_ref(&packet_ref).unwrap();
    }
    let elapsed = start.elapsed();
    println!(
        "{packets} packets, {:.2}s to decode 60s of audio: {:.1}x realtime",
        elapsed.as_secs_f64(),
        60.0 / elapsed.as_secs_f64()
    );
}
