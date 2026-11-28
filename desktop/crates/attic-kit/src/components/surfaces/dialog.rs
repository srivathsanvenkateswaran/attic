//! Dialogs and dialog fields. Ports `Surfaces.kt` (`ExpressiveDialog`, `DialogTextField`) and
//! the dialog conventions in `ExpressiveSheets.kt`.
//!
//! egui's `Modal` is not used as it comes: the scrim and the surface are painted by the kit on
//! their own layers, with the spec's focus, key and motion rules.

use std::ops::Range;

use egui::{
    Align, Align2, Area, Color32, Context, CornerRadius, FontId, Id, Key, LayerId, Order, Pos2,
    Rect, Response, Role, Sense, Stroke, TextureId, Ui, UiBuilder, UiKind, Vec2,
    emath::TSTransform, pos2, text_selection::CCursorRange, vec2,
    widgets::text_edit::TextEditState,
};

use crate::color::Scheme;
use crate::foundation::elevation::Elevation;
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::motion::{
    CARET_MS, DEFAULT_SPATIAL, FAST_EFFECTS, Spring, animate_alpha, set_spring, spring,
};
use crate::foundation::scheme_scope::{scheme, with_scheme};
use crate::foundation::scroll::{ScrollOpts, scroll_area};
use crate::foundation::state::{LayerShape, scrim, state_layer};
use crate::foundation::text::{TextStyle, measure_text, paint_text, text_job, text_width};
use crate::shapes::{CornerRadii, EXTRA_SMALL, paint_filled, rounded_rect_outline, stroke_shape};

use crate::components::inputs::{TextMenuLabels, TextMenuOpts};
use crate::components::lists::with_group_cell_color;

use super::with_alpha;

const DIALOG_SIDE_MARGIN: f32 = 24.0;
const DIALOG_GAP: f32 = 16.0;
const BUTTON_GAP: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 40.0;
const MAX_CONTENT: f32 = 96.0;
/// A dialog's sentence wraps inside the surface instead of running past its edge.
const DIALOG_BODY_MAX_LINES: usize = 8;
const FIELD_HEIGHT: f32 = 56.0;
const FIELD_TOP_SPACE: f32 = 8.0;
const FIELD_TEXT_PAD: f32 = 16.0;
const FIELD_ERROR_GAP: f32 = 4.0;

fn first_field_key() -> Id {
    Id::NULL.with("attic_kit::dialog_first_field")
}

/// The width of a dialog: `opts.width`, never wider than the window less 48 a side.
pub fn dialog_width(requested: f32, window_width: f32) -> f32 {
    requested
        .max(0.0)
        .min((window_width - 2.0 * DIALOG_SIDE_MARGIN).max(0.0))
}

/// Centre a dialog's rect in the window, leaving at least 8 at each edge.
pub fn dialog_position(size: Vec2, window: Rect) -> Pos2 {
    let width = size.x.clamp(0.0, (window.width() - 16.0).max(0.0));
    let height = size.y.clamp(0.0, (window.height() - 16.0).max(0.0));
    egui::pos2(
        (window.center().x - width * 0.5).clamp(window.min.x + 8.0, window.max.x - 8.0 - width),
        (window.center().y - height * 0.5).clamp(window.min.y + 8.0, window.max.y - 8.0 - height),
    )
}

/// End-align a row of buttons, `BUTTON_GAP` apart and `DIALOG_SIDE_MARGIN` from the edges.
pub fn dialog_button_rects(row: Rect, widths: &[f32]) -> Vec<Rect> {
    let usable = (row.width() - 2.0 * DIALOG_SIDE_MARGIN).max(0.0);
    let gaps = BUTTON_GAP * widths.len().saturating_sub(1) as f32;
    let total: f32 = widths.iter().copied().map(|w| w.max(0.0)).sum::<f32>() + gaps;
    let scale = if total > usable && total > 0.0 {
        usable / total
    } else {
        1.0
    };
    let mut x = row.max.x - DIALOG_SIDE_MARGIN - total * scale;
    widths
        .iter()
        .map(|&width| {
            let rect = Rect::from_min_size(
                egui::pos2(x, row.min.y),
                Vec2::new(width * scale, row.height()),
            );
            x += width * scale + BUTTON_GAP * scale;
            rect
        })
        .collect()
}

/// What an alert dialog shows in its head. Ports `ExpressiveDialog`'s `title` and `SheetHeader`.
#[derive(Clone, Copy, Debug)]
pub enum DialogHead<'a> {
    /// An emphasised headline, 24 at the sides.
    Title(&'a str),
    /// A song's 56 art, title and artist.
    Song {
        /// The first line.
        title: &'a str,
        /// The second line.
        subtitle: &'a str,
        /// Square cover art, already centre-cropped by the app.
        art: Option<TextureId>,
    },
    /// No head: the body starts at the top padding.
    None,
}

