//! Where a song really starts and ends, its level curve near both ends, and the beat there.

use std::f64::consts::TAU;
use std::sync::LazyLock;

use super::beat::{BeatTracker, Grid};
use super::java_round_i64;
use super::spectrum::PowerSpectrum;

/// 16 kHz mono samples in -1..1, as the decoder produces.
pub const SAMPLE_RATE: usize = 16_000;
/// Samples between level and onset readings.
pub const HOP: usize = 160;
/// Milliseconds per hop.
pub const HOP_MS: i64 = 10;

const FRAME: usize = 512;
const KEEP_FRAMES: usize = 9_000; // 90 s
const SKIP_MARGIN_FRAMES: usize = 500; // 5 s
const BLOCK_FRAMES: usize = 50; // 0.5 s
const SMOOTH_FRAMES: usize = 200; // 2 s
const MIN_FRAMES: usize = 100;
const BEAT_WINDOW_FRAMES: usize = 2_000; // 20 s
const MIN_BEAT_FRAMES: usize = 600; // 6 s
const OUTRO_BEFORE_FRAMES: usize = 1_500;
const OUTRO_AFTER_FRAMES: usize = 500;
const ABSOLUTE_SILENCE_DB: f64 = -60.0;
const RELATIVE_SILENCE_DB: f64 = 45.0;
const OUTRO_DROP_DB: f64 = 8.0;
const DECLINE_STEP_DB: f64 = 0.3;
const LOG_GAIN: f64 = 1_000.0;
/// Mean onset strength per hop that counts as fully busy. See the ported fixtures for what they read.
const ENERGY_FULL_SCALE: f64 = 6.0;
const ENERGY_SMOOTH_FRAMES: f64 = 25.0;
/// A Hann-windowed frame's flux peaks once an onset is well inside it, about this long after the
/// frame's start. Both songs share it, so it cancels in beat alignment and only matters for absolute
/// positions.
const ONSET_LATENCY_MS: f64 = 0.0;
const HISTOGRAM_FLOOR_DB: f64 = -120.0;
const HISTOGRAM_STEP_DB: f64 = 0.5;
const HISTOGRAM_BINS: usize = 260;

/// 24 bands, log-spaced from 40 Hz to 8 kHz, as FFT bin edges at 31.25 Hz a bin.
static BAND_EDGES: LazyLock<Vec<usize>> = LazyLock::new(|| {
    let mut edges: Vec<usize> = (0..=24)
        .map(|i| {
            let hz = 40.0 * (8_000.0f64 / 40.0).powf(i as f64 / 24.0);
            ((hz / (SAMPLE_RATE as f64 / FRAME as f64)).round() as i64)
                .clamp(1, (FRAME / 2 + 1) as i64) as usize
        })
        .collect();
    for i in 1..edges.len() {
        if edges[i] <= edges[i - 1] {
            edges[i] = edges[i - 1] + 1;
        }
    }
    edges
});

fn histogram_bin(db: f64) -> usize {
    let bin = ((db - HISTOGRAM_FLOOR_DB) / HISTOGRAM_STEP_DB).floor() as i64;
    bin.clamp(0, (HISTOGRAM_BINS - 1) as i64) as usize
}

/// Levels relative to the song's reference, a byte per half second: 0 is the reference level and each
/// step is 0.5 dB below it.
pub struct EnergyCurve;

impl EnergyCurve {
    /// Milliseconds per level byte.
    pub const BLOCK_MS: i64 = 500;
    /// Bytes in one curve: 30 s at two per second.
    pub const BLOCKS: usize = 60;

    /// Quantises a level relative to the reference into one stored byte.
    pub fn encode(relative_db: f64) -> u8 {
        java_round_i64(-relative_db * 2.0).clamp(0, 255) as u8
    }

    /// Turns a stored byte back into dB relative to the reference.
    pub fn decode(value: u8) -> f64 {
        -(value as f64) / 2.0
    }
}

/// A beat grid: `bpm`, and one beat at `beat_ms`; the others are `beat_ms + k × 60000 / bpm`.
#[derive(Debug, Clone, PartialEq)]
pub struct Beat {
    pub bpm: f64,
    pub beat_ms: i64,
    pub confidence: f32,
}

impl Beat {
    /// Milliseconds between beats.
    pub fn period_ms(&self) -> f64 {
        60_000.0 / self.bpm
    }
}

/// Times and readings from one decoded song. Curves hold `EnergyCurve::BLOCKS` bytes each, two per
/// second, forward from the start and backward from the end respectively.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub decoded_ms: i64,
    pub audio_start_ms: i64,
    pub audio_end_ms: i64,
    /// After this the song only gets quieter. Equal to `audio_end_ms` for a cold ending.
    pub outro_start_ms: i64,
    pub intro: Option<Beat>,
    pub outro: Option<Beat>,
    /// Mean onset strength over the song, 0..1: how busy it is, whatever its loudness.
    pub energy: f32,
    pub intro_energy: Vec<u8>,
    pub outro_energy: Vec<u8>,
}

