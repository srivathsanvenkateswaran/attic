//! Port of data/Database.kt (Room schema 8, app/schemas/app.attic.player.data.AtticDatabase/8.json).
//!
//! The create and index statements are Room's, copied word for word with `${TABLE_NAME}` left in
//! place and substituted with each table name at run time. Desktop adds one table of its own,
//! `settings`, which holds the values Android keeps in SharedPreferences.

use rusqlite::{Connection, OptionalExtension};

use crate::{Result, StoreError};

/// The desktop schema version. Room's Android database is version 8; desktop counts its own
/// changes separately because the two schemas can differ.
pub const SCHEMA_VERSION: u32 = 1;

/// Numbered steps for later desktop versions: the entry labelled `N` upgrades `N - 1` to `N`.
/// Add a step here and raise [`SCHEMA_VERSION`] when the desktop tables change.
pub const MIGRATIONS: &[(u32, &str)] = &[];

/// Room's `createSql` for every entity in schema 8, in the order Room exports them.
const TABLES: &[(&str, &str)] = &[
    (
        "liked",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `likedAt` INTEGER NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "playlists",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `name` TEXT NOT NULL, `createdAt` INTEGER NOT NULL)",
    ),
    (
        "playlist_tracks",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`playlistId` INTEGER NOT NULL, `trackKey` TEXT NOT NULL, `position` INTEGER NOT NULL, PRIMARY KEY(`playlistId`, `trackKey`), FOREIGN KEY(`playlistId`) REFERENCES `playlists`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE )",
    ),
    (
        "history",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `lastPlayedAt` INTEGER NOT NULL, `playCount` INTEGER NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "saved_queue",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`id` INTEGER NOT NULL, `queueKeys` TEXT NOT NULL, `index` INTEGER NOT NULL, `positionMs` INTEGER NOT NULL, `repeatMode` INTEGER NOT NULL, `shuffle` INTEGER NOT NULL, `baseKeys` TEXT, `contextName` TEXT, `radioSeed` TEXT DEFAULT NULL, PRIMARY KEY(`id`))",
    ),
    (
        "lyrics",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `synced` TEXT, `plain` TEXT, `instrumental` INTEGER NOT NULL, `found` INTEGER NOT NULL, `fetchedAt` INTEGER NOT NULL, `source` TEXT NOT NULL DEFAULT 'lrclib', PRIMARY KEY(`trackKey`))",
    ),
    (
        "listening_events",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `trackKey` TEXT NOT NULL, `startedAt` INTEGER NOT NULL, `listenedMs` INTEGER NOT NULL, `durationMs` INTEGER NOT NULL, `outcome` TEXT NOT NULL, `contextName` TEXT, `radioCross` INTEGER NOT NULL)",
    ),
    (
        "song_analysis",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `modelVersion` INTEGER NOT NULL, `embedding` BLOB, `chroma` BLOB, `analyzedAt` INTEGER NOT NULL, `embeddingNorm` REAL DEFAULT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "song_language",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `language` TEXT NOT NULL, `source` TEXT NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "local_lyrics_checks",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `audioModifiedSec` INTEGER NOT NULL, `sidecarModifiedSec` INTEGER, PRIMARY KEY(`trackKey`))",
    ),
    (
        "song_styles",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `modelVersion` INTEGER NOT NULL, `top` BLOB NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "song_loudness",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `version` INTEGER NOT NULL, `integratedLufs` REAL, `samplePeak` REAL, `measuredAt` INTEGER NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "song_transitions",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `version` INTEGER NOT NULL, `decodedMs` INTEGER, `audioStartMs` INTEGER, `audioEndMs` INTEGER, `outroStartMs` INTEGER, `introBpm` REAL, `introBeatMs` INTEGER, `introBeatConfidence` REAL, `outroBpm` REAL, `outroBeatMs` INTEGER, `outroBeatConfidence` REAL, `energy` REAL, `key` INTEGER, `keyConfidence` REAL, `introEnergy` BLOB, `outroEnergy` BLOB, `measuredAt` INTEGER NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
    (
        "eq_settings",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`scope` TEXT NOT NULL, `key` TEXT NOT NULL, `gains` TEXT NOT NULL, `savedAt` INTEGER NOT NULL, PRIMARY KEY(`scope`, `key`))",
    ),
    (
        "eq_presets",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `name` TEXT NOT NULL, `gains` TEXT NOT NULL, `createdAt` INTEGER NOT NULL)",
    ),
    (
        "song_moods",
        "CREATE TABLE IF NOT EXISTS `${TABLE_NAME}` (`trackKey` TEXT NOT NULL, `version` INTEGER NOT NULL, `exact` INTEGER NOT NULL, `scores` BLOB NOT NULL, PRIMARY KEY(`trackKey`))",
    ),
];

