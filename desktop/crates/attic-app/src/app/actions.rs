//! Every user intent a screen can send, and the one dispatcher that applies it to the services.
//!
//! A screen never calls a service. It pushes an `AppAction` into the per-frame queue it is given;
//! the shell drains the queue after drawing and this module calls the real service methods.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::thread;

use attic_audio::eq::{EqCurve, EqTarget};
use attic_core::backup::{Backup, Interests, RestoreReport};
use attic_core::open_with::{OpenTarget, OpenWithResolver};
use attic_core::sleep_timer::SleepChoice;
use attic_platform::dialogs::PendingDialog;
use attic_store::settings::{ThemeMode, TransitionMode};
use crossbeam_channel::Sender;

use crate::model::settings::backup::{BackupStatus, BackupSummary, RestoreProblem};
use crate::route::{Dialog, Overlay, PopupMenu, Route, Tab};
use crate::services::backup::SongMatches;
use crate::services::player::{PlayerCommand, RadioSeed, RepeatMode};

use super::AtticApp;

pub(crate) const HELP_URL: &str = "https://github.com/srivathsanvenkateswaran/attic/wiki";
pub(crate) const PRIVACY_URL: &str =
    "https://github.com/srivathsanvenkateswaran/attic/blob/main/PRIVACY.md";
/// macOS's Files and Folders privacy pane, where folder access is granted.
pub(crate) const PRIVACY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";
pub(crate) const ISSUES_URL: &str = "https://github.com/srivathsanvenkateswaran/attic/issues";

/// One intent from a screen, a keyboard shortcut, a menu or a tray click.
#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    // Playing a collection.
    Play {
        keys: Vec<String>,
        start_index: usize,
        context: Option<String>,
    },
    /// Play a collection shuffled, keeping its first song in place.
    PlayShuffled {
        keys: Vec<String>,
        context: Option<String>,
    },
    /// Audio files opened from another app or dropped on the window.
    PlayExternal {
        paths: Vec<PathBuf>,
    },
    PlayNext {
        keys: Vec<String>,
    },
    AddToQueue {
        keys: Vec<String>,
    },
    TogglePlayPause,
    Next,
    Previous,
    JumpTo {
        index: usize,
    },
    RemoveAt {
        index: usize,
    },
    /// Put a queue entry directly after the song playing.
    MoveToPlayNext {
        index: usize,
    },
    Move {
        from: usize,
        to: usize,
    },
    ClearUpNext,

    // Transport.
    SeekTo {
        position_ms: i64,
    },
    SeekBy {
        delta_ms: i64,
    },
    SetVolume {
        volume: f32,
    },
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    SetRepeat {
        mode: RepeatMode,
    },
    SetSleepTimer(SleepChoice),

    // The user's library data.
    ToggleLike {
        key: String,
    },
    CreatePlaylist {
        name: String,
    },
    /// Create a playlist and put the picked songs in it in one step.
    CreatePlaylistWithSongs {
        name: String,
        keys: Vec<String>,
    },
    RenamePlaylist {
        id: i64,
        name: String,
    },
    DeletePlaylist {
        id: i64,
    },
    AddToPlaylist {
        id: i64,
        keys: Vec<String>,
    },
    RemoveFromPlaylist {
        id: i64,
        key: String,
    },
    ReorderPlaylist {
        id: i64,
        keys: Vec<String>,
    },
    /// The mood, genre and language picks from the interests screen.
    SaveInterests(Interests),
    /// A song's language corrected in the language picker.
    SetTrackLanguage {
        key: String,
        language: String,
    },

    // Radio and mixes.
    StartRadio {
        seed: RadioSeed,
    },
    SmartShuffle {
        base_keys: Vec<String>,
        context_name: String,
        keep_current: bool,
    },
    StopSmartShuffle,

    // Navigation and layers.
    Navigate(Route),
    SelectTab(Tab),
    Back,
    OpenOverlay(Overlay),
    CloseOverlay(Overlay),
    ToggleOverlay(Overlay),
    CloseTopmost,
    OpenDialog(Dialog),
    CloseDialog,
    /// Close a backup dialog and return the status to idle. Ignored while work runs.
    DismissBackup,
    OpenMenu(PopupMenu),
    CloseMenu,
    /// The restore dialog's confirm button.
    ConfirmRestore {
        apply_settings: bool,
    },
    Snackbar(String),

    // Equaliser and settings.
    SetEqualiserOn(bool),
    SetEqualiserCurve {
        target: EqTarget,
        curve: EqCurve,
    },
    ClearEqualiser {
        target: EqTarget,
    },
    SaveEqualiserPreset {
        name: String,
        curve: EqCurve,
    },
    RenameEqualiserPreset {
        id: i64,
        name: String,
    },
    DeleteEqualiserPreset {
        id: i64,
    },
    SetLevelling(bool),
    SetTransitions(TransitionMode),
    SetCrossfadeSeconds(i32),
    SetAutoplay(bool),
    SetTheme(ThemeMode),
    /// Finish the first run and open the app.
    FinishOnboarding,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleFullScreen,
    SearchFocus,
    /// Screens whose text field has focus set this, so Space and Escape stay in the field.
    TextFieldFocus(bool),

    // Library folders and backups.
    AddMusicFolder,
    RemoveMusicFolder {
        path: PathBuf,
    },
    RescanLibrary,
    BackUp,
    Restore,

    // Lyrics and analysis.
    DownloadLyrics,
    DownloadAllLyrics,
    CancelDownloadAll,
    AnalysisPause,
    AnalysisResume,
    AnalysisNowOnBattery,

    // System.
    ToggleMiniPopover,
    ShowPopover,
    ShowWindow,
    HideApp,
    HideOthers,
    ShowAll,
    OpenServices,
    MinimizeWindow,
    ZoomWindow,
    BringAllToFront,
    CloseWindow,
    Quit,
    OpenUrl(String),

    // Files and images handed to the operating system.
    /// Select a file or folder in the system's file manager.
    RevealInFolder(PathBuf),
    /// Put a file on the clipboard as a file, not as text.
    CopyFile(PathBuf),
    /// Write a copy of a file to a location the user picks.
    SaveFileCopy(PathBuf),
    /// Copy the Recap story's current card as a PNG.
    CopyRecapImage,
    /// Save the Recap story's current card as a PNG.
    SaveRecapImage,
}

