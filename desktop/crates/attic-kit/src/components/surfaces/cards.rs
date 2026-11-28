//! Sheet heads, cards and empty states. Ports `Surfaces.kt` (`SheetHeader`, `SheetTitle`,
//! `SheetDivider`, `SheetRow`, `InfoCard`, `KeyValue`, `LyricLine`, `EmptyState`) and
//! `ExpressiveSheets.kt` (`SheetSubtitle`).

use std::sync::Arc;

use egui::epaint::text::Galley;
use egui::{Align, Align2, Color32, CornerRadius, Painter, Rect, Response, Sense, Ui, Vec2, pos2};

use crate::foundation::elevation::Elevation;
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::icon::mark;
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::{LayerShape, state_layer};
use crate::foundation::text::{TextStyle, paint_text, text_aligned, text_job, text_max_lines};
use crate::shapes::{CLOVER, CornerRadii, EXTRA_LARGE, paint_filled};
use crate::symbols::Symbol;

use super::dynamic_surface;

/// Paint a galley with its left edge at `x`, centred vertically on `center_y`.
/// `ui.put` centres its child inside the rect it is given, so labels use the painter instead.
fn paint_text_left(painter: &Painter, galley: Arc<Galley>, x: f32, center_y: f32) {
    let y = center_y - galley.rect.height() * 0.5 - galley.rect.min.y;
    painter.galley(pos2(x, y), galley, Color32::WHITE);
}

/// Options for [`sheet_row`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetRowOpts {
    /// Draw the glyph filled, for a selected transport-like row.
    pub filled: bool,
    /// The current choice in a picker: glyph and label in `primary`, heavier label.
    pub selected: bool,
    /// Set false for a row whose trailing control owns the interaction.
    pub clickable: bool,
}

impl Default for SheetRowOpts {
    fn default() -> Self {
        Self {
            filled: false,
            selected: false,
            clickable: true,
        }
    }
}

/// A line of lyrics on a card, or its state against playback. Ports `LyricState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricState {
    /// Already sung: `onSurfaceVariant`.
    Sung,
    /// The line being sung: `onSurface`.
    Current,
    /// A line to come: `outline`.
    Upcoming,
    /// Unsynced text: `onSurface`.
    Plain,
}

/// The picture above an empty state's title. Ports `EmptyState`'s `symbol`, `art` and `clover`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EmptyPicture {
    /// No picture and no gap.
    None,
    /// A glyph in the 112 point rounded square.
    Symbol(Symbol),
    /// The Attic mark in the square.
    Mark,
    /// The clover with a glyph in it, for the empty library.
    Clover(Symbol),
}

/// A dialog or sheet's song head: 56 art, 16, title over artist. Ports `SheetHeader`.
///
/// The `art` slot is given the side of the square to draw into.
pub fn sheet_header(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    art: impl FnOnce(&mut Ui, f32),
) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let start = ui.available_rect_before_wrap().min;
    let text_width = (width - 24.0 * 2.0 - 56.0 - 16.0).max(0.0);
    let title_h = crate::foundation::text::measure_text(
        ui,
        TextStyle::SheetHeaderTitle,
        title,
        text_width,
        1,
    )
    .y;
    let sub_h =
        crate::foundation::text::measure_text(ui, TextStyle::BodyMedium, subtitle, text_width, 1).y;
    let height = 56.0_f32.max(title_h + sub_h) + 12.0;
    let rect = Rect::from_min_size(start, Vec2::new(width, height));
    let response = ui.allocate_response(rect.size(), Sense::hover());

    let art_rect = Rect::from_min_size(egui::pos2(start.x + 24.0, start.y), Vec2::splat(56.0));
    let mut art_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(art_rect)
            .layout(*ui.layout()),
    );
    art(&mut art_ui, 56.0);

    let text_rect = Rect::from_min_size(
        egui::pos2(art_rect.max.x + 16.0, start.y),
        Vec2::new(text_width, height - 12.0),
    );
    let title_rect = Rect::from_min_size(
        pos2(text_rect.min.x, text_rect.min.y),
        Vec2::new(text_width, title_h),
    );
    paint_text_left(
        ui.painter(),
        ui.painter().layout_job(text_job(
            TextStyle::SheetHeaderTitle,
            title,
            colors.on_surface,
            text_width,
            1,
            Align::LEFT,
        )),
        title_rect.min.x,
        title_rect.center().y,
    );
    let sub_rect = Rect::from_min_size(
        pos2(text_rect.min.x, text_rect.min.y + title_h),
        Vec2::new(text_width, sub_h),
    );
    paint_text_left(
        ui.painter(),
        ui.painter().layout_job(text_job(
            TextStyle::BodyMedium,
            subtitle,
            colors.on_surface_variant,
            text_width,
            1,
            Align::LEFT,
        )),
        sub_rect.min.x,
        sub_rect.center().y,
    );
    response
}

