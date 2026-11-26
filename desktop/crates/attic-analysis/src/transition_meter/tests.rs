//! Ports of TransitionMeterTest.kt: generated 16 kHz fixtures for tempo, beats, silence, fades,
//! energy and key. Rows mirror the table the Kotlin test prints.

use std::f64::consts::TAU;
use std::time::Instant;

use super::*;

const MASK: u64 = (1u64 << 48) - 1;
const MULTIPLIER: u64 = 0x5DEECE66D;

/// java.util.Random, so the generated fixtures use the same noise and jitter as the Kotlin tests.
struct JavaRandom {
    seed: u64,
    next_next_gaussian: f64,
    have_next_next_gaussian: bool,
}

impl JavaRandom {
    fn new(seed: i64) -> Self {
        Self {
            seed: (seed as u64 ^ MULTIPLIER) & MASK,
            next_next_gaussian: 0.0,
            have_next_next_gaussian: false,
        }
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(0xB) & MASK;
        (self.seed >> (48 - bits)) as i32
    }

    fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1i64 << 53) as f64
    }

    fn next_gaussian(&mut self) -> f64 {
        if self.have_next_next_gaussian {
            self.have_next_next_gaussian = false;
            return self.next_next_gaussian;
        }
        let (v1, v2, s) = loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                break (v1, v2, s);
            }
        };
        let multiplier = (-2.0 * s.ln() / s).sqrt();
        self.next_next_gaussian = v2 * multiplier;
        self.have_next_next_gaussian = true;
        v1 * multiplier
    }
}

fn row(case: &str, expected: &str, measured: &str) {
    println!("| {case} | {expected} | {measured} |");
}

fn silence(seconds: f64) -> Vec<f32> {
    vec![0.0; (seconds * SAMPLE_RATE as f64) as usize]
}

fn noise(seconds: f64, db: f64, seed: i64) -> Vec<f32> {
    let mut random = JavaRandom::new(seed);
    let amp = 10f64.powf(db / 20.0) as f32;
    (0..(seconds * SAMPLE_RATE as f64) as usize)
        .map(|_| (random.next_gaussian() * amp as f64) as f32)
        .collect()
}

fn clicks(bpm: f64, seconds: f64, first_beat_s: f64, noise_db: f64) -> Vec<f32> {
    let mut out = noise(seconds, noise_db, 1);
    let mut t = first_beat_s;
    while t < seconds {
        let at = super::java_round_i64(t * SAMPLE_RATE as f64) as usize;
        for i in 0..80 {
            if at + i < out.len() {
                let value = 0.8
                    * (-(i as f64) / 20.0).exp()
                    * (TAU * 1_000.0 * i as f64 / SAMPLE_RATE as f64).sin();
                out[at + i] += value as f32;
            }
        }
        t += 60.0 / bpm;
    }
    out
}

/// A slow-moving A minor chord with no attack in it.
fn pad(seconds: f64, seed: i64, level: f64) -> Vec<f32> {
    let mut base = noise(seconds, -55.0, seed);
    let notes = [220.0f64, 261.63, 329.63];
    for (i, sample) in base.iter_mut().enumerate() {
        let s = i as f64 / SAMPLE_RATE as f64;
        let swell = 0.8 + 0.2 * (TAU * 0.05 * s).sin();
        let mut v = 0.0;
        for &f in &notes {
            v += (TAU * f * s).sin();
        }
        *sample += (level * swell * v / notes.len() as f64) as f32;
    }
    base
}