impl AtticApp {
    /// Applies one action. Called from the per-frame drain in `ui`, on the main thread.
    pub(crate) fn dispatch(&mut self, action: AppAction) {
        match action {
            AppAction::Play {
                keys,
                start_index,
                context,
            } => {
                if !keys.is_empty() {
                    self.services.player.send(PlayerCommand::Play {
                        keys,
                        start_index,
                        context_name: context,
                        position_ms: 0,
                        shuffle: None,
                    });
                }
            }
            AppAction::PlayShuffled { keys, context } => {
                if !keys.is_empty() {
                    self.services.player.send(PlayerCommand::Play {
                        keys,
                        start_index: 0,
                        context_name: context,
                        position_ms: 0,
                        shuffle: Some(true),
                    });
                }
            }
            AppAction::PlayExternal { paths } => {
                let library = self.services.library.library();
                let folders: Vec<PathBuf> = self
                    .services
                    .library
                    .folders()
                    .into_iter()
                    .map(|folder| folder.path)
                    .collect();
                for path in paths {
                    match OpenWithResolver::resolve(&path, &folders, &library) {
                        OpenTarget::InLibrary(track) => {
                            self.services.player.send(PlayerCommand::Play {
                                keys: vec![track.key],
                                start_index: 0,
                                context_name: None,
                                position_ms: 0,
                                shuffle: None,
                            });
                        }
                        OpenTarget::NotInLibrary(file) => {
                            self.services
                                .player
                                .send(PlayerCommand::PlayExternal { key: file.key });
                        }
                        OpenTarget::Unsupported => {
                            log::warn!("cannot open a relative path: {}", path.display())
                        }
                    }
                }
            }
            AppAction::PlayNext { keys } => {
                self.services.player.send(PlayerCommand::PlayNext { keys })
            }
            AppAction::AddToQueue { keys } => {
                self.services
                    .player
                    .send(PlayerCommand::AddToQueue { keys });
                self.dispatch(AppAction::Snackbar(
                    attic_core::strings::MESSAGE_ADDED_TO_QUEUE.to_owned(),
                ));
            }
            AppAction::TogglePlayPause => self.services.player.send(PlayerCommand::PlayPause),
            AppAction::Next => self.services.player.send(PlayerCommand::Next),
            AppAction::Previous => self.services.player.send(PlayerCommand::Previous),
            AppAction::JumpTo { index } => {
                self.services.player.send(PlayerCommand::JumpTo { index })
            }
            AppAction::RemoveAt { index } => {
                self.services.player.send(PlayerCommand::RemoveAt { index })
            }
            AppAction::MoveToPlayNext { index } => {
                let keys = self.services.player.state().keys;
                if let Some(key) = keys.get(index).cloned() {
                    self.services.player.send(PlayerCommand::RemoveAt { index });
                    self.services
                        .player
                        .send(PlayerCommand::PlayNext { keys: vec![key] });
                }
            }
            AppAction::Move { from, to } => {
                self.services.player.send(PlayerCommand::Move { from, to })
            }
            AppAction::ClearUpNext => self.services.player.send(PlayerCommand::ClearUpNext),
            AppAction::SeekTo { position_ms } => self
                .services
                .player
                .send(PlayerCommand::SeekTo { position_ms }),
            AppAction::SeekBy { delta_ms } => self
                .services
                .player
                .send(PlayerCommand::SeekBy { delta_ms }),
            AppAction::SetVolume { volume } => {
                let volume = if volume.is_finite() {
                    volume.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.services.player.send(PlayerCommand::SetVolume(volume));
            }
            AppAction::VolumeUp => {
                let next = (self.services.player.state().volume + 0.05).clamp(0.0, 1.0);
                self.services.player.send(PlayerCommand::SetVolume(next));
            }
            AppAction::VolumeDown => {
                let next = (self.services.player.state().volume - 0.05).clamp(0.0, 1.0);
                self.services.player.send(PlayerCommand::SetVolume(next));
            }
            AppAction::ToggleMute => {
                let current = self.services.player.state().volume;
                if current > 0.0 {
                    self.volume_before_mute = Some(current);
                    self.services.player.send(PlayerCommand::SetVolume(0.0));
                } else {
                    let restore = self.volume_before_mute.unwrap_or(1.0);
                    self.volume_before_mute = None;
                    self.services.player.send(PlayerCommand::SetVolume(restore));
                }
            }
            AppAction::ToggleShuffle => self.services.player.send(PlayerCommand::ToggleShuffle),
            AppAction::CycleRepeat => self.services.player.send(PlayerCommand::CycleRepeat),
            AppAction::SetRepeat { mode } => {
                self.services.player.send(PlayerCommand::SetRepeat(mode))
            }
            AppAction::SetSleepTimer(choice) => self
                .services
                .player
                .send(PlayerCommand::SetSleepTimer(choice)),

            AppAction::ToggleLike { key } => {
                if let Err(error) = self.services.user_data.toggle_like(&key) {
                    log::warn!("cannot change a like: {error}");
                }
            }
            AppAction::CreatePlaylist { name } => {
                match self.services.user_data.create_playlist(&name) {
                    Ok(id) => self.router.go(Route::Playlist(id)),
                    Err(error) => log::warn!("cannot create a playlist: {error}"),
                }
            }
            AppAction::CreatePlaylistWithSongs { name, keys } => {
                match self.services.user_data.create_playlist(&name) {
                    Ok(id) => {
                        if let Err(error) = self.services.user_data.add_to_playlist(id, &keys) {
                            log::warn!("cannot add songs to the new playlist: {error}");
                        }
                        self.router.go(Route::Playlist(id));
                    }
                    Err(error) => log::warn!("cannot create a playlist: {error}"),
                }
            }
            AppAction::RenamePlaylist { id, name } => {
                if let Err(error) = self.services.user_data.rename_playlist(id, &name) {
                    log::warn!("cannot rename a playlist: {error}");
                }
            }
            AppAction::DeletePlaylist { id } => {
                if let Err(error) = self.services.user_data.delete_playlist(id) {
                    log::warn!("cannot delete a playlist: {error}");
                }
                self.router.close_dialog();
            }
            AppAction::AddToPlaylist { id, keys } => {
                match self.services.user_data.add_to_playlist(id, &keys) {
                    Ok(added) => {
                        let name = self
                            .services
                            .user_data
                            .snapshot()
                            .playlist(id)
                            .map_or_else(|| String::from("playlist"), |item| item.name.clone());
                        let _ = added;
                        self.router.snackbar(
                            attic_core::strings::MESSAGE_ADDED_TO_PLAYLIST.replace("%1$s", &name),
                        );
                    }
                    Err(error) => log::warn!("cannot add songs to a playlist: {error}"),
                }
                self.router.close_dialog();
            }
            AppAction::RemoveFromPlaylist { id, key } => {
                if let Err(error) = self.services.user_data.remove_from_playlist(id, &key) {
                    log::warn!("cannot remove a song from a playlist: {error}");
                }
            }
            AppAction::ReorderPlaylist { id, keys } => {
                if let Err(error) = self.services.user_data.reorder_playlist(id, &keys) {
                    log::warn!("cannot reorder a playlist: {error}");
                }
            }
            AppAction::SaveInterests(mut interests) => {
                if interests.updated_at == 0 {
                    interests.updated_at = jiff::Timestamp::now().as_millisecond();
                }
                if let Err(error) = self.services.store.set_interests(&interests) {
                    log::warn!("cannot save the interests: {error}");
                }
            }
            AppAction::SetTrackLanguage { key, language } => {
                if let Err(error) = self.services.user_data.set_language(&key, &language) {
                    log::warn!("cannot save a song's language: {error}");
                }
            }

            AppAction::StartRadio { seed } => {
                self.services
                    .player
                    .send(PlayerCommand::StartRadio { seed });
            }
            AppAction::SmartShuffle {
                base_keys,
                context_name,
                keep_current,
            } => self.services.player.send(PlayerCommand::StartSmartShuffle {
                base_keys,
                context_name,
                keep_current,
            }),
            AppAction::StopSmartShuffle => {
                self.services.player.send(PlayerCommand::StopSmartShuffle)
            }

            AppAction::Navigate(route) => self.router.go(route),
            AppAction::SelectTab(tab) => {
                if self.router.select_tab(tab) {
                    for name in tab.page_scroll_ids() {
                        attic_kit::scroll_to(&self.ctx, egui::Id::NULL.with(*name), 0.0);
                    }
                }
            }
            AppAction::Back => {
                self.router.back();
            }
            AppAction::OpenOverlay(overlay) => {
                self.router.open_overlay(overlay);
                follow_overlay_panel(self, overlay);
            }
            AppAction::CloseOverlay(overlay) => self.router.close_overlay(overlay),
            AppAction::ToggleOverlay(overlay) => {
                self.router.toggle_overlay(overlay);
                if self.router.has_overlay(overlay) {
                    follow_overlay_panel(self, overlay);
                }
            }
            AppAction::CloseTopmost => {
                if self.router.menu.is_none()
                    && self.router.dialog.as_ref().is_some_and(Dialog::is_backup)
                {
                    self.dismiss_backup();
                } else {
                    self.router.close_topmost();
                }
            }
            AppAction::OpenDialog(Dialog::About) => super::about_window::open(self),
            AppAction::OpenDialog(dialog) => self.router.open_dialog(dialog),
            AppAction::CloseDialog => {
                if self.router.dialog.as_ref().is_some_and(Dialog::is_backup) {
                    self.dismiss_backup();
                } else {
                    self.router.close_dialog();
                }
            }
            AppAction::DismissBackup => self.dismiss_backup(),
            AppAction::OpenMenu(menu) => {
                if let Some(anchor) = menu_anchor(&menu, &self.ctx) {
                    self.views.song_menu.anchor = anchor;
                    attic_kit::open_menu(&self.ctx, crate::screens::song_menu::menu_id(), anchor);
                }
                self.router.open_menu(menu);
            }
            AppAction::CloseMenu => self.router.close_menu(),
            AppAction::ConfirmRestore { apply_settings } => {
                self.start_backup_restore(apply_settings);
            }
            AppAction::Snackbar(message) => self.router.snackbar(message),

            AppAction::SetEqualiserOn(on) => {
                if let Err(error) = self.services.equaliser.set_on(on) {
                    log::warn!("cannot switch the equaliser: {error}");
                }
            }
            AppAction::SetEqualiserCurve { target, curve } => {
                if let Err(error) = self.services.equaliser.set(target, curve) {
                    log::warn!("cannot save an equaliser curve: {error}");
                }
            }
            AppAction::ClearEqualiser { target } => {
                if let Err(error) = self.services.equaliser.clear(target) {
                    log::warn!("cannot clear an equaliser curve: {error}");
                }
            }
            AppAction::SaveEqualiserPreset { name, curve } => {
                if let Err(error) = self.services.equaliser.save_preset(&name, curve) {
                    log::warn!("cannot save an equaliser preset: {error}");
                }
            }
            AppAction::RenameEqualiserPreset { id, name } => {
                if let Err(error) = self.services.equaliser.rename_preset(id, &name) {
                    log::warn!("cannot rename an equaliser preset: {error}");
                }
            }
            AppAction::DeleteEqualiserPreset { id } => {
                if let Err(error) = self.services.equaliser.delete_preset(id) {
                    log::warn!("cannot delete an equaliser preset: {error}");
                }
            }
            AppAction::SetLevelling(on) => {
                if let Err(error) = self.services.equaliser.set_levelling(on) {
                    log::warn!("cannot switch volume levelling: {error}");
                }
            }
            AppAction::SetTransitions(mode) => {
                if let Err(error) = self.services.store.set_transition_mode(mode) {
                    log::warn!("cannot save the transition mode: {error}");
                }
                self.services.player.send(PlayerCommand::SettingsChanged);
            }
            AppAction::SetCrossfadeSeconds(seconds) => {
                if let Err(error) = self.services.store.set_crossfade_seconds(seconds) {
                    log::warn!("cannot save the crossfade length: {error}");
                }
                self.services.player.send(PlayerCommand::SettingsChanged);
            }
            AppAction::SetAutoplay(on) => {
                if let Err(error) = self.services.store.set_autoplay(on) {
                    log::warn!("cannot save autoplay: {error}");
                }
                self.services.player.send(PlayerCommand::SettingsChanged);
            }
            AppAction::SetTheme(mode) => {
                if let Err(error) = self.services.store.set_theme_mode(mode) {
                    log::warn!("cannot save the theme: {error}");
                } else {
                    self.set_theme(mode);
                }
            }
            AppAction::ZoomIn => self.zoom_by(0.1),
            AppAction::ZoomOut => self.zoom_by(-0.1),
            AppAction::ZoomReset => self.ctx.set_zoom_factor(1.0),
            AppAction::ToggleFullScreen => {
                let full_screen = self.window.fullscreen;
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full_screen));
                self.window.fullscreen = !full_screen;
            }
            AppAction::SearchFocus => {
                self.router.select_tab(Tab::Search);
                self.search_focus = true;
            }
            AppAction::TextFieldFocus(focused) => self.text_field_focused = focused,
            AppAction::FinishOnboarding => {
                if let Err(error) = self.services.store.set_onboarding_done(true) {
                    log::warn!("cannot save the first-run decision: {error}");
                }
                self.router.pop_to_root();
            }

            AppAction::AddMusicFolder => {
                self.pending.folders = Some(attic_platform::dialogs::pick_music_folders());
            }
            AppAction::RemoveMusicFolder { path } => {
                if let Err(error) = self.services.library.remove_folder(&path) {
                    log::warn!("cannot remove a music folder: {error}");
                }
                self.router.close_dialog();
            }
            AppAction::RescanLibrary => self.services.library.rescan(),
            AppAction::BackUp => {
                if self.backup_status == BackupStatus::Idle && self.pending.backup.is_none() {
                    self.pending.backup = Some(attic_platform::dialogs::save_backup(
                        attic_platform::dialogs::suggested_backup_name(),
                    ));
                }
            }
            AppAction::Restore => {
                if self.backup_status == BackupStatus::Idle && self.pending.restore.is_none() {
                    self.pending.restore = Some(attic_platform::dialogs::open_backup());
                }
            }

            AppAction::DownloadLyrics => self.services.lyrics.download(),
            AppAction::DownloadAllLyrics => {
                let tracks = self.services.library.library().tracks.clone();
                self.services.lyrics.download_all(tracks);
            }
            AppAction::CancelDownloadAll => self.services.lyrics.cancel_download_all(),
            AppAction::AnalysisPause => self.services.analysis.pause(),
            AppAction::AnalysisResume => self.services.analysis.resume(),
            AppAction::AnalysisNowOnBattery => self.services.analysis.analyse_now_on_battery(),

            AppAction::ToggleMiniPopover => {
                self.router.mini_popover = !self.router.mini_popover;
                if self.window_hidden {
                    super::platform::reveal_window(self);
                }
            }
            AppAction::ShowPopover => self.router.mini_popover = true,
            AppAction::ShowWindow => {
                super::platform::reveal_window(self);
                self.router.mini_popover = false;
            }
            AppAction::HideApp => self
                .ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false)),
            AppAction::HideOthers | AppAction::OpenServices | AppAction::BringAllToFront => {
                log::debug!("the operating system handles this command");
            }
            AppAction::ShowAll => super::platform::reveal_window(self),
            AppAction::MinimizeWindow => {
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            AppAction::ZoomWindow => {
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(!self.window.maximized));
                self.window.maximized = !self.window.maximized;
            }
            AppAction::CloseWindow => {
                #[cfg(target_os = "macos")]
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                #[cfg(not(target_os = "macos"))]
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            AppAction::Quit => {
                self.quitting = true;
                self.services.player.send(PlayerCommand::Stop);
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            AppAction::OpenUrl(url) => {
                if let Err(error) = attic_platform::open_url::open(&url) {
                    log::warn!("cannot open {url}: {error}");
                }
            }
            AppAction::RevealInFolder(path) => {
                if let Err(error) = attic_platform::reveal::reveal(&path) {
                    log::warn!(
                        "cannot show {} in the file manager: {error}",
                        path.display()
                    );
                    self.router
                        .snackbar(attic_core::strings::DESKTOP_SHOW_IN_FILE_MANAGER_FAILED);
                }
            }
            AppAction::CopyFile(path) => match attic_platform::clipboard::copy_file(&path) {
                Ok(()) => self
                    .router
                    .snackbar(attic_core::strings::DESKTOP_MESSAGE_FILE_COPIED),
                Err(error) => {
                    log::warn!("cannot copy {}: {error}", path.display());
                    self.router
                        .snackbar(attic_core::strings::DESKTOP_MESSAGE_COPY_FAILED);
                }
            },
            AppAction::SaveFileCopy(path) => {
                let name = path.file_name().map_or_else(
                    || path.to_string_lossy().into_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let dialog = attic_platform::dialogs::save_file_copy(
                    name.clone(),
                    attic_core::strings::DESKTOP_SHARE_SAVE_COPY,
                );
                self.pending.save_copy = Some((path, dialog));
            }
            AppAction::CopyRecapImage => {
                super::share_image::share_recap_card(self, super::share_image::ShareKind::Copy);
            }
            AppAction::SaveRecapImage => {
                super::share_image::share_recap_card(self, super::share_image::ShareKind::Save);
            }
        }
    }

    fn zoom_by(&self, delta: f32) {
        let next = (self.ctx.zoom_factor() + delta).clamp(0.8, 2.0);
        self.ctx.set_zoom_factor(next);
    }
}

