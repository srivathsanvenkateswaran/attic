//! The keyboard table from desktop/DESIGN.md, Input › Keyboard. One row per binding, mapped to an
//! `AppAction`; the same table drives handling and the duplicate-binding test.

use attic_platform::menus::MenuAction;
use attic_platform::menus::RepeatMode as MenuRepeatMode;
use egui::{Event, Key, Modifiers};

use crate::route::Route;
use crate::services::player::RepeatMode;

use super::actions::AppAction;

/// A binding: modifiers, key and the intent it produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    modifiers: Modifiers,
    key: Key,
    command: Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    PlayPause,
    Next,
    Previous,
    SeekForward,
    SeekBack,
    VolumeUp,
    VolumeDown,
    Mute,
    Shuffle,
    Repeat,
    Like,
    Home,
    Search,
    Library,
    Find,
    Settings,
    AddFolder,
    Rescan,
    NewPlaylist,
    Back,
    NowPlaying,
    Queue,
    Lyrics,
    Equaliser,
    SleepTimer,
    CloseTopmost,
    RemoveRow,
    ContextMenu,
    MoveUp,
    MoveDown,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FullScreen,
    CloseWindow,
    Quit,
}

const NONE: Modifiers = Modifiers::NONE;
const COMMAND: Modifiers = Modifiers::COMMAND;
const SHIFT_COMMAND: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const ALT_COMMAND: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const CTRL_COMMAND: Modifiers = Modifiers::COMMAND.plus(Modifiers::CTRL);

/// Every binding the app handles itself. Menu accelerators also appear here so the same command
/// works whether muda or egui delivers the key.
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        modifiers: NONE,
        key: Key::Space,
        command: Command::PlayPause,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::ArrowRight,
        command: Command::Next,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::ArrowLeft,
        command: Command::Previous,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::ArrowRight,
        command: Command::SeekForward,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::ArrowLeft,
        command: Command::SeekBack,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::ArrowUp,
        command: Command::VolumeUp,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::ArrowDown,
        command: Command::VolumeDown,
    },
    Shortcut {
        modifiers: ALT_COMMAND,
        key: Key::ArrowDown,
        command: Command::Mute,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::S,
        command: Command::Shuffle,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::R,
        command: Command::Repeat,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::L,
        command: Command::Like,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Num1,
        command: Command::Home,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Num2,
        command: Command::Search,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Num3,
        command: Command::Library,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::F,
        command: Command::Find,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Comma,
        command: Command::Settings,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::O,
        command: Command::AddFolder,
    },
    Shortcut {
        modifiers: ALT_COMMAND,
        key: Key::R,
        command: Command::Rescan,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::N,
        command: Command::NewPlaylist,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::OpenBracket,
        command: Command::Back,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::P,
        command: Command::NowPlaying,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::U,
        command: Command::Queue,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::L,
        command: Command::Lyrics,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::E,
        command: Command::Equaliser,
    },
    Shortcut {
        modifiers: SHIFT_COMMAND,
        key: Key::T,
        command: Command::SleepTimer,
    },
    Shortcut {
        modifiers: NONE,
        key: Key::Escape,
        command: Command::CloseTopmost,
    },
    Shortcut {
        modifiers: NONE,
        key: Key::Delete,
        command: Command::RemoveRow,
    },
    Shortcut {
        modifiers: NONE,
        key: Key::Backspace,
        command: Command::RemoveRow,
    },
    Shortcut {
        modifiers: Modifiers::ALT,
        key: Key::ArrowUp,
        command: Command::MoveUp,
    },
    Shortcut {
        modifiers: Modifiers::ALT,
        key: Key::ArrowDown,
        command: Command::MoveDown,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Plus,
        command: Command::ZoomIn,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Minus,
        command: Command::ZoomOut,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Num0,
        command: Command::ZoomReset,
    },
    Shortcut {
        modifiers: CTRL_COMMAND,
        key: Key::F,
        command: Command::FullScreen,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::W,
        command: Command::CloseWindow,
    },
    Shortcut {
        modifiers: COMMAND,
        key: Key::Q,
        command: Command::Quit,
    },
    Shortcut {
        modifiers: Modifiers::ALT,
        key: Key::F10,
        command: Command::ContextMenu,
    },
    Shortcut {
        modifiers: NONE,
        key: Key::Menu,
        command: Command::ContextMenu,
    },
];

