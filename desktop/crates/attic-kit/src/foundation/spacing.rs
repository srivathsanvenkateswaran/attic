//! The spacing tokens more than one screen reads, plus the shared column maths.
//!
//! Component-local paddings stay in the component entries in DESIGN.md; these are the names a
//! screen uses when it needs the same number as another screen.

/// Spacing and structural measures, in points.
pub mod space {
    /// A page's side margin in the content area.
    pub const PAGE_MARGIN: f32 = 24.0;
    /// The margin phone components carry; a page adds 8 to reach 24.
    pub const COMPONENT_MARGIN: f32 = 16.0;
    /// Now Playing's side margin.
    pub const PLAYER_MARGIN: f32 = 24.0;
    /// The gap between rows of a group.
    pub const GROUP_GAP: f32 = 2.0;
    /// The space between two groups.
    pub const GROUP_SPACING: f32 = 12.0;
    /// Between tiles on a shelf and between grid columns.
    pub const SHELF_GAP: f32 = 12.0;
    /// Between rows of a tile grid.
    pub const GRID_ROW_GAP: f32 = 16.0;
    /// Between chips and between buttons in a button group.
    pub const CHIP_GAP: f32 = 8.0;
    /// Between connected segments.
    pub const SEGMENT_GAP: f32 = 2.0;
    /// Under a page's last item.
    pub const DOCK_CLEARANCE: f32 = 24.0;
    /// The rail's width.
    pub const RAIL: f32 = 96.0;
    /// The title strip's height on macOS; zero on Windows and Linux.
    pub const TITLE_STRIP: f32 = 28.0;
    /// The player bar's height.
    pub const PLAYER_BAR: f32 = 80.0;
    /// A tab root's top bar.
    pub const ROOT_BAR: f32 = 72.0;
    /// A detail screen's top bar.
    pub const DETAIL_BAR: f32 = 64.0;
    /// The widest column of text, rows or settings.
    pub const READABLE: f32 = 720.0;
    /// The Library's list pane.
    pub const LIST_PANE: f32 = 400.0;
    /// The minimum width of a song or collection row.
    pub const ROW_MIN: f32 = 360.0;
    /// The minimum width of a tile.
    pub const TILE_MIN: f32 = 160.0;
    /// The minimum width of a browse tile.
    pub const BROWSE_MIN: f32 = 180.0;
    /// The inset that keeps a readable page at most 720 wide.
    pub const READABLE_CONTENT: f32 = 752.0;

    /// The systems the desktop app supports, as a value so platform rules can be tested anywhere.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum Os {
        Macos,
        Windows,
        Linux,
    }

    impl Os {
        /// The system this build runs on.
        pub fn current() -> Self {
            if cfg!(target_os = "macos") {
                Self::Macos
            } else if cfg!(target_os = "windows") {
                Self::Windows
            } else {
                Self::Linux
            }
        }
    }

    /// The title strip's height on `os`: 28 where the app draws its own title bar, zero elsewhere.
    pub fn title_strip_for(os: Os) -> f32 {
        match os {
            Os::Macos => TITLE_STRIP,
            Os::Windows | Os::Linux => 0.0,
        }
    }

    /// The title strip's height on this system.
    pub fn title_strip() -> f32 {
        #[cfg(any(test, feature = "test-overrides"))]
        if let Some(os) = TEST_OS.get() {
            return title_strip_for(os);
        }
        title_strip_for(Os::current())
    }

    // `cfg(test)` covers attic-kit's own tests; the feature covers tests in crates that depend on
    // it. Neither is compiled into a normal app build.
    #[cfg(any(test, feature = "test-overrides"))]
    std::thread_local! {
        static TEST_OS: std::cell::Cell<Option<Os>> = const { std::cell::Cell::new(None) };
    }

    /// Run `f` with the title strip of `os`, then restore the real platform even if `f` panics.
    /// Tests use this to check layouts that shift with the strip on every platform.
    #[cfg(any(test, feature = "test-overrides"))]
    pub fn with_title_strip_for_tests<R>(os: Os, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<Os>);
        impl Drop for Restore {
            fn drop(&mut self) {
                TEST_OS.set(self.0);
            }
        }
        let _restore = Restore(TEST_OS.get());
        TEST_OS.set(Some(os));
        f()
    }

    /// Run `f` once per title-strip height, so a test checks the macOS and the Linux layout.
    #[cfg(any(test, feature = "test-overrides"))]
    pub fn for_each_title_strip_for_tests(mut f: impl FnMut()) {
        for os in [Os::Macos, Os::Linux] {
            with_title_strip_for_tests(os, &mut f);
        }
    }
}

/// `adaptiveColumns` from `AdaptiveLayout.kt`, in points.
pub fn columns(available: f32, min_cell: f32, gap: f32) -> usize {
    if min_cell <= 0.0 || !min_cell.is_finite() || gap < 0.0 || !available.is_finite() {
        return 1;
    }
    (((available + gap) / (min_cell + gap)).floor() as usize).max(1)
}

/// The side inset that keeps a page's column at most `space::READABLE` wide.
pub fn readable_inset(content_width: f32) -> f32 {
    ((content_width - space::READABLE_CONTENT) * 0.5).max(8.0)
}

/// The horizontal scroll offset's contribution to a top bar's container, 0 to 1.
pub fn scrolled_fraction(offset: f32) -> f32 {
    (offset / 48.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_counts_follow_the_adaptive_rule() {
        assert_eq!(columns(864.0, 360.0, 12.0), 2);
        assert_eq!(columns(1184.0, 360.0, 12.0), 3);
        assert_eq!(columns(1504.0, 360.0, 12.0), 4);
        assert_eq!(columns(816.0, 160.0, 12.0), 4);
        assert_eq!(columns(0.0, 160.0, 12.0), 1);
    }

    #[test]
    fn readable_inset_matches_the_three_frames() {
        assert_eq!(readable_inset(864.0), 56.0);
        assert_eq!(readable_inset(1184.0), 216.0);
        assert_eq!(readable_inset(1504.0), 376.0);
        assert_eq!(readable_inset(600.0), 8.0);
    }

    #[test]
    fn scrolled_fraction_saturates_at_48() {
        assert_eq!(scrolled_fraction(0.0), 0.0);
        assert_eq!(scrolled_fraction(24.0), 0.5);
        assert_eq!(scrolled_fraction(48.0), 1.0);
        assert_eq!(scrolled_fraction(100.0), 1.0);
    }

    #[test]
    fn title_strip_is_only_drawn_on_macos() {
        assert_eq!(space::title_strip_for(space::Os::Macos), 28.0);
        assert_eq!(space::title_strip_for(space::Os::Windows), 0.0);
        assert_eq!(space::title_strip_for(space::Os::Linux), 0.0);
        assert_eq!(
            space::title_strip(),
            space::title_strip_for(space::Os::current())
        );
    }
}