/// Progress sent from a backup job to `wiring::pump`. The job owns the file work; the main thread
/// only applies the status change and the message that goes with it.
pub(crate) enum BackupEvent {
    Saved {
        ok: bool,
    },
    Ready {
        /// Boxed to keep the small progress events cheap to move through the channel.
        backup: Box<Backup>,
        summary: BackupSummary,
    },
    ReadFailed(RestoreProblem),
    Restored {
        report: RestoreReport,
    },
    RestoreFailed(RestoreProblem),
}

/// Runs one backup job on its own thread and posts the result back. Every slow step uses this, so
/// a 64 MB read never holds up a frame.
pub(crate) fn spawn_backup_job(
    tx: Sender<BackupEvent>,
    job: impl FnOnce() -> BackupEvent + Send + 'static,
) {
    thread::spawn(move || {
        if tx.send(job()).is_err() {
            log::warn!("the app stopped before a backup job finished");
        }
    });
}

impl AtticApp {
    /// Writes the chosen file off the UI thread. Only `Idle` starts a second job.
    pub(super) fn start_backup_save(&mut self, path: PathBuf) {
        let Some(next) = self.backup_status.clone().begin_save() else {
            return;
        };
        self.backup_status = next;
        self.router.open_dialog(Dialog::BackupProgress);
        let service = self.services.backup.clone();
        let tx = self.backup_tx.clone();
        spawn_backup_job(tx, move || {
            let ok = match service.write_to(&path) {
                Ok(()) => true,
                Err(error) => {
                    log::warn!("cannot save a backup: {error}");
                    false
                }
            };
            BackupEvent::Saved { ok }
        });
    }

