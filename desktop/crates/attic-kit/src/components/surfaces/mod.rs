//! Surfaces from DESIGN.md: sheet heads and rows, dialogs, snackbars, cards, empty states,
//! settings rows, progress and the layout helpers.
//!
//! The Android sources are `Surfaces.kt` (`ExpressiveSheet`, `ExpressiveDialog`,
//! `ExpressiveSnackbar`, `EmptyState`, `InfoCard`, `LyricLine`), `ExpressiveSheets.kt`
//! (`SheetSubtitle`), `ExpressiveStates.kt` (`ExpressiveLoading`), `ExpressiveSettings.kt`
//! (`SetIconRow`) and `ExpressiveLicences.kt` (`LargeTitlePage`, `LargeTitle`, `readablePadding`).

mod cards;
mod dialog;
mod layout;
mod progress;
mod settings;
mod snackbar;
mod states;

pub use cards::{
    EmptyPicture, LyricState, SheetRowOpts, empty_state, info_card, key_value, lyric_line,
    sheet_divider, sheet_header, sheet_row, sheet_subtitle, sheet_title,
};
pub use dialog::{
    DialogHead, DialogOpts, DialogResponse, FieldOpts, FieldResponse, confirm_dialog, dialog,
    dialog_body, dialog_text_field,
};
pub use layout::{
    bleed, column_group_items, cover_slot, fade_edges, readable_padding, row_columns, tile_columns,
    trim_top,
};
pub use progress::{circular_progress, circular_sweep, linear_progress, linear_progress_parts};
pub use settings::{
    RadioOpts, SetIcon, SetIconOpts, SwitchOpts, large_title, large_title_page, radio, radio_value,
    row_title, set_icon_row, set_note, set_note_status, set_radio_row, set_row, set_switch_row,
    settings_section, status, supporting_text, switch, switch_value,
};
pub use snackbar::{
    SnackbarPlacement, SnackbarState, push_snackbar, snackbar, snackbar_at, snackbar_duration,
    snackbar_position, snackbar_size, snackbar_visible,
};
pub use states::loading_state;

use egui::{Color32, Painter, Shape, Ui, Vec2, layers::ShapeIdx};

use crate::foundation::elevation::Elevation;
use crate::shapes::{CornerRadii, rounded_rect_outline};

/// Draw a rounded surface behind a slot whose height is only known after the slot has run.
///
/// A placeholder shape is added first, then replaced in place once the child UI reports how much
/// space it used. The result keeps the surface under the content without a second pass over a
/// `FnOnce` slot.
pub(super) fn dynamic_surface(
    ui: &mut Ui,
    width: f32,
    radii: CornerRadii,
    fill: Color32,
    elevation: Elevation,
    add: impl FnOnce(&mut Ui),
) -> egui::Rect {
    let start = ui.available_rect_before_wrap().min;
    let width = width.max(0.0);
    let index: ShapeIdx = ui.painter().add(Shape::Noop);
    ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
        ui.set_width(width);
        add(ui);
    });
    let end = ui.available_rect_before_wrap().min;
    let rect = egui::Rect::from_min_max(start, egui::pos2(start.x + width, end.y));
    let mut shapes = Vec::new();
    if elevation != Elevation::Level0 {
        for shadow in crate::foundation::elevation::elevation_shadows(elevation) {
            shapes.push(Shape::Rect(shadow.as_shape(rect, radii.to_egui())));
        }
    }
    shapes.push(Shape::rect_filled(rect, radii.to_egui(), fill));
    ui.painter().set(index, Shape::Vec(shapes));
    rect
}

/// Paint a rounded outline with the kit's corner radii and stroke.
pub(super) fn stroke_round(
    painter: &Painter,
    rect: egui::Rect,
    radii: CornerRadii,
    width: f32,
    color: Color32,
) {
    let outline = rounded_rect_outline(rect, radii);
    crate::shapes::stroke_shape(
        painter,
        &outline,
        egui::epaint::PathStroke::new(width, color),
    );
}

/// The alpha of a role at 32%, as the scrim uses it.
pub(super) fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * alpha.clamp(0.0, 1.0))
            .round()
            .clamp(0.0, 255.0) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_keeps_rgb_and_rounds_the_alpha() {
        assert_eq!(
            with_alpha(Color32::from_rgb(10, 20, 30), 0.5),
            Color32::from_rgba_unmultiplied(10, 20, 30, 128)
        );
        assert_eq!(with_alpha(Color32::from_rgb(1, 2, 3), -1.0).a(), 0);
        assert_eq!(with_alpha(Color32::from_rgb(1, 2, 3), 2.0).a(), 255);
    }
}
