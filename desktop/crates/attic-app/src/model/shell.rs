//! Port of ui/model/ShellModel.kt, RootModel.kt and UiModel.kt.
//!
//! The desktop shell has no navigation controller, snackbar host or activity-result launcher: the
//! app owns those. This model says which destination is lit, which overlays cover it, what the rail's
//! two indicators show, and how the player bar and menu-bar mini player read. The window-level
//! states replace Android's permission gate; a desktop has music folders instead of a media index.

use std::path::PathBuf;

use attic_core::models::Library;
use attic_core::strings;

use crate::services::analysis::{AnalysisSnapshot, AnalysisState};
use crate::services::home::Feed;
use crate::services::library::{CoverKey, FolderState, ScanStatus};
use crate::services::player::{EqPill, PlayerState};
use crate::services::user_data::UserDataSnapshot;

/// Group a count the way the copy does: 1,197 songs, not 1197.
pub fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let (sign, rest) = match digits.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", digits.as_str()),
    };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    out.push_str(sign);
    for (index, digit) in rest.chars().enumerate() {
        if index > 0 && (rest.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Fill a plural template with one grouped count.
fn count(n: i64, template: &str) -> String {
    strings::fmt(template, &[&grouped(n)])
}

/// Format a duration as `ui/Components.kt` · `formatDuration` does. Minutes are not folded into
/// hours, so 75 minutes reads "75:00"; negative and sub-second values read "0:00".
pub fn format_duration(ms: i64) -> String {
    let seconds = (ms / 1000).max(0);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// A destination in the rail. The app maps the selected tab to one, so a page pushed under a tab
/// keeps that tab's item lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Home,
    Search,
    Library,
    Settings,
}

/// One rail item: its label, the symbol's icon name, where it leads, and whether it sits at the
/// rail's foot instead of under the mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavItem {
    pub label: &'static str,
    pub symbol: &'static str,
    pub destination: Destination,
    pub foot: bool,
}

/// The four destinations the 96-wide rail always shows: Home, Search and Library under the mark,
/// Settings at the foot above the indicators.
pub fn rail_items() -> Vec<NavItem> {
    vec![
        NavItem {
            label: strings::TAB_HOME,
            symbol: "home",
            destination: Destination::Home,
            foot: false,
        },
        NavItem {
            label: strings::TAB_SEARCH,
            symbol: "search",
            destination: Destination::Search,
            foot: false,
        },
        NavItem {
            label: strings::TAB_LIBRARY,
            symbol: "library_music",
            destination: Destination::Library,
            foot: false,
        },
        NavItem {
            label: strings::SETTINGS,
            symbol: "settings",
            destination: Destination::Settings,
            foot: true,
        },
    ]
}

/// Which overlay covers the destination. Now Playing and Lyrics need a current song to open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlays {
    pub now_playing: bool,
    pub queue: bool,
    pub lyrics: bool,
}

/// The glyph in the analysis indicator's ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalysisGlyph {
    GraphicEq,
    Pause,
    Check,
}

/// Everything the indicator's pop-over and tooltip show for one analysis state.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisCard {
    pub glyph: AnalysisGlyph,
    pub fraction: f32,
    pub tooltip: String,
    pub tooltip_detail: Option<String>,
    /// The pop-over's title.
    pub title: String,
    /// The grouped "%1$s of %2$s songs" line, absent once the run is done.
    pub count: Option<String>,
    /// The second line under the count while waiting for mains power.
    pub note: Option<String>,
    pub body: &'static str,
    pub button: Option<&'static str>,
}

/// The rail's foot has no indicator while analysis is idle.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisIndicator {
    Hidden,
    Running(AnalysisCard),
    Paused(AnalysisCard),
    Waiting(AnalysisCard),
    Done(AnalysisCard),
}