/// A dialog's title when it is not about one song. Ports `SheetTitle`.
pub fn sheet_title(ui: &mut Ui, text: &str) -> Response {
    let color = scheme(ui).on_surface;
    ui.add_space(12.0);
    let response = ui.horizontal(|ui| {
        ui.add_space(24.0);
        text_aligned(
            ui,
            TextStyle::HeadlineSmallEmphasized,
            text,
            color,
            Align::LEFT,
            1,
        )
    });
    ui.add_space(12.0);
    response.inner
}

/// The line pulled up under a sheet title. Ports `ExpressiveSheets.kt` · `SheetSubtitle`.
pub fn sheet_subtitle(ui: &mut Ui, text: &str, max_lines: usize) -> Response {
    let color = scheme(ui).on_surface_variant;
    // The subtitle sits 10 closer to the title than the title's own 12 point lower padding.
    ui.add_space(-10.0);
    let response = ui.horizontal(|ui| {
        ui.add_space(24.0);
        text_max_lines(ui, TextStyle::BodyMedium, text, color, max_lines.max(1))
    });
    ui.add_space(16.0);
    response.inner
}

/// The 1 point rule between a sheet's head and its rows. Ports `SheetDivider`.
pub fn sheet_divider(ui: &mut Ui) {
    let rect = ui
        .allocate_response(Vec2::new(ui.available_width(), 17.0), Sense::hover())
        .rect;
    let line = Rect::from_min_max(
        egui::pos2(rect.min.x + 24.0, rect.center().y),
        egui::pos2(rect.max.x - 24.0, rect.center().y),
    );
    ui.painter()
        .rect_filled(line, 0.0, scheme(ui).outline_variant);
}

/// A 56 point action or choice row with a leading glyph. Ports `SheetRow`.
pub fn sheet_row(ui: &mut Ui, symbol: Symbol, label: &str, opts: SheetRowOpts) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let sense = if opts.clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_response(Vec2::new(width, 56.0), sense);
    let rect = response.rect;
    if opts.clickable {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    }
    let tint = if opts.selected {
        colors.primary
    } else {
        colors.on_surface_variant
    };
    let label_color = if opts.selected {
        colors.primary
    } else {
        colors.on_surface
    };
    if opts.clickable {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(rect, CornerRadii::same(0.0)),
            label_color,
        );
    }
    focus_ring_if_focused(ui, &response, rect, CornerRadii::same(0.0), true);

    let glyph_rect = Rect::from_center_size(
        egui::pos2(rect.min.x + 24.0 + 12.0, rect.center().y),
        Vec2::splat(24.0),
    );
    paint_text(
        ui,
        glyph_rect,
        crate::foundation::icon::symbol_job(symbol, 24.0, opts.filled || opts.selected, tint),
        Align2::CENTER_CENTER,
        None,
    );
    let text_x = rect.min.x + 24.0 + 24.0 + 16.0;
    let text_width = (rect.max.x - 24.0 - text_x).max(0.0);
    let galley = ui.painter().layout_job(text_job(
        if opts.selected {
            TextStyle::PlayLabel
        } else {
            TextStyle::BodyLarge
        },
        label,
        label_color,
        text_width,
        1,
        Align::LEFT,
    ));
    paint_text_left(ui.painter(), galley.clone(), text_x, rect.center().y);
    if galley.elided {
        crate::foundation::tooltip::tooltip(&response, label, None);
    }
    response
}

