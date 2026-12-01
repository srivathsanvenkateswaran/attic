//! Port of analysis/MelodyMatch.kt and the chroma fingerprint from AudioDsp.kt. Twelve pitch-class
//! strengths per frame, stored as the same bytes Android writes into the database's `chroma` blob.

use std::f64::consts::PI;

/// A pair scoring above this is the same melody in another language, key or edit.
pub const SAME_SONG: f32 = 12.0;

const STACK: usize = 4;
const NEAREST_SHARE: f64 = 0.1;
const GAP: f32 = 0.5;

/// Recognises the same song in another language, key or edit by following the melody over time. The
/// method follows cover-song detection (Serrà et al., 2009). On the test library every same-song pair
/// scored above 21 and every different pair sampled stayed below 6.4.
///
/// Each input holds 12 unsigned bytes per frame, as [`chroma_frames`] writes them.
pub fn score(first: &[u8], second: &[u8]) -> f32 {
    let (a, b) = if first.len() <= second.len() {
        (first, second)
    } else {
        (second, first)
    };
    let rows = a.len() / 12;
    let columns = b.len() / 12;
    if rows <= STACK || columns <= STACK {
        return 0.0;
    }

    let rotation = best_rotation(a, b);
    let similarity = stacked_similarity(a, b, rows, columns, rotation);
    let height = rows - STACK + 1;
    let width = columns - STACK + 1;
    let row_cut = cutoffs_by_row(&similarity, height, width);
    let column_cut = cutoffs_by_column(&similarity, height, width);

    let mut above = vec![0f32; width + 2];
    let mut above2 = vec![0f32; width + 2];
    let mut current = vec![0f32; width + 2];
    let mut best = 0f32;
    for i in 0..height {
        for j in 0..width {
            let s = similarity[i * width + j];
            let diagonal = above[j + 1];
            let skip_row = above2[j + 1];
            let skip_column = above[j];
            let previous = diagonal.max(skip_row).max(skip_column);
            let value = if s >= row_cut[i] && s >= column_cut[j] {
                previous + 1.0
            } else {
                (previous - GAP).max(0.0)
            };
            current[j + 2] = value;
            best = best.max(value);
        }
        let recycled = above2;
        above2 = above;
        above = current;
        current = recycled;
    }
    best / (height as f32).sqrt()
}

/// The transposition that best lines up the songs' overall pitch profiles.
fn best_rotation(a: &[u8], b: &[u8]) -> usize {
    let pa = profile(a);
    let pb = profile(b);
    let mut best = 0;
    let mut best_dot = f32::NEG_INFINITY;
    for k in 0..12 {
        let mut dot = 0f32;
        for c in 0..12 {
            dot += pa[c] * pb[(c as i32 - k as i32).rem_euclid(12) as usize];
        }
        if dot > best_dot {
            best_dot = dot;
            best = k;
        }
    }
    best
}

fn profile(chroma: &[u8]) -> [f32; 12] {
    let mut out = [0f32; 12];
    for (i, &byte) in chroma.iter().enumerate() {
        out[i % 12] += byte as f32;
    }
    out
}

/// Frame similarity averaged over a short run, so a match means a phrase rather than one chord.
fn stacked_similarity(
    a: &[u8],
    b: &[u8],
    rows: usize,
    columns: usize,
    rotation: usize,
) -> Vec<f32> {
    let mut raw = vec![0f32; rows * columns];
    let mut rotated = vec![0f32; columns * 12];
    for j in 0..columns {
        for c in 0..12 {
            let source = (c as i32 - rotation as i32).rem_euclid(12) as usize;
            rotated[j * 12 + c] = b[j * 12 + source] as f32 / 255.0;
        }
    }
    let mut row = [0f32; 12];
    for i in 0..rows {
        for c in 0..12 {
            row[c] = a[i * 12 + c] as f32 / 255.0;
        }
        for j in 0..columns {
            let mut dot = 0f32;
            let offset = j * 12;
            for c in 0..12 {
                dot += row[c] * rotated[offset + c];
            }
            raw[i * columns + j] = dot;
        }
    }
    let height = rows - STACK + 1;
    let width = columns - STACK + 1;
    let mut out = vec![0f32; height * width];
    for i in 0..height {
        for j in 0..width {
            let mut sum = 0f32;
            for k in 0..STACK {
                sum += raw[(i + k) * columns + j + k];
            }
            out[i * width + j] = sum / STACK as f32;
        }
    }
    out
}

