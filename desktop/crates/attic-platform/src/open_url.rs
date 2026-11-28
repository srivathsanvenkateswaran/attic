//! Open a web or mail link in the system's default handler.
//!
//! macOS uses `open`, Windows uses `ShellExecuteW` and Linux uses `xdg-open`. Only link types the
//! app actually writes are accepted, so a path in a song's metadata cannot start an arbitrary
//! program.

use std::io;
#[cfg(not(target_os = "windows"))]
use std::process::Command;
#[cfg(not(target_os = "windows"))]
use std::thread;

#[cfg(not(target_os = "windows"))]
use crate::spawn::spawn_and_wait;
use thiserror::Error;

/// Errors from opening a link.
#[derive(Debug, Error)]
pub enum OpenUrlError {
    #[error("unsupported link scheme")]
    Scheme,
    #[error("could not open the link: {0}")]
    Start(io::Error),
    #[cfg(target_os = "windows")]
    #[error("the shell refused the link: {0}")]
    Shell(isize),
}

/// Opens `url` in the system's default handler.
pub fn open(url: &str) -> Result<(), OpenUrlError> {
    if allowed_scheme(url).is_none() {
        return Err(OpenUrlError::Scheme);
    }
    #[cfg(target_os = "windows")]
    {
        windows_open(url)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        // The default handler can take a moment to hand the link on. Wait for it on a worker
        // thread so the UI loop is not blocked and the helper is reaped when it exits.
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let target = url.to_owned();
        thread::Builder::new()
            .name("attic-open-url".into())
            .spawn(move || {
                if let Err(error) = spawn_and_wait(Command::new(program).arg(&target)) {
                    log::warn!("cannot open {target}: {error}");
                }
            })
            .map_err(OpenUrlError::Start)?;
    }
    Ok(())
}

/// The schemes the app opens. Settings links use Apple's scheme on macOS only.
fn allowed_scheme(url: &str) -> Option<&str> {
    let (scheme, rest) = url.split_once(':')?;
    if rest.is_empty() {
        return None;
    }
    if scheme.eq_ignore_ascii_case("http")
        || scheme.eq_ignore_ascii_case("https")
        || scheme.eq_ignore_ascii_case("mailto")
        || (cfg!(target_os = "macos") && scheme.eq_ignore_ascii_case("x-apple.systempreferences"))
    {
        Some(scheme)
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn windows_open(url: &str) -> Result<(), OpenUrlError> {
    use std::ffi::OsStr;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = OsStr::new("open").encode_wide().chain(once(0)).collect();
    let target: Vec<u16> = OsStr::new(url).encode_wide().chain(once(0)).collect();
    // SAFETY: both strings are null-terminated and live until ShellExecuteW returns.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err(OpenUrlError::Shell(result as isize))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::allowed_scheme;

    #[test]
    fn only_web_mail_and_settings_links_are_accepted() {
        assert_eq!(allowed_scheme("https://example.com/a"), Some("https"));
        assert_eq!(allowed_scheme("HTTP://example.com"), Some("HTTP"));
        assert_eq!(allowed_scheme("mailto:someone@example.com"), Some("mailto"));
        assert_eq!(
            allowed_scheme("x-apple.systempreferences:com.apple.Sound"),
            cfg!(target_os = "macos").then_some("x-apple.systempreferences")
        );
        assert_eq!(allowed_scheme("file:///etc/passwd"), None);
        assert_eq!(allowed_scheme("javascript:alert(1)"), None);
        assert_eq!(allowed_scheme("ftp://example.com"), None);
        assert_eq!(allowed_scheme("https:"), None);
        assert_eq!(allowed_scheme("no scheme here"), None);
    }
}
