//! Port of data/UserData.kt, with the song-language corrections and TSV import from
//! radio/RadioController.kt.
//!
//! Room's `Flow`s become plain getters plus a snapshot the service keeps up to date from
//! [`Store::subscribe`]. The snapshot is an `Arc` behind a short read lock, so a screen can copy it
//! in one frame without holding the lock while it draws. Writes go straight through to the store;
//! the worker re-reads the tables after a matching change.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use attic_core::{
    language_labels,
    open_with::ExternalTrack,
    records::{History, Liked, ListenRow, PlayCount, Playlist, PlaylistTrack, SongLanguage},
};
use attic_store::{Change, Result as StoreResult, Store, StoreError};
use crossbeam_channel::{Receiver, Sender, select};
use parking_lot::{Mutex, RwLock};

/// Source id Android writes for a language the owner corrected in the song menu.
pub const SOURCE_MANUAL: &str = "manual";

/// Alias for [`SOURCE_MANUAL`], the source of a correction made by the user.
pub const SOURCE_USER: &str = SOURCE_MANUAL;

/// Source id for a language read from the optional labels file.
pub const SOURCE_IMPORTED: &str = "imported";

/// The optional file's name in the app data folder, `path<TAB>language` per line.
pub const LANGUAGE_FILE: &str = "language-labels.tsv";

/// One of the owner's playlists, with its songs in saved order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPlaylist {
    pub id: i64,
    pub name: String,
    pub track_keys: Vec<String>,
}

impl UserPlaylist {
    /// How many songs the playlist holds, including ones whose file is no longer in the library.
    pub fn song_count(&self) -> usize {
        self.track_keys.len()
    }
}

/// What the UI reads about the owner's data. Likes are newest first; playlists are newest first and
/// keep their songs in saved order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UserDataSnapshot {
    /// Liked song keys, most recently liked first.
    pub liked_keys: Vec<String>,
    /// The same likes as a set, for constant-time checks while drawing a list.
    pub liked: HashSet<String>,
    pub playlists: Vec<UserPlaylist>,
    pub play_counts: HashMap<String, i32>,
    /// Stored language code per song, from a correction or an imported file.
    pub languages: HashMap<String, String>,
    /// Where each stored code came from, as the picker's source label needs the distinction.
    pub language_sources: HashMap<String, String>,
}

impl UserDataSnapshot {
    /// Whether a song is liked.
    pub fn is_liked(&self, key: &str) -> bool {
        self.liked.contains(key)
    }

    /// How many times a song was played, or zero when it has no history row.
    pub fn play_count(&self, key: &str) -> i32 {
        self.play_counts.get(key).copied().unwrap_or(0)
    }

    /// One playlist by id.
    pub fn playlist(&self, id: i64) -> Option<&UserPlaylist> {
        self.playlists.iter().find(|playlist| playlist.id == id)
    }

    /// The stored language code for a song, before any guess from the library.
    pub fn language(&self, key: &str) -> Option<&str> {
        self.languages.get(key).map(String::as_str)
    }

    /// The stored language's source id, or `None` when the song has no stored code.
    pub fn language_source(&self, key: &str) -> Option<&str> {
        self.language_sources.get(key).map(String::as_str)
    }
}

/// Work the service's thread does off the UI thread.
enum Job {
    /// Reads the labels file and saves its rows; the result goes back on `done`.
    ImportLanguages {
        dir: PathBuf,
        done: Sender<StoreResult<usize>>,
    },
}

/// Likes, playlists, play history and song languages. Clone to share one service between screens;
/// every method is safe to call from any thread.
#[derive(Clone)]
pub struct UserData {
    store: Store,
    snapshot: Arc<RwLock<Arc<UserDataSnapshot>>>,
    subscribers: Arc<Mutex<Vec<Sender<()>>>>,
    jobs: Sender<Job>,
    shutdown: Sender<()>,
}

