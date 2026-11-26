//! Long-lived services shared by every screen, ported from the Android app's repositories and
//! playback service. Each runs its slow work off the UI thread; a screen's model reads them, and a
//! screen never calls them directly (desktop/DESIGN.md, Rules).

pub mod analysis;
pub mod backup;
pub mod equaliser;
pub mod genres;
pub mod home;
pub mod library;
pub mod lyrics;
pub mod player;
pub mod radio;
pub mod recap;
pub mod user_data;
