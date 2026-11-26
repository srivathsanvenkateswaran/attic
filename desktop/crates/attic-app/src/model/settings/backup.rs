//! Ports `ui/model/BackupController.kt` and `ui/model/BackupText.kt`.
//!
//! The Android controller chooses files with the system picker and runs the work on coroutines.
//! Both are the app's job here. What stays in the model is the status a screen draws, the allowed
//! transitions between its states, and the sentences in the restore dialogs.

use attic_core::backup::RestoreReport;
use attic_core::strings;
use attic_core::strings::fmt;

pub use crate::services::backup::{BackupSummary, RestoreProblem};

use super::{count, long_date, signed_count};

/// Where backing up or restoring has got to. Android's `BackupStatus`. The chosen file stays with
/// the app; only the counts the dialog needs are copied here.
#[derive(Debug, Clone, PartialEq)]
pub enum BackupStatus {
    Idle,
    Saving,
    Reading,
    Confirming { summary: BackupSummary },
    Restoring,
    Restored { report: RestoreReport },
    Failed { problem: RestoreProblem },
}

impl BackupStatus {
    /// Starts a save. A second click while anything is running is ignored.
    pub fn begin_save(self) -> Option<Self> {
        matches!(self, Self::Idle).then_some(Self::Saving)
    }

    /// Starts reading the chosen file.
    pub fn begin_read(self) -> Option<Self> {
        matches!(self, Self::Idle).then_some(Self::Reading)
    }

    /// The file was read; its counts are ready for the question.
    pub fn ready(self, summary: BackupSummary) -> Option<Self> {
        matches!(self, Self::Reading).then_some(Self::Confirming { summary })
    }

    /// The write finished. The result is a snackbar, not a dialog.
    pub fn finish_save(self) -> Option<Self> {
        matches!(self, Self::Saving).then_some(Self::Idle)
    }

    /// The person confirmed the question; the merge starts.
    pub fn begin_restore(self) -> Option<Self> {
        matches!(self, Self::Confirming { .. }).then_some(Self::Restoring)
    }

    /// The merge finished.
    pub fn finish_restore(self, report: RestoreReport) -> Option<Self> {
        matches!(self, Self::Restoring).then_some(Self::Restored { report })
    }

    /// Reading or merging failed.
    pub fn fail(self, problem: RestoreProblem) -> Option<Self> {
        matches!(self, Self::Reading | Self::Restoring).then_some(Self::Failed { problem })
    }

    /// Closes the question, result or problem. Ignored while work is running.
    pub fn dismiss(self) -> Option<Self> {
        matches!(
            self,
            Self::Confirming { .. } | Self::Restored { .. } | Self::Failed { .. }
        )
        .then_some(Self::Idle)
    }

    /// The status a screen draws at this point.
    pub fn ui(&self) -> BackupUiState {
        build(self)
    }
}

/// The backup rows' state, derived from [`BackupStatus`]. Android's `BackupUiState`.
#[derive(Debug, Clone, PartialEq)]
pub struct BackupUiState {
    pub saving: bool,
    /// Reading the chosen file or merging it in.
    pub restoring: bool,
    pub confirm: Option<BackupSummary>,
    pub restored: Option<RestoreReport>,
    pub problem: Option<RestoreProblem>,
    /// The question or one of the two results, if one is due.
    pub dialog: Option<BackupDialog>,
}

/// Which dialog the backup rows show. At most one is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupDialog {
    Confirm(BackupSummary),
    Restored(RestoreReport),
    Failed(RestoreProblem),
}

impl BackupUiState {
    pub fn busy(&self) -> bool {
        self.saving || self.restoring
    }
}