/// Maps [`AnalysisSnapshot`] to the indicator, its tooltip and its pop-over copy.
pub fn build_analysis(snapshot: &AnalysisSnapshot) -> AnalysisIndicator {
    let done = grouped(snapshot.done as i64);
    let total = grouped(snapshot.total as i64);
    let count = || count_string(snapshot.done as i64, snapshot.total as i64);
    let progress = || strings::fmt(strings::ANALYSIS_NOTIFICATION_PROGRESS, &[&done, &total]);
    let privacy = strings::DESKTOP_SETTINGS_RADIO_PRIVACY;

    match snapshot.state {
        AnalysisState::Idle => AnalysisIndicator::Hidden,
        AnalysisState::Running => AnalysisIndicator::Running(AnalysisCard {
            glyph: AnalysisGlyph::GraphicEq,
            fraction: snapshot.fraction(),
            tooltip: strings::ANALYSIS_NOTIFICATION_TITLE.to_owned(),
            tooltip_detail: Some(progress()),
            title: strings::ANALYSIS_NOTIFICATION_TITLE.to_owned(),
            count: Some(count()),
            note: None,
            body: privacy,
            button: Some(strings::PAUSE),
        }),
        AnalysisState::Paused => AnalysisIndicator::Paused(AnalysisCard {
            glyph: AnalysisGlyph::Pause,
            fraction: snapshot.fraction(),
            tooltip: strings::DESKTOP_ANALYSIS_PAUSED_TITLE.to_owned(),
            tooltip_detail: Some(progress()),
            title: strings::DESKTOP_ANALYSIS_PAUSED_TITLE.to_owned(),
            count: Some(count()),
            note: None,
            body: privacy,
            button: Some(strings::DESKTOP_ANALYSIS_RESUME),
        }),
        AnalysisState::Waiting => AnalysisIndicator::Waiting(AnalysisCard {
            glyph: AnalysisGlyph::Pause,
            fraction: snapshot.fraction(),
            tooltip: strings::DESKTOP_ANALYSIS_PAUSED_TITLE.to_owned(),
            tooltip_detail: Some(strings::DESKTOP_ANALYSIS_WAITING.to_owned()),
            title: strings::DESKTOP_ANALYSIS_PAUSED_TITLE.to_owned(),
            count: Some(count()),
            note: Some(strings::DESKTOP_ANALYSIS_WAITING.to_owned()),
            body: privacy,
            button: Some(strings::DESKTOP_SETTINGS_ANALYSE_NOW),
        }),
        AnalysisState::Done => AnalysisIndicator::Done(AnalysisCard {
            glyph: AnalysisGlyph::Check,
            fraction: 1.0,
            tooltip: strings::fmt(strings::SETTINGS_ANALYSIS_DONE, &[&total]),
            tooltip_detail: None,
            title: strings::fmt(strings::SETTINGS_ANALYSIS_DONE, &[&total]),
            count: None,
            note: None,
            body: privacy,
            button: None,
        }),
    }
}

/// "%1$s of %2$s songs", both counts grouped.
fn count_string(done: i64, total: i64) -> String {
    strings::fmt(
        strings::DESKTOP_ANALYSIS_COUNT,
        &[&grouped(done), &grouped(total)],
    )
}

/// The scan block and the rail's scan button, built from the library service's status.
#[derive(Clone, Debug, PartialEq)]
pub struct ScanProgress {
    pub title: &'static str,
    /// "2 of 3".
    pub folders: String,
    pub folders_label: &'static str,
    pub files_found: String,
    pub files_label: &'static str,
    pub songs_added: String,
    pub songs_label: &'static str,
    /// `None` until all folders have been listed.
    pub fraction: Option<f32>,
    pub tooltip_title: &'static str,
    /// "1,197 songs added", for the second line of the tooltip.
    pub tooltip_count: String,
    pub running: bool,
}

pub fn build_scan_progress(status: &ScanStatus) -> ScanProgress {
    let added = status.songs_added as i64;
    ScanProgress {
        title: strings::ONBOARDING_SCANNING,
        folders: strings::fmt(
            strings::DESKTOP_SCAN_FOLDERS_VALUE,
            &[
                &grouped(status.folders_done as i64),
                &grouped(status.folders_total as i64),
            ],
        ),
        folders_label: strings::DESKTOP_SCAN_STAT_FOLDERS,
        files_found: grouped(status.files_seen as i64),
        files_label: strings::DESKTOP_SCAN_STAT_FILES,
        songs_added: grouped(added),
        songs_label: strings::DESKTOP_SCAN_STAT_SONGS,
        fraction: status.fraction,
        tooltip_title: strings::DESKTOP_SCAN_TOOLTIP,
        tooltip_count: strings::fmt(
            strings::DESKTOP_SCAN_TOOLTIP_COUNT,
            &[&count(added, strings::song_count(added))],
        ),
        running: status.running,
    }
}

/// The way out of an empty library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyActionKind {
    AddFolder,
    Rescan,
    Retry,
    LibrarySettings,
    OpenPrivacySettings,
}

/// A button under an empty state or the Home card. `folder` carries the path a retry rescans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyAction {
    pub label: &'static str,
    pub kind: EmptyActionKind,
    pub folder: Option<PathBuf>,
}

/// Which picture the empty state draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyPicture {
    CloverFolder,
    CloverMusicOff,
    GoneFolder,
    RefusedLock,
}

/// One of the four desktop empty-library states, with all of its copy ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyLibrary {
    pub picture: EmptyPicture,
    pub title: String,
    pub body: String,
    pub actions: Vec<EmptyAction>,
}

/// The folders the system refused to list, in the order they were added.
fn denied_folders(folders: &[FolderState]) -> Vec<&FolderState> {
    folders.iter().filter(|folder| folder.denied).collect()
}

