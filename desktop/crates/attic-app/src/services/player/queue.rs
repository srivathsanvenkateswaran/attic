//! The player's queue: the live order, the current song and the state shuffle needs to undo itself.
//! All the list arithmetic lives here so it can be tested without an engine or a window.

use std::collections::HashSet;

use attic_core::physical_shuffle::{Ordered, PhysicalShuffle};
use rand::Rng;

/// Restart the song when Previous is pressed more than this far in, as Media3's `seekToPrevious`.
pub const PREVIOUS_RESTART_MS: i64 = 3_000;

/// Repeat setting, saved as a small integer alongside the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    /// Reads the saved value, falling back to Off.
    pub fn of(value: i32) -> Self {
        match value {
            1 => Self::All,
            2 => Self::One,
            _ => Self::Off,
        }
    }

    /// The value saved with the queue.
    pub fn value(self) -> i32 {
        match self {
            Self::Off => 0,
            Self::All => 1,
            Self::One => 2,
        }
    }

    /// Off, then All, then One, then Off, as the repeat button cycles.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// What Previous does at the current position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Previous {
    /// Seek to the start of the current song.
    Restart,
    /// Play the song at this queue index.
    Index(usize),
    /// Nothing to go back to.
    None,
}

/// The play order and the song playing. Shuffle rewrites the real list, so every edit is made to
/// this one sequence, the same way Android's `PhysicalShuffle` edits the Media3 playlist.
#[derive(Debug, Clone, Default)]
pub struct Queue {
    shuffle: PhysicalShuffle,
    repeat: RepeatMode,
    context: Option<String>,
    radio_seed: Option<String>,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn keys(&self) -> &[String] {
        self.shuffle.queue()
    }

    pub fn len(&self) -> usize {
        self.keys().len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys().is_empty()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.shuffle
            .current_key()
            .map(|_| self.shuffle.current_index())
    }

    pub fn current_key(&self) -> Option<&str> {
        self.shuffle.current_key()
    }

    pub fn next_key(&self) -> Option<&str> {
        let index = self.current_index()?;
        self.keys().get(index + 1).map(String::as_str)
    }

    pub fn key_at(&self, index: usize) -> Option<&str> {
        self.keys().get(index).map(String::as_str)
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.next();
        self.repeat
    }

    pub fn context(&self) -> Option<&str> {
        self.context.as_deref()
    }

    pub fn set_context(&mut self, context: Option<String>) {
        self.context = context;
    }

    pub fn radio_seed(&self) -> Option<&str> {
        self.radio_seed.as_deref()
    }

    pub fn set_radio_seed(&mut self, seed: Option<String>) {
        self.radio_seed = seed;
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle.shuffle_enabled()
    }

    pub fn base_order(&self) -> Option<&[String]> {
        self.shuffle.base_order()
    }

    pub fn smart_picks(&self) -> &HashSet<String> {
        self.shuffle.smart_picks()
    }

    pub fn smart_shuffle_on(&self) -> bool {
        !self.shuffle.smart_picks().is_empty()
    }

    /// Replaces the whole queue. With shuffle on, the current song stays first and the rest is
    /// reordered; the original order is kept for switching shuffle off later.
    pub fn order_new<R: Rng + ?Sized>(
        &mut self,
        keys: Vec<String>,
        start: usize,
        shuffle: bool,
        rng: &mut R,
    ) -> Ordered {
        self.shuffle.restore(shuffle, None, HashSet::new());
        let ordered = self.shuffle.order_new_queue(keys, start, rng);
        self.shuffle
            .set_queue(ordered.items.clone(), ordered.start_index);
        ordered
    }

    /// Replaces the queue without reshuffling, for a restore from saved state.
    pub fn restore_saved(
        &mut self,
        keys: Vec<String>,
        index: usize,
        shuffle: bool,
        base: Option<Vec<String>>,
        picks: HashSet<String>,
        repeat: RepeatMode,
    ) {
        self.shuffle.restore(shuffle, base, picks);
        self.shuffle.set_queue(keys, index);
        self.repeat = repeat;
    }

    /// Mirrors a queue edit made outside this module.
    pub fn set_items(&mut self, keys: Vec<String>, index: usize) {
        self.shuffle.set_queue(keys, index);
    }

    pub fn set_current(&mut self, index: usize) {
        self.shuffle.set_queue(self.keys().to_vec(), index);
    }

    /// Turns shuffle on or off around the song playing. `None` means nothing needed changing.
    pub fn set_shuffle<R: Rng + ?Sized>(&mut self, enabled: bool, rng: &mut R) -> Option<Ordered> {
        if self.shuffle.shuffle_enabled() == enabled {
            return None;
        }
        let ordered = if enabled {
            self.shuffle.turn_on(rng)
        } else {
            self.shuffle.turn_off()
        };
        if let Some(ordered) = &ordered {
            self.shuffle
                .set_queue(ordered.items.clone(), ordered.start_index);
        }
        ordered
    }

