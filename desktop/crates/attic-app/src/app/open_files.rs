//! Files handed to Attic before or while the app runs.
//!
//! [`start`] runs in `main`, before eframe, so a second launch forwards its files instead of
//! opening another window. The primary instance keeps the receiver here; [`pump`] drains it each
//! frame and wakes egui from the socket thread.

use std::path::Path;
use std::sync::Once;

use attic_core::strings;
use attic_platform::open_files::{OpenFiles, OpenRequest, StartOutcome};
use parking_lot::Mutex;

use super::AtticApp;
use super::actions::AppAction;

static INSTANCE: Mutex<Option<OpenFiles>> = Mutex::new(None);
static WAKER: Once = Once::new();

/// Starts the single-instance listener. Returns false when the files were forwarded to a running
/// instance and this process should exit without opening a window.
pub fn start(app_id: &str) -> bool {
    match OpenFiles::start(app_id) {
        Ok(StartOutcome::Primary(files)) => {
            *INSTANCE.lock() = Some(files);
            true
        }
        Ok(StartOutcome::Forwarded) => false,
        Err(error) => {
            log::warn!("cannot listen for files opened from other apps: {error}");
            true
        }
    }
}

/// Wakes egui once the context exists and turns each request into actions.
pub fn pump(app: &mut AtticApp) {
    while let Some(error) = attic_platform::reveal::try_take_error() {
        log::warn!("file manager reported: {error}");
        app.router
            .snackbar(strings::DESKTOP_SHOW_IN_FILE_MANAGER_FAILED);
    }

    let mut guard = INSTANCE.lock();
    let Some(files) = guard.as_mut() else {
        return;
    };
    let ctx = app.ctx.clone();
    WAKER.call_once(|| {
        files.set_waker(Box::new(move || ctx.request_repaint()));
        // AppKit can replace the Apple Event handler while the window finishes launching.
        // Registering again on the first frame keeps the file open path working.
        files.install_macos_handler();
    });

    while let Some(request) = files.try_recv() {
        log::info!("received {} opened path(s)", request.paths.len());
        reveal_for_request(app, &request);
        for path in request.paths {
            log::info!("opened path: {}", path.display());
            if path.is_dir() {
                if let Err(error) = app.services.library.add_folder(&path) {
                    log::warn!("cannot add the opened folder {}: {error}", path.display());
                } else {
                    let name = path.file_name().map_or_else(
                        || path.to_string_lossy().into_owned(),
                        |name| name.to_string_lossy().into_owned(),
                    );
                    app.router
                        .snackbar(strings::DESKTOP_FOLDER_ADDED.replace("%1$s", &name));
                }
                app.ctx.request_repaint();
            } else if is_audio(&path) {
                app.actions
                    .push(AppAction::PlayExternal { paths: vec![path] });
            }
        }
    }
}

/// A file opened from another app brings the player forward, as Android's `OpenWith` does. Older
/// peers may send paths without the `show` flag, so the paths alone are enough here.
fn should_show(request: &OpenRequest) -> bool {
    request.show || !request.paths.is_empty()
}

/// A forwarded launch or an opened file restores a hidden window before it plays the file.
fn reveal_for_request(app: &mut AtticApp, request: &OpenRequest) {
    if should_show(request) {
        super::platform::reveal_window(app);
    }
}

pub(super) fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            attic_library::AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opened_paths_and_show_requests_raise_the_window() {
        let file = OpenRequest {
            paths: vec![std::path::PathBuf::from("/tmp/song.mp3")],
            show: false,
        };
        assert!(should_show(&file));
        let show = OpenRequest {
            paths: Vec::new(),
            show: true,
        };
        assert!(should_show(&show));
        let nothing = OpenRequest {
            paths: Vec::new(),
            show: false,
        };
        assert!(!should_show(&nothing));
    }

    #[test]
    fn a_forwarded_show_request_reveals_a_hidden_window() {
        let mut app = super::super::tests::assembled_app();
        app.window_hidden = true;
        reveal_for_request(
            &mut app,
            &OpenRequest {
                paths: Vec::new(),
                show: true,
            },
        );
        assert!(!app.window_hidden);
    }

    #[test]
    fn the_opened_file_filter_matches_the_scanners_formats() {
        for name in ["song.MP3", "song.oga", "song.OGG", "song.aiff"] {
            assert!(is_audio(Path::new(name)), "{name}");
        }
        for name in ["song.wma", "song.txt", "song"] {
            assert!(!is_audio(Path::new(name)), "{name}");
        }
    }
}
