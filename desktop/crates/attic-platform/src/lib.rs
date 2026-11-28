//! The operating system's side: the system Now Playing panel and media keys, the menu-bar mini
//! player, the application menu, native folder pickers, the per-OS data folders, mains power and
//! background-thread priority. macOS first; Windows and Linux through the same crates (souvlaki
//! uses SMTC and MPRIS there).

pub mod clipboard;
pub mod dialogs;
#[cfg(target_os = "linux")]
pub mod linux_tray;
pub mod media_controls;
pub mod menus;
pub mod open_files;
pub mod paths;
pub mod power;
pub mod reveal;
pub mod thread_priority;
pub mod tray;
