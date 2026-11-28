//! The per-frame pump between services, native pickers and the UI.
//!
//! Services publish events on channels; this module drains them on the main thread, hands library
//! snapshots to their consumers, and asks egui to repaint when anything drawn has changed.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use url::Url;

use attic_core::models::Library;
use attic_platform::dialogs::DialogOutcome;
use attic_store::settings::WindowSize;

use crate::model::settings::backup::BackupStatus;
use crate::route::{Dialog, PopupMenu, Route};
use crate::services::library::LibraryEvent;
use crate::services::lyrics::{DownloadResult, LyricsEvent};
use crate::services::player::{PlayerCommand, PlayerEvent};

use super::AtticApp;
use super::actions::{AppAction, BackupEvent};
use super::open_files::is_audio;
use super::screenshot;

/// Drains everything that arrived since the last frame. Call from `App::logic`.
pub fn pump(app: &mut AtticApp) {
    let ctx = app.ctx.clone();

    let events: Vec<LibraryEvent> = app.library_rx.try_iter().collect();
    for event in events {
        match event {
            LibraryEvent::ScanFinished => {
                let library = app.services.library.library();
                apply_library(app, &library);
                screenshot::note_change(app);
                ctx.request_repaint();
            }
            LibraryEvent::CoverReady { .. } => {
                screenshot::note_change(app);
                ctx.request_repaint();
            }
            LibraryEvent::ScanStarted
            | LibraryEvent::ScanProgress
            | LibraryEvent::ScanFailed
            | LibraryEvent::FoldersChanged => ctx.request_repaint(),
        }
    }

    let events: Vec<PlayerEvent> = app.services.player.events().try_iter().collect();
    for event in events {
        match event {
            PlayerEvent::TrackChanged { key, .. } => {
                let track = app.services.library.library().track(&key).cloned();
                app.services.lyrics.set_track(track);
                screenshot::note_change(app);
                ctx.request_repaint();
            }
            PlayerEvent::Raise => {
                super::platform::show_main_window(&ctx);
            }
            PlayerEvent::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PlayerEvent::OpenUri(uri) => {
                if let Some(path) = file_uri_path(&uri) {
                    app.actions
                        .push(AppAction::PlayExternal { paths: vec![path] });
                } else {
                    // Any process on the bus can send OpenUri. Only local files are accepted.
                    log::debug!("ignoring a media-control URI that is not a local file: {uri}");
                }
            }
            PlayerEvent::Error(message) | PlayerEvent::Notice(message) => {
                app.router.snackbar(message)
            }
            _ => ctx.request_repaint(),
        }
    }

    let updates: Vec<_> = app.equaliser_rx.try_iter().collect();
    if !updates.is_empty() {
        app.services.player.send(PlayerCommand::SettingsChanged);
        ctx.request_repaint();
    }

    if app.analysis_rx.try_iter().next().is_some() {
        ctx.request_repaint();
    }

    let events: Vec<LyricsEvent> = app.lyrics_rx.try_iter().collect();
    for event in events {
        match event {
            LyricsEvent::Download { track_key, result } => {
                let title = app
                    .services
                    .library
                    .library()
                    .track(&track_key)
                    .map_or_else(|| track_key.clone(), |track| track.title.clone());
                app.router.snackbar(lyrics_snackbar(&title, result));
                ctx.request_repaint();
            }
            LyricsEvent::Bulk(_) | LyricsEvent::Snapshot(_) => ctx.request_repaint(),
        }
    }

    if app.user_rx.try_iter().next().is_some() {
        ctx.request_repaint();
    }

    drain_backup_events(app, &ctx);

    // The Recap worker already watches the listening log. Its snapshot decides whether the menu
    // entry is available, so a listen written by another service reaches the menu without a
    // separate store read on every frame.
    let recap_available = app.services.recap.snapshot().listen_count > 0;
    if app.recap_available != recap_available {
        app.recap_available = recap_available;
        ctx.request_repaint();
    }

    // The radio worker publishes notices in its snapshot. Show each new one once.
    let radio = app.services.radio.snapshot();
    let message = radio.message.clone();
    if message != app.last_radio_message {
        app.last_radio_message = message.clone();
        if let Some(message) = message {
            app.router.snackbar(message);
            ctx.request_repaint();
        }
    }

    // Genre and mood indexes arrive after the scan. A debug route with an empty key is filled as
    // soon as the worker publishes, and the frame loop stays alive until then.
    fill_empty_feed_routes(app);
    if awaiting_debug_route(app) {
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    // A folder whose watch could not be installed (inotify's watch limit, for instance) is scanned
    // when the window comes back, so changes made elsewhere still reach the library.
    let focused = app.ctx.input(|input| focus_regained(&input.events));
    if focused && app.services.library.needs_focus_rescan() {
        app.services.library.rescan();
    }

    poll_native_dialogs(app);
    handle_dropped_files(app);
}

/// Applies what the backup jobs finished. Each status move is guarded, so a late event cannot
/// change a status the person has already dismissed.
fn drain_backup_events(app: &mut AtticApp, ctx: &egui::Context) {
    let events: Vec<BackupEvent> = app.backup_rx.try_iter().collect();
    for event in events {
        match event {
            BackupEvent::Saved { ok } => {
                if app.backup_status.clone().finish_save().is_some() {
                    app.backup_status = BackupStatus::Idle;
                    app.router.close_dialog();
                }
                app.router.snackbar(if ok {
                    attic_core::strings::BACKUP_SAVED
                } else {
                    attic_core::strings::BACKUP_SAVE_FAILED
                });
                ctx.request_repaint();
            }
            BackupEvent::Ready { backup, summary } => {
                app.pending_backup = Some(*backup);
                if let Some(next) = app.backup_status.clone().ready(summary) {
                    app.backup_status = next;
                    app.router.open_dialog(Dialog::RestoreConfirm { summary });
                }
                ctx.request_repaint();
            }
            BackupEvent::ReadFailed(problem) => {
                if let Some(next) = app.backup_status.clone().fail(problem) {
                    app.backup_status = next;
                    app.router.open_dialog(Dialog::RestoreProblem(problem));
                }
                ctx.request_repaint();
            }
            BackupEvent::Restored { report } => {
                if let Some(next) = app.backup_status.clone().finish_restore(report.clone()) {
                    app.backup_status = next;
                    app.router.open_dialog(Dialog::RestoreResult { report });
                }
                ctx.request_repaint();
            }
            BackupEvent::RestoreFailed(problem) => {
                if let Some(next) = app.backup_status.clone().fail(problem) {
                    app.backup_status = next;
                    app.router.open_dialog(Dialog::RestoreProblem(problem));
                }
                ctx.request_repaint();
            }
        }
    }
}

/// Decodes a local file URI from MPRIS. Other schemes and malformed URIs are ignored.
fn file_uri_path(uri: &str) -> Option<PathBuf> {
    let url = Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok()
}

/// The snackbar for one download, naming the song as Android's messages do.
fn lyrics_snackbar(title: &str, result: DownloadResult) -> String {
    match result {
        DownloadResult::Found => {
            attic_core::strings::fmt(attic_core::strings::DESKTOP_MESSAGE_LYRICS_SAVED, &[&title])
        }
        DownloadResult::NotFound => {
            attic_core::strings::fmt(attic_core::strings::MESSAGE_NO_LYRICS_FOUND, &[&title])
        }
        DownloadResult::Offline => attic_core::strings::MESSAGE_LYRICS_OFFLINE.to_owned(),
    }
}

fn focus_regained(events: &[egui::Event]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, egui::Event::WindowFocused(true)))
}