/// A surface with 28 point corners and 20 padding, with an optional small heading. Ports `InfoCard`.
pub fn info_card(
    ui: &mut Ui,
    title: Option<&str>,
    symbol: Option<Symbol>,
    content: impl FnOnce(&mut Ui),
) {
    let colors = scheme(ui);
    let width = ui.available_width();
    let fill = colors.surface_container;
    dynamic_surface(
        ui,
        width,
        CornerRadii::same(EXTRA_LARGE),
        fill,
        Elevation::Level0,
        |ui| {
            ui.add_space(20.0);
            if let Some(title) = title {
                ui.horizontal(|ui| {
                    if let Some(glyph) = symbol {
                        crate::foundation::icon::symbol(
                            ui,
                            glyph,
                            20.0,
                            false,
                            colors.on_surface_variant,
                        );
                        ui.add_space(8.0);
                    }
                    text_aligned(
                        ui,
                        TextStyle::Button,
                        title,
                        colors.on_surface_variant,
                        Align::LEFT,
                        1,
                    );
                });
                ui.add_space(14.0);
            }
            content(ui);
            ui.add_space(20.0);
        },
    );
}

/// A label over its value. Ports `KeyValue`.
pub fn key_value(ui: &mut Ui, label: &str, value: &str) {
    let colors = scheme(ui);
    ui.add_space(8.0);
    text_max_lines(
        ui,
        TextStyle::LabelMedium,
        label,
        colors.on_surface_variant,
        usize::MAX,
    );
    text_max_lines(
        ui,
        TextStyle::BodyLarge,
        value,
        colors.on_surface,
        usize::MAX,
    );
    ui.add_space(8.0);
}

/// One line of lyrics, coloured by its state. Ports `LyricLine`.
pub fn lyric_line(
    ui: &mut Ui,
    text: &str,
    state: LyricState,
    large: bool,
    max_lines: Option<usize>,
) -> Response {
    let colors = scheme(ui);
    let color = match state {
        LyricState::Sung => colors.on_surface_variant,
        LyricState::Current | LyricState::Plain => colors.on_surface,
        LyricState::Upcoming => colors.outline,
    };
    let style = if large {
        TextStyle::LyricLarge
    } else {
        TextStyle::TitleLargeEmphasized
    };
    let response = text_max_lines(
        ui,
        style,
        text,
        color,
        max_lines.unwrap_or(usize::MAX).max(1),
    );
    ui.add_space(if large { 16.0 } else { 10.0 });
    response
}

