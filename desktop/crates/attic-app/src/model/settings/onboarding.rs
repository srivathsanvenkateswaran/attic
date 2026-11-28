//! Port of `ui/model/OnboardingModel.kt`: the first run's steps, folder list and scan state.
//!
//! Android asks for music and notification permissions and offers a style picker. Desktop has no
//! such prompts and one style, so its steps are Welcome, Add your music, Theme and Library. The
//! folder picker, the scan thread and the lyrics download are app actions; the model carries the
//! rows, values and labels they act on.

use attic_core::models::Library;
use attic_core::strings;
use attic_core::strings::fmt;
use attic_store::settings::ThemeMode;

use crate::services::analysis::AnalysisSnapshot;
use crate::services::library::{FolderState, ScanStatus};

use super::{count, settings::MusicFolderRow, settings::folder_rows};

/// The first run's steps, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnboardingStep {
    Welcome,
    Music,
    Theme,
    Library,
}

impl OnboardingStep {
    pub const ALL: [Self; 4] = [Self::Welcome, Self::Music, Self::Theme, Self::Library];

    /// The next step, or `None` on the last one.
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Welcome => Some(Self::Music),
            Self::Music => Some(Self::Theme),
            Self::Theme => Some(Self::Library),
            Self::Library => None,
        }
    }

    /// The previous step, or `None` on Welcome.
    pub fn previous(self) -> Option<Self> {
        match self {
            Self::Welcome => None,
            Self::Music => Some(Self::Welcome),
            Self::Theme => Some(Self::Music),
            Self::Library => Some(Self::Theme),
        }
    }
}

/// The first library scan as the last step shows it. Android's `LibraryScan`, with desktop's
/// "found none" case and the figures its scan block draws.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryScan {
    Scanning {
        folders_done: usize,
        folders_total: usize,
        files_found: usize,
        songs_added: usize,
        fraction: Option<f32>,
    },
    Found {
        count: usize,
    },
    FoundNone,
}

/// The three figures in the scan block.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanBlock {
    pub folders: String,
    pub files: String,
    pub songs: String,
    pub fraction: Option<f32>,
}

/// One first-run step, as the screen draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct OnboardingState {
    pub step: OnboardingStep,
    /// 1-based, for "Step 2 of 4".
    pub position: usize,
    pub step_cd: String,
    pub title: String,
    pub body: &'static str,
    pub button_label: &'static str,
    /// The last step's theme is the only setting on the first run besides the lyrics offer.
    pub theme: ThemeMode,
    pub theme_choices: Vec<super::settings::SettingChoice<ThemeMode>>,
    /// The folders chosen so far, in the order they were added.
    pub folders: Vec<MusicFolderRow>,
    pub drop_line: &'static str,
    pub add_another: &'static str,
    pub scan: LibraryScan,
    pub scan_block: ScanBlock,
    /// Step 2 needs at least one reachable folder before Continue.
    pub can_continue: bool,
    /// Whether "Start listening" also downloads lyrics for every song.
    pub download_lyrics: bool,
    pub download_title: &'static str,
    pub download_body: &'static str,
    pub radio_note: &'static str,
    pub radio_settings: &'static str,
}

/// Inputs for [`build`]. The scan and folder snapshots come from the library service, and the
/// counts from the built library.
#[derive(Debug, Clone)]
pub struct OnboardingInput<'a> {
    pub step: OnboardingStep,
    pub theme: ThemeMode,
    pub folders: &'a [FolderState],
    pub scan: &'a ScanStatus,
    pub library: &'a Library,
    /// Kept so callers pass the analysis state the first run's note describes. The note is fixed
    /// text, so nothing is drawn from the snapshot itself.
    pub analysis: &'a AnalysisSnapshot,
    pub download_lyrics: bool,
}