impl UserData {
    /// Opens the snapshot from the store and starts the refresh thread.
    pub fn new(store: Store) -> Self {
        let snapshot = Arc::new(RwLock::new(Arc::new(
            read_snapshot(&store).unwrap_or_default(),
        )));
        let subscribers = Arc::new(Mutex::new(Vec::new()));
        let changes = store.subscribe();
        let (jobs, job_rx) = crossbeam_channel::unbounded();
        let (shutdown, shutdown_rx) = crossbeam_channel::bounded(0);
        if let Err(error) = spawn_worker(
            store.clone(),
            Arc::clone(&snapshot),
            Arc::clone(&subscribers),
            changes,
            job_rx,
            shutdown_rx,
        ) {
            log::warn!("cannot start user data worker: {error}");
        }
        Self {
            store,
            snapshot,
            subscribers,
            jobs,
            shutdown,
        }
    }

    /// A copy of the current snapshot. The read lock is held only long enough to clone the `Arc`.
    pub fn snapshot(&self) -> Arc<UserDataSnapshot> {
        Arc::clone(&self.snapshot.read())
    }

    /// A channel that receives a notice whenever the snapshot is replaced.
    pub fn subscribe_snapshots(&self) -> Receiver<()> {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.subscribers.lock().push(tx);
        rx
    }

    /// Re-reads every table into the snapshot. Call this directly on a worker thread when a fresh
    /// snapshot is needed before the refresh thread has run.
    pub fn refresh(&self) -> StoreResult<()> {
        refresh(&self.store, &self.snapshot, &self.subscribers)
    }

    // Likes.

    /// Liked song keys, most recently liked first.
    pub fn liked_keys(&self) -> StoreResult<Vec<String>> {
        self.store.liked_keys()
    }

    /// The liked keys as a set.
    pub fn liked_set(&self) -> StoreResult<HashSet<String>> {
        Ok(self.liked_keys()?.into_iter().collect())
    }

    /// Whether a song is liked right now. External songs are never liked.
    pub fn is_liked(&self, key: &str) -> StoreResult<bool> {
        if ExternalTrack::is_external(key) {
            return Ok(false);
        }
        Ok(self.store.liked_keys()?.iter().any(|saved| saved == key))
    }

    /// Likes a song. External songs opened from another app are ignored.
    pub fn like(&self, key: &str) -> StoreResult<()> {
        if ExternalTrack::is_external(key) {
            return Ok(());
        }
        self.store.like(&Liked {
            track_key: key.to_owned(),
            liked_at: now_ms(),
        })
    }

    /// Removes a like.
    pub fn unlike(&self, key: &str) -> StoreResult<()> {
        self.store.unlike(key)
    }

    /// Likes a song that isn't liked and removes a like that is. Android reads the cached flow for
    /// this; reading the store keeps two quick taps from liking the same song twice.
    pub fn toggle_like(&self, key: &str) -> StoreResult<()> {
        if ExternalTrack::is_external(key) {
            return Ok(());
        }
        if self.is_liked(key)? {
            self.unlike(key)
        } else {
            self.like(key)
        }
    }

    // Playlists.

    /// All playlists, newest first, each with its songs in saved order.
    pub fn playlists(&self) -> StoreResult<Vec<UserPlaylist>> {
        playlists_from_store(&self.store)
    }

    /// A playlist's song keys in saved order.
    pub fn playlist_keys(&self, id: i64) -> StoreResult<Vec<String>> {
        self.store.playlist_keys(id)
    }

    /// Creates a playlist with a trimmed name and returns its id.
    pub fn create_playlist(&self, name: &str) -> StoreResult<i64> {
        self.store.insert_playlist(&Playlist {
            id: 0,
            name: name.trim().to_owned(),
            created_at: now_ms(),
        })
    }

    /// Renames a playlist with a trimmed name.
    pub fn rename_playlist(&self, id: i64, name: &str) -> StoreResult<()> {
        self.store.rename_playlist(id, name.trim())
    }

