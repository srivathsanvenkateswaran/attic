//! One model per screen, ported from the Android app's `ui/model/`. A model is plain data built
//! from the services' snapshots by a pure `build` function; a screen reads its model and draws it
//! with `attic-kit` only, and pushes the app's actions (desktop/DESIGN.md, Rules).
//!
//! A few builders and helpers are kept for screens that other workstreams still wire.
#![allow(dead_code)]

pub mod collections;
pub mod home;
pub mod library;
pub mod lyrics;
pub mod moods;
pub mod now_playing;
pub mod queue;
pub mod recap;
pub mod search;
pub mod settings;
pub mod sheets;
pub mod shell;