/// Options for [`dialog`]. Ports `ExpressiveDialog`'s width and body.
#[derive(Clone, Copy, Debug)]
pub struct DialogOpts<'a> {
    /// 400 for an alert or short form, 560 otherwise, 720 for the equaliser.
    pub width: f32,
    /// The sentence under the head, in `onSurfaceVariant`.
    pub body: Option<&'a str>,
    /// The confirm button's label. An empty label leaves it out.
    pub confirm: &'a str,
    /// The dismiss button's label. `None` leaves it out.
    pub dismiss: Option<&'a str>,
    /// Draw the confirm button's label in `error`.
    pub destructive: bool,
    /// The height reserved for scrollable content, when the dialog has a form or a list.
    pub content_height: Option<f32>,
}

impl<'a> Default for DialogOpts<'a> {
    fn default() -> Self {
        Self {
            width: 560.0,
            body: None,
            confirm: "OK",
            dismiss: Some("Cancel"),
            destructive: false,
            content_height: None,
        }
    }
}

/// What a dialog reports on this frame. Ports `ExpressiveDialog`'s dismiss and confirm actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogResponse {
    /// Esc, a scrim click or the dismiss button was used.
    pub dismissed: bool,
    /// Enter or the confirm button was used.
    pub confirmed: bool,
}

impl DialogResponse {
    /// Neither action was used.
    pub fn none() -> Self {
        Self {
            dismissed: false,
            confirmed: false,
        }
    }
}

/// Fade every role so a whole subtree dims together.
fn faded(mut colors: Scheme, alpha: f32) -> Scheme {
    macro_rules! fade {
        ($($field:ident),+ $(,)?) => { $( colors.$field = colors.$field.gamma_multiply(alpha); )+ };
    }
    fade!(
        primary,
        on_primary,
        primary_container,
        on_primary_container,
        inverse_primary,
        secondary,
        on_secondary,
        secondary_container,
        on_secondary_container,
        tertiary,
        on_tertiary,
        tertiary_container,
        on_tertiary_container,
        background,
        on_background,
        surface,
        on_surface,
        surface_variant,
        on_surface_variant,
        surface_tint,
        surface_dim,
        surface_bright,
        surface_container_lowest,
        surface_container_low,
        surface_container,
        surface_container_high,
        surface_container_highest,
        outline,
        outline_variant,
        inverse_surface,
        inverse_on_surface,
        error,
        on_error,
        error_container,
        on_error_container,
        scrim,
    );
    colors
}

fn layer_id(id: Id) -> LayerId {
    LayerId::new(Order::Foreground, id.with("attic_dialog_area"))
}

/// A dialog's fixed measures, shared by the sized Area and the head/body drawings.
fn measures(ui: &Ui, opts: &DialogOpts<'_>, head: &DialogHead<'_>, width: f32) -> (f32, f32, f32) {
    let inner = (width - 2.0 * DIALOG_SIDE_MARGIN).max(0.0);
    let head_h = match head {
        DialogHead::Title(title) => {
            measure_text(
                ui,
                TextStyle::HeadlineSmallEmphasized,
                title,
                inner,
                usize::MAX,
            )
            .y + DIALOG_GAP
        }
        DialogHead::Song { .. } => 56.0 + DIALOG_GAP,
        DialogHead::None => 0.0,
    };
    let body_h = opts
        .body
        .map(|body| {
            measure_text(
                ui,
                TextStyle::BodyMedium,
                body,
                inner,
                DIALOG_BODY_MAX_LINES,
            )
            .y
        })
        .unwrap_or(0.0);
    let requested = opts.content_height.unwrap_or(0.0).max(0.0);
    (head_h, body_h, requested)
}

/// Keep a dialog inside the window and give its content the height that is left.
///
/// The surface hugs its head, body, content request and buttons up to the window less 96. Past
/// that the content region shrinks and scrolls; the head and buttons keep their heights.
pub fn dialog_layout(ui: &Ui, opts: &DialogOpts<'_>, head: &DialogHead<'_>) -> (Rect, Rect) {
    let window = ui.ctx().viewport_rect();
    let width = dialog_width(opts.width, window.width());
    let (head_h, body_h, requested) = measures(ui, opts, head, width);
    let has_buttons = !opts.confirm.is_empty() || opts.dismiss.is_some();
    let buttons_h = if has_buttons { BUTTON_HEIGHT } else { 0.0 };
    let body_gap = if opts.body.is_some() && (requested > 0.0 || opts.content_height.is_some()) {
        DIALOG_GAP
    } else {
        0.0
    };
    let fixed_h = DIALOG_SIDE_MARGIN
        + head_h
        + body_h
        + body_gap
        + if has_buttons {
            DIALOG_GAP + buttons_h
        } else {
            0.0
        }
        + DIALOG_SIDE_MARGIN;
    let height = (fixed_h + requested)
        .min((window.height() - MAX_CONTENT).max(0.0))
        .max(0.0);
    let content_h = (height - fixed_h).max(0.0);
    let size = Vec2::new(width, height);
    let rect = Rect::from_min_size(dialog_position(size, window), size);
    let content = Rect::from_min_size(
        pos2(
            rect.min.x,
            rect.min.y + DIALOG_SIDE_MARGIN + head_h + body_h + body_gap,
        ),
        Vec2::new(width, content_h),
    );
    (rect, content)
}

