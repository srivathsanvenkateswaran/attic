//! The screens, drawn from their models with `attic-kit` only (desktop/DESIGN.md).
//!
//! Helpers and intents for screens other workstreams still polish are allowed until they land.
#![allow(dead_code)]
//!
//! Every screen is a pure view: `pub fn show(ui, &Model, &dyn Covers) -> Vec<Intent>`. It reads
//! its model (built in `crate::model`), draws with the kit, asks `Covers` for art, and returns
//! what the user did as its own `Intent` enum. It never calls a service. The shell turns each
//! intent into the app's actions and runs them after the frame. Keeping screens this way means a
//! screen can be built and tested without the services running.

pub mod collections;
pub mod dialogs;
pub mod equaliser;
pub mod first_run;
pub mod home;
pub mod library;
pub mod lyrics;
pub mod mini_player;
pub mod moods;
pub mod now_playing;
pub mod queue;
pub mod recap;
pub mod search;
pub mod settings;
#[cfg(test)]
pub mod shots;
pub mod song_menu;

use crate::services::library::CoverKey;

/// Where screens get cover art. The shell implements it over the library service's cover loader
/// and a texture cache; tests use a stub that returns `None` (the kit draws its no-art picture).
pub trait Covers {
    /// The texture for `key` at about `size_pt` logical points, or `None` while it loads or when
    /// the song has no art. Asking starts the load; it never blocks the frame.
    fn texture(&self, key: &CoverKey, size_pt: f32) -> Option<egui::TextureId>;
    /// The seed colour for cover-tinted surfaces (Palette's choice), once the cover has loaded.
    fn seed(&self, key: &CoverKey) -> Option<egui::Color32>;
}

/// A `Covers` that never has art, for tests and for screens drawn before the library loads.
pub struct NoCovers;

impl Covers for NoCovers {
    fn texture(&self, _key: &CoverKey, _size_pt: f32) -> Option<egui::TextureId> {
        None
    }
    fn seed(&self, _key: &CoverKey) -> Option<egui::Color32> {
        None
    }
}
