//! Dialogs and dialog fields. Ports `Surfaces.kt` (`ExpressiveDialog`, `DialogTextField`) and
//! the dialog conventions in `ExpressiveSheets.kt`.
//!
//! egui's `Modal` is not used as it comes: the scrim and the surface are painted by the kit on
//! their own layers, with the spec's focus, key and motion rules.

use egui::{
    Align, Area, Color32, CornerRadius, Event, Id, Key, LayerId, Order, Pos2, Rect, Response,
    Sense, TextureId, Ui, UiBuilder, UiKind, Vec2, emath::TSTransform,
};

use crate::color::Scheme;
use crate::foundation::elevation::Elevation;
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::motion::{CARET_MS, DEFAULT_SPATIAL, animate_alpha, set_spring, spring};
use crate::foundation::scheme_scope::{scheme, with_scheme};
use crate::foundation::scroll::{ScrollOpts, scroll_area};
use crate::foundation::state::{LayerShape, scrim, state_layer};
use crate::foundation::text::{TextStyle, measure_text, text_job, text_width};
use crate::shapes::{CornerRadii, EXTRA_SMALL, paint_filled, rounded_rect_outline};

use super::{stroke_round, with_alpha};

const DIALOG_SIDE_MARGIN: f32 = 24.0;
const DIALOG_GAP: f32 = 16.0;
const BUTTON_GAP: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 40.0;
const MAX_CONTENT: f32 = 96.0;
const FIELD_HEIGHT: f32 = 56.0;
const FIELD_RADIUS: f32 = EXTRA_SMALL;

fn first_field_key() -> Id {
    Id::NULL.with("attic_kit::dialog_first_field")
}