/// The folder names to name in a missing-folder state, in the order the folders were added.
fn missing_folders(folders: &[FolderState]) -> Vec<&FolderState> {
    folders.iter().filter(|folder| folder.missing).collect()
}

fn folder_name(folder: &FolderState) -> String {
    folder
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.path.to_string_lossy().into_owned())
}

fn denied_copy(folders: &[FolderState]) -> (String, &'static str) {
    let name = folder_name(denied_folders(folders)[0]);
    let body = if cfg!(target_os = "macos") {
        strings::DESKTOP_EMPTY_FOLDER_DENIED_BODY_MACOS
    } else {
        strings::DESKTOP_EMPTY_FOLDER_DENIED_BODY
    };
    (
        strings::fmt(strings::DESKTOP_EMPTY_FOLDER_DENIED_TITLE, &[&name]),
        body,
    )
}

fn denied_actions(folders: &[FolderState]) -> Vec<EmptyAction> {
    let folder = denied_folders(folders)
        .first()
        .map(|folder| folder.path.clone());
    let mut actions = Vec::new();
    if cfg!(target_os = "macos") {
        actions.push(EmptyAction {
            label: strings::DESKTOP_OPEN_PRIVACY_SETTINGS,
            kind: EmptyActionKind::OpenPrivacySettings,
            folder: None,
        });
    }
    actions.push(EmptyAction {
        label: strings::DESKTOP_TRY_AGAIN,
        kind: EmptyActionKind::Retry,
        folder,
    });
    actions
}

fn missing_copy(folders: &[FolderState]) -> (String, &'static str) {
    let missing = missing_folders(folders);
    let title = if missing.len() == 1 {
        let name = missing[0]
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| missing[0].path.to_string_lossy().into_owned());
        strings::fmt(strings::DESKTOP_EMPTY_FOLDER_MISSING_TITLE, &[&name])
    } else {
        count(
            missing.len() as i64,
            strings::desktop_empty_folders_missing_title(missing.len() as i64),
        )
    };
    (title, strings::DESKTOP_EMPTY_FOLDER_MISSING_BODY)
}

fn missing_actions(folders: &[FolderState]) -> Vec<EmptyAction> {
    let folder = missing_folders(folders)
        .first()
        .map(|folder| folder.path.clone());
    vec![
        EmptyAction {
            label: strings::DESKTOP_TRY_AGAIN,
            kind: EmptyActionKind::Retry,
            folder,
        },
        EmptyAction {
            label: strings::DESKTOP_EMPTY_LIBRARY_SETTINGS,
            kind: EmptyActionKind::LibrarySettings,
            folder: None,
        },
    ]
}

/// Picks the empty state's cause. Call when the published library has no songs. A folder the
/// system refuses to list comes before a missing folder, which comes before a library with no songs.
pub fn build_empty_library(folders: &[FolderState], _library: &Library) -> EmptyLibrary {
    if !denied_folders(folders).is_empty() {
        let (title, body) = denied_copy(folders);
        return EmptyLibrary {
            picture: EmptyPicture::RefusedLock,
            title,
            body: body.to_owned(),
            actions: denied_actions(folders),
        };
    }
    if !missing_folders(folders).is_empty() {
        let (title, body) = missing_copy(folders);
        return EmptyLibrary {
            picture: EmptyPicture::GoneFolder,
            title,
            body: body.to_owned(),
            actions: missing_actions(folders),
        };
    }
    if folders.is_empty() {
        return EmptyLibrary {
            picture: EmptyPicture::CloverFolder,
            title: strings::DESKTOP_EMPTY_NO_FOLDERS_TITLE.to_owned(),
            body: strings::DESKTOP_EMPTY_NO_FOLDERS_BODY.to_owned(),
            actions: vec![EmptyAction {
                label: strings::DESKTOP_SETTINGS_FOLDERS_ADD,
                kind: EmptyActionKind::AddFolder,
                folder: None,
            }],
        };
    }
    EmptyLibrary {
        picture: EmptyPicture::CloverMusicOff,
        title: strings::DESKTOP_EMPTY_NO_SONGS_TITLE.to_owned(),
        body: strings::DESKTOP_EMPTY_NO_SONGS_BODY.to_owned(),
        actions: vec![
            EmptyAction {
                label: strings::DESKTOP_SETTINGS_FOLDERS_RESCAN,
                kind: EmptyActionKind::Rescan,
                folder: None,
            },
            EmptyAction {
                label: strings::DESKTOP_SETTINGS_FOLDERS_ADD,
                kind: EmptyActionKind::AddFolder,
                folder: None,
            },
        ],
    }
}

/// Home's card when there is music but a folder has gone. `key` changes when the set of problem
/// folders changes, so the screen can hide the card again until the next change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderProblem {
    pub key: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<EmptyAction>,
}

