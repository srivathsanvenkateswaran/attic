//! Show a file or folder in the system's file manager.
//!
//! macOS uses `open -R`. Windows selects the item with `explorer /select,`. Linux asks
//! `org.freedesktop.FileManager1` to show the item; where there is no such service it opens the
//! item's parent with `xdg-open`. Every command starts a short-lived child process, so a caller in
//! the UI loop does not wait for the file manager to exit.

use std::io;
use std::path::Path;
use std::process::Command;

use thiserror::Error;

/// Errors from revealing a path.
#[derive(Debug, Error)]
pub enum RevealError {
    #[error("could not start the file manager: {0}")]
    Start(#[from] io::Error),
    #[cfg(target_os = "linux")]
    #[error("file manager D-Bus call: {0}")]
    Dbus(#[from] zbus::Error),
}

/// Selects `path` in the file manager, or opens its parent folder.
pub fn reveal(path: &Path) -> Result<(), RevealError> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg("-R").arg(path).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        if let Err(error) = show_items(path) {
            log::debug!("FileManager1 unavailable: {error}");
            let parent = path.parent().unwrap_or(path);
            Command::new("xdg-open").arg(parent).spawn()?;
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .spawn()?;
    }
    Ok(())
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn file_uris_escape_spaces_and_keep_slashes() {
        assert_eq!(
            file_uri(Path::new("/music/A song.flac")),
            "file:///music/A%20song.flac"
        );
        assert_eq!(
            file_uri(Path::new("relative/ song")),
            "file://relative/%20song"
        );
    }
}