impl Command {
    fn action(
        self,
        text_focus: bool,
        current_key: Option<&str>,
        focus_index: Option<usize>,
    ) -> Option<AppAction> {
        let action = match self {
            Self::PlayPause if text_focus => return None,
            Self::PlayPause => AppAction::TogglePlayPause,
            Self::Next => AppAction::Next,
            Self::Previous => AppAction::Previous,
            Self::SeekForward => AppAction::SeekBy { delta_ms: 10_000 },
            Self::SeekBack => AppAction::SeekBy { delta_ms: -10_000 },
            Self::VolumeUp => AppAction::VolumeUp,
            Self::VolumeDown => AppAction::VolumeDown,
            Self::Mute => AppAction::ToggleMute,
            Self::Shuffle => AppAction::ToggleShuffle,
            Self::Repeat => AppAction::CycleRepeat,
            Self::Like => AppAction::ToggleLike {
                key: current_key?.to_owned(),
            },
            Self::Home => AppAction::SelectTab(crate::route::Tab::Home),
            Self::Search => AppAction::SearchFocus,
            Self::Library => AppAction::SelectTab(crate::route::Tab::Library),
            Self::Find => AppAction::SearchFocus,
            Self::Settings => AppAction::Navigate(Route::Settings),
            Self::AddFolder => AppAction::AddMusicFolder,
            Self::Rescan => AppAction::RescanLibrary,
            Self::NewPlaylist => AppAction::OpenDialog(crate::route::Dialog::NewPlaylist),
            Self::Back => AppAction::Back,
            Self::NowPlaying => AppAction::ToggleOverlay(crate::route::Overlay::NowPlaying),
            Self::Queue => AppAction::ToggleOverlay(crate::route::Overlay::Queue),
            Self::Lyrics => AppAction::ToggleOverlay(crate::route::Overlay::Lyrics),
            Self::Equaliser => AppAction::OpenDialog(crate::route::Dialog::Equaliser),
            Self::SleepTimer => AppAction::OpenDialog(crate::route::Dialog::SleepTimer),
            Self::CloseTopmost if text_focus => return None,
            Self::CloseTopmost => AppAction::CloseTopmost,
            Self::RemoveRow if text_focus => return None,
            Self::RemoveRow => AppAction::RemoveAt {
                index: focus_index?,
            },
            Self::ContextMenu if text_focus => return None,
            Self::ContextMenu => AppAction::OpenMenu(crate::route::PopupMenu::QueueRow {
                index: focus_index?,
            }),
            Self::MoveUp | Self::MoveDown if text_focus => return None,
            Self::MoveUp => {
                let index = focus_index?;
                AppAction::Move {
                    from: index,
                    to: index.saturating_sub(1),
                }
            }
            Self::MoveDown => {
                let index = focus_index?;
                AppAction::Move {
                    from: index,
                    to: index + 1,
                }
            }
            Self::ZoomIn => AppAction::ZoomIn,
            Self::ZoomOut => AppAction::ZoomOut,
            Self::ZoomReset => AppAction::ZoomReset,
            Self::FullScreen => AppAction::ToggleFullScreen,
            Self::CloseWindow => AppAction::CloseWindow,
            Self::Quit => AppAction::Quit,
        };
        Some(action)
    }

    /// Menu accelerators deliver the same key first on some platforms. Skip the egui copy so one
    /// key press does not run the command twice.
    fn menu_equivalent(self) -> Option<MenuAction> {
        match self {
            Self::PlayPause => Some(MenuAction::PlayPause),
            Self::Next => Some(MenuAction::Next),
            Self::Previous => Some(MenuAction::Previous),
            Self::SeekForward => Some(MenuAction::SeekForward),
            Self::SeekBack => Some(MenuAction::SeekBack),
            Self::VolumeUp => Some(MenuAction::VolumeUp),
            Self::VolumeDown => Some(MenuAction::VolumeDown),
            Self::Mute => Some(MenuAction::ToggleMute),
            Self::Shuffle => Some(MenuAction::ToggleShuffle),
            Self::Repeat => Some(MenuAction::StepRepeat),
            Self::Like => Some(MenuAction::ToggleLike),
            Self::Home => Some(MenuAction::Home),
            Self::Search => Some(MenuAction::Search),
            Self::Library => Some(MenuAction::Library),
            Self::Find => Some(MenuAction::Find),
            Self::Settings => Some(MenuAction::Settings),
            Self::AddFolder => Some(MenuAction::AddMusicFolder),
            Self::Rescan => Some(MenuAction::RescanLibrary),
            Self::NewPlaylist => Some(MenuAction::NewPlaylist),
            Self::NowPlaying => Some(MenuAction::NowPlaying),
            Self::Queue => Some(MenuAction::UpNext),
            Self::Lyrics => Some(MenuAction::Lyrics),
            Self::Equaliser => Some(MenuAction::Equaliser),
            Self::SleepTimer => Some(MenuAction::SleepTimer),
            Self::ZoomIn => Some(MenuAction::ZoomIn),
            Self::ZoomOut => Some(MenuAction::ZoomOut),
            Self::ZoomReset => Some(MenuAction::ActualSize),
            Self::FullScreen => Some(MenuAction::ToggleFullScreen),
            Self::CloseWindow => Some(MenuAction::CloseWindow),
            Self::Quit => Some(MenuAction::Quit),
            _ => None,
        }
    }
}

