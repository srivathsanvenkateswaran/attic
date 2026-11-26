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
}
