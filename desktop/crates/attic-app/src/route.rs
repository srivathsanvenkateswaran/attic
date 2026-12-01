//! Where the app can go, and the transient UI state over it: one navigation stack per tab, the
//! open overlays, the one dialog, the one menu and the snackbar queue
//! (desktop/DESIGN.md, App structure and Navigation).
//!

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Home,
    Search,
    Library,
    Settings,
}

impl Tab {
    /// In rail order: a rail item's index is its tab's index here.
    pub const ALL: [Tab; 4] = [Tab::Home, Tab::Search, Tab::Library, Tab::Settings];

    /// The kit scroll areas drawn by this tab's root page, by id.
    pub fn page_scroll_ids(self) -> &'static [&'static str] {
        match self {
            Self::Home => &["home/page"],
            Self::Search => &["attic.search.page"],
            Self::Library => &[
                "attic_library_songs",
                "attic_library_list",
                "attic_library_grid",
            ],
            Self::Settings => &["attic::screens::settings::scroll"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Tab(Tab),
    Album(String),
    Artist(String),
    Folder(String),
    Playlist(i64),
    Genre(String),
    Mood(String),
    Interests,
    Liked,
    /// The Recap, called Wrapped in the Android models.
    Wrapped,
    Licences,
    Licence(String),
    Equaliser,
}

impl Route {
    /// The tab a page always opens under, whichever tab asked for it. Settings' own pages stay
    /// under Settings; every other page opens under the tab that is showing.
    fn home_tab(&self) -> Option<Tab> {
        match self {
            Self::Tab(tab) => Some(*tab),
            Self::Licences | Self::Licence(_) | Self::Equaliser => Some(Tab::Settings),
            _ => None,
        }
    }
}

/// A full-window layer over the shell. Now Playing, the queue and lyrics stack; Recap replaces them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Overlay {
    NowPlaying,
    Queue,
    Lyrics,
    Recap,
}

/// The one dialog that may be open. Each variant carries what the dialog needs to draw itself;
/// confirmations send their result back as an `AppAction`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    NewPlaylist,
    RenamePlaylist {
        id: i64,
        name: String,
    },
    DeletePlaylist {
        id: i64,
        name: String,
    },
    PlaylistPicker {
        keys: Vec<String>,
    },
    /// Add songs to a playlist.
    AddSongs {
        id: i64,
    },
    SleepTimer,
    Equaliser,
    About,
    /// A backup job is running. `App::backup_status` says which row and which sentence to draw.
    BackupProgress,
    RestoreConfirm {
        /// The whole summary from the file: date, counts and saved lyrics.
        summary: crate::services::backup::BackupSummary,
    },
    /// What the merge added and how many songs matched.
    RestoreResult {
        report: attic_core::backup::RestoreReport,
    },
    /// A backup could not be read or merged. The reason decides which message the dialog shows.
    RestoreProblem(crate::services::backup::RestoreProblem),
    RemoveFolder {
        path: PathBuf,
    },
    Language {
        key: String,
        current: Option<String>,
    },
    Share {
        key: String,
    },
}

/// The one in-app menu or pop-over that may be open. The native menu bar and tray are separate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PopupMenu {
    Track { key: String },
    QueueRow { index: usize },
}

/// A message above the shell. An optional action is drawn as a button on the snackbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snackbar {
    pub message: String,
    pub action_label: Option<String>,
    pub duration: Duration,
    created_at: Instant,
}

impl Snackbar {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            action_label: None,
            duration: Duration::from_secs(4),
            created_at: Instant::now(),
        }
    }

    pub fn with_action(mut self, label: impl Into<String>) -> Self {
        self.action_label = Some(label.into());
        self.duration = Duration::from_secs(10);
        self
    }

    pub fn expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.created_at) >= self.duration
    }
}

impl Dialog {
    /// True for the question, progress, result and problem a backup job owns. Closing one of these
    /// has to move the app's backup status too, not just the router.
    pub fn is_backup(&self) -> bool {
        matches!(
            self,
            Self::BackupProgress
                | Self::RestoreConfirm { .. }
                | Self::RestoreResult { .. }
                | Self::RestoreProblem(_)
        )
    }
}

/// Navigation and transient UI state. A screen reads it; the app changes it when it dispatches an
/// action. Each tab keeps its own stack and scroll position.
#[derive(Debug, Clone)]
pub struct Router {
    pub tab: Tab,
    stacks: HashMap<Tab, Vec<Route>>,
    pub overlays: Vec<Overlay>,
    pub dialog: Option<Dialog>,
    pub menu: Option<PopupMenu>,
    pub snackbars: Vec<Snackbar>,
    /// The menu-bar mini player is a separate viewport; the tray toggles this flag.
    pub mini_popover: bool,
    /// The row a keyboard command such as Delete or ⇧F10 acts on. Screens keep it current.
    pub focused_row: Option<usize>,
}

