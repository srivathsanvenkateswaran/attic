//! Put files on the clipboard.
//!
//! macOS pastes a file URL, so the receiving app gets the file itself. On Windows and Linux the
//! path goes on the clipboard as text; those pasteboards have no widely supported file flavour.

use std::path::Path;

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
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| ClipboardError::Clipboard(error.to_string()))?
            .join(path)
    };
    #[cfg(target_os = "macos")]
    {
        macos::write_file_url(&path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|error| ClipboardError::Clipboard(error.to_string()))?;
        clipboard
            .set_text(path.to_string_lossy())
            .map_err(|error| ClipboardError::Clipboard(error.to_string()))
    }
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
