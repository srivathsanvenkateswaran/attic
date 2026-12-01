//! Port of data/LibraryRepository.kt: music folders, scans, the built library and covers.
//!
//! The folders are the ones saved in `music_folders`; `attic_library::roots` holds the reachable
//! ones with their stable ids. A scan runs on a thread the service owns, reads the on-disk cache
//! for unchanged files and publishes a new library only when it is complete. Covers are decoded on
//! a small pool and kept in a bounded in-memory cache; callers poll [`LibraryService::cover`]
//! every frame and listen for [`LibraryEvent::CoverReady`] to know when to poll again.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use attic_core::RawTrack;
use attic_core::library_builder;
use attic_core::models::Library;
use attic_library::artwork::{Cover, CoverCache};
use attic_library::roots::{Roots, RootsError};
use attic_library::scan::{self, ScanProgress};
use attic_library::tags::ReplayGainTags;
use attic_library::watch::FolderWatcher;
use attic_store::{Store, StoreError};
use crossbeam_channel::{Receiver, Sender, unbounded};
use parking_lot::{Condvar, Mutex};
use thiserror::Error;

/// About a quarter of the covers on a screen at a time, so small sizes stay cheap.
const COVER_WORKERS: usize = 3;
/// An in-memory cover cache that holds roughly four hundred 256-pixel squares.
const COVER_BYTES: usize = 64 * 1024 * 1024;

type GainMap = HashMap<String, ReplayGainTags>;
type CoverCacheKey = (CoverKey, u32);

/// What went wrong while changing the music folders or opening the caches.
#[derive(Debug, Error)]
pub enum LibraryError {
    #[error("cannot read saved music folders: {0}")]
    ReadFolders(#[source] StoreError),
    #[error("cannot save music folders: {0}")]
    SaveFolders(#[source] StoreError),
    #[error("{0}")]
    Roots(#[from] RootsError),
}

/// One music folder as the UI shows it. A missing folder stays in this list with its songs' saved
/// data untouched; it is left out of scans until the path exists again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderState {
    pub path: PathBuf,
    /// The id the scan uses in place of Android's MediaStore volume name. Empty while missing.
    pub volume: String,
    pub missing: bool,
    /// The folder exists, but the system refused to list it on the last scan.
    pub denied: bool,
    /// Songs from this folder in the published library.
    pub songs: usize,
}

/// The step a scan is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScanPhase {
    #[default]
    Idle,
    Listing,
    ReadingTags,
    Building,
    Done,
}

/// A cheap snapshot of the current scan, for the progress block and the rail indicator.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ScanStatus {
    pub phase: ScanPhase,
    /// Reachable folders found so far, out of every saved folder.
    pub folders_done: usize,
    pub folders_total: usize,
    /// Audio files the scan has listed so far.
    pub files_seen: usize,
    /// Files whose tags the scan has read so far; cached files do not count.
    pub tags_read: usize,
    pub songs_added: usize,
    pub songs_removed: usize,
    /// Files read over files found, once files have been found. `None` before that.
    pub fraction: Option<f32>,
    pub running: bool,
    /// True after a scan has finished, until the next one starts.
    pub done: bool,
    /// When the last successful scan finished, as milliseconds since the Unix epoch.
    pub last_scan_at: Option<i64>,
}

/// A scan event with the counts the app's own event deliberately does not carry. Tests follow
/// individual scans on this channel while the app only needs to know that one finished.
#[cfg(test)]
#[derive(Clone)]
pub(crate) enum ScanEvent {
    Progress(ScanStatus),
    Finished { added: usize, removed: usize },
    Failed(String),
}

/// Where a cover request gets its image.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CoverKey {
    /// A song's library key, resolved against the current snapshot.
    Track(String),
    /// An album key; the first song with a cover supplies the image.
    Album(String),
    /// A file path, for rows that do not need a library lookup.
    Path(PathBuf),
}

/// Something a screen may need to react to. Events are delivered on every subscriber channel.
#[derive(Debug, Clone)]
pub enum LibraryEvent {
    ScanStarted,
    ScanProgress,
    ScanFinished,
    ScanFailed,
    FoldersChanged,
    CoverReady {
        key: CoverKey,
        /// `None` when no readable image was found, so a row can stop asking.
        cover: Option<Arc<Cover>>,
    },
}

#[derive(Default)]
struct Folders {
    roots: Roots,
    list: Vec<FolderState>,
}

struct ScanContext {
    store: Store,
    folders: Mutex<Folders>,
    status: Mutex<ScanStatus>,
    #[cfg(test)]
    scan_events: Sender<ScanEvent>,
    library: Mutex<Arc<Library>>,
    replay_gain: Mutex<Arc<GainMap>>,
    cache_dir: PathBuf,
    subscribers: Arc<Mutex<Vec<Sender<LibraryEvent>>>>,
    /// Set once a complete library with songs has been published. Subscribers that join after that
    /// get one `ScanFinished` replay, so a warm start does not lose the only event feeding services.
    ready: AtomicBool,
    rescan_tx: Sender<()>,
    rescan_rx: Receiver<()>,
    watcher: Mutex<Option<FolderWatcher>>,
    /// Tests that drive scans by hand turn this off, so file events cannot start a second scan
    /// behind the test's back after it has already seen the result it waited for.
    watch: bool,
    stop: AtomicBool,
}