fn fill_key(key: &mut String, value: Option<&String>) {
    if key.is_empty()
        && let Some(value) = value
    {
        *key = value.clone();
    }
}

/// Genres and mood mixes are built on workers, after the library scan. Their debug keys cannot be
/// filled from the library snapshot, so retry on each pump until the worker publishes. A fixture
/// with no mix leaves Mood empty; the page then shows its usual empty state.
fn fill_empty_feed_routes(app: &mut AtticApp) {
    let route = match app.router.current() {
        Route::Genre(key) if key.is_empty() => app
            .services
            .genres
            .genres()
            .and_then(|genres| genres.first().map(|genre| genre.key.clone()))
            .map(Route::Genre),
        Route::Mood(key) if key.is_empty() => {
            let feed = app.services.home.snapshot();
            if !feed.moods_built {
                None
            } else {
                feed.mood_mixes
                    .first()
                    .map(|mix| Route::Mood(mix.mood.id().to_owned()))
            }
        }
        _ => None,
    };
    if let Some(route) = route {
        app.router.replace_current(route);
        screenshot::note_change(app);
        app.ctx.request_repaint();
    }
}

fn awaiting_debug_route(app: &AtticApp) -> bool {
    match app.router.current() {
        Route::Genre(key) => key.is_empty() && app.services.genres.genres().is_none(),
        Route::Mood(key) => key.is_empty() && !app.services.home.snapshot().moods_built,
        _ => false,
    }
}