impl Default for Router {
    fn default() -> Self {
        let mut stacks = HashMap::new();
        for tab in Tab::ALL {
            stacks.insert(tab, vec![Route::Tab(tab)]);
        }
        Self {
            tab: Tab::Home,
            stacks,
            overlays: Vec::new(),
            dialog: None,
            menu: None,
            snackbars: Vec::new(),
            mini_popover: false,
            focused_row: None,
        }
    }
}

impl Router {
    pub fn current(&self) -> &Route {
        self.stack().last().expect("each tab keeps its root route")
    }

    /// The selected tab's back stack, root first.
    pub fn stack(&self) -> &[Route] {
        &self.stacks[&self.tab]
    }

    /// Opens a page. A tab's root shows that tab from its root; a page that belongs to another tab
    /// (Licences, say, from the Help menu) opens on that tab's root; anything else is pushed onto
    /// the tab that is showing.
    pub fn go(&mut self, route: Route) {
        if let Some(tab) = route.home_tab()
            && (tab != self.tab || route == Route::Tab(tab))
        {
            self.tab = tab;
            self.pop_to_root();
        }
        if self.current() != &route {
            self.stacks
                .entry(self.tab)
                .or_insert_with(|| vec![Route::Tab(self.tab)])
                .push(route);
        }
        self.close_menu();
    }

    /// Swaps the top route without changing the stack's depth. Used when a launch argument's empty
    /// key is filled from the library once its first scan finishes.
    pub fn replace_current(&mut self, route: Route) {
        if let Some(top) = self
            .stacks
            .get_mut(&self.tab)
            .and_then(|stack| stack.last_mut())
        {
            *top = route;
        }
    }

    /// True when the selected tab was clicked again, so its page should scroll to the top.
    pub fn select_tab(&mut self, tab: Tab) -> bool {
        let reselected = self.tab == tab;
        if reselected {
            self.pop_to_root();
        } else {
            self.tab = tab;
        }
        self.close_menu();
        reselected
    }

    /// Returns false when already at the tab's root.
    pub fn back(&mut self) -> bool {
        let stack = self
            .stacks
            .entry(self.tab)
            .or_insert_with(|| vec![Route::Tab(self.tab)]);
        if stack.len() > 1 {
            stack.pop();
            true
        } else {
            false
        }
    }

    /// Clicking the selected destination pops to its root.
    pub fn pop_to_root(&mut self) {
        self.stacks.insert(self.tab, vec![Route::Tab(self.tab)]);
    }

    pub fn open_overlay(&mut self, overlay: Overlay) {
        if overlay == Overlay::Recap {
            self.overlays.clear();
        }
        if !self.overlays.contains(&overlay) {
            self.overlays.push(overlay);
        }
        self.close_menu();
    }

    pub fn close_overlay(&mut self, overlay: Overlay) {
        self.overlays.retain(|open| *open != overlay);
    }

    pub fn toggle_overlay(&mut self, overlay: Overlay) {
        if self.overlays.contains(&overlay) {
            self.close_overlay(overlay);
        } else {
            self.open_overlay(overlay);
        }
    }

    pub fn has_overlay(&self, overlay: Overlay) -> bool {
        self.overlays.contains(&overlay)
    }

    /// One dialog at a time: a new one replaces the old one.
    pub fn open_dialog(&mut self, dialog: Dialog) {
        self.dialog = Some(dialog);
        self.close_menu();
    }

    pub fn close_dialog(&mut self) {
        self.dialog = None;
    }

    /// One menu at a time.
    pub fn open_menu(&mut self, menu: PopupMenu) {
        self.menu = Some(menu);
    }

    pub fn close_menu(&mut self) {
        self.menu = None;
    }

