//! Port of data/LyricsRepository.kt. Lyrics come from the playing song's own files first, then
//! from the store, and only then from a lookup on request. File reads and requests run on threads
//! this service owns; screens read a snapshot and listen for events instead of waiting on a call.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use attic_core::Track;
use attic_core::lrc::{
    LrcParser, LyricLine, LyricsPriority, LyricsSource, LyricsUpdate as PriorityUpdate,
};
use attic_core::records::Lyrics;
use attic_library::lyrics_files;
use attic_lyrics::lrclib::{self, Client, LookupOutcome};
use attic_store::Store;
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;

/// What went wrong while serving lyrics. Screens see this in [`LyricsState::Error`].
#[derive(Debug, thiserror::Error)]
pub enum LyricsServiceError {
    #[error("saved lyrics: {0}")]
    Store(#[from] attic_store::StoreError),
    #[error("lrclib: {0}")]
    Lrclib(#[from] lrclib::LrclibError),
}

/// The body of the lyrics screen for one song.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LyricsState {
    /// The song's files are being read.
    Loading,
    /// Timed lines parsed from LRC text.
    Synced(Vec<LyricLine>),
    /// Untimed words.
    Plain(String),
    /// The service has an instrumental record for the song.
    Instrumental,
    /// Nothing to show. [`LyricsSnapshot::checked`] says whether a lookup has run.
    #[default]
    None,
    /// A read or lookup failed.
    Error(String),
}

/// Everything a screen needs about the playing song's lyrics, cheap to clone each frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LyricsSnapshot {
    pub track_key: Option<String>,
    pub state: LyricsState,
    /// A lookup has run for this song, whatever it found.
    pub checked: bool,
    /// A lookup is running now, so the screen can show a spinner in place of its button.
    pub downloading: bool,
}

impl LyricsSnapshot {
    /// The index of the line being sung at `position_ms`, or -1 before the first line.
    pub fn active_line(&self, position_ms: i64) -> i32 {
        match &self.state {
            LyricsState::Synced(lines) => LrcParser::line_at(lines, position_ms),
            _ => -1,
        }
    }
}

/// What a single-song download found, for the message the screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadResult {
    Found,
    NotFound,
    Offline,
}

/// Progress of the library-wide download, as the Settings row shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BulkStatus {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub found: usize,
    /// Songs that failed on a connection error. They have no saved row, so a later run retries.
    pub failed: usize,
    pub gave_up: bool,
}

impl From<lrclib::BulkProgress> for BulkStatus {
    fn from(progress: lrclib::BulkProgress) -> Self {
        Self {
            running: false,
            done: progress.done,
            total: progress.total,
            found: progress.found,
            failed: progress.failed,
            gave_up: progress.gave_up,
        }
    }
}

/// An update a screen can react to. A snapshot is also published on every state change, so a
/// screen that only draws can ignore the other events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsEvent {
    Snapshot(LyricsSnapshot),
    Bulk(BulkStatus),
    Download {
        track_key: String,
        result: DownloadResult,
    },
}

struct Inner {
    store: Store,
    client: Client,
    /// The playing song, kept so a download request needs no arguments from the UI.
    current: Mutex<Option<Track>>,
    snapshot: Mutex<LyricsSnapshot>,
    bulk: Mutex<BulkStatus>,
    subscribers: Mutex<Vec<Sender<LyricsEvent>>>,
    /// Only one library-wide file read at a time. Single songs don't wait for it.
    sweep: Mutex<()>,
    bulk_running: AtomicBool,
    cancelled: AtomicBool,
    /// Raised on every song change, so a late worker can't overwrite the new song's snapshot.
    generation: AtomicU64,
}

/// The lyrics service. Cloneable and safe to call from any thread; nothing here blocks a caller
/// on a file read or a request.
#[derive(Clone)]
pub struct LyricsService {
    inner: Arc<Inner>,
}

impl LyricsService {
    /// Uses the public LRCLIB API with Android's timeout and pacing.
    pub fn new(store: Store) -> Self {
        Self::with_client(store, Client::new())
    }

