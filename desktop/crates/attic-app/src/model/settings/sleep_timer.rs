//! Port of `ui/SleepTimerText.kt` and the sleep-timer part of `ui/model/SheetModels.kt`.
//!
//! The timer's arithmetic lives in `attic_core::sleep_timer`; this is what the dialog and the
//! track menu draw. DESIGN.md keeps it as a dialog and a menu item, not a Settings row.

use attic_core::sleep_timer::{SleepChoice, SleepTimerStatus};
use attic_core::strings;
use attic_core::strings::fmt;

/// One row in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepTimerRow {
    pub choice: SleepChoice,
    pub label: &'static str,
    pub selected: bool,
}

/// What the dialog draws.
#[derive(Debug, Clone, PartialEq)]
pub struct SleepTimerState {
    pub title: &'static str,
    pub summary: String,
    pub rows: Vec<SleepTimerRow>,
    pub cancel: &'static str,
}

/// The choices in the order the menu and dialog list them, with their labels.
pub const CHOICES: [(SleepChoice, &str); 6] = [
    (SleepChoice::Minutes15, strings::SLEEP_TIMER_15),
    (SleepChoice::Minutes30, strings::SLEEP_TIMER_30),
    (SleepChoice::Minutes45, strings::SLEEP_TIMER_45),
    (SleepChoice::Minutes60, strings::SLEEP_TIMER_60),
    (SleepChoice::EndOfSong, strings::SLEEP_TIMER_END_OF_SONG),
    (SleepChoice::Off, strings::SLEEP_TIMER_OFF),
];

/// The line under the dialog's title, also the track menu item's trailing text. Nothing while off,
/// "After this song" for the fifth row, then whole minutes rounded up or under a minute.
pub fn summary(choice: SleepChoice, remaining_ms: Option<i64>) -> String {
    match choice {
        SleepChoice::Off => String::new(),
        SleepChoice::EndOfSong => strings::SLEEP_TIMER_STOPS_AFTER_SONG.to_owned(),
        _ => match remaining_ms {
            Some(ms) if ms >= 60_000 => fmt(
                strings::SLEEP_TIMER_MINUTES_LEFT,
                &[&((ms + 59_999) / 60_000)],
            ),
            _ => strings::SLEEP_TIMER_UNDER_A_MINUTE.to_owned(),
        },
    }
}

/// Builds the picker from the engine's status and the current player time.
pub fn build(status: &SleepTimerStatus, now_elapsed_ms: i64) -> SleepTimerState {
    SleepTimerState {
        title: strings::SLEEP_TIMER,
        summary: summary(status.choice, status.remaining_ms(now_elapsed_ms)),
        rows: CHOICES
            .iter()
            .map(|(choice, label)| SleepTimerRow {
                choice: *choice,
                label,
                selected: *choice == status.choice,
            })
            .collect(),
        cancel: strings::CANCEL,
    }
}

/// The snackbar for choosing a row.
pub fn choice_message(choice: SleepChoice) -> String {
    match choice {
        SleepChoice::Off => strings::MESSAGE_SLEEP_TIMER_OFF.to_owned(),
        SleepChoice::EndOfSong => strings::MESSAGE_SLEEP_TIMER_END_OF_SONG.to_owned(),
        _ => fmt(strings::MESSAGE_SLEEP_TIMER_SET, &[&choice.minutes()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_rounds_minutes_up_and_keeps_its_place_while_off() {
        assert_eq!("", summary(SleepChoice::Off, None));
        assert_eq!(
            strings::SLEEP_TIMER_STOPS_AFTER_SONG,
            summary(SleepChoice::EndOfSong, None)
        );
        assert_eq!(
            "12 min left",
            summary(SleepChoice::Minutes15, Some(11 * 60_000 + 1_000))
        );
        assert_eq!("1 min left", summary(SleepChoice::Minutes15, Some(60_000)));
        assert_eq!(
            strings::SLEEP_TIMER_UNDER_A_MINUTE,
            summary(SleepChoice::Minutes15, Some(59_999))
        );
        assert_eq!(
            strings::SLEEP_TIMER_UNDER_A_MINUTE,
            summary(SleepChoice::Minutes15, None)
        );
    }

    #[test]
    fn the_dialog_marks_the_chosen_row() {
        let state = build(
            &SleepTimerStatus {
                choice: SleepChoice::Minutes30,
                ends_at_elapsed_ms: Some(30 * 60_000),
            },
            0,
        );
        assert_eq!(6, state.rows.len());
        assert_eq!(strings::SLEEP_TIMER_15, state.rows[0].label);
        assert_eq!(strings::SLEEP_TIMER_END_OF_SONG, state.rows[4].label);
        assert!(state.rows[1].selected);
        assert_eq!("30 min left", state.summary);
        assert_eq!("Cancel", state.cancel);
    }

    #[test]
    fn the_snackbar_names_what_will_happen() {
        assert_eq!(
            "Music will pause in 30 minutes",
            choice_message(SleepChoice::Minutes30)
        );
        assert_eq!(
            strings::MESSAGE_SLEEP_TIMER_END_OF_SONG,
            choice_message(SleepChoice::EndOfSong)
        );
        assert_eq!(
            strings::MESSAGE_SLEEP_TIMER_OFF,
            choice_message(SleepChoice::Off)
        );
    }
}
