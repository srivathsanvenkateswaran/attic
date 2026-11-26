//! Port of `EqDesign.kt`: the ten filters at one sample rate, and the weighted least-squares
//! solve that turns slider positions into filter gains.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, OnceLock};

use parking_lot::Mutex;

use crate::eq::bands::{BAND_COUNT, EqBands, EqCurve};
use crate::eq::biquad::{Biquad, cos_of, rbj_high_shelf, rbj_peaking};

/// Q of the peaking filters: about 1.7 octaves wide at the half-gain points.
pub const PEAKING_Q: f64 = 0.8;
/// The top band is a shelf rather than a peaking filter squeezed against Nyquist.
pub const TREBLE_BAND: usize = 9;
/// Geometric midpoint of 8 and 16 kHz.
pub static TREBLE_SHELF_HZ: LazyLock<f64> = LazyLock::new(|| (8000.0_f64 * 16000.0).sqrt());
/// The cookbook's shelf slope S; 1 is as steep as it goes without a bump.
pub const SHELF_SLOPE: f64 = 1.0;
pub const PROTOTYPE_GAIN_DB: f64 = 17.0;
pub const ITERATIONS: usize = 2;
pub const MIDPOINT_WEIGHT: f64 = 0.25;
/// How much of the curve's peak boost the pre-gain takes back: all of it. A pure cut is never
/// made louder, and the limiter stays a safety net rather than a pump.
pub const HEADROOM_COMPENSATION: f64 = 1.0;
/// A guard on what the solve may ask of one filter; alternating ±12 dB sliders need about ±31.
pub const MAX_FILTER_DB: f64 = 40.0;

const MIN_ITERATION_GAIN_DB: f64 = 0.01;
const MAX_DESIGN_FRACTION: f64 = 0.45;
const MAX_POINT_FRACTION: f64 = 0.475;
const PEAK_GRID_POINTS: usize = 160;
const PEAK_GRID_BOTTOM_HZ: f64 = 20.0;
const PEAK_GRID_TOP_HZ: f64 = 20_000.0;
const PEAK_GRID_TOP_FRACTION: f64 = 0.48;

static DESIGNS: OnceLock<Mutex<HashMap<u32, Arc<EqDesign>>>> = OnceLock::new();

/// The equaliser's ten filters at one sample rate, and the solve that turns slider positions into
/// filter gains.
///
/// Bands 31 Hz to 8 kHz are peaking filters at Q 0.8. The textbook octave Q of 1.41 leaves dips
/// of about 2 dB between bands with every slider at +12 even after compensation; Q 0.8 leaves at
/// most 0.73 dB. The 31 Hz band stays peaking: a shelf would lift everything down to DC, spending
/// headroom on rumble nobody hears. The 16 kHz band is a high shelf at 11.3 kHz: a peaking filter
/// there is squeezed against Nyquist by the bilinear transform and makes "treble" mean different
/// things at 44.1 and 48 kHz.
///
/// Neighbouring filters add up, so following Välimäki and Liski, "Accurate Cascade Graphic
/// Equalizer" (IEEE SPL, 2017), each filter's dB response is treated as roughly proportional to
/// its gain. An interaction matrix holds every filter's response, per dB of a 17 dB prototype,
/// at the ten centres and the nine midpoints between them; a weighted least-squares solve finds
/// the gains whose summed responses meet the sliders at the centres and the straight line between
/// them at the midpoints. The solve is repeated twice with the matrix rebuilt from the previous
/// answer's real filters. Midpoints weigh a quarter of a centre.
pub struct EqDesign {
    sample_rate: u32,
    cos_w0: [f64; BAND_COUNT],
    sin_w0: [f64; BAND_COUNT],
    active: [bool; BAND_COUNT],
    point_cos: Vec<f64>,
    point_position: Vec<f64>,
    point_weight: Vec<f64>,
    prototype: Vec<[f64; BAND_COUNT]>,
    peak_grid_cos: [f64; PEAK_GRID_POINTS],
}

