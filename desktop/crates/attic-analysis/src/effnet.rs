//! Port of analysis/EffnetModel.kt and the embedding byte codec in SongAnalyzer.kt: Discogs-EffNet on
//! a song's mel patches, run through ONNX Runtime with telemetry off, once per patch as on Android.

use std::path::{Path, PathBuf};

use ort::{
    error::Error as OrtError,
    session::{OutputSelector, RunOptions, Session},
    value::Tensor,
};

use crate::dsp::MelSpectrogram;
use crate::runtime::RuntimeError;
use crate::styles::{StyleAverager, StyleError, StyleScore};

pub const ASSET: &str = "discogs-effnet-bsdynamic-1.onnx";
pub const EMBEDDING_SIZE: usize = 1280;
pub const STYLE_COUNT: usize = 400;
const INPUT: &str = "melspectrogram";
const EMBEDDINGS: &str = "embeddings";
const ACTIVATIONS: &str = "activations";
/// Android uses two threads for the model through XNNPACK. On Windows,
/// THREAD_MODE_BACKGROUND_BEGIN only lowers the calling thread; keeping one intra-op thread stops
/// the others spinning at normal priority. Kept as a function so the choice can be tested on any
/// host.
const fn intra_op_threads(windows: bool) -> usize {
    if windows { 1 } else { 2 }
}