/// Converts a status into what a screen draws. Android's `BackupUiState.of`.
pub fn build(status: &BackupStatus) -> BackupUiState {
    let (confirm, restored, problem, dialog) = match status {
        BackupStatus::Confirming { summary } => (
            Some(*summary),
            None,
            None,
            Some(BackupDialog::Confirm(*summary)),
        ),
        BackupStatus::Restored { report } => (
            None,
            Some(report.clone()),
            None,
            Some(BackupDialog::Restored(report.clone())),
        ),
        BackupStatus::Failed { problem } => (
            None,
            None,
            Some(*problem),
            Some(BackupDialog::Failed(*problem)),
        ),
        _ => (None, None, None, None),
    };
    BackupUiState {
        saving: matches!(status, BackupStatus::Saving),
        restoring: matches!(status, BackupStatus::Reading | BackupStatus::Restoring),
        confirm,
        restored,
        problem,
        dialog,
    }
}

fn counted(template: &str, n: i32) -> String {
    fmt(template, &[&signed_count(n)])
}

/// "Made 23 November 2026, with 31 favourites, …". Android's `restoreConfirmBody`, with the
/// desktop's wording for this computer rather than a phone.
pub fn restore_confirm_body(summary: &BackupSummary) -> String {
    fmt(
        strings::DESKTOP_RESTORE_CONFIRM_BODY,
        &[
            &long_date(summary.created_at).unwrap_or_default(),
            &counted(
                strings::backup_favourites(summary.likes as i64),
                summary.likes,
            ),
            &counted(
                strings::backup_playlists(summary.playlists as i64),
                summary.playlists,
            ),
            &counted(strings::backup_plays(summary.plays as i64), summary.plays),
            &counted(
                strings::backup_lyrics(summary.lyrics as i64),
                summary.lyrics,
            ),
        ],
    )
}

/// What the restore added, then how many of the backup's songs are here. Android's
/// `restoreResultBody`; the sentences are joined with a space.
pub fn restore_result_body(report: &RestoreReport) -> String {
    let added = report.likes_added
        + report.playlists_added
        + report.playlists_merged
        + report.listens_added
        + report.lyrics_added;
    let mut parts: Vec<String> = Vec::new();
    if added == 0 {
        parts.push(strings::DESKTOP_RESTORE_DONE_NOTHING.to_owned());
    } else {
        parts.push(fmt(
            strings::RESTORE_DONE_ADDED,
            &[
                &counted(
                    strings::backup_favourites(report.likes_added as i64),
                    report.likes_added,
                ),
                &counted(
                    strings::backup_playlists(report.playlists_added as i64),
                    report.playlists_added,
                ),
                &counted(
                    strings::backup_plays(report.listens_added as i64),
                    report.listens_added,
                ),
                &counted(
                    strings::backup_lyrics(report.lyrics_added as i64),
                    report.lyrics_added,
                ),
            ],
        ));
        if report.playlists_merged > 0 {
            parts.push(counted(
                strings::restore_done_merged(report.playlists_merged as i64),
                report.playlists_merged,
            ));
        }
    }
    let total = report.songs_matched + report.songs_missing;
    if total > 0 {
        parts.push(fmt(
            strings::desktop_restore_done_matched(total as i64),
            &[
                &count(report.songs_matched.max(0) as usize),
                &count(total.max(0) as usize),
            ],
        ));
        if report.songs_missing > 0 {
            parts.push(strings::DESKTOP_RESTORE_DONE_MISSING.to_owned());
        }
    }
    parts.join(" ")
}

