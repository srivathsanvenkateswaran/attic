//! Port of analysis/TransitionMeter.kt, including the FFT helper it uses from AudioDsp.kt (kept
//! private here because the shared `dsp` module belongs to another port).
//!
//! Times are milliseconds from the start of the decoded audio. A missing beat means no steady beat
//! was found in that window: an ambient intro, a spoken outro or a fade-out.

mod beat;
mod key;
mod meter;
mod spectrum;
#[cfg(test)]
mod tests;

pub use beat::{BeatTracker, Grid, MIN_CONFIDENCE};
pub use key::{Key, KeyEstimate};
pub use meter::{Beat, EnergyCurve, HOP, HOP_MS, Measurement, SAMPLE_RATE, TransitionMeter};

use attic_core::records::SongTransitions;

/// Raise this if the meter or the key estimate changes, so every song is measured again.
pub const TRANSITIONS_VERSION: i32 = 1;

/// Kotlin's `Math.round`: halves go toward positive infinity, not away from zero.
pub(super) fn java_round_i64(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

pub(super) fn java_round_i32(x: f64) -> i32 {
    (x + 0.5).floor() as i32
}

/// Measures one song from decoded 16 kHz mono PCM and fills its transitions row. `chroma` holds the
/// stored 12-byte chroma frames the key comes from. `None` records a file that was silent or too
/// short to read, so it isn't measured again until the version changes.
pub fn measure_transitions(
    track_key: &str,
    pcm: &[f32],
    expected_ms: Option<i64>,
    chroma: Option<&[u8]>,
    now_ms: i64,
) -> Option<SongTransitions> {
    let mut meter = TransitionMeter::new(expected_ms);
    meter.add(pcm);
    let measured = meter.result()?;
    let key = KeyEstimate::of(chroma);
    Some(SongTransitions {
        track_key: track_key.to_owned(),
        version: TRANSITIONS_VERSION,
        decoded_ms: Some(measured.decoded_ms),
        audio_start_ms: Some(measured.audio_start_ms),
        audio_end_ms: Some(measured.audio_end_ms),
        outro_start_ms: Some(measured.outro_start_ms),
        intro_bpm: measured.intro.as_ref().map(|b| b.bpm),
        intro_beat_ms: measured.intro.as_ref().map(|b| b.beat_ms),
        intro_beat_confidence: measured.intro.as_ref().map(|b| b.confidence),
        outro_bpm: measured.outro.as_ref().map(|b| b.bpm),
        outro_beat_ms: measured.outro.as_ref().map(|b| b.beat_ms),
        outro_beat_confidence: measured.outro.as_ref().map(|b| b.confidence),
        energy: Some(measured.energy),
        key: key.as_ref().map(|k| k.key),
        key_confidence: key.as_ref().map(|k| k.confidence),
        intro_energy: Some(measured.intro_energy),
        outro_energy: Some(measured.outro_energy),
        measured_at: now_ms,
    })
}
