//! Reading the music folders the user added: finding audio files, reading their tags, covers and
//! lyrics, and noticing when the folders change. Produces `attic_core::RawTrack`s; turning them
//! into a `Library` is `attic_core::library_builder`'s job, as on Android.

pub mod artwork;
pub mod lyrics_files;
pub mod roots;
pub mod scan;
pub mod tags;
pub mod watch;

/// The extensions Attic plays, lower case: the Android app's formats (MP3, M4A, FLAC, Ogg, Opus, WAV) plus AAC and AIFF.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "aif", "aiff",
];