    /// Escape closes the topmost layer: menu, then dialog, then overlay.
    pub fn close_topmost(&mut self) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        if self.dialog.take().is_some() {
            return true;
        }
        self.overlays.pop().is_some()
    }

    pub fn snackbar(&mut self, message: impl Into<String>) {
        self.snackbars.push(Snackbar::new(message));
    }

    pub fn snackbar_with_action(
        &mut self,
        message: impl Into<String>,
        action_label: impl Into<String>,
    ) {
        self.snackbars
            .push(Snackbar::new(message).with_action(action_label));
    }

    /// Drops messages whose time is up. Screens call this once a frame.
    pub fn expire_snackbars(&mut self, now: Instant) {
        self.snackbars.retain(|item| !item.expired(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_stops_at_the_tab() {
        let mut r = Router::default();
        r.go(Route::Album("a".into()));
        r.go(Route::Album("a".into()));
        assert!(r.back());
        assert!(!r.back());
        assert_eq!(r.current(), &Route::Tab(Tab::Home));
    }

    #[test]
    fn each_tab_keeps_its_stack() {
        let mut r = Router::default();
        r.go(Route::Album("a".into()));
        r.select_tab(Tab::Library);
        r.go(Route::Playlist(7));
        assert_eq!(r.current(), &Route::Playlist(7));
        r.select_tab(Tab::Home);
        assert_eq!(r.current(), &Route::Album("a".into()));
    }

    #[test]
    fn clicking_the_selected_tab_returns_to_the_root() {
        let mut r = Router::default();
        r.go(Route::Album("a".into()));
        assert!(r.select_tab(Tab::Home));
        assert_eq!(r.current(), &Route::Tab(Tab::Home));
        assert_eq!(r.stack().len(), 1);
    }

    #[test]
    fn settings_is_a_tab_whose_pages_stay_under_it() {
        let mut r = Router::default();
        r.go(Route::Album("a".into()));
        r.go(Route::Tab(Tab::Settings));
        assert_eq!(r.tab, Tab::Settings);
        assert_eq!(r.stack(), &[Route::Tab(Tab::Settings)]);
        assert!(!r.back(), "Settings' root has nothing to go back to");

        r.go(Route::Equaliser);
        assert_eq!(r.tab, Tab::Settings);
        assert!(r.back());
        assert_eq!(r.current(), &Route::Tab(Tab::Settings));

        // Home kept its own page while Settings was shown.
        r.select_tab(Tab::Home);
        assert_eq!(r.current(), &Route::Album("a".into()));

        // Licences from the Help menu opens under Settings, not on top of Home.
        r.go(Route::Licences);
        assert_eq!(r.tab, Tab::Settings);
        assert_eq!(r.stack(), &[Route::Tab(Tab::Settings), Route::Licences]);

        // Opening Settings again returns to its root.
        r.go(Route::Tab(Tab::Settings));
        assert_eq!(r.stack(), &[Route::Tab(Tab::Settings)]);
    }

    #[test]
    fn overlays_stack_and_close_from_the_top() {
        let mut r = Router::default();
        r.open_overlay(Overlay::NowPlaying);
        r.open_overlay(Overlay::Queue);
        r.open_overlay(Overlay::Queue);
        assert_eq!(r.overlays, vec![Overlay::NowPlaying, Overlay::Queue]);

        assert!(r.close_topmost());
        assert_eq!(r.overlays, vec![Overlay::NowPlaying]);
        r.toggle_overlay(Overlay::NowPlaying);
        assert!(r.overlays.is_empty());
        r.open_overlay(Overlay::NowPlaying);
        r.open_overlay(Overlay::Queue);
        r.toggle_overlay(Overlay::Queue);
        assert_eq!(r.overlays, vec![Overlay::NowPlaying]);
        r.toggle_overlay(Overlay::NowPlaying);
        assert!(r.overlays.is_empty());

        r.open_overlay(Overlay::NowPlaying);
        r.open_overlay(Overlay::Recap);
        assert_eq!(r.overlays, vec![Overlay::Recap]);
    }

    #[test]
    fn only_one_dialog_and_one_menu_are_open() {
        let mut r = Router::default();
        r.open_dialog(Dialog::NewPlaylist);
        r.open_dialog(Dialog::SleepTimer);
        assert_eq!(r.dialog, Some(Dialog::SleepTimer));

        r.open_menu(PopupMenu::QueueRow { index: 0 });
        assert!(r.close_topmost());
        assert!(r.menu.is_none());
        assert_eq!(r.dialog, Some(Dialog::SleepTimer));
        assert!(r.close_topmost());
        assert!(r.dialog.is_none());

        r.open_dialog(Dialog::About);
        r.open_menu(PopupMenu::Track { key: "song".into() });
        r.go(Route::Tab(Tab::Settings));
        assert!(r.menu.is_none());
        assert_eq!(r.dialog, Some(Dialog::About));
    }

    #[test]
    fn selecting_another_tab_does_not_reselect_it() {
        let mut r = Router::default();
        assert!(!r.select_tab(Tab::Library));
        assert_eq!(r.tab, Tab::Library);
        assert!(r.select_tab(Tab::Library));
    }

    #[test]
    fn snackbars_expire_after_their_duration() {
        let mut r = Router::default();
        r.snackbar("Saved");
        let now = Instant::now();
        r.expire_snackbars(now);
        assert_eq!(r.snackbars.len(), 1);
        r.expire_snackbars(now + Duration::from_secs(5));
        assert!(r.snackbars.is_empty());
    }
}
