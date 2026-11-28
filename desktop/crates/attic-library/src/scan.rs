//! Port of data/LibraryRepository.kt: walks the added folders instead of querying MediaStore and
//! builds the same `RawTrack` shape, with an on-disk cache so a rescan only reads changed files.
//!
//! The app filters `IS_MUSIC != 0` and the other MediaStore labels in `LibraryScope.isSong`. There
//! is no duration floor in that code, so desktop keeps short files too. MediaStore sets its
//! ringtone, alarm, podcast, recording and voice-note labels from where a file lives; with no
//! MediaStore to read, desktop uses the folder names from `LibraryScope` at any depth instead.

use std::collections::HashMap;
use std::fs;
#[cfg(target_os = "windows")]
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use attic_core::RawTrack;
use attic_core::library_key;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use walkdir::{DirEntry, WalkDir};

use crate::AUDIO_EXTENSIONS;
use crate::roots::Roots;
use crate::tags::{self, FileTags, ReplayGainTags};

const CACHE_VERSION: u32 = 1;
const CACHE_FILE: &str = "tracks.json";

/// Folders MediaStore labels as something other than music. The app checks those labels rather
/// than paths; on desktop there is no label, so the folder name stands in for it.
const EXCLUDED_FOLDERS: &[&str] = &[
    "ringtones",
    "notifications",
    "alarms",
    "podcasts",
    "audiobooks",
    "recordings",
    "whatsapp voice notes",
    "whatsapp business voice notes",
    "call recordings",
    "voice recorder",
    "sound recorder",
    "sound_recorder",
];
const TELEGRAM_AUDIO: &str = "telegram audio";
const VOICE_EXTENSIONS: &[&str] = &["ogg", "oga", "opus"];
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x4_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;

/// The Windows attributes that decide whether an entry is scanned and whether tags may be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FileAttributes {
    pub hidden_or_system: bool,
    /// OneDrive's online-only files: opening or reading them would download the whole song.
    pub online_only: bool,
}

/// Reads the attribute bits without touching the filesystem, so the rules can be tested anywhere.
pub fn attributes_of(bits: u32) -> FileAttributes {
    FileAttributes {
        hidden_or_system: bits & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0,
        online_only: bits & (FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0,
    }
}

/// Names that stand for hidden or system folders even where the filesystem has no such attribute.
pub fn skipped_by_name(name: &str) -> bool {
    name.starts_with('.')
        || name.eq_ignore_ascii_case("$RECYCLE.BIN")
        || name.eq_ignore_ascii_case("System Volume Information")
}

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("cannot create cache directory {0}: {1}")]
    CacheDir(PathBuf, #[source] std::io::Error),
    #[error("cannot read cache {0}: {1}")]
    ReadCache(PathBuf, #[source] std::io::Error),
    #[error("cannot parse cache {0}: {1}")]
    ParseCache(PathBuf, #[source] serde_json::Error),
    #[error("cannot encode scan cache: {0}")]
    EncodeCache(#[from] serde_json::Error),
    #[error("cannot save cache {0}: {1}")]
    SaveCache(PathBuf, #[source] std::io::Error),
}

/// How far a scan has got: audio files found and files whose tags have been read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScanProgress {
    pub files_seen: usize,
    pub tags_read: usize,
}

/// What a scan did, for callers that want to show how much work a rescan saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScanStats {
    pub files_seen: usize,
    pub tags_read: usize,
    pub skipped: usize,
}

/// A music folder the walk could not list because the system refused access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionDenied {
    pub path: PathBuf,
}

impl PermissionDenied {
    /// The added folder an unreadable walk entry belongs to, when the reason is refused access.
    pub fn of_entry(error: &walkdir::Error, root: &Path) -> Option<Self> {
        let denied = error.io_error()?.kind() == std::io::ErrorKind::PermissionDenied;
        denied.then(|| Self {
            path: root.to_path_buf(),
        })
    }
}

/// The tracks found in one scan and their ReplayGain tags, keyed by `relative_path + display_name`.
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub tracks: Vec<RawTrack>,
    pub replay_gain: HashMap<String, ReplayGainTags>,
    pub stats: ScanStats,
    /// Folders the system refused to list, so the app can offer its privacy settings.
    pub denied: Vec<PermissionDenied>,
}