enum CoverSource {
    File(PathBuf),
    Album(Vec<PathBuf>),
}

struct CoverJob {
    key: CoverKey,
    size_px: u32,
    /// Higher is newer; workers take the newest job first.
    seq: u64,
    source: CoverSource,
}

/// An LRU of decoded covers. Each entry carries a stamp so old entries in `order` can be skipped.
#[derive(Default)]
struct CoverLru {
    entries: HashMap<CoverCacheKey, (Option<Arc<Cover>>, u64)>,
    order: VecDeque<(CoverCacheKey, u64)>,
    bytes: usize,
    stamp: u64,
}

impl CoverLru {
    fn get(&mut self, key: &CoverCacheKey) -> Option<Option<Arc<Cover>>> {
        let entry = self.entries.get_mut(key)?;
        self.stamp += 1;
        entry.1 = self.stamp;
        self.order.push_back((key.clone(), self.stamp));
        Some(entry.0.clone())
    }

    fn insert(&mut self, key: CoverCacheKey, cover: Option<Arc<Cover>>) {
        if let Some((old, _)) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(cover_bytes(&old));
        }
        self.bytes = self.bytes.saturating_add(cover_bytes(&cover));
        self.stamp += 1;
        let stamp = self.stamp;
        self.entries.insert(key.clone(), (cover, stamp));
        self.order.push_back((key, stamp));
        while self.bytes > COVER_BYTES {
            let Some((oldest, stamp)) = self.order.pop_front() else {
                break;
            };
            if self
                .entries
                .get(&oldest)
                .is_some_and(|(_, current)| *current == stamp)
                && let Some((removed, _)) = self.entries.remove(&oldest)
            {
                self.bytes = self.bytes.saturating_sub(cover_bytes(&removed));
            }
        }
    }
}

fn cover_bytes(cover: &Option<Arc<Cover>>) -> usize {
    cover.as_ref().map_or(0, |cover| cover.pixels.len())
}

struct CoverState {
    pending: Vec<CoverJob>,
    /// One job per key, whether queued or being decoded.
    active: HashMap<CoverCacheKey, u64>,
    cancelled: HashSet<u64>,
    lru: CoverLru,
    next_seq: u64,
}

struct CoverContext {
    state: Mutex<CoverState>,
    ready: Condvar,
    cache: CoverCache,
    subscribers: Arc<Mutex<Vec<Sender<LibraryEvent>>>>,
    stop: AtomicBool,
}

struct Inner {
    scan: Arc<ScanContext>,
    cover: Arc<CoverContext>,
    #[cfg(test)]
    scan_events_rx: Receiver<ScanEvent>,
}

/// Owns the music folders, the published library and the cover loader. Clone it to share one set
/// of background workers; dropping the last clone stops them.
#[derive(Clone)]
pub struct LibraryService(Arc<Inner>);

impl LibraryService {
    /// Starts with an explicit cache folder, for tests and screenshot runs.
    pub fn with_cache_dir(
        store: Store,
        cache_dir: impl Into<PathBuf>,
    ) -> Result<Self, LibraryError> {
        Self::with_cache_and_watcher(store, cache_dir, true)
    }

    fn with_cache_and_watcher(
        store: Store,
        cache_dir: impl Into<PathBuf>,
        watch: bool,
    ) -> Result<Self, LibraryError> {
        let cache_dir = cache_dir.into();
        let subscribers = Arc::new(Mutex::new(Vec::<Sender<LibraryEvent>>::new()));
        let (rescan_tx, rescan_rx) = unbounded();
        #[cfg(test)]
        let (scan_events_tx, scan_events_rx) = unbounded();
        let folders = load_folders(&store)?;
        let scan = Arc::new(ScanContext {
            store,
            folders: Mutex::new(folders),
            status: Mutex::new(ScanStatus::default()),
            #[cfg(test)]
            scan_events: scan_events_tx.clone(),
            library: Mutex::new(Arc::new(Library::default())),
            replay_gain: Mutex::new(Arc::new(GainMap::new())),
            cache_dir: cache_dir.clone(),
            subscribers: Arc::clone(&subscribers),
            ready: AtomicBool::new(false),
            rescan_tx,
            rescan_rx,
            watcher: Mutex::new(None),
            watch,
            stop: AtomicBool::new(false),
        });
        let cover = Arc::new(CoverContext {
            state: Mutex::new(CoverState {
                pending: Vec::new(),
                active: HashMap::new(),
                cancelled: HashSet::new(),
                lru: CoverLru::default(),
                next_seq: 0,
            }),
            ready: Condvar::new(),
            cache: CoverCache::new(cache_dir.join("covers")),
            subscribers,
            stop: AtomicBool::new(false),
        });

        let roots = scan.folders.lock().roots.clone();
        restart_watcher(&scan, &roots);
        let worker = Arc::clone(&scan);
        if let Err(error) = thread::Builder::new()
            .name("attic-library-scan".into())
            .spawn(move || scan_loop(worker))
        {
            log::warn!("cannot start the library scan thread: {error}");
        }
        for _ in 0..COVER_WORKERS {
            let worker = Arc::clone(&cover);
            if let Err(error) = thread::Builder::new()
                .name("attic-library-cover".into())
                .spawn(move || cover_worker(worker))
            {
                log::warn!("cannot start a cover thread: {error}");
            }
        }

        // Kick off the first scan; screens can start before a folder is added.
        let _ = scan.rescan_tx.send(());
        Ok(Self(Arc::new(Inner {
            scan,
            cover,
            #[cfg(test)]
            scan_events_rx,
        })))
    }