    /// Injects a client, for a different API root or a local stub in tests.
    pub fn with_client(store: Store, client: Client) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                client,
                current: Mutex::new(None),
                snapshot: Mutex::new(LyricsSnapshot::default()),
                bulk: Mutex::new(BulkStatus::default()),
                subscribers: Mutex::new(Vec::new()),
                sweep: Mutex::new(()),
                bulk_running: AtomicBool::new(false),
                cancelled: AtomicBool::new(false),
                generation: AtomicU64::new(0),
            }),
        }
    }

    /// The playing song's lyrics, read without doing any work.
    pub fn snapshot(&self) -> LyricsSnapshot {
        self.inner.snapshot.lock().clone()
    }

    /// Progress of the library-wide download.
    pub fn bulk_status(&self) -> BulkStatus {
        *self.inner.bulk.lock()
    }

    /// Updates from now on. Each subscriber gets every event.
    pub fn subscribe(&self) -> Receiver<LyricsEvent> {
        let (sender, receiver) = crossbeam_channel::unbounded();
        self.inner.subscribers.lock().push(sender);
        receiver
    }

    /// Selects the song the lyrics screen is showing and reads its own files. A song added or
    /// retagged since the last library read still gets its own lyrics this way.
    pub fn set_track(&self, track: Option<Track>) {
        let generation = self.inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *self.inner.current.lock() = track.clone();
        let next = LyricsSnapshot {
            track_key: track.as_ref().map(|song| song.key.clone()),
            state: if track.is_some() {
                LyricsState::Loading
            } else {
                LyricsState::None
            },
            ..LyricsSnapshot::default()
        };
        self.set_snapshot(next);
        if let Some(track) = track {
            let service = self.clone();
            thread::spawn(move || service.sync_for_track(&track, generation));
        }
    }

    /// Reads the files of every song and saves what they hold. Files unchanged since the last
    /// read are skipped. This is the library-wide sweep Android runs when the library changes.
    pub fn sync_local(&self, tracks: Vec<Track>) {
        let service = self.clone();
        thread::spawn(move || {
            service.sync_all(&tracks);
            service.refresh_current_from(&tracks);
        });
    }

    /// Downloads lyrics for the playing song. Its own files are read first, so a song with lyrics
    /// in a file never goes online.
    pub fn download(&self) {
        let Some(track) = self.inner.current.lock().clone() else {
            return;
        };
        let generation = self.inner.generation.load(Ordering::SeqCst);
        self.update_snapshot(Some(&track.key), |old| LyricsSnapshot {
            downloading: true,
            ..old
        });
        let service = self.clone();
        thread::spawn(move || service.run_download(&track, generation));
    }

    /// Downloads lyrics for the whole library, skipping songs already checked and songs whose
    /// files gave them lyrics. A second call while one run is active does nothing.
    pub fn download_all(&self, tracks: Vec<Track>) {
        if self.inner.bulk_running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.cancelled.store(false, Ordering::SeqCst);
        self.publish_bulk(BulkStatus {
            running: true,
            ..BulkStatus::default()
        });
        let service = self.clone();
        thread::spawn(move || service.run_bulk(&tracks));
    }

    /// Stops the library-wide download before the next song. Songs already looked up stay saved.
    pub fn cancel_download_all(&self) {
        self.inner.cancelled.store(true, Ordering::SeqCst);
    }

    /// True while a library-wide download is active.
    #[cfg(test)]
    pub fn is_bulk_running(&self) -> bool {
        self.inner.bulk_running.load(Ordering::SeqCst)
    }

    fn set_snapshot(&self, next: LyricsSnapshot) {
        *self.inner.snapshot.lock() = next.clone();
        self.publish(LyricsEvent::Snapshot(next));
    }

    /// Changes the snapshot only when `track_key` is still the playing song.
    fn update_snapshot(
        &self,
        track_key: Option<&str>,
        update: impl FnOnce(LyricsSnapshot) -> LyricsSnapshot,
    ) {
        let next = {
            let mut snapshot = self.inner.snapshot.lock();
            if let Some(key) = track_key
                && snapshot.track_key.as_deref() != Some(key)
            {
                return;
            }
            let next = update(snapshot.clone());
            *snapshot = next.clone();
            next
        };
        self.publish(LyricsEvent::Snapshot(next));
    }

    fn publish(&self, event: LyricsEvent) {
        self.inner
            .subscribers
            .lock()
            .retain(|sender| sender.send(event.clone()).is_ok());
    }

    fn publish_bulk(&self, status: BulkStatus) {
        *self.inner.bulk.lock() = status;
        self.publish(LyricsEvent::Bulk(status));
    }

    fn is_current(&self, generation: u64) -> bool {
        self.inner.generation.load(Ordering::SeqCst) == generation
    }

    fn snapshot_for(&self, key: &str) -> Result<LyricsSnapshot, LyricsServiceError> {
        let saved = self.inner.store.lyrics_now(key)?;
        let checked = saved.is_some();
        let state = match saved {
            None => LyricsState::None,
            Some(row) if row.instrumental => LyricsState::Instrumental,
            Some(row) => {
                let lines = row
                    .synced
                    .as_deref()
                    .map(LrcParser::parse)
                    .unwrap_or_default();
                if !lines.is_empty() {
                    LyricsState::Synced(lines)
                } else if let Some(plain) =
                    row.plain.as_deref().filter(|text| !text.trim().is_empty())
                {
                    LyricsState::Plain(plain.to_owned())
                } else {
                    LyricsState::None
                }
            }
        };
        Ok(LyricsSnapshot {
            track_key: Some(key.to_owned()),
            state,
            checked,
            downloading: false,
        })
    }

    fn refresh_snapshot(&self, key: &str) {
        let result = self.snapshot_for(key);
        self.update_snapshot(Some(key), |old| match result {
            Ok(next) => LyricsSnapshot {
                downloading: old.downloading,
                ..next
            },
            Err(error) => LyricsSnapshot {
                state: LyricsState::Error(error.to_string()),
                checked: old.checked,
                ..old
            },
        });
    }

    fn refresh_current_from(&self, tracks: &[Track]) {
        let current = self.inner.current.lock().clone();
        if let Some(track) = current
            && tracks.iter().any(|song| song.key == track.key)
        {
            self.refresh_snapshot(&track.key);
        }
    }

    /// Reads one song's `.lrc` file and tags, saving, replacing or removing its row as the files
    /// now say. An unreadable file is treated as having no local lyrics, as on Android.
    fn sync_one(&self, track: &Track) -> Result<(), LyricsServiceError> {
        let current = match lyrics_files::local_lyrics_check(&track.key, &track.path) {
            Ok(check) => check,
            Err(_) => return Ok(()),
        };
        let saved_check = self.inner.store.local_lyrics_check(&track.key)?;
        if !lyrics_files::needs_read(saved_check.as_ref(), &current) {
            return Ok(());
        }
        let (local, check) = match lyrics_files::read_local(&track.key, &track.path) {
            Ok(files) => (
                LyricsPriority::local(files.sidecar.as_deref(), &files.embedded),
                files.check,
            ),
            Err(_) => (None, current),
        };
        let saved = self.inner.store.lyrics_now(&track.key)?;
        match LyricsPriority::update(local.as_ref(), saved.as_ref()) {
            PriorityUpdate::Keep => {}
            PriorityUpdate::Remove => self.inner.store.delete_lyrics(&track.key)?,
            PriorityUpdate::Save(found) => {
                let row = Lyrics {
                    track_key: track.key.clone(),
                    synced: found.synced,
                    plain: found.plain,
                    instrumental: false,
                    found: true,
                    fetched_at: now_ms(),
                    source: found.source.id().to_owned(),
                };
                self.inner.store.save_lyrics(&row)?;
            }
        }
        self.inner.store.save_local_lyrics_check(&check)?;
        Ok(())
    }

    fn sync_all(&self, tracks: &[Track]) {
        let _sweep = self.inner.sweep.lock();
        for track in tracks {
            if let Err(error) = self.sync_one(track) {
                log::warn!("lyrics: {error}");
            }
        }
    }

    fn sync_for_track(&self, track: &Track, generation: u64) {
        if let Err(error) = self.sync_one(track) {
            log::warn!("lyrics: {error}");
            if self.is_current(generation) {
                self.update_snapshot(Some(&track.key), |old| LyricsSnapshot {
                    state: LyricsState::Error(error.to_string()),
                    ..old
                });
            }
            return;
        }
        if self.is_current(generation) {
            self.refresh_snapshot(&track.key);
        }
    }

    fn fetch(&self, track: &Track) -> Result<LookupOutcome, LyricsServiceError> {
        let query = lrclib::LookupQuery {
            title: &track.title,
            artist: &track.artist,
            album: track.album.as_deref(),
            duration_ms: track.duration_ms.max(0) as u64,
        };
        Ok(self.inner.client.lookup(&query)?)
    }

    fn save_outcome(
        &self,
        track: &Track,
        outcome: LookupOutcome,
    ) -> Result<(), LyricsServiceError> {
        let row = outcome.into_lyrics(track.key.clone(), now_ms());
        self.inner.store.save_lyrics(&row)?;
        Ok(())
    }

    /// One song's download, following Kotlin's `download`: local files first, then a saved local
    /// row, then a lookup. Saved downloaded lyrics are fetched again on an explicit request.
    fn download_one(&self, track: &Track) -> Result<DownloadResult, LyricsServiceError> {
        self.sync_one(track)?;
        if let Some(saved) = self.inner.store.lyrics_now(&track.key)?
            && saved.found
            && LyricsSource::of(&saved.source) != LyricsSource::Lrclib
        {
            return Ok(DownloadResult::Found);
        }
        match self.fetch(track) {
            Ok(outcome) => {
                let result = if matches!(outcome, LookupOutcome::Found(_)) {
                    DownloadResult::Found
                } else {
                    DownloadResult::NotFound
                };
                self.save_outcome(track, outcome)?;
                Ok(result)
            }
            Err(LyricsServiceError::Lrclib(_)) => Ok(DownloadResult::Offline),
            Err(error) => Err(error),
        }
    }

    fn run_download(&self, track: &Track, generation: u64) {
        let result = match self.download_one(track) {
            Ok(result) => result,
            Err(error) => {
                log::warn!("lyrics: {error}");
                if self.is_current(generation) {
                    self.update_snapshot(Some(&track.key), |old| LyricsSnapshot {
                        state: LyricsState::Error(error.to_string()),
                        downloading: false,
                        ..old
                    });
                }
                self.publish(LyricsEvent::Download {
                    track_key: track.key.clone(),
                    result: DownloadResult::Offline,
                });
                return;
            }
        };
        if self.is_current(generation) {
            self.update_snapshot(Some(&track.key), |old| LyricsSnapshot {
                downloading: false,
                ..old
            });
            self.refresh_snapshot(&track.key);
        }
        self.publish(LyricsEvent::Download {
            track_key: track.key.clone(),
            result,
        });
    }

    fn run_bulk(&self, tracks: &[Track]) {
        let mut status = self.bulk_pass(tracks);
        status.running = false;
        self.publish_bulk(status);
        self.inner.bulk_running.store(false, Ordering::SeqCst);
        self.refresh_current_from(tracks);
    }

    /// The loop Android's `downloadAll` runs: read files, drop songs already checked, then look up
    /// the rest in order with the client's pacing and give-up rule.
    fn bulk_pass(&self, tracks: &[Track]) -> BulkStatus {
        self.sync_all(tracks);
        let mut status = BulkStatus {
            running: true,
            ..BulkStatus::default()
        };
        let checked: HashSet<String> = match self.inner.store.lyrics_checked_keys() {
            Ok(keys) => keys.into_iter().collect(),
            Err(error) => {
                log::warn!("lyrics: {error}");
                return status;
            }
        };
        let todo: Vec<&Track> = tracks
            .iter()
            .filter(|track| !checked.contains(&track.key))
            .collect();
        status.total = todo.len();
        self.publish_bulk(status);

        let mut failures_in_a_row = 0usize;
        for (index, track) in todo.iter().enumerate() {
            if self.inner.cancelled.load(Ordering::SeqCst) {
                break;
            }
            if index > 0 && !lrclib::BULK_PACING.is_zero() {
                thread::sleep(lrclib::BULK_PACING);
            }
            match self.fetch(track) {
                Ok(outcome) => {
                    let found = matches!(outcome, LookupOutcome::Found(_));
                    match self.save_outcome(track, outcome) {
                        Ok(()) => {
                            if found {
                                status.found += 1;
                            }
                            failures_in_a_row = 0;
                        }
                        Err(error) => {
                            log::warn!("lyrics: {error}");
                            status.failed += 1;
                            failures_in_a_row += 1;
                        }
                    }
                }
                Err(LyricsServiceError::Lrclib(_)) => {
                    status.failed += 1;
                    failures_in_a_row += 1;
                }
                Err(error) => {
                    log::warn!("lyrics: {error}");
                    status.failed += 1;
                    failures_in_a_row += 1;
                }
            }
            status.done = index + 1;
            self.publish_bulk(status);
            if failures_in_a_row >= lrclib::MAX_FAILURES_IN_A_ROW {
                status.gave_up = true;
                self.publish_bulk(status);
                break;
            }
        }
        status
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_millis().min(i64::MAX as u128) as i64)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use serde_json::json;

    use super::*;

    type Reply = (u16, String);

    /// A canned LRCLIB server on localhost, recording the request heads it received.
    struct Stub {
        addr: SocketAddr,
        seen: Arc<Mutex<Vec<String>>>,
        stop: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Stub {
        fn new(handler: impl Fn(&str) -> Reply + Send + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
            listener.set_nonblocking(true).expect("nonblocking stub");
            let addr = listener.local_addr().expect("stub address");
            let seen = Arc::new(Mutex::new(Vec::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let seen_thread = Arc::clone(&seen);
            let stop_thread = Arc::clone(&stop);
            let handle = thread::spawn(move || {
                while !stop_thread.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            serve(&mut stream, &handler, &seen_thread);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            });
            Self {
                addr,
                seen,
                stop,
                handle: Some(handle),
            }
        }

        fn client(&self) -> Client {
            Client::with_base_url(format!("http://{}/api", self.addr)).with_pacing(Duration::ZERO)
        }

        fn requests(&self) -> Vec<String> {
            self.seen.lock().clone()
        }
    }

    impl Drop for Stub {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn serve(stream: &mut TcpStream, handler: &impl Fn(&str) -> Reply, seen: &Mutex<Vec<String>>) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut raw = Vec::new();
        let mut chunk = [0u8; 1024];
        while !raw.windows(4).any(|part| part == b"\r\n\r\n") {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(count) => raw.extend_from_slice(&chunk[..count]),
            }
        }
        let head = String::from_utf8_lossy(&raw).into_owned();
        seen.lock().push(head.clone());
        let (status, body) = handler(&head);
        let reason = if status == 200 { "OK" } else { "Not Found" };
        let response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }

    fn body(synced: Option<&str>, plain: Option<&str>, instrumental: bool) -> String {
        json!({
            "id": 1,
            "trackName": "Invented Title",
            "artistName": "Invented Artist",
            "duration": 200.0,
            "instrumental": instrumental,
            "syncedLyrics": synced,
            "plainLyrics": plain,
        })
        .to_string()
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../attic-library/tests/artwork_lyrics/fixtures")
            .join(name)
    }

    fn copy(name: &str, dir: &Path) -> PathBuf {
        let target = dir.join(name);
        fs::copy(fixture(name), &target).expect("copy fixture");
        target
    }

    fn track(key: impl Into<String>, title: &str, path: PathBuf) -> Track {
        Track {
            key: key.into(),
            media_id: 1,
            title: title.to_owned(),
            artist: "Invented Artist".to_owned(),
            artist_keys: vec!["invented artist".to_owned()],
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 200_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path,
        }
    }

    fn store() -> attic_store::Store {
        attic_store::open(Path::new(":memory:")).expect("in-memory store")
    }

    /// Reads events until one matches, so a test never waits on a thread it cannot see.
    fn next<T>(rx: &Receiver<LyricsEvent>, mut accept: impl FnMut(&LyricsEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or(Duration::ZERO);
            let event = rx
                .recv_timeout(remaining)
                .expect("timed out waiting for lyrics");
            if let Some(value) = accept(&event) {
                return value;
            }
        }
    }

    fn wait_for_snapshot(rx: &Receiver<LyricsEvent>, key: &str) -> LyricsSnapshot {
        next(rx, |event| match event {
            LyricsEvent::Snapshot(snapshot)
                if snapshot.track_key.as_deref() == Some(key)
                    && snapshot.state != LyricsState::Loading =>
            {
                Some(snapshot.clone())
            }
            _ => None,
        })
    }

    fn wait_for_bulk(rx: &Receiver<LyricsEvent>) -> BulkStatus {
        next(rx, |event| match event {
            LyricsEvent::Bulk(status) if !status.running => Some(*status),
            _ => None,
        })
    }

    #[test]
    fn files_beat_downloads_and_are_parsed_for_the_screen() {
        let dir = tempfile::tempdir().expect("temp dir");
        let audio = copy("sidecar.mp3", dir.path());
        fs::copy(fixture("sidecar.lrc"), dir.path().join("sidecar.lrc")).expect("copy sidecar");
        let stub = Stub::new(|_| (200, body(Some("[00:01.00] A downloaded line"), None, false)));
        let service = LyricsService::with_client(store(), stub.client());
        let rx = service.subscribe();
        let song = track("sidecar.mp3|sidecar.mp3", "sidecar.mp3", audio);
        service.set_track(Some(song.clone()));
        let snapshot = wait_for_snapshot(&rx, &song.key);
        assert_eq!(
            snapshot.state,
            LyricsState::Synced(vec![
                attic_core::lrc::LyricLine {
                    time_ms: 400,
                    text: "Morning window".to_owned(),
                },
                attic_core::lrc::LyricLine {
                    time_ms: 1800,
                    text: "Tea cups on the sill".to_owned(),
                },
            ])
        );
        assert_eq!(0, snapshot.active_line(1000));
        assert_eq!(1, snapshot.active_line(2000));

        service.download();
        let result = next(&rx, |event| match event {
            LyricsEvent::Download { result, .. } => Some(*result),
            _ => None,
        });
        assert_eq!(DownloadResult::Found, result);
        assert!(stub.requests().is_empty());
        let saved = service
            .inner
            .store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a saved row");
        assert_eq!("sidecar", saved.source);
        assert!(saved.synced.expect("synced").contains("Morning window"));
        assert_eq!(-1, service.snapshot().active_line(0));
    }

    #[test]
    fn file_lyrics_replace_a_downloaded_row_in_the_store() {
        let dir = tempfile::tempdir().expect("temp dir");
        let audio = copy("sidecar.mp3", dir.path());
        fs::copy(fixture("sidecar.lrc"), dir.path().join("sidecar.lrc")).expect("copy sidecar");
        let stub = Stub::new(|_| (200, body(Some("[00:01.00] A downloaded line"), None, false)));
        let service = LyricsService::with_client(store(), stub.client());
        let saved_store = service.inner.store.clone();
        let song = track("replace|sidecar.mp3", "sidecar.mp3", audio);
        saved_store
            .save_lyrics(&attic_core::records::Lyrics {
                track_key: song.key.clone(),
                synced: None,
                plain: Some("An invented downloaded line".to_owned()),
                instrumental: false,
                found: true,
                fetched_at: 1,
                source: "lrclib".to_owned(),
            })
            .expect("save downloaded row");
        let rx = service.subscribe();
        service.set_track(Some(song.clone()));
        wait_for_snapshot(&rx, &song.key);
        let row = saved_store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a saved row");
        assert_eq!("sidecar", row.source);
        assert!(row.synced.expect("synced").contains("Morning window"));
        assert!(row.plain.is_none());
    }

    #[test]
    fn a_changed_sidecar_is_read_again_but_an_unchanged_one_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let audio = copy("sidecar.mp3", dir.path());
        let sidecar = dir.path().join("sidecar.lrc");
        fs::copy(fixture("sidecar.lrc"), &sidecar).expect("copy sidecar");
        let stub = Stub::new(|_| (200, body(None, Some("An invented fallback"), false)));
        let service = LyricsService::with_client(store(), stub.client());
        let rx = service.subscribe();
        let song = track("changed|sidecar.mp3", "sidecar.mp3", audio);
        service.set_track(Some(song.clone()));
        wait_for_snapshot(&rx, &song.key);
        let first = service
            .inner
            .store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a saved row");

        let later = fs::metadata(&sidecar)
            .expect("sidecar metadata")
            .modified()
            .expect("modified time")
            + Duration::from_secs(10);
        fs::write(&sidecar, "[00:02.00] An invented later line\n").expect("rewrite sidecar");
        fs::OpenOptions::new()
            .write(true)
            .open(&sidecar)
            .expect("open sidecar for writing")
            .set_modified(later)
            .expect("set modified time");
        service.set_track(Some(song.clone()));
        let snapshot = wait_for_snapshot(&rx, &song.key);
        let second = service
            .inner
            .store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a saved row");
        assert_ne!(first.synced, second.synced);
        assert!(
            second
                .synced
                .as_deref()
                .expect("synced")
                .contains("An invented later line")
        );
        assert!(matches!(snapshot.state, LyricsState::Synced(_)));

        service.set_track(Some(song.clone()));
        let snapshot = wait_for_snapshot(&rx, &song.key);
        assert_eq!(
            snapshot.state,
            LyricsState::Synced(vec![attic_core::lrc::LyricLine {
                time_ms: 2000,
                text: "An invented later line".to_owned(),
            }])
        );
        let third = service
            .inner
            .store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a saved row");
        assert_eq!(second, third);
    }

    #[test]
    fn checked_misses_are_not_asked_again() {
        let dir = tempfile::tempdir().expect("temp dir");
        let audio = copy("plain.mp3", dir.path());
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let stub = Stub::new(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            (404, "{}".to_owned())
        });
        let service = LyricsService::with_client(store(), stub.client());
        let rx = service.subscribe();
        let song = track("miss|plain.mp3", "plain.mp3", audio);
        service.set_track(Some(song.clone()));
        wait_for_snapshot(&rx, &song.key);

        service.download();
        let result = next(&rx, |event| match event {
            LyricsEvent::Download { result, .. } => Some(*result),
            _ => None,
        });
        assert_eq!(DownloadResult::NotFound, result);
        assert_eq!(2, calls.load(Ordering::SeqCst));
        let saved = service
            .inner
            .store
            .lyrics_now(&song.key)
            .expect("read row")
            .expect("a checked miss");
        assert!(!saved.found);

        service.download_all(vec![song]);
        let status = wait_for_bulk(&rx);
        assert_eq!(0, status.total);
        assert_eq!(2, calls.load(Ordering::SeqCst));
    }

    #[test]
    fn bulk_skips_songs_with_lyrics_and_reports_progress() {
        let dir = tempfile::tempdir().expect("temp dir");
        let with_file = track("file|sidecar.mp3", "sidecar.mp3", {
            let audio = copy("sidecar.mp3", dir.path());
            fs::copy(fixture("sidecar.lrc"), dir.path().join("sidecar.lrc")).expect("copy sidecar");
            audio
        });
        let with_saved = track(
            "saved|plain.mp3",
            "plain.mp3",
            copy("plain.mp3", dir.path()),
        );
        let fresh_a = track("a|plain.mp3", "song a", copy("plain.mp3", dir.path()));
        let fresh_b = track("b|plain.mp3", "song b", copy("plain.mp3", dir.path()));
        let stub = Stub::new(|_| {
            (
                200,
                body(Some("[00:03.00] An invented bulk line"), None, false),
            )
        });
        let service = LyricsService::with_client(store(), stub.client());
        service
            .inner
            .store
            .save_lyrics(&attic_core::records::Lyrics {
                track_key: with_saved.key.clone(),
                synced: None,
                plain: Some("An invented saved line".to_owned()),
                instrumental: false,
                found: true,
                fetched_at: 1,
                source: "lrclib".to_owned(),
            })
            .expect("save row");
        let rx = service.subscribe();
        service.download_all(vec![
            with_file.clone(),
            with_saved.clone(),
            fresh_a.clone(),
            fresh_b.clone(),
        ]);
        let status = wait_for_bulk(&rx);
        assert_eq!(
            BulkStatus {
                running: false,
                done: 2,
                total: 2,
                found: 2,
                failed: 0,
                gave_up: false,
            },
            status
        );
        let requests = stub.requests();
        assert_eq!(2, requests.len());
        assert!(
            requests
                .iter()
                .all(|head| head.contains("song%20a") || head.contains("song%20b"))
        );
        let rows = service.inner.store.all_lyrics().expect("all rows");
        assert_eq!(4, rows.len());
        assert!(
            rows.iter()
                .any(|row| row.track_key == fresh_a.key && row.found)
        );
        assert!(
            rows.iter()
                .any(|row| row.track_key == fresh_b.key && row.found)
        );
    }

    #[test]
    fn cancel_stops_the_bulk_run() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tracks: Vec<_> = (0..8)
            .map(|n| {
                track(
                    format!("{n}|plain.mp3"),
                    &format!("song {n}"),
                    copy("plain.mp3", dir.path()),
                )
            })
            .collect();
        let stub = Stub::new(|_| (200, body(None, Some("An invented cancelled line"), false)));
        let client = Client::with_base_url(format!("http://{}/api", stub.addr))
            .with_pacing(Duration::from_millis(80));
        let service = LyricsService::with_client(store(), client);
        let rx = service.subscribe();
        service.download_all(tracks);
        let mut reports = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or(Duration::ZERO);
            match rx.recv_timeout(remaining).expect("bulk event") {
                LyricsEvent::Bulk(status) if !status.running => break,
                LyricsEvent::Bulk(status) if status.done > 0 => {
                    reports += 1;
                    if reports == 2 {
                        service.cancel_download_all();
                    }
                }
                _ => {}
            }
        }
        let finished = service.bulk_status();
        assert!(!finished.running);
        assert!(finished.done < 8);
        assert!(stub.requests().len() < 16);
        assert!(!service.is_bulk_running());
    }

    #[test]
    fn bulk_gives_up_after_five_connection_failures() {
        let dir = tempfile::tempdir().expect("temp dir");
        let tracks: Vec<_> = (0..8)
            .map(|n| {
                track(
                    format!("{n}|plain.mp3"),
                    &format!("song {n}"),
                    copy("plain.mp3", dir.path()),
                )
            })
            .collect();
        let stub = Stub::new(|_| (500, "{}".to_owned()));
        let service = LyricsService::with_client(store(), stub.client());
        let rx = service.subscribe();
        service.download_all(tracks);
        let status = wait_for_bulk(&rx);
        assert_eq!(
            BulkStatus {
                running: false,
                done: lrclib::MAX_FAILURES_IN_A_ROW,
                total: 8,
                found: 0,
                failed: lrclib::MAX_FAILURES_IN_A_ROW,
                gave_up: true,
            },
            status
        );
        assert_eq!(lrclib::MAX_FAILURES_IN_A_ROW, stub.requests().len());
        assert!(
            service
                .inner
                .store
                .all_lyrics()
                .expect("all rows")
                .is_empty()
        );
    }

    #[test]
    fn plain_and_instrumental_rows_are_shown_without_a_download() {
        let dir = tempfile::tempdir().expect("temp dir");
        let plain = track(
            "plain|plain.mp3",
            "plain.mp3",
            copy("plain.mp3", dir.path()),
        );
        let instrumental = track(
            "instrumental|plain.mp3",
            "plain.mp3",
            copy("plain.mp3", dir.path()),
        );
        let stub = Stub::new(|_| (200, body(None, None, false)));
        let service = LyricsService::with_client(store(), stub.client());
        service
            .inner
            .store
            .save_lyrics(&attic_core::records::Lyrics {
                track_key: plain.key.clone(),
                synced: None,
                plain: Some("An invented plain line".to_owned()),
                instrumental: false,
                found: true,
                fetched_at: 1,
                source: "lrclib".to_owned(),
            })
            .expect("save plain row");
        service
            .inner
            .store
            .save_lyrics(&attic_core::records::Lyrics {
                track_key: instrumental.key.clone(),
                synced: None,
                plain: None,
                instrumental: true,
                found: true,
                fetched_at: 1,
                source: "lrclib".to_owned(),
            })
            .expect("save instrumental row");
        let rx = service.subscribe();

        service.set_track(Some(plain));
        let snapshot = wait_for_snapshot(&rx, "plain|plain.mp3");
        assert_eq!(
            snapshot.state,
            LyricsState::Plain("An invented plain line".to_owned())
        );
        assert!(snapshot.checked);
        assert_eq!(-1, snapshot.active_line(1000));

        service.set_track(Some(instrumental));
        let snapshot = wait_for_snapshot(&rx, "instrumental|plain.mp3");
        assert_eq!(snapshot.state, LyricsState::Instrumental);
        assert!(snapshot.checked);
    }

    #[test]
    fn an_offline_lookup_reports_offline_and_saves_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let song = track(
            "offline|plain.mp3",
            "plain.mp3",
            copy("plain.mp3", dir.path()),
        );
        let stub = Stub::new(|_| (500, "{}".to_owned()));
        let service = LyricsService::with_client(store(), stub.client());
        let rx = service.subscribe();
        service.set_track(Some(song.clone()));
        wait_for_snapshot(&rx, &song.key);
        service.download();
        let result = next(&rx, |event| match event {
            LyricsEvent::Download { result, .. } => Some(*result),
            _ => None,
        });
        assert_eq!(DownloadResult::Offline, result);
        assert!(
            service
                .inner
                .store
                .lyrics_now(&song.key)
                .expect("read row")
                .is_none()
        );
        assert!(!service.snapshot().downloading);
    }
}
