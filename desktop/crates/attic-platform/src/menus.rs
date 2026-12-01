//! The application menu bar: AppKit's global menu on macOS. Windows and Linux have no menu bar;
//! the app puts the same commands in the rail's menu instead. Every row comes from the [`ITEMS`]
//! table, so the layout can be changed in one place.
//!
//! The table holds the menus in `DESIGN.md`: the seven top-level sections, the separators, the
//! Playback › Repeat submenu and the shortcuts from Input › Keyboard. Labels come from
//! `attic_core::strings` wherever the spec gives a string id. The few native items the system
//! names and draws itself (Services, Hide Attic, the Edit commands, Minimise, Zoom and Bring All
//! to Front) use local display strings; the system supplies their real title and accelerator.

use attic_core::strings;
use crossbeam_channel::{Receiver, Sender, unbounded};
use muda::{
    AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem,
    PredefinedMenuItem, Submenu, accelerator::KeyAccelerator,
};
use thiserror::Error;

#[cfg(target_os = "windows")]
use muda::ContextMenu;

// Labels the spec names without giving them a string id. The system draws these itself.
const SERVICES: &str = "Services";
const HIDE_ATTIC: &str = "Hide Attic";
const HIDE_OTHERS: &str = "Hide Others";
const SHOW_ALL: &str = "Show All";
const UNDO: &str = "Undo";
const REDO: &str = "Redo";
const CUT: &str = "Cut";
const COPY: &str = "Copy";
const PASTE: &str = "Paste";
const SELECT_ALL: &str = "Select All";
const MINIMISE: &str = "Minimise";
const ZOOM: &str = "Zoom";
const BRING_ALL_TO_FRONT: &str = "Bring All to Front";

// Shortcuts shown in a label but handled by the app rather than by muda.
const SPACE: &str = "Space";
const FIND_HINT: &str = "Cmd+F";
const REPEAT_HINT: &str = "Cmd+R";

/// Errors from building the application menu.
#[derive(Debug, Error)]
pub enum MenuError {
    #[error(transparent)]
    Menu(#[from] muda::Error),
    #[error(transparent)]
    Shortcut(#[from] muda::accelerator::AcceleratorParseError),
    #[error("menu item missing from the item table: {0}")]
    MissingItem(&'static str),
}

/// Result type for this module.
pub type Result<T> = std::result::Result<T, MenuError>;

/// How Repeat is set. `StepRepeat` in the app advances Off → All → One → Off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

/// An action picked in the application menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// Show the About panel.
    About,
    /// Open Settings.
    Settings,
    /// Hide the app.
    Hide,
    /// Hide other apps.
    HideOthers,
    /// Show all the app's windows.
    ShowAll,
    /// Open the system's Services menu.
    Services,
    /// Quit the app.
    Quit,
    /// Choose a folder to add to the library.
    AddMusicFolder,
    /// Rescan the library.
    RescanLibrary,
    /// Make a new playlist.
    NewPlaylist,
    /// Save a backup.
    BackUp,
    /// Restore a backup.
    Restore,
    /// Close the front window; on macOS the app keeps running.
    CloseWindow,
    /// Undo the last edit.
    Undo,
    /// Redo the last undone edit.
    Redo,
    /// Cut the selection.
    Cut,
    /// Copy the selection.
    Copy,
    /// Paste from the clipboard.
    Paste,
    /// Select all text.
    SelectAll,
    /// Find in the text field.
    Find,
    /// Toggle play and pause.
    PlayPause,
    /// Skip to the next song.
    Next,
    /// Return to the previous song.
    Previous,
    /// Seek forward ten seconds.
    SeekForward,
    /// Seek back ten seconds.
    SeekBack,
    /// Turn shuffle on or off.
    ToggleShuffle,
    /// Set repeat to this mode.
    Repeat(RepeatMode),
    /// Step repeat from off to all to one.
    StepRepeat,
    /// Like or unlike the current song.
    ToggleLike,
    /// Raise the volume.
    VolumeUp,
    /// Lower the volume.
    VolumeDown,
    /// Mute or unmute.
    ToggleMute,
    /// Open the equaliser.
    Equaliser,
    /// Open the sleep timer.
    SleepTimer,
    /// Open Home.
    Home,
    /// Open Search and focus its field.
    Search,
    /// Open Library.
    Library,
    /// Open or close Now Playing.
    NowPlaying,
    /// Open the queue.
    UpNext,
    /// Open lyrics.
    Lyrics,
    /// Open the Recap.
    Recap,
    /// Reset the interface zoom to 100%.
    ActualSize,
    /// Zoom the interface in.
    ZoomIn,
    /// Zoom the interface out.
    ZoomOut,
    /// Enter or leave full screen.
    ToggleFullScreen,
    /// Minimise the window.
    Minimize,
    /// Zoom the window.
    ZoomWindow,
    /// Bring the main window forward.
    ShowWindow,
    /// Bring all the app's windows to the front.
    BringAllToFront,
    /// Open the Attic help site.
    HelpSite,
    /// Open the privacy policy.
    Privacy,
    /// Show open-source licences.
    Licences,
    /// Report an issue.
    Report,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Section {
    App,
    File,
    Edit,
    Playback,
    View,
    Window,
    Help,
}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::App => strings::APP_NAME,
            Self::File => strings::DESKTOP_MENU_FILE,
            Self::Edit => strings::DESKTOP_MENU_EDIT,
            Self::Playback => strings::DESKTOP_MENU_PLAYBACK,
            Self::View => strings::DESKTOP_MENU_VIEW,
            Self::Window => strings::DESKTOP_MENU_WINDOW,
            Self::Help => strings::DESKTOP_MENU_HELP,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::App => "menu.app",
            Self::File => "menu.file",
            Self::Edit => "menu.edit",
            Self::Playback => "menu.playback",
            Self::View => "menu.view",
            Self::Window => "menu.window",
            Self::Help => "menu.help",
        }
    }
}