/// A debug screen can be requested before the first scan has found anything. Fill its empty key
/// from the scan result, so the route, menu and dialog all look up a real item.
fn resolve_debug_targets(app: &mut AtticApp, library: &Library) {
    let track = library.tracks.first().map(|track| &track.key);
    let album = library.albums.first().map(|album| &album.key);
    let artist = library.artists.first().map(|artist| &artist.key);
    let folder = library.folders.first().map(|folder| &folder.name);

    let route = match app.router.current().clone() {
        Route::Album(mut key) => {
            fill_key(&mut key, album);
            Some(Route::Album(key))
        }
        Route::Artist(mut key) => {
            fill_key(&mut key, artist);
            Some(Route::Artist(key))
        }
        Route::Folder(mut key) => {
            fill_key(&mut key, folder);
            Some(Route::Folder(key))
        }
        _ => None,
    };
    if let Some(route) = route {
        app.router.replace_current(route);
    }
    fill_empty_feed_routes(app);
    if let Some(PopupMenu::Track { key }) = &mut app.router.menu {
        fill_key(key, track);
    }
    match &mut app.router.dialog {
        Some(Dialog::Share { key }) | Some(Dialog::Language { key, .. }) => fill_key(key, track),
        Some(Dialog::PlaylistPicker { keys }) => {
            if let Some(key) = keys.first_mut() {
                fill_key(key, track);
            }
        }
        _ => {}
    }
}

/// Sends one new library snapshot to every service that keeps a copy.
fn apply_library(app: &mut AtticApp, library: &Library) {
    resolve_debug_targets(app, library);
    app.services
        .player
        .send(PlayerCommand::SetLibrary(Arc::new(library.clone())));
    app.services.equaliser.replace_library(library.clone());
    let gain = app.services.library.replay_gain();
    app.services.equaliser.replace_tags((*gain).clone());
    app.services.analysis.set_library(library.clone());
    app.services.genres.request_rebuild(library.clone());
    app.services.lyrics.sync_local(library.tracks.clone());
    app.services.radio.library_changed();
    app.services.home.library_changed();
    app.services.recap.library_changed();

    if !app.seeded_listens
        && !library.tracks.is_empty()
        && let Some(count) = app.debug.seed_listens
    {
        app.seeded_listens = true;
        super::debug_launch::seed_listens(&app.services.store, library, count);
        app.services.recap.refresh();
    }

    if !app.played_from_launch
        && let Some(index) = app.debug.play
        && !library.tracks.is_empty()
    {
        let start = index.min(library.tracks.len() - 1);
        app.played_from_launch = true;
        app.actions.push(AppAction::Play {
            keys: library
                .tracks
                .iter()
                .map(|track| track.key.clone())
                .collect(),
            start_index: start,
            context: None,
        });
    }
}

fn poll_native_dialogs(app: &mut AtticApp) {
    if let Some(pending) = app.pending.folders.take() {
        match pending.try_take() {
            Some(DialogOutcome::Selected(paths)) => {
                for path in paths {
                    if let Err(error) = app.services.library.add_folder(&path) {
                        log::warn!("cannot add {}: {error}", path.display());
                    } else {
                        let name = path.file_name().map_or_else(
                            || path.to_string_lossy().into_owned(),
                            |name| name.to_string_lossy().into_owned(),
                        );
                        app.router.snackbar(
                            attic_core::strings::DESKTOP_FOLDER_ADDED.replace("%1$s", &name),
                        );
                    }
                }
            }
            Some(DialogOutcome::Cancelled) => {}
            None => app.pending.folders = Some(pending),
        }
    }

    if let Some(pending) = app.pending.backup.take() {
        match pending.try_take() {
            Some(DialogOutcome::Selected(path)) => app.start_backup_save(path),
            Some(DialogOutcome::Cancelled) => {}
            None => app.pending.backup = Some(pending),
        }
    }

    if let Some((source, pending)) = app.pending.save_copy.take() {
        match pending.try_take() {
            Some(DialogOutcome::Selected(target)) => {
                let message = match std::fs::copy(&source, &target) {
                    Ok(_) => attic_core::strings::DESKTOP_MESSAGE_FILE_COPIED,
                    Err(error) => {
                        log::warn!(
                            "cannot copy {} to {}: {error}",
                            source.display(),
                            target.display()
                        );
                        attic_core::strings::DESKTOP_MESSAGE_SAVE_FILE_FAILED
                    }
                };
                app.router.snackbar(message);
            }
            Some(DialogOutcome::Cancelled) => {}
            None => app.pending.save_copy = Some((source, pending)),
        }
    }

    if let Some(pending) = app.pending.restore.take() {
        match pending.try_take() {
            Some(DialogOutcome::Selected(path)) => app.start_backup_read(path),
            Some(DialogOutcome::Cancelled) => {}
            None => app.pending.restore = Some(pending),
        }
    }
}

