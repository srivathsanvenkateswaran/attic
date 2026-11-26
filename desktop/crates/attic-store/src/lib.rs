//! Attic's saved data in one SQLite file: likes, playlists, history, the listening log, the saved
//! queue, lyrics, analysis results, languages, equaliser settings and the app settings.
//!
//! The tables and columns are Android's Room schema 8 (`app/schemas/app.attic.player.data.AtticDatabase/8.json`),
//! created from its `createSql` statements, so data and backups mean the same on both platforms.
//! [`Store`] has one method per `MusicDao` method in `data/Database.kt`, named in snake_case, taking
//! and returning `attic_core::records` types. Room's `Flow` queries become plain queries: a caller
//! re-reads after a [`Change`] arrives on [`Store::subscribe`].

pub mod dao;
pub mod schema;
pub mod settings;

use std::path::Path;

pub use dao::Store;

/// Which table a write touched, sent to every subscriber after the write commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Change {
    Liked,
    Playlists,
    History,
    SavedQueue,
    Lyrics,
    ListeningEvents,
    Analysis,
    Languages,
    Equaliser,
    Settings,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Opens (creating if needed) the database at `path`. `:memory:` gives an in-memory store for tests.
pub fn open(path: &Path) -> Result<Store> {
    Store::open(path)
}
