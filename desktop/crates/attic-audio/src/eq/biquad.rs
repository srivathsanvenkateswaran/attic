//! Port of `Biquad.kt`: second-order coefficients from Robert Bristow-Johnson's Audio EQ Cookbook.

use std::f64::consts::PI;
use std::fmt;

/// Floor for the power before taking `log10`, so a zero response gives a finite dB value.
const TINY: f64 = 1e-30;

/// A second-order filter's coefficients, normalised so a0 = 1, from Robert Bristow-Johnson's
/// Audio EQ Cookbook. The equaliser runs them as transposed direct form II in double precision;
/// see [`crate::eq::EqualiserEffect`] for why double.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Biquad {
    /// A filter that passes audio through unchanged.
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    /// |H|² at the angular frequency whose cosine is `cos_w`. Real arithmetic only, so it is cheap.
    pub fn magnitude_squared(&self, cos_w: f64) -> f64 {
        let cos_2w = 2.0 * cos_w * cos_w - 1.0;
        let num = self.b0 * self.b0
            + self.b1 * self.b1
            + self.b2 * self.b2
            + 2.0 * (self.b0 * self.b1 + self.b1 * self.b2) * cos_w
            + 2.0 * self.b0 * self.b2 * cos_2w;
        let den = 1.0
            + self.a1 * self.a1
            + self.a2 * self.a2
            + 2.0 * (self.a1 + self.a1 * self.a2) * cos_w
            + 2.0 * self.a2 * cos_2w;
        num / den
    }

    /// The response in dB at `frequency_hz` for a filter running at `sample_rate`.
    pub fn magnitude_db(&self, frequency_hz: f64, sample_rate: u32) -> f64 {
        10.0 * self
            .magnitude_squared(cos_of(frequency_hz, sample_rate))
            .max(TINY)
            .log10()
    }

    /// Peaking EQ: `gain_db` at `frequency_hz`, back to 0 dB at DC and Nyquist. `q` is the
    /// cookbook's Q.
    pub fn peaking(frequency_hz: f64, gain_db: f64, q: f64, sample_rate: u32) -> Self {
        let mut c = [0.0; 5];
        rbj_peaking(
            cos_of(frequency_hz, sample_rate),
            sin_of(frequency_hz, sample_rate) / (2.0 * q),
            gain_db,
            &mut c,
            0,
        );
        Self::from_coefficients(&c)
    }

    /// Low shelf with the cookbook's shelf slope `slope` (1 is the steepest without overshoot).
    pub fn low_shelf(frequency_hz: f64, gain_db: f64, slope: f64, sample_rate: u32) -> Self {
        let mut c = [0.0; 5];
        rbj_low_shelf(
            cos_of(frequency_hz, sample_rate),
            sin_of(frequency_hz, sample_rate),
            slope,
            gain_db,
            &mut c,
            0,
        );
        Self::from_coefficients(&c)
    }

    /// High shelf with the cookbook's shelf slope `slope` (1 is the steepest without overshoot).
    pub fn high_shelf(frequency_hz: f64, gain_db: f64, slope: f64, sample_rate: u32) -> Self {
        let mut c = [0.0; 5];
        rbj_high_shelf(
            cos_of(frequency_hz, sample_rate),
            sin_of(frequency_hz, sample_rate),
            slope,
            gain_db,
            &mut c,
            0,
        );
        Self::from_coefficients(&c)
    }

    /// Butterworth-style low-pass, used only to measure bass energy for the debug log.
    pub fn low_pass(frequency_hz: f64, q: f64, sample_rate: u32) -> Self {
        let c = cos_of(frequency_hz, sample_rate);
        let alpha = sin_of(frequency_hz, sample_rate) / (2.0 * q);
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 - c) / 2.0 / a0,
            b1: (1.0 - c) / a0,
            b2: (1.0 - c) / 2.0 / a0,
            a1: -2.0 * c / a0,
            a2: (1.0 - alpha) / a0,
        }
    }

    /// The response in dB of `filters` in series at `frequency_hz`.
    pub fn cascade_db(filters: &[Self], frequency_hz: f64, sample_rate: u32) -> f64 {
        let c = cos_of(frequency_hz, sample_rate);
        let mut power = 1.0;
        for f in filters {
            power *= f.magnitude_squared(c);
        }
        10.0 * power.max(TINY).log10()
    }

    fn from_coefficients(c: &[f64; 5]) -> Self {
        Self {
            b0: c[0],
            b1: c[1],
            b2: c[2],
            a1: c[3],
            a2: c[4],
        }
    }
}

