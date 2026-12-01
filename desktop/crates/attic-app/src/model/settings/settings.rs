//! Port of `ui/model/SettingsModel.kt`: the Settings page. Android's style picker, storage
//! permission rows and phone equaliser panel have no desktop equivalent. Desktop adds the Library
//! section with music folders, add and rescan rows, and the analysis button's desktop wording.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use attic_core::backup::Interests;
use attic_core::language_labels;
use attic_core::models::Library;
use attic_core::strings;
use attic_core::strings::fmt;
use attic_store::settings::{CROSSFADE_CHOICES, ThemeMode, TransitionMode};

use super::backup::BackupStatus;
use crate::services::analysis::{AnalysisSnapshot, AnalysisState};
use crate::services::library::{FolderState, ScanStatus};
use crate::services::lyrics::BulkStatus;

use super::backup::BackupDialog;
use super::equaliser::EqualiserSettingsRow;
use super::{count, scan_date};

/// The values a screen reads once from the store and hands to [`build`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsValues {
    pub theme_mode: ThemeMode,
    pub autoplay: bool,
    pub volume_levelling: bool,
    pub transitions: TransitionMode,
    pub crossfade_seconds: i32,
}

/// One item in a radio-style picker, with the text the screen draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingChoice<T> {
    pub value: T,
    pub label: String,
    pub selected: bool,
}

/// The theme row's current value and its three segments, in Android's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeSetting {
    pub mode: ThemeMode,
    pub choices: Vec<SettingChoice<ThemeMode>>,
}

/// The three theme segments. Desktop's first label is "Match system", not "Match phone".
pub fn theme_choices(current: ThemeMode) -> Vec<SettingChoice<ThemeMode>> {
    [
        (ThemeMode::System, strings::DESKTOP_SETTINGS_THEME_SYSTEM),
        (ThemeMode::Dark, strings::SETTINGS_THEME_DARK),
        (ThemeMode::Light, strings::SETTINGS_THEME_LIGHT),
    ]
    .into_iter()
    .map(|(value, label)| SettingChoice {
        value,
        label: label.to_owned(),
        selected: value == current,
    })
    .collect()
}

/// One music folder as Settings and the first run draw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicFolderRow {
    pub path: PathBuf,
    /// The last part of the path.
    pub name: String,
    /// The path with the home directory written `~`. The full path is the cell's tooltip.
    pub display_path: String,
    pub missing: bool,
    pub songs: usize,
    /// Song count, "Finding your songs…", or the missing-folder sentence.
    pub status: String,
    pub can_show_in_file_manager: bool,
    /// "Remove <name>", the remove button's accessible name.
    pub remove_cd: String,
}

fn display_path(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if !rest.as_os_str().is_empty() => {
            format!("~/{}", rest.to_string_lossy())
        }
        _ => path.to_string_lossy().into_owned(),
    }
}

/// Builds the folder rows from the library service's snapshot.
pub(crate) fn folder_rows(
    folders: &[FolderState],
    scan: &ScanStatus,
    home: Option<&Path>,
) -> Vec<MusicFolderRow> {
    folders
        .iter()
        .map(|folder| {
            let name = folder
                .path
                .file_name()
                .map(|part| part.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.path.to_string_lossy().into_owned());
            let status = if folder.missing {
                strings::DESKTOP_FOLDER_MISSING_BODY.to_owned()
            } else if scan.running {
                strings::ONBOARDING_SCANNING.to_owned()
            } else {
                fmt(
                    strings::song_count(folder.songs as i64),
                    &[&count(folder.songs)],
                )
            };
            MusicFolderRow {
                path: folder.path.clone(),
                display_path: display_path(&folder.path, home),
                remove_cd: fmt(strings::DESKTOP_FOLDER_REMOVE_CD, &[&name]),
                name,
                missing: folder.missing,
                songs: folder.songs,
                status,
                can_show_in_file_manager: !folder.missing,
            }
        })
        .collect()
}

