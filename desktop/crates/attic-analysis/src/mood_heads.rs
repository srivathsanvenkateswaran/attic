//! Port of analysis/MoodHeads.kt and analysis/MoodSignals.kt: the nine classifier heads run on stored
//! embeddings, the order of the 64 scores, and the blob codec used by `SongMoods.scores`.

use std::path::Path;

use ort::{environment::Environment, error::Error as OrtError, session::Session};

use crate::effnet::{EMBEDDING_SIZE, EffnetError, assets_dir};

pub const DIR: &str = "moods";
const INPUT: &str = "embeddings";

#[derive(Debug, thiserror::Error)]
pub enum MoodError {
    #[error("cannot read mood head: {0}")]
    Io(#[from] std::io::Error),
    #[error("assets: {0}")]
    Assets(#[from] EffnetError),
    #[error("ONNX Runtime: {0}")]
    Ort(#[from] OrtError),
    #[error("expected one norm per embedding")]
    MismatchedInputs,
    #[error("expected {expected} embedding values, got {got}")]
    WrongEmbeddingSize { expected: usize, got: usize },
    #[error("no moodtheme tag named {0}")]
    UnknownTag(String),
    #[error("expected {expected} mood signals, got {got}")]
    WrongSignalCount { expected: usize, got: usize },
}

/// A song's mood scores: what Essentia's classifier heads say about its embedding, one number per
/// output, in a fixed order. The first eight are single heads ([`HAPPY`] to [`ENGAGEMENT`]); the 56
/// after [`THEME_START`] are the moodtheme head's tags, in [`THEME_TAGS`] order. A missing value is
/// NaN: a song scored without its embedding's length has no tags and no engagement.
pub struct MoodSignals;

impl MoodSignals {
    pub const HAPPY: usize = 0;
    pub const SAD: usize = 1;
    pub const RELAXED: usize = 2;
    pub const AGGRESSIVE: usize = 3;
    pub const PARTY: usize = 4;
    pub const DANCEABLE: usize = 5;
    pub const INSTRUMENTAL: usize = 6;
    pub const ENGAGEMENT: usize = 7;
    pub const THEME_START: usize = 8;

    /// The moodtheme head's tags, in the order of its output (its metadata file's `classes`).
    pub const THEME_TAGS: &'static [&'static str] = &[
        "action",
        "adventure",
        "advertising",
        "background",
        "ballad",
        "calm",
        "children",
        "christmas",
        "commercial",
        "cool",
        "corporate",
        "dark",
        "deep",
        "documentary",
        "drama",
        "dramatic",
        "dream",
        "emotional",
        "energetic",
        "epic",
        "fast",
        "film",
        "fun",
        "funny",
        "game",
        "groovy",
        "happy",
        "heavy",
        "holiday",
        "hopeful",
        "inspiring",
        "love",
        "meditative",
        "melancholic",
        "melodic",
        "motivational",
        "movie",
        "nature",
        "party",
        "positive",
        "powerful",
        "relaxing",
        "retro",
        "romantic",
        "sad",
        "sexy",
        "slow",
        "soft",
        "soundscape",
        "space",
        "sport",
        "summer",
        "trailer",
        "travel",
        "upbeat",
        "uplifting",
    ];
    pub const SIZE: usize = Self::THEME_START + Self::THEME_TAGS.len();
    const MISSING: u16 = 0xFFFF;
    const SCALE: f32 = 65_534.0;

    /// The signal index of a moodtheme tag.
    pub fn tag(name: &str) -> Result<usize, MoodError> {
        Self::THEME_TAGS
            .iter()
            .position(|tag| *tag == name)
            .map(|index| Self::THEME_START + index)
            .ok_or_else(|| MoodError::UnknownTag(name.to_string()))
    }

    /// Two bytes a value, little-endian, as a fraction of 1; 0xFFFF for a missing one.
    pub fn encode(signals: &[f32]) -> Result<Vec<u8>, MoodError> {
        if signals.len() != Self::SIZE {
            return Err(MoodError::WrongSignalCount {
                expected: Self::SIZE,
                got: signals.len(),
            });
        }
        let mut bytes = Vec::with_capacity(Self::SIZE * 2);
        for value in signals {
            let raw = if value.is_nan() {
                Self::MISSING
            } else {
                (value.clamp(0.0, 1.0) * Self::SCALE).round() as u16
            };
            bytes.extend(raw.to_le_bytes());
        }
        Ok(bytes)
    }

    /// Always [`MoodSignals::SIZE`] values; a short blob leaves the rest missing.
    pub fn decode(bytes: &[u8]) -> Vec<f32> {
        bytes
            .chunks_exact(2)
            .map(|chunk| {
                let raw = u16::from_le_bytes([chunk[0], chunk[1]]);
                if raw == Self::MISSING {
                    f32::NAN
                } else {
                    raw as f32 / Self::SCALE
                }
            })
            .chain(std::iter::repeat_n(
                f32::NAN,
                Self::SIZE.saturating_sub(bytes.len() / 2),
            ))
            .collect()
    }
}

/// One head: which of its outputs go to which [`MoodSignals`] index.
#[derive(Debug, Clone, Copy)]
pub struct Head {
    pub file: &'static str,
    pub outputs: &'static [(usize, usize)],
    pub needs_length: bool,
}

const HAPPY: Head = Head {
    file: "mood_happy-discogs-effnet-1.onnx",
    outputs: &[(0, MoodSignals::HAPPY)],
    needs_length: false,
};
const SAD: Head = Head {
    file: "mood_sad-discogs-effnet-1.onnx",
    outputs: &[(1, MoodSignals::SAD)],
    needs_length: false,
};
const RELAXED: Head = Head {
    file: "mood_relaxed-discogs-effnet-1.onnx",
    outputs: &[(1, MoodSignals::RELAXED)],
    needs_length: false,
};
const AGGRESSIVE: Head = Head {
    file: "mood_aggressive-discogs-effnet-1.onnx",
    outputs: &[(0, MoodSignals::AGGRESSIVE)],
    needs_length: false,
};
const PARTY: Head = Head {
    file: "mood_party-discogs-effnet-1.onnx",
    outputs: &[(1, MoodSignals::PARTY)],
    needs_length: false,
};
const DANCEABLE: Head = Head {
    file: "danceability-discogs-effnet-1.onnx",
    outputs: &[(0, MoodSignals::DANCEABLE)],
    needs_length: false,
};
const INSTRUMENTAL: Head = Head {
    file: "voice_instrumental-discogs-effnet-1.onnx",
    outputs: &[(0, MoodSignals::INSTRUMENTAL)],
    needs_length: false,
};
const ENGAGEMENT: Head = Head {
    file: "engagement_regression-discogs-effnet-1.onnx",
    outputs: &[(0, MoodSignals::ENGAGEMENT)],
    needs_length: true,
};
const MOODTHEME: Head = Head {
    file: "mtg_jamendo_moodtheme-discogs-effnet-1.onnx",
    outputs: THEME_OUTPUTS,
    needs_length: true,
};
const THEME_OUTPUTS: &[(usize, usize)] = &[
    (0, 8),
    (1, 9),
    (2, 10),
    (3, 11),
    (4, 12),
    (5, 13),
    (6, 14),
    (7, 15),
    (8, 16),
    (9, 17),
    (10, 18),
    (11, 19),
    (12, 20),
    (13, 21),
    (14, 22),
    (15, 23),
    (16, 24),
    (17, 25),
    (18, 26),
    (19, 27),
    (20, 28),
    (21, 29),
    (22, 30),
    (23, 31),
    (24, 32),
    (25, 33),
    (26, 34),
    (27, 35),
    (28, 36),
    (29, 37),
    (30, 38),
    (31, 39),
    (32, 40),
    (33, 41),
    (34, 42),
    (35, 43),
    (36, 44),
    (37, 45),
    (38, 46),
    (39, 47),
    (40, 48),
    (41, 49),
    (42, 50),
    (43, 51),
    (44, 52),
    (45, 53),
    (46, 54),
    (47, 55),
    (48, 56),
    (49, 57),
    (50, 58),
    (51, 59),
    (52, 60),
    (53, 61),
    (54, 62),
    (55, 63),
];

/// The heads, with the column of each output Attic keeps. Classes are in each file's metadata.
pub const HEADS: &[Head] = &[
    HAPPY,
    SAD,
    RELAXED,
    AGGRESSIVE,
    PARTY,
    DANCEABLE,
    INSTRUMENTAL,
    ENGAGEMENT,
    MOODTHEME,
];

/// The class each kept output names, as the metadata files spell it, for the test that checks columns.
pub const KEPT_CLASSES: &[(&str, &str)] = &[
    ("mood_happy", "happy"),
    ("mood_sad", "sad"),
    ("mood_relaxed", "relaxed"),
    ("mood_aggressive", "aggressive"),
    ("mood_party", "party"),
    ("danceability", "danceable"),
    ("voice_instrumental", "instrumental"),
    ("engagement_regression", "engagement"),
];

/// The length a unit embedding is given when its own is unknown. Over 169 of the owner's songs
/// the lengths ran 2.4 to 6.4 (10th to 90th percentile); 3.0 kept the single heads' ranking
/// closest to the reference.
pub const APPROXIMATE_SCALE: f32 = 3.0;

/// Essentia's classifier heads for Discogs-EffNet, run on stored embeddings. Each head is a small
/// network from a 1,280-number embedding to a few scores; the files are bundled unmodified under
/// `assets/moods/`.
///
/// The heads were trained on the raw embeddings of single patches. Attic stores a song's mean
/// embedding at unit length, so [`MoodHeads::score`] multiplies it back by its length when that is
/// known. Without the length, only the single heads that rank songs well at a fixed scale run;
/// the moodtheme tags and engagement are left missing.
pub struct MoodHeads {
    // The sessions borrow the environment's library, so keep it alive alongside them.
    #[allow(dead_code)]
    environment: Environment,
    sessions: Vec<(Head, Session)>,
}

impl MoodHeads {
    /// `read` receives paths relative to the assets folder, such as `moods/mood_happy-…onnx`.
    pub fn new(read: impl Fn(&str) -> std::io::Result<Vec<u8>>) -> Result<Self, MoodError> {
        let environment = ort::init()
            .with_name("attic-moods")
            .with_telemetry(false)
            .build()?;
        let mut sessions = Vec::with_capacity(HEADS.len());
        for head in HEADS {
            let session = Session::builder(&environment)?
                .with_intra_threads(1)
                .map_err(|error| MoodError::Ort(error.into()))?
                .commit_from_memory(&read(&format!("{DIR}/{}", head.file))?)?;
            sessions.push((*head, session));
        }
        Ok(Self {
            environment,
            sessions,
        })
    }

    /// Loads the nine bundled heads from [`assets_dir`].
    pub fn from_assets() -> Result<Self, MoodError> {
        let dir = assets_dir()?;
        Self::new(|path| std::fs::read(dir.join(Path::new(path))))
    }

    /// Scores each unit-length embedding, with its length or `None` when unknown. Returns
    /// [`MoodSignals::SIZE`] values per song, NaN where missing.
    pub fn score(
        &mut self,
        embeddings: &[Vec<f32>],
        norms: &[Option<f32>],
    ) -> Result<Vec<Vec<f32>>, MoodError> {
        if embeddings.len() != norms.len() {
            return Err(MoodError::MismatchedInputs);
        }
        let mut out = vec![vec![f32::NAN; MoodSignals::SIZE]; embeddings.len()];
        if embeddings.is_empty() {
            return Ok(out);
        }
        let exact: Vec<bool> = norms
            .iter()
            .map(|norm| norm.is_some_and(|norm| norm > 0.0))
            .collect();
        for embedding in embeddings {
            if embedding.len() != EMBEDDING_SIZE {
                return Err(MoodError::WrongEmbeddingSize {
                    expected: EMBEDDING_SIZE,
                    got: embedding.len(),
                });
            }
        }
        let scaled: Vec<Vec<f32>> = embeddings
            .iter()
            .zip(norms)
            .map(|(vector, norm)| {
                let scale = norm.filter(|norm| *norm > 0.0).unwrap_or(APPROXIMATE_SCALE);
                vector.iter().map(|value| *value * scale).collect()
            })
            .collect();
        let known: Vec<usize> = exact
            .iter()
            .enumerate()
            .filter(|(_, exact)| **exact)
            .map(|(i, _)| i)
            .collect();
        for (head, session) in &mut self.sessions {
            let rows: Vec<usize> = if head.needs_length {
                known.clone()
            } else {
                (0..scaled.len()).collect()
            };
            if rows.is_empty() {
                continue;
            }
            let mut batch = Vec::with_capacity(rows.len() * EMBEDDING_SIZE);
            for &row in &rows {
                batch.extend_from_slice(&scaled[row]);
            }
            let tensor = ort::value::Tensor::from_array((
                [rows.len(), EMBEDDING_SIZE],
                batch.into_boxed_slice(),
            ))?;
            let outputs = session.run(ort::inputs! { INPUT => &tensor })?;
            let (shape, result) = outputs[0].try_extract_tensor::<f32>()?;
            let columns = shape.num_elements() / rows.len();
            for (r, &song) in rows.iter().enumerate() {
                let row = &result[r * columns..(r + 1) * columns];
                for &(column, signal) in head.outputs {
                    out[song][signal] = row[column].clamp(0.0, 1.0);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{LazyLock, Mutex};

    static HEADS_FIXTURE: LazyLock<Mutex<MoodHeads>> =
        LazyLock::new(|| Mutex::new(MoodHeads::from_assets().unwrap()));

    fn vector() -> Vec<f32> {
        let values: Vec<f32> = (0..EMBEDDING_SIZE)
            .map(|i| (f64::sin(i as f64 * 0.37) + 0.3 * f64::cos(i as f64 * 0.011)) as f32)
            .collect();
        let norm: f32 = values.iter().map(|value| value * value).sum::<f32>().sqrt();
        values.into_iter().map(|value| value / norm).collect()
    }

    fn classes(head: &Head) -> Vec<String> {
        let dir = assets_dir().unwrap();
        let name = head.file.strip_suffix(".onnx").unwrap();
        let json = std::fs::read_to_string(dir.join(DIR).join(format!("{name}.json"))).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["classes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn with_the_length_every_head_matches_the_reference() {
        let out = HEADS_FIXTURE
            .lock()
            .unwrap()
            .score(&[vector()], &[Some(4.0)])
            .unwrap()
            .remove(0);
        let expected = [
            (MoodSignals::HAPPY, 0.54449),
            (MoodSignals::SAD, 0.51050),
            (MoodSignals::RELAXED, 0.70224),
            (MoodSignals::AGGRESSIVE, 0.45612),
            (MoodSignals::PARTY, 0.59448),
            (MoodSignals::DANCEABLE, 0.47532),
            (MoodSignals::INSTRUMENTAL, 0.89908),
            (MoodSignals::ENGAGEMENT, 0.29397),
            (MoodSignals::tag("romantic").unwrap(), 0.41280),
        ];
        for (signal, value) in expected {
            assert!(
                (value as f32 - out[signal]).abs() <= 1e-4,
                "signal {signal}"
            );
        }
        assert!(out.iter().all(|value| !value.is_nan()));
        assert!(out.iter().all(|value| (0.0..=1.0).contains(value)));
    }

    #[test]
    fn without_the_length_only_the_single_heads_run_at_the_fixed_scale() {
        let mut heads = HEADS_FIXTURE.lock().unwrap();
        for unknown in [None, Some(0.0)] {
            let out = heads.score(&[vector()], &[unknown]).unwrap().remove(0);
            assert!((0.53222 - out[MoodSignals::HAPPY]).abs() <= 1e-4);
            assert!((0.84190 - out[MoodSignals::INSTRUMENTAL]).abs() <= 1e-4);
            assert!(out[MoodSignals::ENGAGEMENT].is_nan());
            for value in &out[MoodSignals::THEME_START..] {
                assert!(value.is_nan());
            }
        }
    }

    #[test]
    fn a_batch_gives_what_single_runs_give() {
        let original = vector();
        let other: Vec<f32> = (0..original.len())
            .map(|i| original[(i * 7) % original.len()])
            .collect();
        let mut heads = HEADS_FIXTURE.lock().unwrap();
        let batch = heads
            .score(
                &[original.clone(), other.clone(), original.clone()],
                &[Some(4.0), None, Some(2.5)],
            )
            .unwrap();
        let singles = [
            heads
                .score(std::slice::from_ref(&original), &[Some(4.0)])
                .unwrap()
                .remove(0),
            heads.score(&[other], &[None]).unwrap().remove(0),
            heads.score(&[original], &[Some(2.5)]).unwrap().remove(0),
        ];
        for (single, batched) in singles.iter().zip(&batch) {
            for (a, b) in single.iter().zip(batched) {
                assert!((a - b).abs() <= 1e-5 || (a.is_nan() && b.is_nan()));
            }
        }
        assert!(heads.score(&[], &[]).unwrap().is_empty());
    }

    #[test]
    fn the_kept_columns_are_the_classes_the_metadata_names() {
        for head in HEADS {
            let name = head.file.split("-discogs").next().unwrap();
            let classes = classes(head);
            if name == "mtg_jamendo_moodtheme" {
                assert_eq!(
                    MoodSignals::THEME_TAGS,
                    classes.iter().map(String::as_str).collect::<Vec<_>>()
                );
            } else {
                let kept = KEPT_CLASSES.iter().find(|(key, _)| *key == name).unwrap().1;
                assert_eq!(kept, classes[head.outputs[0].0]);
            }
        }
    }

    #[test]
    fn signals_round_trip_with_missing_values() {
        let signals: Vec<f32> = (0..MoodSignals::SIZE)
            .map(|i| {
                if i % 5 == 0 {
                    f32::NAN
                } else {
                    i as f32 / MoodSignals::SIZE as f32
                }
            })
            .collect();
        let bytes = MoodSignals::encode(&signals).unwrap();
        assert_eq!(MoodSignals::SIZE * 2, bytes.len());
        let back = MoodSignals::decode(&bytes);
        for (original, decoded) in signals.iter().zip(&back) {
            if original.is_nan() {
                assert!(decoded.is_nan());
            } else {
                assert!((original - decoded).abs() <= 1.0 / 65_534.0);
            }
        }
        let short = MoodSignals::decode(&bytes[..4]);
        assert!((signals[1] - short[1]).abs() <= 1.0 / 65_534.0);
        assert!(short[2].is_nan());
        assert_eq!(MoodSignals::SIZE, short.len());
    }
}