    /// Lays the collection and radio's picks out one pick after every two of the collection.
    pub fn start_smart<R: Rng + ?Sized>(
        &mut self,
        base: Vec<String>,
        picks: Vec<String>,
        keep_current: bool,
        rng: &mut R,
    ) -> Ordered {
        let ordered = self.shuffle.start_smart(base, picks, keep_current, rng);
        self.shuffle
            .set_queue(ordered.items.clone(), ordered.start_index);
        ordered
    }

    /// Takes the smart picks out again, leaving shuffle on.
    pub fn stop_smart(&mut self) -> Ordered {
        let ordered = self.shuffle.stop_smart();
        self.shuffle
            .set_queue(ordered.items.clone(), ordered.start_index);
        ordered
    }

    /// Inserts songs directly after the one playing.
    pub fn play_next(&mut self, keys: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        let at = self.current_index().map_or(0, |index| index + 1);
        let mut items = self.keys().to_vec();
        items.splice(at..at, keys);
        self.shuffle.set_queue(items, self.shuffle.current_index());
    }

    /// Appends songs at the end.
    pub fn add(&mut self, keys: Vec<String>) {
        if keys.is_empty() {
            return;
        }
        let index = self.shuffle.current_index();
        let mut items = self.keys().to_vec();
        items.extend(keys);
        self.shuffle.set_queue(items, index);
    }

    /// Removes one entry. The boolean says whether the song playing was the one removed.
    pub fn remove(&mut self, index: usize) -> Option<(String, bool)> {
        let key = self.keys().get(index)?.clone();
        let current = self.current_index();
        let mut items = self.keys().to_vec();
        items.remove(index);
        let next = match current {
            Some(at) if index == at => Some(index.min(items.len().saturating_sub(1))),
            Some(at) if index < at => Some(at - 1),
            other => other,
        };
        self.shuffle.set_queue(items, next.unwrap_or(0));
        Some((key, current == Some(index)))
    }

    /// Drags one up-next row to another up-next position. The song playing cannot cross it.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        let Some(current) = self.current_index() else {
            return false;
        };
        if from <= current || to <= current || from >= self.len() || to >= self.len() || from == to
        {
            return false;
        }
        let mut items = self.keys().to_vec();
        let moved = items.remove(from);
        items.insert(to, moved);
        self.shuffle.set_queue(items, current);
        true
    }

    /// Keeps the song playing and drops everything after it. Returns the dropped keys.
    pub fn clear_up_next(&mut self) -> Vec<String> {
        let Some(current) = self.current_index() else {
            let dropped = self.keys().to_vec();
            if !dropped.is_empty() {
                self.shuffle.set_queue(Vec::new(), 0);
            }
            return dropped;
        };
        let dropped = self.keys()[current + 1..].to_vec();
        if !dropped.is_empty() {
            let mut items = self.keys().to_vec();
            items.truncate(current + 1);
            self.shuffle.set_queue(items, current);
        }
        dropped
    }

    /// Where Next lands, or `None` at the end with repeat off.
    pub fn next_index(&self) -> Option<usize> {
        let index = self.current_index()?;
        if index + 1 < self.len() {
            Some(index + 1)
        } else if self.repeat == RepeatMode::All && self.len() > 1 {
            Some(0)
        } else {
            None
        }
    }

    /// Media3's Previous rule: restart past the threshold, otherwise step back.
    pub fn previous_index(&self, position_ms: i64) -> Previous {
        let Some(index) = self.current_index() else {
            return Previous::None;
        };
        if position_ms > PREVIOUS_RESTART_MS {
            return Previous::Restart;
        }
        if index > 0 {
            Previous::Index(index - 1)
        } else if self.repeat == RepeatMode::All && self.len() > 1 {
            Previous::Index(self.len() - 1)
        } else {
            Previous::Restart
        }
    }

    /// Follows the engine into the next song. A key that doesn't match the expected one is still
    /// found, so a late queue edit cannot leave the snapshot pointing at the wrong row.
    pub fn advance_to(&mut self, key: Option<&str>) -> bool {
        let current = self.current_index().unwrap_or(0);
        let target = match key {
            Some(key) => self
                .keys()
                .iter()
                .enumerate()
                .skip(current.saturating_add(1))
                .find(|(_, item)| item.as_str() == key)
                .map(|(index, _)| index)
                .or_else(|| self.keys().iter().position(|item| item == key)),
            None => self.next_index(),
        };
        match target {
            Some(index) => {
                self.set_current(index);
                true
            }
            None => false,
        }
    }
}
