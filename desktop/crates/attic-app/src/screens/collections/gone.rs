//! The missing-collection state, shared by all six pages.

use attic_kit::{AppBarSurface, ButtonOpts, ButtonSize, ButtonVariant};
use egui::{Align, Ui};

use crate::model::collections::{GoneKind, GoneState};

/// What a missing collection's screen reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoneIntent {
    /// Leave the screen.
    Back,
}

/// The glyph a kind of missing collection had when it was in the library.
fn symbol(kind: GoneKind) -> attic_kit::Symbol {
    match kind {
        GoneKind::Album => attic_kit::Symbol::Album,
        GoneKind::Artist => attic_kit::Symbol::Person,
        GoneKind::Playlist => attic_kit::Symbol::QueueMusic,
    }
}

/// Draw a missing album, artist, playlist or genre in place of the collection frame.
pub fn gone(ui: &mut Ui, state: &GoneState, back: bool) -> Vec<GoneIntent> {
    gone_with(ui, state, back, symbol(state.kind))
}

/// The same state with an explicit glyph: a genre's model has no [`GoneKind`] of its own.
pub(crate) fn gone_with(
    ui: &mut Ui,
    state: &GoneState,
    back: bool,
    glyph: attic_kit::Symbol,
) -> Vec<GoneIntent> {
    let colors = attic_kit::scheme(ui);
    let bar = attic_kit::detail_app_bar(ui, "", AppBarSurface::Plain, back, |_| {});
    let mut out = Vec::new();
    if bar.back {
        out.push(GoneIntent::Back);
    }
    let width = ui.available_width();
    ui.vertical_centered(|ui| {
        ui.set_width((width - 64.0).max(0.0));
        ui.add_space(120.0 - 8.0);
        let side = 112.0;
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(16),
            colors.surface_container_highest,
        );
        ui.put(
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(48.0)),
            egui::Label::new(attic_kit::symbol_job(
                glyph,
                48.0,
                false,
                colors.on_surface_variant,
            ))
            .selectable(false),
        );
        ui.add_space(24.0);
        attic_kit::text_aligned(
            ui,
            attic_kit::TextStyle::HeadlineSmallEmphasized,
            state.title,
            colors.on_surface,
            Align::Center,
            2,
        );
        ui.add_space(8.0);
        attic_kit::text_aligned(
            ui,
            attic_kit::TextStyle::BodyMedium,
            state.body,
            colors.on_surface_variant,
            Align::Center,
            2,
        );
        ui.add_space(24.0);
        if attic_kit::button(
            ui,
            state.back,
            ButtonOpts {
                variant: ButtonVariant::Tonal,
                size: ButtonSize::Small,
                leading: Some(attic_kit::Symbol::ArrowBack),
                leading_filled: false,
                ..ButtonOpts::default()
            },
        )
        .clicked()
        {
            out.push(GoneIntent::Back);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use egui::Pos2;

    use super::*;
    use crate::screens::{collections::test_support, shots};

    #[test]
    fn missing_collection_reports_back_from_the_button() {
        let state = test_support::gone_model();
        let mut harness =
            test_support::sink(egui::vec2(1280.0, 800.0), move |ui| gone(ui, &state, true));
        harness.run();
        assert!(test_support::seen(&harness).is_empty());
        test_support::click(&mut harness, Pos2::new(36.0, 32.0));
        assert!(test_support::seen(&harness).contains(&GoneIntent::Back));
    }

    #[test]
    fn missing_collection_screenshots() {
        let state = test_support::gone_model();
        match shots::shoot("a-missing-collection", 1280.0, 800.0, false, |ui| {
            let _ = gone(ui, &state, true);
        }) {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for missing-collection screenshots here: {message}"),
        }
    }
}
