//! Playback audio: decoding (symphonia), the effects Android ran as Media3 audio processors
//! (the ten-band equaliser, volume levelling), crossfades and smart transitions, and the output
//! stream (cpal). The queue, shuffle and repeat live above this crate, in the app's player; this
//! crate plays the song it is given and the one it is told comes next.

pub mod decode;
pub mod effect;
pub mod engine;
pub mod eq;
pub mod levelling;
pub mod output;
pub mod transitions;

pub use effect::{AudioEffect, EffectParam};
pub use engine::{
    Engine, EngineCommand, EngineEvent, EngineState, NextSong, SongSource, TransitionPlan,
};