/// Why a restore could not be used. Android's `restoreProblemBody`.
pub fn restore_problem_body(problem: RestoreProblem) -> &'static str {
    match problem {
        RestoreProblem::NotABackup => strings::RESTORE_PROBLEM_NOT_BACKUP,
        RestoreProblem::TooNew => strings::RESTORE_PROBLEM_TOO_NEW,
        RestoreProblem::Damaged => strings::RESTORE_PROBLEM_DAMAGED,
        RestoreProblem::TooLarge => strings::RESTORE_PROBLEM_TOO_LARGE,
        RestoreProblem::CouldNotOpen => strings::RESTORE_PROBLEM_OPEN,
        RestoreProblem::Failed => strings::RESTORE_PROBLEM_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary() -> BackupSummary {
        BackupSummary {
            created_at: jiff::civil::date(2026, 11, 23)
                .at(9, 0, 0, 0)
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .unwrap()
                .timestamp()
                .as_millisecond(),
            likes: 31,
            playlists: 2,
            plays: 6_212,
            lyrics: 112,
        }
    }

    #[test]
    fn confirm_lists_grouped_counts_and_a_long_date() {
        let body = restore_confirm_body(&summary());
        assert!(body.starts_with("Made 23 November 2026, with 31 favourites, 2 playlists, 6,212 plays and lyrics for 112 songs."), "{body}");
        assert!(body.contains("nothing here is deleted"), "{body}");
    }

    #[test]
    fn result_says_when_nothing_was_added() {
        assert_eq!(
            strings::DESKTOP_RESTORE_DONE_NOTHING,
            restore_result_body(&RestoreReport::default())
        );
    }

    #[test]
    fn result_counts_what_was_added_and_matched() {
        let report = RestoreReport {
            likes_added: 3,
            playlists_added: 1,
            playlists_merged: 2,
            listens_added: 12,
            lyrics_added: 4,
            songs_matched: 7,
            songs_missing: 1,
            ..RestoreReport::default()
        };
        let body = restore_result_body(&report);
        assert!(
            body.starts_with("Added 3 favourites, 1 playlist, 12 plays and lyrics for 4 songs."),
            "{body}"
        );
        assert!(
            body.contains("Songs were also added to 2 playlists that already had the same names."),
            "{body}"
        );
        assert!(
            body.contains("7 of 8 songs in the backup are on this computer."),
            "{body}"
        );
        assert!(
            body.ends_with(strings::DESKTOP_RESTORE_DONE_MISSING),
            "{body}"
        );
    }

    #[test]
    fn every_problem_has_its_sentence() {
        for (problem, body) in [
            (
                RestoreProblem::NotABackup,
                strings::RESTORE_PROBLEM_NOT_BACKUP,
            ),
            (RestoreProblem::TooNew, strings::RESTORE_PROBLEM_TOO_NEW),
            (RestoreProblem::Damaged, strings::RESTORE_PROBLEM_DAMAGED),
            (RestoreProblem::TooLarge, strings::RESTORE_PROBLEM_TOO_LARGE),
            (RestoreProblem::CouldNotOpen, strings::RESTORE_PROBLEM_OPEN),
            (RestoreProblem::Failed, strings::RESTORE_PROBLEM_FAILED),
        ] {
            assert_eq!(body, restore_problem_body(problem));
        }
    }

    #[test]
    fn the_status_only_moves_along_allowed_edges() {
        let idle = BackupStatus::Idle;
        assert_eq!(None, idle.clone().dismiss());
        assert_eq!(Some(BackupStatus::Saving), idle.clone().begin_save());
        assert_eq!(None, BackupStatus::Saving.begin_save());
        assert_eq!(Some(BackupStatus::Reading), idle.clone().begin_read());

        let reading = BackupStatus::Reading;
        assert_eq!(
            None,
            reading.clone().finish_restore(RestoreReport::default())
        );
        let confirming = reading
            .clone()
            .ready(summary())
            .unwrap_or(BackupStatus::Idle);
        assert_eq!(None, confirming.clone().begin_read());
        assert_eq!(
            Some(BackupStatus::Restoring),
            confirming.clone().begin_restore()
        );

        let failed = reading
            .fail(RestoreProblem::Damaged)
            .unwrap_or(idle.clone());
        assert_eq!(Some(idle.clone()), failed.clone().dismiss());
        assert_eq!(None, idle.clone().fail(RestoreProblem::Damaged));
    }

    #[test]
    fn a_status_turns_into_one_dialog_at_most() {
        let ui = build(&BackupStatus::Confirming { summary: summary() });
        assert!(!ui.busy());
        assert_eq!(Some(summary()), ui.confirm);
        assert_eq!(Some(BackupDialog::Confirm(summary())), ui.dialog);

        let busy = build(&BackupStatus::Reading);
        assert!(busy.busy());
        assert!(busy.dialog.is_none());
    }
}
