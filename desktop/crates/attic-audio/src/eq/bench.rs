//! Port of `EqBenchmarkTest` and `EqBench`: CPU cost of the equaliser, run by hand with
//! `cargo test -p attic-audio -- --ignored`. It prints measurements; it writes no files.

use std::time::Instant;

use crate::effect::{AudioEffect, EffectParam};
use crate::eq::test_audio::report;
use crate::eq::{EqCurve, EqualiserEffect};

const RATE: u32 = 48_000;
const SECONDS: usize = 60;
const CHANNELS: usize = 2;

fn noise() -> Vec<i16> {
    let mut seed = 11u32;
    (0..RATE as usize * SECONDS * CHANNELS)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as i64 % 24_001 - 12_000) as i16
        })
        .collect()
}

fn make(curve: Option<&EqCurve>) -> EqualiserEffect {
    let mut effect = EqualiserEffect::new();
    effect.configure(RATE, CHANNELS);
    effect.set_param(&EffectParam::EqGains(curve.map(|c| c.gains().to_vec())));
    effect.reset();
    effect
}

/// Returns nanoseconds per buffer.
fn time(
    effect: &mut EqualiserEffect,
    data: &[i16],
    buffer_frames: usize,
    mut before: impl FnMut(usize, &mut EqualiserEffect),
) -> f64 {
    let frames = data.len() / CHANNELS;
    let buffers = frames / buffer_frames;
    let mut sink = 0.0f64;
    let start = Instant::now();
    for i in 0..buffers {
        before(i, effect);
        let begin = i * buffer_frames * CHANNELS;
        let mut block: Vec<f32> = data[begin..begin + buffer_frames * CHANNELS]
            .iter()
            .map(|&v| v as f32 / 32768.0)
            .collect();
        effect.process(&mut block);
        sink += block[block.len() / 2] as f64;
    }
    let elapsed = start.elapsed().as_nanos() as f64;
    assert!(sink.is_finite());
    elapsed / buffers as f64
}

#[test]
#[ignore = "timing benchmark; run with --ignored on a quiet machine"]
fn cost_per_buffer() {
    let data = noise();
    let curve =
        EqCurve::from_slice(&[5.0, -3.0, 4.0, -2.0, 1.5, -6.0, 3.0, -1.0, 6.0, 2.0]).unwrap();
    let other =
        EqCurve::from_slice(&[-2.0, 4.0, -3.0, 6.0, -1.0, 2.0, -4.0, 5.0, -2.0, 3.0]).unwrap();
    let mut lines = vec![format!(
        "{:26} {:>8} {:>12} {:>12} {:>12} {:>10}",
        "case", "buffer", "ns/buffer", "ns/frame", "ns/sample", "% of core"
    )];

    for buffer_frames in [1024, 4096] {
        let real_time_ns = buffer_frames as f64 * 1e9 / RATE as f64;
        let mut row = |name: &str, ns_per_buffer: f64| {
            lines.push(format!(
                "{name:<26} {buffer_frames:>8} {ns_per_buffer:>12.0} {:>12.2} {:>12.3} {:>10.3}",
                ns_per_buffer / buffer_frames as f64,
                ns_per_buffer / (buffer_frames * CHANNELS) as f64,
                100.0 * ns_per_buffer / real_time_ns
            ));
        };
        let mut flat = make(Some(&EqCurve::FLAT));
        time(&mut flat, &data, buffer_frames, |_, _| {});
        let ns = time(&mut flat, &data, buffer_frames, |_, _| {});
        row("eq flat", ns);

        let mut ten = make(Some(&curve));
        time(&mut ten, &data, buffer_frames, |_, _| {});
        let ns = time(&mut ten, &data, buffer_frames, |_, _| {});
        row("eq 10-band curve", ns);

        let mut glide = make(Some(&curve));
        time(&mut glide, &data, buffer_frames, |_, _| {});
        let ns = time(&mut glide, &data, buffer_frames, |i, effect| {
            let gains = if i % 2 == 0 {
                curve.gains()
            } else {
                other.gains()
            };
            effect.set_param(&EffectParam::EqGains(Some(gains.to_vec())));
        });
        row("eq glide every buffer", ns);
    }
    report("bench", &lines);
}
