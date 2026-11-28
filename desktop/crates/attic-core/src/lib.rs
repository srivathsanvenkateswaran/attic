//! Attic's models and the pure logic ported from the Android app: the library rules, title
//! cleanup, queue order and shuffle, lyrics parsing, the sleep timer, the backup format and the
//! UI strings. No I/O beyond what a module's doc says, no SQL, no UI.

pub mod models;
pub mod records;
pub mod strings;

pub mod backup;
pub mod genres;
pub mod language_labels;
pub mod library_builder;
pub mod library_key;
pub mod library_scope;
pub mod library_search;
pub mod listen_tracker;
pub mod lrc;
pub mod onboarding;
pub mod open_with;
pub mod physical_shuffle;
pub mod queue_order;
pub mod sleep_timer;
pub mod smart_shuffle;
pub mod smoothed_position;
pub mod title_cleaner;

pub use models::*;