pub fn build_folder_problem(folders: &[FolderState], library: &Library) -> Option<FolderProblem> {
    if library.tracks.is_empty() {
        return None;
    }
    let denied = denied_folders(folders);
    let problem = if denied.is_empty() {
        let missing = missing_folders(folders);
        if missing.is_empty() {
            return None;
        }
        (
            missing
                .iter()
                .map(|folder| folder.path.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
            missing_copy(folders),
            missing_actions(folders),
        )
    } else {
        (
            denied
                .iter()
                .map(|folder| folder.path.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
            denied_copy(folders),
            denied_actions(folders),
        )
    };
    let (key, (title, body), actions) = problem;
    Some(FolderProblem {
        key,
        title,
        body: body.to_owned(),
        actions,
    })
}

/// What the window shows before the shell, or once it is up.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowState {
    /// No first-run flag, no folders and no user data: onboarding takes the window.
    FirstRun,
    /// The first folder has been added and no library has been published yet.
    Scanning(ScanProgress),
    EmptyLibrary(EmptyLibrary),
    Ready,
}

/// Builds the window state from the flags and snapshots the app holds at launch.
pub fn build_window(
    onboarding_done: Option<bool>,
    has_user_data: bool,
    folders: &[FolderState],
    library: &Library,
    scan: &ScanStatus,
) -> WindowState {
    if onboarding_done != Some(true) && folders.is_empty() && !has_user_data {
        return WindowState::FirstRun;
    }
    if library.tracks.is_empty() {
        return if scan.running {
            WindowState::Scanning(build_scan_progress(scan))
        } else {
            WindowState::EmptyLibrary(build_empty_library(folders, library))
        };
    }
    WindowState::Ready
}

/// The volume button and its pop-over. Mute is a session flag, not a saved setting.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeState {
    pub level: f32,
    pub muted: bool,
    pub percent: i32,
    pub tooltip: String,
    pub percent_label: String,
}

pub fn build_volume(level: f32, muted: bool) -> VolumeState {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let percent = (level * 100.0).round() as i32;
    let tooltip = if muted || level == 0.0 {
        strings::DESKTOP_VOLUME_MUTED_CD.to_owned()
    } else {
        strings::fmt(strings::DESKTOP_VOLUME_CD, &[&percent])
    };
    VolumeState {
        level,
        muted,
        percent,
        tooltip,
        percent_label: strings::fmt(strings::DESKTOP_VOLUME_PERCENT, &[&percent]),
    }
}

/// The player bar along the bottom of the content area.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerBar {
    pub visible: bool,
    pub current_key: Option<String>,
    pub title: String,
    pub artist: String,
    pub cover: Option<CoverKey>,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub elapsed: String,
    pub length: String,
    pub liked: bool,
    /// False for a file opened from outside the library, which cannot be liked.
    pub can_like: bool,
    pub next_key: Option<String>,
    pub next_title: Option<String>,
    pub eq_pill: EqPill,
    pub context_name: Option<String>,
}

/// The playing song, its times and the controls' flags, from the player's snapshot.
pub fn build_player_bar(
    player: &PlayerState,
    library: &Library,
    user_data: &UserDataSnapshot,
) -> PlayerBar {
    let current = player
        .current_key
        .as_deref()
        .and_then(|key| library.track(key));
    let next = player
        .next_key
        .as_deref()
        .and_then(|key| library.track(key));
    let key = player.current_key.clone().unwrap_or_default();
    let external = attic_core::open_with::ExternalTrack::is_external(&key);
    let liked = !external && user_data.is_liked(&key);
    PlayerBar {
        visible: current.is_some() || player.current_key.is_some(),
        current_key: player.current_key.clone(),
        title: current
            .map(|track| track.title.clone())
            .unwrap_or_else(|| player.current_key.clone().unwrap_or_default()),
        artist: current
            .map(|track| track.artist.clone())
            .unwrap_or_default(),
        cover: player
            .current_key
            .as_ref()
            .map(|key| CoverKey::Track(key.clone())),
        playing: player.playing,
        position_ms: player.position_ms,
        duration_ms: player.duration_ms,
        elapsed: format_duration(player.position_ms),
        length: format_duration(player.duration_ms),
        liked,
        can_like: current.is_some() && !external,
        next_key: player.next_key.clone(),
        next_title: next.map(|track| track.title.clone()),
        eq_pill: player.eq_pill,
        context_name: player.context_name.clone(),
    }
}

/// The shell every destination sits in: rail, indicators, player bar and overlay flags.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellModel {
    pub destination: Destination,
    pub rail: Vec<NavItem>,
    pub analysis: AnalysisIndicator,
    /// The rail's scan indicator while a scan runs; it shares the foot with analysis.
    pub scan: Option<ScanProgress>,
    pub player_bar: PlayerBar,
    pub volume: VolumeState,
    pub has_current_song: bool,
    pub now_playing_visible: bool,
    pub queue_visible: bool,
    pub lyrics_visible: bool,
    pub covered: bool,
}

