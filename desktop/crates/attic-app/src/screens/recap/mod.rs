//! Recap, Recap story and Recap cards (desktop/DESIGN.md, Screens).
//!
//! The page and the story are pure views: each takes a model and a `Covers` and returns its own
//! intent enum. The cards are drawn by one function into a 9:16 rect, so the story, the thumbnails,
//! the deck and the share image all use the same drawing.

mod cards;
mod page;
mod story;

// The shell will call these once it wires the Recap screens; keeping them at the module root
// gives it one path to import from.
#[allow(unused_imports)]
pub use cards::{card_painter, card_seed, draw_card, draw_dial};
#[allow(unused_imports)]
pub use page::{RecapIntent, show};
#[allow(unused_imports)]
pub use story::{StoryIntent, StoryViewState, show_story};