/// The rescan row while a scan runs, idle with the last scan's time, or never scanned.
#[derive(Debug, Clone, PartialEq)]
pub struct RescanRow {
    pub title: &'static str,
    pub summary: String,
    pub enabled: bool,
    pub scanning: bool,
    /// "Found 1,204 songs" while scanning; absent otherwise.
    pub found: Option<String>,
    pub fraction: Option<f32>,
}

/// A row with a switch: either volume levelling or autoplay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchRow {
    pub title: &'static str,
    pub body: &'static str,
    pub on: bool,
}

/// A row that opens a menu of values: transitions or crossfade length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceRow<T> {
    pub title: &'static str,
    /// The current choice as the row's second line.
    pub summary: String,
    /// What the choice does, as the row's status line.
    pub status: String,
    pub choices: Vec<SettingChoice<T>>,
}

fn transition_label(mode: TransitionMode) -> &'static str {
    match mode {
        TransitionMode::Off => strings::SETTINGS_CROSSFADE_OFF,
        TransitionMode::Crossfade => strings::SETTINGS_CROSSFADE,
        TransitionMode::Smart => strings::SETTINGS_TRANSITIONS_SMART,
    }
}

fn transition_body(mode: TransitionMode) -> String {
    match mode {
        TransitionMode::Off => strings::SETTINGS_TRANSITIONS_OFF_BODY.to_owned(),
        TransitionMode::Crossfade => format!(
            "{} {}",
            strings::SETTINGS_TRANSITIONS_CROSSFADE_BODY,
            strings::SETTINGS_CROSSFADE_BODY
        ),
        TransitionMode::Smart => format!(
            "{} {}",
            strings::SETTINGS_TRANSITIONS_SMART_BODY,
            strings::SETTINGS_CROSSFADE_BODY
        ),
    }
}

fn length_label(seconds: i32) -> String {
    fmt(
        strings::settings_crossfade_seconds(seconds as i64),
        &[&seconds],
    )
}

/// The library-wide lyrics download's progress line.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricsProgress {
    pub fraction: f32,
    pub status: String,
}

/// The "Download lyrics for all songs" row.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadLyricsRow {
    pub title: &'static str,
    pub body: &'static str,
    pub enabled: bool,
    pub progress: Option<LyricsProgress>,
    pub failure: Option<String>,
}

/// The Moods and interests row: only the summary Settings needs to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterestsRow {
    pub title: &'static str,
    pub summary: String,
}

const MOOD_NAMES: [(&str, &str); 7] = [
    ("chill", strings::MOOD_CHILL),
    ("happy", strings::MOOD_HAPPY),
    ("energetic", strings::MOOD_ENERGETIC),
    ("focus", strings::MOOD_FOCUS),
    ("party", strings::MOOD_PARTY),
    ("melancholy", strings::MOOD_MELANCHOLY),
    ("romantic", strings::MOOD_ROMANTIC),
];

/// "Chill, Focus · 3 genres · Tamil, English", or "Nothing picked yet". Android's
/// `interestsSummary`, without the resources lookup.
pub fn interests_summary(interests: &Interests) -> String {
    if interests.is_empty() {
        return strings::SETTINGS_INTERESTS_NONE.to_owned();
    }
    let mut parts: Vec<String> = Vec::new();
    let moods: Vec<&str> = MOOD_NAMES
        .iter()
        .filter(|(id, _)| interests.moods.iter().any(|pick| pick == id))
        .map(|(_, name)| *name)
        .collect();
    if !moods.is_empty() {
        parts.push(moods.join(", "));
    }
    if !interests.genres.is_empty() {
        let number = interests.genres.len();
        parts.push(fmt(
            strings::settings_interests_genres(number as i64),
            &[&count(number)],
        ));
    }
    if !interests.languages.is_empty() {
        let languages: Vec<String> = interests
            .languages
            .iter()
            .map(|code| language_labels::display_name(Some(code)))
            .collect();
        parts.push(languages.join(", "));
    }
    if parts.is_empty() {
        strings::SETTINGS_INTERESTS_NONE.to_owned()
    } else {
        parts.join(" · ")
    }
}