/// The snapshots and session flags the shell reads in one frame.
pub struct ShellInputs<'a> {
    pub destination: Destination,
    pub player: &'a PlayerState,
    pub library: &'a Library,
    pub user_data: &'a UserDataSnapshot,
    pub analysis: &'a AnalysisSnapshot,
    /// `None` outside a scan, so the rail's scan button stays hidden.
    pub scan: Option<&'a ScanStatus>,
    pub overlays: Overlays,
    pub volume: f32,
    pub muted: bool,
}

/// Builds the shell. `overlays` is the app's own state; the model only says what is visible.
pub fn build_shell(inputs: &ShellInputs<'_>) -> ShellModel {
    let player_bar = build_player_bar(inputs.player, inputs.library, inputs.user_data);
    let has_current_song = inputs.player.current_key.is_some();
    let covered = inputs.overlays.now_playing || inputs.overlays.queue || inputs.overlays.lyrics;
    ShellModel {
        destination: inputs.destination.clone(),
        rail: rail_items(),
        analysis: build_analysis(inputs.analysis),
        scan: inputs
            .scan
            .filter(|status| status.running)
            .map(build_scan_progress),
        player_bar,
        volume: build_volume(inputs.volume, inputs.muted),
        has_current_song,
        now_playing_visible: inputs.overlays.now_playing && has_current_song,
        queue_visible: inputs.overlays.queue,
        lyrics_visible: inputs.overlays.lyrics && has_current_song,
        covered,
    }
}

/// One album shortcut in the menu-bar mini player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MiniAlbum {
    pub key: String,
    pub name: String,
    pub cover: CoverKey,
    pub accessible_name: &'static str,
}

/// The menu-bar pop-over, including the row of five album shortcuts.
#[derive(Clone, Debug, PartialEq)]
pub struct MiniPlayer {
    pub title: String,
    pub artist: String,
    pub cover: Option<CoverKey>,
    pub current_key: Option<String>,
    pub playing: bool,
    pub liked: bool,
    pub can_like: bool,
    pub elapsed: String,
    pub length: String,
    pub albums: Vec<MiniAlbum>,
    pub open_label: &'static str,
}