fn cutoffs_by_row(similarity: &[f32], height: usize, width: usize) -> Vec<f32> {
    let keep = (width as f64 * NEAREST_SHARE) as usize;
    let keep = keep.max(1);
    let mut scratch = vec![0f32; width];
    let mut out = vec![0f32; height];
    for (i, cutoff) in out.iter_mut().enumerate() {
        scratch.copy_from_slice(&similarity[i * width..(i + 1) * width]);
        scratch.sort_by(f32::total_cmp);
        *cutoff = scratch[width - keep];
    }
    out
}

fn cutoffs_by_column(similarity: &[f32], height: usize, width: usize) -> Vec<f32> {
    let keep = (height as f64 * NEAREST_SHARE) as usize;
    let keep = keep.max(1);
    let mut scratch = vec![0f32; height];
    let mut out = vec![0f32; width];
    for (j, cutoff) in out.iter_mut().enumerate() {
        for (i, value) in scratch.iter_mut().enumerate() {
            *value = similarity[i * width + j];
        }
        scratch.sort_by(f32::total_cmp);
        *cutoff = scratch[height - keep];
    }
    out
}

const FRAME: usize = 4096;
const HOP: usize = 4000;
const SAMPLE_RATE: f64 = 16_000.0;
const MAX_FRAMES: usize = 2400; // Ten minutes, enough to recognise a song inside a long mix.

/// Twelve pitch-class strengths, four times a second, stored as bytes. This is what melody matching reads.
/// Mono 16 kHz PCM in; the bytes are the ones Android stores, in 12-byte frames of unsigned levels.
pub fn chroma_frames(pcm: &[f32]) -> Vec<u8> {
    let count = if pcm.len() <= FRAME {
        0
    } else {
        ((pcm.len() - FRAME) / HOP).min(MAX_FRAMES)
    };
    let mut out = vec![0u8; count * 12];
    if count == 0 {
        return out;
    }
    let mut spectrum = PowerSpectrum::new(FRAME);
    let window: Vec<f32> = (0..FRAME)
        .map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / (FRAME - 1) as f64).cos()) as f32)
        .collect();
    let bin_hz = SAMPLE_RATE / FRAME as f64;
    let first_bin = (100.0 / bin_hz).ceil() as usize;
    let last_bin = (2000.0 / bin_hz) as usize;
    let pitch_class: Vec<usize> = (first_bin..=last_bin)
        .map(|i| kotlin_round(12.0 * ((i as f64 * bin_hz / 440.0).log2())).rem_euclid(12) as usize)
        .collect();
    let mut windowed = vec![0f32; FRAME];
    let mut power = vec![0f64; FRAME / 2 + 1];
    let mut classes = [0f64; 12];
    for f in 0..count {
        let start = f * HOP;
        windowed.copy_from_slice(&pcm[start..start + FRAME]);
        for (sample, &weight) in windowed.iter_mut().zip(&window) {
            *sample *= weight;
        }
        spectrum.compute(&windowed, &mut power);
        classes.fill(0.0);
        for (i, &class) in pitch_class.iter().enumerate() {
            classes[class] += power[first_bin + i];
        }
        let mut norm = 0.0;
        for class in &mut classes {
            *class = class.sqrt();
            norm += *class * *class;
        }
        norm = norm.sqrt() + 1e-9;
        for (byte, class) in out[f * 12..(f + 1) * 12].iter_mut().zip(&classes) {
            *byte = kotlin_round_byte(class / norm * 255.0);
        }
    }
    out
}