    /// A channel that receives every event. Screens drain it each frame. A subscriber that joins
    /// after a published library with songs gets that one finish event replayed immediately; the
    /// scan that loaded the cache may have finished before the app had a channel to listen on.
    pub fn subscribe(&self) -> Receiver<LibraryEvent> {
        let (tx, rx) = unbounded();
        self.0.scan.subscribers.lock().push(tx.clone());
        if self.0.scan.ready.load(Ordering::SeqCst) {
            let _ = tx.send(LibraryEvent::ScanFinished);
        }
        rx
    }

    /// The current library. The old snapshot stays here until a new scan has finished.
    pub fn library(&self) -> Arc<Library> {
        self.0.scan.library.lock().clone()
    }

    /// ReplayGain tags keyed by `relative_path + display_name`, for playback levelling.
    pub fn replay_gain(&self) -> Arc<GainMap> {
        self.0.scan.replay_gain.lock().clone()
    }

    /// The saved folders, with the missing ones marked.
    pub fn folders(&self) -> Vec<FolderState> {
        self.0.scan.folders.lock().list.clone()
    }

    /// The last published scan progress.
    pub fn scan_status(&self) -> ScanStatus {
        self.0.scan.status.lock().clone()
    }

    /// The scan events with their counts, for tests that follow individual scans.
    #[cfg(test)]
    pub(crate) fn scan_events(&self) -> &Receiver<ScanEvent> {
        &self.0.scan_events_rx
    }

    /// Adds a music folder, saves the list and scans it. Overlapping folders are rejected.
    pub fn add_folder(&self, path: &Path) -> Result<(), LibraryError> {
        let mut folders = self.0.scan.folders.lock();
        let mut roots = folders.roots.clone();
        let added = roots.add(path)?.clone();
        let mut list = folders.list.clone();
        list.push(FolderState {
            path: added.path.clone(),
            volume: added.volume.clone(),
            missing: false,
            denied: false,
            songs: 0,
        });
        self.0
            .scan
            .store
            .set_music_folders(&paths_of(&list))
            .map_err(LibraryError::SaveFolders)?;
        folders.roots = roots;
        folders.list = list;
        drop(folders);

        emit(&self.0.scan.subscribers, LibraryEvent::FoldersChanged);
        restart_watcher(&self.0.scan, &self.0.scan.folders.lock().roots);
        self.rescan();
        Ok(())
    }

    /// Removes a music folder from the list and scans the rest. Files and saved data stay on disk.
    pub fn remove_folder(&self, path: &Path) -> Result<(), LibraryError> {
        let mut folders = self.0.scan.folders.lock();
        let mut roots = folders.roots.clone();
        let removed = match roots.remove(path) {
            Ok(root) => Some(root),
            Err(RootsError::NotAdded(_)) => None,
            Err(error) => return Err(error.into()),
        };
        let mut list = folders.list.clone();
        let at = list
            .iter()
            .position(|entry| match &removed {
                Some(root) => entry.path == root.path,
                None => same_path(&entry.path, path),
            })
            .ok_or_else(|| RootsError::NotAdded(absolute(path)))?;
        list.remove(at);
        self.0
            .scan
            .store
            .set_music_folders(&paths_of(&list))
            .map_err(LibraryError::SaveFolders)?;
        folders.roots = roots;
        folders.list = list;
        drop(folders);

        emit(&self.0.scan.subscribers, LibraryEvent::FoldersChanged);
        restart_watcher(&self.0.scan, &self.0.scan.folders.lock().roots);
        self.rescan();
        Ok(())
    }

    /// Asks for one scan. Requests made while a scan runs are merged into one more scan.
    pub fn rescan(&self) {
        let _ = self.0.scan.rescan_tx.send(());
    }

    /// True when a music folder could not be watched and needs a scan on window focus.
    pub fn needs_focus_rescan(&self) -> bool {
        self.0
            .scan
            .watcher
            .lock()
            .as_ref()
            .is_some_and(|watcher| !watcher.unwatched().is_empty())
    }