const SECTIONS: &[Section] = &[
    Section::App,
    Section::File,
    Section::Edit,
    Section::Playback,
    Section::View,
    Section::Window,
    Section::Help,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubmenuId {
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeItem {
    About,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Zoom,
    BringAllToFront,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Normal,
    Check,
    Submenu,
    Native(NativeItem),
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dynamic {
    None,
    PlayPause,
    Shuffle,
    RepeatOff,
    RepeatAll,
    RepeatOne,
    Like,
    Mute,
    FullScreen,
}

/// The systems the kit-drawn menu can run on, as a value so filtering is testable on a Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

impl Os {
    /// Every system, for tests that check a rule on all three.
    pub const ALL: [Self; 3] = [Self::Macos, Self::Windows, Self::Linux];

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

/// Which systems show a row. Native items the system draws only exist on macOS; the Edit
/// commands that act on a focused text field have no handler in the kit-drawn menu.
#[derive(Debug, Clone, Copy)]
struct Platforms {
    macos: bool,
    windows: bool,
    linux: bool,
}

impl Platforms {
    const ALL: Self = Self {
        macos: true,
        windows: true,
        linux: true,
    };
    const MACOS: Self = Self {
        macos: true,
        windows: false,
        linux: false,
    };

    fn contains(self, os: Os) -> bool {
        match os {
            Os::Macos => self.macos,
            Os::Windows => self.windows,
            Os::Linux => self.linux,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Requirement {
    Always,
    Queue,
    Recap,
}

impl Requirement {
    fn enabled(self, has_queue: bool, recap_available: bool) -> bool {
        match self {
            Self::Always => true,
            Self::Queue => has_queue,
            Self::Recap => recap_available,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ItemSpec {
    section: Section,
    /// Set on a submenu's row and on its children, so the children are not also added to the
    /// section above them.
    submenu: Option<SubmenuId>,
    /// Systems that show the row. Defaults to all; macOS-only items opt in to `MACOS`.
    platforms: Platforms,
    id: &'static str,
    label: &'static str,
    /// Registered accelerator, in muda's `CmdOrCtrl+Key` form so Windows and Linux get Ctrl.
    /// Native items list the system's accelerator here but do not register one: muda supplies it.
    shortcut: Option<&'static str>,
    /// Shortcut shown in the label but handled by egui instead of muda.
    hint: Option<&'static str>,
    action: Option<MenuAction>,
    kind: ItemKind,
    dynamic: Dynamic,
    requirement: Requirement,
}

/// Every row of the application menu, in display order within each section.
const ITEMS: &[ItemSpec] = &[
    // Attic
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.about",
        label: strings::DESKTOP_MENU_ABOUT,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::About),
        kind: ItemKind::Native(NativeItem::About),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.app.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.settings",
        label: strings::DESKTOP_MENU_SETTINGS,
        shortcut: Some("CmdOrCtrl+,"),
        hint: None,
        action: Some(MenuAction::Settings),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.app.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.services",
        label: SERVICES,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Services),
        kind: ItemKind::Native(NativeItem::Services),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.app.separator_3",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.hide",
        label: HIDE_ATTIC,
        shortcut: Some("CmdOrCtrl+H"),
        hint: None,
        action: Some(MenuAction::Hide),
        kind: ItemKind::Native(NativeItem::Hide),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.hide_others",
        label: HIDE_OTHERS,
        shortcut: Some("Alt+CmdOrCtrl+H"),
        hint: None,
        action: Some(MenuAction::HideOthers),
        kind: ItemKind::Native(NativeItem::HideOthers),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.show_all",
        label: SHOW_ALL,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ShowAll),
        kind: ItemKind::Native(NativeItem::ShowAll),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.app.separator_4",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::App,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.quit",
        label: strings::DESKTOP_MENU_QUIT,
        shortcut: Some("CmdOrCtrl+Q"),
        hint: None,
        action: Some(MenuAction::Quit),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    // File
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.add_folder",
        label: strings::DESKTOP_MENU_ADD_FOLDER,
        shortcut: Some("CmdOrCtrl+O"),
        hint: None,
        action: Some(MenuAction::AddMusicFolder),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.rescan",
        label: strings::DESKTOP_MENU_RESCAN,
        shortcut: Some("Alt+CmdOrCtrl+R"),
        hint: None,
        action: Some(MenuAction::RescanLibrary),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.file.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.new_playlist",
        label: strings::DESKTOP_MENU_NEW_PLAYLIST,
        shortcut: Some("CmdOrCtrl+N"),
        hint: None,
        action: Some(MenuAction::NewPlaylist),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.file.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.back_up",
        label: strings::DESKTOP_MENU_BACK_UP,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::BackUp),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.restore",
        label: strings::DESKTOP_MENU_RESTORE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Restore),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.file.separator_3",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::File,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.close_window",
        label: strings::DESKTOP_MENU_CLOSE_WINDOW,
        shortcut: Some("CmdOrCtrl+W"),
        hint: None,
        action: Some(MenuAction::CloseWindow),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    // Edit. The six native commands act on the focused text field; the system enables and
    // disables them. Find is the exception and acts even without a text field.
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.undo",
        label: UNDO,
        shortcut: Some("CmdOrCtrl+Z"),
        hint: None,
        action: Some(MenuAction::Undo),
        kind: ItemKind::Native(NativeItem::Undo),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.redo",
        label: REDO,
        shortcut: Some("Shift+CmdOrCtrl+Z"),
        hint: None,
        action: Some(MenuAction::Redo),
        kind: ItemKind::Native(NativeItem::Redo),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.edit.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.cut",
        label: CUT,
        shortcut: Some("CmdOrCtrl+X"),
        hint: None,
        action: Some(MenuAction::Cut),
        kind: ItemKind::Native(NativeItem::Cut),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.copy",
        label: COPY,
        shortcut: Some("CmdOrCtrl+C"),
        hint: None,
        action: Some(MenuAction::Copy),
        kind: ItemKind::Native(NativeItem::Copy),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.paste",
        label: PASTE,
        shortcut: Some("CmdOrCtrl+V"),
        hint: None,
        action: Some(MenuAction::Paste),
        kind: ItemKind::Native(NativeItem::Paste),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.select_all",
        label: SELECT_ALL,
        shortcut: Some("CmdOrCtrl+A"),
        hint: None,
        action: Some(MenuAction::SelectAll),
        kind: ItemKind::Native(NativeItem::SelectAll),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.edit.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Edit,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.find",
        label: strings::DESKTOP_MENU_FIND,
        shortcut: Some("CmdOrCtrl+F"),
        hint: None,
        action: Some(MenuAction::Find),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    // Playback
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.play_pause",
        label: strings::PLAY,
        shortcut: None,
        hint: Some(SPACE),
        action: Some(MenuAction::PlayPause),
        kind: ItemKind::Normal,
        dynamic: Dynamic::PlayPause,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.next",
        label: strings::NEXT,
        shortcut: Some("CmdOrCtrl+Right"),
        hint: None,
        action: Some(MenuAction::Next),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.previous",
        label: strings::PREVIOUS,
        shortcut: Some("CmdOrCtrl+Left"),
        hint: None,
        action: Some(MenuAction::Previous),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.playback.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.seek_forward",
        label: strings::DESKTOP_MENU_SEEK_FORWARD,
        shortcut: Some("Shift+CmdOrCtrl+Right"),
        hint: None,
        action: Some(MenuAction::SeekForward),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.seek_back",
        label: strings::DESKTOP_MENU_SEEK_BACK,
        shortcut: Some("Shift+CmdOrCtrl+Left"),
        hint: None,
        action: Some(MenuAction::SeekBack),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.playback.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: Some(SubmenuId::Repeat),
        platforms: Platforms::ALL,
        id: "menu.repeat",
        label: strings::DESKTOP_MENU_REPEAT,
        shortcut: None,
        hint: Some(REPEAT_HINT),
        action: Some(MenuAction::StepRepeat),
        kind: ItemKind::Submenu,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: Some(SubmenuId::Repeat),
        platforms: Platforms::ALL,
        id: "menu.repeat.off",
        label: strings::DESKTOP_MENU_REPEAT_OFF,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Repeat(RepeatMode::Off)),
        kind: ItemKind::Check,
        dynamic: Dynamic::RepeatOff,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: Some(SubmenuId::Repeat),
        platforms: Platforms::ALL,
        id: "menu.repeat.all",
        label: strings::DESKTOP_MENU_REPEAT_ALL,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Repeat(RepeatMode::All)),
        kind: ItemKind::Check,
        dynamic: Dynamic::RepeatAll,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: Some(SubmenuId::Repeat),
        platforms: Platforms::ALL,
        id: "menu.repeat.one",
        label: strings::DESKTOP_MENU_REPEAT_ONE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Repeat(RepeatMode::One)),
        kind: ItemKind::Check,
        dynamic: Dynamic::RepeatOne,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.playback.separator_3",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.shuffle",
        label: strings::DESKTOP_MENU_SHUFFLE,
        shortcut: Some("CmdOrCtrl+S"),
        hint: None,
        action: Some(MenuAction::ToggleShuffle),
        kind: ItemKind::Check,
        dynamic: Dynamic::Shuffle,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.like",
        label: strings::FAVOURITE_ADD,
        shortcut: Some("CmdOrCtrl+L"),
        hint: None,
        action: Some(MenuAction::ToggleLike),
        kind: ItemKind::Check,
        dynamic: Dynamic::Like,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.playback.separator_4",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.volume_up",
        label: strings::DESKTOP_MENU_VOLUME_UP,
        shortcut: Some("CmdOrCtrl+Up"),
        hint: None,
        action: Some(MenuAction::VolumeUp),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.volume_down",
        label: strings::DESKTOP_MENU_VOLUME_DOWN,
        shortcut: Some("CmdOrCtrl+Down"),
        hint: None,
        action: Some(MenuAction::VolumeDown),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.mute",
        label: strings::DESKTOP_MENU_MUTE,
        shortcut: Some("Alt+CmdOrCtrl+Down"),
        hint: None,
        action: Some(MenuAction::ToggleMute),
        kind: ItemKind::Normal,
        dynamic: Dynamic::Mute,
        requirement: Requirement::Queue,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.playback.separator_5",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.equaliser",
        label: strings::DESKTOP_MENU_EQUALISER,
        shortcut: Some("Shift+CmdOrCtrl+E"),
        hint: None,
        action: Some(MenuAction::Equaliser),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Playback,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.sleep_timer",
        label: strings::DESKTOP_MENU_SLEEP_TIMER,
        shortcut: Some("Shift+CmdOrCtrl+T"),
        hint: None,
        action: Some(MenuAction::SleepTimer),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    // View
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.home",
        label: strings::TAB_HOME,
        shortcut: Some("CmdOrCtrl+1"),
        hint: None,
        action: Some(MenuAction::Home),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.search",
        label: strings::TAB_SEARCH,
        shortcut: Some("CmdOrCtrl+2"),
        hint: Some(FIND_HINT),
        action: Some(MenuAction::Search),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.library",
        label: strings::TAB_LIBRARY,
        shortcut: Some("CmdOrCtrl+3"),
        hint: None,
        action: Some(MenuAction::Library),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.view.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.now_playing",
        label: strings::DESKTOP_MENU_NOW_PLAYING,
        shortcut: Some("Shift+CmdOrCtrl+P"),
        hint: None,
        action: Some(MenuAction::NowPlaying),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.up_next",
        label: strings::DESKTOP_MENU_UP_NEXT,
        shortcut: Some("Shift+CmdOrCtrl+U"),
        hint: None,
        action: Some(MenuAction::UpNext),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.lyrics",
        label: strings::LYRICS_TITLE,
        shortcut: Some("Shift+CmdOrCtrl+L"),
        hint: None,
        action: Some(MenuAction::Lyrics),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.view.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.recap",
        label: strings::RECAP_TITLE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Recap),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Recap,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.view.separator_3",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.actual_size",
        label: strings::DESKTOP_MENU_ACTUAL_SIZE,
        shortcut: Some("CmdOrCtrl+0"),
        hint: None,
        action: Some(MenuAction::ActualSize),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.zoom_in",
        label: strings::DESKTOP_MENU_ZOOM_IN,
        shortcut: Some("CmdOrCtrl++"),
        hint: None,
        action: Some(MenuAction::ZoomIn),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.zoom_out",
        label: strings::DESKTOP_MENU_ZOOM_OUT,
        shortcut: Some("CmdOrCtrl+-"),
        hint: None,
        action: Some(MenuAction::ZoomOut),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.view.separator_4",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::View,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.full_screen",
        label: strings::DESKTOP_MENU_FULL_SCREEN,
        shortcut: Some("Ctrl+CmdOrCtrl+F"),
        hint: None,
        action: Some(MenuAction::ToggleFullScreen),
        kind: ItemKind::Normal,
        dynamic: Dynamic::FullScreen,
        requirement: Requirement::Always,
    },
    // Window
    ItemSpec {
        section: Section::Window,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.minimize",
        label: MINIMISE,
        shortcut: Some("CmdOrCtrl+M"),
        hint: None,
        action: Some(MenuAction::Minimize),
        kind: ItemKind::Native(NativeItem::Minimize),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Window,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.window.zoom",
        label: ZOOM,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ZoomWindow),
        kind: ItemKind::Native(NativeItem::Zoom),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Window,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.window.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Window,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.show_window",
        label: strings::APP_NAME,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ShowWindow),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Window,
        submenu: None,
        platforms: Platforms::MACOS,
        id: "menu.bring_all_to_front",
        label: BRING_ALL_TO_FRONT,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::BringAllToFront),
        kind: ItemKind::Native(NativeItem::BringAllToFront),
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    // Help
    ItemSpec {
        section: Section::Help,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.help_site",
        label: strings::DESKTOP_MENU_HELP_SITE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::HelpSite),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Help,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.privacy",
        label: strings::DESKTOP_MENU_PRIVACY,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Privacy),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Help,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.licences",
        label: strings::SETTINGS_LICENCES,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Licences),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
    ItemSpec {
        section: Section::Help,
        submenu: None,
        platforms: Platforms::ALL,
        id: "menu.report",
        label: strings::DESKTOP_MENU_REPORT,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Report),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
        requirement: Requirement::Always,
    },
];

