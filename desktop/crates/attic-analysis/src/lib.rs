//! On-device song analysis, ported from the Android app's `analysis/` package: decoding to the
//! model's input, the Discogs-EffNet embedding (ONNX Runtime, the same model file as Android),
//! the five top styles, the nine mood heads, loudness, the transition readings (start, end,
//! outro, tempo and beats near both ends, key, energy) and the melody fingerprint.
//!
//! The model files are read from Android's `app/src/main/assets/` (the app bundle copies them);
//! [`analyzer`] ties the steps together into one result per song for `attic-store` to save.

pub mod analyzer;
pub mod dsp;
pub mod effnet;
pub mod loudness;
pub mod melody;
pub mod mood_heads;
pub mod pcm;
pub mod runtime;
pub mod styles;
pub mod transition_meter;