/// Scans every added folder, reading tags in parallel and reusing the cache for unchanged files.
/// `on_progress` runs on the calling thread; it can be used to update a progress indicator.
pub fn scan(
    roots: &Roots,
    cache_dir: &Path,
    mut on_progress: impl FnMut(ScanProgress),
) -> Result<ScanResult, ScanError> {
    let cache = load_cache(cache_dir)?;
    let (candidates, denied) = find_files(roots, &mut on_progress);
    let (stats, resolved) = read_tags(candidates, &cache, &mut on_progress);

    let mut tracks = Vec::with_capacity(resolved.len());
    let mut replay_gain = HashMap::new();
    let mut entries = HashMap::new();
    for (candidate, (file_tags, gain)) in resolved {
        let media_id = tracks.len() as i64;
        let track = build_track(&candidate, &file_tags, media_id);
        let key = format!("{}{}", track.relative_path, track.display_name);
        if !gain.is_empty() {
            replay_gain.insert(key, gain.clone());
        }
        if candidate.online_only {
            // Do not cache a placeholder: the next scan must try the file again once it is local.
            tracks.push(track);
            continue;
        }
        entries.insert(
            candidate.path.clone(),
            CachedFile {
                modified_sec: candidate.modified_sec,
                size_bytes: candidate.size_bytes,
                track: CachedTrack::from(&track),
                replay_gain: gain,
            },
        );
        tracks.push(track);
    }

    if let Err(e) = save_cache(cache_dir, &entries) {
        log::warn!("cannot save scan cache: {e}");
    }
    Ok(ScanResult {
        tracks,
        replay_gain,
        stats,
        denied,
    })
}

/// Scans without a progress callback.
pub fn scan_silent(roots: &Roots, cache_dir: &Path) -> Result<ScanResult, ScanError> {
    scan(roots, cache_dir, |_| {})
}

/// A file the scan will turn into a track.
#[derive(Debug, Clone)]
struct Candidate {
    path: PathBuf,
    display_name: String,
    relative_path: String,
    volume: String,
    modified_sec: i64,
    size_bytes: u64,
    date_added_sec: i64,
    /// Keep the row by name, but never open the file to read its tags.
    online_only: bool,
}

/// Walks the roots, pruning hidden and excluded folders and keeping playable files. Refused folders
/// come back beside the candidates, so one unreadable folder does not hide the rest of the library.
fn find_files(
    roots: &Roots,
    on_progress: &mut impl FnMut(ScanProgress),
) -> (Vec<Candidate>, Vec<PermissionDenied>) {
    let mut candidates = Vec::new();
    let mut denied: Vec<PermissionDenied> = Vec::new();
    let mut files_seen = 0usize;
    for root in roots.list() {
        if !root.path.is_dir() {
            log::warn!("skipping missing music folder {}", root.path.display());
            continue;
        }
        // One device-id comparison per folder, not one per song. A folder below a mount shares its
        // parent's device, so its own name stays in the key.
        let mount = library_key::is_mount_point(&root.path);
        // Walkdir detects symlink loops, and entry.path() keeps the link's own name so the key
        // follows the folder the user sees under the root.
        for entry in WalkDir::new(&root.path)
            .follow_links(true)
            .into_iter()
            .filter_entry(include_entry)
        {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    if let Some(reason) = PermissionDenied::of_entry(&error, &root.path)
                        && !denied.contains(&reason)
                    {
                        denied.push(reason);
                    }
                    log::warn!("skipping unreadable folder entry: {error}");
                    continue;
                }
            };
            if entry.depth() == 0 || !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            let extension = extension(&name);
            if !AUDIO_EXTENSIONS.contains(&extension.as_str()) {
                continue;
            }
            let relative = library_key::relative_path_with(&root.path, entry.path(), mount);
            if is_excluded_file(&relative, &extension) {
                continue;
            }
            files_seen += 1;
            on_progress(ScanProgress {
                files_seen,
                tags_read: 0,
            });

            let metadata = match fs::metadata(entry.path()) {
                Ok(metadata) => metadata,
                Err(e) => {
                    log::warn!("skipping {}: {e}", entry.path().display());
                    continue;
                }
            };
            let modified = match metadata.modified() {
                Ok(modified) => modified,
                Err(e) => {
                    log::warn!("skipping {}: {e}", entry.path().display());
                    continue;
                }
            };
            #[cfg(target_os = "windows")]
            let online_only = attributes_of(metadata.file_attributes()).online_only;
            #[cfg(not(target_os = "windows"))]
            let online_only = false;
            candidates.push(Candidate {
                path: entry.path().to_path_buf(),
                display_name: name.into_owned(),
                relative_path: relative,
                volume: root.volume.clone(),
                modified_sec: seconds(modified),
                size_bytes: metadata.len(),
                date_added_sec: metadata.created().map(seconds).unwrap_or(seconds(modified)),
                online_only,
            });
        }
    }
    candidates.sort_by(|a, b| a.path.cmp(&b.path));
    (candidates, denied)
}