    /// Queues a cover decode. The result arrives as [`LibraryEvent::CoverReady`] and can then be
    /// read with [`LibraryService::cover`] without blocking.
    pub fn request_cover(&self, key: CoverKey, size_px: u32) {
        let size = size_px.max(1);
        let Some(source) = self.resolve_source(&key) else {
            return;
        };
        let mut state = self.0.cover.state.lock();
        let cache_key = (key.clone(), size);
        let seq = next_seq(&mut state.next_seq);
        if let Some(job) = state
            .pending
            .iter_mut()
            .find(|job| job.key == key && job.size_px == size)
        {
            job.seq = seq;
            self.0.cover.ready.notify_one();
            return;
        }
        if state.active.contains_key(&cache_key) || state.lru.get(&cache_key).is_some() {
            return;
        }
        state.active.insert(cache_key, seq);
        state.pending.push(CoverJob {
            key,
            size_px: size,
            seq,
            source,
        });
        drop(state);
        self.0.cover.ready.notify_one();
    }

    /// A decoded cover, if one is cached. Cheap enough to call on every frame.
    pub fn cover(&self, key: &CoverKey, size_px: u32) -> Option<Arc<Cover>> {
        self.0
            .cover
            .state
            .lock()
            .lru
            .get(&(key.clone(), size_px.max(1)))
            .flatten()
    }

    /// Decodes a cover on the calling thread, without waiting for a [`LibraryEvent::CoverReady`].
    /// The share image renders offscreen and cannot ask a frame to wait for a queued decode.
    pub fn cover_now(&self, key: &CoverKey, size_px: u32) -> Option<Arc<Cover>> {
        let source = self.resolve_source(key)?;
        let job = CoverJob {
            key: key.clone(),
            size_px: size_px.max(1),
            seq: 0,
            source,
        };
        decode_cover(&self.0.cover.cache, &job)
    }

