//! The one ONNX Runtime environment for the process. ONNX Runtime allows only one, and both the
//! EffNet and mood-head sessions need one. Keeping the handle in a static also keeps the runtime
//! alive for the whole process, so later calls to [`ensure`] can build more sessions.

use std::sync::OnceLock;

use ort::{environment::Environment, error::Error as OrtError};

/// A failed first initialisation, kept so every later caller sees the same error.
#[derive(Debug, Clone, thiserror::Error)]
#[error("ONNX Runtime environment: {0}")]
pub struct RuntimeError(String);

impl From<OrtError> for RuntimeError {
    fn from(error: OrtError) -> Self {
        Self(error.to_string())
    }
}

static ENVIRONMENT: OnceLock<Result<Environment, RuntimeError>> = OnceLock::new();

/// Returns the process's environment, creating it on the first call.
///
/// Telemetry stays off before the runtime loads, so nothing leaves the computer. The name is the
/// one EffNet used before the two models shared an environment.
pub fn ensure() -> Result<&'static Environment, RuntimeError> {
    ENVIRONMENT
        .get_or_init(|| {
            ort::init()
                .with_name("attic-analysis")
                .with_telemetry(false)
                .build()
                .map_err(RuntimeError::from)
        })
        .as_ref()
        .map_err(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dsp::MelSpectrogram,
        effnet::{ASSET, EMBEDDING_SIZE, EffnetModel, assets_dir},
        mood_heads::{MoodHeads, MoodSignals},
    };
    use std::sync::Mutex;

    // The two order tests share this so each one loads its models in the order it names.
    static ORDER: Mutex<()> = Mutex::new(());

    fn patch() -> Vec<f32> {
        let mut patch = vec![0.0f32; MelSpectrogram::PATCH_FRAMES * MelSpectrogram::BANDS];
        for (i, value) in patch.iter_mut().enumerate() {
            *value = (i as f32 * 0.01).sin() * 0.1;
        }
        patch
    }

    fn run_both(effnet_first: bool) {
        let _order = ORDER.lock().unwrap();
        let bytes = std::fs::read(assets_dir().unwrap().join(ASSET)).unwrap();
        let (mut effnet, mut heads) = if effnet_first {
            let effnet = EffnetModel::new(&bytes).unwrap();
            let heads = MoodHeads::from_assets().unwrap();
            (effnet, heads)
        } else {
            let heads = MoodHeads::from_assets().unwrap();
            let effnet = EffnetModel::new(&bytes).unwrap();
            (effnet, heads)
        };
        let out = effnet.run(&[patch()], false).unwrap();
        assert_eq!(EMBEDDING_SIZE, out.embedding.len());
        let scores = heads
            .score(&[out.embedding], &[Some(out.norm)])
            .unwrap()
            .remove(0);
        assert_eq!(MoodSignals::SIZE, scores.len());
        assert!((0.0..=1.0).contains(&scores[MoodSignals::HAPPY]));
    }

    #[test]
    fn effnet_then_mood_heads_run_in_one_process() {
        run_both(true);
    }

    #[test]
    fn mood_heads_then_effnet_run_in_one_process() {
        run_both(false);
    }

    #[test]
    fn ensure_from_many_threads_gives_the_same_environment() {
        let expected = (ensure().unwrap() as *const Environment) as usize;
        let threads: Vec<_> = (0..16)
            .map(|_| std::thread::spawn(|| (ensure().unwrap() as *const Environment) as usize))
            .collect();
        for thread in threads {
            assert_eq!(expected, thread.join().unwrap());
        }
    }
}
