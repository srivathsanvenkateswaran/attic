//! Port of playback/SleepTimer.kt. The timer's arithmetic, free of the player. Callers pass the
//! current time in milliseconds on every call, so the same arithmetic can be tested without a clock.

/// The sleep timer's choices, in the order the menu lists them. `minutes` is what a session command
/// carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SleepChoice {
    Minutes15,
    Minutes30,
    Minutes45,
    Minutes60,
    EndOfSong,
    #[default]
    Off,
}

impl SleepChoice {
    /// The minutes a session command carries: zero for Off, -1 for End of this song.
    pub fn minutes(self) -> i32 {
        match self {
            Self::Minutes15 => 15,
            Self::Minutes30 => 30,
            Self::Minutes45 => 45,
            Self::Minutes60 => 60,
            Self::EndOfSong => END_OF_SONG,
            Self::Off => 0,
        }
    }

    /// The choice carried by `minutes`, or Off when the value is unknown.
    pub fn of(minutes: i32) -> Self {
        match minutes {
            15 => Self::Minutes15,
            30 => Self::Minutes30,
            45 => Self::Minutes45,
            60 => Self::Minutes60,
            END_OF_SONG => Self::EndOfSong,
            _ => Self::Off,
        }
    }
}

const END_OF_SONG: i32 = -1;

/// What the UI shows of the timer. `ends_at_elapsed_ms` is only set for a countdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SleepTimerStatus {
    pub choice: SleepChoice,
    pub ends_at_elapsed_ms: Option<i64>,
}

impl SleepTimerStatus {
    /// Time left on the countdown, never negative. `None` when there is no countdown.
    pub fn remaining_ms(&self, now_elapsed_ms: i64) -> Option<i64> {
        self.ends_at_elapsed_ms
            .map(|end| (end - now_elapsed_ms).max(0))
    }
}

/// What the caller should do next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Keep playing at `volume`, and call `step` again in `next_check_ms`.
    Play { volume: f32, next_check_ms: i64 },
    /// Time is up: pause and put the volume back. The timer has switched itself off.
    Pause,
    /// The timer is off. Nothing to do until it is set again.
    Idle,
}

/// The sleep timer's arithmetic. The last `FADE_MS` fade the volume down to nothing, so the music
/// doesn't stop mid-phrase.
#[derive(Debug, Clone, Copy, Default)]
pub struct SleepTimer {
    choice: SleepChoice,
    ends_at: Option<i64>,
}

impl SleepTimer {
    pub fn new() -> Self {
        Self::default()
    }

    /// The choice the timer is set to.
    pub fn choice(&self) -> SleepChoice {
        self.choice
    }

    /// What the UI shows of the timer.
    pub fn status(&self) -> SleepTimerStatus {
        SleepTimerStatus {
            choice: self.choice,
            ends_at_elapsed_ms: self.ends_at,
        }
    }

    /// Set or clear the timer. A countdown ends `minutes` from `now_ms`; End of this song has no end
    /// time of its own, because the player stops at the end of the song.
    pub fn set(&mut self, choice: SleepChoice, now_ms: i64) {
        self.choice = choice;
        self.ends_at = if choice.minutes() > 0 {
            Some(now_ms + i64::from(choice.minutes()) * 60_000)
        } else {
            None
        };
    }