/// A rock beat over a sustained chord: kick on beats 1 and 3, snare on 2 and 4, a quieter hat on
/// every eighth, and a little noise.
fn drum_loop(bpm: f64, seconds: f64, first_beat_s: f64, seed: i64, jitter_s: f64) -> Vec<f32> {
    let mut out = pad(seconds, seed, 0.12);
    let mut random = JavaRandom::new(seed);
    let beat = 60.0 / bpm;
    let mut t = first_beat_s;
    let mut n = 0;
    while t < seconds {
        let jitter = if jitter_s > 0.0 {
            (random.next_double() * 2.0 - 1.0) * jitter_s
        } else {
            0.0
        };
        let at = super::java_round_i64((t + jitter) * SAMPLE_RATE as f64).max(0) as usize;
        if n % 2 == 0 {
            for i in 0..2_400 {
                if at + i >= out.len() {
                    break;
                }
                let f = 50.0 + 70.0 * (-(i as f64) / 300.0).exp();
                let value = 0.7
                    * (-(i as f64) / 900.0).exp()
                    * (TAU * f * i as f64 / SAMPLE_RATE as f64).sin();
                out[at + i] += value as f32;
            }
        } else {
            for i in 0..2_000 {
                if at + i >= out.len() {
                    break;
                }
                let body = 0.25
                    * (-(i as f64) / 500.0).exp()
                    * (TAU * 190.0 * i as f64 / SAMPLE_RATE as f64).sin();
                let value = body + 0.3 * (-(i as f64) / 400.0).exp() * random.next_gaussian();
                out[at + i] += value as f32;
            }
        }
        for half in 0..2 {
            let hat =
                super::java_round_i64((t + half as f64 * beat / 2.0) * SAMPLE_RATE as f64) as usize;
            for i in 0..500 {
                if hat + i < out.len() {
                    let value = 0.04 * (-(i as f64) / 100.0).exp() * random.next_gaussian();
                    out[hat + i] += value as f32;
                }
            }
        }
        t += beat;
        n += 1;
    }
    out
}

fn apply_fade(audio: &mut [f32], from_s: f64, to_s: f64, fade_in: bool) {
    let from = (from_s * SAMPLE_RATE as f64) as usize;
    let to = ((to_s * SAMPLE_RATE as f64) as usize).min(audio.len());
    for (i, sample) in audio.iter_mut().enumerate().take(to).skip(from) {
        let p = (i - from) as f64 / (to - from) as f64;
        *sample *= (if fade_in { p } else { 1.0 - p }) as f32;
    }
    if !fade_in {
        for sample in &mut audio[to..] {
            *sample = 0.0;
        }
    }
}

fn measure(audio: &[f32], expected_ms: Option<i64>) -> Option<Measurement> {
    let mut meter = TransitionMeter::new(expected_ms);
    let mut i = 0;
    while i < audio.len() {
        let end = audio.len().min(i + 4_096);
        meter.add(&audio[i..end]);
        i = end;
    }
    meter.result()
}

fn check_beat(label: &str, bpm: f64, first_beat_s: f64, beat: &Beat) {
    // Half or double time is the same grid for lining beats up (the planner folds it), so it passes
    // and is reported.
    let heard = [bpm, bpm / 2.0, bpm * 2.0]
        .into_iter()
        .min_by(|a, b| {
            ((beat.bpm - a).abs())
                .partial_cmp(&(beat.bpm - b).abs())
                .unwrap()
        })
        .unwrap();
    let tempo_error = (beat.bpm - heard).abs() / heard * 100.0;
    let period = 60_000.0 / bpm;
    let offset = beat.beat_ms as f64 - first_beat_s * 1000.0;
    let raw = offset - (offset / period).floor() * period;
    let phase_error = if raw > period / 2.0 {
        raw - period
    } else {
        raw
    };
    let octave = if heard != bpm {
        format!(
            " (read at {} time)",
            if heard < bpm { "half" } else { "double" }
        )
    } else {
        String::new()
    };
    row(
        label,
        &format!("{bpm:.1} BPM"),
        &format!(
            "{:.2} BPM{}, error {:.2} %, phase {:+.0} ms, conf {:.2}",
            beat.bpm, octave, tempo_error, phase_error, beat.confidence
        ),
    );
    assert!(tempo_error < 1.0, "{label} tempo {}", beat.bpm);
    assert!(phase_error.abs() <= 20.0, "{label} phase {phase_error}");
    assert!(
        beat.confidence >= MIN_CONFIDENCE,
        "{} confidence {}",
        label,
        beat.confidence
    );
}

fn assert_beat(label: &str, bpm: f64, first_beat_s: f64, beat: Option<&Beat>) {
    let beat = beat.unwrap_or_else(|| panic!("{label}: no beat"));
    check_beat(label, bpm, first_beat_s, beat);
}

// ---- tempo and beats ----