/// Folders dropped on the window join the library; audio files play as external tracks.
fn handle_dropped_files(app: &mut AtticApp) {
    let files: Vec<PathBuf> = app.pending_drops.lock().drain(..).collect();
    let mut folders = Vec::new();
    let mut audio = Vec::new();
    for path in files {
        if path.is_dir() {
            folders.push(path);
        } else if is_audio(&path) {
            audio.push(path);
        }
    }
    for path in folders {
        if let Err(error) = app.services.library.add_folder(&path) {
            log::warn!("cannot add the dropped folder {}: {error}", path.display());
        }
    }
    if !audio.is_empty() {
        app.actions.push(AppAction::PlayExternal { paths: audio });
    }
}

/// Applies launch arguments after the services exist.
pub fn apply_debug_launch(app: &mut AtticApp) {
    for folder in &app.debug.folders {
        if let Err(error) = app.services.library.add_folder(folder) {
            log::warn!("cannot add the launch folder {}: {error}", folder.display());
        }
    }
    if let Some(mode) = app.debug.theme {
        app.set_theme(mode);
    }
    if let Some(screen) = app.debug.screen.clone() {
        match screen {
            super::debug_launch::LaunchScreen::Tab(tab) => {
                app.router.select_tab(tab);
            }
            super::debug_launch::LaunchScreen::Route(route) => app.router.go(route),
            super::debug_launch::LaunchScreen::Overlay(overlay) => app.router.open_overlay(overlay),
            super::debug_launch::LaunchScreen::Dialog(Dialog::About) => app.about_window = true,
            super::debug_launch::LaunchScreen::Dialog(dialog) => app.router.open_dialog(dialog),
            super::debug_launch::LaunchScreen::Menu(menu) => {
                app.router.open_menu(menu);
                app.views.pending_debug_menu = true;
            }
            super::debug_launch::LaunchScreen::Window(window) => {
                if window == super::debug_launch::WindowDebug::Drop {
                    app.views.drop = Some(crate::screens::first_run::DropOverlay {
                        kind: crate::screens::first_run::DropKind::Folders,
                        name: "Music".to_owned(),
                        count: 1,
                    });
                    app.drop_until = None;
                }
                app.views.debug_window = Some(window);
            }
        }
    }
}

/// Reads the saved window state; `size` comes from the debug argument when one was given.
pub fn initial_window(
    store: &attic_store::Store,
    override_size: Option<WindowSize>,
) -> super::WindowState {
    let saved = store.window_size().ok().flatten();
    let size = override_size.or(saved).unwrap_or(WindowSize {
        width: 1280,
        height: 800,
    });
    super::WindowState {
        width: size.width.max(960),
        height: size.height.max(640),
        position: None,
        fullscreen: false,
        maximized: false,
    }
}

/// Runs the queued actions through the dispatcher.
pub fn drain_actions(app: &mut AtticApp) {
    let actions = std::mem::take(&mut app.actions);
    for action in actions {
        app.dispatch(action);
    }
    app.menu_seen.clear();
}

#[cfg(test)]
mod tests {
    use super::file_uri_path;

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn file_uris_are_percent_decoded() {
        assert_eq!(
            file_uri_path("file:///tmp/My%20Music/song%23one.mp3"),
            Some(std::path::PathBuf::from("/tmp/My Music/song#one.mp3"))
        );
        assert_eq!(
            file_uri_path("file:///tmp/caf%C3%A9.flac"),
            Some(std::path::PathBuf::from("/tmp/café.flac"))
        );
    }

    #[test]
    fn other_uri_schemes_are_ignored() {
        assert_eq!(file_uri_path("https://example.com/song.mp3"), None);
        assert_eq!(file_uri_path("http://example.com/song.mp3"), None);
        assert_eq!(file_uri_path("not a uri"), None);
        assert_eq!(file_uri_path(""), None);
    }

    use attic_core::strings;

    use super::{DownloadResult, lyrics_snackbar};

    #[test]
    fn lyrics_messages_name_the_song_and_use_the_shared_strings() {
        assert_eq!(
            "Saved lyrics for Iravu Rail",
            lyrics_snackbar("Iravu Rail", DownloadResult::Found)
        );
        assert_eq!(
            strings::fmt(strings::MESSAGE_NO_LYRICS_FOUND, &[&"Iravu Rail"]),
            lyrics_snackbar("Iravu Rail", DownloadResult::NotFound)
        );
        assert_eq!(
            strings::MESSAGE_LYRICS_OFFLINE,
            lyrics_snackbar("Iravu Rail", DownloadResult::Offline)
        );
    }

    use super::*;

    #[test]
    fn only_gaining_focus_is_a_focus_event() {
        assert!(focus_regained(&[egui::Event::WindowFocused(true)]));
        assert!(!focus_regained(&[egui::Event::WindowFocused(false)]));
        assert!(!focus_regained(&[egui::Event::PointerMoved(
            egui::Pos2::ZERO
        )]));
    }
}
