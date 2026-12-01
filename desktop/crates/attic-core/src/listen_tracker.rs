//! Port of playback/ListenTracker.kt. Measures how long each song was actually heard, for the
//! listening log. Callers pass the current time in milliseconds, so tests need no clock.

/// A finished listen. `started_at` and `listened_ms` are milliseconds since the epoch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listen {
    pub key: String,
    pub started_at: i64,
    pub listened_ms: i64,
    pub duration_ms: i64,
    pub outcome: String,
}

/// Measures only the time during which `playing(true)` was in force.
#[derive(Debug, Clone, Default)]
pub struct ListenTracker {
    key: Option<String>,
    duration_ms: i64,
    started_at: i64,
    listened_ms: i64,
    playing_since: Option<i64>,
}

impl ListenTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Begin a listen for `key` at `now_ms`.
    pub fn start(&mut self, key: String, duration_ms: i64, now_ms: i64) {
        self.key = Some(key);
        self.duration_ms = duration_ms;
        self.started_at = now_ms;
        self.listened_ms = 0;
        self.playing_since = None;
    }

    /// Playback started or stopped at `now_ms`. Only the time between a start and a stop counts.
    pub fn playing(&mut self, is_playing: bool, now_ms: i64) {
        match (is_playing, self.playing_since) {
            (true, None) => self.playing_since = Some(now_ms),
            (false, Some(since)) => {
                self.listened_ms += now_ms - since;
                self.playing_since = None;
            }
            _ => {}
        }
    }

    /// The finished listen, or `None` if nothing was heard. `automatic` means the song ended by
    /// itself.
    pub fn finish(&mut self, automatic: bool, now_ms: i64) -> Option<Listen> {
        self.playing(false, now_ms);
        let key = self.key.take()?;
        if self.listened_ms <= 0 {
            return None;
        }
        let heard = self.listened_ms as f64;
        let outcome = if automatic || heard >= self.duration_ms as f64 * FINISHED_SHARE {
            FINISHED
        } else if heard < self.duration_ms as f64 * SKIPPED_SHARE {
            SKIPPED
        } else {
            PARTIAL
        };
        Some(Listen {
            key,
            started_at: self.started_at,
            listened_ms: self.listened_ms,
            duration_ms: self.duration_ms,
            outcome: outcome.to_owned(),
        })
    }
}

/// The song ended by itself, or the listener heard almost all of it.
pub const FINISHED: &str = "finished";
/// The listener heard part of the song.
pub const PARTIAL: &str = "partial";
/// The listener moved on early.
pub const SKIPPED: &str = "skipped";
/// The song was removed from the queue while playing.
pub const REMOVED: &str = "removed";
/// Heard share at or above which a song counts as finished.
pub const FINISHED_SHARE: f64 = 0.9;
/// Heard share below which a song counts as skipped.
pub const SKIPPED_SHARE: f64 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_playing_time_counts() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        tracker.playing(false, 11_000);
        tracker.playing(true, 61_000);
        let listen = tracker.finish(false, 66_000).unwrap();
        assert_eq!(listen.listened_ms, 15_000);
        assert_eq!(listen.key, "a");
        assert_eq!(listen.started_at, 1_000);
    }

    #[test]
    fn ending_by_itself_is_finished() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        assert_eq!(tracker.finish(true, 2_000).unwrap().outcome, FINISHED);
    }

    #[test]
    fn moving_on_near_the_end_is_finished() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        assert_eq!(tracker.finish(false, 186_000).unwrap().outcome, FINISHED);
    }

    #[test]
    fn moving_on_early_is_skipped() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        assert_eq!(tracker.finish(false, 21_000).unwrap().outcome, SKIPPED);
    }

    #[test]
    fn moving_on_midway_is_partial() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        assert_eq!(tracker.finish(false, 131_000).unwrap().outcome, PARTIAL);
    }

    #[test]
    fn a_song_never_heard_is_not_logged() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        assert!(tracker.finish(false, 1_000).is_none());
    }

    #[test]
    fn finishing_twice_logs_once() {
        let mut tracker = ListenTracker::new();
        tracker.start("a".to_owned(), 200_000, 1_000);
        tracker.playing(true, 1_000);
        tracker.finish(false, 2_000);
        assert!(tracker.finish(false, 2_000).is_none());
    }
}
