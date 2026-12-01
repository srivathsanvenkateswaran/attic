//! Port of the per-sample processing in `EqualiserAudioProcessor.kt`, as an [`AudioEffect`].
//!
//! The Android class is a Media3 `AudioProcessor`; its byte buffers, encoding handling and flush
//! plumbing belong to the host. What is here is the DSP: ten band filters, an 80 ms glide between
//! curves, the pre-gain and the linked peak limiter.

use std::sync::{Arc, LazyLock};

use crate::effect::{AudioEffect, EffectParam};
use crate::eq::bands::{BAND_COUNT, EqCurve};
use crate::eq::design::EqDesign;

/// Peaks stay 1 dB under full scale, like levelling's ceiling, leaving room for the resampler.
pub const CEILING_DB: f64 = -1.0;
/// `CEILING_DB` as a linear gain.
pub static CEILING: LazyLock<f64> = LazyLock::new(|| 10.0_f64.powf(CEILING_DB / 20.0));
/// The limiter's release time constant.
pub const RELEASE_SECONDS: f64 = 0.08;
/// How long a mid-song change takes. Long enough to sound like a slider, short enough to feel live.
pub const GLIDE_SECONDS: f64 = 0.08;
/// Coefficients are recomputed every block of a glide, with the filters keeping their memory.
pub const GLIDE_BLOCK_FRAMES: usize = 64;

const LIMITER_SNAP: f64 = 1.0 - 1e-7;
const DENORMAL_GUARD: f64 = 1e-25;
const TAIL_SILENCE: f64 = 1e-12;

/// A ten-band graphic equaliser on one voice's audio, at any sample rate and channel count.
///
/// Filters run as transposed direct form II with double coefficients and state. In float, the
/// 31 Hz filter at 48 kHz has its poles within 0.003 of the unit circle and its state words cancel
/// each other; measured error was about -58 dBFS RMS at +12 dB, far above 16-bit's -96 dBFS floor.
/// In double it is below -150 dBFS.
///
/// Headroom: a pre-gain takes back the curve's peak response, and a peak limiter catches what that
/// misses. The limiter is linked across channels, attacks on the sample that would cross the
/// ceiling and releases over 80 ms. A flat or missing curve copies audio through untouched, at no
/// cost. `process` never allocates: its state and channel scratch are sized by `configure`.
pub struct EqualiserEffect {
    design: Option<Arc<EqDesign>>,
    sample_rate: u32,
    channels: usize,
    target: Option<EqCurve>,

    gains: [f64; BAND_COUNT],
    glide_from: [f64; BAND_COUNT],
    glide_to: [f64; BAND_COUNT],
    pre_now_db: f64,
    pre_from_db: f64,
    pre_to_db: f64,
    glide_frames: usize,
    glide_done: usize,

    /// b0, b1, b2, a1, a2 per band.
    coeffs: [f64; 5 * BAND_COUNT],
    /// Whether a band does anything: a gain other than 0 dB, or memory still ringing out after one.
    live: [bool; BAND_COUNT],
    /// Two state words per band per channel: index (band * channels + channel) * 2.
    state: Vec<f64>,
    /// Post-filter samples of one frame, held until the linked limiter's peak is known.
    channel_work: Vec<f64>,

    limiter_gain: f64,
    release: f64,
}

impl Default for EqualiserEffect {
    fn default() -> Self {
        Self {
            design: None,
            sample_rate: 0,
            channels: 0,
            target: None,
            gains: [0.0; BAND_COUNT],
            glide_from: [0.0; BAND_COUNT],
            glide_to: [0.0; BAND_COUNT],
            pre_now_db: 0.0,
            pre_from_db: 0.0,
            pre_to_db: 0.0,
            glide_frames: 0,
            glide_done: 0,
            coeffs: [0.0; 5 * BAND_COUNT],
            live: [false; BAND_COUNT],
            state: Vec::new(),
            channel_work: Vec::new(),
            limiter_gain: 1.0,
            release: 0.0,
        }
    }
}

impl EqualiserEffect {
    /// A new bypassed effect.
    pub fn new() -> Self {
        Self::default()
    }

    /// The curve now applied or being glided to, or `None` when the equaliser leaves audio alone.
    pub fn applied_curve(&self) -> Option<&EqCurve> {
        self.target.as_ref()
    }

    /// The pre-gain for the applied curve, in dB: zero or negative.
    pub fn pre_gain_db(&self) -> f32 {
        self.pre_to_db as f32
    }