/// Kotlin's `Double.roundToInt()`: floor(x + 0.5), clamped like the JVM's integer conversion.
fn kotlin_round(value: f64) -> i32 {
    let half = (value + 0.5).floor();
    if half <= i32::MIN as f64 {
        i32::MIN
    } else if half >= i32::MAX as f64 {
        i32::MAX
    } else {
        half as i32
    }
}

/// Kotlin's `Int.toByte()`: the low eight bits of the rounded value.
fn kotlin_round_byte(value: f64) -> u8 {
    kotlin_round(value) as u8
}

/// Power spectrum of a real signal, using the radix-2 FFT with its tables computed once.
struct PowerSpectrum {
    cos_table: Vec<f64>,
    sin_table: Vec<f64>,
    reversed: Vec<usize>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl PowerSpectrum {
    fn new(size: usize) -> Self {
        let cos_table: Vec<f64> = (0..size / 2)
            .map(|i| (2.0 * PI * i as f64 / size as f64).cos())
            .collect();
        let sin_table: Vec<f64> = (0..size / 2)
            .map(|i| (2.0 * PI * i as f64 / size as f64).sin())
            .collect();
        let bits = (size as f64).log2().round() as u32;
        let reversed = (0..size)
            .map(|i| ((i as u32).reverse_bits() >> (32 - bits)) as usize)
            .collect();
        Self {
            cos_table,
            sin_table,
            reversed,
            re: vec![0f64; size],
            im: vec![0f64; size],
        }
    }

    /// Writes size/2 + 1 values into `out`.
    fn compute(&mut self, windowed: &[f32], out: &mut [f64]) {
        let size = self.re.len();
        for i in 0..size {
            self.re[i] = windowed[self.reversed[i]] as f64;
            self.im[i] = 0.0;
        }
        let mut span = 2;
        while span <= size {
            let half = span / 2;
            let step = size / span;
            let mut start = 0;
            while start < size {
                for k in 0..half {
                    let wr = self.cos_table[k * step];
                    let wi = -self.sin_table[k * step];
                    let a = start + k;
                    let b = a + half;
                    let tr = wr * self.re[b] - wi * self.im[b];
                    let ti = wr * self.im[b] + wi * self.re[b];
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                }
                start += span;
            }
            span *= 2;
        }
        for (i, value) in out.iter_mut().enumerate() {
            *value = self.re[i] * self.re[i] + self.im[i] * self.im[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random walk through pitch classes, held for a few frames per note, like a melody over time.
    fn melody(seed: i64, notes: usize) -> Vec<i32> {
        let mut r = JavaRandom::new(seed);
        let mut pitch = r.next_int(12);
        let steps = [-2, -1, 1, 2, 5, 7];
        let pitches: Vec<i32> = (0..notes)
            .map(|_| {
                pitch = (pitch + steps[r.next_int(6) as usize] + 12) % 12;
                pitch
            })
            .collect();
        let mut out = Vec::new();
        for p in pitches {
            let repeats = 3 + r.next_int(3);
            for _ in 0..repeats {
                out.push(p);
            }
        }
        out
    }

    fn chroma(pitches: &[i32], seed: i64) -> Vec<u8> {
        let mut r = JavaRandom::new(seed);
        let mut out = vec![0u8; pitches.len() * 12];
        for (frame, &p) in pitches.iter().enumerate() {
            for c in 0..12 {
                let level = if c as i32 == p {
                    0.95
                } else if c as i32 == (p + 7) % 12 {
                    0.25
                } else {
                    0.06 * r.next_double()
                };
                out[frame * 12 + c] = ((level * 255.0) as i32) as u8;
            }
        }
        out
    }

    #[test]
    fn identical_melodies_match() {
        let a = chroma(&melody(1, 200), 1);
        assert!(score(&a, &a) > SAME_SONG);
    }

    #[test]
    fn transposed_melody_matches() {
        let notes = melody(2, 200);
        let transposed: Vec<i32> = notes.iter().map(|p| (p + 3) % 12).collect();
        assert!(score(&chroma(&notes, 1), &chroma(&transposed, 9)) > SAME_SONG);
    }

    #[test]
    fn a_slightly_faster_edit_still_matches() {
        // Drop every 20th frame, as a video edit running a little quicker would.
        let notes = melody(3, 200);
        let faster: Vec<i32> = notes
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 20 != 0)
            .map(|(_, &p)| p)
            .collect();
        assert!(score(&chroma(&notes, 1), &chroma(&faster, 5)) > SAME_SONG);
    }

    #[test]
    fn unrelated_melodies_do_not_match() {
        assert!(score(&chroma(&melody(4, 200), 1), &chroma(&melody(5, 200), 1)) <= SAME_SONG);
    }

    #[test]
    fn too_short_audio_never_matches() {
        assert!(score(&[], &chroma(&melody(6, 200), 1)) <= SAME_SONG);
    }

    /// The bits of java.util.Random the test melodies need: the same LCG, bounds and doubles.
    struct JavaRandom {
        seed: u64,
    }

    impl JavaRandom {
        fn new(seed: i64) -> Self {
            Self {
                seed: (seed as u64) ^ 0x0005_DEEC_E66D,
            }
        }

        fn next(&mut self, bits: u32) -> i32 {
            self.seed =
                self.seed.wrapping_mul(0x0005_DEEC_E66D).wrapping_add(0xB) & ((1u64 << 48) - 1);
            (self.seed >> (48 - bits)) as i32
        }

        fn next_int(&mut self, bound: i32) -> i32 {
            if bound > 0 && (bound as u32).is_power_of_two() {
                ((bound as i64 * self.next(31) as i64) >> 31) as i32
            } else {
                loop {
                    let bits = self.next(31);
                    let value = bits % bound;
                    if bits - value + (bound - 1) >= 0 {
                        return value;
                    }
                }
            }
        }

        fn next_double(&mut self) -> f64 {
            (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1i64 << 53) as f64
        }
    }

    #[test]
    fn java_random_reproduces_the_known_seed_zero_sequence() {
        let mut r = JavaRandom::new(0);
        assert_eq!(
            [-1155484576, -723955400, 1033096058, -1690734402],
            [r.next(32), r.next(32), r.next(32), r.next(32)]
        );
    }

    /// A sine at a known pitch, so the fingerprint's byte encoding can be checked against fixed bytes.
    #[test]
    fn chroma_bytes_match_the_kotlin_encoding() {
        const RATE: usize = 16_000;
        let mut pcm = Vec::new();
        for i in 0..(FRAME + HOP) {
            pcm.push((0.6 * (2.0 * PI * 440.0 * i as f64 / RATE as f64).sin()) as f32);
        }
        let frames = chroma_frames(&pcm);
        assert_eq!(12, frames.len());
        // 440 Hz rounds to pitch class 0; the window leaks into the two neighbours.
        assert_eq!(
            &[255, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2],
            &frames.as_slice()[..12]
        );
    }

    /// Several tones fill more classes; the levels above 127 keep their raw byte, as in the blob.
    #[test]
    fn chroma_frames_keep_the_unsigned_byte_pattern() {
        const RATE: usize = 16_000;
        let mut pcm = Vec::new();
        for i in 0..(FRAME + 3 * HOP) {
            let t = 2.0 * PI * i as f64 / RATE as f64;
            pcm.push(
                (0.25 * (220.0 * t).sin()
                    + 0.20 * (330.0 * t).sin()
                    + 0.15 * (880.0 * t).sin()
                    + 0.10 * (1320.0 * t).sin()) as f32,
            );
        }
        let frames = chroma_frames(&pcm);
        assert_eq!(36, frames.len());
        let expected = [
            202, 13, 0, 0, 0, 0, 1, 155, 3, 0, 0, 4, 202, 13, 0, 0, 0, 0, 1, 155, 3, 0, 0, 4, 202,
            13, 0, 0, 0, 0, 1, 155, 3, 0, 0, 4,
        ];
        assert_eq!(expected.as_slice(), frames.as_slice());
    }
}