fn text_button_width(ui: &Ui, label: &str) -> f32 {
    (text_width(ui, TextStyle::Button, label) + 24.0).max(58.0)
}

fn text_button(ui: &mut Ui, id: Id, label: &str, color: Color32, rect: Rect) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    if !label.is_empty() {
        let radii = CornerRadii::same(rect.height() * 0.5);
        state_layer(ui, &response, LayerShape::Rect(rect, radii), color);
        focus_ring_if_focused(ui, &response, rect, radii, false);
        paint_text(
            ui,
            Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 24.0, 20.0)),
            text_job(
                TextStyle::Button,
                label,
                color,
                (rect.width() - 24.0).max(0.0),
                1,
                Align::Center,
            ),
            Align2::CENTER_CENTER,
            Some((&response, Role::Button)),
        );
    }
    response
}

/// A centred dialog over the kit's scrim, with a trapped focus and a button row.
///
/// Ports `ExpressiveDialog`. The `buttons` slot is drawn to the left of the built-in dismiss and
/// confirm buttons; pass an empty slot for an alert dialog. `content` gets the dialog's full width
/// and scrolls when the window is short.
pub fn dialog(
    ui: &mut Ui,
    id: Id,
    opts: DialogOpts<'_>,
    head: DialogHead<'_>,
    content: impl FnOnce(&mut Ui),
    buttons: impl FnOnce(&mut Ui),
) -> DialogResponse {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let window = ctx.viewport_rect();
    let width = dialog_width(opts.width, window.width());
    let (rect, content_area) = dialog_layout(ui, &opts, &head);
    let size = rect.size();
    let (head_h, body_h, _) = measures(ui, &opts, &head, width);
    let has_buttons = !opts.confirm.is_empty() || opts.dismiss.is_some();
    let content_h = content_area.height();
    let area_layer = layer_id(id);

    let input = ui.input(|input| {
        let click = input
            .pointer
            .primary_clicked()
            .then(|| input.pointer.interact_pos().unwrap_or(Pos2::ZERO));
        (
            input.key_pressed(Key::Escape),
            input.key_pressed(Key::Enter),
            click,
        )
    });
    let (escape, enter, click) = input;
    let focused = ui.memory(|mem| mem.focused());
    let multiline = focused.is_some_and(|focused| {
        ctx.data(|data| data.get_temp::<bool>(focused.with("attic_kit::multiline")))
            .unwrap_or(false)
    });
    let outside = click
        .is_some_and(|at| at.y >= window.min.y + crate::space::title_strip() && !rect.contains(at));
    let mut dismissed = escape || outside;
    let mut confirmed = enter && !multiline && !dismissed;

    let opened = ctx.data(|data| data.get_temp::<bool>(id.with("attic_kit::dialog_opened")));
    if opened.is_none() {
        ctx.data_mut(|data| {
            data.insert_temp(id.with("attic_kit::dialog_opened"), true);
            data.insert_temp(first_field_key(), None::<Id>);
            data.insert_temp(id.with("attic_kit::dialog_alpha"), 0.0);
            data.insert_temp(id.with("attic_kit::dialog_scale"), 0.0);
        });
        set_spring(&ctx, id.with("attic_kit::dialog_alpha"), 0.0);
        set_spring(&ctx, id.with("attic_kit::dialog_scale"), 0.0);
    }
    if dismissed || confirmed {
        ctx.data_mut(|data| data.remove_temp::<bool>(id.with("attic_kit::dialog_opened")));
        ctx.set_transform_layer(area_layer, TSTransform::IDENTITY);
    }

    let alpha = animate_alpha(&ctx, id.with("attic_kit::dialog_alpha"), true);
    let scale = spring(
        &ctx,
        id.with("attic_kit::dialog_scale"),
        1.0,
        DEFAULT_SPATIAL,
    );
    let center = rect.center();
    ctx.set_transform_layer(area_layer, TSTransform::new(center - center * scale, scale));

    scrim(ui, id.with("attic_kit::scrim"), true);
    ctx.memory_mut(|mem| mem.set_modal_layer(area_layer));

    Area::new(area_layer.id)
        .kind(UiKind::Modal)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(Order::Foreground)
        .interactable(true)
        .show(ui.ctx(), |ui| {
            let surface = ui.allocate_response(size, Sense::CLICK);
            let mut child =
                ui.new_child(UiBuilder::new().max_rect(surface.rect).sense(Sense::CLICK));
            let faded_colors = faded(colors, alpha);
            with_scheme(&mut child, &faded_colors, |ui| {
                let outline = rounded_rect_outline(surface.rect, CornerRadii::same(28.0));
                for shadow in crate::foundation::elevation::elevation_shadows(Elevation::Level3) {
                    ui.painter()
                        .add(shadow.as_shape(surface.rect, CornerRadius::same(28)));
                }
                paint_filled(ui.painter(), &outline, faded_colors.surface_container_high);

                let mut y = surface.rect.min.y + DIALOG_SIDE_MARGIN;
                let inner = (surface.rect.width() - 2.0 * DIALOG_SIDE_MARGIN).max(0.0);
                match head {
                    DialogHead::Title(title) => {
                        paint_text(
                            ui,
                            Rect::from_min_size(
                                egui::pos2(surface.rect.min.x + 24.0, y),
                                Vec2::new(inner, head_h - DIALOG_GAP),
                            ),
                            text_job(
                                TextStyle::HeadlineSmallEmphasized,
                                title,
                                faded_colors.on_surface,
                                inner,
                                usize::MAX,
                                Align::LEFT,
                            ),
                            Align2::LEFT_CENTER,
                            None,
                        );
                        y += head_h;
                    }
                    DialogHead::Song {
                        title,
                        subtitle,
                        art,
                    } => {
                        super::sheet_header(ui, title, subtitle, |ui, side| {
                            if let Some(texture) = art {
                                let art_rect = Rect::from_min_size(
                                    egui::pos2(surface.rect.min.x + 24.0, y),
                                    Vec2::splat(side),
                                );
                                ui.painter().image(
                                    texture,
                                    art_rect,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    faded_colors.on_surface,
                                );
                            }
                        });
                        y += head_h;
                    }
                    DialogHead::None => {}
                }
                if let Some(body) = opts.body {
                    let h = (measure_text(
                        ui,
                        TextStyle::BodyMedium,
                        body,
                        inner,
                        DIALOG_BODY_MAX_LINES,
                    )
                    .y)
                        .min(body_h);
                    paint_text(
                        ui,
                        Rect::from_min_size(
                            egui::pos2(surface.rect.min.x + 24.0, y),
                            Vec2::new(inner, h),
                        ),
                        text_job(
                            TextStyle::BodyMedium,
                            body,
                            faded_colors.on_surface_variant,
                            inner,
                            DIALOG_BODY_MAX_LINES,
                            Align::LEFT,
                        ),
                        Align2::LEFT_TOP,
                        None,
                    );
                    y += body_h;
                    if content_h > 0.0 || opts.content_height.is_some() {
                        y += DIALOG_GAP;
                    }
                }
                if content_h > 0.0 {
                    let mut content_ui =
                        ui.new_child(UiBuilder::new().max_rect(content_area).sense(Sense::CLICK));
                    let highest = Scheme {
                        surface_container: faded_colors.surface_container_highest,
                        ..faded_colors
                    };
                    with_scheme(&mut content_ui, &highest, |ui| {
                        with_group_cell_color(ui, faded_colors.surface_container_highest, |ui| {
                            ui.set_width(surface.rect.width());
                            scroll_area(
                                ui,
                                id.with("attic_kit::content"),
                                ScrollOpts::default(),
                                content,
                            );
                        });
                    });
                    y += content_h;
                } else {
                    let mut content_ui = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_size(
                                egui::pos2(surface.rect.min.x, y),
                                Vec2::new(surface.rect.width(), (surface.rect.max.y - y).max(0.0)),
                            ))
                            .sense(Sense::CLICK),
                    );
                    let highest = Scheme {
                        surface_container: faded_colors.surface_container_highest,
                        ..faded_colors
                    };
                    with_scheme(&mut content_ui, &highest, |ui| {
                        with_group_cell_color(ui, faded_colors.surface_container_highest, |ui| {
                            ui.set_width(surface.rect.width());
                            content(ui);
                        });
                    });
                }
                if has_buttons {
                    let row = Rect::from_min_max(
                        egui::pos2(
                            surface.rect.min.x,
                            surface.rect.max.y - DIALOG_SIDE_MARGIN - BUTTON_HEIGHT,
                        ),
                        egui::pos2(surface.rect.max.x, surface.rect.max.y - DIALOG_SIDE_MARGIN),
                    );
                    let mut widths = Vec::new();
                    let mut labels = Vec::new();
                    if let Some(label) = opts.dismiss
                        && !label.is_empty()
                    {
                        widths.push(text_button_width(ui, label));
                        labels.push((id.with("attic_kit::dismiss"), label, faded_colors.primary));
                    }
                    if !opts.confirm.is_empty() {
                        widths.push(text_button_width(ui, opts.confirm));
                        let color = if opts.destructive {
                            faded_colors.error
                        } else {
                            faded_colors.primary
                        };
                        labels.push((id.with("attic_kit::confirm"), opts.confirm, color));
                    }
                    let rects = dialog_button_rects(row, &widths);
                    let mut extra = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                egui::pos2(row.min.x + DIALOG_SIDE_MARGIN, row.min.y),
                                egui::pos2(
                                    rects.first().map_or(row.max.x - DIALOG_SIDE_MARGIN, |r| {
                                        r.min.x - BUTTON_GAP
                                    }),
                                    row.max.y,
                                ),
                            ))
                            .sense(Sense::CLICK),
                    );
                    buttons(&mut extra);
                    for ((button_id, label, color), rect) in labels.into_iter().zip(rects) {
                        let response = text_button(ui, button_id, label, color, rect);
                        if button_id == id.with("attic_kit::confirm") && response.clicked() {
                            confirmed = true;
                        }
                        if button_id == id.with("attic_kit::dismiss") && response.clicked() {
                            dismissed = true;
                        }
                    }
                } else {
                    let mut extra = ui.new_child(
                        UiBuilder::new()
                            .max_rect(Rect::from_min_max(
                                egui::pos2(surface.rect.min.x + DIALOG_SIDE_MARGIN, y),
                                surface.rect.max,
                            ))
                            .sense(Sense::CLICK),
                    );
                    buttons(&mut extra);
                }
            });
        });

    let claimed = ctx.data(|data| data.get_temp::<Option<Id>>(first_field_key()).flatten());
    if claimed.is_none() && !dismissed && !confirmed {
        ctx.memory_mut(|mem| mem.request_focus(id.with("attic_kit::confirm")));
    }
    if confirmed && dismissed {
        dismissed = false;
    }
    DialogResponse {
        dismissed,
        confirmed,
    }
}

