//! A song's key from stored chroma frames, matched against the 24 rotations of the
//! Krumhansl–Kessler profiles. Keys 0–11 are C major to B major, 12–23 C minor to B minor.

const MAJOR: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// A key and the gap between its correlation and the runner-up's, clamped to 0..1.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: i32,
    pub confidence: f32,
}

pub struct KeyEstimate;

impl KeyEstimate {
    /// Null when there is no chroma, less than one frame, or the chroma is flat. Chroma comes as 12
    /// unsigned bytes a frame.
    pub fn of(chroma: Option<&[u8]>) -> Option<Key> {
        let chroma = chroma?;
        if chroma.len() < 12 {
            return None;
        }
        let mut mean = [0.0f64; 12];
        let frames = chroma.len() / 12;
        for f in 0..frames {
            for c in 0..12 {
                mean[c] += chroma[f * 12 + c] as f64;
            }
        }
        if mean.iter().all(|&m| m == mean[0]) {
            return None;
        }
        let mut scores = [0.0f64; 24];
        for key in 0..24 {
            let profile = if key < 12 { &MAJOR } else { &MINOR };
            scores[key] = correlation(&mean, |c| {
                profile[(c as i32 - (key % 12) as i32).rem_euclid(12) as usize]
            });
        }
        let mut order: Vec<usize> = (0..24).collect();
        order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
        let best = order[0];
        Some(Key {
            key: best as i32,
            confidence: ((scores[best] - scores[order[1]]) as f32).clamp(0.0, 1.0),
        })
    }

    /// Steps apart on the Camelot wheel (0–6), counting a relative major/minor pair as one step.
    pub fn camelot_distance(a: i32, b: i32) -> i32 {
        fn position(key: i32) -> (i32, bool) {
            let minor = key >= 12;
            // A relative minor shares the major's position: A minor (21) sits with C major (0).
            let root = if minor { (key - 12 + 3) % 12 } else { key };
            ((root * 7) % 12, minor)
        }
        let (pa, ma) = position(a);
        let (pb, mb) = position(b);
        let around = (pa - pb).abs();
        around.min(12 - around) + i32::from(ma != mb)
    }
}

fn correlation(x: &[f64; 12], y: impl Fn(usize) -> f64) -> f64 {
    let ys: Vec<f64> = (0..12).map(&y).collect();
    let mx = x.iter().sum::<f64>() / 12.0;
    let my = ys.iter().sum::<f64>() / 12.0;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for i in 0..12 {
        sxy += (x[i] - mx) * (ys[i] - my);
        sxx += (x[i] - mx) * (x[i] - mx);
        syy += (ys[i] - my) * (ys[i] - my);
    }
    if sxx <= 0.0 || syy <= 0.0 {
        0.0
    } else {
        sxy / (sxx * syy).sqrt()
    }
}
