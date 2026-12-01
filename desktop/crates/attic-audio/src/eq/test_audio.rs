//! Test helpers ported from `EqTestAudio.kt`. The Android processor took 16-bit or float
//! `ByteBuffer`s; here the effect takes interleaved f32, so these helpers do the conversion with
//! the same scale, rounding and clamping Android used.

use crate::effect::{AudioEffect, EffectParam};
use crate::eq::{EqCurve, EqualiserEffect};

/// Prints measurement lines with the fixed prefix Android's `EqBench` used. Tests do not write
/// to a file: the harness captures stdout, and the build should leave no temp files behind.
pub fn report(section: &str, lines: &[String]) {
    for line in lines {
        println!("ATTIC-EQ {section} | {line}");
    }
}

/// A sine of `amplitude` (1 = full scale) on every channel.
pub fn sine(hz: f64, amplitude: f64, frames: usize, channels: usize, rate: u32) -> Vec<f32> {
    (0..frames * channels)
        .map(|i| {
            (amplitude
                * (2.0 * std::f64::consts::PI * hz * (i / channels) as f64 / rate as f64).sin())
                as f32
        })
        .collect()
}

/// Kotlin's `DoubleArray.toShorts()`.
pub fn to_shorts(x: &[f64]) -> Vec<i16> {
    x.iter()
        .map(|&v| (v * 32767.0) as i32)
        .map(|v| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16)
        .collect()
}

/// Configures an effect and starts it on a curve, with the filters at rest: the equivalent of
/// Android's `configure` followed by a flush that is not a gapless boundary.
pub fn start(effect: &mut EqualiserEffect, curve: Option<&EqCurve>, rate: u32, channels: usize) {
    effect.configure(rate, channels);
    let gains = curve.map(|c| c.gains().to_vec());
    effect.set_param(&EffectParam::EqGains(gains));
    effect.reset();
}

/// Feeds interleaved shorts in blocks and returns everything that came out.
pub fn run_shorts(
    effect: &mut EqualiserEffect,
    input: &[i16],
    channels: usize,
    buffer_frames: usize,
    mut before_buffer: impl FnMut(usize, &mut EqualiserEffect),
) -> Vec<i16> {
    assert_eq!(0, input.len() % channels);
    let frames = input.len() / channels;
    let mut out = vec![0i16; input.len()];
    let mut at = 0;
    let mut index = 0;
    while at < frames {
        let n = buffer_frames.min(frames - at);
        before_buffer(index, effect);
        index += 1;
        let mut block = vec![0.0f32; n * channels];
        for (slot, &sample) in block
            .iter_mut()
            .zip(&input[at * channels..(at + n) * channels])
        {
            *slot = sample as f32 / 32768.0;
        }
        effect.process(&mut block);
        for (slot, &value) in out[at * channels..(at + n) * channels]
            .iter_mut()
            .zip(block.iter())
        {
            let v = value as f64 * 32768.0;
            let rounded = if v >= 0.0 {
                (v + 0.5) as i32
            } else {
                (v - 0.5) as i32
            };
            *slot = rounded.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
        at += n;
    }
    out
}

/// Feeds interleaved floats in blocks and returns everything that came out.
pub fn run_floats(
    effect: &mut EqualiserEffect,
    input: &[f32],
    channels: usize,
    buffer_frames: usize,
    mut before_buffer: impl FnMut(usize, &mut EqualiserEffect),
) -> Vec<f32> {
    assert_eq!(0, input.len() % channels);
    let frames = input.len() / channels;
    let mut out = vec![0.0f32; input.len()];
    let mut at = 0;
    let mut index = 0;
    while at < frames {
        let n = buffer_frames.min(frames - at);
        before_buffer(index, effect);
        index += 1;
        let start = at * channels;
        let end = (at + n) * channels;
        out[start..end].copy_from_slice(&input[start..end]);
        effect.process(&mut out[start..end]);
        at += n;
    }
    out
}

/// RMS of shorts in sample indices `from..until`, normalised to full scale.
pub fn rms_short(x: &[i16], from: usize, until: usize) -> f64 {
    let samples = x.len();
    assert!(from < until && until <= samples);
    let sum: f64 = x[from..until]
        .iter()
        .map(|&v| (v as f64) * (v as f64))
        .sum();
    (sum / (until - from) as f64).sqrt() / 32768.0
}

/// RMS of floats in sample indices `from..until`.
pub fn rms_float(x: &[f32], from: usize, until: usize) -> f64 {
    let samples = x.len();
    assert!(from < until && until <= samples);
    let sum: f64 = x[from..until]
        .iter()
        .map(|&v| (v as f64) * (v as f64))
        .sum();
    (sum / (until - from) as f64).sqrt()
}

/// Largest sample-to-sample step on any channel between two frame positions.
pub fn max_step(x: &[i16], channels: usize, from: usize, until: usize) -> i32 {
    let mut m = 0;
    for i in from + channels..until {
        let step = (x[i] as i32 - x[i - channels] as i32).abs();
        m = m.max(step);
    }
    m
}