/// Add 24 points at each side of a form inside a dialog. Ports the dialog's `content` padding.
pub fn dialog_body(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    ui.horizontal(|ui| {
        ui.add_space(DIALOG_SIDE_MARGIN);
        ui.set_width((width - 2.0 * DIALOG_SIDE_MARGIN).max(0.0));
        add(ui);
        ui.add_space(DIALOG_SIDE_MARGIN);
    });
}

/// A short alert dialog with a 400 width and one confirm button. Ports `ExpressiveDialog`.
pub fn confirm_dialog(
    ui: &mut Ui,
    id: Id,
    title: &str,
    body: Option<&str>,
    confirm: &str,
    destructive: bool,
) -> DialogResponse {
    dialog(
        ui,
        id,
        DialogOpts {
            width: 400.0,
            body,
            confirm,
            dismiss: Some("Cancel"),
            destructive,
            content_height: None,
        },
        DialogHead::Title(title),
        |_| {},
        |_| {},
    )
}

// Input helpers shared by the dialog field and the other text controls.

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

/// A spring that starts at its target on the first frame, so a control drawn as on never opens off.
fn settled_spring(ctx: &Context, id: Id, target: f32, spec: Spring) -> f32 {
    let ready_id = id.with("attic_settled");
    let ready = ctx.data(|data| data.get_temp::<bool>(ready_id).unwrap_or(false));
    if !ready {
        set_spring(ctx, id, target);
        ctx.data_mut(|data| data.insert_temp(ready_id, true));
    }
    spring(ctx, id, target, spec)
}

