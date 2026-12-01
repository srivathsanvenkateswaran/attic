//! Port of analysis/SongAnalyzer.kt and AnalysisProgress.kt. One decode feeds the model, the
//! loudness meter and the transition meter; this module turns that decode into the rows the store
//! keeps, and scores stored embeddings for moods.

use std::path::Path;
use std::time::Instant;

use attic_core::records::{
    MoodInputRow, SongAnalysis, SongLoudness as SongLoudnessRow, SongMoods, SongStyles,
    SongTransitions,
};

use crate::dsp::{Chroma, MelSpectrogram};
use crate::effnet::{self, EffnetModel};
use crate::loudness::LoudnessMeter;
use crate::melody;
use crate::mood_heads::{MoodHeads, MoodSignals};
use crate::pcm::{self, DecodedAudio};
use crate::styles::{StyleCodec, StyleScore};
use crate::transition_meter::{self, TRANSITIONS_VERSION};

/// Raise this if the model or its input changes, so every song gets analysed again.
pub const MODEL_VERSION: i32 = 1;
/// Raise this if the loudness measure changes, so every song is measured again.
pub const LOUDNESS_VERSION: i32 = 1;
/// Raise this if the mood heads, their input or `MoodSignals`' order change.
pub const MOOD_VERSION: i32 = 1;

pub use crate::effnet::{EMBEDDING_SIZE, STYLE_COUNT};