#[test]
fn click_tracks_read_their_tempo_and_phase() {
    for bpm in [80.0, 100.0, 120.0, 128.0, 150.0, 174.0] {
        let first_beat = 0.137;
        let audio = clicks(bpm, 60.0, first_beat, -50.0);
        let result = measure(&audio, None).expect("clicks measured");
        assert_beat(
            &format!("clicks {bpm} BPM, intro"),
            bpm,
            first_beat,
            result.intro.as_ref(),
        );
        assert_beat(
            &format!("clicks {bpm} BPM, outro"),
            bpm,
            first_beat,
            result.outro.as_ref(),
        );
    }
}

#[test]
fn a_drum_loop_under_a_pad_reads_its_tempo() {
    for bpm in [92.0, 118.0, 126.0, 140.0] {
        let audio = drum_loop(bpm, 60.0, 0.25, bpm as i64, 0.0);
        let result = measure(&audio, None).expect("drum loop measured");
        assert_beat(
            &format!("drum loop {bpm} BPM, intro"),
            bpm,
            0.25,
            result.intro.as_ref(),
        );
        assert_beat(
            &format!("drum loop {bpm} BPM, outro"),
            bpm,
            0.25,
            result.outro.as_ref(),
        );
    }
}

#[test]
fn a_loosely_played_beat_in_noise_still_reads() {
    // Every hit up to 12 ms early or late, as a drummer plays, over noise at -30 dB.
    let mut audio = drum_loop(124.0, 60.0, 0.4, 11, 0.012);
    let noisy = noise(60.0, -30.0, 12);
    for (sample, added) in audio.iter_mut().zip(noisy) {
        *sample += added;
    }
    let result = measure(&audio, None).expect("loose drums measured");
    assert_beat(
        "loose drums 124 BPM in noise, intro",
        124.0,
        0.4,
        result.intro.as_ref(),
    );
    assert_beat(
        "loose drums 124 BPM in noise, outro",
        124.0,
        0.4,
        result.outro.as_ref(),
    );
}

#[test]
fn a_pad_with_no_beat_has_no_confident_grid() {
    let audio = pad(40.0, 7, 0.2);
    let result = measure(&audio, None).expect("pad measured");
    let intro = result.intro.as_ref();
    let measured = intro.map_or_else(
        || "no grid".to_owned(),
        |beat| format!("{:.1} BPM conf {:.2}", beat.bpm, beat.confidence),
    );
    row("pad, no beat", "no grid", &measured);
    assert!(
        intro.is_none_or(|beat| beat.confidence < MIN_CONFIDENCE),
        "pad confidence {}",
        intro.map_or(-1.0, |beat| beat.confidence)
    );
}

// ---- silence and the outro ----

#[test]
fn leading_and_trailing_silence_are_found() {
    let mut audio = silence(2.5);
    audio.extend(drum_loop(120.0, 40.0, 0.0, 3, 0.0));
    audio.extend(silence(4.0));
    let result = measure(&audio, None).expect("silence fixture measured");
    row(
        "silence 2.5 s before",
        "2500 ms",
        &format!("{} ms", result.audio_start_ms),
    );
    row(
        "silence 4 s after",
        "425000 ms end",
        &format!("{} ms end", result.audio_end_ms),
    );
    assert!(
        (result.audio_start_ms as f64 - 2_500.0).abs() <= 50.0,
        "start {}",
        result.audio_start_ms
    );
    assert!(
        (result.audio_end_ms as f64 - 42_500.0).abs() <= 50.0,
        "end {}",
        result.audio_end_ms
    );
    assert!(
        (result.decoded_ms as f64 - 46_500.0).abs() <= 20.0,
        "decoded {}",
        result.decoded_ms
    );
}

#[test]
fn a_cold_ending_has_its_outro_at_the_end() {
    let audio = drum_loop(120.0, 40.0, 0.0, 4, 0.0);
    let result = measure(&audio, None).expect("cold ending measured");
    row(
        "cold ending",
        &format!("outro at {} ms", result.audio_end_ms),
        &format!("{} ms", result.outro_start_ms),
    );
    assert!(
        result.audio_end_ms - result.outro_start_ms <= 1_000,
        "outro {} end {}",
        result.outro_start_ms,
        result.audio_end_ms
    );
}