    /// Applies the setting with the filters at rest, from the next sample: the first item of a
    /// stream, or a seek. Android did this at every flush that was not a gapless boundary.
    fn jump_to(&mut self, design: &EqDesign) {
        let filter_gains = match self.target {
            Some(curve) => design.filter_gains_db(&curve),
            None => [0.0; BAND_COUNT],
        };
        self.gains = filter_gains;
        self.glide_from = filter_gains;
        self.glide_to = filter_gains;
        self.pre_now_db = design.pre_gain_db(&filter_gains);
        self.pre_to_db = self.pre_now_db;
        self.glide_frames = 0;
        self.glide_done = 0;
        for b in 0..BAND_COUNT {
            design.coefficients(b, self.gains[b], &mut self.coeffs, 5 * b);
            self.live[b] = self.gains[b] != 0.0;
        }
    }

    /// Starts an 80 ms straight-line glide in dB, coefficients recomputed every 64 frames, with
    /// the filters keeping their memory so there is no click and no zipper noise.
    fn start_glide(&mut self, design: &EqDesign) {
        let filter_gains = match self.target {
            Some(curve) => design.filter_gains_db(&curve),
            None => [0.0; BAND_COUNT],
        };
        self.glide_from = self.gains;
        self.glide_to = filter_gains;
        self.pre_from_db = self.pre_now_db;
        self.pre_to_db = design.pre_gain_db(&filter_gains);
        self.glide_frames = ((GLIDE_SECONDS * self.sample_rate as f64) as usize).max(1);
        self.glide_done = 0;
    }

    /// Moves the glide on by `frames` and sets the coefficients for the block that follows.
    fn step_glide(&mut self, design: &EqDesign, frames: usize) {
        self.glide_done = self.glide_frames.min(self.glide_done + frames);
        let p = self.glide_done as f64 / self.glide_frames as f64;
        let done = self.glide_done >= self.glide_frames;
        for b in 0..BAND_COUNT {
            if self.glide_from[b] == self.glide_to[b] && self.gains[b] == self.glide_to[b] {
                continue;
            }
            self.gains[b] = if done {
                self.glide_to[b]
            } else {
                self.glide_from[b] + (self.glide_to[b] - self.glide_from[b]) * p
            };
            design.coefficients(b, self.gains[b], &mut self.coeffs, 5 * b);
            if self.gains[b] != 0.0 {
                self.live[b] = true;
            }
        }
        self.pre_now_db = if done {
            self.pre_to_db
        } else {
            self.pre_from_db + (self.pre_to_db - self.pre_from_db) * p
        };
    }

    /// A flat curve with no ringing and no limiter gain left to restore costs nothing.
    fn is_identity(&self) -> bool {
        if self.glide_done < self.glide_frames || self.pre_now_db != 0.0 || self.limiter_gain != 1.0
        {
            return false;
        }
        self.live.iter().all(|&live| !live)
    }

    /// Filters one block frame by frame, so intermediate values stay in double precision, then
    /// applies the ramped pre-gain and the linked limiter. This is the same arithmetic as
    /// Android's band-by-band filters followed by its limiter: the bands are independent and the
    /// limiter reads only past samples, so the two loop orders give identical results.
    fn process_block(
        &mut self,
        frames: &mut [f32],
        start: usize,
        n: usize,
        pre_start: f64,
        pre_end: f64,
    ) {
        let channels = self.channels;
        let step = (pre_end - pre_start) / n as f64;
        let mut pre = pre_start;
        let mut g = self.limiter_gain;
        let ceiling = *CEILING;
        for f in start..start + n {
            pre += step;
            let base = f * channels;
            let mut peak = 0.0;
            for c in 0..channels {
                let mut x = frames[base + c] as f64;
                for b in 0..BAND_COUNT {
                    if !self.live[b] {
                        continue;
                    }
                    let k = 5 * b;
                    let s = (b * channels + c) * 2;
                    let b0 = self.coeffs[k];
                    let b1 = self.coeffs[k + 1];
                    let b2 = self.coeffs[k + 2];
                    let a1 = self.coeffs[k + 3];
                    let a2 = self.coeffs[k + 4];
                    let mut s1 = self.state[s];
                    let mut s2 = self.state[s + 1];
                    let y = b0 * x + s1;
                    s1 = b1 * x - a1 * y + s2;
                    s2 = b2 * x - a2 * y;
                    self.state[s] = s1;
                    self.state[s + 1] = s2;
                    x = y;
                }
                self.channel_work[c] = x;
                let v = x.abs() * pre;
                if v > peak {
                    peak = v;
                }
            }
            if g != 1.0 {
                g = 1.0 - (1.0 - g) * self.release;
                if g > LIMITER_SNAP {
                    g = 1.0;
                }
            }
            if peak * g > ceiling {
                g = ceiling / peak;
            }
            let m = pre * g;
            for c in 0..channels {
                let x = self.channel_work[c];
                frames[base + c] = (x * m) as f32;
            }
        }
        self.limiter_gain = g;
    }

