//! Foundations every kit component draws with: the scheme in scope, type, symbols, spacing,
//! elevation, motion, state layers, focus, tooltips, scrollbars and anchored surfaces.
//!
//! The API is re-exported at the crate root, so a screen writes `attic_kit::text(…)`,
//! `attic_kit::symbol(…)`, `attic_kit::scheme(ui)` and so on.

pub mod elevation;
pub mod focus;
pub mod icon;
pub mod menu;
pub mod motion;
pub mod scheme_scope;
pub mod scroll;
pub mod spacing;
pub mod state;
pub mod text;
pub mod tooltip;

pub use elevation::{Elevation, elevation_shadows, paint_elevation};
pub use focus::{
    focus_event, focus_ring, focus_ring_egui, focus_ring_if_focused, focus_ring_inside,
    keyboard_focus, set_keyboard_focus, update_focus_mode,
};
pub use icon::{mark, mark_mesh, symbol, symbol_job, wordmark};
pub use menu::{
    Menu, MenuAnchor, MenuItem, MenuResponse, PopoverAnchor, PopoverResponse, close_menu,
    close_popover, context_menu, is_menu_open, is_popover_open, menu, menu_position,
    open_context_menu, open_menu, open_popover, popover, popover_position, title_strip,
};
pub use motion::{
    DEFAULT_EFFECTS, DEFAULT_SPATIAL, FAST_EFFECTS, FAST_SPATIAL, OVERLAY, SLOW_EFFECTS,
    SLOW_SPATIAL, Spring, animate, animate_alpha, animate_effects, animate_spatial, reduce_motion,
    set_reduce_motion, set_spring, spring, spring_value,
};
pub use scheme_scope::{
    app_scheme, cover_seed, from_art, from_art_with_id, scheme, scheme_ctx, scheme_is_dark,
    set_app_scheme, with_scheme,
};
pub use scroll::{
    HorizontalScrollOpts, HorizontalScrollOutput, MIN_THUMB, ScrollOpts, ScrollOutput,
    horizontal_scroll_area, paint_scrollbar, scroll_area, scroll_offset, scroll_to,
    scrollbar_thumb,
};
pub use spacing::space;
pub use state::{
    LayerShape, StateLayer, drop_target_outline, layout_box, layout_box_with_id, scrim, state_layer,
};
pub use text::{
    TextStyle, fit_text, measure_text, narrowing_text, narrowing_text_default, paint_text,
    secondary_text, selectable_text, text, text_aligned, text_colored, text_fits, text_job,
    text_max_lines, text_width,
};
pub use tooltip::{
    command_shortcut, platform_modifier, shortcut, shortcut_for, tooltip, tooltip_position,
    tooltip_visible,
};