impl EqDesign {
    /// The design for `sample_rate`, built once per rate and shared; it holds no mutable state.
    /// Returns `None` for a zero rate.
    pub fn for_rate(sample_rate: u32) -> Option<Arc<Self>> {
        if sample_rate == 0 {
            return None;
        }
        let cache = DESIGNS.get_or_init(|| Mutex::new(HashMap::new()));
        let mut cache = cache.lock();
        Some(
            cache
                .entry(sample_rate)
                .or_insert_with(|| Arc::new(Self::new(sample_rate)))
                .clone(),
        )
    }

    /// The rate this design was built for.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Whether this rate can carry band `b`.
    pub fn active(&self, b: usize) -> bool {
        self.active.get(b).copied().unwrap_or(false)
    }

    fn new(sample_rate: u32) -> Self {
        let mut cos_w0 = [0.0; BAND_COUNT];
        let mut sin_w0 = [0.0; BAND_COUNT];
        let mut active = [false; BAND_COUNT];
        for b in 0..BAND_COUNT {
            let f = design_frequency(b);
            cos_w0[b] = cos_of(f, sample_rate);
            sin_w0[b] = crate::eq::biquad::sin_of(f, sample_rate);
            active[b] = f < MAX_DESIGN_FRACTION * sample_rate as f64;
        }

        let mut positions = Vec::with_capacity(2 * BAND_COUNT - 1);
        let mut weights = Vec::with_capacity(2 * BAND_COUNT - 1);
        for b in 0..BAND_COUNT {
            positions.push(b as f64);
            weights.push(1.0);
            if b < BAND_COUNT - 1 {
                positions.push(b as f64 + 0.5);
                weights.push(MIDPOINT_WEIGHT);
            }
        }
        let keep: Vec<usize> = (0..positions.len())
            .filter(|&i| frequency_at(positions[i]) < MAX_POINT_FRACTION * sample_rate as f64)
            .collect();
        let point_position: Vec<f64> = keep.iter().map(|&i| positions[i]).collect();
        let point_weight: Vec<f64> = keep.iter().map(|&i| weights[i]).collect();
        let point_cos: Vec<f64> = point_position
            .iter()
            .map(|&p| cos_of(frequency_at(p), sample_rate))
            .collect();

        let mut prototype = Vec::with_capacity(point_cos.len());
        for &cos_w in &point_cos {
            let mut row = [0.0; BAND_COUNT];
            let mut scratch = [0.0; 5];
            for b in 0..BAND_COUNT {
                if active[b] {
                    if b == TREBLE_BAND {
                        rbj_high_shelf(
                            cos_w0[b],
                            sin_w0[b],
                            SHELF_SLOPE,
                            PROTOTYPE_GAIN_DB,
                            &mut scratch,
                            0,
                        );
                    } else {
                        rbj_peaking(
                            cos_w0[b],
                            sin_w0[b] / (2.0 * PEAKING_Q),
                            PROTOTYPE_GAIN_DB,
                            &mut scratch,
                            0,
                        );
                    }
                    row[b] = db_of(&scratch, cos_w) / PROTOTYPE_GAIN_DB;
                }
            }
            prototype.push(row);
        }

        let top = PEAK_GRID_TOP_HZ.min(PEAK_GRID_TOP_FRACTION * sample_rate as f64);
        let peak_grid_cos = std::array::from_fn(|i| {
            cos_of(
                log_spaced(PEAK_GRID_BOTTOM_HZ, top, i, PEAK_GRID_POINTS),
                sample_rate,
            )
        });

        Self {
            sample_rate,
            cos_w0,
            sin_w0,
            active,
            point_cos,
            point_position,
            point_weight,
            prototype,
            peak_grid_cos,
        }
    }

