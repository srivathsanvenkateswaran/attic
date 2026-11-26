//! Port of data/backup/Backup.kt, BackupCodec.kt and RestorePlanner.kt.
//!
//! The file format has its own types so a database change cannot change the file. [`codec`] reads
//! and writes UTF-8 JSON, plain or gzipped; [`restore`] merges what it finds into what is here
//! without deleting anything.

mod codec;
mod model;
mod restore;

pub use codec::{
    BackupReadError, BackupReadReason, FORMAT, MAX_BYTES, SCHEMA_VERSION, decode_bytes,
    decode_text, encode, gzip,
};
pub use model::{
    Backup, BackupEqualiser, BackupEqualiserPreset, BackupInterests, BackupLanguage, BackupLike,
    BackupListen, BackupLyrics, BackupPlay, BackupPlaylist, BackupQueue, BackupSettings, Interests,
};
pub use restore::interests;
pub use restore::{
    ExistingData, ExistingPlaylist, NewPlaylist, RestorePlan, RestoreReport, SOURCE_MANUAL,
    listen_id, match_songs, plan, reordered,
};