/// The current state an in-app menu needs to mirror the native menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppMenuState {
    pub has_queue: bool,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub liked: bool,
    pub muted: bool,
    pub recap_available: bool,
    pub full_screen: bool,
}

/// One row of the menu the kit draws on Windows and Linux. It comes from the same [`ITEMS`]
/// table as the native menu bar, including its separators and Repeat children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppMenuRow {
    pub section: &'static str,
    pub label: &'static str,
    pub shortcut: Option<&'static str>,
    pub action: Option<MenuAction>,
    pub enabled: bool,
    pub checked: bool,
    pub separator: bool,
    /// The Repeat parent opens its children in place of a submenu in the kit's flat menu.
    pub repeat_parent: bool,
}

/// The accelerator registered on `os`. The table keeps macOS spelling; two bindings change
/// outside macOS because Ctrl+Alt+Down switches desktops and Ctrl+F already means Find.
fn accelerator(spec: &ItemSpec, os: Os) -> Option<&'static str> {
    match (spec.id, os) {
        ("menu.mute", Os::Windows | Os::Linux) => Some("Shift+CmdOrCtrl+M"),
        ("menu.full_screen", Os::Windows | Os::Linux) => Some("F11"),
        _ => spec.shortcut,
    }
}

/// Builds the flat menu rows from the item table for `os`, dropping rows the system draws
/// itself and commands the kit menu cannot dispatch. Consecutive and edge separators go too.
pub fn menu_rows(state: AppMenuState, os: Os) -> Vec<AppMenuRow> {
    let rows: Vec<AppMenuRow> = ITEMS
        .iter()
        .filter(|spec| spec.platforms.contains(os))
        .map(|spec| {
            let checked = match spec.dynamic {
                Dynamic::Shuffle => state.shuffle,
                Dynamic::RepeatOff => state.repeat == RepeatMode::Off,
                Dynamic::RepeatAll => state.repeat == RepeatMode::All,
                Dynamic::RepeatOne => state.repeat == RepeatMode::One,
                Dynamic::Like => state.liked,
                _ => false,
            };
            let label = match spec.dynamic {
                Dynamic::PlayPause => play_pause_text(state.playing),
                Dynamic::Like if state.liked => strings::FAVOURITE_REMOVE,
                Dynamic::Mute if state.muted => strings::DESKTOP_MENU_UNMUTE,
                Dynamic::FullScreen if state.full_screen => strings::DESKTOP_MENU_EXIT_FULL_SCREEN,
                _ => spec.label,
            };
            AppMenuRow {
                section: spec.section.label(),
                label,
                shortcut: spec.hint.or(accelerator(spec, os)),
                action: spec.action,
                enabled: spec
                    .requirement
                    .enabled(state.has_queue, state.recap_available),
                checked,
                separator: spec.kind == ItemKind::Separator,
                repeat_parent: spec.kind == ItemKind::Submenu,
            }
        })
        .collect();
    let mut cleaned: Vec<AppMenuRow> = Vec::with_capacity(rows.len());
    for row in rows {
        if row.separator && cleaned.last().is_some_and(|prev| prev.separator) {
            continue;
        }
        cleaned.push(row);
    }
    while cleaned.last().is_some_and(|row| row.separator) {
        cleaned.pop();
    }
    cleaned
}