    /// Reads the chosen file off the UI thread and prepares the question.
    pub(super) fn start_backup_read(&mut self, path: PathBuf) {
        let Some(next) = self.backup_status.clone().begin_read() else {
            return;
        };
        self.backup_status = next;
        self.router.open_dialog(Dialog::BackupProgress);
        let service = self.services.backup.clone();
        let tx = self.backup_tx.clone();
        spawn_backup_job(tx, move || match service.read_from(&path) {
            Ok(backup) => BackupEvent::Ready {
                summary: BackupSummary::of(&backup),
                backup: Box::new(backup),
            },
            Err(error) => {
                log::warn!("cannot read the backup: {error}");
                BackupEvent::ReadFailed(error.problem())
            }
        });
    }

    /// Closes the question, result or problem. A running job keeps its progress dialog.
    pub(super) fn dismiss_backup(&mut self) {
        let can_close = !self.backup_status.ui().busy();
        if let Some(next) = self.backup_status.clone().dismiss() {
            self.backup_status = next;
            self.pending_backup = None;
        }
        if can_close {
            self.router.close_dialog();
        }
    }

    /// Merges the file the person just confirmed. The library is captured before the job starts so
    /// the worker never has to reach back into an app service.
    pub(super) fn start_backup_restore(&mut self, apply_settings: bool) {
        let Some(next) = self.backup_status.clone().begin_restore() else {
            return;
        };
        let Some(backup) = self.pending_backup.take() else {
            log::warn!("the backup to restore is gone");
            self.backup_status = BackupStatus::Idle;
            return;
        };
        self.backup_status = next;
        self.router.open_dialog(Dialog::BackupProgress);
        let service = self.services.backup.clone();
        let library = self.services.library.library();
        let tx = self.backup_tx.clone();
        spawn_backup_job(tx, move || {
            match service.restore_library(&backup, &library, apply_settings) {
                Ok(mut report) => {
                    let keys: BTreeSet<String> = library.track_by_key.keys().cloned().collect();
                    let matches = SongMatches::of(&backup, &keys);
                    report.songs_matched = i32::try_from(matches.matched.len()).unwrap_or(i32::MAX);
                    report.songs_missing = i32::try_from(matches.missing.len()).unwrap_or(i32::MAX);
                    BackupEvent::Restored { report }
                }
                Err(error) => {
                    log::warn!("cannot restore a backup: {error}");
                    BackupEvent::RestoreFailed(error.problem())
                }
            }
        });
    }
}