    /// `song_remaining_ms` is how much of the current song is left, `None` when its length is
    /// unknown. It only matters for End of this song, which fades on the song's own last seconds.
    pub fn step(&mut self, now_ms: i64, song_remaining_ms: Option<i64>) -> Step {
        match self.choice {
            SleepChoice::Off => Step::Idle,
            SleepChoice::EndOfSong => match song_remaining_ms {
                // The pause itself comes from the player stopping at the end of the song.
                None => Step::Play {
                    volume: 1.0,
                    next_check_ms: SONG_CHECK_MS,
                },
                Some(remaining) => Step::Play {
                    volume: volume_for(remaining),
                    next_check_ms: if remaining <= FADE_MS {
                        FADE_TICK_MS
                    } else {
                        SONG_CHECK_MS
                    },
                },
            },
            _ => match self.ends_at {
                None => Step::Idle,
                Some(end) => {
                    let remaining = end - now_ms;
                    if remaining <= 0 {
                        self.set(SleepChoice::Off, now_ms);
                        Step::Pause
                    } else if remaining <= FADE_MS {
                        Step::Play {
                            volume: volume_for(remaining),
                            next_check_ms: FADE_TICK_MS,
                        }
                    } else {
                        // Wake again when the fade is due; capped so a late wake-up corrects itself soon.
                        Step::Play {
                            volume: 1.0,
                            next_check_ms: (remaining - FADE_MS).min(MAX_WAIT_MS),
                        }
                    }
                }
            },
        }
    }

    /// The player stopped at the end of a song. True when that is the timer's doing, so the caller
    /// should keep it paused and put the volume back. The timer switches off.
    pub fn song_ended(&mut self) -> bool {
        if self.choice != SleepChoice::EndOfSong {
            return false;
        }
        self.set(SleepChoice::Off, 0);
        true
    }

    /// Playback started again. A countdown that ran out while nothing was playing switches off here
    /// rather than pausing the music the person has just started. True when it switched off.
    pub fn resumed(&mut self, now_ms: i64) -> bool {
        let Some(end) = self.ends_at else {
            return false;
        };
        if now_ms < end {
            return false;
        }
        self.set(SleepChoice::Off, now_ms);
        true
    }
}

/// How long the fade lasts.
pub const FADE_MS: i64 = 10_000;
/// How often the volume is updated during the fade.
pub const FADE_TICK_MS: i64 = 100;
/// How often the remaining time of a song is checked while it is longer than the fade.
pub const SONG_CHECK_MS: i64 = 500;
/// The longest wait between checks, so a late wake-up corrects itself soon.
pub const MAX_WAIT_MS: i64 = 30_000;

