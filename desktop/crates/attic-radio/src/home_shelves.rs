//! Home's listening shelves: "On repeat", "Haven't heard in a while" and "Newly added". Pure
//! arithmetic over rows already read from the database, with the time passed in. Ported from
//! `home/HomeShelves.kt`.

use std::collections::{HashMap, HashSet};

/// A song in the library, with when its file arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub key: String,
    /// Seconds since the epoch.
    pub date_added_sec: i64,
}

/// The `history` row: every play, and the last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Played {
    pub key: String,
    pub last_played_at: i64,
    pub play_count: i32,
}

/// One `listening_events` row from the recent window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listen {
    pub key: String,
    pub started_at: i64,
    pub outcome: String,
}

/// Song keys per shelf, best first. A shelf with fewer than four songs is empty, so it hides.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Result {
    pub on_repeat: Vec<String>,
    pub not_lately: Vec<String>,
    pub newly_added: Vec<String>,
}

pub const MIN_SONGS: usize = 4;
pub const MAX_SONGS: usize = 20;
pub const ON_REPEAT_DAYS: i64 = 30;
pub const NOT_LATELY_DAYS: i64 = 60;
pub const NEW_DAYS: i64 = 30;

/// Plays that make a song "often played" for "Haven't heard in a while" when it isn't a favourite.
pub const OFTEN_PLAYED: i32 = 3;

/// An "On repeat" song was heard at least this often in the window.
pub const REPEAT_PLAYS: usize = 2;

const DAY_MS: i64 = 86_400_000;
const LIKE_WORTH: i32 = 3;
const SKIPPED: &str = "skipped";
const REMOVED: &str = "removed";

/// Builds all three shelves from the library, history, recent listens and likes.
pub fn build(
    songs: &[Song],
    played: &[Played],
    recent_listens: &[Listen],
    liked: &HashMap<String, i64>,
    now_ms: i64,
) -> Result {
    let library: HashSet<&str> = songs.iter().map(|song| song.key.as_str()).collect();
    Result {
        on_repeat: on_repeat(recent_listens, &library, now_ms),
        not_lately: not_lately(played, recent_listens, liked, &library, now_ms),
        newly_added: newly_added(songs, now_ms),
    }
}

/// Your most-played songs of the last thirty days. A play is a listen that wasn't skipped or swiped
/// away; a song needs two to count as on repeat. Ties go to the one heard most recently.
pub fn on_repeat(listens: &[Listen], library: &HashSet<&str>, now_ms: i64) -> Vec<String> {
    let since = now_ms.wrapping_sub(ON_REPEAT_DAYS * DAY_MS);
    let counted: Vec<&Listen> = listens
        .iter()
        .filter(|listen| {
            listen.started_at >= since
                && listen.started_at <= now_ms
                && library.contains(listen.key.as_str())
                && listen.outcome != SKIPPED
                && listen.outcome != REMOVED
        })
        .collect();
    let mut plays: HashMap<&str, usize> = HashMap::new();
    let mut latest: HashMap<&str, i64> = HashMap::new();
    for listen in &counted {
        *plays.entry(&listen.key).or_default() += 1;
        let last = latest.entry(&listen.key).or_default();
        *last = (*last).max(listen.started_at);
    }
    let mut keys: Vec<&str> = plays
        .iter()
        .filter(|(_, count)| **count >= REPEAT_PLAYS)
        .map(|(&key, _)| key)
        .collect();
    keys.sort_by(|a, b| {
        plays[b]
            .cmp(&plays[a])
            .then_with(|| latest[b].cmp(&latest[a]))
            .then_with(|| a.cmp(b))
    });
    keys.into_iter()
        .take(MAX_SONGS)
        .map(str::to_string)
        .collect::<Vec<_>>()
        .or_hidden()
}

