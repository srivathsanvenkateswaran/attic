//! Native folder and file pickers that do not block the UI thread.
//!
//! rfd's async dialogs are built on the main thread, where macOS needs a running `NSApplication`,
//! and their futures are polled on a small worker thread. Call these functions from egui's UI pass
//! and poll the returned handle on the next frames. On macOS a dialog needs an app run loop; without
//! a window rfd falls back to a modal panel, which blocks the calling thread until it is dismissed.
//! On Windows rfd's backend starts its own single-threaded COM apartment for each dialog, so the
//! worker thread here can poll the future without touching the UI thread.

use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, unbounded};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};
use rfd::{AsyncFileDialog, FileHandle};

/// One extension filter shown in a native picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    /// The label shown next to the filter, where the platform supports labels.
    pub name: String,
    /// File extensions without a leading dot.
    pub extensions: Vec<String>,
}

/// The extensions a backup can have: plain JSON as saved from Settings, or gzipped from Android.
pub const BACKUP_EXTENSIONS: &[&str] = &["json", "gz"];

/// The filters offered when opening a backup.
pub fn backup_filters() -> Vec<FileFilter> {
    vec![FileFilter {
        name: "Attic backup".to_owned(),
        extensions: BACKUP_EXTENSIONS
            .iter()
            .map(|ext| (*ext).to_owned())
            .collect(),
    }]
}

/// `attic-backup-YYYY-MM-DD.json`, the name Android's Settings picker suggests.
pub fn suggested_backup_name() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_backup_name(secs)
}

fn format_backup_name(unix_secs: u64) -> String {
    let (year, month, day) = civil_from_days((unix_secs / 86_400) as i64);
    format!("attic-backup-{year:04}-{month:02}-{day:02}.json")
}

// Days from 1970-01-01 to a civil date. The constants shift the epoch to 0000-03-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (year + i64::from(month <= 2), month, day)
}

/// What the user chose, or that the picker was dismissed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOutcome<T> {
    /// One or more paths were accepted.
    Selected(T),
    /// The picker was cancelled or the worker could not start.
    Cancelled,
}

/// A picker that may still be open. Poll `try_take` from the UI loop.
#[derive(Debug)]
pub struct PendingDialog<T> {
    receiver: Receiver<DialogOutcome<T>>,
}

impl<T> PendingDialog<T> {
    /// Returns the result once the user has chosen or cancelled, `None` while still open.
    pub fn try_take(&self) -> Option<DialogOutcome<T>> {
        self.receiver.try_recv().ok()
    }

    /// Waits for the picker to close. For callers that are not in a UI loop.
    pub fn wait(self) -> DialogOutcome<T> {
        self.receiver.recv().unwrap_or(DialogOutcome::Cancelled)
    }

    /// The channel the worker sends its result on.
    pub fn receiver(&self) -> &Receiver<DialogOutcome<T>> {
        &self.receiver
    }
}

/// The main window's handles, kept for the life of the process so every picker can be modal to it.
#[derive(Clone, Copy)]
struct Parent {
    window: RawWindowHandle,
    display: RawDisplayHandle,
}

// SAFETY: the handles describe the app's main window, which outlives every picker. rfd only reads
// them to set the native dialog's owner; it never takes ownership of the window.
unsafe impl Send for Parent {}
unsafe impl Sync for Parent {}

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the raw handle was borrowed from a live window that stays alive for the process.
        unsafe { Ok(WindowHandle::borrow_raw(self.window)) }
    }
}

impl HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: the display handle stays valid with the main window.
        unsafe { Ok(DisplayHandle::borrow_raw(self.display)) }
    }
}

static PARENT: OnceLock<Parent> = OnceLock::new();

/// Remembers the main window so native pickers stay on top of it and open modally. Call this in
/// eframe's creation callback, where `CreationContext` exposes both handles.
pub fn set_parent(handle: &(impl HasWindowHandle + HasDisplayHandle)) {
    let (Ok(window), Ok(display)) = (handle.window_handle(), handle.display_handle()) else {
        log::debug!("the main window has no handles for native dialogs");
        return;
    };
    let _ = PARENT.set(Parent {
        window: window.as_raw(),
        display: display.as_raw(),
    });
}

fn with_parent(dialog: AsyncFileDialog) -> AsyncFileDialog {
    match PARENT.get() {
        Some(parent) => dialog.set_parent(parent),
        None => dialog,
    }
}

/// Pick one or more folders to scan for music.
pub fn pick_music_folders() -> PendingDialog<Vec<PathBuf>> {
    let dialog = with_parent(
        AsyncFileDialog::new()
            .set_title("Music folders")
            .set_can_create_directories(false),
    );
    spawn_dialog(dialog.pick_folders(), |handles| match handles {
        Some(handles) => DialogOutcome::Selected(
            handles
                .iter()
                .map(|handle| handle.path().to_path_buf())
                .collect(),
        ),
        None => DialogOutcome::Cancelled,
    })
}

/// Open a backup written by Attic, plain or gzipped.
pub fn open_backup() -> PendingDialog<PathBuf> {
    let mut dialog = with_parent(AsyncFileDialog::new().set_title("Open an Attic backup"));
    dialog = apply_filters(dialog, &backup_filters());
    spawn_dialog(dialog.pick_file(), path_of)
}

