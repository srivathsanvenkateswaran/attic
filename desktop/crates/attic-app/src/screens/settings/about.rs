//! The contents of the About viewport. The shell draws the title strip and the viewport itself;
//! this function paints the 360 × 420 page and reports which link was activated.

use egui::{Align, Align2, Color32, Rect, Role, Sense, Ui, Vec2, vec2};

use attic_core::strings;
use attic_kit::{TextStyle, paint_text};

use crate::model::settings::about::{AboutLink, AboutModel};
use crate::screens::Covers;

/// A click on one of the About window's four links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutIntent {
    OpenUrl(&'static str),
    OpenLicences,
}

/// Draws the About window's content. No scroll state and no services are involved.
pub fn show(ui: &mut Ui, model: &AboutModel, _covers: &dyn Covers) -> Vec<AboutIntent> {
    let colors = attic_kit::scheme(ui);
    let mut intents = Vec::new();
    ui.spacing_mut().item_spacing = Vec2::ZERO;

    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.add_space(((ui.available_width() - 64.0) / 2.0).max(0.0));
        attic_kit::mark(ui, 64.0, colors.primary);
    });
    ui.add_space(16.0);
    centered_text(
        ui,
        TextStyle::HeadlineMediumEmphasized,
        strings::APP_NAME,
        colors.on_surface,
        1,
    );
    ui.add_space(4.0);
    centered_text(
        ui,
        TextStyle::BodyMedium,
        model.version.clone(),
        colors.on_surface_variant,
        1,
    );
    ui.add_space(16.0);
    centered_text(
        ui,
        TextStyle::BodyMedium,
        model.description,
        colors.on_surface,
        3,
    );
    ui.add_space(12.0);
    centered_text(
        ui,
        TextStyle::BodySmall,
        model.licence,
        colors.on_surface_variant,
        2,
    );
    ui.add_space(16.0);

    for row in model.links.chunks(2) {
        let widths: Vec<f32> = row
            .iter()
            .map(|link| attic_kit::text_width(ui, TextStyle::LabelLarge, link.label))
            .collect();
        let total = widths.iter().sum::<f32>() + 16.0 * (row.len() + 1) as f32;
        ui.horizontal(|ui| {
            ui.set_row_height(32.0);
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            for link in row {
                ui.add_space(16.0);
                if link_click(ui, link) {
                    intents.push(if link.url.is_empty() {
                        AboutIntent::OpenLicences
                    } else {
                        AboutIntent::OpenUrl(link.url)
                    });
                }
            }
            ui.add_space(16.0);
        });
        ui.add_space(4.0);
    }
    intents
}

/// Text wrapped to at most 296 points and centred in the page.
fn centered_text(
    ui: &mut Ui,
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
    max_lines: usize,
) {
    let wrap = ui.available_width().min(296.0);
    let inset = ((ui.available_width() - wrap) / 2.0).max(0.0);
    let job = attic_kit::text_job(style, text, color, wrap, max_lines, Align::Center);
    let height = ui.painter().layout_job(job.clone()).rect.height();
    ui.horizontal(|ui| {
        ui.add_space(inset);
        let (rect, _) = ui.allocate_exact_size(vec2(wrap, height), Sense::hover());
        paint_text(ui, rect, job, Align2::CENTER_CENTER, None);
    });
}

/// A text link: `primary` and underlined on hover or focus, with a pointing-hand cursor.
fn link_click(ui: &mut Ui, link: &AboutLink) -> bool {
    let colors = attic_kit::scheme(ui);
    let width = attic_kit::text_width(ui, TextStyle::LabelLarge, link.label);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let mut job = attic_kit::text_job(
        TextStyle::LabelLarge,
        link.label,
        colors.primary,
        width + 1.0,
        1,
        Align::LEFT,
    );
    if response.hovered() || response.has_focus() {
        for section in &mut job.sections {
            section.format.underline = egui::Stroke::new(1.0, colors.primary);
        }
    }
    paint_text(
        ui,
        Rect::from_center_size(rect.center(), vec2(width, 20.0)),
        job,
        Align2::LEFT_CENTER,
        Some((&response, Role::Link)),
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