impl fmt::Display for Biquad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Biquad(b0={:?}, b1={:?}, b2={:?}, a1={:?}, a2={:?})",
            self.b0, self.b1, self.b2, self.a1, self.a2
        )
    }
}

pub(crate) fn cos_of(frequency_hz: f64, sample_rate: u32) -> f64 {
    (2.0 * PI * frequency_hz / sample_rate as f64).cos()
}

pub(crate) fn sin_of(frequency_hz: f64, sample_rate: u32) -> f64 {
    (2.0 * PI * frequency_hz / sample_rate as f64).sin()
}

/// The cookbook formulas, writing b0, b1, b2, a1, a2 (normalised by a0) into `out` at `at`.
/// They take the cosine and sine of the centre frequency precomputed, so a glide can recompute
/// coefficients every 64 frames with one `pow` per band and no allocation.
pub(crate) fn rbj_peaking(cos_w0: f64, alpha: f64, gain_db: f64, out: &mut [f64], at: usize) {
    let a = 10.0_f64.powf(gain_db / 40.0);
    let a0 = 1.0 + alpha / a;
    out[at] = (1.0 + alpha * a) / a0;
    out[at + 1] = -2.0 * cos_w0 / a0;
    out[at + 2] = (1.0 - alpha * a) / a0;
    out[at + 3] = -2.0 * cos_w0 / a0;
    out[at + 4] = (1.0 - alpha / a) / a0;
}

/// Low shelf, taking the cosine and sine of the centre frequency precomputed.
pub(crate) fn rbj_low_shelf(
    cos_w0: f64,
    sin_w0: f64,
    slope: f64,
    gain_db: f64,
    out: &mut [f64],
    at: usize,
) {
    let a = 10.0_f64.powf(gain_db / 40.0);
    let alpha = sin_w0 / 2.0 * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).sqrt();
    let k = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + k;
    out[at] = a * ((a + 1.0) - (a - 1.0) * cos_w0 + k) / a0;
    out[at + 1] = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0) / a0;
    out[at + 2] = a * ((a + 1.0) - (a - 1.0) * cos_w0 - k) / a0;
    out[at + 3] = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0) / a0;
    out[at + 4] = ((a + 1.0) + (a - 1.0) * cos_w0 - k) / a0;
}