/// The button under the analysis status, carrying the action it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisAction {
    Pause,
    Resume,
    AnalyseNow,
}

/// The analysis row's state, shared by Settings and Moods and interests.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisRow {
    pub privacy: &'static str,
    pub fraction: f32,
    pub status: String,
    pub button: Option<(AnalysisAction, &'static str)>,
}

/// Builds the analysis row from the service's snapshot.
pub fn build_analysis(analysis: &AnalysisSnapshot) -> AnalysisRow {
    let done = count(analysis.done);
    let total = count(analysis.total);
    let (status, button) = match analysis.state {
        AnalysisState::Running => (
            fmt(strings::SETTINGS_ANALYSIS_RUNNING, &[&done, &total]),
            Some((AnalysisAction::Pause, strings::PAUSE)),
        ),
        AnalysisState::Paused => (
            fmt(strings::DESKTOP_SETTINGS_ANALYSIS_PAUSED, &[&done, &total]),
            Some((AnalysisAction::Resume, strings::DESKTOP_ANALYSIS_RESUME)),
        ),
        AnalysisState::Waiting => (
            fmt(strings::DESKTOP_SETTINGS_ANALYSIS_WAITING, &[&done, &total]),
            Some((
                AnalysisAction::AnalyseNow,
                strings::DESKTOP_SETTINGS_ANALYSE_NOW,
            )),
        ),
        AnalysisState::Idle | AnalysisState::Done => {
            (fmt(strings::SETTINGS_ANALYSIS_DONE, &[&total]), None)
        }
    };
    AnalysisRow {
        privacy: strings::DESKTOP_SETTINGS_RADIO_PRIVACY,
        fraction: analysis.fraction(),
        status,
        button,
    }
}

/// The three cells in Settings › Backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRows {
    pub save_title: &'static str,
    pub save_body: &'static str,
    pub save_status: Option<&'static str>,
    pub restore_title: &'static str,
    pub restore_body: &'static str,
    pub restore_status: Option<&'static str>,
    pub note: &'static str,
    pub enabled: bool,
    pub dialog: Option<BackupDialog>,
}

fn build_backup_rows(status: &BackupStatus) -> BackupRows {
    let ui = super::backup::build(status);
    BackupRows {
        save_title: strings::SETTINGS_BACKUP_SAVE,
        save_body: strings::DESKTOP_SETTINGS_BACKUP_SAVE_BODY,
        save_status: ui.saving.then_some(strings::SETTINGS_BACKUP_SAVING),
        restore_title: strings::SETTINGS_BACKUP_RESTORE,
        restore_body: strings::DESKTOP_SETTINGS_BACKUP_RESTORE_BODY,
        restore_status: ui.restoring.then_some(strings::SETTINGS_BACKUP_RESTORING),
        note: strings::DESKTOP_SETTINGS_BACKUP_NOTE,
        enabled: !ui.busy(),
        dialog: ui.dialog,
    }
}

/// The About row's sentence, with the library's song count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutRow {
    pub title: &'static str,
    pub body: String,
}

/// A navigation row to one of Settings' sub-pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationRow {
    pub title: &'static str,
}