    /// Writes band `band`'s coefficients at `gain_db` into `out` at `at` (b0, b1, b2, a1, a2).
    /// Allocation-free; out-of-range bands are ignored rather than panicking.
    pub fn coefficients(&self, band: usize, gain_db: f64, out: &mut [f64], at: usize) {
        let (Some(&cos_w), Some(&sin_w)) = (self.cos_w0.get(band), self.sin_w0.get(band)) else {
            return;
        };
        if band == TREBLE_BAND {
            rbj_high_shelf(cos_w, sin_w, SHELF_SLOPE, gain_db, out, at);
        } else {
            rbj_peaking(cos_w, sin_w / (2.0 * PEAKING_Q), gain_db, out, at);
        }
    }

    /// The single filter for band `band` at `gain_db`.
    pub fn filter(&self, band: usize, gain_db: f64) -> Option<Biquad> {
        let mut c = [0.0; 5];
        self.coefficients(band, gain_db, &mut c, 0);
        Some(Biquad {
            b0: c[0],
            b1: c[1],
            b2: c[2],
            a1: c[3],
            a2: c[4],
        })
    }

    /// The filter gains, in dB per band, that make the cascade meet `curve`'s sliders. Zero for
    /// a flat curve.
    pub fn filter_gains_db(&self, curve: &EqCurve) -> [f64; BAND_COUNT] {
        let mut gains = [0.0; BAND_COUNT];
        if curve.is_flat() {
            return gains;
        }
        let targets: Vec<f64> = self
            .point_position
            .iter()
            .map(|&p| slider_at(curve, p))
            .collect();
        let mut matrix = self.prototype.clone();
        self.solve_into(&matrix, &targets, &mut gains);

        let mut scratch = [0.0; 5];
        for _ in 0..ITERATIONS {
            for b in 0..BAND_COUNT {
                if !self.active[b] || gains[b].abs() < MIN_ITERATION_GAIN_DB {
                    for (p, row) in matrix.iter_mut().enumerate() {
                        row[b] = self.prototype[p][b];
                    }
                    continue;
                }
                self.coefficients(b, gains[b], &mut scratch, 0);
                for (p, row) in matrix.iter_mut().enumerate() {
                    row[b] = db_of(&scratch, self.point_cos[p]) / gains[b];
                }
            }
            self.solve_into(&matrix, &targets, &mut gains);
        }
        for (b, gain) in gains.iter_mut().enumerate() {
            *gain = if self.active[b] {
                coerce_f64(*gain, -MAX_FILTER_DB, MAX_FILTER_DB)
            } else {
                0.0
            };
        }
        gains
    }

    /// The cascade's response in dB at `frequency_hz` with filter gains `filter_gains_db`.
    pub fn response_db(&self, filter_gains_db: &[f64; BAND_COUNT], frequency_hz: f64) -> f64 {
        self.cascade(filter_gains_db)
            .db_at(cos_of(frequency_hz, self.sample_rate))
    }

    /// The filters for `filter_gains_db` with their coefficients worked out once, for evaluating
    /// at many frequencies.
    pub fn cascade(&self, filter_gains_db: &[f64; BAND_COUNT]) -> Cascade {
        let mut coeffs = [0.0; 5 * BAND_COUNT];
        let mut n = 0;
        for (b, &gain) in filter_gains_db.iter().enumerate() {
            if !self.active[b] || gain == 0.0 {
                continue;
            }
            self.coefficients(b, gain, &mut coeffs, 5 * n);
            n += 1;
        }
        Cascade { coeffs, count: n }
    }

    /// The highest point of the cascade's response, 20 Hz to 20 kHz (or near Nyquist below
    /// 44.1 kHz).
    pub fn peak_db(&self, filter_gains_db: &[f64; BAND_COUNT]) -> f64 {
        if filter_gains_db.iter().all(|&g| g == 0.0) {
            return 0.0;
        }
        let cascade = self.cascade(filter_gains_db);
        let mut best: f64 = 0.0;
        for &c in &self.peak_grid_cos {
            best = best.max(cascade.power_at(c));
        }
        10.0 * best.max(1e-30).log10()
    }