fn field_state(id: Id) -> Id {
    id.with("attic_kit::field_state")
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
        .map(|body| measure_text(ui, TextStyle::BodyMedium, body, inner, usize::MAX).y)
        .unwrap_or(0.0);
    let content_h = opts
        .content_height
        .unwrap_or(0.0)
        .max(0.0)
        .min((ui.ctx().viewport_rect().height() - MAX_CONTENT - 200.0).max(0.0));
    (head_h, body_h, content_h)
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
        ui.put(
            Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 24.0, 20.0)),
            egui::Label::new(text_job(
                TextStyle::Button,
                label,
                color,
                (rect.width() - 24.0).max(0.0),
                1,
                Align::Center,
            ))
            .selectable(false),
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
    let (head_h, body_h, content_h) = measures(ui, &opts, &head, width);
    let has_buttons = !opts.confirm.is_empty() || opts.dismiss.is_some();
    let buttons_h = if has_buttons { BUTTON_HEIGHT } else { 0.0 };
    let total_h = DIALOG_SIDE_MARGIN
        + head_h
        + body_h
        + (if opts.body.is_some() && (content_h > 0.0 || opts.content_height.is_some()) {
            DIALOG_GAP
        } else {
            0.0
        })
        + content_h
        + (if has_buttons {
            DIALOG_GAP + buttons_h + DIALOG_SIDE_MARGIN
        } else {
            DIALOG_SIDE_MARGIN
        });
    let height = total_h.min((window.height() - MAX_CONTENT).max(0.0));
    let size = Vec2::new(width, height);
    let pos = dialog_position(size, window);
    let rect = Rect::from_min_size(pos, size);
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
        .is_some_and(|at| at.y >= window.min.y + crate::space::TITLE_STRIP && !rect.contains(at));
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
                        ui.put(
                            Rect::from_min_size(
                                egui::pos2(surface.rect.min.x + 24.0, y),
                                Vec2::new(inner, head_h - DIALOG_GAP),
                            ),
                            egui::Label::new(text_job(
                                TextStyle::HeadlineSmallEmphasized,
                                title,
                                faded_colors.on_surface,
                                inner,
                                usize::MAX,
                                Align::LEFT,
                            ))
                            .selectable(false),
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
                    let h = (measure_text(ui, TextStyle::BodyMedium, body, inner, usize::MAX).y)
                        .min(body_h);
                    ui.put(
                        Rect::from_min_size(
                            egui::pos2(surface.rect.min.x + 24.0, y),
                            Vec2::new(inner, h),
                        ),
                        egui::Label::new(text_job(
                            TextStyle::BodyMedium,
                            body,
                            faded_colors.on_surface_variant,
                            inner,
                            usize::MAX,
                            Align::LEFT,
                        ))
                        .selectable(false),
                    );
                    y += body_h;
                    if content_h > 0.0 || opts.content_height.is_some() {
                        y += DIALOG_GAP;
                    }
                }
                if content_h > 0.0 {
                    let content_rect = Rect::from_min_size(
                        egui::pos2(surface.rect.min.x, y),
                        Vec2::new(surface.rect.width(), content_h),
                    );
                    let mut content_ui =
                        ui.new_child(UiBuilder::new().max_rect(content_rect).sense(Sense::CLICK));
                    let highest = Scheme {
                        surface_container: faded_colors.surface_container_highest,
                        ..faded_colors
                    };
                    with_scheme(&mut content_ui, &highest, |ui| {
                        ui.set_width(surface.rect.width());
                        scroll_area(
                            ui,
                            id.with("attic_kit::content"),
                            ScrollOpts::default(),
                            content,
                        );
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
                        ui.set_width(surface.rect.width());
                        content(ui);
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

/// Options for [`dialog_text_field`]. Ports both `DialogTextField` overloads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FieldOpts<'a> {
    /// The line under the field, drawn in `error` while set.
    pub error: Option<&'a str>,
    /// Select the whole value when the field first opens, for renaming.
    pub select_all_on_open: bool,
    /// Put the caret after a prefilled value when the field opens.
    pub caret_at_end: bool,
    /// Let Enter add a newline instead of submitting. Desktop addition for the dialog's focus rule.
    pub multiline: bool,
}

/// What a dialog text field reports on this frame. Ports `DialogTextField`'s done action.
#[derive(Clone, Debug)]
pub struct FieldResponse {
    /// The field's response; click it to take focus.
    pub response: Response,
    /// The value changed on this frame.
    pub changed: bool,
    /// Enter was pressed in a single-line field.
    pub submitted: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct FieldState {
    caret: usize,
    selection: Option<(usize, usize)>,
    opened: bool,
}

fn char_before(text: &str, at: usize) -> usize {
    text[..at]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

fn char_after(text: &str, at: usize) -> usize {
    text[at..]
        .char_indices()
        .nth(1)
        .map_or(text.len(), |(index, _)| at + index)
}

fn insert(text: &mut String, at: usize, value: &str) -> usize {
    let at = at.min(text.len());
    if !text.is_char_boundary(at) {
        return at;
    }
    text.insert_str(at, value);
    at + value.len()
}

fn remove_range(text: &mut String, from: usize, to: usize) -> usize {
    let from = from.min(text.len());
    let to = to.min(text.len()).max(from);
    if !text.is_char_boundary(from) || !text.is_char_boundary(to) {
        return from;
    }
    text.replace_range(from..to, "");
    from
}

/// An outlined, single-line dialog field with a floating label and an error line.
///
/// Ports `DialogTextField` (both overloads). The caller owns `value`; the caret and selection are
/// kept by the kit in egui's data map under the field's `Id`.
pub fn dialog_text_field(
    ui: &mut Ui,
    value: &mut String,
    label: &str,
    opts: FieldOpts<'_>,
) -> FieldResponse {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let id = ui.scope_id().with(("attic_kit::dialog_field", label));
    let width = ui.available_width();
    let error_h = opts
        .error
        .map(|error| {
            crate::foundation::text::measure_text(ui, TextStyle::BodySmall, error, width, 1).y + 4.0
        })
        .unwrap_or(0.0);
    ui.add_space(8.0);
    let rect = ui
        .allocate_response(Vec2::new(width, FIELD_HEIGHT + error_h), Sense::CLICK)
        .rect;
    let box_rect = Rect::from_min_size(rect.min, Vec2::new(width, FIELD_HEIGHT));
    let response = ui.interact(box_rect, id, Sense::click());
    if response.clicked() || response.has_focus() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    if response.clicked() {
        response.request_focus();
    }
    let mut state = ctx
        .data(|data| data.get_temp::<FieldState>(field_state(id)))
        .unwrap_or(FieldState {
            caret: if opts.caret_at_end { value.len() } else { 0 },
            selection: if opts.select_all_on_open {
                Some((0, value.len()))
            } else {
                None
            },
            opened: false,
        });
    let pending = ctx.data(|data| data.get_temp::<Option<Id>>(first_field_key()));
    if pending == Some(None) {
        ctx.data_mut(|data| data.insert_temp(first_field_key(), Some(id)));
        response.request_focus();
    }
    if !state.opened {
        state.opened = true;
        if opts.select_all_on_open {
            state.selection = Some((0, value.len()));
            state.caret = value.len();
        } else if opts.caret_at_end {
            state.caret = value.len();
            state.selection = None;
        }
    }
    if !response.has_focus() {
        state.selection = None;
    }

    text_menu(ui, value, &mut state);
    let mut changed = false;
    let mut submitted = false;
    if response.has_focus() {
        let events = ui.input(|input| input.events.clone());
        for event in events {
            match event {
                Event::Text(text) => {
                    if let Some((from, to)) = state.selection.take() {
                        state.caret = remove_range(value, from, to);
                    }
                    state.caret = insert(value, state.caret, &text);
                    changed = true;
                }
                Event::Paste(text) => {
                    if let Some((from, to)) = state.selection.take() {
                        state.caret = remove_range(value, from, to);
                    }
                    state.caret = insert(value, state.caret, &text);
                    changed = true;
                }
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Backspace => {
                        if let Some((from, to)) = state.selection.take() {
                            state.caret = remove_range(value, from, to);
                            changed = true;
                        } else if state.caret > 0 {
                            let previous = char_before(value, state.caret);
                            state.caret = remove_range(value, previous, state.caret);
                            changed = true;
                        }
                    }
                    Key::Delete => {
                        if let Some((from, to)) = state.selection.take() {
                            state.caret = remove_range(value, from, to);
                            changed = true;
                        } else if state.caret < value.len() {
                            let next = char_after(value, state.caret);
                            state.caret = remove_range(value, state.caret, next);
                            changed = true;
                        }
                    }
                    Key::ArrowLeft => {
                        if let Some((from, to)) = state.selection {
                            state.caret = from.min(to);
                            state.selection = None;
                        } else if state.caret > 0 {
                            state.caret = char_before(value, state.caret);
                        }
                    }
                    Key::ArrowRight => {
                        if let Some((from, to)) = state.selection {
                            state.caret = from.max(to);
                            state.selection = None;
                        } else if state.caret < value.len() {
                            state.caret = char_after(value, state.caret);
                        }
                    }
                    Key::Home => {
                        state.caret = 0;
                        state.selection = None;
                    }
                    Key::End => {
                        state.caret = value.len();
                        state.selection = None;
                    }
                    Key::Enter if !opts.multiline => submitted = true,
                    Key::Enter => {
                        state.caret = insert(value, state.caret, "\n");
                        changed = true;
                    }
                    Key::A if ui.input(|input| input.modifiers.command_only()) => {
                        state.selection = Some((0, value.len()));
                        state.caret = value.len();
                    }
                    _ => {}
                },
                Event::Copy => {
                    ctx.copy_text(value.clone());
                }
                Event::Cut => {
                    if let Some((from, to)) = state.selection {
                        ctx.copy_text(value[from..to].to_owned());
                        state.caret = remove_range(value, from, to);
                        state.selection = None;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
    }
    ctx.data_mut(|data| data.insert_temp(field_state(id), state.clone()));
    ctx.data_mut(|data| {
        data.insert_temp(id.with("attic_kit::multiline"), opts.multiline);
    });

    let focused = response.has_focus();
    let border = if opts.error.is_some() {
        colors.error
    } else if focused {
        colors.primary
    } else {
        colors.outline
    };
    let border_width = if focused { 2.0 } else { 1.0 };
    stroke_round(
        ui.painter(),
        box_rect.shrink(1.0),
        CornerRadii::same(FIELD_RADIUS),
        border_width,
        border,
    );
    let floating = focused || !value.is_empty();
    let label_width = text_width(ui, TextStyle::BodyLarge, label);
    let label_style = if focused {
        TextStyle::BodySmall
    } else {
        TextStyle::BodyLarge
    };
    if floating {
        let gap = Rect::from_min_max(
            egui::pos2(box_rect.min.x + 12.0, box_rect.min.y),
            egui::pos2(
                box_rect.min.x + 16.0 + label_width + 4.0,
                box_rect.min.y + 2.0,
            ),
        );
        ui.painter()
            .rect_filled(gap, 0.0, colors.surface_container_high);
        ui.put(
            Rect::from_min_size(
                egui::pos2(box_rect.min.x + 16.0, box_rect.min.y - 8.0),
                Vec2::new(label_width + 8.0, 16.0),
            ),
            egui::Label::new(text_job(
                label_style,
                label,
                if opts.error.is_some() {
                    colors.error
                } else if focused {
                    colors.primary
                } else {
                    colors.on_surface_variant
                },
                f32::INFINITY,
                1,
                Align::LEFT,
            ))
            .selectable(false),
        );
    } else {
        ui.put(
            Rect::from_min_size(
                egui::pos2(box_rect.min.x + 16.0, box_rect.center().y - 12.0),
                Vec2::new(label_width + 8.0, 24.0),
            ),
            egui::Label::new(text_job(
                label_style,
                label,
                colors.on_surface_variant,
                f32::INFINITY,
                1,
                Align::LEFT,
            ))
            .selectable(false),
        );
    }

    let text_x = box_rect.min.x + 16.0;
    let text_width = (box_rect.width() - 32.0).max(0.0);
    if let Some((from, to)) = state.selection {
        let lo = from.min(to).min(value.len());
        let hi = to.max(from).min(value.len());
        if lo < hi && value.is_char_boundary(lo) && value.is_char_boundary(hi) {
            let before =
                crate::foundation::text::text_width(ui, TextStyle::BodyLarge, &value[..lo]);
            let selected =
                crate::foundation::text::text_width(ui, TextStyle::BodyLarge, &value[lo..hi]);
            ui.painter().rect_filled(
                Rect::from_min_size(
                    egui::pos2(text_x + before, box_rect.min.y + 14.0),
                    Vec2::new(selected, 28.0),
                ),
                0.0,
                with_alpha(colors.primary, 0.4),
            );
        }
    }
    ui.put(
        Rect::from_min_size(
            egui::pos2(text_x, box_rect.center().y - 12.0),
            Vec2::new(text_width, 24.0),
        ),
        egui::Label::new(text_job(
            TextStyle::BodyLarge,
            value.as_str(),
            colors.on_surface,
            text_width,
            1,
            Align::LEFT,
        ))
        .selectable(false),
    );
    if focused {
        let blink = ((ui.input(|input| input.time * 1000.0) / f64::from(CARET_MS)) as u64)
            .is_multiple_of(2);
        if blink {
            let before = crate::foundation::text::text_width(
                ui,
                TextStyle::BodyLarge,
                &value[..state.caret.min(value.len())],
            );
            let x = text_x + before;
            ui.painter().rect_filled(
                Rect::from_min_size(egui::pos2(x, box_rect.min.y + 14.0), Vec2::new(2.0, 28.0)),
                0.0,
                if opts.error.is_some() {
                    colors.error
                } else {
                    colors.primary
                },
            );
        }
    }
    if let Some(error) = opts.error {
        ui.put(
            Rect::from_min_size(
                egui::pos2(box_rect.min.x + 16.0, box_rect.max.y + 4.0),
                Vec2::new((width - 32.0).max(0.0), error_h.max(0.0)),
            ),
            egui::Label::new(text_job(
                TextStyle::BodySmall,
                error,
                colors.error,
                (width - 32.0).max(0.0),
                1,
                Align::LEFT,
            ))
            .selectable(false),
        );
    }

    FieldResponse {
        response,
        changed,
        submitted,
    }
}

/// A secondary click's Cut, Copy, Paste and Select all menu. Ports the desktop text menu.
fn text_menu(ui: &mut Ui, value: &mut String, state: &mut FieldState) {
    let ctx = ui.ctx().clone();
    let at = ui.input(|input| {
        input
            .pointer
            .secondary_clicked()
            .then(|| input.pointer.interact_pos().unwrap_or(Pos2::ZERO))
    });
    let Some(at) = at else { return };
    let menu_id = ui.scope_id().with("attic_kit::text_menu");
    crate::foundation::menu::open_context_menu(&ctx, menu_id, at);
    let has_selection = state.selection.is_some();
    let pasted = ui.input(|input| {
        input
            .events
            .iter()
            .find_map(|event| match event {
                Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
            .unwrap_or_default()
    });
    crate::foundation::menu::context_menu(ui, menu_id, at, |menu| {
        if menu.item(crate::foundation::menu::MenuItem {
            symbol: None,
            label: "Cut",
            danger: false,
            checked: None,
            shortcut: Some("⌘X"),
            enabled: has_selection,
        }) && let Some((from, to)) = state.selection
        {
            ctx.copy_text(value[from..to].to_owned());
            state.caret = remove_range(value, from, to);
            state.selection = None;
        }
        if menu.item(crate::foundation::menu::MenuItem {
            symbol: None,
            label: "Copy",
            danger: false,
            checked: None,
            shortcut: Some("⌘C"),
            enabled: has_selection,
        }) && let Some((from, to)) = state.selection
        {
            ctx.copy_text(value[from..to].to_owned());
        }
        if menu.item(crate::foundation::menu::MenuItem {
            symbol: None,
            label: "Paste",
            danger: false,
            checked: None,
            shortcut: Some("⌘V"),
            enabled: !pasted.is_empty(),
        }) && !pasted.is_empty()
        {
            if let Some((from, to)) = state.selection.take() {
                state.caret = remove_range(value, from, to);
            }
            state.caret = insert(value, state.caret, &pasted);
        }
        menu.divider();
        if menu.item(crate::foundation::menu::MenuItem {
            symbol: None,
            label: "Select all",
            danger: false,
            checked: None,
            shortcut: Some("⌘A"),
            enabled: true,
        }) {
            state.selection = Some((0, value.len()));
            state.caret = value.len();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Symbol, symbol, symbol_job};
    use egui::Modifiers;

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
    fn text_editing_keeps_character_boundaries() {
        let mut value = "aé中".to_owned();
        let at = char_before(&value, value.len());
        assert_eq!(at, 3);
        let caret = insert(&mut value, at, "!");
        assert_eq!(value, "aé!中");
        assert_eq!(caret, 4);
        let caret = remove_range(&mut value, 1, 3);
        assert_eq!(value, "a!中");
        assert_eq!(caret, 1);
        assert_eq!(char_after("abc", 1), 2);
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
            assert_eq!(field.response.rect.width(), 400.0);
            assert!(field.response.rect.height() >= FIELD_HEIGHT);
            assert!(!field.changed && !field.submitted);
        });
        assert!(!output.shapes.is_empty());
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
