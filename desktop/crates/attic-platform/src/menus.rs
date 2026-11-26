//! The application menu bar: AppKit's global menu on macOS, per-window menus on Windows and
//! Linux. Every row comes from the [`ITEMS`] table, so the layout can be changed in one place.

use std::collections::HashMap;

use attic_core::strings;
use crossbeam_channel::{Receiver, Sender, unbounded};
use muda::{
    AboutMetadata, CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem,
    PredefinedMenuItem, Submenu, accelerator::Accelerator,
};
use thiserror::Error;

/// New desktop strings, next to the `attic_core::strings` ones the table already uses.
const ABOUT_ATTIC: &str = "About Attic";
const SETTINGS_MENU: &str = "Settings…";
const IMPORT_BACKUP: &str = "Import Backup…";
const EXPORT_BACKUP: &str = "Export Backup…";
const SHUFFLE: &str = "Shuffle";
const REPEAT: &str = "Repeat";
const VOLUME_UP: &str = "Volume Up";
const VOLUME_DOWN: &str = "Volume Down";
const FULL_SCREEN: &str = "Toggle Full Screen";
const HIDE: &str = "Hide";
const HIDE_OTHERS: &str = "Hide Others";
const MINIMIZE: &str = "Minimize";
const ZOOM: &str = "Zoom";
const WEBSITE: &str = "Attic Website";
const PRIVACY: &str = "Privacy";
const SHORTCUT_SPACE: &str = "Space";
const SHORTCUT_SEARCH_ALT: &str = "Cmd+F";

