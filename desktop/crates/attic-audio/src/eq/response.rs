//! Port of `EqResponse.kt`: the real frequency response for drawing under the sliders.

use crate::eq::EqCurve;
use crate::eq::design::{EqDesign, log_spaced};

/// What the filters do after compensation, not a line joining the knobs, so the screen shows the
/// dips and overshoots the ear hears. `gains_db` leaves out the pre-gain, so the drawing sits on
/// 0 dB where the curve is flat.
#[derive(Debug, Clone, PartialEq)]
pub struct EqResponse {
    pub frequencies_hz: Vec<f32>,
    pub gains_db: Vec<f32>,
    pub pre_gain_db: f32,
}

impl EqResponse {
    /// The default plot: 128 points from 20 Hz to 20 kHz at 48 kHz.
    pub fn of(curve: &EqCurve) -> Self {
        Self::with_options(curve, 48_000, Self::DEFAULT_POINTS, 20.0, 20_000.0)
            .expect("the default options are constants and always valid")
    }

    /// The number of points in the default plot.
    pub const DEFAULT_POINTS: usize = 128;

    /// The response at custom rate, point count and frequency range. `None` when there are fewer
    /// than two points or the rate is zero, rather than a panic on bad input.
    pub fn with_options(
        curve: &EqCurve,
        sample_rate: u32,
        points: usize,
        from_hz: f64,
        to_hz: f64,
    ) -> Option<Self> {
        if points < 2 {
            return None;
        }
        let design = EqDesign::for_rate(sample_rate)?;
        let filter_gains = design.filter_gains_db(curve);
        let cascade = design.cascade(&filter_gains);
        let mut frequencies = Vec::with_capacity(points);
        let mut gains = Vec::with_capacity(points);
        for i in 0..points {
            let f = log_spaced(from_hz, to_hz, i, points);
            frequencies.push(f as f32);
            gains.push(cascade.db_at(crate::eq::biquad::cos_of(f, sample_rate)) as f32);
        }
        Some(Self {
            frequencies_hz: frequencies,
            gains_db: gains,
            pre_gain_db: design.pre_gain_db(&filter_gains) as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::EqBands;
    use crate::eq::bands::BAND_COUNT;
    use crate::eq::test_audio::report;

    #[test]
    fn flat_is_a_straight_line_at_zero() {
        let r = EqResponse::of(&EqCurve::FLAT);
        assert_eq!(EqResponse::DEFAULT_POINTS, r.gains_db.len());
        assert!(r.gains_db.iter().all(|&g| g == 0.0));
        assert!((r.frequencies_hz[0] - 20.0).abs() <= 1e-3);
        assert!((r.frequencies_hz[EqResponse::DEFAULT_POINTS - 1] - 20_000.0).abs() <= 1e-1);
        assert_eq!(0.0, r.pre_gain_db);
    }

    #[test]
    fn follows_the_sliders() {
        let curve =
            EqCurve::from_slice(&[6.0, 4.0, 2.0, 0.0, -2.0, -2.0, 0.0, 2.0, 4.0, 6.0]).unwrap();
        let r = EqResponse::with_options(&curve, 44_100, 2048, 20.0, 20_000.0).unwrap();
        for b in 0..BAND_COUNT {
            let f = EqBands::FREQUENCIES_HZ[b];
            let i = r
                .frequencies_hz
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (*a - f as f32).abs().total_cmp(&(*b - f as f32).abs()))
                .unwrap()
                .0;
            assert!(
                (curve.get(b).unwrap() - r.gains_db[i]).abs() <= 0.5,
                "band {b}"
            );
        }
        assert!(r.pre_gain_db < -5.5);
    }

    #[test]
    fn cheap_enough_for_every_slider_move() {
        let curves: Vec<EqCurve> = (0..64)
            .map(|i| {
                EqCurve::new(std::array::from_fn(|b| {
                    (((i * 7 + b * 3) % 49) as f32 - 24.0) * 0.5
                }))
            })
            .collect();
        for _ in 0..2_000 {
            EqResponse::of(&curves[0]);
        }
        let runs = 5_000;
        let mut sink = 0.0;
        let start = std::time::Instant::now();
        for i in 0..runs {
            sink += EqResponse::of(&curves[i % curves.len()]).gains_db[64];
        }
        let each = start.elapsed().as_nanos() / runs as u128;
        let design = EqDesign::for_rate(48_000).unwrap();
        let solve_start = std::time::Instant::now();
        for i in 0..runs {
            sink += design.filter_gains_db(&curves[i % curves.len()])[0] as f32;
        }
        let solve = solve_start.elapsed().as_nanos() / runs as u128;
        report(
            "response",
            &[format!(
                "EqResponse.of 128 points: {:.1} us per call (compensation solve alone {:.1} us) [{}]",
                each as f64 / 1000.0,
                solve as f64 / 1000.0,
                if sink.is_nan() { "nan" } else { "ok" }
            )],
        );
        // Android's 2 ms bound was measured on a JIT-compiled JVM. This crate's tests run with
        // `profile.dev`, which leaves our own DSP unoptimised, so the same work costs a little
        // over 2 ms there; keep the original tight bound for optimised builds.
        let limit = if cfg!(debug_assertions) {
            10_000_000
        } else {
            2_000_000
        };
        assert!(each < limit, "{each} ns");
    }
}