    /// The gain put in front of the filters so a boost does not push full-scale audio over.
    /// Zero or negative.
    pub fn pre_gain_db(&self, filter_gains_db: &[f64; BAND_COUNT]) -> f64 {
        let boost = self.peak_db(filter_gains_db).max(0.0);
        if boost == 0.0 {
            0.0
        } else {
            -HEADROOM_COMPENSATION * boost
        }
    }

    /// Weighted least squares through the normal equations, over the active bands only. Ten
    /// unknowns and at most nineteen points, so Gaussian elimination with partial pivoting is
    /// plenty, in double.
    fn solve_into(
        &self,
        matrix: &[[f64; BAND_COUNT]],
        targets: &[f64],
        gains: &mut [f64; BAND_COUNT],
    ) {
        let bands: Vec<usize> = (0..BAND_COUNT).filter(|&b| self.active[b]).collect();
        let n = bands.len();
        let mut a = [[0.0_f64; BAND_COUNT + 1]; BAND_COUNT];
        for (p, row) in matrix.iter().enumerate() {
            let w2 = self.point_weight[p] * self.point_weight[p];
            for i in 0..n {
                let mi = row[bands[i]] * w2;
                for j in 0..n {
                    a[i][j] += mi * row[bands[j]];
                }
                a[i][n] += mi * targets[p];
            }
        }
        for col in 0..n {
            let mut pivot = col;
            for r in col + 1..n {
                if a[r][col].abs() > a[pivot][col].abs() {
                    pivot = r;
                }
            }
            a.swap(col, pivot);
            let d = a[col][col];
            if d.abs() < 1e-12 {
                continue;
            }
            let pivot_row = a[col];
            for (_, row) in a.iter_mut().enumerate().take(n).skip(col + 1) {
                let f = row[col] / d;
                if f == 0.0 {
                    continue;
                }
                for (k, value) in (col..=n).zip(row[col..=n].iter_mut()) {
                    *value -= f * pivot_row[k];
                }
            }
        }
        let mut x = [0.0; BAND_COUNT];
        for i in (0..n).rev() {
            let mut s = a[i][n];
            for k in i + 1..n {
                s -= a[i][k] * x[k];
            }
            x[i] = if a[i][i].abs() < 1e-12 {
                0.0
            } else {
                s / a[i][i]
            };
        }
        gains.fill(0.0);
        for (i, &b) in bands.iter().enumerate().take(n) {
            gains[b] = x[i];
        }
    }
}

/// Filters with their coefficients worked out once.
pub struct Cascade {
    coeffs: [f64; 5 * BAND_COUNT],
    count: usize,
}

impl Cascade {
    /// The product of the filters' squared magnitudes at the cosine `cos_w`.
    pub fn power_at(&self, cos_w: f64) -> f64 {
        let mut power = 1.0;
        for i in 0..self.count {
            power *= magnitude_squared(&self.coeffs, cos_w, 5 * i);
        }
        power
    }

    /// The cascade's response in dB at the cosine `cos_w`.
    pub fn db_at(&self, cos_w: f64) -> f64 {
        10.0 * self.power_at(cos_w).max(1e-30).log10()
    }
}

/// Kotlin's `coerceIn`: NaN falls through unchanged, unlike [`f64::clamp`].
fn coerce_f64(value: f64, low: f64, high: f64) -> f64 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

fn design_frequency(band: usize) -> f64 {
    if band == TREBLE_BAND {
        *TREBLE_SHELF_HZ
    } else {
        EqBands::FREQUENCIES_HZ[band]
    }
}

/// The frequency at a place on the band axis; bands are octaves, so it is 31.25 · 2^position.
fn frequency_at(position: f64) -> f64 {
    EqBands::FREQUENCIES_HZ[0] * 2.0_f64.powf(position)
}