    /// Clears memory too small to matter: it keeps denormals out of the filters during silence,
    /// and lets a band that glided to 0 dB stop being processed once its ringing has died away.
    fn settle_tails(&mut self) {
        for b in 0..BAND_COUNT {
            if !self.live[b] {
                continue;
            }
            let from = b * self.channels * 2;
            let until = from + self.channels * 2;
            let mut biggest = 0.0;
            for state in self.state.iter_mut().take(until).skip(from) {
                let v = state.abs();
                if v < DENORMAL_GUARD {
                    *state = 0.0;
                }
                if v > biggest {
                    biggest = v;
                }
            }
            if self.gains[b] == 0.0
                && self.glide_done >= self.glide_frames
                && biggest < TAIL_SILENCE
            {
                for state in self.state.iter_mut().take(until).skip(from) {
                    *state = 0.0;
                }
                self.live[b] = false;
            }
        }
    }
}

impl AudioEffect for EqualiserEffect {
    /// Called before the first block and whenever the output format changes. A format that
    /// changed rebuilds the design and starts the filters at rest; a repeated call with the same
    /// format leaves a gapless boundary's filter memory alone.
    fn configure(&mut self, sample_rate: u32, channels: usize) {
        if sample_rate == 0 || channels == 0 {
            self.design = None;
            self.sample_rate = 0;
            self.channels = 0;
            return;
        }
        if self.sample_rate == sample_rate && self.channels == channels && self.design.is_some() {
            return;
        }
        self.sample_rate = sample_rate;
        self.channels = channels;
        self.design = EqDesign::for_rate(sample_rate);
        self.state = vec![0.0; BAND_COUNT * channels * 2];
        self.channel_work = vec![0.0; channels];
        self.limiter_gain = 1.0;
        self.release = (-1.0 / (RELEASE_SECONDS * sample_rate as f64)).exp();
        if let Some(design) = self.design.clone() {
            self.jump_to(&design);
        }
    }

    /// Processes one interleaved block in place, gliding between coefficient sets in 64-frame
    /// steps so a curve change never clicks. Flat or missing curves are copied straight through.
    fn process(&mut self, frames: &mut [f32]) {
        if frames.is_empty() || self.channels == 0 {
            return;
        }
        let Some(design) = self.design.clone() else {
            return;
        };
        if self.is_identity() {
            return;
        }
        let total = frames.len() / self.channels;
        let mut frame = 0;
        while frame < total {
            let pre_start = linear(self.pre_now_db);
            let gliding = self.glide_done < self.glide_frames;
            let n = if gliding {
                GLIDE_BLOCK_FRAMES.min(total - frame)
            } else {
                total - frame
            };
            if gliding {
                self.step_glide(&design, n);
            }
            self.process_block(frames, frame, n, pre_start, linear(self.pre_now_db));
            frame += n;
        }
        self.settle_tails();
    }

    /// Clears filter state for a seek or a new song, applying the current curve at once.
    fn reset(&mut self) {
        if let Some(design) = self.design.clone() {
            self.state.fill(0.0);
            self.limiter_gain = 1.0;
            self.jump_to(&design);
        }
    }

    /// Takes a setting change sent to this voice. A new curve glides in from the next sample;
    /// a malformed one is treated as flat rather than causing a panic on the audio thread.
    fn set_param(&mut self, param: &EffectParam) {
        let EffectParam::EqGains(gains) = param else {
            return;
        };
        let curve = curve_from_gains(gains.as_deref());
        if curve == self.target {
            return;
        }
        self.target = curve;
        if let Some(design) = self.design.clone() {
            self.start_glide(&design);
        } else {
            self.pre_to_db = 0.0;
        }
    }
}

/// Kotlin's `resolve`: coerce the curve, then treat a flat one as no curve at all.
fn curve_from_gains(gains: Option<&[f32]>) -> Option<EqCurve> {
    let gains = gains?;
    if gains.len() != BAND_COUNT || gains.iter().any(|g| !g.is_finite()) {
        return None;
    }
    let mut values = [0.0; BAND_COUNT];
    values.copy_from_slice(gains);
    let curve = EqCurve::new(values).coerced().into_owned();
    if curve.is_flat() { None } else { Some(curve) }
}