#[test]
fn a_fade_out_starts_the_outro() {
    // 40 s of music, the last 10 s fading out linearly in amplitude.
    let mut audio = drum_loop(120.0, 40.0, 0.0, 5, 0.0);
    apply_fade(&mut audio, 30.0, 40.0, false);
    let result = measure(&audio, None).expect("fade-out measured");
    row(
        "linear fade-out from 30 s",
        "about 30000 ms",
        &format!("{} ms", result.outro_start_ms),
    );
    assert!(
        (result.outro_start_ms as f64 - 30_000.0).abs() <= 2_000.0,
        "outro {}",
        result.outro_start_ms
    );
    let last = EnergyCurve::decode(*result.outro_energy.last().unwrap());
    let early = EnergyCurve::decode(result.outro_energy[0]);
    assert!(last < early - 15.0, "curve {early} → {last}");
}

#[test]
fn a_fade_in_shows_in_the_intro_curve() {
    let mut audio = drum_loop(120.0, 40.0, 0.0, 6, 0.0);
    apply_fade(&mut audio, 0.0, 8.0, true);
    let result = measure(&audio, None).expect("fade-in measured");
    let curve: Vec<f64> = result
        .intro_energy
        .iter()
        .map(|&value| EnergyCurve::decode(value))
        .collect();
    // Fully up by 9 s, well down in the first second.
    row(
        "linear fade-in over 8 s",
        "rises to 0 dB by 8 s",
        &format!("{:.1} dB at 0.5 s, {:.1} dB at 9 s", curve[1], curve[18]),
    );
    assert!(curve[1] < -12.0, "start {}", curve[1]);
    assert!(curve[18] > -3.0, "at 9 s {}", curve[18]);
    assert!(
        result.audio_start_ms < 1_500,
        "start ms {}",
        result.audio_start_ms
    );
}

#[test]
fn silence_alone_measures_nothing() {
    assert!(measure(&silence(10.0), None).is_none());
}

#[test]
fn energy_is_higher_for_busier_music() {
    let busy = measure(&drum_loop(140.0, 30.0, 0.0, 8, 0.0), None).expect("loop measured");
    let calm = measure(&pad(30.0, 8, 0.2), None).expect("pad measured");
    row(
        "energy, drum loop vs pad",
        "loop higher",
        &format!("{:.2} vs {:.2}", busy.energy, calm.energy),
    );
    assert!(
        busy.energy > calm.energy + 0.1,
        "busy {} calm {}",
        busy.energy,
        calm.energy
    );
}

#[test]
fn a_long_file_keeps_only_its_ends() {
    // Six minutes: the meter keeps the first and last 90 s, and still finds both ends' beats.
    let audio = clicks(128.0, 360.0, 0.05, -50.0);
    let result = measure(&audio, Some(360_000)).expect("long file measured");
    assert_beat(
        "six-minute clicks, outro",
        128.0,
        0.05,
        result.outro.as_ref(),
    );
    assert!(
        (result.decoded_ms as f64 - 360_000.0).abs() <= 20.0,
        "decoded {}",
        result.decoded_ms
    );
}

#[test]
fn knowing_the_length_skips_the_middle_and_changes_nothing_at_the_ends() {
    let mut audio = drum_loop(126.0, 240.0, 0.3, 10, 0.0);
    apply_fade(&mut audio, 230.0, 240.0, false);
    let full = measure(&audio, None).expect("full measured");
    let hinted = measure(&audio, Some(240_000)).expect("hinted measured");
    let mut full_without_energy = full.clone();
    full_without_energy.energy = 0.0;
    let mut hinted_without_energy = hinted.clone();
    hinted_without_energy.energy = 0.0;
    assert_eq!(full_without_energy, hinted_without_energy);
    assert!(
        (full.energy - hinted.energy).abs() <= 0.05,
        "full {} hinted {}",
        full.energy,
        hinted.energy
    );
    assert_beat("length known, outro", 126.0, 0.3, hinted.outro.as_ref());
    // A header that's a few seconds out still leaves the whole last 90 s measured.
    let later = measure(&audio, Some(243_000)).expect("later hint measured");
    assert_eq!(full.outro, later.outro);
}