/// The slider line at a place on the band axis: the slider itself at a centre, the mean of two
/// between.
fn slider_at(curve: &EqCurve, position: f64) -> f64 {
    let low = position as usize;
    let frac = position - low as f64;
    if frac == 0.0 || low >= BAND_COUNT - 1 {
        return curve.get(low).unwrap_or(0.0) as f64;
    }
    curve.get(low).unwrap_or(0.0) as f64 * (1.0 - frac)
        + curve.get(low + 1).unwrap_or(0.0) as f64 * frac
}

/// Log-spaced frequencies for the peak grid and the response plot.
pub fn log_spaced(from: f64, to: f64, index: usize, count: usize) -> f64 {
    if count == 1 {
        from
    } else {
        (from.ln() + (to.ln() - from.ln()) * index as f64 / (count - 1) as f64).exp()
    }
}

/// |H|² for coefficients at `at` in `c`.
pub fn magnitude_squared(c: &[f64], cos_w: f64, at: usize) -> f64 {
    let b0 = c[at];
    let b1 = c[at + 1];
    let b2 = c[at + 2];
    let a1 = c[at + 3];
    let a2 = c[at + 4];
    let cos_2w = 2.0 * cos_w * cos_w - 1.0;
    let num =
        b0 * b0 + b1 * b1 + b2 * b2 + 2.0 * (b0 * b1 + b1 * b2) * cos_w + 2.0 * b0 * b2 * cos_2w;
    let den = 1.0 + a1 * a1 + a2 * a2 + 2.0 * (a1 + a1 * a2) * cos_w + 2.0 * a2 * cos_2w;
    num / den
}

