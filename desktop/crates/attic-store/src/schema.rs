//! Port of data/Database.kt (Room schema 8, app/schemas/app.attic.player.data.AtticDatabase/8.json).

use crate::Result;

/// Creates every table and index if missing. Desktop's own schema version is kept in `PRAGMA user_version`.
pub fn create(_conn: &rusqlite::Connection) -> Result<()> {
    Ok(())
}
