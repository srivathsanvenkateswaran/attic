//! The Expressive kit for egui, ported from the Android app's `ui/expressive/` kit: colour
//! (HCT, the scheme from cover art), type, shapes, symbols, the theme and the components. Screens
//! in `attic-app` draw only with this kit: they never write a colour, a font size, a radius, a
//! spacing or an animation curve that has a token here. Components take plain values and closures;
//! the kit never depends on `attic-core` or app state.
//!
//! Foundations are re-exported here so callers write `attic_kit::text(…)`, `attic_kit::symbol(…)`
//! and `attic_kit::scheme(ui)` without naming a module.

pub mod color;
pub mod components;
pub mod foundation;
pub mod shapes;
pub mod symbols;
pub mod theme;
pub mod typography;

pub use color::{Hct, Scheme, contrast_ratio, seed_from_pixels};
pub use components::{
    buttons::*, covers::*, inputs::*, lists::*, navigation::*, play_controls::*, surfaces::*,
    tiles::*,
};
pub use foundation::*;
pub use shapes::CornerRadii;
pub use symbols::Symbol;
pub use theme::{VisualColors, install, set_scheme};
pub use typography::{RecapStyle, TYPE_SCALE, TypeStyle, recap_text};