    /// Deletes a playlist. The database removes its songs with it.
    pub fn delete_playlist(&self, id: i64) -> StoreResult<()> {
        self.store.delete_playlist(id)
    }

    /// Appends songs to a playlist, skipping external songs and ones already in it. Returns how
    /// many were new. Android only appends; playing a song next is a queue operation.
    pub fn add_to_playlist(&self, id: i64, keys: &[String]) -> StoreResult<usize> {
        let mut position = self.store.max_position(id)?;
        let mut added = 0;
        for key in keys.iter().filter(|key| !ExternalTrack::is_external(key)) {
            if self.store.insert_playlist_track(&PlaylistTrack {
                playlist_id: id,
                track_key: key.clone(),
                position: position + 1,
            })? != -1
            {
                position += 1;
                added += 1;
            }
        }
        Ok(added)
    }

    /// Removes one song from a playlist.
    pub fn remove_from_playlist(&self, id: i64, key: &str) -> StoreResult<()> {
        self.store.remove_playlist_track(id, key)
    }

    /// Saves the order shown on screen. Songs the screen didn't show keep their old order after
    /// the ones it did, as in `PlaylistOrder.reordered`.
    pub fn reorder_playlist(&self, id: i64, keys: &[String]) -> StoreResult<()> {
        self.store.reorder_playlist(id, keys)
    }

    // History.

    /// The 200 most recently played songs, most recent first.
    pub fn history(&self) -> StoreResult<Vec<History>> {
        self.store.history()
    }

    /// The keys of the 200 most recently played songs, most recent first.
    pub fn recent_keys(&self) -> StoreResult<Vec<String>> {
        Ok(self
            .history()?
            .into_iter()
            .map(|row| row.track_key)
            .collect())
    }

    /// At most `limit` recently played keys, most recent first.
    pub fn recent_keys_up_to(&self, limit: i32) -> StoreResult<Vec<String>> {
        self.store.recent_keys(limit)
    }

    /// Every listen with a positive duration, as `ListenRow`s for the Recap.
    pub fn listens(&self) -> StoreResult<Vec<ListenRow>> {
        self.store.listens()
    }

    /// Records a play at a given time, incrementing the count for a song already in history. The
    /// player decides when a song counts as a new play; external songs never do.
    pub fn record_play(&self, key: &str, at: i64) -> StoreResult<()> {
        if ExternalTrack::is_external(key) {
            return Ok(());
        }
        self.store.record_play(key, at)
    }

    /// Records a play at the current time.
    pub fn record_play_now(&self, key: &str) -> StoreResult<()> {
        self.record_play(key, now_ms())
    }

    /// Play counts for every song in history.
    pub fn play_counts(&self) -> StoreResult<Vec<PlayCount>> {
        self.store.play_counts()
    }

    // Languages.

    /// Every stored language, including its source.
    pub fn stored_languages(&self) -> StoreResult<Vec<SongLanguage>> {
        self.store.stored_languages()
    }

    /// Saves the owner's correction for a song. An empty choice clears nothing: Android writes
    /// nothing in that case.
    pub fn set_language(&self, key: &str, language: &str) -> StoreResult<()> {
        if language.is_empty() || ExternalTrack::is_external(key) {
            return Ok(());
        }
        self.store.save_language(&SongLanguage {
            track_key: key.to_owned(),
            language: language.to_owned(),
            source: SOURCE_MANUAL.to_owned(),
        })
    }

    /// The language a song resolves to, reading the store first. A stored label wins over the
    /// folder, album name and lyrics, as in `LanguageLabels.resolve`.
    pub fn language(
        &self,
        folder: Option<&str>,
        album: Option<&str>,
        key: &str,
        lyrics: Option<&str>,
        instrumental: bool,
    ) -> StoreResult<Option<String>> {
        let stored = self.store.stored_language(key)?;
        Ok(language_labels::resolve(
            folder,
            album,
            stored.as_deref(),
            lyrics,
            instrumental,
        ))
    }