/// Favourites and often-played songs with nothing heard for sixty days or more. A favourite you have
/// never played counts from the day you liked it. Ranked by plays, a favourite worth three.
pub fn not_lately(
    played: &[Played],
    recent_listens: &[Listen],
    liked: &HashMap<String, i64>,
    library: &HashSet<&str>,
    now_ms: i64,
) -> Vec<String> {
    let cutoff = now_ms.wrapping_sub(NOT_LATELY_DAYS * DAY_MS);
    let mut history: HashMap<&str, &Played> = HashMap::new();
    for row in played {
        history.insert(&row.key, row);
    }
    let heard_recently: HashSet<&str> = recent_listens
        .iter()
        .filter(|listen| listen.started_at > cutoff)
        .map(|listen| listen.key.as_str())
        .collect();
    // The two sets are unioned before filtering, so a liked song with history appears once.
    let candidates: HashSet<&str> = history
        .keys()
        .copied()
        .chain(liked.keys().map(String::as_str))
        .filter(|key| library.contains(key) && !heard_recently.contains(key))
        .collect();
    let plays = |key: &str| history.get(key).map_or(0, |row| row.play_count);
    let score = |key: &str| {
        plays(key)
            + if liked.contains_key(key) {
                LIKE_WORTH
            } else {
                0
            }
    };
    let mut keys: Vec<&str> = candidates
        .into_iter()
        .filter(|key| {
            let last_heard = history.get(key).map_or_else(
                || liked.get(*key).copied().unwrap_or(0),
                |row| row.last_played_at,
            );
            (liked.contains_key(*key) || plays(key) >= OFTEN_PLAYED) && last_heard <= cutoff
        })
        .collect();
    keys.sort_by(|a, b| {
        score(b)
            .cmp(&score(a))
            .then_with(|| {
                history
                    .get(a)
                    .map_or_else(
                        || liked.get(*a).copied().unwrap_or(0),
                        |row| row.last_played_at,
                    )
                    .cmp(&history.get(b).map_or_else(
                        || liked.get(*b).copied().unwrap_or(0),
                        |row| row.last_played_at,
                    ))
            })
            .then_with(|| a.cmp(b))
    });
    keys.into_iter()
        .take(MAX_SONGS)
        .map(str::to_string)
        .collect::<Vec<_>>()
        .or_hidden()
}

/// Files that arrived in the last thirty days, newest first. Empty when every song in the library is
/// that new, since then the shelf would only repeat the library.
pub fn newly_added(songs: &[Song], now_ms: i64) -> Vec<String> {
    let since_sec = now_ms.wrapping_sub(NEW_DAYS * DAY_MS) / 1000;
    let fresh: Vec<&Song> = songs
        .iter()
        .filter(|song| {
            song.date_added_sec >= since_sec && song.date_added_sec.wrapping_mul(1000) <= now_ms
        })
        .collect();
    if fresh.len() == songs.len() {
        return Vec::new();
    }
    let mut fresh = fresh;
    fresh.sort_by(|a, b| {
        b.date_added_sec
            .cmp(&a.date_added_sec)
            .then_with(|| a.key.cmp(&b.key))
    });
    fresh
        .into_iter()
        .take(MAX_SONGS)
        .map(|song| song.key.clone())
        .collect::<Vec<_>>()
        .or_hidden()
}

trait OrHidden {
    fn or_hidden(self) -> Self;
}