/// Which layer owns the keyboard this frame. A dialog traps every key, a menu keeps arrows and
/// Escape, an overlay keeps playback commands, and the page sees everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyLayer {
    Page,
    Overlay,
    Menu,
    Dialog,
}

impl Command {
    fn allowed_in(self, layer: KeyLayer) -> bool {
        match layer {
            KeyLayer::Page => true,
            // Escape is read by the frame while an overlay is open; a second close here would
            // dismiss two layers at once.
            KeyLayer::Overlay => !matches!(
                self,
                Self::CloseTopmost
                    | Self::Back
                    | Self::Home
                    | Self::Search
                    | Self::Library
                    | Self::Find
                    | Self::Settings
                    | Self::AddFolder
                    | Self::Rescan
                    | Self::NewPlaylist
                    | Self::RemoveRow
                    | Self::MoveUp
                    | Self::MoveDown
                    | Self::ContextMenu
            ),
            KeyLayer::Menu => matches!(self, Self::CloseTopmost),
            KeyLayer::Dialog => false,
        }
    }
}

/// Reads this frame's key events and queues the matching actions.
pub fn handle_input(
    ctx: &egui::Context,
    actions: &mut Vec<AppAction>,
    menu_actions: &[MenuAction],
    text_focus: bool,
    current_key: Option<&str>,
    focus_index: Option<usize>,
    layer: KeyLayer,
) {
    let events = ctx.input(|input| input.events.clone());
    for event in events {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        if let Some(shortcut) = SHORTCUTS
            .iter()
            .find(|item| item.key == key && item.modifiers.matches_exact(modifiers))
            .filter(|shortcut| shortcut.command.allowed_in(layer))
        {
            if shortcut
                .command
                .menu_equivalent()
                .is_some_and(|menu| menu_actions.contains(&menu))
            {
                continue;
            }
            if let Some(action) = shortcut
                .command
                .action(text_focus, current_key, focus_index)
            {
                actions.push(action);
            }
        }
    }
}

/// Maps a menu command to the repeat mode the player uses.
pub fn menu_repeat(mode: MenuRepeatMode) -> RepeatMode {
    match mode {
        MenuRepeatMode::Off => RepeatMode::Off,
        MenuRepeatMode::All => RepeatMode::All,
        MenuRepeatMode::One => RepeatMode::One,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_binding_is_duplicated() {
        let mut seen = HashSet::new();
        for shortcut in SHORTCUTS {
            assert!(
                seen.insert((shortcut.modifiers, shortcut.key)),
                "duplicate binding {:?} {:?}",
                shortcut.modifiers,
                shortcut.key
            );
        }
    }

    #[test]
    fn the_documented_bindings_are_present() {
        let has = |modifiers, key| {
            SHORTCUTS
                .iter()
                .any(|item| item.modifiers == modifiers && item.key == key)
        };
        assert!(has(NONE, Key::Space));
        assert!(has(COMMAND, Key::ArrowRight));
        assert!(has(SHIFT_COMMAND, Key::ArrowLeft));
        assert!(has(ALT_COMMAND, Key::ArrowDown));
        assert!(has(COMMAND, Key::OpenBracket));
        assert!(has(SHIFT_COMMAND, Key::P));
        assert!(has(SHIFT_COMMAND, Key::U));
        assert!(has(SHIFT_COMMAND, Key::L));
        assert!(has(NONE, Key::Escape));
        assert!(has(CTRL_COMMAND, Key::F));
        assert!(has(COMMAND, Key::Q));
    }

    #[test]
    fn text_fields_keep_space_and_escape() {
        assert_eq!(Command::PlayPause.action(true, None, None), None);
        assert_eq!(Command::CloseTopmost.action(true, None, None), None);
        assert_eq!(
            Command::Next.action(true, None, None),
            Some(AppAction::Next)
        );
    }

    #[test]
    fn row_commands_need_a_focused_row() {
        assert_eq!(Command::RemoveRow.action(false, None, None), None);
        assert_eq!(
            Command::MoveUp.action(false, None, Some(3)),
            Some(AppAction::Move { from: 3, to: 2 })
        );
    }
}