    /// The same resolution from the snapshot, without a store read.
    pub fn resolved_language(
        &self,
        folder: Option<&str>,
        album: Option<&str>,
        key: &str,
        lyrics: Option<&str>,
        instrumental: bool,
    ) -> Option<String> {
        let snapshot = self.snapshot();
        let stored = snapshot.languages.get(key).map(String::as_str);
        language_labels::resolve(folder, album, stored, lyrics, instrumental)
    }

    /// Imports `language-labels.tsv` from an app data folder, returning the number of rows saved.
    /// A missing file is not an error. Corrections made by hand are left alone. Call this on a
    /// worker thread; [`UserData::import_languages_async`] does that and reports back on a channel.
    pub fn import_languages(&self, app_data_dir: &Path) -> StoreResult<usize> {
        import_languages(&self.store, app_data_dir)
    }

    /// Imports the labels file on the service's worker thread and reports the saved row count (or
    /// an error) on the returned channel.
    pub fn import_languages_async(
        &self,
        app_data_dir: impl Into<PathBuf>,
    ) -> Receiver<StoreResult<usize>> {
        let (done, rx) = crossbeam_channel::bounded(1);
        let job = Job::ImportLanguages {
            dir: app_data_dir.into(),
            done,
        };
        if let Err(error) = self.jobs.send(job) {
            let Job::ImportLanguages { done, .. } = error.0;
            let _ = done.send(Err(StoreError::Other(
                "user data worker stopped".to_owned(),
            )));
        }
        rx
    }
}

/// Milliseconds since the epoch, as Android's `System.currentTimeMillis()`.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Reads the four tables the snapshot holds.
fn read_snapshot(store: &Store) -> StoreResult<UserDataSnapshot> {
    let liked_keys = store.liked_keys()?;
    let liked = liked_keys.iter().cloned().collect();
    let mut playlist_rows = store.playlists()?;
    let mut keys: HashMap<i64, Vec<String>> = HashMap::new();
    for entry in store.playlist_tracks()? {
        keys.entry(entry.playlist_id)
            .or_default()
            .push(entry.track_key);
    }
    let playlists = playlist_rows
        .drain(..)
        .map(|row| UserPlaylist {
            id: row.id,
            name: row.name,
            track_keys: keys.remove(&row.id).unwrap_or_default(),
        })
        .collect();
    let play_counts = store
        .play_counts()?
        .into_iter()
        .map(|row| (row.track_key, row.play_count))
        .collect();
    let rows = store.stored_languages()?;
    let languages = rows
        .iter()
        .map(|row| (row.track_key.clone(), row.language.clone()))
        .collect();
    let language_sources = rows
        .into_iter()
        .map(|row| (row.track_key, row.source))
        .collect();
    Ok(UserDataSnapshot {
        liked_keys,
        liked,
        playlists,
        play_counts,
        languages,
        language_sources,
    })
}

/// Builds the playlist list directly from the store, without waiting for the snapshot.
fn playlists_from_store(store: &Store) -> StoreResult<Vec<UserPlaylist>> {
    let rows = store.playlists()?;
    let mut keys: HashMap<i64, Vec<String>> = HashMap::new();
    for entry in store.playlist_tracks()? {
        keys.entry(entry.playlist_id)
            .or_default()
            .push(entry.track_key);
    }
    Ok(rows
        .into_iter()
        .map(|row| UserPlaylist {
            id: row.id,
            name: row.name,
            track_keys: keys.remove(&row.id).unwrap_or_default(),
        })
        .collect())
}

/// Replaces the snapshot and tells every subscriber. A failed read leaves the old snapshot in place.
fn refresh(
    store: &Store,
    snapshot: &RwLock<Arc<UserDataSnapshot>>,
    subscribers: &Mutex<Vec<Sender<()>>>,
) -> StoreResult<()> {
    let fresh = read_snapshot(store)?;
    *snapshot.write() = Arc::new(fresh);
    subscribers.lock().retain(|tx| tx.send(()).is_ok());
    Ok(())
}

