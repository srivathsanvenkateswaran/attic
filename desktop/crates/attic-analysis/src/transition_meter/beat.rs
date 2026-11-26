//! Tempo and beat phase from an onset-strength envelope at 100 frames a second: autocorrelation
//! weighted toward 120 BPM, a comb for the phase, then a straight line through the picked beats.

use super::java_round_i32;

/// Below this a window counts as having no beat: an ambient intro, a spoken outro, a fade-out.
pub const MIN_CONFIDENCE: f32 = 0.35;

const MIN_LAG: usize = 30; // 200 BPM
const MAX_LAG: usize = 100; // 60 BPM
const PRIOR_BPM: f64 = 120.0;
const PRIOR_OCTAVES: f64 = 1.0;
const FRAMES_PER_MINUTE: f64 = 6_000.0;
const MIN_SALIENCE: f64 = 2.5;
const SALIENCE_RANGE: f64 = 3.0;

/// A tempo grid: `period` and `first_beat` in frames, counted from the envelope's start.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub period: f64,
    pub first_beat: f64,
    pub confidence: f32,
}

/// Finds one grid in an onset envelope. The line fit pins the period well below 0.5 % over 20 s,
/// which matters: without time-stretching, a period error turns straight into drift across a fade.
pub struct BeatTracker;

impl BeatTracker {
    /// Returns `None` when the envelope is flat, too short, or has no tempo with a steady phase.
    pub fn track(raw: &[f32]) -> Option<Grid> {
        let salience = salience(raw);
        let onsets = normalised(raw)?;
        let n = onsets.len();
        if n < MAX_LAG * 3 {
            return None;
        }
        let mut ac = vec![0.0; 2 * MAX_LAG + 2];
        for lag in 0..ac.len() {
            if lag >= n {
                break;
            }
            let mut sum = 0.0;
            for t in 0..n - lag {
                sum += onsets[t] * onsets[t + lag];
            }
            ac[lag] = sum / (n - lag) as f64;
        }
        if ac[0] <= 0.0 {
            return None;
        }
        let mut score = vec![0.0; MAX_LAG + 2];
        for lag in (MIN_LAG - 1)..=(MAX_LAG + 1) {
            let bpm = FRAMES_PER_MINUTE / lag as f64;
            let octaves = (bpm / PRIOR_BPM).ln() / 2f64.ln();
            let prior = (-0.5 * (octaves / PRIOR_OCTAVES) * (octaves / PRIOR_OCTAVES)).exp();
            score[lag] = prior * (ac[lag] + 0.5 * ac[(2 * lag).min(ac.len() - 1)]);
        }
        let mut best = MIN_LAG;
        for lag in MIN_LAG..=MAX_LAG {
            if score[lag] > score[best] {
                best = lag;
            }
        }
        let (a, b, c) = (score[best - 1], score[best], score[best + 1]);
        let denominator = a - 2.0 * b + c;
        let mut period = best as f64
            + if denominator < 0.0 {
                (0.5 * (a - c) / denominator).clamp(-0.5, 0.5)
            } else {
                0.0
            };

        // Phase: the offset whose comb collects the most onset strength.
        let mut phase = 0.0;
        let mut phase_score = -1.0;
        let mut offset = 0.0;
        while offset < period {
            let mut sum = 0.0;
            let mut t = offset;
            while t < n as f64 {
                let at = (java_round_i32(t) as usize).min(n - 1);
                sum += onsets[at];
                t += period;
            }
            if sum > phase_score {
                phase_score = sum;
                phase = offset;
            }
            offset += 1.0;
        }

        // Refine twice: pick the strongest onset near each expected beat, then fit a line through them.
        let mut first = phase;
        for _ in 0..2 {
            let mut ks = Vec::new();
            let mut ts = Vec::new();
            let mut k = 0i32;
            loop {
                let expected = first + k as f64 * period;
                if expected >= n as f64 {
                    break;
                }
                let reach = 0.15 * period;
                let lo = (java_round_i32(expected - reach).max(0) as usize).min(n - 1);
                let hi = (java_round_i32(expected + reach).max(0) as usize).min(n - 1);
                let mut at: Option<usize> = None;
                for i in lo..=hi {
                    if at.is_none_or(|a| onsets[i] > onsets[a]) {
                        at = Some(i);
                    }
                }
                if let Some(i) = at
                    && onsets[i] > 0.3
                {
                    ks.push(k as f64);
                    ts.push(peak(&onsets, i));
                }
                k += 1;
            }
            if ks.len() < 4 {
                return None;
            }
            let mean_k = average(&ks);
            let mean_t = average(&ts);
            let mut sxy = 0.0;
            let mut sxx = 0.0;
            for i in 0..ks.len() {
                sxy += (ks[i] - mean_k) * (ts[i] - mean_t);
                sxx += (ks[i] - mean_k) * (ks[i] - mean_k);
            }
            if sxx <= 0.0 {
                return None;
            }
            period = sxy / sxx;
            first = mean_t - period * mean_k;
        }
        if period < MIN_LAG as f64 * 0.9 || period > MAX_LAG as f64 * 1.1 {
            return None;
        }

        // How periodic the envelope is at that tempo, against how much of it is on the beats.
        let periodicity = interpolated(&ac, period) / ac[0];
        let mut on_beat = 0.0;
        let mut beats = 0usize;
        let mut t = first;
        while t < n as f64 {
            if t >= 0.0 {
                let at = (java_round_i32(t) as usize).clamp(0, n - 1);
                on_beat += onsets[at];
                beats += 1;
            }
            t += period;
        }
        let mean = average(&onsets);
        let contrast = if beats == 0 || mean <= 0.0 {
            0.0
        } else {
            (on_beat / beats as f64) / mean
        };
        let shape = 0.5 * (periodicity / 0.5).clamp(0.0, 1.0)
            + 0.5 * ((contrast - 1.0) / 4.0).clamp(0.0, 1.0);
        // A beat needs onsets that stand out: steady sound only ever flickers a little.
        let confidence =
            (shape * ((salience - MIN_SALIENCE) / SALIENCE_RANGE).clamp(0.0, 1.0)) as f32;
        while first < 0.0 {
            first += period;
        }
        Some(Grid {
            period,
            first_beat: first,
            confidence,
        })
    }
}

