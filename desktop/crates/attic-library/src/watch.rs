//! Port of LibraryRepository's ContentObserver: notice relevant file changes and ask for a rescan.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use thiserror::Error;

use crate::AUDIO_EXTENSIONS;
use crate::roots::Roots;
use crate::scan::is_excluded_folder;

const DEBOUNCE: Duration = Duration::from_millis(2000);
const SIDECAR_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif", "lrc"];

#[derive(Debug, Error)]
pub enum WatchError {
    #[error("cannot create a file watcher: {0}")]
    Create(#[source] notify::Error),
    #[error("cannot watch {0}: {1}")]
    Watch(PathBuf, #[source] notify::Error),
}

/// Recursive watches over the added folders. Keep this value alive while watching; dropping it
/// stops the debounce thread and the watches.
pub struct FolderWatcher {
    _watchers: Vec<RecommendedWatcher>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    /// Folders whose watch could not be installed. The app rescans them when it regains focus.
    unwatched: Vec<PathBuf>,
}

impl FolderWatcher {
    /// Starts one watch per root and sends one rescan message when relevant changes settle. A
    /// folder that cannot be watched does not take the others down with it.
    pub fn start(roots: &Roots, rescan: Sender<()>) -> Result<Self, WatchError> {
        let (events_tx, events_rx) = crossbeam_channel::unbounded::<notify::Result<Event>>();
        let mut watchers = Vec::new();
        let mut unwatched = Vec::new();
        for root in roots.list() {
            let tx = events_tx.clone();
            let created = notify::recommended_watcher(move |event| {
                let _ = tx.send(event);
            });
            let mut watcher = match created {
                Ok(watcher) => watcher,
                Err(error) => {
                    log::warn!(
                        "cannot create a watcher for {}: {error}",
                        root.path.display()
                    );
                    unwatched.push(root.path.clone());
                    continue;
                }
            };
            if let Err(error) = watcher.watch(&root.path, RecursiveMode::Recursive) {
                log::warn!("cannot watch {}: {error}", root.path.display());
                unwatched.push(root.path.clone());
            } else {
                watchers.push(watcher);
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || debounce(events_rx, rescan, worker_stop));
        Ok(Self {
            _watchers: watchers,
            stop,
            worker: Some(worker),
            unwatched,
        })
    }

    /// Folders that could not be watched and need a rescan when the window regains focus.
    pub fn unwatched(&self) -> &[PathBuf] {
        &self.unwatched
    }
}

impl Drop for FolderWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Sends one message after two quiet seconds, pushing the deadline out for each new event.
fn debounce(events: Receiver<notify::Result<Event>>, rescan: Sender<()>, stop: Arc<AtomicBool>) {
    let mut deadline: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        let wait = deadline
            .map(|at| at.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_millis(100));
        match events.recv_timeout(wait) {
            Ok(Ok(event)) if is_relevant(&event) => deadline = Some(Instant::now() + DEBOUNCE),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => log::warn!("file watch event failed: {e}"),
            Err(RecvTimeoutError::Timeout) => {
                if deadline.is_some_and(|at| Instant::now() >= at) {
                    if rescan.send(()).is_err() {
                        break;
                    }
                    deadline = None;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn is_relevant(event: &Event) -> bool {
    if matches!(event.kind, EventKind::Access(_) | EventKind::Other) {
        return false;
    }
    event
        .paths
        .iter()
        .any(|path| relevant_path(path, &event.kind))
}

/// Audio files, cover images and lyrics change what the library shows. Folder changes matter too:
/// a whole album can arrive as one new directory. A folder that was deleted or moved away no longer
/// exists on disk, so its event is recognised from the kind alone.
pub fn relevant_path(path: &Path, kind: &EventKind) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name.starts_with('.')
        || path
            .components()
            .any(|part| is_excluded_folder(&part.as_os_str().to_string_lossy()))
    {
        return false;
    }
    if matches!(
        kind,
        EventKind::Create(CreateKind::Folder) | EventKind::Remove(RemoveKind::Folder)
    ) || path.is_dir()
    {
        return true;
    }
    if matches!(
        kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    ) && path.extension().is_none()
    {
        return true;
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    AUDIO_EXTENSIONS.contains(&extension.as_str())
        || SIDECAR_EXTENSIONS.contains(&extension.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwatched_folders_are_exposed_for_the_focus_rescan() {
        let missing = PathBuf::from("/music/Offline");
        let watcher = FolderWatcher {
            _watchers: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
            unwatched: vec![missing.clone()],
        };
        assert_eq!(watcher.unwatched(), vec![missing].as_slice());
    }
}