    fn resolve_source(&self, key: &CoverKey) -> Option<CoverSource> {
        match key {
            CoverKey::Path(path) => Some(CoverSource::File(path.clone())),
            CoverKey::Track(track_key) => self
                .0
                .scan
                .library
                .lock()
                .track(track_key)
                .map(|track| CoverSource::File(track.path.clone())),
            CoverKey::Album(album_key) => {
                self.0.scan.library.lock().album(album_key).map(|album| {
                    CoverSource::Album(
                        album
                            .tracks
                            .iter()
                            .map(|track| track.path.clone())
                            .collect(),
                    )
                })
            }
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.scan.stop.store(true, Ordering::Relaxed);
        let _ = self.scan.rescan_tx.send(());
        self.cover.stop.store(true, Ordering::Relaxed);
        self.cover.ready.notify_all();
    }
}

fn emit(subscribers: &Mutex<Vec<Sender<LibraryEvent>>>, event: LibraryEvent) {
    subscribers
        .lock()
        .retain(|tx| tx.send(event.clone()).is_ok());
}

fn publish_status(ctx: &ScanContext, status: ScanStatus) {
    *ctx.status.lock() = status.clone();
    #[cfg(test)]
    let _ = ctx.scan_events.send(ScanEvent::Progress(status));
    emit(&ctx.subscribers, LibraryEvent::ScanProgress);
}

fn paths_of(list: &[FolderState]) -> Vec<PathBuf> {
    list.iter().map(|entry| entry.path.clone()).collect()
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn same_path(left: &Path, right: &Path) -> bool {
    fn resolved(path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| absolute(path))
    }
    resolved(left) == resolved(right)
}

fn load_folders(store: &Store) -> Result<Folders, LibraryError> {
    let saved = store.music_folders().map_err(LibraryError::ReadFolders)?;
    let mut roots = Roots::new();
    let mut list = Vec::with_capacity(saved.len());
    for path in saved {
        match roots.add(&path) {
            Ok(root) => list.push(FolderState {
                path: root.path.clone(),
                volume: root.volume.clone(),
                missing: false,
                denied: false,
                songs: 0,
            }),
            Err(error) => {
                log::warn!("music folder {} is not reachable: {error}", path.display());
                list.push(FolderState {
                    path: absolute(&path),
                    volume: String::new(),
                    missing: true,
                    denied: false,
                    songs: 0,
                });
            }
        }
    }
    Ok(Folders { roots, list })
}

fn restart_watcher(ctx: &ScanContext, roots: &Roots) {
    if !ctx.watch {
        return;
    }
    let watcher = FolderWatcher::start(roots, ctx.rescan_tx.clone());
    match watcher {
        Ok(watcher) => *ctx.watcher.lock() = Some(watcher),
        Err(error) => {
            log::warn!("cannot watch music folders: {error}");
            *ctx.watcher.lock() = None;
        }
    }
}

/// Blocks for one request, then drops every request queued behind it. One more scan follows the
/// running one, however many times the menu or watcher asked.
fn take_one_rescan(rx: &Receiver<()>) -> bool {
    if rx.recv().is_err() {
        return false;
    }
    while rx.try_recv().is_ok() {}
    true
}

fn scan_loop(ctx: Arc<ScanContext>) {
    while !ctx.stop.load(Ordering::Relaxed) && take_one_rescan(&ctx.rescan_rx) {
        if ctx.stop.load(Ordering::Relaxed) {
            break;
        }
        run_scan(&ctx);
    }
}

/// Re-adds folders that came back and drops roots whose folder went away, then returns a snapshot
/// for the scan to walk.
fn sync_roots(ctx: &ScanContext) -> (Roots, usize, usize) {
    let mut folders = ctx.folders.lock();
    let total = folders.list.len();
    let mut reachable = 0;
    let mut changed = false;
    let saved: Vec<PathBuf> = folders
        .list
        .iter()
        .map(|entry| entry.path.clone())
        .collect();
    let mut recovered = Vec::new();
    for (at, path) in saved.iter().enumerate() {
        if !folders.list[at].missing {
            continue;
        }
        if let Ok(root) = folders.roots.add(path) {
            recovered.push((at, root.volume.clone()));
        }
    }
    for (at, volume) in recovered {
        folders.list[at].volume = volume;
        folders.list[at].missing = false;
        changed = true;
    }
    for entry in &folders.list {
        if !entry.missing {
            reachable += 1;
        }
    }
    let gone: Vec<PathBuf> = folders
        .roots
        .list()
        .iter()
        .filter(|root| !root.path.is_dir())
        .map(|root| root.path.clone())
        .collect();
    for path in gone {
        let _ = folders.roots.remove(&path);
        if let Some(entry) = folders.list.iter_mut().find(|entry| entry.path == path) {
            entry.missing = true;
            entry.denied = false;
            entry.volume.clear();
            entry.songs = 0;
            reachable -= 1;
            changed = true;
        }
    }
    let roots = folders.roots.clone();
    drop(folders);
    if changed {
        emit(&ctx.subscribers, LibraryEvent::FoldersChanged);
        restart_watcher(ctx, &roots);
    }
    (roots, reachable, total)
}

fn run_scan(ctx: &ScanContext) {
    let (roots, folders_done, folders_total) = sync_roots(ctx);
    let old_keys: HashSet<String> = ctx
        .library
        .lock()
        .tracks
        .iter()
        .map(|track| track.key.clone())
        .collect();
    let mut status = ScanStatus {
        phase: ScanPhase::Listing,
        folders_done,
        folders_total,
        running: true,
        ..ScanStatus::default()
    };
    publish_status(ctx, status.clone());
    emit(&ctx.subscribers, LibraryEvent::ScanStarted);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        scan::scan(&roots, &ctx.cache_dir, |progress: ScanProgress| {
            status.files_seen = progress.files_seen;
            status.tags_read = progress.tags_read;
            status.phase = if progress.tags_read > 0 {
                ScanPhase::ReadingTags
            } else {
                ScanPhase::Listing
            };
            status.fraction = fraction(&status);
            publish_status(ctx, status.clone());
        })
    }));
    let result = match result {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => {
            fail(ctx, status, error.to_string());
            return;
        }
        Err(_) => {
            fail(ctx, status, "the file scanner stopped unexpectedly".into());
            return;
        }
    };

    status.phase = ScanPhase::Building;
    status.fraction = Some(1.0);
    publish_status(ctx, status.clone());

    let library = Arc::new(library_builder::build(&result.tracks, None));
    let new_keys: HashSet<&str> = library
        .tracks
        .iter()
        .map(|track| track.key.as_str())
        .collect();
    let added = new_keys
        .iter()
        .filter(|key| !old_keys.contains(**key))
        .count();
    let removed = old_keys
        .iter()
        .filter(|key| !new_keys.contains(key.as_str()))
        .count();

    let refused: HashSet<&Path> = result
        .denied
        .iter()
        .map(|folder| folder.path.as_path())
        .collect();
    let mut folders = ctx.folders.lock();
    for entry in folders.list.iter_mut() {
        entry.denied = refused.contains(entry.path.as_path());
        entry.songs = library
            .tracks
            .iter()
            .filter(|track| track.path.starts_with(&entry.path))
            .count();
    }
    drop(folders);

    let has_songs = !library.tracks.is_empty();
    *ctx.library.lock() = library;
    *ctx.replay_gain.lock() = Arc::new(result.replay_gain);
    status.phase = ScanPhase::Done;
    status.folders_done = folders_total;
    status.songs_added = added;
    status.songs_removed = removed;
    status.running = false;
    status.done = true;
    status.last_scan_at = Some(jiff::Timestamp::now().as_millisecond());
    publish_status(ctx, status);
    #[cfg(test)]
    let _ = ctx.scan_events.send(ScanEvent::Finished { added, removed });
    // Set before emitting: a subscriber that joins after this point replays the event itself,
    // while one that joined earlier is still in the list and receives the real emission. An empty
    // scan has nothing to hand over and must not replay over a launch that is still adding folders.
    ctx.ready.store(has_songs, Ordering::SeqCst);
    emit(&ctx.subscribers, LibraryEvent::ScanFinished);
    emit(&ctx.subscribers, LibraryEvent::FoldersChanged);
}

