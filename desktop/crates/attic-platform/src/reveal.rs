//! Show a file or folder in the system's file manager.
//!
//! macOS uses `open -R`. Windows selects the item through the shell, using a simplified path so
//! that long-path prefixes, spaces and commas are all handled. Linux asks `org.freedesktop.FileManager1`
//! to show the item; where there is no such service it opens the item's parent with `xdg-open`.
//! The work runs on a short-lived thread: the D-Bus call on Linux can block for seconds, which must
//! not stall the UI loop. Failures are logged and queued for the caller to show as a snackbar.

use std::io;
use std::path::Path;
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::sync::Mutex;

#[cfg(not(target_os = "windows"))]
use crate::spawn::spawn_and_wait;
use std::thread;

use thiserror::Error;

/// Errors from revealing a path.
#[derive(Debug, Error)]
pub enum RevealError {
    #[error("could not start the file manager: {0}")]
    Start(#[from] io::Error),
    #[cfg(target_os = "linux")]
    #[error("file manager D-Bus call: {0}")]
    Dbus(#[from] zbus::Error),
    #[cfg(target_os = "windows")]
    #[error("could not resolve the path for the file manager")]
    Path,
    #[cfg(target_os = "windows")]
    #[error("Windows shell call failed: 0x{0:08x}")]
    Shell(i32),
}

static ERRORS: Mutex<Vec<RevealError>> = Mutex::new(Vec::new());

/// Returns a failure from a background reveal, if one has happened.
pub fn try_take_error() -> Option<RevealError> {
    let mut errors = ERRORS.lock().ok()?;
    if errors.is_empty() {
        None
    } else {
        Some(errors.remove(0))
    }
}

/// Starts a reveal on a worker thread. An error starting that thread is returned at once; errors
/// from the file manager are logged and can be picked up with [`try_take_error`].
pub fn reveal(path: &Path) -> Result<(), RevealError> {
    let path = path.to_path_buf();
    thread::Builder::new()
        .name("attic-reveal".into())
        .spawn(move || {
            if let Err(error) = reveal_on_thread(&path) {
                log::warn!(
                    "cannot show {} in the file manager: {error}",
                    path.display()
                );
                if let Ok(mut errors) = ERRORS.lock() {
                    errors.push(error);
                }
            }
        })
        .map_err(RevealError::Start)?;
    Ok(())
}

fn reveal_on_thread(path: &Path) -> Result<(), RevealError> {
    #[cfg(target_os = "macos")]
    {
        spawn_and_wait(Command::new("open").arg("-R").arg(path))?;
    }
    #[cfg(target_os = "windows")]
    {
        windows_select(path)?;
    }
    #[cfg(target_os = "linux")]
    {
        if let Err(error) = show_items(path) {
            log::debug!("FileManager1 unavailable: {error}");
            let parent = path.parent().unwrap_or(path);
            spawn_and_wait(Command::new("xdg-open").arg(parent))?;
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        spawn_and_wait(Command::new("xdg-open").arg(path.parent().unwrap_or(path)))?;
    }
    Ok(())
}

/// Uses the shell's `ILCreateFromPathW` and `SHOpenFolderAndSelectItems` instead of
/// `explorer /select,`, which breaks on `\\?\` paths and on paths with spaces or commas.
#[cfg(target_os = "windows")]
fn windows_select(path: &Path) -> Result<(), RevealError> {
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};

    let wide: Vec<u16> = simplified_path(path)
        .as_os_str()
        .encode_wide()
        .chain(once(0))
        .collect();
    // SAFETY: COM is initialised on this worker thread before any shell call, and released after.
    unsafe {
        let initialized = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) >= 0;
        let item = ILCreateFromPathW(wide.as_ptr());
        if item.is_null() {
            if initialized {
                CoUninitialize();
            }
            return Err(RevealError::Path);
        }
        let result = SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0);
        ILFree(item);
        if initialized {
            CoUninitialize();
        }
        if result < 0 {
            Err(RevealError::Shell(result))
        } else {
            Ok(())
        }
    }
}

#[cfg(any(test, target_os = "windows"))]
fn simplified_path(path: &Path) -> &Path {
    dunce::simplified(path)
}

#[cfg(target_os = "linux")]
fn show_items(path: &Path) -> Result<(), RevealError> {
    let uri = file_uri(path);
    let connection = zbus::blocking::Connection::session()?;
    connection.call_method(
        Some("org.freedesktop.FileManager1"),
        "/org/freedesktop/FileManager1",
        Some("org.freedesktop.FileManager1"),
        "ShowItems",
        &(vec![uri], ""),
    )?;
    Ok(())
}

/// Builds a `file://` URI, escaping the bytes a URI cannot carry.
#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let mut out = String::from("file://");
    if !bytes.starts_with(b"/") {
        out.push('/');
    }
    for byte in bytes {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_paths_are_unchanged_by_simplification() {
        assert_eq!(
            simplified_path(Path::new("/music/A song, flac.flac")),
            Path::new("/music/A song, flac.flac")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn file_uris_escape_spaces_and_keep_slashes() {
        assert_eq!(
            file_uri(Path::new("/music/A song.flac")),
            "file:///music/A%20song.flac"
        );
        // Reveal is called with a library track or root folder, both absolute, so a file URI
        // starts with three slashes. The relative path here still checks escaping and the
        // leading-slash normalisation.
        assert_eq!(
            file_uri(Path::new("relative/ song")),
            "file:///relative/%20song"
        );
    }
}