/// Where a keyboard or shell command opens the song menu.
fn menu_anchor(menu: &PopupMenu, ctx: &egui::Context) -> Option<attic_kit::MenuAnchor> {
    let at = ctx.input(|input| input.pointer.latest_pos().unwrap_or(egui::Pos2::ZERO));
    match menu {
        PopupMenu::Track { .. } | PopupMenu::QueueRow { .. } => {
            Some(attic_kit::MenuAnchor::AtPointer(at))
        }
    }
}

/// Now Playing shows the queue or lyrics in its end half when both are open.
fn follow_overlay_panel(app: &mut AtticApp, overlay: Overlay) {
    use crate::model::now_playing::NowPlayingPanel;
    if !app.router.has_overlay(Overlay::NowPlaying) {
        return;
    }
    app.views.now_playing_panel = match overlay {
        Overlay::Queue => NowPlayingPanel::UpNext,
        Overlay::Lyrics => NowPlayingPanel::Lyrics,
        Overlay::NowPlaying | Overlay::Recap => return,
    };
}

/// Helper for the stateful dialogs opened from the native file pickers.
#[derive(Default)]
pub(crate) struct PendingFiles {
    pub folders: Option<PendingDialog<Vec<PathBuf>>>,
    pub backup: Option<PendingDialog<PathBuf>>,
    pub restore: Option<PendingDialog<PathBuf>>,
    /// The source file and its save dialog, while the user picks a destination.
    pub save_copy: Option<(PathBuf, PendingDialog<PathBuf>)>,
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Once;
    use std::time::{Duration, Instant};