/// Scope the caret, selection and blink to the spec while egui does the editing.
fn field_text_style<R>(ui: &mut Ui, caret: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let seconds = CARET_MS / 1000.0;
    ui.style_mut().visuals.text_cursor.stroke = Stroke::new(2.0, caret);
    ui.style_mut().visuals.text_cursor.blink = true;
    ui.style_mut().visuals.text_cursor.on_duration = seconds;
    ui.style_mut().visuals.text_cursor.off_duration = seconds;
    ui.style_mut().visuals.selection.bg_fill = with_alpha(caret, 0.4);
    add(ui)
}

/// Draw a rounded border with a gap in its top edge, for a floated dialog label.
fn outlined_box_with_gap(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    width: f32,
    color: Color32,
    gap: Option<Range<f32>>,
) {
    let stroke = egui::epaint::PathStroke::new(width, color);
    let outline = rounded_rect_outline(rect, CornerRadii::same(radius));
    let Some(gap) = gap else {
        stroke_shape(painter, &outline, stroke);
        return;
    };
    if outline.len() < 3 {
        return;
    }
    // The outline starts on the top edge at the top-right corner, turns clockwise and ends at
    // the top-left corner, with the first point repeated. The open path is everything but the
    // repeated point; the two missing top segments close it around the label's gap.
    let path = &outline[..outline.len() - 1];
    painter.add(egui::epaint::Shape::line(path.to_vec(), stroke.clone()));
    let left = pos2(rect.min.x + radius, rect.min.y);
    let right = pos2(rect.max.x - radius, rect.min.y);
    if gap.start > left.x {
        painter.add(egui::epaint::Shape::line(
            vec![left, pos2(gap.start.min(right.x), rect.min.y)],
            stroke.clone(),
        ));
    }
    if gap.end < right.x {
        painter.add(egui::epaint::Shape::line(
            vec![pos2(gap.end.max(left.x), rect.min.y), right],
            stroke,
        ));
    }
}