type ResolvedFiles = Vec<(Candidate, (FileTags, ReplayGainTags))>;

/// Reads tags for new and changed files on a bounded set of threads.
fn read_tags(
    candidates: Vec<Candidate>,
    cache: &Cache,
    on_progress: &mut impl FnMut(ScanProgress),
) -> (ScanStats, ResolvedFiles) {
    let mut stats = ScanStats {
        files_seen: candidates.len(),
        ..ScanStats::default()
    };
    let jobs: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            !candidate.online_only
                && cache.entries.get(&candidate.path).is_none_or(|entry| {
                    entry.modified_sec != candidate.modified_sec
                        || entry.size_bytes != candidate.size_bytes
                })
        })
        .map(|(index, _)| index)
        .collect();

    let shared = Arc::new(candidates);
    let mut results: Vec<Option<Result<FileTags, tags::TagError>>> =
        (0..shared.len()).map(|_| None).collect();
    if !jobs.is_empty() {
        let jobs = Arc::new(jobs);
        let next = Arc::new(AtomicUsize::new(0));
        let workers = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(jobs.len())
            .max(1);
        let (tx, rx) = mpsc::channel();
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let jobs = Arc::clone(&jobs);
            let candidates = Arc::clone(&shared);
            let next = Arc::clone(&next);
            let tx = tx.clone();
            handles.push(thread::spawn(move || {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    if at >= jobs.len() {
                        break;
                    }
                    let index = jobs[at];
                    let result =
                        match std::panic::catch_unwind(|| tags::read_file(&candidates[index].path))
                        {
                            Ok(result) => Some(result),
                            Err(_) => {
                                log::warn!(
                                    "skipping {}: the tag reader panicked",
                                    candidates[index].path.display()
                                );
                                None
                            }
                        };
                    if tx.send((index, result)).is_err() {
                        break;
                    }
                }
            }));
        }
        drop(tx);
        for (index, result) in rx {
            match &result {
                Some(Ok(_)) => {
                    stats.tags_read += 1;
                    on_progress(ScanProgress {
                        files_seen: stats.files_seen,
                        tags_read: stats.tags_read,
                    });
                }
                Some(Err(e)) => {
                    stats.skipped += 1;
                    log::warn!("skipping {}: {e}", shared[index].path.display());
                }
                None => stats.skipped += 1,
            }
            results[index] = result;
        }
        for handle in handles {
            let _ = handle.join();
        }
    }

    // The workers have exited, so this is the last reference to the candidate list.
    let candidates = Arc::try_unwrap(shared).unwrap_or_else(|arc| (*arc).clone());
    let mut resolved = Vec::with_capacity(candidates.len());
    for (index, candidate) in candidates.into_iter().enumerate() {
        let from_cache = cache.entries.get(&candidate.path).filter(|entry| {
            entry.modified_sec == candidate.modified_sec && entry.size_bytes == candidate.size_bytes
        });
        let value = if candidate.online_only {
            // The file is a placeholder in the cloud. Show its name, with no tags or duration,
            // until it is local and a later scan can read it.
            (FileTags::default(), ReplayGainTags::default())
        } else if let Some(entry) = from_cache {
            (entry.track.tags(), entry.replay_gain.clone())
        } else if let Some(Ok(file_tags)) = results[index].take() {
            let gain = file_tags.replay_gain.clone();
            (file_tags, gain)
        } else {
            stats.skipped += 1;
            continue;
        };
        resolved.push((candidate, value));
    }
    (stats, resolved)
}