    use attic_store::Store;
    use attic_store::settings::ThemeMode;

    use super::*;
    use crate::app::{DebugLaunch, PlatformHandles, WindowState};
    use crate::route::{Overlay, PopupMenu, Route, Tab};
    use crate::services::Services;

    static HOME: Once = Once::new();

    fn test_app() -> (AtticApp, tempfile::TempDir) {
        HOME.call_once(|| {
            let root = tempfile::tempdir().expect("a temporary home");
            unsafe { std::env::set_var("ATTIC_HOME", root.keep()) };
        });
        let root = tempfile::tempdir().expect("a temporary cache");
        let store = Store::open(Path::new(":memory:")).expect("an in-memory store");
        let services =
            Services::with_store_and_cache(store, root.path().join("cache")).expect("services");
        let app = AtticApp::assemble(
            services,
            egui::Context::default(),
            DebugLaunch::default(),
            WindowState {
                width: 1280,
                height: 800,
                position: None,
                fullscreen: false,
                maximized: false,
            },
            ThemeMode::Dark,
            PlatformHandles {
                menu: None,
                tray: None,
                media: None,
            },
        );
        (app, root)
    }

    fn wait_for(mut ready: impl FnMut() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if ready() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        ready()
    }

    fn viewport_commands(ctx: &egui::Context) -> Vec<egui::ViewportCommand> {
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        output
            .viewport_output
            .remove(&egui::ViewportId::ROOT)
            .expect("the root viewport")
            .commands
    }