/// How far the envelope's peaks stand above its typical value: its 99th percentile over its median.
fn salience(raw: &[f32]) -> f64 {
    if raw.is_empty() {
        return 0.0;
    }
    let mut sorted = raw.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted[sorted.len() / 2] as f64;
    let top = sorted[((sorted.len() as f64 * 0.99) as usize).min(sorted.len() - 1)] as f64;
    top / (median + 1e-6)
}

/// The envelope minus its local mean over half a second, clipped at zero, scaled so its peaks are near 1.
fn normalised(raw: &[f32]) -> Option<Vec<f64>> {
    let n = raw.len();
    if n == 0 {
        return None;
    }
    let half = 25;
    let mut prefix = vec![0.0; n + 1];
    for i in 0..n {
        prefix[i + 1] = prefix[i] + raw[i] as f64;
    }
    let out: Vec<f64> = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(n);
            (raw[i] as f64 - (prefix[hi] - prefix[lo]) / (hi - lo) as f64).max(0.0)
        })
        .collect();
    let mut sorted = out.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let scale = sorted[((n as f64 * 0.99) as usize).min(n - 1)];
    if scale <= 1e-9 {
        return None;
    }
    Some(out.into_iter().map(|v| (v / scale).min(2.0)).collect())
}

/// Sub-frame position of the peak at [i], by a parabola through its neighbours.
fn peak(values: &[f64], i: usize) -> f64 {
    if i == 0 || i >= values.len() - 1 {
        return i as f64;
    }
    let a = values[i - 1];
    let b = values[i];
    let c = values[i + 1];
    let denominator = a - 2.0 * b + c;
    if denominator < 0.0 {
        i as f64 + (0.5 * (a - c) / denominator).clamp(-0.5, 0.5)
    } else {
        i as f64
    }
}

fn interpolated(values: &[f64], at: f64) -> f64 {
    let i = (at.floor() as usize).clamp(0, values.len() - 2);
    let f = at - i as f64;
    values[i] * (1.0 - f) + values[i + 1] * f
}

fn average(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}
