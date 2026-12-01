//! Port of playback/SmartShuffle.kt. A collection played shuffled with about one song in three
//! picked from the rest of the library. The library itself is unchanged.

/// Two of the collection's songs, then one pick.
pub const EVERY: usize = 3;

/// The most picks asked for at once, so a long playlist doesn't hold up the start.
pub const MAX_PICKS: usize = 100;

/// How many picks make about one in three for a collection of `size` songs.
pub fn pick_count(size: usize) -> usize {
    (size / (EVERY - 1)).min(MAX_PICKS)
}

/// `base` with `extra` spread through it: after every two from `base`, one from `extra`, starting
/// with `base`. Picks still left once `base` runs out follow at the end.
pub fn interleave<T>(base: Vec<T>, extra: Vec<T>, every: usize) -> Vec<T> {
    // A group of one or zero would divide by zero; two is the smallest meaningful group.
    let every = every.max(2);
    let mut out = Vec::with_capacity(base.len() + extra.len());
    let mut picks = extra.into_iter();
    for (index, item) in base.into_iter().enumerate() {
        out.push(item);
        if (index + 1) % (every - 1) == 0
            && let Some(pick) = picks.next()
        {
            out.push(pick);
        }
    }
    out.extend(picks);
    out
}

/// Keeps the current song where it is and smart-shuffles the rest of the collection after it: what
/// turning smart shuffle on does while that collection is already playing.
pub fn after_current<T>(current: T, shuffled_rest: Vec<T>, picks: Vec<T>) -> Vec<T> {
    let mut out = Vec::with_capacity(shuffled_rest.len() + picks.len() + 1);
    out.push(current);
    out.extend(interleave(shuffled_rest, picks, EVERY));
    out
}

/// The indices to remove once smart shuffle goes off: every pick except the one playing, highest
/// first, so removing them in turn leaves the smaller indices valid.
pub fn removals(
    queue: &[String],
    current_index: usize,
    picks: &std::collections::HashSet<String>,
) -> Vec<usize> {
    let mut out: Vec<usize> = queue
        .iter()
        .enumerate()
        .filter(|(index, item)| *index != current_index && picks.contains(*item))
        .map(|(index, _)| index)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn strings(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    #[test]
    fn every_third_song_is_a_pick() {
        let mixed = interleave(
            strings(&["1", "2", "3", "4", "5", "6"]),
            strings(&["a", "b", "c"]),
            EVERY,
        );
        assert_eq!(
            mixed,
            strings(&["1", "2", "a", "3", "4", "b", "5", "6", "c"])
        );
    }

    #[test]
    fn the_collection_carries_on_when_the_picks_run_out() {
        let mixed = interleave(
            strings(&["1", "2", "3", "4", "5", "6"]),
            strings(&["a"]),
            EVERY,
        );
        assert_eq!(mixed, strings(&["1", "2", "a", "3", "4", "5", "6"]));
    }

    #[test]
    fn leftover_picks_go_at_the_end() {
        let mixed = interleave(strings(&["1", "2"]), strings(&["a", "b", "c"]), EVERY);
        assert_eq!(mixed, strings(&["1", "2", "a", "b", "c"]));
    }

    #[test]
    fn with_no_picks_the_queue_is_the_collection() {
        assert_eq!(
            interleave(strings(&["1", "2", "3"]), Vec::new(), EVERY),
            strings(&["1", "2", "3"])
        );
        assert_eq!(
            interleave(Vec::new(), strings(&["a"]), EVERY),
            strings(&["a"])
        );
    }

    #[test]
    fn about_one_in_three_over_a_long_playlist() {
        let base: Vec<String> = (1..=60).map(|i| format!("s{i}")).collect();
        let picks: Vec<String> = (1..=pick_count(base.len()))
            .map(|i| format!("p{i}"))
            .collect();
        let mixed = interleave(base.clone(), picks, EVERY);
        assert_eq!(mixed.len(), 90);
        assert_eq!(mixed.iter().filter(|k| k.starts_with('p')).count(), 30);
        assert!(mixed.chunks(3).all(|chunk| {
            chunk[2].starts_with('p') && chunk[..2].iter().all(|k| !k.starts_with('p'))
        }));
        // Nothing lost, nothing doubled, the collection's order kept.
        assert_eq!(
            mixed
                .iter()
                .filter(|k| k.starts_with('s'))
                .cloned()
                .collect::<Vec<_>>(),
            base
        );
    }

    #[test]
    fn picks_are_asked_for_in_proportion_and_capped() {
        assert_eq!(pick_count(0), 0);
        assert_eq!(pick_count(1), 0);
        assert_eq!(pick_count(2), 1);
        assert_eq!(pick_count(11), 5);
        assert_eq!(pick_count(5_000), MAX_PICKS);
    }

    #[test]
    fn turning_it_on_mid_song_keeps_that_song_first() {
        let mixed = after_current("now".to_owned(), strings(&["1", "2", "3"]), strings(&["a"]));
        assert_eq!(mixed, strings(&["now", "1", "2", "a", "3"]));
    }

    #[test]
    fn turning_it_off_removes_every_pick_but_the_one_playing() {
        let queue = strings(&["a", "x", "b", "y", "c", "x"]);
        let picks = HashSet::from(["x".to_owned(), "y".to_owned()]);
        assert_eq!(removals(&queue, 1, &picks), vec![5, 3]);
        assert_eq!(removals(&queue, 0, &picks), vec![5, 3, 1]);
        assert!(removals(&queue, 0, &HashSet::new()).is_empty());
    }
}