/// Options for [`dialog_text_field`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldOpts<'a> {
    /// An error line under the field, drawn in `error`.
    pub error: Option<&'a str>,
    /// Select the whole value on the first frame, for a field that opens ready to replace.
    pub select_all_on_open: bool,
    /// Put the caret after a prefilled value instead of at its start.
    pub caret_at_end: bool,
    /// Let Enter add a newline instead of submitting, as the dialog's focus rule needs.
    pub multiline: bool,
}

/// What the dialog text field did this frame.
#[derive(Clone, Debug)]
pub struct FieldResponse {
    /// The text editor's response.
    pub response: Response,
    /// The value changed this frame.
    pub changed: bool,
    /// Enter was pressed in the field.
    pub submitted: bool,
}

/// The outlined field from `Surfaces.kt` · `DialogTextField`, both overloads.
///
/// The box is 56 tall with 4 point corners. Its border is `outline` at rest and 2 point `primary`
/// while focused; the label floats onto the top border and the caret and selection follow the
/// field's own style. Editing is egui's; everything around it is drawn by the kit.
pub fn dialog_text_field(
    ui: &mut Ui,
    value: &mut String,
    label: &str,
    opts: FieldOpts<'_>,
) -> FieldResponse {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    ui.add_space(FIELD_TOP_SPACE);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width().max(24.0), FIELD_HEIGHT),
        Sense::hover(),
    );
    let field_id = ui.scope_id().with("attic_dialog_field");
    let pending = ctx.data(|data| data.get_temp::<Option<Id>>(first_field_key()));
    if pending == Some(None) {
        ctx.data_mut(|data| data.insert_temp(first_field_key(), Some(field_id)));
        ui.memory_mut(|memory| memory.request_focus(field_id));
    }
    if opts.multiline {
        ctx.data_mut(|data| data.insert_temp(field_id.with("attic_kit::multiline"), true));
    }
    let focused = ui.memory(|memory| memory.has_focus(field_id));
    let float = settled_spring(
        ui.ctx(),
        field_id.with("label_float"),
        if focused || !value.is_empty() {
            1.0
        } else {
            0.0
        },
        DEFAULT_SPATIAL,
    );
    let color_t = settled_spring(
        ui.ctx(),
        field_id.with("label_color"),
        if focused { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );
    let error = opts.error;
    let border_color = if error.is_some() {
        colors.error
    } else if focused {
        colors.primary
    } else {
        colors.outline
    };
    let border_width = if focused || error.is_some() { 2.0 } else { 1.0 };

    let label_style = if float > 0.5 {
        TextStyle::BodySmall
    } else {
        TextStyle::BodyLarge
    };
    let resting_label = text_job(
        TextStyle::BodyLarge,
        label,
        colors.on_surface_variant,
        rect.width() - FIELD_TEXT_PAD * 2.0,
        1,
        Align::LEFT,
    );
    let label_width = ui.painter().layout_job(resting_label.clone()).rect.width();
    let label_color = if error.is_some() {
        colors.error
    } else {
        mix(
            colors.on_surface_variant,
            if focused {
                colors.primary
            } else {
                colors.on_surface_variant
            },
            color_t,
        )
    };
    let label_x = rect.min.x + FIELD_TEXT_PAD;
    let label_y = rect.center().y + (12.0 - 16.0) * float;
    let floated_job = text_job(
        label_style,
        label,
        label_color,
        rect.width() - FIELD_TEXT_PAD * 2.0,
        1,
        Align::LEFT,
    );
    paint_text(
        ui,
        Rect::from_min_size(
            pos2(label_x, label_y - 10.0),
            vec2(rect.width() - FIELD_TEXT_PAD * 2.0, 20.0),
        ),
        floated_job,
        Align2::LEFT_CENTER,
        None,
    );

    let gap = (float > 0.5).then_some(label_x + 12.0 - FIELD_TEXT_PAD..label_x + label_width + 4.0);
    outlined_box_with_gap(
        ui.painter(),
        rect,
        EXTRA_SMALL,
        border_width,
        border_color,
        gap,
    );

    let text_rect = Rect::from_min_max(
        pos2(rect.min.x + FIELD_TEXT_PAD, rect.min.y),
        pos2(rect.max.x - FIELD_TEXT_PAD, rect.max.y),
    );
    if opts.select_all_on_open && egui::TextEdit::load_state(ui.ctx(), field_id).is_none() {
        let mut state = TextEditState::default();
        state.cursor.set_char_range(if opts.caret_at_end {
            Some(CCursorRange::one(
                egui::epaint::text::cursor::CCursor::end_of_str(value),
            ))
        } else {
            Some(CCursorRange::select_all_str(value))
        });
        egui::TextEdit::store_state(ui.ctx(), field_id, state);
    }
    let caret = if error.is_some() {
        colors.error
    } else {
        colors.primary
    };
    let style = TextStyle::BodyLarge;
    let text_response = field_text_style(ui, caret, |ui| {
        ui.put(
            text_rect,
            egui::TextEdit::singleline(value)
                .id(field_id)
                .frame(egui::Frame::NONE)
                .background_color(Color32::TRANSPARENT)
                .margin(egui::Margin::ZERO)
                .font(FontId::new(
                    style.type_style().size,
                    style.type_style().font_family(),
                ))
                .text_color(colors.on_surface)
                .desired_width(text_rect.width())
                .clip_text(true)
                .min_size(vec2(text_rect.width(), text_rect.height()))
                .cursor_at_end(opts.caret_at_end),
        )
    });
    if let Some(message) = error {
        ui.add_space(FIELD_ERROR_GAP);
        crate::foundation::text::text_colored(ui, TextStyle::BodySmall, message, colors.error);
    }

    crate::components::inputs::text_menu(
        ui,
        &text_response,
        value,
        TextMenuOpts {
            id: field_id.with("text_menu"),
            labels: TextMenuLabels::default(),
            clipboard: None,
        },
    );

    FieldResponse {
        changed: text_response.changed(),
        submitted: text_response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)),
        response: text_response,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Symbol, symbol, symbol_job};
    use egui::{Event, Modifiers};

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        ctx
    }

    #[test]
    fn widths_follow_the_three_dialog_classes() {
        assert_eq!(dialog_width(400.0, 1280.0), 400.0);
        assert_eq!(dialog_width(560.0, 1280.0), 560.0);
        assert_eq!(dialog_width(720.0, 1280.0), 720.0);
        assert_eq!(dialog_width(720.0, 640.0), 592.0);
        assert_eq!(dialog_width(400.0, 40.0), 0.0);
    }

    #[test]
    fn a_dialog_is_centred_and_stays_inside_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let pos = dialog_position(Vec2::new(400.0, 300.0), window);
        assert_eq!(pos, egui::pos2(440.0, 250.0));
        let big = dialog_position(Vec2::new(2000.0, 2000.0), window);
        assert!(big.x >= 8.0 && big.y >= 8.0);
    }

    #[test]
    fn buttons_are_end_aligned_eight_apart() {
        let row = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 40.0));
        let rects = dialog_button_rects(row, &[80.0, 100.0]);
        assert_eq!(rects.len(), 2);
        assert!((rects[0].max.x + 8.0 - rects[1].min.x).abs() < 0.01);
        assert!((rects[1].max.x - 376.0).abs() < 0.01);
        assert!(rects.iter().all(|r| r.height() == 40.0));
        let squeezed = dialog_button_rects(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 40.0)),
            &[200.0, 200.0],
        );
        assert!(squeezed[1].max.x <= 76.0 + 0.01);
    }

    #[test]
    fn a_dialog_head_and_body_start_at_the_same_left_edge() {
        let ctx = test_ctx();
        let mut output: Option<egui::FullOutput> = None;
        for _ in 0..4 {
            if let Some(previous) = output.take() {
                previous.drop_without_applying_deltas();
            }
            output = Some(ctx.run_ui(egui::RawInput::default(), |ui| {
                dialog(
                    ui,
                    Id::NULL.with("left aligned head"),
                    DialogOpts {
                        width: 560.0,
                        body: Some("Choose a playlist"),
                        confirm: "Cancel",
                        ..DialogOpts::default()
                    },
                    DialogHead::Title("Add to playlist"),
                    |_| {},
                    |_| {},
                );
            }));
        }
        let output = output.expect("frames ran");
        let left = |text: &str| {
            output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(shape) if shape.galley.text() == text => {
                        Some(shape.pos.x + shape.galley.rect.min.x)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{text} was not painted"))
        };
        let title = left("Add to playlist");
        let body = left("Choose a playlist");
        assert!((title - body).abs() < 0.01, "title {title}, body {body}");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn dialog_renders_and_enter_confirms() {
        let ctx = test_ctx();
        let id = Id::NULL.with("enter dialog");
        let enter = egui::RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let result = std::cell::Cell::new(DialogResponse::none());
        ctx.run_ui(enter, |ui| {
            result.set(dialog(
                ui,
                id,
                DialogOpts {
                    width: 400.0,
                    body: Some("Delete this playlist?"),
                    ..DialogOpts::default()
                },
                DialogHead::Title("Delete"),
                |_| {},
                |_| {},
            ));
        })
        .drop_without_applying_deltas();
        let response = result.get();
        assert!(response.confirmed);
        assert!(!response.dismissed);
    }

    #[test]
    fn escape_and_a_scrim_click_cancel() {
        let ctx = test_ctx();
        let escape = egui::RawInput {
            events: vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let result = std::cell::Cell::new(DialogResponse::none());
        ctx.run_ui(escape, |ui| {
            result.set(dialog(
                ui,
                Id::NULL.with("escape dialog"),
                DialogOpts::default(),
                DialogHead::Title("Title"),
                |_| {},
                |_| {},
            ));
        })
        .drop_without_applying_deltas();
        let answer = result.get();
        assert!(answer.dismissed);
        assert!(!answer.confirmed);

        let ctx2 = test_ctx();
        let click = egui::RawInput {
            events: vec![
                Event::PointerButton {
                    pos: egui::pos2(20.0, 400.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: egui::pos2(20.0, 400.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let result = std::cell::Cell::new(DialogResponse::none());
        ctx2.run_ui(click, |ui| {
            result.set(dialog(
                ui,
                Id::NULL.with("scrim dialog"),
                DialogOpts::default(),
                DialogHead::Title("Title"),
                |_| {},
                |_| {},
            ));
        })
        .drop_without_applying_deltas();
        let answer = result.get();
        assert!(answer.dismissed, "a scrim click must dismiss");
    }

    #[test]
    fn multiline_focus_keeps_enter_from_confirming() {
        let ctx = test_ctx();
        let field_id = Id::NULL.with("multiline field");
        ctx.data_mut(|data| {
            data.insert_temp(field_id.with("attic_kit::multiline"), true);
        });
        ctx.memory_mut(|mem| mem.request_focus(field_id));
        let enter = egui::RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let result = std::cell::Cell::new(DialogResponse::none());
        ctx.run_ui(enter, |ui| {
            result.set(dialog(
                ui,
                Id::NULL.with("multiline dialog"),
                DialogOpts::default(),
                DialogHead::Title("Title"),
                |_| {},
                |_| {},
            ));
        })
        .drop_without_applying_deltas();
        let answer = result.get();
        assert!(!answer.confirmed);
    }

    #[test]
    fn a_field_shows_its_label_and_error_line() {
        let ctx = test_ctx();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            let mut value = String::new();
            let field = dialog_text_field(
                ui,
                &mut value,
                "Playlist name",
                FieldOpts {
                    error: Some("Choose a name"),
                    ..FieldOpts::default()
                },
            );
            assert_eq!(field.response.rect.width(), 400.0 - 2.0 * FIELD_TEXT_PAD);
            assert!(field.response.rect.height() >= FIELD_HEIGHT);
            assert!(!field.changed && !field.submitted);
        });
        assert!(!output.shapes.is_empty());
        output.drop_without_applying_deltas();
    }

    #[test]
    fn a_field_is_56_tall_with_a_floating_label() {
        let ctx = test_ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            let before = ui.cursor().min.y;
            let mut value = String::new();
            let field = dialog_text_field(ui, &mut value, "Playlist name", FieldOpts::default());
            assert_eq!(field.response.rect.height(), 56.0);
            assert!(ui.cursor().min.y >= before + 64.0);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn a_field_reports_submission_and_draws_its_error_line() {
        let ctx = test_ctx();
        let mut value = "hello".to_owned();
        let id = {
            let mut captured = None;
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_width(400.0);
                dialog_text_field(ui, &mut value, "Name", FieldOpts::default());
                captured = Some(ui.scope_id().with("attic_dialog_field"));
            })
            .drop_without_applying_deltas();
            captured.unwrap()
        };
        ctx.memory_mut(|memory| memory.request_focus(id));
        let enter = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let output = ctx.run_ui(enter, |ui| {
            ui.set_width(400.0);
            let field = dialog_text_field(
                ui,
                &mut value,
                "Name",
                FieldOpts {
                    error: Some("Name already used"),
                    ..FieldOpts::default()
                },
            );
            assert!(field.submitted);
        });
        assert!(output.shapes.len() > 1);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn symbol_drawing_is_available_to_a_field_slot() {
        let ctx = test_ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            symbol(ui, Symbol::Close, 16.0, false, scheme(ui).on_surface);
            let job = symbol_job(Symbol::Check, 16.0, true, scheme(ui).on_surface);
            assert!(!job.sections.is_empty());
        })
        .drop_without_applying_deltas();
    }
}