enum BuiltItem {
    Normal(MenuItem),
    Check(CheckMenuItem),
    Submenu(Submenu),
    Native(PredefinedMenuItem),
    Separator(PredefinedMenuItem),
}

impl BuiltItem {
    fn as_item(&self) -> &dyn IsMenuItem {
        match self {
            Self::Normal(item) => item,
            Self::Check(item) => item,
            Self::Submenu(item) => item,
            Self::Native(item) => item,
            Self::Separator(item) => item,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Indices {
    play_pause: usize,
    shuffle: usize,
    repeat: [usize; 3],
    like: usize,
    mute: usize,
    full_screen: usize,
}

#[derive(Debug, Clone, Copy, Default)]
struct MenuState {
    has_queue: bool,
    recap_available: bool,
}

/// The application's menu bar.
///
/// Build this on the main thread, in eframe's app creator once the event loop is running; on
/// macOS [`AppMenu::new`] installs it on `NSApp`. Windows and Linux show no menu bar: the app's rail
/// menu carries those commands, with Ctrl in place of ⌘. [`AppMenu::menu`] is only the root handle
/// for a window that attaches a muda menu itself.
///
/// Predefined items (About, Services, Hide, Show All, the Edit commands, Minimise, Zoom and Bring
/// All to Front) act on their own and emit no event. The app installs one global [`MenuEvent`]
/// handler, forwards each event here and to the menu-bar item, and reads actions from
/// [`AppMenu::actions`]. `Space`, `Cmd+F` (Search) and `Cmd+R` (step Repeat) are shown in the
/// menu but handled by egui; the app sends the matching action itself.
///
/// Playback items other than Equaliser… and Sleep Timer… start disabled, as does Recap. Call
/// [`AppMenu::set_has_queue`] and [`AppMenu::set_recap_available`] when that state changes.
pub struct AppMenu {
    menu: Menu,
    built: Vec<BuiltItem>,
    indices: Indices,
    action_tx: Sender<MenuAction>,
    action_rx: Receiver<MenuAction>,
    state: MenuState,
    playing: bool,
    shuffle: bool,
    repeat: RepeatMode,
    liked: bool,
    muted: bool,
    full_screen: bool,
}

impl AppMenu {
    /// Builds the menu bar from [`ITEMS`] and installs it on NSApp on macOS.
    pub fn new() -> Result<Self> {
        let mut built: Vec<Option<BuiltItem>> = (0..ITEMS.len()).map(|_| None).collect();

        for (index, spec) in ITEMS.iter().enumerate() {
            if spec.kind == ItemKind::Submenu {
                continue;
            }
            let enabled = spec.requirement.enabled(false, false);
            built[index] = Some(match spec.kind {
                ItemKind::Normal => {
                    let item = MenuItem::with_id(
                        spec.id,
                        labelled(spec, spec.label.to_owned()),
                        enabled,
                        None,
                    );
                    if let Some(shortcut) = key_accelerator(spec)? {
                        item.set_key_accelerator(Some(shortcut))?;
                    }
                    BuiltItem::Normal(item)
                }
                ItemKind::Check => {
                    let item = CheckMenuItem::with_id(
                        spec.id,
                        labelled(spec, spec.label.to_owned()),
                        enabled,
                        spec.dynamic == Dynamic::RepeatOff,
                        None,
                    );
                    if let Some(shortcut) = key_accelerator(spec)? {
                        item.set_key_accelerator(Some(shortcut))?;
                    }
                    BuiltItem::Check(item)
                }
                ItemKind::Native(kind) => BuiltItem::Native(native(kind, spec)),
                ItemKind::Separator => BuiltItem::Separator(PredefinedMenuItem::separator()),
                ItemKind::Submenu => return Err(MenuError::MissingItem(spec.id)),
            });
        }

        // A submenu is built after its children exist, then those children are not added to the
        // surrounding section again.
        for (index, spec) in ITEMS.iter().enumerate() {
            if spec.kind != ItemKind::Submenu {
                continue;
            }
            let Some(parent) = spec.submenu else {
                return Err(MenuError::MissingItem(spec.id));
            };
            let children: Vec<&dyn IsMenuItem> = ITEMS
                .iter()
                .enumerate()
                .filter(|(_, child)| {
                    child.submenu == Some(parent) && child.kind != ItemKind::Submenu
                })
                .map(|(child_index, child)| {
                    built
                        .get(child_index)
                        .and_then(Option::as_ref)
                        .map(BuiltItem::as_item)
                        .ok_or(MenuError::MissingItem(child.id))
                })
                .collect::<Result<Vec<_>>>()?;
            built[index] = Some(BuiltItem::Submenu(Submenu::with_id_and_items(
                MenuId::new(spec.id),
                labelled(spec, spec.label.to_owned()),
                spec.requirement.enabled(false, false),
                &children,
            )?));
        }

        let built: Vec<BuiltItem> = ITEMS
            .iter()
            .zip(built)
            .map(|(spec, item)| item.ok_or(MenuError::MissingItem(spec.id)))
            .collect::<Result<Vec<_>>>()?;

        let mut sections = Vec::with_capacity(SECTIONS.len());
        for &section in SECTIONS {
            let indices: Vec<usize> = ITEMS
                .iter()
                .enumerate()
                .filter(|(_, spec)| spec.section == section && spec.submenu.is_none())
                .map(|(index, _)| index)
                .collect();
            if indices.is_empty() {
                continue;
            }
            let items: Vec<&dyn IsMenuItem> = indices.iter().map(|&i| built[i].as_item()).collect();
            sections.push(Submenu::with_id_and_items(
                MenuId::new(section.id()),
                section.label(),
                true,
                &items,
            )?);
        }
        let items: Vec<&dyn IsMenuItem> = sections
            .iter()
            .map(|item| item as &dyn IsMenuItem)
            .collect();
        let menu = Menu::with_items(&items)?;
        #[cfg(target_os = "macos")]
        menu.init_for_nsapp();

        let indices = Indices {
            play_pause: index_of("menu.play_pause")?,
            shuffle: index_of("menu.shuffle")?,
            repeat: [
                index_of("menu.repeat.off")?,
                index_of("menu.repeat.all")?,
                index_of("menu.repeat.one")?,
            ],
            like: index_of("menu.like")?,
            mute: index_of("menu.mute")?,
            full_screen: index_of("menu.full_screen")?,
        };
        let (action_tx, action_rx) = unbounded();
        Ok(Self {
            menu,
            built,
            indices,
            action_tx,
            action_rx,
            state: MenuState::default(),
            playing: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            liked: false,
            muted: false,
            full_screen: false,
        })
    }

    /// The root menu handle, for a window that attaches a muda menu itself.
    pub fn menu(&self) -> &Menu {
        &self.menu
    }

    /// Opens the menu as a popup, the way the rail's mark does on Windows. `position` is the mark's
    /// position relative to the window's top-left corner; muda scales logical coordinates with the
    /// window's DPI. `hwnd` comes from [`crate::media_controls::window_hwnd`] and must stay alive
    /// while the menu is open. Choices arrive on the global [`MenuEvent`] receiver as usual.
    ///
    /// Returns whether a row was chosen.
    #[cfg(target_os = "windows")]
    pub fn show_as_popup(
        &self,
        hwnd: *mut std::ffi::c_void,
        position: muda::dpi::Position,
    ) -> bool {
        // SAFETY: the caller keeps the main window alive until tracking ends.
        unsafe {
            self.menu
                .show_context_menu_for_hwnd(hwnd as isize, Some(position))
        }
    }

    /// Actions produced by [`AppMenu::handle_event`] and by the app's keyboard handling.
    pub fn actions(&self) -> &Receiver<MenuAction> {
        &self.action_rx
    }

    /// Queues an action from egui's keyboard handling.
    pub fn send_action(&self, action: MenuAction) {
        let _ = self.action_tx.send(action);
    }

    /// Maps one menu event to an action and queues it on the action channel.
    /// Returns whether the event belonged to this menu.
    pub fn handle_event(&self, event: &MenuEvent) -> bool {
        let Some(action) = action_for_id(&event.id) else {
            return false;
        };
        let _ = self.action_tx.send(action);
        true
    }

    /// Updates the Play/Pause title. Repeating the same state does nothing.
    pub fn set_playing(&mut self, playing: bool) {
        if self.playing != playing {
            self.playing = playing;
            self.set_text(self.indices.play_pause, play_pause_text(playing).to_owned());
        }
    }

    /// Updates the Shuffle check mark.
    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle != on {
            self.shuffle = on;
            self.set_checked(self.indices.shuffle, on);
        }
    }

    /// Checks the current Repeat mode and clears the other two.
    pub fn set_repeat(&mut self, mode: RepeatMode) {
        if self.repeat != mode {
            self.repeat = mode;
            for (slot, index) in self.indices.repeat.into_iter().enumerate() {
                let expected = matches!(
                    (slot, mode),
                    (0, RepeatMode::Off) | (1, RepeatMode::All) | (2, RepeatMode::One)
                );
                self.set_checked(index, expected);
            }
        }
    }

    /// Updates the Like check mark and the Add/Remove from Favourites title.
    pub fn set_liked(&mut self, on: bool) {
        if self.liked != on {
            self.liked = on;
            self.set_checked(self.indices.like, on);
            self.set_text(
                self.indices.like,
                if on {
                    strings::FAVOURITE_REMOVE.to_owned()
                } else {
                    strings::FAVOURITE_ADD.to_owned()
                },
            );
        }
    }

    /// Switches the Mute item between "Mute" and "Unmute".
    pub fn set_muted(&mut self, muted: bool) {
        if self.muted != muted {
            self.muted = muted;
            self.set_text(
                self.indices.mute,
                if muted {
                    strings::DESKTOP_MENU_UNMUTE.to_owned()
                } else {
                    strings::DESKTOP_MENU_MUTE.to_owned()
                },
            );
        }
    }

    /// Switches the View item between "Enter Full Screen" and "Exit Full Screen".
    pub fn set_full_screen(&mut self, full_screen: bool) {
        if self.full_screen != full_screen {
            self.full_screen = full_screen;
            self.set_text(
                self.indices.full_screen,
                if full_screen {
                    strings::DESKTOP_MENU_EXIT_FULL_SCREEN.to_owned()
                } else {
                    strings::DESKTOP_MENU_FULL_SCREEN.to_owned()
                },
            );
        }
    }

    /// Enables or disables every Playback item that needs a song.
    pub fn set_has_queue(&mut self, has_queue: bool) {
        if self.state.has_queue != has_queue {
            self.state.has_queue = has_queue;
            self.apply_enabled();
        }
    }

    /// Enables or disables View › Recap.
    pub fn set_recap_available(&mut self, recap_available: bool) {
        if self.state.recap_available != recap_available {
            self.state.recap_available = recap_available;
            self.apply_enabled();
        }
    }

    fn set_text(&self, index: usize, text: String) {
        if let Some(item) = self.built.get(index) {
            match item {
                BuiltItem::Normal(item) => item.set_text(text),
                BuiltItem::Check(item) => item.set_text(text),
                BuiltItem::Submenu(item) => item.set_text(text),
                BuiltItem::Native(_) | BuiltItem::Separator(_) => {}
            }
        }
    }

    fn set_checked(&self, index: usize, checked: bool) {
        if let Some(BuiltItem::Check(item)) = self.built.get(index) {
            item.set_checked(checked);
        }
    }

    fn apply_enabled(&self) {
        for (spec, item) in ITEMS.iter().zip(&self.built) {
            let enabled = spec
                .requirement
                .enabled(self.state.has_queue, self.state.recap_available);
            match item {
                BuiltItem::Normal(item) => item.set_enabled(enabled),
                BuiltItem::Check(item) => item.set_enabled(enabled),
                BuiltItem::Submenu(item) => item.set_enabled(enabled),
                BuiltItem::Native(_) | BuiltItem::Separator(_) => {}
            }
        }
    }
}

/// Adds the display-only shortcut hint to a label; registered accelerators are drawn by muda.
fn labelled(spec: &ItemSpec, text: String) -> String {
    match spec.hint {
        Some(hint) => format!("{text}\t{hint}"),
        None => text,
    }
}

fn play_pause_text(playing: bool) -> &'static str {
    if playing {
        strings::PAUSE
    } else {
        strings::PLAY
    }
}

fn index_of(id: &'static str) -> Result<usize> {
    ITEMS
        .iter()
        .position(|spec| spec.id == id)
        .ok_or(MenuError::MissingItem(id))
}

fn key_accelerator(spec: &ItemSpec) -> Result<Option<KeyAccelerator>> {
    accelerator(spec, Os::current())
        .map(str::parse)
        .transpose()
        .map_err(Into::into)
}

fn native(kind: NativeItem, spec: &ItemSpec) -> PredefinedMenuItem {
    let text = match kind {
        NativeItem::About => Some(spec.label),
        // The system supplies the localised title and accelerator for standard commands.
        _ => None,
    };
    match kind {
        NativeItem::About => PredefinedMenuItem::about(
            text,
            Some(AboutMetadata {
                name: Some(strings::APP_NAME.to_owned()),
                version: Some(env!("CARGO_PKG_VERSION").to_owned()),
                license: Some("GPL-3.0-or-later".to_owned()),
                ..Default::default()
            }),
        ),
        NativeItem::Services => PredefinedMenuItem::services(text),
        NativeItem::Hide => PredefinedMenuItem::hide(text),
        NativeItem::HideOthers => PredefinedMenuItem::hide_others(text),
        NativeItem::ShowAll => PredefinedMenuItem::show_all(text),
        NativeItem::Undo => PredefinedMenuItem::undo(text),
        NativeItem::Redo => PredefinedMenuItem::redo(text),
        NativeItem::Cut => PredefinedMenuItem::cut(text),
        NativeItem::Copy => PredefinedMenuItem::copy(text),
        NativeItem::Paste => PredefinedMenuItem::paste(text),
        NativeItem::SelectAll => PredefinedMenuItem::select_all(text),
        NativeItem::Minimize => PredefinedMenuItem::minimize(text),
        NativeItem::Zoom => PredefinedMenuItem::zoom(text),
        NativeItem::BringAllToFront => PredefinedMenuItem::bring_all_to_front(text),
    }
}

fn action_for_id(id: &MenuId) -> Option<MenuAction> {
    ITEMS
        .iter()
        .find(|spec| spec.id == id.as_ref())
        .and_then(|spec| spec.action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// The menu bar from `DESIGN.md`, in display order. Separators are listed as rows too.
    const EXPECTED_IDS: &[&str] = &[
        "menu.about",
        "menu.app.separator",
        "menu.settings",
        "menu.app.separator_2",
        "menu.services",
        "menu.app.separator_3",
        "menu.hide",
        "menu.hide_others",
        "menu.show_all",
        "menu.app.separator_4",
        "menu.quit",
        "menu.add_folder",
        "menu.rescan",
        "menu.file.separator",
        "menu.new_playlist",
        "menu.file.separator_2",
        "menu.back_up",
        "menu.restore",
        "menu.file.separator_3",
        "menu.close_window",
        "menu.undo",
        "menu.redo",
        "menu.edit.separator",
        "menu.cut",
        "menu.copy",
        "menu.paste",
        "menu.select_all",
        "menu.edit.separator_2",
        "menu.find",
        "menu.play_pause",
        "menu.next",
        "menu.previous",
        "menu.playback.separator",
        "menu.seek_forward",
        "menu.seek_back",
        "menu.playback.separator_2",
        "menu.repeat",
        "menu.repeat.off",
        "menu.repeat.all",
        "menu.repeat.one",
        "menu.playback.separator_3",
        "menu.shuffle",
        "menu.like",
        "menu.playback.separator_4",
        "menu.volume_up",
        "menu.volume_down",
        "menu.mute",
        "menu.playback.separator_5",
        "menu.equaliser",
        "menu.sleep_timer",
        "menu.home",
        "menu.search",
        "menu.library",
        "menu.view.separator",
        "menu.now_playing",
        "menu.up_next",
        "menu.lyrics",
        "menu.view.separator_2",
        "menu.recap",
        "menu.view.separator_3",
        "menu.actual_size",
        "menu.zoom_in",
        "menu.zoom_out",
        "menu.view.separator_4",
        "menu.full_screen",
        "menu.minimize",
        "menu.window.zoom",
        "menu.window.separator",
        "menu.show_window",
        "menu.bring_all_to_front",
        "menu.help_site",
        "menu.privacy",
        "menu.licences",
        "menu.report",
    ];

    #[test]
    fn every_spec_item_exists_in_order() {
        let ids: Vec<&str> = ITEMS.iter().map(|spec| spec.id).collect();
        assert_eq!(ids, EXPECTED_IDS);
        for spec in ITEMS {
            assert!(
                SECTIONS.contains(&spec.section),
                "section missing for {}",
                spec.id
            );
        }
        let repeat: Vec<&str> = ITEMS
            .iter()
            .filter(|spec| spec.submenu == Some(SubmenuId::Repeat))
            .filter(|spec| spec.kind != ItemKind::Submenu)
            .map(|spec| spec.id)
            .collect();
        assert_eq!(
            repeat,
            ["menu.repeat.off", "menu.repeat.all", "menu.repeat.one"]
        );
    }

    #[test]
    fn ids_are_unique() {
        let mut seen = HashSet::new();
        for spec in ITEMS {
            assert!(seen.insert(spec.id), "duplicate id {}", spec.id);
        }
    }

    #[test]
    fn shortcuts_are_unique() {
        let mut hints = HashSet::new();
        for spec in ITEMS {
            if let Some(text) = spec.shortcut {
                let _: KeyAccelerator = text.parse().expect("table shortcut should parse");
            }
            if let Some(hint) = spec.hint {
                assert!(
                    hints.insert(hint.to_ascii_lowercase()),
                    "duplicate hint {hint}"
                );
            }
        }
        // Check the accelerator each platform actually registers, not the table's macOS spelling:
        // Full screen's raw Ctrl+CmdOrCtrl+F becomes F11 outside macOS. The parser resolves
        // CmdOrCtrl for the host the test runs on, so spell it out for the platform being checked.
        for os in [Os::Macos, Os::Windows, Os::Linux] {
            let mut registered = HashSet::new();
            for spec in ITEMS {
                if let Some(text) = accelerator(spec, os) {
                    let command = if os == Os::Macos { "Cmd" } else { "Ctrl" };
                    let accelerator: KeyAccelerator = text
                        .replace("CmdOrCtrl", command)
                        .parse()
                        .expect("table shortcut should parse");
                    let key = format!("{:?}+{:?}", accelerator.modifiers(), accelerator.key());
                    assert!(
                        registered.insert(key),
                        "duplicate shortcut {text} on {os:?}"
                    );
                }
            }
        }
        assert!(hints.contains("space"));
        assert!(hints.contains("cmd+f"));
        assert!(hints.contains("cmd+r"));
    }

    #[test]
    fn every_item_maps_to_its_action() {
        for spec in ITEMS {
            assert_eq!(
                action_for_id(&MenuId::new(spec.id)),
                spec.action,
                "id {} did not map",
                spec.id
            );
        }
        assert_eq!(action_for_id(&MenuId::new("menu.unknown")), None);
    }

    #[test]
    fn play_pause_title_tracks_state_and_shows_space() {
        let spec = ITEMS
            .iter()
            .find(|spec| spec.id == "menu.play_pause")
            .expect("the table has a Play/Pause item");
        assert_eq!(play_pause_text(false), strings::PLAY);
        assert_eq!(play_pause_text(true), strings::PAUSE);
        assert_eq!(
            labelled(spec, play_pause_text(true).to_owned()),
            "Pause\tSpace"
        );
    }

    #[test]
    fn kit_menu_rows_match_the_platform() {
        let state = AppMenuState {
            has_queue: true,
            playing: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            liked: false,
            muted: false,
            recap_available: true,
            full_screen: false,
        };
        let ids = |os| {
            menu_rows(state, os)
                .into_iter()
                .map(|row| row.label)
                .collect::<Vec<_>>()
        };
        let mac = ids(Os::Macos);
        for label in [
            SERVICES,
            HIDE_ATTIC,
            HIDE_OTHERS,
            SHOW_ALL,
            ZOOM,
            BRING_ALL_TO_FRONT,
            UNDO,
            REDO,
            CUT,
            COPY,
            PASTE,
            SELECT_ALL,
        ] {
            assert!(mac.contains(&label), "macOS menu misses {label}");
        }
        for os in [Os::Windows, Os::Linux] {
            let rows = ids(os);
            for label in [
                SERVICES,
                HIDE_ATTIC,
                HIDE_OTHERS,
                SHOW_ALL,
                ZOOM,
                BRING_ALL_TO_FRONT,
                UNDO,
                REDO,
                CUT,
                COPY,
                PASTE,
                SELECT_ALL,
            ] {
                assert!(!rows.contains(&label), "{os:?} menu still lists {label}");
            }
            assert!(rows.contains(&strings::DESKTOP_MENU_FIND));
            assert!(!rows.first().unwrap().is_empty());
            assert!(!rows.last().unwrap().is_empty());
            assert!(
                rows.windows(2)
                    .all(|pair| !(pair[0].is_empty() && pair[1].is_empty()))
            );
        }
    }

    #[test]
    fn playback_requires_a_queue_except_equaliser_and_sleep_timer() {
        for spec in ITEMS {
            let always = matches!(
                spec.id,
                "menu.equaliser"
                    | "menu.sleep_timer"
                    | "menu.playback.separator"
                    | "menu.playback.separator_2"
                    | "menu.playback.separator_3"
                    | "menu.playback.separator_4"
                    | "menu.playback.separator_5"
            );
            let expected = if spec.id == "menu.recap" {
                Requirement::Recap
            } else if spec.section == Section::Playback && !always {
                Requirement::Queue
            } else {
                Requirement::Always
            };
            assert_eq!(spec.requirement, expected, "wrong rule for {}", spec.id);
        }
    }
}