const FILE: &str = "File";
const EDIT: &str = "Edit";
const PLAYBACK: &str = "Playback";
const VIEW: &str = "View";
const WINDOW: &str = "Window";
const HELP: &str = "Help";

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
    /// Quit the app.
    Quit,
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
    /// Choose a folder to add to the library.
    AddMusicFolder,
    /// Rescan the library.
    RescanLibrary,
    /// Import a backup file.
    ImportBackup,
    /// Save a backup file.
    ExportBackup,
    /// Toggle play and pause.
    PlayPause,
    /// Skip to the next song.
    Next,
    /// Return to the previous song.
    Previous,
    /// Turn shuffle on or off.
    ToggleShuffle,
    /// Turn repeat on or off.
    ToggleRepeat,
    /// Like or unlike the current song.
    ToggleLike,
    /// Raise the volume.
    VolumeUp,
    /// Lower the volume.
    VolumeDown,
    /// Open the sleep timer.
    SleepTimer,
    /// Start radio from the current song.
    StartRadio,
    /// Open Home.
    Home,
    /// Open Search.
    Search,
    /// Open Library.
    Library,
    /// Open Now Playing.
    NowPlaying,
    /// Open the queue.
    Queue,
    /// Open lyrics.
    Lyrics,
    /// Enter or leave full screen.
    ToggleFullScreen,
    /// Minimize the window.
    Minimize,
    /// Zoom the window.
    Zoom,
    /// Open the Attic website.
    Website,
    /// Open the privacy policy.
    Privacy,
    /// Show open-source licences.
    Licences,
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
            Self::File => FILE,
            Self::Edit => EDIT,
            Self::Playback => PLAYBACK,
            Self::View => VIEW,
            Self::Window => WINDOW,
            Self::Help => HELP,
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
enum NativeItem {
    About,
    Hide,
    HideOthers,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Zoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Normal,
    Check,
    Native(NativeItem),
    Separator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dynamic {
    None,
    PlayPause,
    Shuffle,
    Repeat,
    Like,
}

#[derive(Debug, Clone, Copy)]
struct ItemSpec {
    section: Section,
    id: &'static str,
    label: &'static str,
    /// Registered accelerator, in muda's `CmdOrCtrl+Key` form so Windows and Linux get Ctrl.
    shortcut: Option<&'static str>,
    /// Shortcut shown in the label but handled by egui instead of muda.
    hint: Option<&'static str>,
    action: Option<MenuAction>,
    kind: ItemKind,
    dynamic: Dynamic,
}

/// Every row of the application menu, in display order within each section.
const ITEMS: &[ItemSpec] = &[
    ItemSpec {
        section: Section::App,
        id: "menu.about",
        label: ABOUT_ATTIC,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::About),
        kind: ItemKind::Native(NativeItem::About),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.settings",
        label: SETTINGS_MENU,
        shortcut: Some("CmdOrCtrl+,"),
        hint: None,
        action: Some(MenuAction::Settings),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.app.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.hide",
        label: HIDE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Hide),
        kind: ItemKind::Native(NativeItem::Hide),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.hide_others",
        label: HIDE_OTHERS,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::HideOthers),
        kind: ItemKind::Native(NativeItem::HideOthers),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.app.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::App,
        id: "menu.quit",
        label: strings::DESKTOP_MENU_QUIT,
        shortcut: Some("CmdOrCtrl+Q"),
        hint: None,
        action: Some(MenuAction::Quit),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::File,
        id: "menu.add_folder",
        label: strings::DESKTOP_MENU_ADD_FOLDER,
        shortcut: Some("CmdOrCtrl+O"),
        hint: None,
        action: Some(MenuAction::AddMusicFolder),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::File,
        id: "menu.rescan",
        label: strings::DESKTOP_RESCAN,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::RescanLibrary),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::File,
        id: "menu.file.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::File,
        id: "menu.import_backup",
        label: IMPORT_BACKUP,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ImportBackup),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::File,
        id: "menu.export_backup",
        label: EXPORT_BACKUP,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ExportBackup),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.undo",
        label: "Undo",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Undo),
        kind: ItemKind::Native(NativeItem::Undo),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.redo",
        label: "Redo",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Redo),
        kind: ItemKind::Native(NativeItem::Redo),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.edit.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.cut",
        label: "Cut",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Cut),
        kind: ItemKind::Native(NativeItem::Cut),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.copy",
        label: "Copy",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Copy),
        kind: ItemKind::Native(NativeItem::Copy),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.paste",
        label: "Paste",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Paste),
        kind: ItemKind::Native(NativeItem::Paste),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Edit,
        id: "menu.select_all",
        label: "Select All",
        shortcut: None,
        hint: None,
        action: Some(MenuAction::SelectAll),
        kind: ItemKind::Native(NativeItem::SelectAll),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.play_pause",
        label: strings::PLAY,
        shortcut: None,
        hint: Some(SHORTCUT_SPACE),
        action: Some(MenuAction::PlayPause),
        kind: ItemKind::Normal,
        dynamic: Dynamic::PlayPause,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.next",
        label: strings::NEXT,
        shortcut: Some("CmdOrCtrl+Right"),
        hint: None,
        action: Some(MenuAction::Next),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.previous",
        label: strings::PREVIOUS,
        shortcut: Some("CmdOrCtrl+Left"),
        hint: None,
        action: Some(MenuAction::Previous),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.playback.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.shuffle",
        label: SHUFFLE,
        shortcut: Some("CmdOrCtrl+S"),
        hint: None,
        action: Some(MenuAction::ToggleShuffle),
        kind: ItemKind::Check,
        dynamic: Dynamic::Shuffle,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.repeat",
        label: REPEAT,
        shortcut: Some("CmdOrCtrl+R"),
        hint: None,
        action: Some(MenuAction::ToggleRepeat),
        kind: ItemKind::Check,
        dynamic: Dynamic::Repeat,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.like",
        label: strings::FAVOURITE_ADD,
        shortcut: Some("CmdOrCtrl+L"),
        hint: None,
        action: Some(MenuAction::ToggleLike),
        kind: ItemKind::Check,
        dynamic: Dynamic::Like,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.playback.separator_2",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.volume_up",
        label: VOLUME_UP,
        shortcut: Some("CmdOrCtrl+Up"),
        hint: None,
        action: Some(MenuAction::VolumeUp),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.volume_down",
        label: VOLUME_DOWN,
        shortcut: Some("CmdOrCtrl+Down"),
        hint: None,
        action: Some(MenuAction::VolumeDown),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.playback.separator_3",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.sleep_timer",
        label: strings::SLEEP_TIMER,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::SleepTimer),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Playback,
        id: "menu.radio",
        label: strings::MENU_START_RADIO,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::StartRadio),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.home",
        label: strings::TAB_HOME,
        shortcut: Some("CmdOrCtrl+1"),
        hint: None,
        action: Some(MenuAction::Home),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.search",
        label: strings::SEARCH_TITLE,
        shortcut: Some("CmdOrCtrl+2"),
        hint: Some(SHORTCUT_SEARCH_ALT),
        action: Some(MenuAction::Search),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.library",
        label: strings::LIBRARY_TITLE,
        shortcut: Some("CmdOrCtrl+3"),
        hint: None,
        action: Some(MenuAction::Library),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.now_playing",
        label: strings::QUEUE_NOW_PLAYING,
        shortcut: Some("CmdOrCtrl+4"),
        hint: None,
        action: Some(MenuAction::NowPlaying),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.queue",
        label: strings::QUEUE_TITLE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Queue),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.lyrics",
        label: strings::LYRICS_TITLE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Lyrics),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.view.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::View,
        id: "menu.full_screen",
        label: FULL_SCREEN,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::ToggleFullScreen),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Window,
        id: "menu.minimize",
        label: MINIMIZE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Minimize),
        kind: ItemKind::Native(NativeItem::Minimize),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Window,
        id: "menu.zoom",
        label: ZOOM,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Zoom),
        kind: ItemKind::Native(NativeItem::Zoom),
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Help,
        id: "menu.website",
        label: WEBSITE,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Website),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Help,
        id: "menu.privacy",
        label: PRIVACY,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Privacy),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Help,
        id: "menu.help.separator",
        label: "",
        shortcut: None,
        hint: None,
        action: None,
        kind: ItemKind::Separator,
        dynamic: Dynamic::None,
    },
    ItemSpec {
        section: Section::Help,
        id: "menu.licences",
        label: strings::SETTINGS_LICENCES,
        shortcut: None,
        hint: None,
        action: Some(MenuAction::Licences),
        kind: ItemKind::Normal,
        dynamic: Dynamic::None,
    },
];

