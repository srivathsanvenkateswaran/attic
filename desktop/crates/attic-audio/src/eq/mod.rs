//! Port of `playback/eq/` (Biquad, EqBands, EqDesign, EqPresets, EqResponse), the state that
//! resolves a song's curve, and the per-sample processing of `EqualiserAudioProcessor.kt`.
//!
//! The Android processor is a Media3 `AudioProcessor`; its plumbing (buffers, encodings, flushes,
//! debug logging) belongs to the host. What lives here is the DSP and the curve representation,
//! shared by [`EqualiserEffect`] and by the UI and storage layers through [`EqCurve`].

mod bands;
mod biquad;
mod design;
mod presets;
mod processor;
mod response;
mod state;

#[cfg(test)]
mod bench;
#[cfg(test)]
mod test_audio;

pub use bands::{BAND_COUNT, EqBands, EqCurve};
pub use biquad::Biquad;
pub use design::EqDesign;
pub use presets::{EqPreset, MATCH_TOLERANCE_DB, match_curve, name_of, preset_by_id, presets};
pub use processor::{
    CEILING, CEILING_DB, EqualiserEffect, GLIDE_BLOCK_FRAMES, GLIDE_SECONDS, RELEASE_SECONDS,
};
pub use response::EqResponse;
pub use state::{EqScope, EqSettingRow, EqTarget, EqualiserState, ResolvedEq};
