//! The operating system's side: the system Now Playing panel and media keys, the menu-bar mini
//! player, the application menu, native folder pickers and the per-OS data folders. macOS first;
//! Windows and Linux through the same crates (souvlaki uses SMTC and MPRIS there).

pub mod dialogs;
pub mod media_controls;
pub mod menus;
pub mod paths;
pub mod tray;
