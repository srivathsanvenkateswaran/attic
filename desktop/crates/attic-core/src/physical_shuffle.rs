//! Port of playback/PhysicalShuffle.kt. Shuffle rewrites the queue itself instead of keeping a
//! separate play order, so a queue screen, a drag-to-reorder and "play next" all work on one list
//! that matches what will actually play. The song that is playing is never removed, so toggling
//! shuffle doesn't interrupt it.
//!
//! Android applies each rewrite to a Media3 `Player`. Here the queue is a list of song keys; the
//! returned [`Ordered`] tells the desktop player which keys to hold and where playback starts.

use std::collections::{HashMap, HashSet, VecDeque};

use rand::{Rng, seq::SliceRandom};

use crate::queue_order;
use crate::smart_shuffle::{self, EVERY};

/// The queue the player should hold after a shuffle change, and where playback starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ordered {
    pub items: Vec<String>,
    pub start_index: usize,
}

impl Ordered {
    fn new(items: Vec<String>, start_index: usize) -> Self {
        Self { items, start_index }
    }
}

/// The queue and the state shuffle needs to undo itself.
#[derive(Debug, Clone, Default)]
pub struct PhysicalShuffle {
    queue: Vec<String>,
    current_index: usize,
    shuffle_enabled: bool,
    base_order: Option<Vec<String>>,
    smart_picks: HashSet<String>,
}

impl PhysicalShuffle {
    pub fn new() -> Self {
        Self::default()
    }

    /// The live queue, in playing order.
    pub fn queue(&self) -> &[String] {
        &self.queue
    }

    /// The index of the song that is playing.
    pub fn current_index(&self) -> usize {
        self.current_index
    }

    /// The song that is playing, if the queue is not empty.
    pub fn current_key(&self) -> Option<&str> {
        self.queue.get(self.current_index).map(String::as_str)
    }

    /// Whether shuffle is on.
    pub fn shuffle_enabled(&self) -> bool {
        self.shuffle_enabled
    }

    /// The order to return to when shuffle goes off. `None` while shuffle is off.
    pub fn base_order(&self) -> Option<&[String]> {
        self.base_order.as_deref()
    }

    /// Songs smart shuffle added from outside the collection. They are not in `base_order`, so
    /// turning shuffle off takes them out again.
    pub fn smart_picks(&self) -> &HashSet<String> {
        &self.smart_picks
    }

    /// Mirror the player's queue after an edit made outside this module (a song added, removed or
    /// dragged). `current_index` is the index of the song that is playing.
    pub fn set_queue(&mut self, items: Vec<String>, current_index: usize) {
        self.queue = items;
        self.current_index = current_index.min(self.queue.len().saturating_sub(1));
    }

    /// Called when a whole new queue is about to be set. With shuffle on, it starts out shuffled.
    pub fn order_new_queue<R: Rng + ?Sized>(
        &mut self,
        items: Vec<String>,
        start_index: usize,
        rng: &mut R,
    ) -> Ordered {
        self.smart_picks.clear();
        if !self.shuffle_enabled || items.is_empty() {
            self.base_order = None;
            let index = start_index.min(items.len().saturating_sub(1));
            self.queue = items.clone();
            self.current_index = index;
            return Ordered::new(items, index);
        }
        self.base_order = Some(items.clone());
        let mut out = Vec::with_capacity(items.len());
        match items.get(start_index) {
            Some(current) => {
                out.push(current.clone());
                out.extend(queue_order::shuffled_rest(&items, start_index, rng));
            }
            None => out.extend(items),
        }
        self.queue = out.clone();
        self.current_index = 0;
        Ordered::new(out, 0)
    }

    /// Put saved state back without reshuffling the saved queue.
    pub fn restore(&mut self, enabled: bool, base: Option<Vec<String>>, picks: HashSet<String>) {
        self.shuffle_enabled = enabled;
        self.base_order = if enabled { base } else { None };
        self.smart_picks = if enabled { picks } else { HashSet::new() };
    }

    /// Smart shuffle: `base` (the collection, in its own order) shuffled, with `picks` spread through
    /// it one song in three. With `keep_current` and the current song in `base`, that song plays on
    /// and the rest goes after it; otherwise the queue is replaced and starts from its first song.
    /// Shuffle is switched on underneath, so the list is already in the order it plays.
    pub fn start_smart<R: Rng + ?Sized>(
        &mut self,
        base: Vec<String>,
        picks: Vec<String>,
        keep_current: bool,
        rng: &mut R,
    ) -> Ordered {
        let current = self.current_key().map(str::to_owned);
        let kept = if keep_current {
            current
                .as_deref()
                .and_then(|id| base.iter().position(|item| item == id))
        } else {
            None
        };
        self.shuffle_enabled = true;
        self.base_order = Some(base.clone());
        let ordered = match kept.filter(|_| !self.queue.is_empty()) {
            Some(index) => {
                let rest = queue_order::shuffled_rest(&base, index, rng);
                let after = smart_shuffle::interleave(rest, picks.clone(), EVERY);
                self.replace_around(&[], after)
            }
            None => {
                let mut shuffled = base;
                shuffled.shuffle(rng);
                let items = smart_shuffle::interleave(shuffled, picks.clone(), EVERY);
                self.queue = items.clone();
                self.current_index = 0;
                Ordered::new(items, 0)
            }
        };
        self.smart_picks = picks.into_iter().collect();
        ordered
    }

