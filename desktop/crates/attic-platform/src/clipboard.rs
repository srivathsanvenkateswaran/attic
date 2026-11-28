//! Put files on the clipboard.
//!
//! macOS pastes a file URL, so the receiving app gets the file itself. Windows and Linux use
//! arboard's file list: Explorer and the common file managers paste the file, and Linux also offers
//! it as `text/uri-list`. One clipboard object is kept for the process on X11, where dropping the
//! selection owner would make the pasted file disappear.

use std::path::{Path, PathBuf};
#[cfg(not(target_os = "macos"))]
use std::sync::Mutex;

use thiserror::Error;

/// Errors while writing a file to the clipboard.
#[derive(Debug, Error)]
pub enum ClipboardError {
    #[error("clipboard: {0}")]
    Clipboard(String),
    #[error("the clipboard refused the file URL")]
    Write,
}

/// Copies `path` as a file. A relative path is made absolute before it is written.
pub fn copy_file(path: &Path) -> Result<(), ClipboardError> {
    let path = absolute_path(path)?;
    #[cfg(target_os = "macos")]
    {
        macos::write_file_url(&path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        with_clipboard(|clipboard| clipboard.set().file_list(std::slice::from_ref(&path)))
    }
}

fn absolute_path(path: &Path) -> Result<PathBuf, ClipboardError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .map_err(|error| ClipboardError::Clipboard(error.to_string()))
    }
}

#[cfg(not(target_os = "macos"))]
fn with_clipboard<R>(
    write: impl FnOnce(&mut arboard::Clipboard) -> Result<R, arboard::Error>,
) -> Result<R, ClipboardError> {
    static CLIPBOARD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
    let mut guard = CLIPBOARD
        .lock()
        .map_err(|_| ClipboardError::Clipboard("clipboard lock poisoned".to_owned()))?;
    if guard.is_none() {
        *guard = Some(
            arboard::Clipboard::new()
                .map_err(|error| ClipboardError::Clipboard(error.to_string()))?,
        );
    }
    let clipboard = guard.as_mut().expect("clipboard was just created");
    write(clipboard).map_err(|error| ClipboardError::Clipboard(error.to_string()))
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::Path;

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::NSPasteboard;
    use objc2_foundation::{NSArray, NSString, NSURL};

    use super::ClipboardError;

    pub(super) fn write_file_url(path: &Path) -> Result<(), ClipboardError> {
        let string = NSString::from_str(&path.to_string_lossy());
        let url = NSURL::fileURLWithPath_isDirectory(&string, path.is_dir());
        // SAFETY: NSURL is an Objective-C object, so AnyObject keeps the same +1 retain count.
        let object: Retained<AnyObject> = unsafe { Retained::cast_unchecked(url) };
        let objects: Retained<NSArray<AnyObject>> = NSArray::from_slice(&[&*object]);
        let pasteboard = NSPasteboard::generalPasteboard();
        pasteboard.clearContents();
        // SAFETY: `writeObjects:` takes an NSArray of objects adopting NSPasteboardWriting; NSURL
        // does, and the array holds only that one NSURL.
        let written: bool = unsafe { objc2::msg_send![&pasteboard, writeObjects: &*objects] };
        if written {
            Ok(())
        } else {
            Err(ClipboardError::Write)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::absolute_path;

    #[test]
    fn relative_paths_resolve_against_the_working_directory() {
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            absolute_path(Path::new("Cargo.toml")).unwrap(),
            cwd.join("Cargo.toml")
        );
        assert_eq!(
            absolute_path(Path::new("/music/song.flac")).unwrap(),
            Path::new("/music/song.flac")
        );
    }
}
