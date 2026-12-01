//! What to play next, offline: song, genre and mood radio, smart shuffle's picks, Home's
//! Instant mixes, Mixes and Mood mixes, the history shelves and the Recap. Ported from the
//! Android app's `radio/`, `home/` and `wrapped/` packages. Pure logic: inputs are the library,
//! records and decoded embeddings passed in by the caller, never the database.

pub mod home_shelves;
pub mod mood_mixes;
pub mod radio_engine;
pub mod recap;
pub mod speed_dial;
pub mod taste_mixes;