/// Builds the mini player. Albums come from the songs played last, then the biggest ones, five in
/// all, as `widget/PlayerWidget.kt` · `recentAlbums` does.
pub fn build_mini_player(
    player: &PlayerState,
    library: &Library,
    user_data: &UserDataSnapshot,
    feed: &Feed,
) -> MiniPlayer {
    let current = player
        .current_key
        .as_deref()
        .and_then(|key| library.track(key));
    let key = player.current_key.clone().unwrap_or_default();
    let external = attic_core::open_with::ExternalTrack::is_external(&key);
    let mut album_keys: Vec<String> = feed
        .recent
        .iter()
        .filter_map(|key| library.track(key))
        .filter_map(|track| track.album_key.clone())
        .collect();
    let mut biggest: Vec<&attic_core::models::Album> = library.albums.iter().collect();
    biggest.sort_by_key(|album| std::cmp::Reverse(album.tracks.len()));
    album_keys.extend(biggest.into_iter().map(|album| album.key.clone()));
    let mut seen = std::collections::HashSet::new();
    let albums = album_keys
        .into_iter()
        .filter(|key| seen.insert(key.clone()))
        .filter_map(|key| {
            library.album(&key).map(|album| MiniAlbum {
                key: key.clone(),
                name: album.name.clone(),
                cover: CoverKey::Album(key),
                accessible_name: strings::WIDGET_ALBUM,
            })
        })
        .take(5)
        .collect();

    MiniPlayer {
        title: current
            .map(|track| track.title.clone())
            .unwrap_or_else(|| strings::APP_NAME.to_owned()),
        artist: current
            .map(|track| track.artist.clone())
            .unwrap_or_else(|| strings::DESKTOP_MINI_EMPTY.to_owned()),
        cover: player
            .current_key
            .as_ref()
            .map(|key| CoverKey::Track(key.clone())),
        current_key: player.current_key.clone(),
        playing: player.playing,
        liked: !external && user_data.is_liked(&key),
        can_like: current.is_some() && !external,
        elapsed: format_duration(player.position_ms),
        length: format_duration(player.duration_ms),
        albums,
        open_label: strings::DESKTOP_MINI_OPEN,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::RawTrack;
    use attic_core::library_builder;
    use attic_core::models::Track;

    use crate::services::analysis::{AnalysisState, PauseReason};
    use crate::services::library::{FolderState, ScanPhase};
    use crate::services::player::RepeatMode;

    use super::*;

    fn raw(id: i64, path: &str, name: &str, album: &str) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: name.to_owned(),
            relative_path: path.to_owned(),
            title: Some(name.trim_end_matches(".mp3").to_owned()),
            artist: Some("Mira Okafor".to_owned()),
            album: Some(album.to_owned()),
            cd_track_number: Some(id.to_string()),
            duration_ms: 180_000,
            year: Some(2025),
            date_added_sec: 1_700_000_000,
            volume: RawTrack::PRIMARY_VOLUME.to_owned(),
            album_artist: None,
            composer: None,
            genre: None,
            path: PathBuf::from(format!("/music/{path}{name}")),
            modified_sec: 1_700_000_000,
            size_bytes: 1_000,
        }
    }

    fn library() -> Library {
        let rows = (1..=5)
            .map(|id| {
                raw(
                    id,
                    "Music/Mira Okafor/Paper Lanterns/",
                    &format!("0{id} Song.mp3"),
                    "Paper Lanterns",
                )
            })
            .collect::<Vec<_>>();
        library_builder::build(&rows, Some("Music"))
    }

    fn folder(path: &str, missing: bool) -> FolderState {
        FolderState {
            path: PathBuf::from(path),
            volume: if missing {
                String::new()
            } else {
                "primary".to_owned()
            },
            missing,
            denied: false,
            songs: 5,
        }
    }

    fn idle_analysis() -> AnalysisSnapshot {
        AnalysisSnapshot {
            state: AnalysisState::Idle,
            done: 0,
            total: 0,
            current: None,
            pause_reason: None,
        }
    }

    fn player(current_key: Option<String>) -> PlayerState {
        PlayerState {
            keys: current_key.clone().into_iter().collect(),
            current_index: Some(0),
            current_key,
            next_key: Some("Music/Mira Okafor/Paper Lanterns/02 Song.mp3".to_owned()),
            playing: true,
            position_ms: 65_400,
            duration_ms: 4_500_000,
            repeat: RepeatMode::Off,
            ..PlayerState::default()
        }
    }

    #[test]
    fn analysis_states_carry_the_copy_the_indicator_draws() {
        let snapshot = AnalysisSnapshot {
            state: AnalysisState::Running,
            done: 412,
            total: 1_280,
            current: Some("song".to_owned()),
            pause_reason: None,
        };
        let AnalysisIndicator::Running(card) = build_analysis(&snapshot) else {
            panic!("a running snapshot must show the running indicator");
        };
        assert_eq!(card.glyph, AnalysisGlyph::GraphicEq);
        assert_eq!(card.title, strings::ANALYSIS_NOTIFICATION_TITLE);
        assert_eq!(card.count.as_deref(), Some("412 of 1,280 songs"));
        assert_eq!(card.tooltip_detail.as_deref(), Some("412 of 1,280"));
        assert_eq!(card.button, Some(strings::PAUSE));
        assert!((card.fraction - snapshot.fraction()).abs() < f32::EPSILON);

        let paused = AnalysisSnapshot {
            state: AnalysisState::Paused,
            pause_reason: Some(PauseReason::User),
            ..snapshot.clone()
        };
        let AnalysisIndicator::Paused(card) = build_analysis(&paused) else {
            panic!("a paused snapshot must show the paused indicator");
        };
        assert_eq!(card.glyph, AnalysisGlyph::Pause);
        assert_eq!(card.button, Some(strings::DESKTOP_ANALYSIS_RESUME));

        let waiting = AnalysisSnapshot {
            state: AnalysisState::Waiting,
            pause_reason: Some(PauseReason::OnBattery),
            ..snapshot.clone()
        };
        let AnalysisIndicator::Waiting(card) = build_analysis(&waiting) else {
            panic!("a waiting snapshot must show the waiting indicator");
        };
        assert_eq!(
            card.tooltip_detail.as_deref(),
            Some(strings::DESKTOP_ANALYSIS_WAITING)
        );
        assert_eq!(card.button, Some(strings::DESKTOP_SETTINGS_ANALYSE_NOW));

        let done = AnalysisSnapshot {
            state: AnalysisState::Done,
            done: 1_280,
            ..snapshot
        };
        let AnalysisIndicator::Done(card) = build_analysis(&done) else {
            panic!("a finished snapshot must show the done indicator");
        };
        assert_eq!(card.glyph, AnalysisGlyph::Check);
        assert_eq!(card.title, "All 1,280 songs analysed.");
        assert_eq!(card.count, None);
        assert_eq!(card.button, None);
        assert_eq!(card.fraction, 1.0);
        assert_eq!(build_analysis(&idle_analysis()), AnalysisIndicator::Hidden);
    }

    #[test]
    fn scan_progress_uses_grouped_figures() {
        let status = ScanStatus {
            phase: ScanPhase::ReadingTags,
            folders_done: 2,
            folders_total: 3,
            files_seen: 1_284,
            tags_read: 900,
            songs_added: 1_197,
            songs_removed: 0,
            fraction: Some(0.7),
            running: true,
            done: false,
            last_scan_at: None,
        };
        let progress = build_scan_progress(&status);
        assert_eq!(progress.title, strings::ONBOARDING_SCANNING);
        assert_eq!(progress.folders, "2 of 3");
        assert_eq!(progress.files_found, "1,284");
        assert_eq!(progress.songs_added, "1,197");
        assert_eq!(progress.tooltip_count, "1,197 songs added");
        assert_eq!(progress.fraction, Some(0.7));
        assert!(progress.running);
    }

    #[test]
    fn window_states_follow_folders_and_the_scan() {
        let empty = Library::default();
        let full = library();
        let status = ScanStatus {
            running: true,
            phase: ScanPhase::Listing,
            ..ScanStatus::default()
        };
        assert_eq!(
            build_window(None, false, &[], &empty, &ScanStatus::default()),
            WindowState::FirstRun
        );
        assert!(matches!(
            build_window(
                Some(true),
                false,
                &[folder("/music", false)],
                &empty,
                &status
            ),
            WindowState::Scanning(_)
        ));
        let no_folders = build_window(Some(true), false, &[], &empty, &ScanStatus::default());
        assert!(matches!(no_folders, WindowState::EmptyLibrary(_)));
        let WindowState::EmptyLibrary(state) = no_folders else {
            panic!("an empty library with no folders must ask for folders");
        };
        assert_eq!(state.picture, EmptyPicture::CloverFolder);
        assert_eq!(state.actions[0].kind, EmptyActionKind::AddFolder);
        let missing = build_window(
            Some(true),
            false,
            &[folder("/music/Hindi", true)],
            &empty,
            &ScanStatus::default(),
        );
        let WindowState::EmptyLibrary(state) = missing else {
            panic!("an empty library with a missing folder must name it");
        };
        assert_eq!(state.picture, EmptyPicture::GoneFolder);
        assert_eq!(state.title, "Can't find Hindi");
        assert_eq!(
            build_window(Some(true), false, &[], &full, &ScanStatus::default()),
            WindowState::Ready
        );
    }

    #[test]
    fn a_missing_folder_with_music_becomes_a_home_card() {
        let full = library();
        assert_eq!(build_folder_problem(&[], &full), None);
        let card = build_folder_problem(&[folder("/music/Hindi", true)], &full)
            .expect("a missing folder must give Home a card");
        assert_eq!(card.title, "Can't find Hindi");
        assert_eq!(card.body, strings::DESKTOP_EMPTY_FOLDER_MISSING_BODY);
        assert_eq!(card.actions[0].label, strings::DESKTOP_TRY_AGAIN);
        assert!(
            build_folder_problem(&[folder("/music/Hindi", true)], &Library::default()).is_none()
        );
    }

    #[test]
    fn a_folder_that_cannot_be_read_takes_over_the_empty_library() {
        let denied = FolderState {
            denied: true,
            songs: 0,
            ..folder("/music/Downloads", false)
        };
        let state = build_empty_library(std::slice::from_ref(&denied), &Library::default());
        assert_eq!(state.picture, EmptyPicture::RefusedLock);
        assert_eq!(state.title, "Attic can't read Downloads");
        if cfg!(target_os = "macos") {
            assert_eq!(state.body, strings::DESKTOP_EMPTY_FOLDER_DENIED_BODY_MACOS);
            assert_eq!(
                state
                    .actions
                    .iter()
                    .map(|action| action.kind)
                    .collect::<Vec<_>>(),
                vec![EmptyActionKind::OpenPrivacySettings, EmptyActionKind::Retry]
            );
        } else {
            assert_eq!(state.body, strings::DESKTOP_EMPTY_FOLDER_DENIED_BODY);
            assert_eq!(
                state
                    .actions
                    .iter()
                    .map(|action| action.kind)
                    .collect::<Vec<_>>(),
                vec![EmptyActionKind::Retry]
            );
        }
        let both = build_empty_library(
            &[folder("/music/Hindi", true), denied.clone()],
            &Library::default(),
        );
        assert_eq!(both.picture, EmptyPicture::RefusedLock);
        let card = build_folder_problem(&[denied], &library()).expect("a Home card");
        assert_eq!(card.title, "Attic can't read Downloads");
    }

    #[test]
    fn the_player_bar_formats_times_and_marks_the_next_song() {
        let full = library();
        let key = full.tracks[0].key.clone();
        let mut snapshot = player(Some(key.clone()));
        snapshot.eq_pill = EqPill::Song;
        let mut liked = UserDataSnapshot::default();
        liked.liked.insert(key.clone());
        let bar = build_player_bar(&snapshot, &full, &liked);
        assert!(bar.visible);
        assert_eq!(bar.title, "Song");
        assert_eq!(bar.artist, "Mira Okafor");
        assert_eq!(bar.cover, Some(CoverKey::Track(key.clone())));
        assert_eq!(bar.elapsed, "1:05");
        assert_eq!(bar.length, "75:00");
        assert!(bar.liked && bar.can_like);
        assert_eq!(bar.next_title.as_deref(), Some("Song"));
        assert_eq!(bar.eq_pill, EqPill::Song);
        assert!(
            build_player_bar(&PlayerState::default(), &full, &liked)
                .cover
                .is_none()
        );
    }

    #[test]
    fn settings_sits_at_the_foot_of_the_rail() {
        let rail = rail_items();
        let labels: Vec<&str> = rail.iter().map(|item| item.label).collect();
        assert_eq!(
            labels,
            [
                strings::TAB_HOME,
                strings::TAB_SEARCH,
                strings::TAB_LIBRARY,
                strings::SETTINGS
            ]
        );
        let foot: Vec<&NavItem> = rail.iter().filter(|item| item.foot).collect();
        assert_eq!(foot.len(), 1);
        assert_eq!(foot[0].destination, Destination::Settings);
        assert_eq!(foot[0].symbol, "settings");
        assert!(rail[..3].iter().all(|item| !item.foot));
    }

    #[test]
    fn volume_reports_the_level_and_the_muted_tooltip() {
        let loud = build_volume(0.64, false);
        assert_eq!(loud.percent, 64);
        assert_eq!(loud.percent_label, "64%");
        assert_eq!(loud.tooltip, "Volume, 64%");
        let muted = build_volume(0.64, true);
        assert_eq!(muted.tooltip, strings::DESKTOP_VOLUME_MUTED_CD);
        assert_eq!(build_volume(f32::NAN, false).level, 0.0);
    }

    #[test]
    fn the_mini_player_draws_five_recent_albums_and_an_empty_state() {
        let full = library();
        let album_key = full.albums[0].key.clone();
        let feed = Feed {
            recent: vec![full.tracks[0].key.clone()],
            biggest_album_keys: vec![album_key.clone()],
            ..Feed::default()
        };
        let mut snapshot = player(Some(full.tracks[0].key.clone()));
        snapshot.position_ms = 0;
        snapshot.duration_ms = 180_000;
        let mini = build_mini_player(&snapshot, &full, &UserDataSnapshot::default(), &feed);
        assert_eq!(mini.title, "Song");
        assert_eq!(mini.elapsed, "0:00");
        assert_eq!(mini.length, "3:00");
        assert_eq!(mini.albums.len(), 1);
        assert_eq!(mini.albums[0].key, album_key);
        assert_eq!(mini.albums[0].cover, CoverKey::Album(album_key));
        assert_eq!(mini.open_label, strings::DESKTOP_MINI_OPEN);

        let empty = build_mini_player(
            &PlayerState::default(),
            &full,
            &UserDataSnapshot::default(),
            &Feed::default(),
        );
        assert_eq!(empty.title, strings::APP_NAME);
        assert_eq!(empty.artist, strings::DESKTOP_MINI_EMPTY);
        assert!(!empty.can_like && !empty.playing && empty.cover.is_none());
    }

    #[test]
    fn the_shell_computes_visibility_from_the_overlays() {
        let full = library();
        let snapshot = player(Some(full.tracks[0].key.clone()));
        let scan = ScanStatus {
            running: true,
            ..ScanStatus::default()
        };
        let shell = build_shell(&ShellInputs {
            destination: Destination::Home,
            player: &snapshot,
            library: &full,
            user_data: &UserDataSnapshot::default(),
            analysis: &idle_analysis(),
            scan: Some(&scan),
            overlays: Overlays {
                now_playing: true,
                ..Overlays::default()
            },
            volume: 0.5,
            muted: false,
        });
        assert_eq!(shell.destination, Destination::Home);
        assert_eq!(shell.rail.len(), 4);
        assert!(shell.scan.is_some() && shell.analysis == AnalysisIndicator::Hidden);
        assert!(shell.has_current_song && shell.now_playing_visible && shell.covered);
        assert!(!shell.queue_visible && !shell.lyrics_visible);
        assert_eq!(shell.volume.percent, 50);
    }

    #[test]
    fn durations_do_not_fold_minutes_into_hours() {
        assert_eq!(format_duration(-5_000), "0:00");
        assert_eq!(format_duration(999), "0:00");
        assert_eq!(format_duration(4_500_000), "75:00");
    }

    #[test]
    fn grouping_inserts_thousands_separators() {
        assert_eq!(grouped(42), "42");
        assert_eq!(grouped(1_197), "1,197");
        assert_eq!(grouped(-1_284), "-1,284");
    }

    #[test]
    fn a_library_track_carries_a_key_that_survives_a_rescan() {
        let full = library();
        let track: &Track = &full.tracks[0];
        assert!(track.key.starts_with("Music/Mira Okafor/Paper Lanterns/"));
    }
}