/// Measures a song from 16 kHz mono audio, fed in decoder-sized pieces. It keeps two numbers per 10 ms
/// hop for the first and last 90 s only, plus a histogram of half-second levels and running sums, so
/// memory stays about 150 KB whatever the song's length.
///
/// Given the song's `expected_ms` (from the file's header), it skips the spectrum for the middle of
/// the song, which nothing reads, and keeps only its level. `energy` then comes from the two ends.
pub struct TransitionMeter {
    skip_from: usize,
    skip_until: usize,
    /// False until a frame's bands have been worked out since the last skipped one, so flux isn't read
    /// against stale bands.
    primed: bool,
    spectrum_frames: usize,
    spectrum: PowerSpectrum,
    window: Vec<f32>,
    windowed: Vec<f32>,
    power: Vec<f64>,
    previous_bands: Vec<f64>,
    history: Vec<f32>,
    history_filled: usize,
    hop_filled: usize,
    hop_squares: f64,
    head_level: Vec<f32>,
    head_flux: Vec<f32>,
    tail_level: Vec<f32>,
    tail_flux: Vec<f32>,
    frames: usize,
    block_histogram: Vec<i64>,
    block_squares: f64,
    block_frames: usize,
    flux_sum: f64,
    flux_mean: f64,
    flux_frames: usize,
}

impl TransitionMeter {
    pub fn new(expected_ms: Option<i64>) -> Self {
        let expected = expected_ms
            .filter(|&ms| ms > 0)
            .map(|ms| (ms / HOP_MS) as usize);
        let (skip_from, skip_until) = match expected {
            Some(e) if e > 2 * KEEP_FRAMES + SKIP_MARGIN_FRAMES => {
                (KEEP_FRAMES, e - KEEP_FRAMES - SKIP_MARGIN_FRAMES)
            }
            _ => (usize::MAX, usize::MAX),
        };
        let bands = BAND_EDGES.len() - 1;
        Self {
            skip_from,
            skip_until,
            primed: false,
            spectrum_frames: 0,
            spectrum: PowerSpectrum::new(FRAME),
            window: (0..FRAME)
                .map(|i| (0.5 - 0.5 * (TAU * i as f64 / (FRAME - 1) as f64).cos()) as f32)
                .collect(),
            windowed: vec![0.0; FRAME],
            power: vec![0.0; FRAME / 2 + 1],
            previous_bands: vec![0.0; bands],
            history: vec![0.0; FRAME],
            history_filled: 0,
            hop_filled: 0,
            hop_squares: 0.0,
            head_level: vec![0.0; KEEP_FRAMES],
            head_flux: vec![0.0; KEEP_FRAMES],
            tail_level: vec![0.0; KEEP_FRAMES],
            tail_flux: vec![0.0; KEEP_FRAMES],
            frames: 0,
            block_histogram: vec![0; HISTOGRAM_BINS],
            block_squares: 0.0,
            block_frames: 0,
            flux_sum: 0.0,
            flux_mean: 0.0,
            flux_frames: 0,
        }
    }

    /// How many frames got a spectrum: the meter's main cost.
    pub fn spectrum_frames(&self) -> usize {
        self.spectrum_frames
    }

    /// Adds mono samples in -1..1 at 16 kHz.
    pub fn add(&mut self, samples: &[f32]) {
        for &x in samples {
            self.history[self.history_filled % FRAME] = x;
            self.history_filled += 1;
            self.hop_squares += (x * x) as f64;
            self.hop_filled += 1;
            if self.hop_filled == HOP {
                self.close_hop();
                self.hop_filled = 0;
                self.hop_squares = 0.0;
            }
        }
    }

    fn close_hop(&mut self) {
        let mean_square = self.hop_squares / HOP as f64;
        let level = (10.0 * (mean_square + 1e-12).log10()) as f32;
        let index = self.frames;
        let skipped = index >= self.skip_from && index < self.skip_until;
        let flux = if skipped {
            self.primed = false;
            0.0
        } else {
            self.flux()
        };
        if index < KEEP_FRAMES {
            self.head_level[index] = level;
            self.head_flux[index] = flux;
        }
        let slot = index % KEEP_FRAMES;
        self.tail_level[slot] = level;
        self.tail_flux[slot] = flux;
        self.frames += 1;
        self.block_squares += mean_square;
        self.block_frames += 1;
        if self.block_frames == BLOCK_FRAMES {
            let db = 10.0 * (self.block_squares / BLOCK_FRAMES as f64 + 1e-12).log10();
            self.block_histogram[histogram_bin(db)] += 1;
            self.block_squares = 0.0;
            self.block_frames = 0;
        }
        if skipped {
            return;
        }
        // Onset strength above its running half-second mean: spikes count, steady sound doesn't.
        self.flux_mean += (flux as f64 - self.flux_mean) / ENERGY_SMOOTH_FRAMES;
        if level as f64 > ABSOLUTE_SILENCE_DB {
            self.flux_sum += (flux as f64 - self.flux_mean).max(0.0);
            self.flux_frames += 1;
        }
    }