/// Builds one step of the first run.
pub fn build(input: &OnboardingInput<'_>) -> OnboardingState {
    let step = input.step;
    let position = match step {
        OnboardingStep::Welcome => 1,
        OnboardingStep::Music => 2,
        OnboardingStep::Theme => 3,
        OnboardingStep::Library => 4,
    };
    let step_cd = fmt(strings::ONBOARDING_STEP, &[&position, &4]);
    let folders = folder_rows(input.folders, input.scan, None);
    let usable = folders.iter().any(|folder| !folder.missing);

    let scan = if input.scan.running {
        LibraryScan::Scanning {
            folders_done: input.scan.folders_done,
            folders_total: input.scan.folders_total,
            files_found: input.scan.files_seen,
            songs_added: input.scan.songs_added,
            fraction: input.scan.fraction,
        }
    } else if input.library.tracks.is_empty() {
        LibraryScan::FoundNone
    } else {
        LibraryScan::Found {
            count: input.library.tracks.len(),
        }
    };

    let scan_block = ScanBlock {
        folders: fmt(
            strings::DESKTOP_SCAN_FOLDERS_VALUE,
            &[
                &count(input.scan.folders_done),
                &count(input.scan.folders_total),
            ],
        ),
        files: count(input.scan.files_seen),
        songs: count(input.scan.songs_added),
        fraction: input.scan.fraction,
    };

    let (title, body, button_label) = match step {
        OnboardingStep::Welcome => (
            strings::ONBOARDING_WELCOME_TITLE.to_owned(),
            strings::DESKTOP_ONBOARDING_WELCOME_BODY,
            strings::ONBOARDING_GET_STARTED,
        ),
        OnboardingStep::Music => (
            strings::ONBOARDING_ACCESS_TITLE.to_owned(),
            strings::DESKTOP_ONBOARDING_FOLDERS_BODY,
            if usable {
                strings::ONBOARDING_CONTINUE
            } else {
                strings::DESKTOP_FOLDERS_CHOOSE
            },
        ),
        OnboardingStep::Theme => (
            strings::ONBOARDING_LOOK_TITLE.to_owned(),
            strings::ONBOARDING_LOOK_BODY,
            strings::ONBOARDING_CONTINUE,
        ),
        OnboardingStep::Library => (
            match &scan {
                LibraryScan::Scanning { .. } => strings::ONBOARDING_SCANNING.to_owned(),
                LibraryScan::Found { count: found } => {
                    fmt(strings::onboarding_found(*found as i64), &[&count(*found)])
                }
                LibraryScan::FoundNone => strings::DESKTOP_EMPTY_NO_FOLDERS_TITLE.to_owned(),
            },
            "",
            strings::ONBOARDING_START,
        ),
    };

    OnboardingState {
        step,
        position,
        step_cd,
        title,
        body,
        button_label,
        theme: input.theme,
        theme_choices: super::settings::theme_choices(input.theme),
        folders,
        drop_line: strings::DESKTOP_ONBOARDING_FOLDERS_DROP,
        add_another: strings::DESKTOP_FOLDERS_ADD_ANOTHER,
        scan,
        scan_block,
        can_continue: step != OnboardingStep::Music || usable,
        download_lyrics: input.download_lyrics,
        download_title: strings::SETTINGS_LYRICS_DOWNLOAD_ALL,
        download_body: strings::SETTINGS_LYRICS_PRIVACY,
        radio_note: strings::DESKTOP_ONBOARDING_RADIO_NOTE,
        radio_settings: strings::ONBOARDING_RADIO_SETTINGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn folder(path: &str, missing: bool, songs: usize) -> FolderState {
        FolderState {
            path: PathBuf::from(path),
            volume: String::new(),
            missing,
            denied: false,
            songs,
        }
    }

    fn input<'a>(
        step: OnboardingStep,
        folders: &'a [FolderState],
        scan: &'a ScanStatus,
        library: &'a Library,
        analysis: &'a AnalysisSnapshot,
    ) -> OnboardingInput<'a> {
        OnboardingInput {
            step,
            theme: ThemeMode::System,
            folders,
            scan,
            library,
            analysis,
            download_lyrics: false,
        }
    }

    #[test]
    fn steps_follow_the_desktop_order() {
        assert_eq!(Some(OnboardingStep::Music), OnboardingStep::Welcome.next());
        assert_eq!(
            Some(OnboardingStep::Welcome),
            OnboardingStep::Music.previous()
        );
        assert_eq!(None, OnboardingStep::Library.next());
    }

    #[test]
    fn music_step_needs_a_reachable_folder() {
        let library = Library::default();
        let analysis = AnalysisSnapshot {
            state: crate::services::analysis::AnalysisState::Idle,
            done: 0,
            total: 0,
            current: None,
            pause_reason: None,
        };
        let scan = ScanStatus::default();
        let missing = [folder("/Volumes/Gone/Music", true, 0)];
        let state = build(&input(
            OnboardingStep::Music,
            &missing,
            &scan,
            &library,
            &analysis,
        ));
        assert!(!state.can_continue);
        assert_eq!(strings::DESKTOP_FOLDERS_CHOOSE, state.button_label);
        assert_eq!(2, state.position);
        assert_eq!("Step 2 of 4", state.step_cd);

        let here = [folder("/Users/me/Music", false, 12)];
        let state = build(&input(
            OnboardingStep::Music,
            &here,
            &scan,
            &library,
            &analysis,
        ));
        assert!(state.can_continue);
        assert_eq!(strings::ONBOARDING_CONTINUE, state.button_label);
        assert_eq!("12 songs", state.folders[0].status);
    }

    #[test]
    fn library_step_shows_scanning_found_or_nothing() {
        let mut library = Library::default();
        let analysis = AnalysisSnapshot {
            state: crate::services::analysis::AnalysisState::Idle,
            done: 0,
            total: 0,
            current: None,
            pause_reason: None,
        };
        let mut scan = ScanStatus {
            running: true,
            folders_done: 2,
            folders_total: 3,
            files_seen: 1_284,
            songs_added: 19,
            fraction: Some(0.5),
            ..ScanStatus::default()
        };
        let state = build(&input(
            OnboardingStep::Library,
            &[],
            &scan,
            &library,
            &analysis,
        ));
        assert_eq!(
            LibraryScan::Scanning {
                folders_done: 2,
                folders_total: 3,
                files_found: 1_284,
                songs_added: 19,
                fraction: Some(0.5),
            },
            state.scan
        );
        assert_eq!("2 of 3", state.scan_block.folders);
        assert_eq!("1,284", state.scan_block.files);
        assert_eq!("19", state.scan_block.songs);

        scan.running = false;
        let state = build(&input(
            OnboardingStep::Library,
            &[],
            &scan,
            &library,
            &analysis,
        ));
        assert_eq!(LibraryScan::FoundNone, state.scan);
        assert_eq!(strings::ONBOARDING_START, state.button_label);

        library.tracks.push(attic_core::models::Track {
            key: "song".to_owned(),
            media_id: 1,
            title: "Song".to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: Vec::new(),
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 1_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("/Music/song.mp3"),
        });
        let state = build(&input(
            OnboardingStep::Library,
            &[],
            &scan,
            &library,
            &analysis,
        ));
        assert_eq!(LibraryScan::Found { count: 1 }, state.scan);
        assert_eq!("Found 1 song", state.title);
    }
}
