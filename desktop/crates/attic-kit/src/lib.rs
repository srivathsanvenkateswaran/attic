//! The Expressive kit for egui, ported from the Android app's `ui/expressive/` kit: colour
//! (HCT, the scheme from cover art), type, shapes, symbols, the theme and the components. Screens
//! in `attic-app` draw only with this kit: they never write a colour, a font size, a radius, a
//! spacing or an animation curve that has a token here. Components take plain values and closures;
//! the kit never depends on `attic-core` or app state.

pub mod color;
pub mod components;
pub mod shapes;
pub mod symbols;
pub mod theme;
pub mod typography;