/// Reads and saves the optional labels file. Android reads it from its external files folder;
/// desktop takes that folder from the caller.
fn import_languages(store: &Store, app_data_dir: &Path) -> StoreResult<usize> {
    let path = app_data_dir.join(LANGUAGE_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => {
            return Err(StoreError::Other(format!(
                "cannot read {}: {error}",
                path.display()
            )));
        }
    };
    let manual: HashSet<String> = store
        .stored_languages()?
        .into_iter()
        .filter(|row| row.source == SOURCE_MANUAL)
        .map(|row| row.track_key)
        .collect();
    let rows: Vec<SongLanguage> = language_labels::parse_import(&text)
        .into_iter()
        .filter(|(key, _)| !manual.contains(key))
        .map(|(track_key, language)| SongLanguage {
            track_key,
            language,
            source: SOURCE_IMPORTED.to_owned(),
        })
        .collect();
    let count = rows.len();
    store.save_languages(&rows)?;
    Ok(count)
}

/// Watches the store for changes and runs label imports. Stops when the last clone of the service
/// is dropped and its channels disconnect.
fn spawn_worker(
    store: Store,
    snapshot: Arc<RwLock<Arc<UserDataSnapshot>>>,
    subscribers: Arc<Mutex<Vec<Sender<()>>>>,
    changes: Receiver<Change>,
    jobs: Receiver<Job>,
    shutdown: Receiver<()>,
) -> std::io::Result<()> {
    thread::Builder::new()
        .name("attic-user-data".to_owned())
        .spawn(move || loop {
            select! {
                recv(shutdown) -> _ => break,
                recv(changes) -> change => match change {
                    Ok(Change::Liked | Change::Playlists | Change::History | Change::Languages) => {
                        if let Err(error) = refresh(&store, &snapshot, &subscribers) {
                            log::warn!("cannot refresh user data snapshot: {error}");
                        }
                    }
                    Ok(_) => {}
                    // The store lives in the service. A disconnect means every clone was dropped.
                    Err(_) => break,
                },
                recv(jobs) -> job => match job {
                    Ok(Job::ImportLanguages { dir, done }) => {
                        let result = import_languages(&store, &dir);
                        let _ = done.send(result);
                    }
                    Err(_) => break,
                },
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use attic_core::{
        models::Track,
        records::{Liked, Playlist, PlaylistTrack},
    };
    use std::{path::PathBuf, time::Duration};

    fn store() -> Store {
        attic_store::open(Path::new(":memory:")).expect("in-memory store")
    }

    fn wait_for_snapshot(rx: &Receiver<()>) {
        rx.recv_timeout(Duration::from_secs(2))
            .expect("snapshot refresh");
    }

    #[test]
    fn likes_skip_external_songs_and_toggle() {
        let store = store();
        let data = UserData::new(store.clone());
        let external = ExternalTrack::key_for("file:///Users/me/Downloads/song.mp3");
        data.like(&external).expect("like");
        data.toggle_like(&external).expect("toggle");
        assert!(data.liked_keys().expect("keys").is_empty());

        let key = "Music/A/song.mp3";
        data.toggle_like(key).expect("like");
        assert_eq!(data.liked_keys().expect("keys"), vec![key]);
        data.toggle_like(key).expect("unlike");
        assert!(data.liked_keys().expect("keys").is_empty());

        store
            .like(&Liked {
                track_key: key.to_owned(),
                liked_at: 10,
            })
            .expect("saved like");
        assert!(data.is_liked(key).expect("is liked"));
        data.refresh().expect("refresh");
        assert!(data.snapshot().is_liked(key));
    }

    #[test]
    fn playlists_trim_create_rename_and_append_once() {
        let store = store();
        let data = UserData::new(store.clone());
        let id = data.create_playlist("  Road trip  ").expect("create");
        assert_eq!(data.playlists().expect("playlists")[0].name, "Road trip");

        let keys = vec![
            "Music/A/one.mp3".to_owned(),
            "Music/A/two.mp3".to_owned(),
            ExternalTrack::key_for("file:///one.mp3"),
            "Music/A/one.mp3".to_owned(),
        ];
        assert_eq!(data.add_to_playlist(id, &keys).expect("add"), 2);
        assert_eq!(
            data.playlist_keys(id).expect("keys"),
            vec!["Music/A/one.mp3", "Music/A/two.mp3"]
        );
        assert_eq!(data.add_to_playlist(id, &keys).expect("repeat add"), 0);

        data.rename_playlist(id, " Weekend ").expect("rename");
        assert_eq!(data.playlists().expect("playlists")[0].name, "Weekend");
        assert_eq!(data.playlists().expect("playlists")[0].song_count(), 2);
    }

    #[test]
    fn reorder_keeps_unshown_songs_after_the_shown_ones() {
        let store = store();
        let data = UserData::new(store.clone());
        let id = data.create_playlist("Trip").expect("create");
        let keys = vec![
            "Music/A/one.mp3".to_owned(),
            "Music/A/two.mp3".to_owned(),
            "Music/A/three.mp3".to_owned(),
        ];
        data.add_to_playlist(id, &keys).expect("add");
        data.reorder_playlist(
            id,
            &[
                "Music/A/three.mp3".to_owned(),
                "Music/A/three.mp3".to_owned(),
            ],
        )
        .expect("reorder");
        assert_eq!(
            store.playlist_keys(id).expect("keys"),
            vec!["Music/A/three.mp3", "Music/A/one.mp3", "Music/A/two.mp3"]
        );
        data.remove_from_playlist(id, "Music/A/one.mp3")
            .expect("remove");
        assert_eq!(store.playlist_keys(id).expect("keys").len(), 2);
    }

    #[test]
    fn deleting_a_playlist_removes_its_songs() {
        let store = store();
        let data = UserData::new(store.clone());
        let id = data.create_playlist("Gone").expect("create");
        data.add_to_playlist(id, &["Music/A/one.mp3".to_owned()])
            .expect("add");
        data.delete_playlist(id).expect("delete");
        assert!(data.playlists().expect("playlists").is_empty());
        assert!(store.playlist_tracks().expect("tracks").is_empty());
    }

    #[test]
    fn snapshot_refreshes_after_a_store_change() {
        let store = store();
        let data = UserData::new(store.clone());
        let notice = data.subscribe_snapshots();
        store
            .insert_playlist(&Playlist {
                id: 0,
                name: "New".to_owned(),
                created_at: 1,
            })
            .expect("playlist");
        wait_for_snapshot(&notice);
        assert_eq!(data.snapshot().playlists.len(), 1);

        let notice = data.subscribe_snapshots();
        store
            .insert_playlist_track(&PlaylistTrack {
                playlist_id: 1,
                track_key: "Music/A/one.mp3".to_owned(),
                position: 0,
            })
            .expect("track");
        wait_for_snapshot(&notice);
        assert_eq!(data.snapshot().playlists[0].song_count(), 1);

        let notice = data.subscribe_snapshots();
        store
            .save_language(&SongLanguage {
                track_key: "Music/A/one.mp3".to_owned(),
                language: "ta".to_owned(),
                source: SOURCE_MANUAL.to_owned(),
            })
            .expect("language");
        wait_for_snapshot(&notice);
        assert_eq!(data.snapshot().language("Music/A/one.mp3"), Some("ta"));

        let notice = data.subscribe_snapshots();
        store
            .record_play("Music/A/one.mp3", 5)
            .expect("record play");
        wait_for_snapshot(&notice);
        assert_eq!(data.snapshot().play_count("Music/A/one.mp3"), 1);
    }

    #[test]
    fn history_is_newest_first_and_external_songs_are_not_recorded() {
        let store = store();
        let data = UserData::new(store.clone());
        data.record_play("Music/A/one.mp3", 10).expect("first play");
        data.record_play("Music/A/one.mp3", 20)
            .expect("second play");
        data.record_play("Music/A/two.mp3", 30).expect("other play");
        data.record_play(&ExternalTrack::key_for("file:///one.mp3"), 40)
            .expect("external play");
        assert_eq!(
            data.recent_keys().expect("recent"),
            vec!["Music/A/two.mp3", "Music/A/one.mp3"]
        );
        assert_eq!(
            data.recent_keys_up_to(1).expect("one recent"),
            vec!["Music/A/two.mp3"]
        );
        let counts = data.play_counts().expect("counts");
        let one = counts
            .iter()
            .find(|row| row.track_key == "Music/A/one.mp3")
            .expect("count for one");
        assert_eq!(one.play_count, 2);
    }

    #[test]
    fn a_manual_language_wins_and_survives_an_import() {
        let store = store();
        let data = UserData::new(store.clone());
        let track = Track {
            key: "Music/Tamil/song.mp3".to_owned(),
            media_id: 1,
            title: "song".to_owned(),
            artist: "A".to_owned(),
            artist_keys: vec!["a".to_owned()],
            album: None,
            album_key: None,
            folder: Some("Tamil".to_owned()),
            track_number: None,
            duration_ms: 0,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::new(),
        };
        assert_eq!(
            data.language(track.folder.as_deref(), None, &track.key, None, false)
                .expect("language"),
            Some("ta".to_owned())
        );
        data.set_language(&track.key, "hi").expect("correction");
        assert_eq!(
            data.language(Some("Tamil"), None, &track.key, None, false)
                .expect("language"),
            Some("hi".to_owned())
        );
        data.refresh().expect("refresh");
        assert_eq!(
            data.resolved_language(Some("Tamil"), None, &track.key, None, false),
            Some("hi".to_owned())
        );
    }

    #[test]
    fn the_labels_file_import_skips_manual_corrections() {
        let dir = std::env::temp_dir().join(format!("attic-user-data-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test folder");
        let file = dir.join(LANGUAGE_FILE);
        std::fs::write(
            &file,
            "Music/A/b.m4a\tta\n\nMusic/A/c.mp3\thi\nMusic/A/manual.mp3\tte\n",
        )
        .expect("labels file");

        let store = store();
        let data = UserData::new(store.clone());
        data.set_language("Music/A/manual.mp3", "en")
            .expect("manual");
        assert_eq!(data.import_languages(&dir).expect("import"), 2);
        let rows = store.stored_languages().expect("languages");
        assert_eq!(rows.len(), 3);
        let manual = rows
            .iter()
            .find(|row| row.track_key == "Music/A/manual.mp3")
            .expect("manual row");
        assert_eq!(
            (manual.language.as_str(), manual.source.as_str()),
            ("en", SOURCE_MANUAL)
        );
        let imported = rows
            .iter()
            .find(|row| row.track_key == "Music/A/b.m4a")
            .expect("imported row");
        assert_eq!(
            (imported.language.as_str(), imported.source.as_str()),
            ("ta", SOURCE_IMPORTED)
        );

        assert_eq!(
            data.import_languages_async(&dir)
                .recv_timeout(Duration::from_secs(2))
                .expect("import reply")
                .expect("import"),
            2
        );
        std::fs::remove_file(&file).expect("remove labels file");
    }

    #[test]
    fn a_missing_labels_file_imports_nothing() {
        let store = store();
        let data = UserData::new(store.clone());
        let dir =
            std::env::temp_dir().join(format!("attic-user-data-missing-{}", std::process::id()));
        assert_eq!(data.import_languages(&dir).expect("missing file"), 0);
    }
}