/// Everything the Settings page draws.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsState {
    pub title: &'static str,
    pub appearance_title: &'static str,
    pub theme: ThemeSetting,
    pub library_title: &'static str,
    pub folders: Vec<MusicFolderRow>,
    pub folders_empty_note: &'static str,
    pub add_folder_title: &'static str,
    pub add_folder_body: &'static str,
    pub rescan: RescanRow,
    pub playback_title: &'static str,
    pub volume_levelling: SwitchRow,
    pub transitions: ChoiceRow<TransitionMode>,
    /// Present only while a transition uses a fade.
    pub crossfade_length: Option<ChoiceRow<i32>>,
    pub equaliser: EqualiserSettingsRow,
    pub lyrics_title: &'static str,
    pub saved_lyrics: String,
    pub download_lyrics: DownloadLyricsRow,
    pub moods_title: &'static str,
    pub interests: InterestsRow,
    pub song_radio_title: &'static str,
    pub autoplay: SwitchRow,
    pub analysis: AnalysisRow,
    pub backup_title: &'static str,
    pub backup: BackupRows,
    pub about_title: &'static str,
    pub about: AboutRow,
    pub licences: NavigationRow,
    pub song_count: usize,
}

/// All snapshots the page needs. The caller reads the store and services once and passes them in.
#[derive(Debug, Clone)]
pub struct SettingsInput<'a> {
    pub values: &'a SettingsValues,
    pub folders: &'a [FolderState],
    pub scan: &'a ScanStatus,
    pub library: &'a Library,
    /// Library keys whose lyrics are saved; the count only includes songs still in the library.
    pub saved_lyrics: &'a HashSet<String>,
    pub bulk_lyrics: &'a BulkStatus,
    pub analysis: &'a AnalysisSnapshot,
    pub equaliser: &'a EqualiserSettingsRow,
    pub interests: &'a Interests,
    pub backup: &'a BackupStatus,
    /// When the last scan finished, for the rescan row's supporting line.
    pub last_scan_at: Option<i64>,
    /// The home directory, for writing folder paths with `~`.
    pub home: Option<&'a Path>,
}

