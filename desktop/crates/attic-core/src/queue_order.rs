//! Port of playback/QueueOrder.kt. The list arithmetic behind shuffle, free of any player.

use std::collections::HashMap;

use rand::{Rng, seq::SliceRandom};

/// Prefix Android's `ExternalTrack.kt` gives a key for a song opened from another app. The URI grant
/// behind such a key does not outlast the app, so saved data leaves these songs out.
pub const EXTERNAL_PREFIX: &str = "external:";

/// Whether `key` names a song opened from another app rather than one in the library.
pub fn is_external(key: &str) -> bool {
    key.starts_with(EXTERNAL_PREFIX)
}

/// Everything except the item at `current_index`, shuffled. The current song keeps playing.
pub fn shuffled_rest<T, R>(items: &[T], current_index: usize, rng: &mut R) -> Vec<T>
where
    T: Clone,
    R: Rng + ?Sized,
{
    let mut rest: Vec<T> = items
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != current_index)
        .map(|(_, item)| item.clone())
        .collect();
    rest.shuffle(rng);
    rest
}

/// Rebuilds the pre-shuffle order for turning shuffle off. Songs removed while shuffled stay gone,
/// and songs added while shuffled go at the end. Songs queued twice keep both places.
pub fn unshuffled(base: &[String], live: &[String]) -> Vec<String> {
    let mut remaining: HashMap<&str, usize> = HashMap::new();
    for id in live {
        *remaining.entry(id.as_str()).or_insert(0) += 1;
    }
    let mut result = Vec::with_capacity(live.len());
    for id in base {
        take_one(id, &mut remaining, &mut result);
    }
    for id in live {
        take_one(id, &mut remaining, &mut result);
    }
    result
}

fn take_one<'a>(id: &'a str, remaining: &mut HashMap<&'a str, usize>, result: &mut Vec<String>) {
    let Some(count) = remaining.get_mut(id) else {
        return;
    };
    if *count > 0 {
        result.push(id.to_owned());
        *count -= 1;
    }
}

/// The queue as it is saved: `index` is a player index, negative when there is no current song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub keys: Vec<String>,
    pub index: i32,
    pub position_ms: i64,
}

/// The queue to save. Songs opened from another app are left out, because their URI grant will not
/// outlast the app. When one of them is playing, the saved place is the next song after it (from its
/// start), or the one before when it was last. `None` when nothing would be left, so the previous
/// save stands.
pub fn without_external(keys: &[String], index: i32, position_ms: i64) -> Option<Saved> {
    let kept: Vec<String> = keys
        .iter()
        .filter(|key| !is_external(key))
        .cloned()
        .collect();
    if kept.is_empty() {
        return None;
    }
    let at = usize::try_from(index).ok();
    let current = at.and_then(|i| keys.get(i));
    let kept_before = keys
        .iter()
        .take(at.unwrap_or(0))
        .filter(|key| !is_external(key))
        .count() as i32;
    let saved = match current.filter(|key| !is_external(key)) {
        Some(_) => Saved {
            keys: kept,
            index: kept_before,
            position_ms,
        },
        None => Saved {
            index: kept_before.min((kept.len() - 1) as i32),
            keys: kept,
            position_ms: 0,
        },
    };
    Some(saved)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn items(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("t{i}")).collect()
    }

    #[test]
    fn shuffled_rest_leaves_out_the_current_song_and_keeps_every_other() {
        let list = items(50);
        let mut rng = StdRng::seed_from_u64(1);
        let rest = shuffled_rest(&list, 7, &mut rng);
        assert!(!rest.contains(&"t7".to_owned()));
        assert_eq!(
            rest.iter().cloned().collect::<HashSet<_>>(),
            list.iter()
                .filter(|k| k.as_str() != "t7")
                .cloned()
                .collect::<HashSet<_>>()
        );
        assert_eq!(49, rest.len());
    }

    #[test]
    fn unshuffle_restores_base_order() {
        let base = vec!["a", "b", "c"];
        let live = vec!["c", "a", "b"];
        assert_eq!(
            unshuffled(&strings(&base), &strings(&live)),
            strings(&["a", "b", "c"])
        );
    }

    #[test]
    fn unshuffle_drops_songs_removed_while_shuffled_and_appends_added_ones() {
        assert_eq!(
            unshuffled(&strings(&["a", "b", "c"]), &strings(&["new", "c", "a"])),
            strings(&["a", "c", "new"]),
        );
    }

    #[test]
    fn unshuffle_keeps_duplicates() {
        assert_eq!(
            unshuffled(&strings(&["a", "b"]), &strings(&["b", "a", "a"])),
            strings(&["a", "b", "a"]),
        );
    }

    fn strings(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    fn external_key() -> String {
        format!("{EXTERNAL_PREFIX}content://downloads/document/raw%3A%2Fsong.mp3")
    }

    #[test]
    fn saving_leaves_the_queue_alone_when_nothing_came_from_outside() {
        let saved = without_external(&strings(&["a", "b", "c"]), 1, 5_000).unwrap();
        assert_eq!(saved.keys, strings(&["a", "b", "c"]));
        assert_eq!(saved.index, 1);
        assert_eq!(saved.position_ms, 5_000);
    }

    #[test]
    fn saving_drops_an_outside_song_and_keeps_the_place_in_the_rest() {
        let ext = external_key();
        let keys = vec!["a".to_owned(), ext, "b".to_owned(), "c".to_owned()];
        let saved = without_external(&keys, 2, 5_000).unwrap();
        assert_eq!(saved.keys, strings(&["a", "b", "c"]));
        assert_eq!(saved.index, 1);
        assert_eq!(saved.position_ms, 5_000);
    }

    #[test]
    fn while_an_outside_song_plays_the_saved_place_is_the_next_song_from_its_start() {
        let ext = external_key();
        let keys = vec!["a".to_owned(), ext, "b".to_owned()];
        let saved = without_external(&keys, 1, 5_000).unwrap();
        assert_eq!(saved.keys, strings(&["a", "b"]));
        assert_eq!(saved.index, 1);
        assert_eq!(saved.position_ms, 0);
    }

    #[test]
    fn an_outside_song_at_the_end_saves_the_place_on_the_song_before_it() {
        let ext = external_key();
        let keys = vec!["a".to_owned(), "b".to_owned(), ext];
        let saved = without_external(&keys, 2, 5_000).unwrap();
        assert_eq!(saved.index, 1);
        assert_eq!(saved.position_ms, 0);
    }

    #[test]
    fn a_queue_of_only_outside_songs_is_not_saved() {
        assert!(without_external(&[external_key()], 0, 0).is_none());
        assert!(without_external(&[], -1, 0).is_none());
    }
}