    /// Smart shuffle off, shuffle still on: every pick leaves the queue except one that is playing.
    pub fn stop_smart(&mut self) -> Ordered {
        let removals = smart_shuffle::removals(&self.queue, self.current_index, &self.smart_picks);
        for index in removals {
            if index < self.queue.len() {
                self.queue.remove(index);
                if index < self.current_index {
                    self.current_index -= 1;
                }
            }
        }
        self.smart_picks.clear();
        Ordered::new(self.queue.clone(), self.current_index)
    }

    /// Shuffle switched on: keep the current song and put the rest of the queue after it in a random
    /// order. Nothing to do with fewer than two songs.
    pub fn turn_on<R: Rng + ?Sized>(&mut self, rng: &mut R) -> Option<Ordered> {
        self.shuffle_enabled = true;
        self.base_order = Some(self.queue.clone());
        if self.queue.len() < 2 {
            return None;
        }
        let index = self.current_index.min(self.queue.len() - 1);
        let rest = queue_order::shuffled_rest(&self.queue, index, rng);
        Some(self.replace_around(&[], rest))
    }

    /// Shuffle switched off. Smart shuffle's picks go with it; a pick that is playing finishes, then
    /// the collection plays in its original order, with songs added while shuffled at the end.
    pub fn turn_off(&mut self) -> Option<Ordered> {
        self.shuffle_enabled = false;
        let base = self.base_order.take();
        let picks = self.smart_picks.clone();
        if !picks.is_empty() {
            self.stop_smart();
        }
        let live = self.queue.clone();
        if live.len() < 2 {
            return None;
        }
        let base = base?;
        let current_index = self.current_index.min(live.len() - 1);
        let current_id = &live[current_index];
        let unshuffled = queue_order::unshuffled(&base, &live);
        let target = if picks.contains(current_id) {
            let mut target = vec![current_id.clone()];
            target.extend(unshuffled.into_iter().filter(|id| id != current_id));
            target
        } else {
            unshuffled
        };

        // One entry per copy of a song, so a song queued twice keeps both places. The copy that is
        // playing stays where it is and is not in the pool.
        let mut pool: HashMap<String, VecDeque<String>> = HashMap::new();
        for (index, id) in live.iter().enumerate() {
            if index != current_index {
                pool.entry(id.clone()).or_default().push_back(id.clone());
            }
        }
        let split = target.iter().position(|id| id == current_id);
        let (before, after) = match split {
            Some(split) => {
                let before: Option<Vec<String>> = target[..split]
                    .iter()
                    .map(|id| pool.get_mut(id).and_then(|copies| copies.pop_front()))
                    .collect();
                let after: Option<Vec<String>> = target[split + 1..]
                    .iter()
                    .map(|id| pool.get_mut(id).and_then(|copies| copies.pop_front()))
                    .collect();
                match (before, after) {
                    (Some(before), Some(after)) => (before, after),
                    _ => return None,
                }
            }
            // Kotlin's indexOf is -1 here: take(-1) is empty and drop(0) is the whole target.
            None => (Vec::new(), target),
        };
        Some(self.replace_around(&before, after))
    }