    /// Positive change in log band power since the last hop, summed over bands.
    fn flux(&mut self) -> f32 {
        if self.history_filled < FRAME {
            return 0.0;
        }
        let start = self.history_filled % FRAME;
        for i in 0..FRAME {
            self.windowed[i] = self.history[(start + i) % FRAME] * self.window[i];
        }
        self.spectrum.compute(&self.windowed, &mut self.power);
        self.spectrum_frames += 1;
        let first = !self.primed;
        self.primed = true;
        let mut flux = 0.0;
        for b in 0..self.previous_bands.len() {
            let mut sum = 0.0;
            for value in self
                .power
                .iter()
                .take(BAND_EDGES[b + 1])
                .skip(BAND_EDGES[b])
            {
                sum += value;
            }
            let value = (1.0 + LOG_GAIN * sum).ln();
            let rise = value - self.previous_bands[b];
            if rise > 0.0 {
                flux += rise;
            }
            self.previous_bands[b] = value;
        }
        if first && self.history_filled > FRAME {
            0.0
        } else {
            flux as f32
        }
    }

    /// Null when the song was all silence or too short to say anything about.
    pub fn result(&self) -> Option<Measurement> {
        if self.frames < MIN_FRAMES {
            return None;
        }
        let reference = self.reference_db()?;
        let threshold = ABSOLUTE_SILENCE_DB.max(reference - RELATIVE_SILENCE_DB);
        let start =
            (0..self.frames.min(KEEP_FRAMES)).find(|&i| self.level(i) as f64 > threshold)?;
        let tail_first = self.frames.saturating_sub(KEEP_FRAMES);
        let end = (tail_first..self.frames)
            .rev()
            .find(|&i| self.level(i) as f64 > threshold)
            .map(|i| i + 1)?;
        if end <= start {
            return None;
        }
        let outro_start = self.outro_start(start, end, reference);
        let intro = self.beat(start, end.min(start + BEAT_WINDOW_FRAMES), start);
        let outro_from = start.max(tail_first.max(outro_start.saturating_sub(OUTRO_BEFORE_FRAMES)));
        let outro_to = end.min(outro_start + OUTRO_AFTER_FRAMES);
        let outro = if outro_to >= outro_from && outro_to - outro_from >= MIN_BEAT_FRAMES {
            self.beat(outro_from, outro_to, outro_start)
        } else {
            None
        };
        let mean_flux = if self.flux_frames == 0 {
            0.0
        } else {
            self.flux_sum / self.flux_frames as f64
        };
        Some(Measurement {
            decoded_ms: self.frames as i64 * HOP_MS,
            audio_start_ms: start as i64 * HOP_MS,
            audio_end_ms: end as i64 * HOP_MS,
            outro_start_ms: outro_start as i64 * HOP_MS,
            intro,
            outro,
            energy: (mean_flux / ENERGY_FULL_SCALE).clamp(0.0, 1.0) as f32,
            intro_energy: self.curve(start as i64, true, reference),
            outro_energy: self.curve(end as i64, false, reference),
        })
    }

    /// Whether frame [i]'s numbers were kept (the first or last 90 s).
    fn kept(&self, i: usize) -> bool {
        i < self.frames && (i < KEEP_FRAMES || i >= self.frames.saturating_sub(KEEP_FRAMES))
    }

    fn level(&self, i: usize) -> f32 {
        if i < KEEP_FRAMES {
            self.head_level[i]
        } else {
            self.tail_level[i % KEEP_FRAMES]
        }
    }

    fn flux_at(&self, i: usize) -> f32 {
        if i < KEEP_FRAMES {
            self.head_flux[i]
        } else {
            self.tail_flux[i % KEEP_FRAMES]
        }
    }