#[test]
fn cost_per_minute_of_audio() {
    let audio = drum_loop(120.0, 240.0, 0.0, 9, 0.0);
    fn per_minute(audio: &[f32], expected_ms: Option<i64>) -> f64 {
        for _ in 0..2 {
            let _ = measure(audio, expected_ms);
        }
        let started = Instant::now();
        let runs = 3;
        for _ in 0..runs {
            let _ = measure(audio, expected_ms);
        }
        started.elapsed().as_secs_f64() * 1_000.0 / runs as f64 / 4.0
    }
    let whole = per_minute(&audio, None);
    let ends = per_minute(&audio, Some(240_000));
    row(
        "cost, 4 min song",
        "per minute of audio",
        &format!("{whole:.1} ms, {ends:.1} ms knowing its length"),
    );
    // Kotlin's 500 ms/min is a JVM figure. The gate builds Rust tests unoptimized, where the same
    // work reads about 2,200 ms/min, so this only catches a gross regression; the count below checks
    // the saving itself without depending on the machine.
    assert!(whole < 5_000.0, "whole {whole}");
    // The saving itself, counted rather than timed, since timings shift with whatever else is running.
    let spectra = |expected_ms: Option<i64>| {
        let mut meter = TransitionMeter::new(expected_ms);
        meter.add(&audio);
        meter.spectrum_frames()
    };
    let counted = spectra(Some(240_000)) as f64 / spectra(None) as f64;
    row(
        "spectra computed, 4 min song",
        "fewer knowing its length",
        &format!("{:.0} % of them", counted * 100.0),
    );
    assert!(counted < 0.8, "{counted}");
}

// ---- key ----

#[test]
fn keys_from_triad_chroma() {
    fn chroma(classes: &[usize]) -> Vec<u8> {
        (0..12 * 40)
            .map(|i| if classes.contains(&(i % 12)) { 200 } else { 20 })
            .collect()
    }
    assert_eq!(KeyEstimate::of(Some(&chroma(&[0, 4, 7]))).unwrap().key, 0); // C major
    let scale = chroma(&[9, 0, 4, 2, 11, 5, 7]);
    let weighted: Vec<u8> = scale
        .iter()
        .enumerate()
        .map(|(i, &value)| match i % 12 {
            9 => 255,
            0 => 230,
            _ => value,
        })
        .collect();
    assert_eq!(KeyEstimate::of(Some(&weighted)).unwrap().key, 21); // A minor
    assert_eq!(KeyEstimate::of(Some(&chroma(&[6, 10, 1]))).unwrap().key, 6); // F# major
    assert!(KeyEstimate::of(Some(&[])).is_none());
}

#[test]
fn camelot_neighbours() {
    assert_eq!(KeyEstimate::camelot_distance(0, 0), 0);
    assert_eq!(KeyEstimate::camelot_distance(0, 7), 1); // C → G
    assert_eq!(KeyEstimate::camelot_distance(0, 5), 1); // C → F
    assert_eq!(KeyEstimate::camelot_distance(0, 21), 1); // C major → A minor
    assert_eq!(KeyEstimate::camelot_distance(0, 6), 6); // C → F#
}

#[test]
fn measure_transitions_fills_one_row() {
    let audio = clicks(120.0, 10.0, 0.1, -50.0);
    let chroma: Vec<u8> = (0..12 * 40)
        .map(|i| {
            if i % 12 == 0 || i % 12 == 4 || i % 12 == 7 {
                200
            } else {
                20
            }
        })
        .collect();
    let row = measure_transitions("key", &audio, Some(10_000), Some(&chroma), 123).unwrap();
    assert_eq!(row.track_key, "key");
    assert_eq!(row.version, TRANSITIONS_VERSION);
    assert_eq!(row.decoded_ms, Some(10_000));
    assert_eq!(
        row.intro_energy.as_ref().unwrap().len(),
        EnergyCurve::BLOCKS
    );
    assert_eq!(
        row.outro_energy.as_ref().unwrap().len(),
        EnergyCurve::BLOCKS
    );
    assert!(row.intro_bpm.is_some());
    assert!(row.outro_bpm.is_some());
    assert_eq!(row.key, Some(0)); // C major, from the stored chroma
    assert!(row.key_confidence.unwrap() > 0.0);
    assert_eq!(row.measured_at, 123);
}