fn db_of(c: &[f64], cos_w: f64) -> f64 {
    10.0 * magnitude_squared(c, cos_w, 0).max(1e-30).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::presets;
    use crate::eq::test_audio::report;

    fn curves() -> Vec<(&'static str, EqCurve)> {
        let mut curves = vec![
            ("flat", EqCurve::FLAT),
            ("all +6", EqCurve::from_slice(&[6.0; BAND_COUNT]).unwrap()),
            ("all +12", EqCurve::from_slice(&[12.0; BAND_COUNT]).unwrap()),
            (
                "all -12",
                EqCurve::from_slice(&[-12.0; BAND_COUNT]).unwrap(),
            ),
            (
                "alternating +-12",
                EqCurve::from_slice(&[
                    12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0,
                ])
                .unwrap(),
            ),
            (
                "alternating -+12",
                EqCurve::from_slice(&[
                    -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0, -12.0, 12.0,
                ])
                .unwrap(),
            ),
            (
                "bass boost",
                EqCurve::from_slice(&[6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            ),
            (
                "smile",
                EqCurve::from_slice(&[6.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 6.0]).unwrap(),
            ),
            (
                "one band +12",
                EqCurve::from_slice(&[0.0, 0.0, 0.0, 0.0, 12.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            ),
            (
                "31 Hz +12",
                EqCurve::from_slice(&[12.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
            ),
            (
                "16 kHz +12",
                EqCurve::from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0]).unwrap(),
            ),
            (
                "random",
                EqCurve::from_slice(&[3.0, -7.0, 11.0, -2.0, 0.0, 5.0, -12.0, 8.0, -4.0, 9.0])
                    .unwrap(),
            ),
        ];
        curves.extend(presets::presets().iter().map(|p| (p.id.as_str(), p.curve)));
        curves
    }

    #[test]
    fn response_at_each_centre_matches_the_sliders() {
        let curves = curves();
        let mut lines = Vec::new();
        for rate in [44_100, 48_000] {
            let design = EqDesign::for_rate(rate).unwrap();
            let mut worst_all: f64 = 0.0;
            for (name, curve) in &curves {
                let gains = design.filter_gains_db(curve);
                let mut worst: f64 = 0.0;
                for b in 0..BAND_COUNT {
                    let error = design.response_db(&gains, EqBands::FREQUENCIES_HZ[b])
                        - curve.get(b).unwrap() as f64;
                    worst = worst.max(error.abs());
                }
                let mut between: f64 = 0.0;
                for b in 0..BAND_COUNT - 1 {
                    let mid = design.response_db(
                        &gains,
                        EqBands::FREQUENCIES_HZ[b] * std::f64::consts::SQRT_2,
                    );
                    between = between.max(
                        (mid - (curve.get(b).unwrap() as f64 + curve.get(b + 1).unwrap() as f64)
                            / 2.0)
                            .abs(),
                    );
                }
                worst_all = worst_all.max(worst);
                let filter_gains = gains
                    .iter()
                    .map(|g| format!("{g:.1}"))
                    .collect::<Vec<_>>()
                    .join(",");
                lines.push(format!(
                    "{rate} Hz  {name:<24} centre max err {worst:.3} dB  midpoint dev {between:.2} dB  filter gains [{filter_gains}]  pre-gain {:.2} dB",
                    design.pre_gain_db(&gains)
                ));
                assert!(worst < 1.0, "{name} at {rate} Hz is off by {worst} dB");
            }
            lines.push(format!(
                "{rate} Hz  worst centre error over all curves {worst_all:.3} dB"
            ));
        }
        report("compensation", &lines);
    }

    #[test]
    fn without_compensation_all_plus_six_overshoots() {
        let design = EqDesign::for_rate(48_000).unwrap();
        let naive = [6.0; BAND_COUNT];
        let at_1k = design.response_db(&naive, 1000.0);
        report(
            "compensation",
            &[format!(
                "naive all +6 (filter gain = slider) gives {at_1k:.2} dB at 1 kHz"
            )],
        );
        assert!(at_1k > 9.0);
    }

    #[test]
    fn flat_needs_no_filters_and_no_pre_gain() {
        let design = EqDesign::for_rate(44_100).unwrap();
        let gains = design.filter_gains_db(&EqCurve::FLAT);
        assert!(gains.iter().all(|&g| g == 0.0));
        assert_eq!(0.0, design.pre_gain_db(&gains));
    }

    #[test]
    fn pre_gain_takes_back_the_peak_boost_only() {
        let design = EqDesign::for_rate(48_000).unwrap();
        let cut = design.filter_gains_db(
            &EqCurve::from_slice(&[-6.0, -6.0, -6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
        );
        assert!(design.pre_gain_db(&cut) > -0.75);
        assert_eq!(-design.peak_db(&cut), design.pre_gain_db(&cut));
        let boost = design.filter_gains_db(
            &EqCurve::from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 0.0, 0.0]).unwrap(),
        );
        assert!((design.pre_gain_db(&boost) + 9.0).abs() <= 0.3);
    }

    #[test]
    fn other_sample_rates_still_work() {
        for rate in [8_000, 16_000, 22_050, 32_000, 88_200, 96_000, 192_000] {
            let design = EqDesign::for_rate(rate).unwrap();
            let curve =
                EqCurve::from_slice(&[6.0, 5.0, 4.0, 2.0, 0.0, 0.0, -3.0, 0.0, 0.0, 0.0]).unwrap();
            let gains = design.filter_gains_db(&curve);
            assert!(
                gains
                    .iter()
                    .all(|&g| g.is_finite() && g.abs() <= MAX_FILTER_DB),
                "{rate}"
            );
            for b in 0..=3 {
                let error = (curve.get(b).unwrap() as f64
                    - design.response_db(&gains, EqBands::FREQUENCIES_HZ[b]))
                .abs();
                assert!(error <= 1.0, "{rate} band {b}");
            }
        }
        let design = EqDesign::for_rate(96_000).unwrap();
        let gains = design.filter_gains_db(
            &EqCurve::from_slice(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 12.0]).unwrap(),
        );
        assert!((design.response_db(&gains, 16_000.0) - 12.0).abs() < 1.0);
    }
}