fn linear(db: f64) -> f64 {
    if db == 0.0 {
        1.0
    } else {
        10.0_f64.powf(db / 20.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::AudioEffect;
    use crate::eq::test_audio::{
        max_step, report, rms_float, rms_short, run_floats, run_shorts, sine, start, to_shorts,
    };
    use crate::eq::{Biquad, presets};

    fn bass() -> EqCurve {
        presets::preset_by_id(presets::BASS_BOOST).unwrap().curve
    }

    fn one_k() -> EqCurve {
        EqCurve::from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0, 6.0, 0.0, 0.0, 0.0, 0.0]).unwrap()
    }

    fn set(effect: &mut EqualiserEffect, curve: Option<&EqCurve>) {
        effect.set_param(&EffectParam::EqGains(curve.map(|c| c.gains().to_vec())));
    }

    #[test]
    fn each_item_gets_its_own_curve_at_the_boundary() {
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&bass()), 48_000, 2);
        assert_eq!(Some(bass()), p.applied_curve().copied());
        assert!(p.pre_gain_db() < -4.0);
        start(&mut p, None, 48_000, 2);
        assert_eq!(None, p.applied_curve());
        assert_eq!(0.0, p.pre_gain_db());
        start(&mut p, Some(&bass()), 48_000, 2);
        assert_eq!(Some(bass()), p.applied_curve().copied());
        start(&mut p, Some(&EqCurve::FLAT), 48_000, 2);
        assert_eq!(None, p.applied_curve());
    }

    /// Plays a 55 Hz and 1 kHz mix, glides into the next song's curve at the boundary and returns
    /// the largest sample-to-sample step at the boundary and the largest anywhere else.
    fn boundary_steps(a: Option<&EqCurve>, b: Option<&EqCurve>) -> (i32, i32) {
        let rate = 48_000;
        let frames = 48_000;
        let low = sine(55.0, 0.45, frames, 2, rate);
        let tone = sine(1000.0, 0.1, frames, 2, rate);
        let mix = to_shorts(
            &low.iter()
                .zip(&tone)
                .map(|(a, b)| *a as f64 + *b as f64)
                .collect::<Vec<_>>(),
        );
        let half = frames;
        let mut p = EqualiserEffect::new();
        start(&mut p, a, rate, 2);
        let first = run_shorts(&mut p, &mix[..half * 2], 2, 1024, |_, _| {});
        set(&mut p, b);
        let second = run_shorts(&mut p, &mix[half * 2..], 2, 1024, |_, _| {});
        let mut out = first;
        out.extend(second);
        let at_boundary = max_step(&out, 2, half - 4, half + 4);
        let elsewhere =
            max_step(&out, 2, 2_000, half - 4).max(max_step(&out, 2, half + 4, out.len() / 2));
        (at_boundary, elsewhere)
    }

    #[test]
    fn a_gapless_boundary_with_the_same_curve_does_not_click() {
        let (boundary, elsewhere) = boundary_steps(Some(&bass()), Some(&bass()));
        assert!(
            boundary <= elsewhere + 64,
            "step {boundary} at the boundary, {elsewhere} elsewhere"
        );
    }

    #[test]
    fn a_gapless_boundary_into_another_curve_glides_without_a_click() {
        let one = one_k();
        for (a, b) in [
            (Some(&bass()), Some(&one)),
            (Some(&bass()), None),
            (None, Some(&bass())),
        ] {
            let (boundary, elsewhere) = boundary_steps(a, b);
            assert!(
                boundary <= elsewhere + 64,
                "{a:?} to {b:?}: step {boundary} at the boundary, {elsewhere} elsewhere"
            );
        }
    }

    #[test]
    fn the_next_songs_curve_is_the_one_applied_after_a_gapless_boundary() {
        let one = one_k();
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&bass()), 48_000, 2);
        run_shorts(&mut p, &[0i16; 4096], 2, 1024, |_, _| {});
        set(&mut p, Some(&one));
        run_shorts(&mut p, &[0i16; 48_000 * 2], 2, 1024, |_, _| {});
        assert_eq!(Some(one), p.applied_curve().copied());

        let mut fresh = EqualiserEffect::new();
        start(&mut fresh, Some(&one), 48_000, 2);
        assert!((fresh.pre_gain_db() - p.pre_gain_db()).abs() <= 1e-4);
        let input = to_shorts(
            &sine(1000.0, 0.1, 4800, 2, 48_000)
                .iter()
                .map(|&v| v as f64)
                .collect::<Vec<_>>(),
        );
        let warm = run_shorts(&mut p, &input, 2, 1024, |_, _| {});
        let cold = run_shorts(&mut fresh, &input, 2, 1024, |_, _| {});
        assert!(max_step(&warm, 2, 0, warm.len() / 2) > 0);
        let a = rms_short(&cold, 2400, cold.len());
        let b = rms_short(&warm, 2400, warm.len());
        assert!((a - b).abs() <= 1e-3, "{a} vs {b}");
    }

    #[test]
    fn a_seek_still_starts_the_filters_at_rest() {
        let one = one_k();
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&bass()), 48_000, 2);
        let input = to_shorts(
            &sine(55.0, 0.5, 4800, 2, 48_000)
                .iter()
                .map(|&v| v as f64)
                .collect::<Vec<_>>(),
        );
        run_shorts(&mut p, &input, 2, 1024, |_, _| {});
        set(&mut p, Some(&one));
        p.reset();
        assert_eq!(Some(one), p.applied_curve().copied());
        let silent = run_shorts(&mut p, &[0i16; 4096], 2, 1024, |_, _| {});
        assert!(
            silent.iter().all(|&v| v == 0),
            "filters rang on after a seek"
        );
    }

    #[test]
    fn applies_the_curves_gain_at_a_band_centre() {
        let one = one_k();
        for channels in [1, 2, 6] {
            let mut p = EqualiserEffect::new();
            start(&mut p, Some(&one), 48_000, channels);
            let frames = 48_000;
            let input = sine(1000.0, 0.1, frames, channels, 48_000);
            let out = run_floats(&mut p, &input, channels, 1024, |_, _| {});
            let gain_db =
                20.0 * (rms_float(&out, out.len() / 2, out.len()) / (0.1 / 2.0_f64.sqrt())).log10();
            assert!(
                (6.0 + p.pre_gain_db() as f64 - gain_db).abs() <= 0.1,
                "{channels} channels"
            );
        }
    }

    #[test]
    fn flat_and_missing_curves_are_bit_exact() {
        let mut seed = 7u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let quiet: Vec<i16> = (0..48_000 * 2)
            .map(|_| (next() as i64 % 6001 - 3000) as i16)
            .collect();
        for curve in [None, Some(EqCurve::FLAT)] {
            let mut p = EqualiserEffect::new();
            start(&mut p, curve.as_ref(), 48_000, 2);
            assert_eq!(quiet, run_shorts(&mut p, &quiet, 2, 2048, |_, _| {}));
        }
        let loud: Vec<f32> = (0..48_000 * 2)
            .map(|_| (next() as f32 / u32::MAX as f32) * 2.0 - 1.0)
            .collect();
        let mut p = EqualiserEffect::new();
        start(&mut p, None, 44_100, 2);
        let out = run_floats(&mut p, &loud, 2, 1024, |_, _| {});
        assert_eq!(loud.len(), out.len());
        for (a, b) in loud.iter().zip(out.iter()) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }

    #[test]
    fn returns_to_bit_exact_after_gliding_back_to_flat() {
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&bass()), 48_000, 2);
        let mut seed = 3u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let quiet: Vec<i16> = (0..48_000 * 2)
            .map(|_| (next() as i64 % 6001 - 3000) as i16)
            .collect();
        run_shorts(&mut p, &quiet, 2, 2048, |_, _| {});
        set(&mut p, None);
        run_shorts(&mut p, &quiet, 2, 2048, |_, _| {});
        run_shorts(&mut p, &[0i16; 48_000 * 2], 2, 2048, |_, _| {});
        assert_eq!(quiet, run_shorts(&mut p, &quiet, 2, 2048, |_, _| {}));
    }

    #[test]
    fn a_mid_song_change_glides_without_a_click() {
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&EqCurve::FLAT), 48_000, 2);
        let frames = 48_000;
        let input = to_shorts(
            &sine(1000.0, 0.5, frames, 2, 48_000)
                .iter()
                .map(|&v| v as f64)
                .collect::<Vec<_>>(),
        );
        let boost =
            EqCurve::from_slice(&[0.0, 0.0, 0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        let change_at = 10;
        let out = run_shorts(&mut p, &input, 2, 1024, |i, effect| {
            if i == change_at {
                set(effect, Some(&boost));
            }
        });
        assert_eq!(Some(boost), p.applied_curve().copied());
        let at = change_at * 1024 * 2;
        let before = max_step(&out, 2, 0, at);
        let during = max_step(&out, 2, at, at + 2 * 9600);
        let after = max_step(&out, 2, out.len() - 2 * 9600, out.len());
        assert!(
            (during as f64) <= (before.max(after) as f64) * 1.02 + 2.0,
            "before {before} during {during} after {after}"
        );
        assert!(after < before / 2, "before {before} after {after}");
        let design = EqDesign::for_rate(48_000).unwrap();
        let expected =
            design.response_db(&design.filter_gains_db(&boost), 1000.0) + p.pre_gain_db() as f64;
        let gain = 20.0
            * (rms_short(&out, out.len() / 2, out.len())
                / rms_short(&input, out.len() / 2, out.len()))
            .log10();
        assert!((expected - gain).abs() <= 0.1, "{expected} vs {gain}");
    }

    #[test]
    fn dragging_a_slider_is_smooth() {
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&EqCurve::FLAT), 48_000, 2);
        let input = to_shorts(
            &sine(1000.0, 0.3, 48_000 * 2, 2, 48_000)
                .iter()
                .map(|&v| v as f64)
                .collect::<Vec<_>>(),
        );
        let out = run_shorts(&mut p, &input, 2, 1024, |buffer, effect| {
            let g = if buffer < 48 {
                Some(-12.0 + buffer as f32 * 0.5)
            } else if buffer == 60 {
                Some(-12.0)
            } else {
                None
            };
            if let Some(g) = g {
                set(effect, Some(&EqCurve::FLAT.with(5, g).unwrap()));
            }
        });
        let expected = 0.3 * 32768.0 * 2.0 * std::f64::consts::PI * 1000.0 / 48_000.0;
        let worst = max_step(&out, 2, 0, out.len());
        assert!(
            worst as f64 <= expected * 1.02,
            "worst step {worst}, sine slope {expected}"
        );
    }

    #[test]
    fn boosted_full_scale_sine_never_passes_the_ceiling() {
        let curves = [
            EqCurve::from_slice(&[12.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            EqCurve::from_slice(&[12.0; BAND_COUNT]).unwrap(),
            EqCurve::from_slice(&[
                12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0,
            ])
            .unwrap(),
        ];
        let ceiling16 = (*CEILING * 32768.0) as i32 + 1;
        for curve in &curves {
            for hz in [62.5, 125.0, 1000.0] {
                let mut p = EqualiserEffect::new();
                start(&mut p, Some(curve), 48_000, 2);
                let sine_in = to_shorts(
                    &sine(hz, 1.0, 48_000, 2, 48_000)
                        .iter()
                        .map(|&v| v as f64)
                        .collect::<Vec<_>>(),
                );
                let out = run_shorts(&mut p, &sine_in, 2, 1024, |_, _| {});
                let peak = out.iter().map(|&v| (v as i32).abs()).max().unwrap();
                assert!(peak <= ceiling16, "{curve:?} {hz} Hz sine peak {peak}");
                let step = max_step(&out, 2, 0, out.len());
                let bound = 32768.0 * 2.0 * std::f64::consts::PI * hz / 48_000.0 * 1.5 + 64.0;
                assert!((step as f64) < bound, "{curve:?} {hz} Hz step {step}");
                let square: Vec<i16> = (0..48_000 * 2)
                    .map(|i| {
                        if (2.0 * std::f64::consts::PI * hz * (i / 2) as f64 / 48_000.0).sin()
                            >= 0.0
                        {
                            32767
                        } else {
                            -32768
                        }
                    })
                    .collect();
                let squashed = run_shorts(&mut p, &square, 2, 1024, |_, _| {});
                let peak = squashed.iter().map(|&v| (v as i32).abs()).max().unwrap();
                assert!(peak <= ceiling16, "{curve:?} {hz} Hz square peak {peak}");
            }
        }
    }

    #[test]
    fn boosted_float_never_passes_the_ceiling_even_from_over_full_scale() {
        let curve =
            EqCurve::from_slice(&[12.0, 12.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&curve), 44_100, 2);
        let input = sine(80.0, 1.5, 44_100, 2, 44_100);
        let out = run_floats(&mut p, &input, 2, 1024, |_, _| {});
        let peak = out.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
        assert!(peak <= *CEILING as f32 + 1e-6, "peak {peak}");
    }

    #[test]
    fn quiet_music_under_a_boost_is_not_limited() {
        let one = one_k();
        let mut p = EqualiserEffect::new();
        start(&mut p, Some(&one), 48_000, 2);
        let input = sine(1000.0, 0.1, 48_000 * 2, 2, 48_000);
        let out = run_floats(&mut p, &input, 2, 1024, |_, _| {});
        let gain = 20.0 * (rms_float(&out, 48_000, 96_000) / (0.1 / 2.0_f64.sqrt())).log10();
        assert!((6.0 + p.pre_gain_db() as f64 - gain).abs() <= 0.05);
    }

    #[test]
    fn bad_formats_and_curves_leave_audio_alone() {
        // There is no Media3 encoding to reject here: a zero rate or channel count is the bad
        // format, and a curve with the wrong number of bands or a NaN is the bad setting.
        let mut p = EqualiserEffect::new();
        p.configure(0, 2);
        let mut audio = [0.25f32, -0.5, 0.75, -1.0];
        let copy = audio;
        p.process(&mut audio);
        assert_eq!(copy, audio);

        p.configure(48_000, 2);
        start(&mut p, Some(&one_k()), 48_000, 2);
        let mut bad = one_k().gains().to_vec();
        bad[3] = f32::NAN;
        set(&mut p, Some(&EqCurve::from_slice(&bad).unwrap()));
        assert_eq!(None, p.applied_curve());
        let unchanged = audio;
        p.reset();
        p.process(&mut audio);
        assert_eq!(unchanged, audio);
    }

    /// Why the filters run in double: the 31 Hz band in float drifts far above the 16-bit floor.
    #[test]
    fn double_precision_at_31_hz() {
        let rate = 48_000u32;
        let f = Biquad::peaking(31.25, 12.0, crate::eq::design::PEAKING_Q, rate);
        let mut seed = 1u32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let n = (rate as usize) * 2;
        let x: Vec<f64> = (0..n)
            .map(|i| {
                (next() as f64 / u32::MAX as f64) * 0.2 - 0.1
                    + 0.3 * (2.0 * std::f64::consts::PI * 40.0 * i as f64 / rate as f64).sin()
            })
            .collect();
        let mut reference = vec![0.0; n];
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for i in 0..n {
            let y = f.b0 * x[i] + f.b1 * x1 + f.b2 * x2 - f.a1 * y1 - f.a2 * y2;
            x2 = x1;
            x1 = x[i];
            y2 = y1;
            y1 = y;
            reference[i] = y;
        }
        fn error_db(y: &[f64], reference: &[f64]) -> f64 {
            let sum: f64 = y.iter().zip(reference).map(|(a, b)| (a - b).powi(2)).sum();
            10.0 * (sum / y.len() as f64).max(1e-40).log10()
        }
        let (b0, b1, b2, a1, a2) = (
            f.b0 as f32,
            f.b1 as f32,
            f.b2 as f32,
            f.a1 as f32,
            f.a2 as f32,
        );
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        let mut float_tdf2 = vec![0.0; n];
        for i in 0..n {
            let xi = x[i] as f32;
            let y = b0 * xi + s1;
            s1 = b1 * xi - a1 * y + s2;
            s2 = b2 * xi - a2 * y;
            float_tdf2[i] = y as f64;
        }
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        let mut double_tdf2 = vec![0.0; n];
        for i in 0..n {
            let y = f.b0 * x[i] + s1;
            s1 = f.b1 * x[i] - f.a1 * y + s2;
            s2 = f.b2 * x[i] - f.a2 * y;
            double_tdf2[i] = y;
        }
        let float_err = error_db(&float_tdf2, &reference);
        let double_err = error_db(&double_tdf2, &reference);
        report(
            "precision",
            &[format!(
                "31.25 Hz +12 dB peaking at 48 kHz, TDF-II error vs double DF-I: float {float_err:.1} dBFS RMS, double {double_err:.1} dBFS RMS"
            )],
        );
        assert!(double_err < -150.0);
        assert!(float_err > double_err + 60.0);
    }

    /// Measures how much work the limiter is left with when the pre-gain takes back all, three
    /// quarters, half or none of a curve's peak boost, on pink-ish noise and a loud master.
    #[test]
    fn full_compensation_leaves_the_limiter_almost_idle() {
        struct Rng(u32);
        impl Rng {
            fn next_f64(&mut self) -> f64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 17;
                self.0 ^= self.0 << 5;
                self.0 as f64 / u32::MAX as f64
            }
            fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
                lo + (hi - lo) * self.next_f64()
            }
        }
        let rate = 48_000usize;
        fn pink(rate: usize, seconds: usize, seed: u32) -> Vec<f64> {
            let mut r = Rng(seed);
            let (mut b0, mut b1, mut b2, mut b3, mut b4, mut b5, mut b6) =
                (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            (0..rate * seconds)
                .map(|_| {
                    let w = r.uniform(-1.0, 1.0);
                    b0 = 0.99886 * b0 + w * 0.0555179;
                    b1 = 0.99332 * b1 + w * 0.0750759;
                    b2 = 0.96900 * b2 + w * 0.1538520;
                    b3 = 0.86650 * b3 + w * 0.3104856;
                    b4 = 0.55000 * b4 + w * 0.5329522;
                    b5 = -0.7616 * b5 - w * 0.0168980;
                    let y = b0 + b1 + b2 + b3 + b4 + b5 + b6 + w * 0.5362;
                    b6 = w * 0.115926;
                    y
                })
                .collect()
        }
        fn normalise_peak(x: Vec<f64>, peak_db: f64) -> Vec<f64> {
            let k =
                10.0_f64.powf(peak_db / 20.0) / x.iter().map(|v| v.abs()).fold(0.0f64, f64::max);
            x.into_iter().map(|v| v * k).collect()
        }
        let levelled = normalise_peak(pink(rate, 20, 1), -1.0);
        let raw = pink(rate, 20, 2);
        let rms = (raw.iter().map(|v| v * v).sum::<f64>() / raw.len() as f64).sqrt();
        let loud = normalise_peak(
            raw.into_iter().map(|v| (v / rms * 0.45).tanh()).collect(),
            -0.1,
        );

        let mut curves: Vec<(&str, EqCurve)> =
            ["bass_boost", "loudness", "treble_boost", "hip_hop"]
                .iter()
                .map(|&id| (id, presets::preset_by_id(id).unwrap().curve))
                .collect();
        curves.push((
            "+6 at 62 Hz",
            EqCurve::from_slice(&[0.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
        ));

        let design = EqDesign::for_rate(rate as u32).unwrap();
        let mut prepared: Vec<(&str, EqCurve, Vec<Biquad>, f64)> = curves
            .into_iter()
            .map(|(id, curve)| {
                let gains = design.filter_gains_db(&curve);
                let filters: Vec<Biquad> = (0..BAND_COUNT)
                    .filter(|&b| gains[b] != 0.0)
                    .map(|b| design.filter(b, gains[b]).unwrap())
                    .collect();
                (id, curve, filters, design.peak_db(&gains))
            })
            .collect();

        let mut lines = Vec::new();
        let mut full_worst: f64 = 0.0;
        for (signal_name, signal) in [
            ("levelled, peaks -1 dBFS", &levelled),
            ("loud master, peaks -0.1 dBFS", &loud),
        ] {
            for (id, curve, filters, peak) in &mut prepared {
                let _ = curve;
                for fraction in [1.0, 0.75, 0.5, 0.0] {
                    let pre = 10.0_f64.powf(-fraction * peak.max(0.0) / 20.0);
                    let mut s1 = vec![0.0; filters.len()];
                    let mut s2 = vec![0.0; filters.len()];
                    let release = (-1.0 / (RELEASE_SECONDS * rate as f64)).exp();
                    let mut g = 1.0;
                    let mut limited = 0usize;
                    let mut min_gain: f64 = 1.0;
                    let mut in_power = 0.0;
                    let mut out_power = 0.0;
                    for &x in signal.iter() {
                        let mut y = x;
                        for (i, f) in filters.iter().enumerate() {
                            let out = f.b0 * y + s1[i];
                            s1[i] = f.b1 * y - f.a1 * out + s2[i];
                            s2[i] = f.b2 * y - f.a2 * out;
                            y = out;
                        }
                        y *= pre;
                        g = 1.0 - (1.0 - g) * release;
                        if y.abs() * g > *CEILING {
                            g = *CEILING / y.abs();
                        }
                        if g < 0.9988 {
                            limited += 1;
                        }
                        min_gain = min_gain.min(g);
                        in_power += x * x;
                        out_power += (y * g).powi(2);
                    }
                    let limited_percent = 100.0 * limited as f64 / signal.len() as f64;
                    if fraction == 1.0 {
                        full_worst = full_worst.max(limited_percent);
                    }
                    lines.push(format!(
                        "{signal_name:<28} {id:<12} pre-gain {:3.0}% of peak: limiting {limited_percent:6.2}% of samples, max reduction {:5.2} dB, level change {:+5.2} dB",
                        fraction * 100.0,
                        -20.0 * min_gain.log10(),
                        10.0 * (out_power / in_power).log10()
                    ));
                }
            }
        }
        report("headroom", &lines);
        assert!(
            full_worst < 1.0,
            "limiter busy on {full_worst}% of samples with full compensation"
        );
    }
}