    /// The song's "full" level: the 90th percentile of its half-second levels, ignoring silence.
    fn reference_db(&self) -> Option<f64> {
        let first = histogram_bin(ABSOLUTE_SILENCE_DB) + 1;
        let total: i64 = (first..HISTOGRAM_BINS)
            .map(|bin| self.block_histogram[bin])
            .sum();
        if total == 0 {
            return None;
        }
        let wanted = java_round_i64(total as f64 * 0.9).max(1);
        let mut seen = 0;
        for (bin, count) in self
            .block_histogram
            .iter()
            .enumerate()
            .take(HISTOGRAM_BINS)
            .skip(first)
        {
            seen += count;
            if seen >= wanted {
                return Some(HISTOGRAM_FLOOR_DB + (bin as f64 + 0.5) * HISTOGRAM_STEP_DB);
            }
        }
        None
    }

    /// Mean power in dB of the frames in [from, to) that were kept; null if none were.
    fn mean_db(&self, from: i64, to: i64) -> Option<f64> {
        let mut sum = 0.0;
        let mut count = 0usize;
        for i in from.max(0)..to.min(self.frames as i64) {
            let i = i as usize;
            if !self.kept(i) {
                continue;
            }
            sum += 10f64.powf(self.level(i) as f64 / 10.0);
            count += 1;
        }
        if count == 0 {
            None
        } else {
            Some(10.0 * (sum / count as f64 + 1e-12).log10())
        }
    }

    /// Scanning back from [end] in half-second blocks, each judged over the two seconds around it: the
    /// end of the last block within [OUTRO_DROP_DB] of [reference].
    fn outro_start(&self, start: usize, end: usize, reference: f64) -> usize {
        let earliest = start.max(self.frames.saturating_sub(KEEP_FRAMES));
        let mut block_end = end;
        while block_end >= earliest.saturating_add(BLOCK_FRAMES) {
            let middle = block_end - BLOCK_FRAMES / 2;
            let Some(level) = self.mean_db(
                middle as i64 - (SMOOTH_FRAMES / 2) as i64,
                (middle + SMOOTH_FRAMES / 2) as i64,
            ) else {
                break;
            };
            if level >= reference - OUTRO_DROP_DB {
                return self.start_of_decline(block_end, earliest, level).min(end);
            }
            block_end -= BLOCK_FRAMES;
        }
        earliest.max(block_end)
    }

    /// A fade-out crosses [OUTRO_DROP_DB] part way down, so from there this keeps walking back while the
    /// level still rises going backwards, to where the decline began.
    fn start_of_decline(&self, from: usize, earliest: usize, level_at_from: f64) -> usize {
        let mut block_end = from;
        let mut level = level_at_from;
        let mut flat = 0usize;
        while block_end >= earliest.saturating_add(2 * BLOCK_FRAMES) {
            let middle = block_end - BLOCK_FRAMES - BLOCK_FRAMES / 2;
            let Some(earlier) = self.mean_db(
                middle as i64 - (SMOOTH_FRAMES / 2) as i64,
                (middle + SMOOTH_FRAMES / 2) as i64,
            ) else {
                break;
            };
            if earlier >= level + DECLINE_STEP_DB {
                flat = 0;
            } else {
                flat += 1;
                if flat >= 2 {
                    break;
                }
            }
            if earlier > level {
                level = earlier;
            }
            block_end -= BLOCK_FRAMES;
        }
        block_end + flat * BLOCK_FRAMES
    }

    fn curve(&self, from: i64, forward: bool, reference: f64) -> Vec<u8> {
        (0..EnergyCurve::BLOCKS)
            .map(|b| {
                let b = b as i64;
                let block_start = if forward {
                    from + b * BLOCK_FRAMES as i64
                } else {
                    from - (EnergyCurve::BLOCKS as i64 - b) * BLOCK_FRAMES as i64
                };
                let db = self
                    .mean_db(block_start, block_start + BLOCK_FRAMES as i64)
                    .unwrap_or(reference - 127.5);
                EnergyCurve::encode(db - reference)
            })
            .collect()
    }

    /// Tempo and beat phase over frames [from, to), with the reported beat the one nearest [anchor].
    fn beat(&self, from: usize, to: usize, anchor: usize) -> Option<Beat> {
        if to < from || to - from < MIN_BEAT_FRAMES {
            return None;
        }
        let onsets: Vec<f32> = (from..to)
            .map(|i| if self.kept(i) { self.flux_at(i) } else { 0.0 })
            .collect();
        let grid: Grid = BeatTracker::track(&onsets)?;
        let anchor_frame = (anchor as i64 - from as i64) as f64;
        let k = java_round_i64((anchor_frame - grid.first_beat) / grid.period);
        let beat_frame = grid.first_beat + k as f64 * grid.period;
        Some(Beat {
            bpm: 60_000.0 / (grid.period * HOP_MS as f64),
            beat_ms: java_round_i64((from as f64 + beat_frame) * HOP_MS as f64 + ONSET_LATENCY_MS),
            confidence: grid.confidence,
        })
    }
}