/// High shelf, taking the cosine and sine of the centre frequency precomputed.
pub(crate) fn rbj_high_shelf(
    cos_w0: f64,
    sin_w0: f64,
    slope: f64,
    gain_db: f64,
    out: &mut [f64],
    at: usize,
) {
    let a = 10.0_f64.powf(gain_db / 40.0);
    let alpha = sin_w0 / 2.0 * ((a + 1.0 / a) * (1.0 / slope - 1.0) + 2.0).sqrt();
    let k = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + k;
    out[at] = a * ((a + 1.0) + (a - 1.0) * cos_w0 + k) / a0;
    out[at + 1] = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0) / a0;
    out[at + 2] = a * ((a + 1.0) + (a - 1.0) * cos_w0 - k) / a0;
    out[at + 3] = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0) / a0;
    out[at + 4] = ((a + 1.0) - (a - 1.0) * cos_w0 - k) / a0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::design::TREBLE_SHELF_HZ;

    /// JUnit's `assertEquals(expected, actual, delta)`.
    macro_rules! assert_close {
        ($expected:expr, $actual:expr, $tolerance:expr) => {{
            let (e, a, t) = ($expected as f64, $actual as f64, $tolerance as f64);
            assert!((e - a).abs() <= t, "expected {e}, got {a}, tolerance {t}");
        }};
    }

    /// |H(e^jw)| from the complex transfer function, independent of `magnitude_squared`.
    fn complex_db(f: &Biquad, hz: f64, rate: u32) -> f64 {
        let w = 2.0 * PI * hz / rate as f64;
        let nr = f.b0 + f.b1 * w.cos() + f.b2 * (2.0 * w).cos();
        let ni = -f.b1 * w.sin() - f.b2 * (2.0 * w).sin();
        let dr = 1.0 + f.a1 * w.cos() + f.a2 * (2.0 * w).cos();
        let di = -f.a1 * w.sin() - f.a2 * (2.0 * w).sin();
        20.0 * (nr.hypot(ni) / dr.hypot(di)).log10()
    }

    fn assert_coefficients(expected: [f64; 5], f: &Biquad) {
        let actual = [f.b0, f.b1, f.b2, f.a1, f.a2];
        for i in 0..5 {
            assert_close!(expected[i], actual[i], 1e-12);
        }
    }

    #[test]
    fn peaking_reaches_its_gain_at_the_centre_and_nothing_at_the_ends() {
        for rate in [44_100, 48_000] {
            for hz in [31.25, 1000.0, 8000.0] {
                for gain in [-12.0, 6.0, 12.0] {
                    let f = Biquad::peaking(hz, gain, 0.8, rate);
                    assert_close!(gain, f.magnitude_db(hz, rate), 1e-4);
                    assert_close!(gain, complex_db(&f, hz, rate), 1e-4);
                    assert_close!(0.0, f.magnitude_db(0.0, rate), 1e-4);
                    assert_close!(0.0, f.magnitude_db(rate as f64 / 2.0, rate), 1e-4);
                }
            }
        }
    }

    #[test]
    fn peaking_matches_the_cookbook_by_hand() {
        let a = 10.0_f64.powf(6.0 / 40.0);
        let w0 = 2.0 * PI * 1000.0 / 48_000.0;
        let alpha = w0.sin() / 2.0;
        let a0 = 1.0 + alpha / a;
        assert_coefficients(
            [
                (1.0 + alpha * a) / a0,
                -2.0 * w0.cos() / a0,
                (1.0 - alpha * a) / a0,
                -2.0 * w0.cos() / a0,
                (1.0 - alpha / a) / a0,
            ],
            &Biquad::peaking(1000.0, 6.0, 1.0, 48_000),
        );
        assert_coefficients(
            [
                1.043953086990335,
                -1.895320723936596,
                0.867722284759857,
                -1.895320723936596,
                0.911675371750192,
            ],
            &Biquad::peaking(1000.0, 6.0, 1.0, 48_000),
        );
    }

    #[test]
    fn shelves_match_independent_values() {
        assert_coefficients(
            [
                0.996792425901784,
                -1.978059141061034,
                0.98138669605839,
                -1.977999434827318,
                0.978238828193891,
            ],
            &Biquad::low_shelf(100.0, -6.0, 1.0, 48_000),
        );
        assert_coefficients(
            [
                1.754303442995509,
                -0.816775671241565,
                0.368676776762536,
                0.131569898655769,
                0.17463464986071,
            ],
            &Biquad::high_shelf(10_000.0, 9.0, 1.0, 44_100),
        );
    }

    #[test]
    fn shelves_reach_their_gain_at_the_extremes_and_half_at_the_corner() {
        let low = Biquad::low_shelf(200.0, 9.0, 1.0, 48_000);
        assert_close!(9.0, low.magnitude_db(0.0, 48_000), 1e-6);
        assert_close!(0.0, low.magnitude_db(24_000.0, 48_000), 1e-6);
        assert_close!(4.5, low.magnitude_db(200.0, 48_000), 1e-6);
        let high = Biquad::high_shelf(*TREBLE_SHELF_HZ, -8.0, 1.0, 44_100);
        assert_close!(-8.0, high.magnitude_db(22_050.0, 44_100), 1e-6);
        assert_close!(0.0, high.magnitude_db(0.0, 44_100), 1e-6);
        assert_close!(-4.0, high.magnitude_db(*TREBLE_SHELF_HZ, 44_100), 1e-6);
        assert_close!(
            complex_db(&high, 5000.0, 44_100),
            high.magnitude_db(5000.0, 44_100),
            1e-9
        );
    }

    #[test]
    fn cascade_adds_in_decibels() {
        let a = Biquad::peaking(1000.0, 6.0, 0.8, 48_000);
        let b = Biquad::peaking(2000.0, -3.0, 0.8, 48_000);
        for hz in [50.0, 1000.0, 1414.0, 9000.0] {
            assert_close!(
                a.magnitude_db(hz, 48_000) + b.magnitude_db(hz, 48_000),
                Biquad::cascade_db(&[a, b], hz, 48_000),
                1e-9
            );
        }
        assert_close!(
            0.0,
            Biquad::cascade_db(&[Biquad::IDENTITY], 440.0, 48_000),
            1e-12
        );
    }

    #[test]
    fn zero_gain_is_exactly_transparent() {
        let f = Biquad::peaking(31.25, 0.0, 0.8, 48_000);
        assert_eq!(f.b1, f.a1);
        assert_eq!(f.b2, f.a2);
        assert_eq!(1.0, f.b0);
    }
}