/// A centred empty state: picture, title, body and an optional action. Ports `EmptyState`.
pub fn empty_state(
    ui: &mut Ui,
    title: &str,
    body: Option<&str>,
    picture: EmptyPicture,
    action: Option<impl FnOnce(&mut Ui)>,
) {
    let colors = scheme(ui);
    let width = ui.available_width();
    ui.add_space(48.0);
    ui.horizontal(|ui| {
        ui.add_space(32.0);
        ui.vertical_centered(|ui| {
            ui.set_width((width - 64.0).max(0.0));
            if picture != EmptyPicture::None {
                let side = if matches!(picture, EmptyPicture::Clover(_)) {
                    128.0
                } else {
                    112.0
                };
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                match picture {
                    EmptyPicture::Symbol(glyph) => {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(36),
                            colors.secondary_container,
                        );
                        paint_text(
                            ui,
                            Rect::from_center_size(rect.center(), Vec2::splat(48.0)),
                            crate::foundation::icon::symbol_job(
                                glyph,
                                48.0,
                                false,
                                colors.on_secondary_container,
                            ),
                            Align2::CENTER_CENTER,
                            None,
                        );
                    }
                    EmptyPicture::Mark => {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(36),
                            colors.secondary_container,
                        );
                        let mut mark_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        mark(&mut mark_ui, 56.0, colors.on_secondary_container);
                    }
                    EmptyPicture::Clover(glyph) => {
                        let outline = CLOVER.outline(rect, 0.0);
                        paint_filled(ui.painter(), &outline, colors.secondary_container);
                        paint_text(
                            ui,
                            Rect::from_center_size(rect.center(), Vec2::splat(48.0)),
                            crate::foundation::icon::symbol_job(
                                glyph,
                                48.0,
                                false,
                                colors.on_secondary_container,
                            ),
                            Align2::CENTER_CENTER,
                            None,
                        );
                    }
                    EmptyPicture::None => {}
                }
                ui.add_space(24.0);
            }
            text_aligned(
                ui,
                TextStyle::HeadlineSmallEmphasized,
                title,
                colors.on_surface,
                Align::Center,
                usize::MAX,
            );
            if let Some(body) = body {
                ui.add_space(8.0);
                text_aligned(
                    ui,
                    TextStyle::BodyMedium,
                    body,
                    colors.on_surface_variant,
                    Align::Center,
                    usize::MAX,
                );
            }
            if let Some(action) = action {
                ui.add_space(24.0);
                action(ui);
            }
        });
        ui.add_space(32.0);
    });
    ui.add_space(48.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(add: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        ctx.run_ui(egui::RawInput::default(), add)
            .drop_without_applying_deltas();
    }

    #[test]
    fn a_sheet_row_is_56_tall_and_aligns_its_glyph() {
        frame(|ui| {
            ui.set_width(400.0);
            let response = sheet_row(
                ui,
                Symbol::Check,
                "Add to playlist",
                SheetRowOpts::default(),
            );
            assert_eq!(response.rect.height(), 56.0);
            assert_eq!(response.rect.width(), 400.0);
            assert_eq!(response.rect.min.x + 24.0 + 12.0, 36.0);
        });
    }

    #[test]
    fn empty_picture_none_has_no_prelude() {
        let none = EmptyPicture::None;
        assert_ne!(none, EmptyPicture::Symbol(Symbol::MusicNote));
    }

    #[test]
    fn dividers_have_their_24_point_insets() {
        frame(|ui| {
            ui.set_width(400.0);
            let before = ui.cursor().min.y;
            sheet_divider(ui);
            assert!(ui.cursor().min.y - before >= 17.0);
            assert_eq!(scheme(ui).outline_variant.a(), 255);
        });
    }

    fn text_shapes(shapes: &[egui::epaint::Shape], text: &str) -> Vec<egui::epaint::TextShape> {
        let mut found = Vec::new();
        for shape in shapes {
            match shape {
                egui::epaint::Shape::Vec(nested) => found.extend(text_shapes(nested, text)),
                egui::epaint::Shape::Text(shape) if shape.galley.job.text == text => {
                    found.push(shape.clone());
                }
                _ => {}
            }
        }
        found
    }

    fn drawn_shapes(mut add: impl FnMut(&mut Ui)) -> Vec<egui::epaint::Shape> {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let output = ctx.run_ui(egui::RawInput::default(), |ui| add(ui));
        let shapes = output
            .shapes
            .iter()
            .map(|clipped| clipped.shape.clone())
            .collect();
        output.drop_without_applying_deltas();
        shapes
    }

    #[test]
    fn sheet_row_label_starts_after_the_glyph() {
        let label = "Add to playlist";
        let shapes = drawn_shapes(|ui| {
            ui.set_width(400.0);
            sheet_row(ui, Symbol::Check, label, SheetRowOpts::default());
        });
        let painted = text_shapes(&shapes, label);
        assert_eq!(painted.len(), 1);
        assert!(
            (painted[0].pos.x - (24.0 + 24.0 + 16.0)).abs() < 0.01,
            "the label starts after the icon column, at {}",
            painted[0].pos.x
        );
    }

    #[test]
    fn a_long_sheet_row_label_is_cut_before_the_end_padding() {
        let label = "Remove this song from the playlist and stop playing it";
        let shapes = drawn_shapes(|ui| {
            ui.set_width(280.0);
            sheet_row(ui, Symbol::Check, label, SheetRowOpts::default());
        });
        let painted = text_shapes(&shapes, label);
        assert_eq!(painted.len(), 1);
        assert!(painted[0].galley.elided);
        assert!(painted[0].pos.x + painted[0].galley.rect.width() <= 280.0 - 24.0 + 0.01);
    }

    #[test]
    fn sheet_header_title_starts_after_the_art() {
        let shapes = drawn_shapes(|ui| {
            ui.set_width(400.0);
            sheet_header(ui, "Paper Lanterns", "Mira Okafor", |_, _| {});
        });
        let title = text_shapes(&shapes, "Paper Lanterns");
        assert_eq!(title.len(), 1);
        assert!(
            (title[0].pos.x - (24.0 + 56.0 + 16.0)).abs() < 0.01,
            "the title starts after the art, at {}",
            title[0].pos.x
        );
    }
}