#[derive(Debug, thiserror::Error)]
pub enum AnalyzerError {
    #[error("cannot load the sound model: {0}")]
    Model(#[from] effnet::EffnetError),
    #[error("cannot load the mood heads: {0}")]
    Moods(#[from] crate::mood_heads::MoodError),
    #[error("cannot encode styles: {0}")]
    Styles(#[from] crate::styles::StyleError),
    #[error("mood heads did not load")]
    NoMoodHeads,
}

/// The sound embedding and melody fingerprint, with the embedding's length before unit-normalising.
/// That length is what lets the mood heads score a song exactly rather than approximately.
#[derive(Debug, Clone)]
pub struct Sound {
    pub embedding: Vec<f32>,
    pub chroma: Vec<u8>,
    pub styles: Vec<StyleScore>,
    /// The embedding's length before it was made unit length.
    pub norm: f32,
}

/// What one song's decode produced, as rows ready for `attic_store::Store`, plus the time spent in
/// the transition meter for the log.
#[derive(Debug, Clone)]
pub struct Analysis {
    pub sound: Option<Sound>,
    pub song_analysis: Option<SongAnalysis>,
    pub styles: Option<SongStyles>,
    pub loudness: SongLoudnessRow,
    pub transitions: SongTransitions,
    /// Time spent in the transition meter, for the worker's log.
    pub transition_nanos: u64,
}

impl Analysis {
    /// The rows Android writes for a file it cannot read: nulls, recorded at the current versions so
    /// the worker does not retry the file until one of those versions changes.
    pub fn unreadable(track_key: &str, now_ms: i64) -> Self {
        Self {
            sound: None,
            song_analysis: Some(SongAnalysis {
                track_key: track_key.to_owned(),
                model_version: MODEL_VERSION,
                embedding: None,
                chroma: None,
                analyzed_at: now_ms,
                embedding_norm: None,
            }),
            styles: None,
            loudness: unreadable_loudness(track_key, now_ms),
            transitions: unreadable_transitions(track_key, now_ms),
            transition_nanos: 0,
        }
    }

    /// True when a file could not be read or was too short for the model.
    pub fn is_unreadable(&self) -> bool {
        self.sound.is_none()
    }
}

/// One decode's measured rows, before the model decides whether there is a sound embedding too.
struct Measurements {
    decoded: DecodedAudio,
    chroma: Vec<u8>,
    loudness: SongLoudnessRow,
    transitions: SongTransitions,
    transition_nanos: u64,
}

fn unreadable_loudness(track_key: &str, now_ms: i64) -> SongLoudnessRow {
    SongLoudnessRow {
        track_key: track_key.to_owned(),
        version: LOUDNESS_VERSION,
        integrated_lufs: None,
        sample_peak: None,
        measured_at: now_ms,
    }
}

fn unreadable_transitions(track_key: &str, now_ms: i64) -> SongTransitions {
    SongTransitions {
        track_key: track_key.to_owned(),
        version: TRANSITIONS_VERSION,
        decoded_ms: None,
        audio_start_ms: None,
        audio_end_ms: None,
        outro_start_ms: None,
        intro_bpm: None,
        intro_beat_ms: None,
        intro_beat_confidence: None,
        outro_bpm: None,
        outro_beat_ms: None,
        outro_beat_confidence: None,
        energy: None,
        key: None,
        key_confidence: None,
        intro_energy: None,
        outro_energy: None,
        measured_at: now_ms,
    }
}

/// Decodes once: 16 kHz mono for the model and the melody fingerprint, the file's own interleaved
/// samples for loudness, and both for the transition meter. Loudness must see the decoder's own
/// channels; a mono downmix reads three to six dB low.
fn measure(track_key: &str, path: &Path, now_ms: i64) -> Option<Measurements> {
    let decoded = match pcm::decode(path) {
        Ok(decoded) => decoded,
        Err(error) => {
            log::warn!(
                "Could not decode {track_key} at {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let mut meter = LoudnessMeter::new(decoded.sample_rate, decoded.channels);
    meter.add(&decoded.samples);
    let loudness = meter.result();
    let chroma = Chroma::frames(&decoded.mono);
    let started = Instant::now();
    let transitions = transition_meter::measure_transitions(
        track_key,
        &decoded.mono,
        decoded.length_ms,
        Some(&chroma),
        now_ms,
    )
    .unwrap_or_else(|| unreadable_transitions(track_key, now_ms));
    Some(Measurements {
        decoded,
        chroma,
        loudness: SongLoudnessRow {
            track_key: track_key.to_owned(),
            version: LOUDNESS_VERSION,
            integrated_lufs: loudness.integrated_lufs,
            sample_peak: Some(loudness.sample_peak),
            measured_at: now_ms,
        },
        transitions,
        transition_nanos: started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
    })
}

/// Measures a file without running the model, for songs that are missing only loudness or
/// transitions. An unreadable file still gets rows, so the worker does not retry it on every run.
pub fn measure_rows(
    track_key: &str,
    path: &Path,
    now_ms: i64,
) -> (SongLoudnessRow, SongTransitions) {
    match measure(track_key, path, now_ms) {
        Some(measured) => (measured.loudness, measured.transitions),
        None => (
            unreadable_loudness(track_key, now_ms),
            unreadable_transitions(track_key, now_ms),
        ),
    }
}

/// Turns one audio file into what radio, genres, volume levelling and smart transitions need: a sound
/// embedding, a melody fingerprint, its top styles, its loudness and its transition points.
pub struct SongAnalyzer {
    model: EffnetModel,
    mel: MelSpectrogram,
}

impl SongAnalyzer {
    /// Loads the bundled model. The model is only needed when a song still needs sound or styles.
    pub fn new() -> Result<Self, AnalyzerError> {
        Ok(Self {
            model: EffnetModel::from_assets()?,
            mel: MelSpectrogram::new(),
        })
    }

    /// Analyses one file. A file that cannot be decoded gives the same unreadable rows Android
    /// writes, so a bad file never stops the worker.
    pub fn analyze(&mut self, track_key: &str, path: &Path, now_ms: i64) -> Analysis {
        let Some(measured) = measure(track_key, path, now_ms) else {
            return Analysis::unreadable(track_key, now_ms);
        };
        let patches = self.mel.patches(measured.decoded.model_samples());
        let sound = if patches.is_empty() {
            log::warn!(
                "Too little audio to analyse {track_key}: {} samples",
                measured.decoded.mono.len()
            );
            None
        } else {
            match self.model.run(&patches, true) {
                Ok(output) => Some(Sound {
                    embedding: output.embedding,
                    chroma: measured.chroma.clone(),
                    styles: output.styles,
                    norm: output.norm,
                }),
                Err(error) => {
                    log::warn!("Could not run the sound model for {track_key}: {error}");
                    None
                }
            }
        };
        let song_analysis = Some(SongAnalysis {
            track_key: track_key.to_owned(),
            model_version: MODEL_VERSION,
            embedding: sound.as_ref().map(|s| effnet::to_bytes(&s.embedding)),
            chroma: sound.as_ref().map(|_| measured.chroma),
            analyzed_at: now_ms,
            embedding_norm: sound.as_ref().map(|s| s.norm),
        });
        let styles = match sound.as_ref() {
            None => None,
            Some(sound) => match StyleCodec::encode(&sound.styles) {
                Ok(top) => Some(SongStyles {
                    track_key: track_key.to_owned(),
                    model_version: MODEL_VERSION,
                    top,
                }),
                Err(error) => {
                    log::warn!("Could not encode styles for {track_key}: {error}");
                    None
                }
            },
        };
        Analysis {
            sound,
            song_analysis,
            styles,
            loudness: measured.loudness,
            transitions: measured.transitions,
            transition_nanos: measured.transition_nanos,
        }
    }
}

/// Scores stored embeddings with the mood heads, one batch at a time. The heads load on the first
/// batch, so an app with every song already scored never pays for them.
pub struct MoodScorer {
    heads: Option<MoodHeads>,
}

impl MoodScorer {
    pub fn new() -> Self {
        Self { heads: None }
    }

    /// Scores up to one batch of embeddings into rows ready for `Store::save_moods`. `exact` is false
    /// when the embedding length is unknown: the length-dependent heads then have no answer.
    pub fn score_batch(
        &mut self,
        inputs: &[MoodInputRow],
    ) -> Result<Vec<SongMoods>, AnalyzerError> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        if self.heads.is_none() {
            self.heads = Some(MoodHeads::from_assets()?);
        }
        let heads = self.heads.as_mut().ok_or(AnalyzerError::NoMoodHeads)?;
        let embeddings: Vec<Vec<f32>> = inputs
            .iter()
            .map(|row| effnet::to_floats(&row.embedding))
            .collect();
        let norms: Vec<Option<f32>> = inputs.iter().map(|row| row.embedding_norm).collect();
        let signals = heads.score(&embeddings, &norms)?;
        let mut scored = Vec::with_capacity(inputs.len());
        for (row, values) in inputs.iter().zip(signals) {
            scored.push(SongMoods {
                track_key: row.track_key.clone(),
                version: MOOD_VERSION,
                exact: row.embedding_norm.is_some_and(|norm| norm > 0.0),
                scores: MoodSignals::encode(&values)?,
            });
        }
        Ok(scored)
    }
}

impl Default for MoodScorer {
    fn default() -> Self {
        Self::new()
    }
}

/// How far song analysis has got, in the words Android's Settings shows. Desktop draws its own
/// states from the service's snapshot; this keeps the port's arithmetic and start test together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisProgress {
    pub done: u32,
    pub total: u32,
    pub running: bool,
}

impl AnalysisProgress {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32
        }
    }

    pub fn can_start(&self) -> bool {
        !self.running && self.done < self.total
    }

    /// Android's wording for the Settings row.
    pub fn status(&self) -> String {
        if self.running {
            format!("Analysing songs: {} of {}", self.done, self.total)
        } else if self.done >= self.total {
            format!("All {} songs analysed.", self.total)
        } else {
            format!(
                "{} of {} songs analysed. The rest continue next time the phone charges.",
                self.done, self.total
            )
        }
    }
}

/// The melody fingerprint the radio compares, exposed for callers that already have decoded mono.
pub fn chroma_of(pcm: &[f32]) -> Vec<u8> {
    melody::chroma_frames(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_file_records_null_rows_at_the_current_versions() {
        let analysis = Analysis::unreadable("a", 123);
        assert!(analysis.is_unreadable());
        if let Some(row) = analysis.song_analysis {
            assert_eq!(row.model_version, MODEL_VERSION);
            assert_eq!(row.embedding, None);
            assert_eq!(row.embedding_norm, None);
        } else {
            panic!("an unreadable file still has an analysis row");
        }
        assert_eq!(analysis.loudness.version, LOUDNESS_VERSION);
        assert_eq!(analysis.loudness.integrated_lufs, None);
        assert_eq!(analysis.transitions.version, TRANSITIONS_VERSION);
        assert_eq!(analysis.transitions.decoded_ms, None);
    }

    #[test]
    fn running_shows_how_far_it_has_got() {
        assert_eq!(
            AnalysisProgress {
                done: 120,
                total: 602,
                running: true
            }
            .status(),
            "Analysing songs: 120 of 602"
        );
    }

    #[test]
    fn finished_and_waiting_have_their_own_status() {
        assert_eq!(
            AnalysisProgress {
                done: 602,
                total: 602,
                running: false
            }
            .status(),
            "All 602 songs analysed."
        );
        assert_eq!(
            AnalysisProgress {
                done: 120,
                total: 602,
                running: false
            }
            .status(),
            "120 of 602 songs analysed. The rest continue next time the phone charges."
        );
    }

    #[test]
    fn the_bar_and_button_follow_the_counts() {
        let progress = AnalysisProgress {
            done: 150,
            total: 600,
            running: true,
        };
        assert!((progress.fraction() - 0.25).abs() < 1e-6);
        assert!(!progress.can_start());
        let empty = AnalysisProgress {
            done: 0,
            total: 0,
            running: false,
        };
        assert_eq!(empty.fraction(), 0.0);
        assert!(!empty.can_start());
        let partial = AnalysisProgress {
            done: 1,
            total: 2,
            running: false,
        };
        assert!(partial.can_start());
    }
}