fn fail(ctx: &ScanContext, status: ScanStatus, reason: String) {
    log::warn!("library scan failed: {reason}");
    let mut status = status;
    status.phase = ScanPhase::Done;
    status.running = false;
    status.done = true;
    status.fraction = Some(1.0);
    publish_status(ctx, status);
    #[cfg(test)]
    let _ = ctx.scan_events.send(ScanEvent::Failed(reason.clone()));
    emit(&ctx.subscribers, LibraryEvent::ScanFailed);
}

fn fraction(status: &ScanStatus) -> Option<f32> {
    if status.files_seen == 0 {
        return None;
    }
    Some((status.tags_read as f32 / status.files_seen as f32).clamp(0.0, 1.0))
}

fn next_seq(seq: &mut u64) -> u64 {
    *seq = seq.wrapping_add(1);
    *seq
}

fn take_newest(pending: &mut Vec<CoverJob>) -> Option<CoverJob> {
    let at = pending
        .iter()
        .enumerate()
        .max_by_key(|(_, job)| job.seq)
        .map(|(at, _)| at)?;
    Some(pending.remove(at))
}

fn cover_worker(ctx: Arc<CoverContext>) {
    loop {
        let job = {
            let mut state = ctx.state.lock();
            loop {
                if ctx.stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(job) = take_newest(&mut state.pending) {
                    break job;
                }
                ctx.ready.wait(&mut state);
            }
        };
        let cover = decode_cover(&ctx.cache, &job);
        let mut state = ctx.state.lock();
        let cache_key = (job.key.clone(), job.size_px);
        if state
            .active
            .get(&cache_key)
            .is_some_and(|seq| *seq == job.seq)
        {
            state.active.remove(&cache_key);
        }
        state.lru.insert(cache_key, cover.clone());
        let cancelled = state.cancelled.remove(&job.seq);
        drop(state);
        if !cancelled {
            emit(
                &ctx.subscribers,
                LibraryEvent::CoverReady {
                    key: job.key,
                    cover,
                },
            );
        }
    }
}

fn decode_cover(cache: &CoverCache, job: &CoverJob) -> Option<Arc<Cover>> {
    let result = match &job.source {
        CoverSource::File(path) => cache.cover(path, modified_sec(path), job.size_px),
        CoverSource::Album(paths) => {
            let tracks: Vec<RawTrack> = paths.iter().map(|path| raw_track_for(path)).collect();
            cache.album_cover(&tracks, job.size_px)
        }
    };
    match result {
        Ok(cover) => cover.map(Arc::new),
        Err(error) => {
            log::warn!("cannot read a cover: {error}");
            None
        }
    }
}

fn raw_track_for(path: &Path) -> RawTrack {
    let metadata = fs::metadata(path).ok();
    let modified = metadata
        .as_ref()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|time| {
            time.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|age| age.as_secs() as i64)
        })
        .unwrap_or(0);
    let size_bytes = metadata.map_or(0, |metadata| metadata.len());
    RawTrack {
        media_id: 0,
        display_name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        relative_path: String::new(),
        title: None,
        artist: None,
        album: None,
        cd_track_number: None,
        duration_ms: 0,
        year: None,
        date_added_sec: modified,
        volume: RawTrack::PRIMARY_VOLUME.to_string(),
        album_artist: None,
        composer: None,
        genre: None,
        path: path.to_path_buf(),
        modified_sec: modified,
        size_bytes,
    }
}