enum BuiltItem {
    Normal(MenuItem),
    Check(CheckMenuItem),
    Native(PredefinedMenuItem),
    Separator(PredefinedMenuItem),
}

impl BuiltItem {
    fn as_item(&self) -> &dyn IsMenuItem {
        match self {
            Self::Normal(item) => item,
            Self::Check(item) => item,
            Self::Native(item) => item,
            Self::Separator(item) => item,
        }
    }
}

/// The application's menu bar.
///
/// Build this on the main thread. On macOS [`AppMenu::new`] installs the menu on `NSApp`; call it
/// from eframe's app creator, once the event loop is running. On Windows the menu must be attached
/// to each window with [`Menu::init_for_hwnd`](muda::Menu::init_for_hwnd) using [`AppMenu::menu`],
/// and on Linux with `init_for_gtk_window` for the GTK backend in use (muda's default needs GTK 3
/// development libraries installed).
///
/// Predefined items (About, Hide, the Edit commands, Minimize and Zoom) act on their own and emit
/// no event. The app installs one global [`MenuEvent`] handler, forwards each event here and to the
/// menu-bar item, and reads actions from [`AppMenu::actions`].
pub struct AppMenu {
    menu: Menu,
    play_pause: MenuItem,
    shuffle: CheckMenuItem,
    repeat: CheckMenuItem,
    like: CheckMenuItem,
    action_tx: Sender<MenuAction>,
    action_rx: Receiver<MenuAction>,
    playing: bool,
    shuffle_on: bool,
    repeat_on: bool,
    liked: bool,
}

impl AppMenu {
    /// Builds the menu bar from [`ITEMS`] and installs it on NSApp on macOS.
    pub fn new() -> Result<Self> {
        let mut built = Vec::with_capacity(ITEMS.len());
        let mut by_section: HashMap<Section, Vec<usize>> = HashMap::new();
        let mut play_pause = None;
        let mut shuffle = None;
        let mut repeat = None;
        let mut like = None;

        for (index, spec) in ITEMS.iter().enumerate() {
            let item = match spec.kind {
                ItemKind::Normal => {
                    let text = if spec.dynamic == Dynamic::PlayPause {
                        play_pause_label(false)
                    } else {
                        labelled(spec, spec.label.to_owned())
                    };
                    let item = MenuItem::with_id(spec.id, text, true, accelerator(spec)?);
                    if spec.dynamic == Dynamic::PlayPause {
                        play_pause = Some(item.clone());
                    }
                    BuiltItem::Normal(item)
                }
                ItemKind::Check => {
                    let item = CheckMenuItem::with_id(
                        spec.id,
                        labelled(spec, spec.label.to_owned()),
                        true,
                        false,
                        accelerator(spec)?,
                    );
                    match spec.dynamic {
                        Dynamic::Shuffle => shuffle = Some(item.clone()),
                        Dynamic::Repeat => repeat = Some(item.clone()),
                        Dynamic::Like => like = Some(item.clone()),
                        _ => {}
                    }
                    BuiltItem::Check(item)
                }
                ItemKind::Native(kind) => BuiltItem::Native(native(kind, spec)),
                ItemKind::Separator => BuiltItem::Separator(PredefinedMenuItem::separator()),
            };
            by_section.entry(spec.section).or_default().push(index);
            built.push(item);
        }

        let mut sections = Vec::with_capacity(SECTIONS.len());
        for &section in SECTIONS {
            let Some(indices) = by_section.get(&section) else {
                continue;
            };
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

        let (action_tx, action_rx) = unbounded();
        Ok(Self {
            menu,
            play_pause: play_pause.ok_or(MenuError::MissingItem("Play/Pause"))?,
            shuffle: shuffle.ok_or(MenuError::MissingItem("Shuffle"))?,
            repeat: repeat.ok_or(MenuError::MissingItem("Repeat"))?,
            like: like.ok_or(MenuError::MissingItem("Like"))?,
            action_tx,
            action_rx,
            playing: false,
            shuffle_on: false,
            repeat_on: false,
            liked: false,
        })
    }

    /// The root menu, for attaching to a window on Windows and Linux.
    pub fn menu(&self) -> &Menu {
        &self.menu
    }

    /// Actions produced by [`AppMenu::handle_event`].
    pub fn actions(&self) -> &Receiver<MenuAction> {
        &self.action_rx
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
            self.play_pause.set_text(play_pause_label(playing));
        }
    }