impl OrHidden for Vec<String> {
    fn or_hidden(self) -> Self {
        if self.len() >= MIN_SONGS {
            self
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_795_435_200_000; // 23 November 2026, 12:00 UTC.
    const DAY: i64 = 86_400_000;

    fn days_ago(days: i64) -> i64 {
        NOW - days * DAY
    }

    fn days_ago_sec(days: i64) -> i64 {
        days_ago(days) / 1000
    }

    fn library(keys: &[&str], added_days_ago: i64) -> Vec<Song> {
        keys.iter()
            .map(|key| Song {
                key: (*key).to_string(),
                date_added_sec: days_ago_sec(added_days_ago),
            })
            .collect()
    }

    fn listens(key: &str, times: usize, days_ago_value: i64, outcome: &str) -> Vec<Listen> {
        (0..times)
            .map(|i| Listen {
                key: key.to_string(),
                started_at: days_ago(days_ago_value) + i as i64,
                outcome: outcome.to_string(),
            })
            .collect()
    }

    fn finished(key: &str, times: usize, days_ago_value: i64) -> Vec<Listen> {
        listens(key, times, days_ago_value, "finished")
    }

    fn old_plays() -> Vec<Played> {
        vec![
            Played {
                key: "often".to_string(),
                last_played_at: days_ago(90),
                play_count: 12,
            },
            Played {
                key: "sometimes".to_string(),
                last_played_at: days_ago(70),
                play_count: 4,
            },
            Played {
                key: "rarely".to_string(),
                last_played_at: days_ago(200),
                play_count: 1,
            },
            Played {
                key: "lately".to_string(),
                last_played_at: days_ago(10),
                play_count: 30,
            },
            Played {
                key: "justUnder".to_string(),
                last_played_at: days_ago(59),
                play_count: 8,
            },
            Played {
                key: "justOver".to_string(),
                last_played_at: days_ago(61),
                play_count: 3,
            },
        ]
    }

    #[test]
    fn on_repeat_ranks_the_most_played_of_the_last_thirty_days() {
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d", "e"]);
        let mut rows = finished("a", 5, 1);
        rows.extend(finished("b", 9, 1));
        rows.extend(finished("c", 3, 1));
        rows.extend(finished("d", 2, 1));
        rows.extend(finished("e", 4, 1));
        assert_eq!(vec!["b", "a", "e", "c", "d"], on_repeat(&rows, &keys, NOW));
    }

    #[test]
    fn on_repeat_ignores_plays_older_than_thirty_days() {
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d", "old"]);
        let mut rows = Vec::new();
        for key in ["a", "b", "c", "d"] {
            rows.extend(finished(key, 2, 1));
        }
        rows.extend(finished("old", 20, 31));
        assert!(!on_repeat(&rows, &keys, NOW).contains(&"old".to_string()));
    }

    #[test]
    fn skips_and_removals_are_not_plays() {
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d", "skipped"]);
        let mut rows = Vec::new();
        for key in ["a", "b", "c", "d"] {
            rows.extend(finished(key, 2, 1));
        }
        rows.extend(listens("skipped", 6, 1, "skipped"));
        rows.extend(listens("skipped", 6, 1, "removed"));
        assert!(!on_repeat(&rows, &keys, NOW).contains(&"skipped".to_string()));
    }

    #[test]
    fn one_listen_is_not_on_repeat() {
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d", "once"]);
        let mut rows = Vec::new();
        for key in ["a", "b", "c", "d"] {
            rows.extend(finished(key, 2, 1));
        }
        rows.extend(finished("once", 1, 1));
        assert!(!on_repeat(&rows, &keys, NOW).contains(&"once".to_string()));
    }

    #[test]
    fn a_tie_goes_to_the_song_heard_most_recently() {
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d"]);
        let mut rows = finished("a", 2, 5);
        rows.extend(finished("b", 2, 1));
        rows.extend(finished("c", 2, 3));
        rows.extend(finished("d", 2, 2));
        assert_eq!(vec!["b", "d", "c", "a"], on_repeat(&rows, &keys, NOW));
    }

    #[test]
    fn on_repeat_hides_below_four_songs() {
        let mut rows = finished("a", 5, 1);
        rows.extend(finished("b", 5, 1));
        rows.extend(finished("c", 5, 1));
        assert!(on_repeat(&rows, &HashSet::from(["a", "b", "c"]), NOW).is_empty());
    }

    #[test]
    fn songs_that_left_the_library_are_left_out() {
        let mut rows = Vec::new();
        for key in ["a", "b", "c", "d"] {
            rows.extend(finished(key, 5, 1));
        }
        rows.extend(finished("gone", 50, 1));
        assert_eq!(
            vec!["a", "b", "c", "d"],
            on_repeat(&rows, &HashSet::from(["a", "b", "c", "d"]), NOW)
        );
    }

    #[test]
    fn on_repeat_stops_at_twenty() {
        let keys: Vec<String> = (1..=30).map(|i| format!("s{i}")).collect();
        let borrowed: HashSet<&str> = keys.iter().map(String::as_str).collect();
        let rows: Vec<Listen> = keys.iter().flat_map(|key| finished(key, 3, 1)).collect();
        assert_eq!(MAX_SONGS, on_repeat(&rows, &borrowed, NOW).len());
    }

    #[test]
    fn not_lately_is_often_played_songs_with_no_play_for_sixty_days() {
        let mut played = old_plays();
        played.push(Played {
            key: "more".to_string(),
            last_played_at: days_ago(100),
            play_count: 3,
        });
        let keys: HashSet<&str> = played.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(
            vec!["often", "sometimes", "more", "justOver"],
            not_lately(&played, &[], &HashMap::new(), &keys, NOW)
        );
    }

    #[test]
    fn not_lately_hides_below_four_songs() {
        let played = old_plays();
        let keys: HashSet<&str> = played.iter().map(|row| row.key.as_str()).collect();
        assert!(not_lately(&played, &[], &HashMap::new(), &keys, NOW).is_empty());
    }

    #[test]
    fn favourites_count_even_when_rarely_played() {
        let keys: HashSet<&str> =
            HashSet::from(["often", "sometimes", "rarely", "justOver", "lately"]);
        let liked = HashMap::from([
            ("rarely".to_string(), days_ago(300)),
            ("lately".to_string(), days_ago(300)),
        ]);
        let shelf = not_lately(&old_plays(), &[], &liked, &keys, NOW);
        assert!(shelf.contains(&"rarely".to_string()));
        assert!(!shelf.contains(&"lately".to_string()));
    }

    #[test]
    fn a_favourite_never_played_counts_from_when_it_was_liked() {
        let keys: HashSet<&str> = HashSet::from([
            "often",
            "sometimes",
            "justOver",
            "likedLongAgo",
            "likedLastWeek",
        ]);
        let liked = HashMap::from([
            ("likedLongAgo".to_string(), days_ago(120)),
            ("likedLastWeek".to_string(), days_ago(7)),
        ]);
        let shelf = not_lately(&old_plays(), &[], &liked, &keys, NOW);
        assert!(shelf.contains(&"likedLongAgo".to_string()));
        assert!(!shelf.contains(&"likedLastWeek".to_string()));
    }

    #[test]
    fn a_listen_in_the_log_keeps_a_song_off_the_shelf() {
        let mut played = old_plays();
        played.push(Played {
            key: "more".to_string(),
            last_played_at: days_ago(100),
            play_count: 3,
        });
        let keys: HashSet<&str> =
            HashSet::from(["often", "sometimes", "justOver", "rarely", "more"]);
        let liked = HashMap::from([("rarely".to_string(), days_ago(300))]);
        let shelf = not_lately(&played, &finished("often", 1, 2), &liked, &keys, NOW);
        assert_eq!(vec!["rarely", "sometimes", "more", "justOver"], shelf);
    }

    #[test]
    fn not_lately_ranks_by_plays_with_a_favourite_worth_three() {
        let played = vec![
            Played {
                key: "a".to_string(),
                last_played_at: days_ago(90),
                play_count: 10,
            },
            Played {
                key: "b".to_string(),
                last_played_at: days_ago(90),
                play_count: 8,
            },
            Played {
                key: "c".to_string(),
                last_played_at: days_ago(90),
                play_count: 5,
            },
            Played {
                key: "d".to_string(),
                last_played_at: days_ago(90),
                play_count: 4,
            },
        ];
        let keys: HashSet<&str> = HashSet::from(["a", "b", "c", "d"]);
        let liked_c = HashMap::from([("c".to_string(), days_ago(400))]);
        assert_eq!(
            vec!["a", "b", "c", "d"],
            not_lately(&played, &[], &liked_c, &keys, NOW)
        );
        let liked_d = HashMap::from([("d".to_string(), days_ago(400))]);
        assert_eq!(
            vec!["a", "b", "d", "c"],
            not_lately(&played, &[], &liked_d, &keys, NOW)
        );
    }

    #[test]
    fn newly_added_is_the_last_thirty_days_newest_first() {
        let mut songs = library(&["old1", "old2"], 200);
        songs.extend([
            Song {
                key: "n1".to_string(),
                date_added_sec: days_ago_sec(1),
            },
            Song {
                key: "n5".to_string(),
                date_added_sec: days_ago_sec(5),
            },
            Song {
                key: "n29".to_string(),
                date_added_sec: days_ago_sec(29),
            },
            Song {
                key: "n3".to_string(),
                date_added_sec: days_ago_sec(3),
            },
            Song {
                key: "n31".to_string(),
                date_added_sec: days_ago_sec(31),
            },
        ]);
        assert_eq!(vec!["n1", "n3", "n5", "n29"], newly_added(&songs, NOW));
    }

    #[test]
    fn newly_added_hides_when_the_whole_library_is_new() {
        let songs: Vec<Song> = (1..=10)
            .map(|i| Song {
                key: format!("s{i}"),
                date_added_sec: days_ago_sec(i),
            })
            .collect();
        assert!(newly_added(&songs, NOW).is_empty());
    }

    #[test]
    fn newly_added_hides_below_four_songs() {
        let mut songs = library(&["old1", "old2"], 400);
        songs.extend([
            Song {
                key: "n1".to_string(),
                date_added_sec: days_ago_sec(1),
            },
            Song {
                key: "n2".to_string(),
                date_added_sec: days_ago_sec(2),
            },
        ]);
        assert!(newly_added(&songs, NOW).is_empty());
    }

    #[test]
    fn build_fills_each_shelf_from_its_own_signal() {
        let mut songs = library(
            &["a", "b", "c", "d", "often", "sometimes", "justOver", "more"],
            400,
        );
        songs.extend((1..=4).map(|i| Song {
            key: format!("n{i}"),
            date_added_sec: days_ago_sec(i),
        }));
        let mut played = old_plays();
        played.push(Played {
            key: "more".to_string(),
            last_played_at: days_ago(100),
            play_count: 3,
        });
        let mut rows = Vec::new();
        for key in ["a", "b", "c", "d"] {
            rows.extend(finished(key, 3, 1));
        }
        let result = build(&songs, &played, &rows, &HashMap::new(), NOW);
        let mut on_repeat = result.on_repeat;
        on_repeat.sort();
        assert_eq!(vec!["a", "b", "c", "d"], on_repeat);
        assert_eq!(
            vec!["often", "sometimes", "more", "justOver"],
            result.not_lately
        );
        assert_eq!(vec!["n1", "n2", "n3", "n4"], result.newly_added);
    }

    #[test]
    fn an_empty_log_gives_no_listening_shelves() {
        let result = build(&library(&["a", "b"], 400), &[], &[], &HashMap::new(), NOW);
        assert_eq!(Result::default(), result);
    }
}
