//! Port of playback/SmoothedPosition.kt. A player's position as it really is now.

/// A reading is kept as its position minus the clock time it was read. A held reading falls behind as
/// the clock moves on, and a fresh one is the highest of them, so the newest report is the highest
/// value in the last `window_ms`. Call `reset` after a seek or a move to another song, when the
/// position jumps on purpose.
#[derive(Debug, Clone)]
pub struct SmoothedPosition {
    window_ms: i64,
    clocks: [i64; Self::CAPACITY],
    offsets: [i64; Self::CAPACITY],
    start: usize,
    size: usize,
}

impl SmoothedPosition {
    const CAPACITY: usize = 64;

    /// A 600 ms window: long enough to bridge a held reading, short enough not to hold a stale one.
    pub fn new() -> Self {
        Self::with_window(600)
    }

    /// A custom window, in milliseconds.
    pub fn with_window(window_ms: i64) -> Self {
        Self {
            window_ms,
            clocks: [0; Self::CAPACITY],
            offsets: [0; Self::CAPACITY],
            start: 0,
            size: 0,
        }
    }

    /// Forget readings from before a seek or a change of song.
    pub fn reset(&mut self) {
        self.start = 0;
        self.size = 0;
    }

    /// Record `position_ms` read at `clock_ms` and return the estimate of the position at `clock_ms`.
    pub fn add(&mut self, clock_ms: i64, position_ms: i64) -> i64 {
        // Drop readings older than the window, and the oldest if full.
        while self.size > 0
            && (clock_ms.wrapping_sub(self.clocks[self.start]) > self.window_ms
                || self.size == Self::CAPACITY)
        {
            self.start = (self.start + 1) % Self::CAPACITY;
            self.size -= 1;
        }
        let at = (self.start + self.size) % Self::CAPACITY;
        self.clocks[at] = clock_ms;
        self.offsets[at] = position_ms.wrapping_sub(clock_ms);
        self.size += 1;
        let mut best = i64::MIN;
        for i in 0..self.size {
            let offset = self.offsets[(self.start + i) % Self::CAPACITY];
            if offset > best {
                best = offset;
            }
        }
        clock_ms.wrapping_add(best)
    }
}

impl Default for SmoothedPosition {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_reading_is_carried_forward_by_the_clock() {
        let mut p = SmoothedPosition::new();
        assert_eq!(p.add(0, 10_000), 10_000);
        // The player still reports 10 000 a quarter of a second later: it is really at 10 250.
        assert_eq!(p.add(250, 10_000), 10_250);
        assert_eq!(p.add(300, 10_300), 10_300);
    }

    #[test]
    fn old_readings_leave_the_window() {
        let mut p = SmoothedPosition::with_window(600);
        p.add(0, 10_500); // a reading that ran ahead
        assert_eq!(p.add(500, 10_900), 11_000);
        // At 1.2 s both earlier readings are more than 600 ms old.
        assert_eq!(p.add(1_200, 11_200), 11_200);
    }

    #[test]
    fn reset_forgets_readings_from_before_a_seek() {
        let mut p = SmoothedPosition::new();
        p.add(0, 50_000);
        p.reset();
        assert_eq!(p.add(100, 1_100), 1_100);
    }

    struct Row {
        clock_ms: i64,
        tail_minus_clock: i64,
        main_minus_clock: i64,
    }

    fn row(clock_ms: i64, tail_minus_clock: i64, main_minus_clock: i64) -> Row {
        Row {
            clock_ms,
            tail_minus_clock,
            main_minus_clock,
        }
    }

    /// Readings from a phone, 1.5 s of a tail being lined up, as position minus clock for each
    /// player. Each player's position held still for about 250 ms and then jumped, so the raw
    /// difference swung by more than 200 ms; the smoothed one stays at the tail's real offset,
    /// about 371 ms behind.
    #[test]
    fn phone_readings_give_one_steady_difference() {
        let rows = [
            row(13, -235, -20),
            row(64, -275, -71),
            row(127, -269, -135),
            row(184, -300, 61),
            row(243, -360, 50),
            row(297, -414, -4),
            row(363, -480, -70),
            row(413, -294, -120),
            row(464, -295, 80),
            row(527, -328, 64),
            row(577, -378, 14),
            row(628, -429, -37),
            row(681, -482, -90),
            row(745, -295, -154),
            row(804, -326, 70),
            row(860, -382, 14),
            row(910, -433, -37),
            row(961, -483, -87),
            row(1011, -533, -137),
            row(1061, -303, 83),
            row(1111, -353, 33),
            row(1164, -406, -20),
            row(1231, -473, -87),
            row(1297, -288, -153),
            row(1357, -302, 77),
            row(1413, -358, 21),
            row(1466, -411, -32),
        ];
        let mut tail = SmoothedPosition::new();
        let mut main = SmoothedPosition::new();
        let mut raw = Vec::new();
        for r in rows {
            let clock = 1_000_000 + r.clock_ms;
            let tail_at = clock + r.tail_minus_clock;
            let main_at = clock + r.main_minus_clock;
            raw.push(tail_at - main_at);
            let difference = tail.add(clock, tail_at) - main.add(clock, main_at);
            if r.clock_ms >= 700 {
                assert!(
                    (-385..=-360).contains(&difference),
                    "difference {difference} at {}",
                    r.clock_ms
                );
            }
        }
        let spread = raw.iter().max().unwrap() - raw.iter().min().unwrap();
        assert!(spread > 200, "raw spread {spread}");
    }
}