fn build_track(candidate: &Candidate, tags: &FileTags, media_id: i64) -> RawTrack {
    RawTrack {
        media_id,
        display_name: candidate.display_name.clone(),
        relative_path: candidate.relative_path.clone(),
        title: tags.title.clone(),
        artist: tags.artist.clone(),
        album: tags.album.clone(),
        cd_track_number: tags.cd_track_number.clone(),
        duration_ms: tags.duration_ms,
        year: tags.year,
        date_added_sec: candidate.date_added_sec,
        volume: candidate.volume.clone(),
        album_artist: tags.album_artist.clone(),
        composer: tags.composer.clone(),
        genre: tags.genre.clone(),
        path: candidate.path.clone(),
        modified_sec: candidate.modified_sec,
        size_bytes: candidate.size_bytes,
    }
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn include_entry(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if skipped_by_name(&name) {
        return false;
    }
    #[cfg(target_os = "windows")]
    if let Ok(metadata) = entry.metadata()
        && attributes_of(metadata.file_attributes()).hidden_or_system
    {
        return false;
    }
    !(entry.file_type().is_dir() && is_excluded_folder(&name))
}

pub(crate) fn is_excluded_folder(name: &str) -> bool {
    EXCLUDED_FOLDERS.contains(&name.to_lowercase().as_str())
}

fn is_excluded_file(relative_path: &str, extension: &str) -> bool {
    let parts: Vec<&str> = relative_path
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if parts.first().is_some_and(|first| is_excluded_folder(first)) {
        return true;
    }
    if parts.iter().any(|part| is_excluded_folder(part)) {
        return true;
    }
    parts
        .iter()
        .any(|part| part.eq_ignore_ascii_case(TELEGRAM_AUDIO))
        && VOICE_EXTENSIONS.contains(&extension)
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    version: u32,
    entries: HashMap<PathBuf, CachedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedFile {
    modified_sec: i64,
    size_bytes: u64,
    track: CachedTrack,
    replay_gain: ReplayGainTags,
}

/// The `RawTrack` fields that come from tags or files, without the scan's `media_id`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedTrack {
    display_name: String,
    relative_path: String,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    cd_track_number: Option<String>,
    duration_ms: i64,
    year: Option<i32>,
    date_added_sec: i64,
    volume: String,
    album_artist: Option<String>,
    composer: Option<String>,
    genre: Option<String>,
    path: PathBuf,
    modified_sec: i64,
    size_bytes: u64,
}

impl CachedTrack {
    fn tags(&self) -> FileTags {
        FileTags {
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            album_artist: self.album_artist.clone(),
            composer: self.composer.clone(),
            genre: self.genre.clone(),
            cd_track_number: self.cd_track_number.clone(),
            year: self.year,
            duration_ms: self.duration_ms,
            replay_gain: ReplayGainTags::default(),
        }
    }
}

impl From<&RawTrack> for CachedTrack {
    fn from(track: &RawTrack) -> Self {
        Self {
            display_name: track.display_name.clone(),
            relative_path: track.relative_path.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            cd_track_number: track.cd_track_number.clone(),
            duration_ms: track.duration_ms,
            year: track.year,
            date_added_sec: track.date_added_sec,
            volume: track.volume.clone(),
            album_artist: track.album_artist.clone(),
            composer: track.composer.clone(),
            genre: track.genre.clone(),
            path: track.path.clone(),
            modified_sec: track.modified_sec,
            size_bytes: track.size_bytes,
        }
    }
}

fn load_cache(cache_dir: &Path) -> Result<Cache, ScanError> {
    let file = cache_dir.join(CACHE_FILE);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Cache::default()),
        Err(e) => return Err(ScanError::ReadCache(file, e)),
    };
    let cache: Cache =
        serde_json::from_slice(&bytes).map_err(|e| ScanError::ParseCache(file, e))?;
    if cache.version != CACHE_VERSION {
        return Ok(Cache::default());
    }
    Ok(cache)
}

fn save_cache(cache_dir: &Path, entries: &HashMap<PathBuf, CachedFile>) -> Result<(), ScanError> {
    fs::create_dir_all(cache_dir).map_err(|e| ScanError::CacheDir(cache_dir.to_path_buf(), e))?;
    let file = cache_dir.join(CACHE_FILE);
    let json = serde_json::to_string(&Cache {
        version: CACHE_VERSION,
        entries: entries.to_owned(),
    })
    .map_err(ScanError::EncodeCache)?;
    let temporary = cache_dir.join("tracks.json.tmp");
    fs::write(&temporary, json).map_err(|e| ScanError::SaveCache(temporary.clone(), e))?;
    fs::rename(&temporary, &file).map_err(|e| ScanError::SaveCache(file, e))
}