#[derive(Debug, thiserror::Error)]
pub enum EffnetError {
    #[error("assets folder not found; set ATTIC_ASSETS to the folder with the model files")]
    NoAssets,
    #[error("cannot read model asset: {0}")]
    AssetIo(#[from] std::io::Error),
    #[error("ONNX Runtime: {0}")]
    Ort(#[from] OrtError),
    #[error("ONNX Runtime environment: {0}")]
    Runtime(#[from] RuntimeError),
    #[error("style scores: {0}")]
    Style(#[from] StyleError),
    #[error("model output {0} is missing")]
    MissingOutput(&'static str),
}

/// Resolves the assets folder in this order:
///
/// - `ATTIC_ASSETS`, when set;
/// - `<exe dir>/../Resources/assets`, the macOS app bundle's `Contents/Resources/assets`;
/// - `<exe dir>/assets`, where the Windows zip and installer put the models beside `attic.exe`;
/// - `<exe dir>/../share/attic/assets`, the Linux AppDir and `.deb` layout;
/// - the repository's Android assets in development.
pub fn assets_dir() -> Result<PathBuf, EffnetError> {
    if let Some(dir) = std::env::var_os("ATTIC_ASSETS") {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        for dir in candidates(parent) {
            if dir.is_dir() {
                return Ok(dir);
            }
        }
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../app/src/main/assets");
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(EffnetError::NoAssets)
    }
}

/// Package layouts, relative to the directory holding the executable, in search order. The
/// repository fallback is checked by [`assets_dir`] after these.
fn candidates(exe_dir: &Path) -> Vec<PathBuf> {
    vec![
        exe_dir.join("../Resources/assets"),
        exe_dir.join("assets"),
        exe_dir.join("../share/attic/assets"),
    ]
}

/// Discogs-EffNet on a song's mel patches. One run gives both outputs: `embeddings` (1,280 numbers per
/// patch, the sound radio compares) and `activations` (a 0-to-1 score per Discogs style, per patch).
/// In the graph the scores are one dense layer and a sigmoid on the embedding, so asking for them as
/// well adds almost nothing to the run.
pub struct EffnetModel {
    session: Session,
}

/// `embedding` is unit length; `norm` is the length the mean of the patches' embeddings had before
/// that, which the mood heads need. `styles` is empty when the run didn't ask for them.
#[derive(Debug, Clone)]
pub struct Output {
    pub embedding: Vec<f32>,
    pub norm: f32,
    pub styles: Vec<StyleScore>,
}

impl EffnetModel {
    pub fn new(model_bytes: &[u8]) -> Result<Self, EffnetError> {
        let environment = crate::runtime::ensure()?;
        // Spinning before a blocking wait keeps a core busy. Turn it off on every host: it costs
        // nothing measurable on macOS and avoids normal-priority intra-op threads spinning on
        // Windows, where only this calling thread gets background priority.
        let session = Session::builder(environment)?
            .with_intra_threads(intra_op_threads(cfg!(target_os = "windows")))
            .map_err(|error| EffnetError::Ort(error.into()))?
            .with_intra_op_spinning(false)
            .map_err(|error| EffnetError::Ort(error.into()))?
            .commit_from_memory(model_bytes)?;
        Ok(Self { session })
    }

    /// Loads the bundled model from [`assets_dir`].
    pub fn from_assets() -> Result<Self, EffnetError> {
        let bytes = std::fs::read(assets_dir()?.join(ASSET))?;
        Self::new(&bytes)
    }

    pub fn run(&mut self, patches: &[Vec<f32>], with_styles: bool) -> Result<Output, EffnetError> {
        let mut sum = vec![0.0f32; EMBEDDING_SIZE];
        let mut styles = StyleAverager::new(STYLE_COUNT);
        let mut selector = OutputSelector::no_default().with(EMBEDDINGS);
        if with_styles {
            selector = selector.with(ACTIVATIONS);
        }
        let options = RunOptions::new()?.with_outputs(selector);
        // One patch per run: batching gave no speed-up on the phone and holds more memory.
        for patch in patches {
            let shape = [1usize, MelSpectrogram::PATCH_FRAMES, MelSpectrogram::BANDS];
            let tensor = Tensor::from_array((shape, patch.clone().into_boxed_slice()))?;
            let outputs = self
                .session
                .run_with_options(ort::inputs! { INPUT => &tensor }, &options)?;
            let embeddings = outputs
                .get(EMBEDDINGS)
                .ok_or(EffnetError::MissingOutput(EMBEDDINGS))?
                .try_extract_tensor::<f32>()?
                .1;
            for row in embeddings.chunks_exact(EMBEDDING_SIZE) {
                for (sum, value) in sum.iter_mut().zip(row) {
                    *sum += *value;
                }
            }
            if with_styles {
                let activations = outputs
                    .get(ACTIVATIONS)
                    .ok_or(EffnetError::MissingOutput(ACTIVATIONS))?
                    .try_extract_tensor::<f32>()?
                    .1;
                for row in activations.chunks_exact(STYLE_COUNT) {
                    styles.add(row)?;
                }
            }
        }
        // The sum over patches, divided by their count, is the mean whose length the mood heads need.
        let count = patches.len().max(1) as f32;
        let mut norm = 0.0f32;
        for value in &sum {
            norm += *value * *value;
        }
        norm = norm.sqrt();
        if norm > 0.0 {
            for value in &mut sum {
                *value /= norm;
            }
        }
        Ok(Output {
            embedding: sum,
            norm: norm / count,
            styles: if with_styles {
                styles.top(crate::styles::StyleCodec::TOP)
            } else {
                Vec::new()
            },
        })
    }
}

/// Little-endian f32 bytes, exactly as SongAnalyzer.toBytes writes the `embedding` blob.
pub fn to_bytes(vector: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

/// The inverse of [`to_bytes`], exactly as SongAnalyzer.toFloats reads it.
pub fn to_floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{LazyLock, Mutex};
    use std::time::Instant;

    struct Fixture {
        model: Mutex<EffnetModel>,
        patches: Vec<Vec<f32>>,
        mel_ms: f64,
    }

    // The bundled model, run on the JVM over the tones AudioDspTest checks against Essentia, made a
    // minute long. Checks what the style output adds, in results and in time.
    static FIXTURE: LazyLock<Fixture> = LazyLock::new(|| {
        let model = EffnetModel::from_assets().unwrap();
        // The tones from AudioDspTest, with a slow swell so the patches differ.
        let signal: Vec<f32> = (0..16_000 * 60)
            .map(|i| {
                let t = i as f64 / 16_000.0;
                let swell = 0.6 + 0.4 * (2.0 * std::f64::consts::PI * 0.05 * t).sin();
                (swell
                    * (0.3 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
                        + 0.2 * (2.0 * std::f64::consts::PI * 1234.5 * t).sin()
                        + 0.1 * (2.0 * std::f64::consts::PI * 90.0 * t).sin()))
                    as f32
            })
            .collect();
        let started = Instant::now();
        let patches = MelSpectrogram::new().patches(&signal);
        let fixture = Fixture {
            model: Mutex::new(model),
            patches,
            mel_ms: started.elapsed().as_secs_f64() * 1000.0,
        };
        fixture
            .model
            .lock()
            .unwrap()
            .run(&fixture.patches, true)
            .unwrap(); // Warm up.
        fixture
    });

    fn time_ms(block: impl FnOnce()) -> f64 {
        let start = Instant::now();
        block();
        start.elapsed().as_secs_f64() * 1000.0
    }

    #[test]
    fn styles_are_five_scores_highest_first() {
        let fixture = &*FIXTURE;
        let styles = fixture
            .model
            .lock()
            .unwrap()
            .run(&fixture.patches, true)
            .unwrap()
            .styles;
        assert_eq!(crate::styles::StyleCodec::TOP, styles.len());
        assert!(styles.windows(2).all(|pair| pair[0].score >= pair[1].score));
        for style in &styles {
            assert!((0.0..=1.0).contains(&style.score));
        }
        let labels: std::collections::HashSet<usize> =
            styles.iter().map(|style| style.label).collect();
        assert_eq!(styles.len(), labels.len());
    }

    #[test]
    fn asking_for_styles_leaves_the_embedding_alone() {
        let fixture = &*FIXTURE;
        let mut model = fixture.model.lock().unwrap();
        let with = model.run(&fixture.patches, true).unwrap();
        let without = model.run(&fixture.patches, false).unwrap();
        assert_eq!(without.embedding, with.embedding);
        assert!(without.styles.is_empty());
        let length: f32 = with
            .embedding
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        assert!((length - 1.0).abs() <= 1e-4);
    }

    /// Times each way on the same patches, alternating so drift in the machine hits both alike. The
    /// style head is one 1,280 by 400 layer behind a network of millions of operations, so the bound
    /// is loose: anything near it would mean the run is doing something it shouldn't.
    #[test]
    fn styles_add_little_time() {
        const ROUNDS: usize = 7;
        let fixture = &*FIXTURE;
        let mut with_ms = Vec::new();
        let mut without_ms = Vec::new();
        let mut model = fixture.model.lock().unwrap();
        for _ in 0..ROUNDS {
            without_ms.push(time_ms(|| {
                model.run(&fixture.patches, false).unwrap();
            }));
            with_ms.push(time_ms(|| {
                model.run(&fixture.patches, true).unwrap();
            }));
        }
        with_ms.sort_by(f64::total_cmp);
        without_ms.sort_by(f64::total_cmp);
        let with = with_ms[ROUNDS / 2];
        let without = without_ms[ROUNDS / 2];
        println!(
            "EffnetModel on {} patches (a minute of audio, mel {:.1} ms), median of {ROUNDS}: embeddings {:.1} ms, embeddings and styles {:.1} ms ({:+.1}%)",
            fixture.patches.len(),
            fixture.mel_ms,
            without,
            with,
            100.0 * (with - without) / without,
        );
        assert!(
            with <= without * 1.15 + 20.0,
            "Styles took {with:.1} ms against {without:.1} ms"
        );
    }

    #[test]
    fn intra_op_threads_follow_the_host() {
        // XNNPACK uses two threads on Android. On Windows the background mode only lowers the
        // calling thread, so the model keeps one intra-op thread to stop the others spinning at
        // normal priority.
        assert_eq!(intra_op_threads(false), 2);
        assert_eq!(intra_op_threads(true), 1);
    }

    #[test]
    fn asset_candidates_cover_each_package_layout() {
        let exe_dir = Path::new("/opt/attic/bin");
        assert_eq!(
            candidates(exe_dir),
            vec![
                PathBuf::from("/opt/attic/bin/../Resources/assets"),
                PathBuf::from("/opt/attic/bin/assets"),
                PathBuf::from("/opt/attic/bin/../share/attic/assets"),
            ]
        );
    }

    #[test]
    fn embedding_bytes_match_the_android_layout() {
        let vector = vec![1.0f32, -0.5, 0.25];
        assert_eq!(
            to_bytes(&vector),
            vec![0, 0, 128, 63, 0, 0, 0, 191, 0, 0, 128, 62]
        );
        assert_eq!(to_floats(&to_bytes(&vector)), vector);
    }
}