/// Room's index statements, with the table each one belongs to.
const INDICES: &[(&str, &str)] = &[
    (
        "playlist_tracks",
        "CREATE INDEX IF NOT EXISTS `index_playlist_tracks_playlistId` ON `${TABLE_NAME}` (`playlistId`)",
    ),
    (
        "listening_events",
        "CREATE INDEX IF NOT EXISTS `index_listening_events_trackKey` ON `${TABLE_NAME}` (`trackKey`)",
    ),
    (
        "listening_events",
        "CREATE INDEX IF NOT EXISTS `index_listening_events_startedAt` ON `${TABLE_NAME}` (`startedAt`)",
    ),
];

/// Android's settings live in SharedPreferences; desktop keeps them beside the other data.
const SETTINGS_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT)";

fn user_version(conn: &Connection) -> Result<u32> {
    let stored: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    u32::try_from(stored).map_err(|_| StoreError::Other(format!("invalid schema version {stored}")))
}

/// Creates every Room table and index, plus desktop's settings table, in one transaction.
/// Existing tables and indexes are left alone; foreign keys and WAL are enabled for the connection.
pub fn create(conn: &Connection) -> Result<()> {
    // SQLite ignores both pragmas inside a transaction, so set them before opening one.
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;

    let tx = conn.unchecked_transaction()?;
    for (table, sql) in TABLES {
        tx.execute_batch(&sql.replace("${TABLE_NAME}", table))?;
    }
    tx.execute_batch(SETTINGS_TABLE)?;
    for (table, sql) in INDICES {
        tx.execute_batch(&sql.replace("${TABLE_NAME}", table))?;
    }
    let current = user_version(&tx)?;
    if current == 0 {
        tx.pragma_update(None, "user_version", i64::from(SCHEMA_VERSION))?;
    } else if current < SCHEMA_VERSION {
        apply_steps(&tx, current, SCHEMA_VERSION, MIGRATIONS)?;
    }
    tx.commit()?;
    Ok(())
}

/// Applies the numbered steps from `from` to `to` and records the new version. A missing step
/// fails the whole transaction, leaving the database at `from`.
pub fn apply_steps(conn: &Connection, from: u32, to: u32, steps: &[(u32, &str)]) -> Result<()> {
    if to < from {
        return Err(StoreError::Other(format!(
            "cannot migrate backwards from schema {from} to {to}"
        )));
    }
    let tx = conn.unchecked_transaction()?;
    for version in (from + 1)..=to {
        let sql = steps
            .iter()
            .find(|(step, _)| *step == version)
            .map(|(_, sql)| *sql)
            .ok_or_else(|| StoreError::Other(format!("no migration step for schema {version}")))?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i64::from(version))?;
    }
    tx.commit()?;
    Ok(())
}

/// Runs the pending migration steps up to `to`, if any.
pub fn migrate(conn: &Connection, to: u32) -> Result<()> {
    let from = user_version(conn)?;
    apply_steps(conn, from, to, MIGRATIONS)
}

/// Reads the desktop schema version recorded in the database.
pub fn version(conn: &Connection) -> Result<u32> {
    user_version(conn)
}

/// Returns the value of `PRAGMA foreign_keys`, for tests and callers importing an Android file.
pub fn foreign_keys_enabled(conn: &Connection) -> Result<bool> {
    conn.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, i64>(0))
        .optional()
        .map(|value| value == Some(1))
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_is_idempotent_and_records_the_version() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        create(&conn).unwrap();
        assert_eq!(SCHEMA_VERSION, version(&conn).unwrap());
        assert!(foreign_keys_enabled(&conn).unwrap());
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        // Room's 16 entities, minus room_master_table, plus desktop's settings table.
        assert_eq!(17, tables);
    }

    #[test]
    fn numbered_steps_run_in_order_and_stick() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        let steps: &[(u32, &str)] = &[
            (2, "CREATE TABLE step_two (id INTEGER PRIMARY KEY)"),
            (3, "CREATE TABLE step_three (id INTEGER PRIMARY KEY)"),
        ];
        apply_steps(&conn, 1, 3, steps).unwrap();
        assert_eq!(3, version(&conn).unwrap());
        for table in ["step_two", "step_three"] {
            assert!(
                conn.query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [table],
                    |row| row.get::<_, i64>(0),
                )
                .unwrap()
                    == 1
            );
        }
        apply_steps(&conn, 3, 3, steps).unwrap();
        assert_eq!(3, version(&conn).unwrap());
    }

    #[test]
    fn a_missing_step_rolls_back() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        let steps: &[(u32, &str)] = &[(3, "CREATE TABLE step_three (id INTEGER PRIMARY KEY)")];
        assert!(apply_steps(&conn, 1, 3, steps).is_err());
        assert_eq!(1, version(&conn).unwrap());
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'step_three'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(0, exists);
        assert!(apply_steps(&conn, 2, 1, steps).is_err());
    }

    #[test]
    fn migrate_uses_the_pending_steps() {
        let conn = Connection::open_in_memory().unwrap();
        create(&conn).unwrap();
        migrate(&conn, SCHEMA_VERSION).unwrap();
        assert_eq!(SCHEMA_VERSION, version(&conn).unwrap());
    }
}