/// Volume during the last `FADE_MS`, from 0 to 1.
pub fn volume_for(remaining_ms: i64) -> f32 {
    (remaining_ms as f32 / FADE_MS as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_does_nothing() {
        let mut timer = SleepTimer::new();
        assert_eq!(timer.step(1_000_000, Some(5_000)), Step::Idle);
        assert_eq!(timer.choice(), SleepChoice::Off);
    }

    #[test]
    fn a_countdown_plays_at_full_volume_and_wakes_when_the_fade_is_due() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes15, now);
        assert_eq!(timer.status().ends_at_elapsed_ms, Some(now + 15 * 60_000));

        let later = now + 15 * 60_000 - 25_000;
        // 25 s left: full volume, and the next check is when 10 s remain.
        assert_eq!(
            timer.step(later, None),
            Step::Play {
                volume: 1.0,
                next_check_ms: 15_000
            }
        );
    }

    #[test]
    fn a_long_wait_is_capped_so_a_late_wake_up_corrects_itself() {
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes60, 0);
        assert_eq!(
            timer.step(0, None),
            Step::Play {
                volume: 1.0,
                next_check_ms: MAX_WAIT_MS
            }
        );
    }

    #[test]
    fn the_last_ten_seconds_fade_the_volume_down() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes30, now);
        let at_fade = now + 30 * 60_000 - 10_000;
        assert_eq!(
            timer.step(at_fade, None),
            Step::Play {
                volume: 1.0,
                next_check_ms: FADE_TICK_MS
            }
        );
        assert_eq!(
            timer.step(at_fade + 5_000, None),
            Step::Play {
                volume: 0.5,
                next_check_ms: FADE_TICK_MS
            }
        );
        let Step::Play { volume, .. } = timer.step(at_fade + 9_000, None) else {
            panic!("expected a fade step");
        };
        assert!((volume - 0.1).abs() < 0.0001, "volume {volume}");
    }

    #[test]
    fn time_up_pauses_once_and_switches_the_timer_off() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes45, now);
        assert_eq!(timer.step(now + 45 * 60_000, None), Step::Pause);
        assert_eq!(timer.choice(), SleepChoice::Off);
        assert_eq!(timer.status().ends_at_elapsed_ms, None);
        assert_eq!(timer.step(now + 45 * 60_000, None), Step::Idle);
    }

    #[test]
    fn a_check_that_wakes_late_still_pauses() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes15, now);
        assert_eq!(timer.step(now + 20 * 60_000, None), Step::Pause);
    }

    #[test]
    fn remaining_time_counts_down_and_never_goes_negative() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes15, now);
        let later = now + 60_000;
        assert_eq!(timer.status().remaining_ms(later), Some(14 * 60_000));
        assert_eq!(timer.status().remaining_ms(later + 60 * 60_000), Some(0));
    }

    #[test]
    fn turning_it_off_clears_the_end_time() {
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes15, 0);
        timer.set(SleepChoice::Off, 0);
        assert_eq!(timer.step(0, None), Step::Idle);
        assert_eq!(timer.status().ends_at_elapsed_ms, None);
    }

    #[test]
    fn setting_a_new_time_replaces_the_old_one() {
        let now = 1_000_000 + 50 * 60_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes60, 1_000_000);
        timer.set(SleepChoice::Minutes15, now);
        assert_eq!(timer.status().ends_at_elapsed_ms, Some(now + 15 * 60_000));
    }

    #[test]
    fn end_of_song_fades_on_the_songs_last_seconds() {
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::EndOfSong, 0);
        assert_eq!(timer.status().ends_at_elapsed_ms, None);
        assert_eq!(
            timer.step(0, Some(120_000)),
            Step::Play {
                volume: 1.0,
                next_check_ms: SONG_CHECK_MS
            }
        );
        assert_eq!(
            timer.step(0, Some(2_500)),
            Step::Play {
                volume: 0.25,
                next_check_ms: FADE_TICK_MS
            }
        );
        assert_eq!(
            timer.step(0, Some(0)),
            Step::Play {
                volume: 0.0,
                next_check_ms: FADE_TICK_MS
            }
        );
    }

    #[test]
    fn end_of_song_with_an_unknown_length_keeps_full_volume() {
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::EndOfSong, 0);
        assert_eq!(
            timer.step(0, None),
            Step::Play {
                volume: 1.0,
                next_check_ms: SONG_CHECK_MS
            }
        );
    }

    #[test]
    fn end_of_song_pauses_when_the_song_ends_and_only_then() {
        let mut timer = SleepTimer::new();
        assert!(!timer.song_ended());
        timer.set(SleepChoice::Minutes15, 0);
        assert!(!timer.song_ended());
        timer.set(SleepChoice::EndOfSong, 0);
        assert!(timer.song_ended());
        assert_eq!(timer.choice(), SleepChoice::Off);
    }

    #[test]
    fn resuming_after_the_countdown_ran_out_switches_it_off_instead_of_pausing() {
        let now = 1_000_000;
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::Minutes15, now);
        assert!(!timer.resumed(now + 10 * 60_000));
        assert!(timer.resumed(now + 20 * 60_000));
        assert_eq!(timer.step(now + 20 * 60_000, None), Step::Idle);
    }

    #[test]
    fn resuming_leaves_end_of_song_alone() {
        let mut timer = SleepTimer::new();
        timer.set(SleepChoice::EndOfSong, 0);
        assert!(!timer.resumed(0));
        assert_eq!(timer.choice(), SleepChoice::EndOfSong);
    }

    #[test]
    fn choices_map_from_their_minutes() {
        for choice in [
            SleepChoice::Minutes15,
            SleepChoice::Minutes30,
            SleepChoice::Minutes45,
            SleepChoice::Minutes60,
            SleepChoice::EndOfSong,
            SleepChoice::Off,
        ] {
            assert_eq!(SleepChoice::of(choice.minutes()), choice);
        }
        assert_eq!(SleepChoice::of(7), SleepChoice::Off);
    }
}