    /// Updates the Shuffle check mark.
    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle_on != on {
            self.shuffle_on = on;
            self.shuffle.set_checked(on);
        }
    }

    /// Updates the Repeat check mark.
    pub fn set_repeat(&mut self, on: bool) {
        if self.repeat_on != on {
            self.repeat_on = on;
            self.repeat.set_checked(on);
        }
    }

    /// Updates the Like check mark.
    pub fn set_liked(&mut self, on: bool) {
        if self.liked != on {
            self.liked = on;
            self.like.set_checked(on);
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

fn play_pause_text(playing: bool) -> String {
    if playing {
        strings::PAUSE.to_owned()
    } else {
        strings::PLAY.to_owned()
    }
}

fn play_pause_label(playing: bool) -> String {
    format!("{}\t{}", play_pause_text(playing), SHORTCUT_SPACE)
}

fn accelerator(spec: &ItemSpec) -> Result<Option<Accelerator>> {
    let parsed = spec.shortcut.map(str::parse).transpose()?;
    Ok(parsed)
}

fn native(kind: NativeItem, spec: &ItemSpec) -> PredefinedMenuItem {
    let text = match spec.kind {
        ItemKind::Native(NativeItem::About) => Some(spec.label),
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
        NativeItem::Hide => PredefinedMenuItem::hide(text),
        NativeItem::HideOthers => PredefinedMenuItem::hide_others(text),
        NativeItem::Undo => PredefinedMenuItem::undo(text),
        NativeItem::Redo => PredefinedMenuItem::redo(text),
        NativeItem::Cut => PredefinedMenuItem::cut(text),
        NativeItem::Copy => PredefinedMenuItem::copy(text),
        NativeItem::Paste => PredefinedMenuItem::paste(text),
        NativeItem::SelectAll => PredefinedMenuItem::select_all(text),
        NativeItem::Minimize => PredefinedMenuItem::minimize(text),
        NativeItem::Zoom => PredefinedMenuItem::zoom(text),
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

    #[test]
    fn ids_are_unique() {
        let mut seen = HashSet::new();
        for spec in ITEMS {
            assert!(seen.insert(spec.id), "duplicate id {}", spec.id);
        }
    }

    #[test]
    fn shortcuts_are_unique() {
        let mut registered = HashSet::new();
        let mut hints = HashSet::new();
        for spec in ITEMS {
            if let Some(text) = spec.shortcut {
                let accelerator: Accelerator = text.parse().expect("table shortcut should parse");
                let key = format!("{:?}+{:?}", accelerator.modifiers(), accelerator.key());
                assert!(registered.insert(key), "duplicate shortcut {text}");
            }
            if let Some(hint) = spec.hint {
                assert!(
                    hints.insert(hint.to_ascii_lowercase()),
                    "duplicate hint {hint}"
                );
            }
        }
        assert!(hints.contains("space"));
        assert!(hints.contains("cmd+f"));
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
        assert_eq!(labelled(spec, play_pause_text(true)), "Pause\tSpace");
        assert_eq!(play_pause_label(true), "Pause\tSpace");
    }

    #[test]
    fn sections_cover_every_item() {
        for spec in ITEMS {
            assert!(
                SECTIONS.contains(&spec.section),
                "section missing for {}",
                spec.id
            );
        }
    }
}
