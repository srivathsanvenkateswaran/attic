//! The seam between the engine and the effects. Each playing voice owns a chain of effects and
//! runs every block of decoded audio through them before mixing.

/// An effect on one voice's audio. `frames` is interleaved f32 at the output rate, `channels`
/// samples per frame. Called on the audio thread: no allocation, locking or I/O inside `process`.
pub trait AudioEffect: Send {
    /// Called before the first block and whenever the output format changes.
    fn configure(&mut self, sample_rate: u32, channels: usize);
    /// Processes one block in place.
    fn process(&mut self, frames: &mut [f32]);
    /// Clears filter state, for a seek or a new song.
    fn reset(&mut self);
    /// Takes a setting change sent to this voice. Effects ignore the ones that aren't theirs.
    /// Called on the audio thread between blocks; the new value applies from the next sample.
    fn set_param(&mut self, _param: &EffectParam) {}
}

/// A change to a running voice's effects, from [`crate::EngineCommand::SetEq`] and [`crate::EngineCommand::SetGain`].
#[derive(Debug, Clone, PartialEq)]
pub enum EffectParam {
    /// The equaliser curve, one gain in dB per band, or `None` for flat.
    EqGains(Option<Vec<f32>>),
    /// The volume levelling gain in dB.
    GainDb(f32),
}
