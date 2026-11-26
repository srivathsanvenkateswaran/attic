//! Port of data/Database.kt MusicDao, on rusqlite.

use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::{Change, Result};

/// Cheap to clone; every clone shares one connection.
#[allow(dead_code)] // Used once the dao methods are ported.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<rusqlite::Connection>>,
    subscribers: Arc<Mutex<Vec<crossbeam_channel::Sender<Change>>>>,
}

#[allow(dead_code)]
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = rusqlite::Connection::open(path)?;
        crate::schema::create(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            subscribers: Arc::new(Mutex::new(Vec::new())),
        })
    }

    /// A channel that receives every [`Change`] after it commits.
    pub fn subscribe(&self) -> crossbeam_channel::Receiver<Change> {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.subscribers.lock().push(tx);
        rx
    }

    fn notify(&self, change: Change) {
        self.subscribers.lock().retain(|tx| tx.send(change).is_ok());
    }

    /// Runs `f` with the connection, for the dao methods below.
    fn with<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> Result<T>) -> Result<T> {
        f(&self.conn.lock())
    }

    // One method per MusicDao method goes here (see the crate docs).
}