fn modified_sec(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|time| {
            time.duration_since(std::time::UNIX_EPOCH)
                .ok()
                .map(|age| age.as_secs() as i64)
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    use attic_core::records::Liked;
    use attic_library::roots::RootsError;

    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("attic-library-service-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("a temporary folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fixtures(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../attic-library/tests/fixtures")
            .join(name)
    }

    fn artwork_fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../attic-library/tests/artwork_lyrics/fixtures")
            .join(name)
    }

    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("the target folder");
        for entry in fs::read_dir(from).expect("the fixture folder") {
            let entry = entry.expect("a fixture entry");
            let target = to.join(entry.file_name());
            if entry.file_type().expect("the entry type").is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).expect("a copied fixture");
            }
        }
    }

    fn test_service(root: &TestDir) -> LibraryService {
        let store = Store::open(&root.path().join("attic.sqlite")).expect("a store");
        LibraryService::with_cache_and_watcher(store, root.path().join("cache"), false)
            .expect("a service")
    }

    /// Drains events until a snapshot says the work is done, so tests do not rely on a delay.
    fn wait_until(rx: &Receiver<LibraryEvent>, mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !ready() {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for the library");
            let _ = rx.recv_timeout(left.min(Duration::from_millis(100)));
        }
    }

    fn wait_event<T>(rx: &Receiver<T>, mut matches: impl FnMut(&T) -> bool) -> T {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for an event");
            let event = rx.recv_timeout(left).expect("an event");
            if matches(&event) {
                return event;
            }
        }
    }

    /// Wait for a scan's finished event, skipping the startup scan when it finishes first.
    /// Returns the status of that scan, carried by its last `ScanProgress`. A request made while a
    /// scan runs starts one more scan after it, so the live status can already be `done = false`
    /// when the event is read.
    fn wait_for_scan(
        service: &LibraryService,
        _rx: &Receiver<LibraryEvent>,
        mut accept: impl FnMut(usize, usize) -> bool,
    ) -> ScanStatus {
        let events = service.scan_events();
        let mut status = ScanStatus::default();
        loop {
            let event = wait_event(events, |event| {
                matches!(
                    event,
                    ScanEvent::Progress(_) | ScanEvent::Finished { .. } | ScanEvent::Failed(_)
                )
            });
            match event {
                ScanEvent::Progress(progress) => status = progress,
                ScanEvent::Finished { added, removed } if accept(added, removed) => return status,
                ScanEvent::Finished { .. } => continue,
                ScanEvent::Failed(reason) => panic!("the scan failed: {reason}"),
            }
        }
    }

    #[test]
    fn a_subscriber_joining_after_a_scan_gets_its_finish_event_replayed() {
        let root = TestDir::new();
        let service = test_service(&root);
        let first = service.subscribe();
        let music = root.path().join("Music");
        copy_dir(&fixtures("Music/Artist/Album"), &music.join("Artist/Album"));
        service.add_folder(&music).expect("the folder is added");
        wait_event(&first, |event| {
            matches!(event, LibraryEvent::ScanFinished) && service.library().tracks.len() == 6
        });
        thread::sleep(Duration::from_millis(50));

        let late = service.subscribe();
        assert!(matches!(late.try_recv(), Ok(LibraryEvent::ScanFinished)));
        assert!(late.try_recv().is_err());
    }

    #[test]
    fn adding_a_folder_builds_the_library_and_publishes_gain() {
        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();
        let music = root.path().join("Music");
        copy_dir(&fixtures("Music/Artist/Album"), &music.join("Artist/Album"));

        service.add_folder(&music).expect("the folder is added");
        let status = wait_for_scan(&service, &events, |added, _| added == 6);

        let library = service.library();
        assert_eq!(library.tracks.len(), 6);
        assert_eq!(library.folders.len(), 1);
        assert_eq!(service.folders()[0].songs, 6);
        assert_eq!(
            service.replay_gain()["Music/Artist/Album/01 Sine.mp3"].track_gain_db,
            Some(-6.48)
        );
        assert!(status.done);
    }

    #[test]
    #[cfg(unix)]
    fn a_folder_refused_by_the_system_is_marked_denied() {
        use std::os::unix::fs::PermissionsExt;

        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();
        let denied = root.path().join("Denied");
        fs::create_dir(&denied).expect("the folder");
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("no access");
        assert!(
            fs::read_dir(&denied).is_err(),
            "the folder must be unreadable"
        );

        service.add_folder(&denied).expect("add the folder");
        wait_until(&events, || {
            service
                .folders()
                .first()
                .is_some_and(|folder| folder.denied)
        });
        assert!(service.folders()[0].denied);
        assert!(!service.folders()[0].missing);
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).expect("restore access");
    }

    #[test]
    fn an_overlapping_folder_is_rejected_without_changing_the_list() {
        let root = TestDir::new();
        let service = test_service(&root);
        let music = root.path().join("Music");
        let child = music.join("Artist");
        fs::create_dir_all(&child).expect("the child folder");

        service.add_folder(&music).expect("the first folder");
        let error = service
            .add_folder(&child)
            .expect_err("the overlap is rejected");
        assert!(matches!(
            error,
            LibraryError::Roots(RootsError::InsideExisting(_, _))
        ));
        assert!(matches!(
            service.add_folder(&music),
            Err(LibraryError::Roots(RootsError::Duplicate(_)))
        ));
        assert_eq!(service.folders().len(), 1);
    }

    #[test]
    fn removing_a_folder_takes_its_songs_out_of_the_library() {
        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();
        let music = root.path().join("Music");
        copy_dir(&fixtures("Music/Artist/Album"), &music.join("Artist/Album"));

        service.add_folder(&music).expect("the folder is added");
        wait_for_scan(&service, &events, |added, _| added == 6);
        service
            .remove_folder(&music)
            .expect("the folder is removed");
        wait_for_scan(&service, &events, |_, removed| removed == 6);

        assert!(service.folders().is_empty());
        assert!(service.library().tracks.is_empty());
    }

    #[test]
    fn a_rescan_picks_up_a_file_added_later() {
        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();
        let music = root.path().join("Music");
        fs::create_dir_all(&music).expect("the music folder");
        service.add_folder(&music).expect("the folder is added");
        wait_for_scan(&service, &events, |_, _| true);

        fs::copy(
            fixtures("Music/Artist/Album/01 Sine.mp3"),
            music.join("01 Sine.mp3"),
        )
        .expect("a new song");
        service.rescan();
        wait_for_scan(&service, &events, |added, _| added == 1);
        assert_eq!(service.library().tracks[0].key, "Music/01 Sine.mp3");
    }

    #[test]
    fn rescan_requests_are_coalesced_into_one_more() {
        let (tx, rx) = unbounded();
        for _ in 0..6 {
            tx.send(()).expect("the request is queued");
        }
        assert!(take_one_rescan(&rx));

        // The worker has taken one request; the other five are gone.
        let (probe_tx, probe_rx) = unbounded::<()>();
        drop(probe_tx);
        assert!(probe_rx.try_recv().is_err());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_rescan_requested_during_a_scan_runs_after_it() {
        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();

        service.rescan();
        wait_event(&events, |event| matches!(event, LibraryEvent::ScanStarted));
        service.rescan();

        let first = wait_for_scan(&service, &events, |_, _| true);
        assert!(first.done);
        wait_event(&events, |event| matches!(event, LibraryEvent::ScanStarted));
        let second = wait_for_scan(&service, &events, |_, _| true);
        assert!(second.done);
    }

    #[test]
    fn a_cover_is_decoded_once_and_cached() {
        let root = TestDir::new();
        let service = test_service(&root);
        let events = service.subscribe();
        let music = root.path().join("Music");
        fs::create_dir_all(&music).expect("the music folder");
        let song = music.join("Song.mp3");
        fs::copy(artwork_fixture("mp3_cover.mp3"), &song).expect("a song with a cover");
        service.add_folder(&music).expect("the folder is added");
        wait_for_scan(&service, &events, |added, _| added == 1);

        let by_path = CoverKey::Path(song.clone());
        service.request_cover(by_path.clone(), 64);
        wait_event(
            &events,
            |event| matches!(event, LibraryEvent::CoverReady { key, cover: Some(_) } if *key == by_path),
        );
        let cover = service.cover(&by_path, 64).expect("a cached cover");
        assert_eq!(cover.width, 64);
        assert_eq!(
            cover.pixels.len(),
            cover.width as usize * cover.height as usize * 4
        );

        while events.try_recv().is_ok() {}
        service.request_cover(by_path.clone(), 64);
        assert!(
            events.recv_timeout(Duration::from_millis(200)).is_err(),
            "a cached cover is not decoded again"
        );

        let key = service.library().tracks[0].key.clone();
        let by_key = CoverKey::Track(key);
        service.request_cover(by_key.clone(), 48);
        wait_event(
            &events,
            |event| matches!(event, LibraryEvent::CoverReady { key, cover: Some(_) } if *key == by_key),
        );
        assert!(service.cover(&by_key, 48).is_some());
    }

    #[test]
    fn a_missing_folder_leaves_the_other_songs_and_saved_data_alone() {
        let root = TestDir::new();
        let store = Store::open(&root.path().join("attic.sqlite")).expect("a store");
        let service = LibraryService::with_cache_dir(store.clone(), root.path().join("cache"))
            .expect("a service");
        let events = service.subscribe();
        let music = root.path().join("Music");
        let other = root.path().join("Other");
        copy_dir(&fixtures("Music/Artist/Album"), &music.join("Artist/Album"));
        fs::create_dir_all(&other).expect("the second folder");
        fs::copy(
            fixtures("Music/Artist/Album/02 Sine.m4a"),
            other.join("02 Sine.m4a"),
        )
        .expect("a song in the second folder");

        service.add_folder(&music).expect("the first folder");
        service.add_folder(&other).expect("the second folder");
        wait_until(&events, || service.library().tracks.len() == 7);
        let missing_key = service.library().tracks[0].key.clone();
        store
            .like(&Liked {
                track_key: missing_key.clone(),
                liked_at: 1,
            })
            .expect("saved user data");

        let other_path = dunce::canonicalize(&other).expect("the folder is there");
        fs::remove_dir_all(&other).expect("the folder goes away");
        service.rescan();
        wait_until(&events, || {
            service.folders().iter().any(|folder| folder.missing)
                && service.library().tracks.len() == 6
        });

        assert!(
            service
                .folders()
                .iter()
                .any(|folder| folder.path == other_path && folder.missing)
        );
        assert!(
            service
                .library()
                .tracks
                .iter()
                .all(|track| !track.key.contains("Other"))
        );
        assert!(store.liked_keys().expect("likes").contains(&missing_key));

        fs::create_dir_all(&other).expect("the drive is back");
        fs::copy(
            fixtures("Music/Artist/Album/02 Sine.m4a"),
            other.join("02 Sine.m4a"),
        )
        .expect("the song is back");
        service.rescan();
        wait_until(&events, || {
            service.library().tracks.len() == 7
                && !service.folders().iter().any(|folder| folder.missing)
        });
        assert!(
            service
                .folders()
                .iter()
                .any(|folder| folder.path == other_path && !folder.missing)
        );
        assert!(store.liked_keys().expect("likes").contains(&missing_key));
    }
}