/// Builds the Settings page from saved values and service snapshots.
pub fn build(input: &SettingsInput<'_>) -> SettingsState {
    let values = input.values;
    let song_count = input.library.tracks.len();
    let saved_count = input
        .saved_lyrics
        .iter()
        .filter(|key| input.library.track_by_key.contains_key(*key))
        .count();
    let saved_lyrics = fmt(
        strings::DESKTOP_SETTINGS_LYRICS_SAVED,
        &[&count(saved_count), &count(song_count)],
    );

    let rescan_summary = if input.scan.running {
        strings::ONBOARDING_SCANNING.to_owned()
    } else {
        input
            .last_scan_at
            .and_then(scan_date)
            .map(|date| fmt(strings::DESKTOP_SETTINGS_FOLDERS_LAST_SCANNED, &[&date]))
            .unwrap_or_else(|| strings::DESKTOP_SETTINGS_FOLDERS_NEVER_SCANNED.to_owned())
    };
    let rescan = RescanRow {
        title: strings::DESKTOP_SETTINGS_FOLDERS_RESCAN,
        summary: rescan_summary,
        enabled: !input.scan.running,
        scanning: input.scan.running,
        found: input.scan.running.then(|| {
            fmt(
                strings::onboarding_found(input.scan.files_seen as i64),
                &[&count(input.scan.files_seen)],
            )
        }),
        fraction: input.scan.fraction,
    };

    let bulk = input.bulk_lyrics;
    let progress = bulk.running.then(|| {
        let fraction = if bulk.total == 0 {
            0.0
        } else {
            (bulk.done as f32 / bulk.total as f32).clamp(0.0, 1.0)
        };
        LyricsProgress {
            fraction,
            status: fmt(
                strings::SETTINGS_LYRICS_PROGRESS,
                &[&count(bulk.done), &count(bulk.total), &count(bulk.found)],
            ),
        }
    });
    let failure = if bulk.gave_up {
        Some(strings::SETTINGS_LYRICS_GAVE_UP.to_owned())
    } else if bulk.failed > 0 {
        Some(fmt(
            strings::settings_lyrics_failed(bulk.failed as i64),
            &[&count(bulk.failed)],
        ))
    } else {
        None
    };

    let transitions = ChoiceRow {
        title: strings::SETTINGS_TRANSITIONS,
        summary: transition_label(values.transitions).to_owned(),
        status: transition_body(values.transitions),
        choices: [
            TransitionMode::Off,
            TransitionMode::Crossfade,
            TransitionMode::Smart,
        ]
        .into_iter()
        .map(|value| SettingChoice {
            value,
            label: transition_label(value).to_owned(),
            selected: value == values.transitions,
        })
        .collect(),
    };
    let crossfade_length = (values.transitions != TransitionMode::Off).then(|| ChoiceRow {
        title: strings::SETTINGS_CROSSFADE_LENGTH,
        summary: length_label(values.crossfade_seconds),
        status: if values.transitions == TransitionMode::Smart {
            strings::SETTINGS_CROSSFADE_LENGTH_SMART_BODY.to_owned()
        } else {
            String::new()
        },
        choices: CROSSFADE_CHOICES
            .iter()
            .map(|seconds| SettingChoice {
                value: *seconds,
                label: length_label(*seconds),
                selected: *seconds == values.crossfade_seconds,
            })
            .collect(),
    });

    SettingsState {
        title: strings::SETTINGS_TITLE,
        appearance_title: strings::SETTINGS_APPEARANCE,
        theme: ThemeSetting {
            mode: values.theme_mode,
            choices: theme_choices(values.theme_mode),
        },
        library_title: strings::LIBRARY_TITLE,
        folders: folder_rows(input.folders, input.scan, input.home),
        folders_empty_note: strings::DESKTOP_SETTINGS_FOLDERS_EMPTY,
        add_folder_title: strings::DESKTOP_SETTINGS_FOLDERS_ADD,
        add_folder_body: strings::DESKTOP_SETTINGS_FOLDERS_ADD_BODY,
        rescan,
        playback_title: strings::SETTINGS_PLAYBACK,
        volume_levelling: SwitchRow {
            title: strings::SETTINGS_VOLUME_LEVELLING,
            body: strings::SETTINGS_VOLUME_LEVELLING_BODY,
            on: values.volume_levelling,
        },
        transitions,
        crossfade_length,
        equaliser: input.equaliser.clone(),
        lyrics_title: strings::SETTINGS_LYRICS,
        saved_lyrics,
        download_lyrics: DownloadLyricsRow {
            title: strings::SETTINGS_LYRICS_DOWNLOAD_ALL,
            body: strings::SETTINGS_LYRICS_PRIVACY,
            enabled: !bulk.running,
            progress,
            failure,
        },
        moods_title: strings::SETTINGS_MOODS,
        interests: InterestsRow {
            title: strings::SETTINGS_INTERESTS,
            summary: interests_summary(input.interests),
        },
        song_radio_title: strings::SETTINGS_SONG_RADIO,
        autoplay: SwitchRow {
            title: strings::SETTINGS_AUTOPLAY,
            body: strings::SETTINGS_AUTOPLAY_BODY,
            on: values.autoplay,
        },
        analysis: build_analysis(input.analysis),
        backup_title: strings::SETTINGS_BACKUP,
        backup: build_backup_rows(input.backup),
        about_title: strings::SETTINGS_ABOUT,
        about: AboutRow {
            title: strings::SETTINGS_ABOUT,
            body: fmt(strings::DESKTOP_SETTINGS_ABOUT_BODY, &[&count(song_count)]),
        },
        licences: NavigationRow {
            title: strings::SETTINGS_LICENCES,
        },
        song_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::analysis::AnalysisState;
    use std::path::PathBuf;

    fn values() -> SettingsValues {
        SettingsValues {
            theme_mode: ThemeMode::System,
            autoplay: true,
            volume_levelling: true,
            transitions: TransitionMode::Off,
            crossfade_seconds: 6,
        }
    }

    fn analysis(state: AnalysisState) -> AnalysisSnapshot {
        AnalysisSnapshot {
            state,
            done: 412,
            total: 1_280,
            current: None,
            pause_reason: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn input<'a>(
        values: &'a SettingsValues,
        folders: &'a [FolderState],
        scan: &'a ScanStatus,
        library: &'a Library,
        saved: &'a HashSet<String>,
        bulk: &'a BulkStatus,
        analysis: &'a AnalysisSnapshot,
        equaliser: &'a EqualiserSettingsRow,
        interests: &'a Interests,
        backup: &'a BackupStatus,
    ) -> SettingsInput<'a> {
        SettingsInput {
            values,
            folders,
            scan,
            library,
            saved_lyrics: saved,
            bulk_lyrics: bulk,
            analysis,
            equaliser,
            interests,
            backup,
            last_scan_at: None,
            home: Some(Path::new("/Users/me")),
        }
    }

    #[test]
    fn the_theme_row_lists_three_segments_in_desktop_order() {
        let choices = theme_choices(ThemeMode::Dark);
        assert_eq!("Match system", choices[0].label);
        assert_eq!("Dark", choices[1].label);
        assert_eq!("Light", choices[2].label);
        assert!(choices[1].selected);
    }

    #[test]
    fn the_length_row_comes_and_goes_with_the_transition() {
        let mut values = values();
        let library = Library::default();
        let empty_eq = EqualiserSettingsRow {
            on: false,
            preset_name: "Custom".to_owned(),
            own_songs: 0,
            own_albums: 0,
        };
        let scan = ScanStatus::default();
        let bulk = BulkStatus::default();
        let saved = HashSet::new();
        let interests = Interests::default();
        let backup = BackupStatus::Idle;
        let state = build(&input(
            &values,
            &[],
            &scan,
            &library,
            &saved,
            &bulk,
            &analysis(AnalysisState::Idle),
            &empty_eq,
            &interests,
            &backup,
        ));
        assert!(state.crossfade_length.is_none());
        assert_eq!(
            "The next song starts when this one ends.",
            state.transitions.status
        );

        values.transitions = TransitionMode::Smart;
        let state = build(&input(
            &values,
            &[],
            &scan,
            &library,
            &saved,
            &bulk,
            &analysis(AnalysisState::Idle),
            &empty_eq,
            &interests,
            &backup,
        ));
        let length = state.crossfade_length.unwrap();
        assert_eq!("6 seconds", length.summary);
        assert_eq!(6, length.choices.len());
        assert!(
            length
                .choices
                .iter()
                .any(|choice| choice.value == 6 && choice.selected)
        );
        assert_eq!(strings::SETTINGS_CROSSFADE_LENGTH_SMART_BODY, length.status);
        assert!(state.transitions.status.starts_with("Starts the next song"));
    }

    #[test]
    fn folder_rows_show_missing_scanning_and_home_paths() {
        let folders = [
            FolderState {
                path: PathBuf::from("/Users/me/Music/Hindi"),
                volume: String::new(),
                missing: false,
                denied: false,
                songs: 1_204,
            },
            FolderState {
                path: PathBuf::from("/Volumes/Gone/Music"),
                volume: String::new(),
                missing: true,
                denied: false,
                songs: 0,
            },
        ];
        let scan = ScanStatus::default();
        let rows = folder_rows(&folders, &scan, Some(Path::new("/Users/me")));
        assert_eq!("Hindi", rows[0].name);
        assert_eq!("~/Music/Hindi", rows[0].display_path);
        assert_eq!("1,204 songs", rows[0].status);
        assert_eq!("Remove Hindi", rows[0].remove_cd);
        assert!(rows[0].can_show_in_file_manager);
        assert_eq!(strings::DESKTOP_FOLDER_MISSING_BODY, rows[1].status);
        assert!(!rows[1].can_show_in_file_manager);

        let scanning = ScanStatus {
            running: true,
            ..ScanStatus::default()
        };
        assert_eq!(
            strings::ONBOARDING_SCANNING,
            folder_rows(&folders, &scanning, None)[0].status
        );
    }

    #[test]
    fn lyrics_rows_report_progress_and_failures() {
        let values = values();
        let library = Library::default();
        let equaliser = EqualiserSettingsRow {
            on: false,
            preset_name: "Custom".to_owned(),
            own_songs: 0,
            own_albums: 0,
        };
        let interests = Interests::default();
        let backup = BackupStatus::Idle;
        let scan = ScanStatus::default();
        let bulk = BulkStatus {
            running: true,
            done: 40,
            total: 100,
            found: 12,
            failed: 0,
            gave_up: false,
        };
        let saved = HashSet::new();
        let state = build(&input(
            &values,
            &[],
            &scan,
            &library,
            &saved,
            &bulk,
            &analysis(AnalysisState::Idle),
            &equaliser,
            &interests,
            &backup,
        ));
        assert!(!state.download_lyrics.enabled);
        let progress = state.download_lyrics.progress.unwrap();
        assert!((progress.fraction - 0.4).abs() < 1e-6);
        assert_eq!("Checked 40 of 100, found 12", progress.status);

        let failed = BulkStatus {
            running: false,
            failed: 2,
            ..BulkStatus::default()
        };
        let state = build(&input(
            &values,
            &[],
            &scan,
            &library,
            &saved,
            &failed,
            &analysis(AnalysisState::Idle),
            &equaliser,
            &interests,
            &backup,
        ));
        assert_eq!(
            "2 songs couldn't be checked. Download again to retry them.",
            state.download_lyrics.failure.unwrap()
        );
    }

    #[test]
    fn analysis_rows_name_every_state() {
        let cases = [
            (
                AnalysisState::Running,
                "Analysing songs: 412 of 1,280",
                Some(AnalysisAction::Pause),
            ),
            (
                AnalysisState::Paused,
                "412 of 1,280 songs analysed. Analysis is paused.",
                Some(AnalysisAction::Resume),
            ),
            (
                AnalysisState::Waiting,
                "412 of 1,280 songs analysed. The rest continue when this computer is plugged in.",
                Some(AnalysisAction::AnalyseNow),
            ),
            (AnalysisState::Done, "All 1,280 songs analysed.", None),
        ];
        for (state, status, button) in cases {
            let row = build_analysis(&analysis(state));
            assert_eq!(status, row.status);
            assert_eq!(button, row.button.map(|(action, _)| action));
        }
    }

    #[test]
    fn interests_summary_joins_only_the_parts_that_are_picked() {
        let interests = Interests {
            moods: vec!["focus".to_owned(), "chill".to_owned()],
            genres: vec!["rock".to_owned(), "jazz".to_owned(), "pop".to_owned()],
            languages: vec!["ta".to_owned(), "en".to_owned()],
            updated_at: 1,
        };
        assert_eq!(
            "Chill, Focus · 3 genres · Tamil, English",
            interests_summary(&interests)
        );
        assert_eq!(
            strings::SETTINGS_INTERESTS_NONE,
            interests_summary(&Interests::default())
        );
    }

    #[test]
    fn backup_rows_disable_both_rows_while_work_runs() {
        let values = values();
        let library = Library::default();
        let equaliser = EqualiserSettingsRow {
            on: false,
            preset_name: "Custom".to_owned(),
            own_songs: 0,
            own_albums: 0,
        };
        let scan = ScanStatus::default();
        let bulk = BulkStatus::default();
        let saved = HashSet::new();
        let interests = Interests::default();
        let backup = BackupStatus::Saving;
        let state = build(&input(
            &values,
            &[],
            &scan,
            &library,
            &saved,
            &bulk,
            &analysis(AnalysisState::Idle),
            &equaliser,
            &interests,
            &backup,
        ));
        assert!(!state.backup.enabled);
        assert_eq!(
            Some(strings::SETTINGS_BACKUP_SAVING),
            state.backup.save_status
        );
        assert_eq!(None, state.backup.dialog);
        assert!(state.saved_lyrics.starts_with("0 of 0 songs"));
    }
}