/// Save an image, with the suggested file name and the caller's type filter.
pub fn save_image(
    suggested_name: impl Into<String>,
    title: impl Into<String>,
    filter: FileFilter,
) -> PendingDialog<PathBuf> {
    let mut dialog = with_parent(
        AsyncFileDialog::new()
            .set_title(title)
            .set_file_name(suggested_name.into()),
    );
    if let Some(dirs) = directories::UserDirs::new()
        && let Some(pictures) = dirs.picture_dir()
    {
        dialog = dialog.set_directory(pictures);
    }
    spawn_dialog(apply_filters(dialog, &[filter]).save_file(), path_of)
}

/// Save a copy of a file, with the original name as the suggestion.
pub fn save_file_copy(
    suggested_name: impl Into<String>,
    title: impl Into<String>,
) -> PendingDialog<PathBuf> {
    let dialog = with_parent(
        AsyncFileDialog::new()
            .set_title(title)
            .set_file_name(suggested_name.into()),
    );
    spawn_dialog(dialog.save_file(), path_of)
}

/// Save a backup, with Android's file name as the suggestion.
pub fn save_backup(suggested_name: impl Into<String>) -> PendingDialog<PathBuf> {
    let mut dialog = with_parent(
        AsyncFileDialog::new()
            .set_title("Save an Attic backup")
            .set_file_name(suggested_name.into()),
    );
    dialog = apply_filters(dialog, &backup_filters());
    spawn_dialog(dialog.save_file(), path_of)
}

fn path_of(handle: Option<FileHandle>) -> DialogOutcome<PathBuf> {
    match handle {
        Some(handle) => DialogOutcome::Selected(handle.path().to_path_buf()),
        None => DialogOutcome::Cancelled,
    }
}

fn apply_filters(dialog: AsyncFileDialog, filters: &[FileFilter]) -> AsyncFileDialog {
    let mut dialog = dialog;
    for filter in filters {
        dialog = dialog.add_filter(filter.name.clone(), &filter.extensions);
    }
    dialog
}

struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

static NEXT_WORKER: AtomicUsize = AtomicUsize::new(0);

fn spawn_dialog<F, T, M>(future: F, map: M) -> PendingDialog<T>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
    T: Send + 'static,
    M: FnOnce(F::Output) -> DialogOutcome<T> + Send + 'static,
{
    let (tx, rx) = unbounded::<DialogOutcome<T>>();
    let worker_tx = tx.clone();
    let name = format!(
        "attic-dialog-{}",
        NEXT_WORKER.fetch_add(1, Ordering::Relaxed)
    );
    let started = thread::Builder::new().name(name).spawn(move || {
        let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
        let mut context = Context::from_waker(&waker);
        let mut future = Box::pin(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => {
                    let _ = worker_tx.send(map(value));
                    break;
                }
                Poll::Pending => thread::park(),
            }
        }
    });
    if let Err(error) = started {
        log::warn!("could not start the dialog worker: {error}");
        send_cancelled(&tx);
    }
    PendingDialog { receiver: rx }
}

fn send_cancelled<T>(tx: &Sender<DialogOutcome<T>>) {
    let _ = tx.send(DialogOutcome::Cancelled);
}

#[cfg(test)]
mod tests {
    use raw_window_handle::{HandleError, HasDisplayHandle, HasWindowHandle};

    use super::{
        BACKUP_EXTENSIONS, DialogOutcome, FileFilter, PARENT, apply_filters, backup_filters,
        civil_from_days, format_backup_name, set_parent, spawn_dialog, suggested_backup_name,
    };

    struct NoHandle;

    impl HasWindowHandle for NoHandle {
        fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, HandleError> {
            Err(HandleError::NotSupported)
        }
    }

    impl HasDisplayHandle for NoHandle {
        fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, HandleError> {
            Err(HandleError::NotSupported)
        }
    }
    use rfd::AsyncFileDialog;
    use std::future::ready;
    use std::path::Path;

    #[test]
    fn backup_filters_accept_plain_and_gzipped_json() {
        assert_eq!(BACKUP_EXTENSIONS, &["json", "gz"]);
        assert_eq!(
            backup_filters(),
            vec![FileFilter {
                name: "Attic backup".to_owned(),
                extensions: vec!["json".to_owned(), "gz".to_owned()],
            }]
        );
    }

    #[test]
    fn filters_are_applied_to_a_native_dialog() {
        // Building the dialog is the only part that can be checked without opening a panel.
        let _ = apply_filters(AsyncFileDialog::new(), &backup_filters())
            .set_file_name("attic-backup-2026-11-26.json");
    }

    #[test]
    fn backup_name_follows_the_android_pattern() {
        assert_eq!(format_backup_name(0), "attic-backup-1970-01-01.json");
        assert_eq!(
            format_backup_name(1_795_392_000),
            "attic-backup-2026-11-23.json"
        );
        assert!(suggested_backup_name().starts_with("attic-backup-"));
    }

    #[test]
    fn civil_dates_cross_month_and_year_boundaries() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(civil_from_days(20_454), (2026, 1, 1));
    }

    #[test]
    fn a_window_without_handles_does_not_change_the_parent() {
        set_parent(&NoHandle);
        assert!(PARENT.get().is_none());
    }

    #[test]
    fn worker_delivers_a_ready_future() {
        let pending = spawn_dialog(ready(Path::new("cover.jpg").to_path_buf()), |path| {
            DialogOutcome::Selected(path)
        });
        assert_eq!(
            pending.wait(),
            DialogOutcome::Selected(Path::new("cover.jpg").to_path_buf())
        );
    }
}