    #[test]
    fn a_hidden_window_comes_back_with_the_show_commands() {
        let (mut app, _root) = test_app();
        app.window_hidden = true;
        super::super::platform::reveal_window(&mut app);
        assert!(!app.window_hidden);
        assert!(
            viewport_commands(&app.ctx)
                .starts_with(&super::super::platform::show_window_commands())
        );
    }

    #[test]
    fn opening_from_the_tray_or_the_menu_reveals_a_hidden_window() {
        let (mut app, _root) = test_app();
        app.window_hidden = true;
        app.dispatch(AppAction::ToggleMiniPopover);
        assert!(!app.window_hidden);
        assert!(
            viewport_commands(&app.ctx)
                .starts_with(&super::super::platform::show_window_commands())
        );

        let (mut app, _root) = test_app();
        app.window_hidden = true;
        app.dispatch(AppAction::ShowWindow);
        assert!(!app.window_hidden);
        assert!(!app.router.mini_popover);
        assert!(
            viewport_commands(&app.ctx)
                .starts_with(&super::super::platform::show_window_commands())
        );
    }

    #[test]
    fn quit_marks_the_app_as_quitting_before_closing() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::Quit);
        assert!(app.quitting);
        assert!(viewport_commands(&app.ctx).contains(&egui::ViewportCommand::Close));
    }

    #[test]
    fn navigation_and_layers_dispatch_to_real_state() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::Navigate(Route::Album("album".into())));
        assert_eq!(app.router.current(), &Route::Album("album".into()));
        app.dispatch(AppAction::SelectTab(Tab::Library));
        assert_eq!(app.router.tab, Tab::Library);
        app.dispatch(AppAction::Back);
        assert_eq!(app.router.current(), &Route::Tab(Tab::Library));

        app.dispatch(AppAction::OpenOverlay(Overlay::NowPlaying));
        app.dispatch(AppAction::OpenDialog(Dialog::SleepTimer));
        app.dispatch(AppAction::OpenMenu(PopupMenu::QueueRow { index: 0 }));
        assert!(app.router.has_overlay(Overlay::NowPlaying));
        assert_eq!(app.router.dialog, Some(Dialog::SleepTimer));
        assert_eq!(app.router.menu, Some(PopupMenu::QueueRow { index: 0 }));
        app.dispatch(AppAction::CloseTopmost);
        assert!(app.router.menu.is_none());
        assert_eq!(app.router.dialog, Some(Dialog::SleepTimer));
        app.dispatch(AppAction::CloseDialog);
        app.dispatch(AppAction::CloseOverlay(Overlay::NowPlaying));
        assert!(app.router.overlays.is_empty());
    }

    #[test]
    fn user_data_actions_reach_the_store() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::ToggleLike {
            key: "Music/One.mp3".into(),
        });
        app.services.user_data.refresh().expect("a refresh");
        assert!(app.services.user_data.snapshot().is_liked("Music/One.mp3"));
        app.dispatch(AppAction::ToggleLike {
            key: "Music/One.mp3".into(),
        });
        app.services.user_data.refresh().expect("a refresh");
        assert!(!app.services.user_data.snapshot().is_liked("Music/One.mp3"));

        app.dispatch(AppAction::CreatePlaylist {
            name: " Road trip ".into(),
        });
        app.services.user_data.refresh().expect("a refresh");
        let playlists = app.services.user_data.snapshot().playlists.clone();
        let id = playlists[0].id;
        assert_eq!(playlists[0].name, "Road trip");

        app.dispatch(AppAction::AddToPlaylist {
            id,
            keys: vec!["Music/One.mp3".into()],
        });
        assert_eq!(
            app.services
                .user_data
                .playlist_keys(id)
                .expect("playlist keys"),
            vec!["Music/One.mp3".to_owned()]
        );
        app.dispatch(AppAction::RemoveFromPlaylist {
            id,
            key: "Music/One.mp3".into(),
        });
        assert!(
            app.services
                .user_data
                .playlist_keys(id)
                .expect("playlist keys")
                .is_empty()
        );
        app.dispatch(AppAction::RenamePlaylist {
            id,
            name: "Longer trip".into(),
        });
        app.dispatch(AppAction::ReorderPlaylist { id, keys: vec![] });
        app.dispatch(AppAction::DeletePlaylist { id });
        assert!(
            app.services
                .user_data
                .playlists()
                .expect("playlists")
                .is_empty()
        );
    }

    #[test]
    fn transport_actions_reach_the_player() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::SetVolume { volume: 2.0 });
        assert!(wait_for(|| (app.services.player.state().volume - 1.0)
            .abs()
            < 0.001));
        app.dispatch(AppAction::ToggleMute);
        assert!(wait_for(|| app.services.player.state().volume == 0.0));
        app.dispatch(AppAction::ToggleMute);
        assert!(wait_for(|| (app.services.player.state().volume - 1.0)
            .abs()
            < 0.001));
        app.dispatch(AppAction::SetRepeat {
            mode: crate::services::player::RepeatMode::All,
        });
        assert!(wait_for(
            || app.services.player.state().repeat == crate::services::player::RepeatMode::All
        ));
        app.dispatch(AppAction::TextFieldFocus(true));
        assert!(app.text_field_focused);
    }

    #[test]
    fn theme_and_snackbar_actions_apply_without_a_native_menu() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::SetTheme(ThemeMode::Light));
        assert!(!app.dark);
        app.dispatch(AppAction::Snackbar("Saved".into()));
        assert_eq!(app.router.snackbars[0].message, "Saved");
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_read_does_not_hold_up_a_frame() {
        use std::process::Command;

        use crate::model::settings::backup::BackupStatus;
        use crate::services::backup::RestoreProblem;

        let (mut app, root) = test_app();
        // A pipe holds the read open until a writer finishes. The app starts the read and returns;
        // the worker is still inside `read_from` while the next frame is drawn.
        let file = root.path().join("slow.json");
        assert!(
            Command::new("mkfifo")
                .arg(&file)
                .status()
                .expect("mkfifo")
                .success()
        );
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            std::fs::write(file, b"not a backup").expect("write to the pipe");
        });

        let started = Instant::now();
        app.start_backup_read(root.path().join("slow.json"));
        assert!(
            started.elapsed() < Duration::from_millis(150),
            "starting a read took {:?}",
            started.elapsed()
        );
        assert_eq!(BackupStatus::Reading, app.backup_status);

        let ctx = app.ctx.clone();
        let frame = Instant::now();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(1280.0, 800.0),
                )),
                ..egui::RawInput::default()
            },
            |ui| super::super::draw::ui(&mut app, ui),
        );
        output.textures_delta.clear();
        assert!(
            frame.elapsed() < Duration::from_millis(200),
            "a frame took {:?} while a backup was being read",
            frame.elapsed()
        );
        writer.join().expect("the writer finished");
        assert!(wait_for(|| {
            super::super::wiring::pump(&mut app);
            app.backup_status
                == BackupStatus::Failed {
                    problem: RestoreProblem::NotABackup,
                }
        }));
    }

    #[test]
    fn interests_and_language_actions_reach_the_store() {
        let (mut app, _root) = test_app();
        app.dispatch(AppAction::SaveInterests(Interests {
            moods: vec!["Calm".into()],
            genres: vec!["Jazz".into()],
            languages: vec!["en".into()],
            updated_at: 0,
        }));
        let saved = app.services.store.interests().expect("saved interests");
        assert_eq!(saved.moods, vec!["Calm"]);
        assert!(saved.updated_at > 0);

        app.dispatch(AppAction::SetTrackLanguage {
            key: "Music/One.mp3".into(),
            language: "fr".into(),
        });
        app.services.user_data.refresh().expect("a refresh");
        assert_eq!(
            app.services.user_data.snapshot().language("Music/One.mp3"),
            Some("fr")
        );
    }
}
