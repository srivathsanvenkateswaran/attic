//! Port of playback/PlaybackService.kt, PlayerClient.kt, SleepTimerSession.kt,
//! SmartShuffleSession.kt, TransitionSession.kt, CrossfadeController.kt and OpenWith.kt.
//!
//! The player owns the queue on its own thread, drives an [`attic_audio::Engine`] and publishes a
//! snapshot the UI reads without waiting. Slow work (radio picks, the store) stays off the UI thread.
//! The app supplies the equaliser curve, levelling gain, equaliser scope and cover path through
//! [`PlayerSources`], and a [`RadioFeed`] for radio and smart shuffle.

mod queue;
mod service;
#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use attic_core::sleep_timer::{SleepChoice, SleepTimerStatus};

pub use queue::{Queue, RepeatMode};

// The app will use these once its screens are ported; keep one public entry point.
#[allow(unused_imports)]
pub use service::{
    CoverPath, CurveSource, EqPill, EqScopeSource, GainSource, Player, PlayerCommand, PlayerEvent,
    PlayerSources, PlayerState, RADIO_UP_NEXT, RadioFeed, RadioSeed, RadioStart, TransitionInfo,
};