    /// Swap everything around the current item, which keeps playing untouched.
    fn replace_around(&mut self, before: &[String], after: Vec<String>) -> Ordered {
        let current = self.current_index.min(self.queue.len().saturating_sub(1));
        let mut items = Vec::with_capacity(before.len() + 1 + after.len());
        items.extend_from_slice(before);
        if let Some(id) = self.queue.get(current) {
            items.push(id.clone());
        }
        items.extend(after);
        self.queue = items;
        self.current_index = before.len();
        Ordered::new(self.queue.clone(), self.current_index)
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn strings(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    fn sorted(keys: &[String]) -> Vec<String> {
        let mut keys = keys.to_vec();
        keys.sort();
        keys
    }

    #[test]
    fn order_new_queue_shuffles_the_real_list_and_keeps_the_current_song_first() {
        let mut s = PhysicalShuffle::new();
        s.restore(true, None, HashSet::new());
        let items = strings(&["a", "b", "c", "d", "e"]);
        let mut rng = StdRng::seed_from_u64(1);
        let ordered = s.order_new_queue(items.clone(), 2, &mut rng);
        assert_eq!(ordered.items[0], "c");
        assert_eq!(ordered.start_index, 0);
        assert_eq!(
            sorted(&ordered.items[1..]),
            sorted(&strings(&["a", "b", "d", "e"]))
        );
        assert_eq!(s.base_order(), Some(items.as_slice()));
        assert_eq!(s.queue(), ordered.items.as_slice());
    }

    #[test]
    fn order_new_queue_leaves_the_list_alone_when_shuffle_is_off() {
        let mut s = PhysicalShuffle::new();
        let items = strings(&["a", "b", "c"]);
        let mut rng = StdRng::seed_from_u64(1);
        let ordered = s.order_new_queue(items.clone(), 1, &mut rng);
        assert_eq!(ordered.items, items);
        assert_eq!(ordered.start_index, 1);
        assert_eq!(s.base_order(), None);
    }

    #[test]
    fn turn_on_keeps_the_current_song_and_shuffles_the_rest() {
        let mut s = PhysicalShuffle::new();
        let base = strings(&["a", "b", "c", "d"]);
        s.set_queue(base.clone(), 1);
        let mut rng = StdRng::seed_from_u64(7);
        let ordered = s.turn_on(&mut rng).unwrap();
        assert_eq!(ordered.items[0], "b");
        assert_eq!(ordered.start_index, 0);
        assert_eq!(
            sorted(&ordered.items[1..]),
            sorted(&strings(&["a", "c", "d"]))
        );
        assert_eq!(s.base_order(), Some(base.as_slice()));
        assert!(s.shuffle_enabled());
    }

    #[test]
    fn turn_off_restores_the_original_order_with_songs_added_while_shuffled() {
        let mut s = PhysicalShuffle::new();
        let base = strings(&["a", "b", "c", "d"]);
        s.set_queue(base.clone(), 0);
        let mut rng = StdRng::seed_from_u64(3);
        s.turn_on(&mut rng);
        let mut live = s.queue().to_vec();
        live.push("new".to_owned());
        s.set_queue(live, s.current_index());
        s.turn_off();
        assert_eq!(s.queue(), &strings(&["a", "b", "c", "d", "new"]));
        assert_eq!(s.current_index(), 0);
        assert!(!s.shuffle_enabled());
        assert_eq!(s.base_order(), None);
    }

    #[test]
    fn turn_off_takes_out_picks_but_lets_a_playing_pick_finish() {
        let mut s = PhysicalShuffle::new();
        s.restore(
            true,
            Some(strings(&["a", "b", "c"])),
            HashSet::from(["x".to_owned(), "y".to_owned()]),
        );
        s.set_queue(strings(&["a", "x", "b", "y", "c"]), 1);
        s.turn_off();
        assert_eq!(s.queue(), &strings(&["x", "a", "b", "c"]));
        assert_eq!(s.current_index(), 0);
        assert!(s.smart_picks().is_empty());
    }

    #[test]
    fn start_smart_keeps_the_current_song_first() {
        let mut s = PhysicalShuffle::new();
        s.set_queue(strings(&["now", "1", "2"]), 0);
        let mut rng = StdRng::seed_from_u64(2);
        let ordered = s.start_smart(
            strings(&["now", "1", "2", "3"]),
            strings(&["a"]),
            true,
            &mut rng,
        );
        assert_eq!(ordered.items[0], "now");
        assert_eq!(ordered.items.len(), 5);
        assert_eq!(
            s.base_order(),
            Some(strings(&["now", "1", "2", "3"]).as_slice())
        );
        assert!(s.smart_picks().contains("a"));
        assert!(s.shuffle_enabled());
    }

    #[test]
    fn start_smart_starts_from_the_first_song_when_the_current_one_is_not_in_the_collection() {
        let mut s = PhysicalShuffle::new();
        s.set_queue(strings(&["x"]), 0);
        let mut rng = StdRng::seed_from_u64(2);
        let ordered = s.start_smart(strings(&["a", "b"]), strings(&["p"]), true, &mut rng);
        assert_eq!(ordered.items.len(), 3);
        assert_eq!(ordered.start_index, 0);
        assert_eq!(s.current_index(), 0);
        assert_eq!(sorted(&ordered.items), strings(&["a", "b", "p"]));
    }

    #[test]
    fn restore_replaces_the_saved_shuffle_state() {
        let mut s = PhysicalShuffle::new();
        s.restore(
            true,
            Some(strings(&["a", "b"])),
            HashSet::from(["x".to_owned()]),
        );
        assert_eq!(s.base_order(), Some(strings(&["a", "b"]).as_slice()));
        assert!(s.smart_picks().contains("x"));
        s.restore(false, Some(strings(&["a", "b"])), HashSet::new());
        assert!(!s.shuffle_enabled());
        assert_eq!(s.base_order(), None);
        assert!(s.smart_picks().is_empty());
    }
}
