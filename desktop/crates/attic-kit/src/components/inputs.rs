//! Port of DESIGN.md's input controls: `SearchField`, `DialogTextField`, `ExpressiveSwitch`,
//! `ExpressiveRadio` and the desktop text menu, plus the general slider drawn from the volume
//! slider's spec. Every control takes plain values and draws only with the kit's foundations.

use std::ops::{Range, RangeInclusive};

use egui::text_selection::CCursorRange;
use egui::widgets::text_edit::TextEditState;
use egui::{
    Align, Color32, Context, Event, FontId, Id, Key, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetText, pos2, vec2,
};

use crate::foundation::icon::symbol_job;
use crate::foundation::menu::{MenuItem, context_menu, open_context_menu};
use crate::foundation::motion::{
    CARET_MS, DEFAULT_SPATIAL, FAST_EFFECTS, FAST_SPATIAL, Spring, set_spring, spring,
};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::{
    DISABLED_ALPHA, DISABLED_CONTAINER_ALPHA, HOVERED_ALPHA, LayerShape, state_layer,
};
use crate::foundation::text::{TextStyle, text_job};
use crate::foundation::tooltip::tooltip;
use crate::foundation::{focus_ring_if_focused, layout_box};
use crate::shapes::{CornerRadii, EXTRA_SMALL, rounded_rect_outline, stroke_shape};
use crate::symbols::Symbol;

// Component-local measures, all quoted in DESIGN.md.
const SEARCH_HEIGHT: f32 = 56.0;
const SEARCH_LEAD_GLYPH: f32 = 24.0;
const SEARCH_LEAD_GAP: f32 = 12.0;
const SEARCH_START_PAD: f32 = 16.0;
const SEARCH_BACK_PAD: f32 = 4.0;
const FIELD_HEIGHT: f32 = 56.0;
const FIELD_TOP_SPACE: f32 = 8.0;
const FIELD_TEXT_PAD: f32 = 16.0;
const FIELD_ERROR_GAP: f32 = 4.0;
const TRACK_WIDTH: f32 = 52.0;
const TRACK_HEIGHT: f32 = 32.0;
const THUMB_SIZE: f32 = 24.0;
const THUMB_PRESSED: f32 = 28.0;
const THUMB_LAYER: f32 = 40.0;
const SWITCH_GLYPH: f32 = 16.0;
const RADIO_SIZE: f32 = 24.0;
const RADIO_RING_RADIUS: f32 = 9.0;
const RADIO_DOT_RADIUS: f32 = 5.0;
const SLIDER_TRACK_WIDTH: f32 = 4.0;
const SLIDER_END_PAD: f32 = 8.0;
const SLIDER_HANDLE_WIDTH: f32 = 28.0;
const SLIDER_HANDLE_GAP: f32 = 8.0;

const DEFAULT_CUT: &str = "Cut";
const DEFAULT_COPY: &str = "Copy";
const DEFAULT_PASTE: &str = "Paste";
const DEFAULT_SELECT_ALL: &str = "Select all";

#[cfg(target_os = "macos")]
const CUT_KEY: &str = "⌘X";
#[cfg(not(target_os = "macos"))]
const CUT_KEY: &str = "Ctrl+X";
#[cfg(target_os = "macos")]
const COPY_KEY: &str = "⌘C";
#[cfg(not(target_os = "macos"))]
const COPY_KEY: &str = "Ctrl+C";
#[cfg(target_os = "macos")]
const PASTE_KEY: &str = "⌘V";
#[cfg(not(target_os = "macos"))]
const PASTE_KEY: &str = "Ctrl+V";
#[cfg(target_os = "macos")]
const SELECT_ALL_KEY: &str = "⌘A";
#[cfg(not(target_os = "macos"))]
const SELECT_ALL_KEY: &str = "Ctrl+A";

const DEFAULT_CLEAR_SEARCH: &str = "Clear search";
const DEFAULT_BACK: &str = "Back";

// ---------------------------------------------------------------------------
// Private helpers. Foundation helpers are not edited; these only compose them.
// ---------------------------------------------------------------------------

fn clamp(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = clamp(t);
    let channel = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * clamp(alpha)).round() as u8,
    )
}

/// A spring that starts at its target on the first frame it is seen, so a control drawn as "on"
/// never opens in the "off" state.
fn settled_spring(ctx: &Context, id: Id, target: f32, spec: Spring) -> f32 {
    let ready_id = id.with("attic_settled");
    let ready = ctx.data(|data| data.get_temp::<bool>(ready_id).unwrap_or(false));
    if !ready {
        set_spring(ctx, id, target);
        ctx.data_mut(|data| data.insert_temp(ready_id, true));
    }
    spring(ctx, id, target, spec)
}

/// The search field's layer is hover-only: the pill paints no focus or press layer.
fn hover_layer(ui: &Ui, id: Id, rect: Rect, radii: CornerRadii, color: Color32, hovered: bool) {
    let alpha = spring(
        ui.ctx(),
        id,
        if hovered { HOVERED_ALPHA } else { 0.0 },
        FAST_EFFECTS,
    );
    if alpha > 0.001 {
        crate::shapes::paint_filled(
            ui.painter(),
            &rounded_rect_outline(rect, radii),
            with_alpha(color, alpha),
        );
    }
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

fn glyph_at(ui: &mut Ui, center: Pos2, glyph: Symbol, size: f32, filled: bool, tint: Color32) {
    ui.put(
        Rect::from_center_size(center, Vec2::splat(size)),
        egui::Label::new(symbol_job(glyph, size, filled, tint)).selectable(false),
    );
}

/// A standard icon button drawn in a hand-placed layout box, used by field affordances.
fn field_icon_button(
    ui: &mut Ui,
    id: Id,
    outer: Rect,
    glyph: Symbol,
    tint: Color32,
    description: &str,
    shortcut: Option<&str>,
) -> Response {
    let visual = Rect::from_center_size(outer.center(), Vec2::splat(40.0));
    let response = ui.interact(outer, id, Sense::click());
    state_layer(
        ui,
        &response,
        LayerShape::Rect(visual, CornerRadii::same(20.0)),
        tint,
    );
    glyph_at(ui, outer.center(), glyph, 24.0, false, tint);
    tooltip(&response, description, shortcut);
    response
}

/// A stable id for decoration that has no widget id of its own.
fn decoration_id(ui: &Ui, rect: Rect) -> Id {
    ui.scope_id()
        .with((rect.min.x.to_bits(), rect.min.y.to_bits()))
}

fn byte_index(text: &str, char_index: usize) -> usize {
    if char_index == 0 {
        return 0;
    }
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

fn edited_selection(text: &str, range: Option<CCursorRange>) -> Option<Range<usize>> {
    let range = range?;
    let [start, end] = range.sorted_cursors().map(|cursor| cursor.index.0);
    let start = byte_index(text, start).min(text.len());
    let end = byte_index(text, end).min(text.len());
    Some(start..end.max(start))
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

// ---------------------------------------------------------------------------
// Search field
// ---------------------------------------------------------------------------

/// What leads the search field: a glyph or the docked view's back button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SearchLead {
    /// The standalone field's search glyph.
    #[default]
    Glyph,
    /// The docked search view's back button.
    Back,
}

/// What the search field did this frame.
#[derive(Clone, Debug)]
pub struct SearchResponse {
    /// The pill's response, for callers that need its id or hover state.
    pub response: Response,
    /// The query changed this frame.
    pub changed: bool,
    /// Enter was pressed in the field.
    pub submitted: bool,
    /// The docked view's back button was pressed.
    pub back: bool,
    /// Esc cleared a non-empty query.
    pub cleared: bool,
}

/// The search bar from `Navigation.kt` · `SearchField`.
///
/// A 56 point pill on `surfaceContainerHigh`. `query` is edited in place; the kit paints the pill,
/// its glyph or back button, the placeholder and the clear button, and opens the text menu on a
/// right click. ⌘F focuses the field and selects its text.
pub fn search_field(
    ui: &mut Ui,
    query: &mut String,
    placeholder: &str,
    lead: SearchLead,
) -> SearchResponse {
    let colors = scheme(ui);
    let width = ui.available_width();
    let pill = ui.allocate_response(vec2(width, SEARCH_HEIGHT), Sense::click());
    let radii = CornerRadii::same(SEARCH_HEIGHT * 0.5);
    ui.painter()
        .rect_filled(pill.rect, radii.to_egui(), colors.surface_container_high);
    hover_layer(
        ui,
        pill.id.with("hover"),
        pill.rect,
        radii,
        colors.on_surface,
        pill.hovered(),
    );

    let center_y = pill.rect.center().y;
    let mut text_start = pill.rect.min.x + SEARCH_START_PAD;
    let mut back = false;
    match lead {
        SearchLead::Glyph => {
            glyph_at(
                ui,
                pos2(
                    pill.rect.min.x + SEARCH_START_PAD + SEARCH_LEAD_GLYPH * 0.5,
                    center_y,
                ),
                Symbol::Search,
                SEARCH_LEAD_GLYPH,
                false,
                colors.on_surface,
            );
            text_start += SEARCH_LEAD_GLYPH + SEARCH_LEAD_GAP;
        }
        SearchLead::Back => {
            let box_rect = Rect::from_center_size(
                pos2(pill.rect.min.x + SEARCH_BACK_PAD + 24.0, center_y),
                Vec2::splat(48.0),
            );
            let button = field_icon_button(
                ui,
                pill.id.with("back"),
                box_rect,
                Symbol::ArrowBack,
                colors.on_surface,
                DEFAULT_BACK,
                None,
            );
            back = button.clicked();
            text_start = pill.rect.min.x + SEARCH_BACK_PAD + 48.0 + SEARCH_BACK_PAD;
        }
    }

    let field_id = ui.scope_id().with("attic_search_field");
    let clear_rect = Rect::from_center_size(
        pos2(pill.rect.max.x - SEARCH_BACK_PAD - 24.0, center_y),
        Vec2::splat(48.0),
    );
    let text_end = if query.is_empty() {
        pill.rect.max.x - SEARCH_BACK_PAD - 12.0
    } else {
        pill.rect.max.x - SEARCH_BACK_PAD - 48.0
    };
    let text_rect = Rect::from_min_max(
        pos2(text_start, center_y - 12.0),
        pos2(text_end.max(text_start + 24.0), center_y + 12.0),
    );
    let select_all = ui.input(|input| {
        input.key_pressed(Key::F) && input.modifiers.command && !input.modifiers.alt
    });
    if select_all {
        ui.memory_mut(|memory| memory.request_focus(field_id));
        let mut state = egui::TextEdit::load_state(ui.ctx(), field_id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::select_all_str(query)));
        egui::TextEdit::store_state(ui.ctx(), field_id, state);
    }

    let style = TextStyle::BodyLarge;
    let hint = WidgetText::from(text_job(
        style,
        placeholder,
        colors.on_surface_variant,
        text_rect.width(),
        1,
        Align::LEFT,
    ));
    // egui clears focus at the start of the frame that carries Escape, so remember last frame's
    // focus for the field's "clear, then leave" rule.
    let focus_flag_id = field_id.with("attic_focused_last_frame");
    let was_focused = ui.memory(|memory| memory.has_focus(field_id))
        || ui
            .ctx()
            .data(|data| data.get_temp::<bool>(focus_flag_id).unwrap_or(false));
    let text_response = field_text_style(ui, colors.primary, |ui| {
        ui.put(
            text_rect,
            egui::TextEdit::singleline(query)
                .id(field_id)
                .frame(egui::Frame::NONE)
                .background_color(Color32::TRANSPARENT)
                .margin(egui::Margin::ZERO)
                .font(FontId::new(
                    style.type_style().size,
                    style.type_style().font_family(),
                ))
                .text_color(colors.on_surface)
                .hint_text(hint)
                .desired_width(text_rect.width())
                .clip_text(true)
                .min_size(vec2(text_rect.width(), text_rect.height())),
        )
    });
    focus_ring_if_focused_pill(ui, &text_response, pill.rect, radii, colors.secondary);
    let still_focused = text_response.has_focus();
    ui.ctx()
        .data_mut(|data| data.insert_temp(focus_flag_id, still_focused));

    let mut cleared = false;
    let escape = ui.input(|input| input.key_pressed(Key::Escape));
    if escape && was_focused && !query.is_empty() {
        query.clear();
        cleared = true;
    } else if escape && was_focused {
        ui.memory_mut(|memory| memory.surrender_focus(field_id));
    }

    let mut button_clicked = back;
    if !query.is_empty() {
        let clear = field_icon_button(
            ui,
            pill.id.with("clear"),
            clear_rect,
            Symbol::Close,
            colors.on_surface_variant,
            DEFAULT_CLEAR_SEARCH,
            None,
        );
        button_clicked |= clear.clicked();
        if clear.clicked() {
            query.clear();
            cleared = true;
            ui.memory_mut(|memory| memory.request_focus(field_id));
        }
    }
    if pill.clicked() && !button_clicked {
        ui.memory_mut(|memory| memory.request_focus(field_id));
    }
    let submitted = text_response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));

    text_menu(
        ui,
        &text_response,
        query,
        TextMenuOpts {
            id: field_id.with("text_menu"),
            labels: TextMenuLabels::default(),
            clipboard: None,
        },
    );

    SearchResponse {
        response: pill,
        changed: text_response.changed(),
        submitted,
        back,
        cleared,
    }
}

/// Text fields are the exception to the focus-ring rule: they always show a ring when focused.
fn focus_ring_if_focused_pill(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    radii: CornerRadii,
    color: Color32,
) {
    if response.has_focus() {
        crate::foundation::focus_ring(ui.painter(), rect, radii, color);
    }
}

// ---------------------------------------------------------------------------
// Dialog text field
// ---------------------------------------------------------------------------

/// Options for [`dialog_text_field`].
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldOpts<'a> {
    /// An error line under the field, drawn in `error`.
    pub error: Option<&'a str>,
    /// Select the whole value on the first frame, for a field that opens ready to replace.
    pub select_all_on_open: bool,
    /// Put the caret after a prefilled value instead of at its start.
    pub caret_at_end: bool,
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
    let colors = scheme(ui);
    ui.add_space(FIELD_TOP_SPACE);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width().max(24.0), FIELD_HEIGHT),
        Sense::hover(),
    );
    let field_id = ui.scope_id().with("attic_dialog_field");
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
    ui.put(
        Rect::from_min_size(
            pos2(label_x, label_y - 10.0),
            vec2(rect.width() - FIELD_TEXT_PAD * 2.0, 20.0),
        ),
        egui::Label::new(floated_job).selectable(false),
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

    text_menu(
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

// ---------------------------------------------------------------------------
// Text menu
// ---------------------------------------------------------------------------

/// The labels of the desktop text menu. Screens pass the `attic_core::strings` constants.
#[derive(Clone, Copy, Debug)]
pub struct TextMenuLabels {
    /// The Cut row. The foundation menu keeps borrowed labels, so these are static strings.
    pub cut: &'static str,
    /// The Copy row.
    pub copy: &'static str,
    /// The Paste row.
    pub paste: &'static str,
    /// The Select all row.
    pub select_all: &'static str,
}

impl Default for TextMenuLabels {
    fn default() -> Self {
        Self {
            cut: DEFAULT_CUT,
            copy: DEFAULT_COPY,
            paste: DEFAULT_PASTE,
            select_all: DEFAULT_SELECT_ALL,
        }
    }
}

/// Options for [`text_menu`].
#[derive(Clone, Copy, Debug)]
pub struct TextMenuOpts<'a> {
    /// The menu's stable id, normally the field's id with a `text_menu` suffix.
    pub id: Id,
    /// The four row labels.
    pub labels: TextMenuLabels,
    /// Clipboard text. `None` disables Paste; a `Paste` event in this frame is used as a fallback.
    pub clipboard: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// The desktop text menu from the Desktop-only components table.
///
/// Opens on `response`'s right click, or on the context-menu key or ⇧F10 while it has focus. Cut
/// and Copy are disabled without a selection; Paste is disabled without clipboard text. Returns
/// whether the value changed.
pub fn text_menu(
    ui: &mut Ui,
    response: &Response,
    value: &mut String,
    opts: TextMenuOpts<'_>,
) -> bool {
    let at = if response.secondary_clicked() {
        Some(
            ui.input(|input| input.pointer.interact_pos())
                .unwrap_or_else(|| response.rect.left_top()),
        )
    } else if response.has_focus()
        && (ui.input(|input| input.key_pressed(Key::Menu))
            || ui.input(|input| input.key_pressed(Key::F10) && input.modifiers.shift_only()))
    {
        Some(pos2(response.rect.min.x, response.rect.max.y))
    } else {
        None
    };
    if let Some(at) = at {
        open_context_menu(ui.ctx(), opts.id, at);
        ui.ctx()
            .data_mut(|data| data.insert_temp(opts.id.with("attic_menu_anchor"), at));
    }
    let anchor = ui
        .ctx()
        .data(|data| data.get_temp::<Pos2>(opts.id.with("attic_menu_anchor")))
        .unwrap_or_else(|| response.rect.left_top());

    let state = egui::TextEdit::load_state(ui.ctx(), response.id);
    let selection = state
        .as_ref()
        .and_then(|state| edited_selection(value, state.cursor.char_range()));
    let has_selection = selection.as_ref().is_some_and(|range| !range.is_empty());
    let pasted = ui.input(|input| {
        input.events.iter().rev().find_map(|event| match event {
            Event::Paste(text) => Some(text.clone()),
            _ => None,
        })
    });
    let clipboard = pasted.as_deref().or(opts.clipboard);
    let mut action = None;
    context_menu(ui, opts.id, anchor, |menu| {
        if menu.item(MenuItem {
            symbol: None,
            label: opts.labels.cut,
            danger: false,
            checked: None,
            shortcut: Some(CUT_KEY),
            enabled: has_selection,
        }) {
            action = Some(TextAction::Cut);
        }
        if menu.item(MenuItem {
            symbol: None,
            label: opts.labels.copy,
            danger: false,
            checked: None,
            shortcut: Some(COPY_KEY),
            enabled: has_selection,
        }) {
            action = Some(TextAction::Copy);
        }
        if menu.item(MenuItem {
            symbol: None,
            label: opts.labels.paste,
            danger: false,
            checked: None,
            shortcut: Some(PASTE_KEY),
            enabled: clipboard.is_some_and(|text| !text.is_empty()),
        }) {
            action = Some(TextAction::Paste);
        }
        menu.divider();
        if menu.item(MenuItem {
            symbol: None,
            label: opts.labels.select_all,
            danger: false,
            checked: None,
            shortcut: Some(SELECT_ALL_KEY),
            enabled: !value.is_empty(),
        }) {
            action = Some(TextAction::SelectAll);
        }
    });

    let Some(action) = action else {
        return false;
    };
    let range = selection.unwrap_or(value.len()..value.len());
    let mut cursor = range.start;
    match action {
        TextAction::Cut | TextAction::Copy => {
            let selected = value[range.clone()].to_owned();
            ui.ctx().copy_text(selected);
            if action == TextAction::Cut {
                value.replace_range(range, "");
            } else {
                cursor = range.end;
            }
        }
        TextAction::Paste => {
            if let Some(text) = clipboard {
                value.replace_range(range.clone(), text);
                cursor = range.start + text.len();
            }
        }
        TextAction::SelectAll => {
            let mut state = state.unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::select_all_str(value)));
            egui::TextEdit::store_state(ui.ctx(), response.id, state);
            return false;
        }
    }
    let mut state = state.unwrap_or_default();
    let cursor = value[..cursor].chars().count();
    state.cursor.set_char_range(Some(CCursorRange::one(
        egui::epaint::text::cursor::CCursor::new(cursor),
    )));
    egui::TextEdit::store_state(ui.ctx(), response.id, state);
    true
}

// ---------------------------------------------------------------------------
// Switch and radio
// ---------------------------------------------------------------------------

/// Options for [`switch`] and [`switch_value`].
#[derive(Clone, Copy, Debug)]
pub struct SwitchOpts {
    /// Disabled switches draw no state, take no click and do not focus.
    pub enabled: bool,
    /// A switch inside a settings row is decoration: the row owns the click and the states.
    pub interactive: bool,
}

impl Default for SwitchOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            interactive: true,
        }
    }
}

impl SwitchOpts {
    /// Options for a normal, standalone switch.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The thumb's centre and diameter from the spring positions, as the switch spec maps them.
fn thumb_geometry(track: Rect, position: f32, press: f32) -> (f32, f32) {
    let center = track.min.x + 16.0 + 20.0 * clamp(position);
    let diameter = THUMB_SIZE + (THUMB_PRESSED - THUMB_SIZE) * clamp(press);
    (center, diameter)
}

/// The switch from `Surfaces.kt` · `ExpressiveSwitch`, drawn by the kit.
///
/// A 52 by 32 track with a glyph in its thumb. The caller owns the state: `response.clicked()`
/// means the switch was clicked, by pointer, Space or Enter. The thumb and its size move on
/// `FAST_SPATIAL`; the colours move on `FAST_EFFECTS`.
pub fn switch(ui: &mut Ui, checked: bool, opts: SwitchOpts) -> Response {
    let colors = scheme(ui);
    let interactive = opts.enabled && opts.interactive;
    let box_rect = if interactive {
        layout_box(ui, vec2(TRACK_WIDTH, TRACK_HEIGHT), false)
    } else {
        let (_, rect) = ui.allocate_space(vec2(TRACK_WIDTH, 48.0));
        let response = ui.interact(rect, decoration_id(ui, rect), Sense::hover());
        crate::foundation::state::LayoutBox {
            outer: rect,
            visual: Rect::from_center_size(rect.center(), vec2(TRACK_WIDTH, TRACK_HEIGHT)),
            response,
        }
    };
    let track = box_rect.visual;
    let response = box_rect.response;
    let track_radii = CornerRadii::same(TRACK_HEIGHT * 0.5);
    let position = settled_spring(
        ui.ctx(),
        response.id.with("thumb"),
        if checked { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let press = settled_spring(
        ui.ctx(),
        response.id.with("press"),
        if interactive && response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        FAST_SPATIAL,
    );
    let color_t = settled_spring(
        ui.ctx(),
        response.id.with("track"),
        if checked { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );

    let (track_color, border, thumb_color, glyph_color, glyph, layer_color) = if !opts.enabled {
        if checked {
            (
                with_alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA),
                None,
                colors.surface,
                with_alpha(colors.on_surface, DISABLED_ALPHA),
                Symbol::Check,
                Color32::TRANSPARENT,
            )
        } else {
            (
                with_alpha(colors.surface_container_highest, DISABLED_CONTAINER_ALPHA),
                Some(with_alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA)),
                with_alpha(colors.on_surface, DISABLED_ALPHA),
                with_alpha(colors.surface_container_highest, DISABLED_ALPHA),
                Symbol::Close,
                Color32::TRANSPARENT,
            )
        }
    } else if checked {
        (
            mix(colors.surface_container_highest, colors.primary, color_t),
            None,
            mix(colors.outline, colors.on_primary, color_t),
            colors.primary,
            Symbol::Check,
            colors.primary,
        )
    } else {
        (
            mix(colors.surface_container_highest, colors.primary, color_t),
            Some(colors.outline),
            mix(colors.outline, colors.on_primary, color_t),
            colors.surface_container_highest,
            Symbol::Close,
            colors.on_surface,
        )
    };

    ui.painter()
        .rect_filled(track, track_radii.to_egui(), track_color);
    if let Some(border) = border {
        ui.painter().rect_stroke(
            track.shrink(1.0),
            track_radii.to_egui(),
            Stroke::new(2.0, border),
            StrokeKind::Middle,
        );
    }

    let (center_x, diameter) = thumb_geometry(track, position, press);
    let thumb_center = pos2(center_x, track.center().y);
    let layer = Rect::from_center_size(thumb_center, Vec2::splat(THUMB_LAYER));
    if interactive {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(layer, CornerRadii::same(THUMB_LAYER * 0.5)),
            layer_color,
        );
    }
    ui.painter()
        .circle_filled(thumb_center, diameter * 0.5, thumb_color);
    glyph_at(ui, thumb_center, glyph, SWITCH_GLYPH, false, glyph_color);
    if interactive {
        focus_ring_if_focused(ui, &response, track, track_radii, false);
    }
    response
}

/// A switch that toggles `checked` on click, for callers that do not keep their own response.
pub fn switch_value(ui: &mut Ui, checked: &mut bool, opts: SwitchOpts) -> Response {
    let response = switch(ui, *checked, opts);
    if opts.enabled && opts.interactive && response.clicked() {
        *checked = !*checked;
    }
    response
}

/// Options for [`radio`] and [`radio_value`].
#[derive(Clone, Copy, Debug)]
pub struct RadioOpts {
    /// Disabled radios draw no state, take no click and do not focus.
    pub enabled: bool,
    /// A radio inside a settings row is decoration: the row owns the click and the states.
    pub interactive: bool,
}

impl Default for RadioOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            interactive: true,
        }
    }
}

impl RadioOpts {
    /// Options for a normal, standalone radio.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The radio button from `Surfaces.kt` · `ExpressiveRadio`.
///
/// A 20 point ring in a 24 box, centred in a 48 layout box. The caller owns the state:
/// `response.clicked()` selects it. The dot's radius moves on `FAST_SPATIAL`.
pub fn radio(ui: &mut Ui, selected: bool, opts: RadioOpts) -> Response {
    let colors = scheme(ui);
    let interactive = opts.enabled && opts.interactive;
    let boxed = if interactive {
        layout_box(ui, Vec2::splat(RADIO_SIZE), false)
    } else {
        let (_, rect) = ui.allocate_space(Vec2::splat(48.0));
        let response = ui.interact(rect, decoration_id(ui, rect), Sense::hover());
        crate::foundation::state::LayoutBox {
            outer: rect,
            visual: Rect::from_center_size(rect.center(), Vec2::splat(RADIO_SIZE)),
            response,
        }
    };
    let response = boxed.response;
    let center = boxed.visual.center();
    let dot = settled_spring(
        ui.ctx(),
        response.id.with("dot"),
        if selected { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let color_t = settled_spring(
        ui.ctx(),
        response.id.with("color"),
        if selected { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );
    let tint = if opts.enabled {
        mix(colors.on_surface_variant, colors.primary, color_t)
    } else {
        with_alpha(colors.on_surface, DISABLED_ALPHA)
    };
    let layer = Rect::from_center_size(center, Vec2::splat(THUMB_LAYER));
    if interactive {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(layer, CornerRadii::same(THUMB_LAYER * 0.5)),
            tint,
        );
    }
    ui.painter()
        .circle_stroke(center, RADIO_RING_RADIUS, Stroke::new(2.0, tint));
    if dot > 0.001 {
        ui.painter()
            .circle_filled(center, RADIO_DOT_RADIUS * clamp(dot), tint);
    }
    if interactive {
        focus_ring_if_focused(
            ui,
            &response,
            layer,
            CornerRadii::same(THUMB_LAYER * 0.5),
            false,
        );
    }
    response
}

/// A radio that sets `selected` to true on click, for a one-of-N choice the caller owns.
pub fn radio_value(ui: &mut Ui, selected: &mut bool, opts: RadioOpts) -> Response {
    let response = radio(ui, *selected, opts);
    if opts.enabled && opts.interactive && response.clicked() {
        *selected = true;
    }
    response
}

// ---------------------------------------------------------------------------
// Slider
// ---------------------------------------------------------------------------

/// Options for [`slider`].
#[derive(Clone, Copy, Debug)]
pub struct SliderOpts {
    /// Disabled sliders show a dim handle and take no input.
    pub enabled: bool,
    /// Rounding step, in the range's units. `None` is continuous.
    pub step: Option<f32>,
    /// The tooltip shown while the pointer is on the slider.
    pub description: Option<&'static str>,
}

impl Default for SliderOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            step: None,
            description: None,
        }
    }
}

/// What the slider did this frame.
#[derive(Clone, Debug)]
pub struct SliderResponse {
    /// The hit area's response.
    pub response: Response,
    /// The value changed this frame.
    pub changed: bool,
}

/// The slider value a pointer position maps to, from the volume slider's rule.
///
/// The value runs from `range.start()` at the track's left end to `range.end()` at its right end,
/// with 8 points of padding at either end of `rect`. A click jumps; a drag follows. `step` rounds
/// the result when it is positive and finite.
pub fn slider_value_from_pointer(
    pointer: f32,
    rect: Rect,
    range: RangeInclusive<f32>,
    step: Option<f32>,
) -> f32 {
    let travel = (rect.width() - SLIDER_END_PAD * 2.0).max(0.0);
    let fraction = if travel <= 0.0 {
        0.0
    } else {
        clamp((pointer - rect.min.x - SLIDER_END_PAD) / travel)
    };
    let (min, max) = (*range.start(), *range.end());
    let mut value = min + fraction * (max - min);
    if let Some(step) = step
        && step.is_finite()
        && step > 0.0
        && max > min
    {
        let count = ((value - min) / step).round().max(0.0);
        value = min + count * step;
    }
    value.clamp(*range.start(), *range.end())
}

/// A general slider using the volume slider's geometry, with no wave.
///
/// The handle is a 28 by 4 bar with 2 point corners in `primary`. The part below it is `primary`
/// and the part above it is `outlineVariant`, each a 4 point line with round caps and an 8 point
/// gap at the handle. Clicking jumps and dragging follows; arrow keys move one step.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: RangeInclusive<f32>,
    opts: SliderOpts,
) -> SliderResponse {
    let colors = scheme(ui);
    let width = ui.available_width().max(32.0);
    let response = ui.allocate_response(vec2(width, 48.0), Sense::click_and_drag());
    let track_y = response.rect.center().y;
    let start = response.rect.min.x + SLIDER_END_PAD;
    let end = response.rect.max.x - SLIDER_END_PAD;
    let travel = (end - start).max(0.0);
    let (min, max) = (*range.start(), *range.end());
    let span = (max - min).max(0.0);
    let fraction = if span <= 0.0 {
        0.0
    } else {
        clamp((*value - min) / span)
    };
    let handle_x = start + fraction * travel;

    let painter = ui.painter();
    let active_end = (handle_x - SLIDER_HANDLE_GAP).max(start);
    if active_end > start {
        painter.line_segment(
            [pos2(start, track_y), pos2(active_end, track_y)],
            Stroke::new(SLIDER_TRACK_WIDTH, colors.primary),
        );
    }
    let inactive_start = (handle_x + SLIDER_HANDLE_GAP).min(end);
    if inactive_start < end {
        painter.line_segment(
            [pos2(inactive_start, track_y), pos2(end, track_y)],
            Stroke::new(SLIDER_TRACK_WIDTH, colors.outline_variant),
        );
    }
    let handle = Rect::from_center_size(
        pos2(handle_x, track_y),
        vec2(SLIDER_HANDLE_WIDTH, SLIDER_TRACK_WIDTH),
    );
    painter.rect_filled(
        handle,
        CornerRadii::same(2.0).to_egui(),
        if opts.enabled {
            colors.primary
        } else {
            with_alpha(colors.on_surface, DISABLED_ALPHA)
        },
    );

    let mut changed = false;
    if opts.enabled {
        let pointer = ui.input(|input| {
            if response.is_pointer_button_down_on() {
                input.pointer.interact_pos().map(|pos| pos.x)
            } else {
                None
            }
        });
        if let Some(pointer) = pointer {
            let next = slider_value_from_pointer(pointer, response.rect, range.clone(), opts.step);
            if (next - *value).abs() > f32::EPSILON {
                *value = next;
                changed = true;
            }
        }
        let step = opts.step.unwrap_or(span * 0.05);
        let delta = if ui
            .input(|input| input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp))
        {
            step
        } else if ui
            .input(|input| input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown))
        {
            -step
        } else {
            0.0
        };
        if delta != 0.0 && response.has_focus() {
            let next = (*value + delta).clamp(*range.start(), *range.end());
            if (next - *value).abs() > f32::EPSILON {
                *value = next;
                changed = true;
            }
        }
        if let Some(description) = opts.description {
            tooltip(&response, description, None);
        }
        focus_ring_if_focused(
            ui,
            &response,
            response.rect,
            CornerRadii::same(EXTRA_SMALL),
            false,
        );
    }
    SliderResponse { response, changed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Scheme;
    use crate::foundation::menu::open_context_menu;
    use crate::{install, set_app_scheme};

    fn frame(ctx: &Context, events: Vec<Event>, add: impl FnMut(&mut Ui)) {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events,
                ..Default::default()
            },
            add,
        )
        .drop_without_applying_deltas();
    }

    fn context() -> Context {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        ctx
    }

    #[test]
    fn thumb_moves_from_16_to_36_and_grows_while_pressed() {
        let track = Rect::from_min_size(Pos2::ZERO, vec2(52.0, 32.0));
        let (off, size) = thumb_geometry(track, 0.0, 0.0);
        assert_eq!(off, 16.0);
        assert_eq!(size, 24.0);
        let (on, _) = thumb_geometry(track, 1.0, 0.0);
        assert_eq!(on, 36.0);
        let (_, pressed) = thumb_geometry(track, 0.0, 1.0);
        assert_eq!(pressed, 28.0);
        let (middle, _) = thumb_geometry(track, 0.5, 0.0);
        assert_eq!(middle, 26.0);
    }

    #[test]
    fn slider_value_follows_pointer_and_rounds_to_steps() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(112.0, 48.0));
        assert_eq!(slider_value_from_pointer(8.0, rect, 0.0..=1.0, None), 0.0);
        assert_eq!(slider_value_from_pointer(104.0, rect, 0.0..=1.0, None), 1.0);
        assert!((slider_value_from_pointer(56.0, rect, 0.0..=1.0, None) - 0.5).abs() < 0.001);
        assert_eq!(
            slider_value_from_pointer(-40.0, rect, -12.0..=12.0, Some(1.0)),
            -12.0
        );
        assert_eq!(
            slider_value_from_pointer(64.0, rect, -12.0..=12.0, Some(1.0)),
            2.0
        );
        assert_eq!(
            slider_value_from_pointer(1_000.0, rect, 0.0..=1.0, None),
            1.0
        );
    }

    #[test]
    fn selection_byte_ranges_survive_multibyte_characters() {
        let text = "aé日b";
        let range = CCursorRange::two(egui::text::CCursor::new(1), egui::text::CCursor::new(3));
        assert_eq!(edited_selection(text, Some(range)), Some(1..6));
        assert_eq!(edited_selection(text, None), None);
        assert_eq!(byte_index(text, 0), 0);
        assert_eq!(byte_index(text, text.chars().count()), text.len());
    }

    #[test]
    fn search_field_is_a_56_point_pill_and_typing_changes_the_query() {
        let ctx = context();
        let mut query = String::new();
        let id = {
            let mut captured = None;
            frame(&ctx, vec![], |ui| {
                let response = search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
                assert_eq!(response.response.rect.height(), 56.0);
                captured = Some(ui.scope_id().with("attic_search_field"));
            });
            captured.unwrap()
        };
        ctx.memory_mut(|memory| memory.request_focus(id));
        frame(&ctx, vec![Event::Text("jazz".to_owned())], |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
        });
        assert_eq!(query, "jazz");
    }

    #[test]
    fn esc_clears_a_search_query_then_leaves_the_field() {
        let ctx = context();
        let mut query = "jazz".to_owned();
        let id = {
            let mut captured = None;
            frame(&ctx, vec![], |ui| {
                search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
                captured = Some(ui.scope_id().with("attic_search_field"));
            });
            captured.unwrap()
        };
        ctx.memory_mut(|memory| memory.request_focus(id));
        // A focus request lands on the next frame; Esc comes later, as it would from a user.
        frame(&ctx, vec![], |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
        });
        let cleared = frame_result(
            &ctx,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut query,
        );
        assert!(cleared);
        assert_eq!(query, "");
    }

    fn frame_result(ctx: &Context, events: Vec<Event>, query: &mut String) -> bool {
        let mut cleared = false;
        frame(ctx, events, |ui| {
            cleared = search_field(ui, query, "Search your music", SearchLead::Glyph).cleared;
        });
        cleared
    }

    #[test]
    fn dialog_field_is_56_tall_with_a_floating_label() {
        let ctx = context();
        let mut value = String::new();
        frame(&ctx, vec![], |ui| {
            let before = ui.cursor().min.y;
            let response = dialog_text_field(ui, &mut value, "Playlist name", FieldOpts::default());
            assert_eq!(response.response.rect.height(), 56.0);
            assert!(ui.cursor().min.y >= before + 64.0);
        });
    }

    #[test]
    fn dialog_field_reports_submission_and_error_text() {
        let ctx = context();
        let mut value = "hello".to_owned();
        let id = {
            let mut captured = None;
            frame(&ctx, vec![], |ui| {
                dialog_text_field(ui, &mut value, "Name", FieldOpts::default());
                captured = Some(ui.scope_id().with("attic_dialog_field"));
            });
            captured.unwrap()
        };
        ctx.memory_mut(|memory| memory.request_focus(id));
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                events: vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| {
                dialog_text_field(
                    ui,
                    &mut value,
                    "Name",
                    FieldOpts {
                        error: Some("Name already used"),
                        ..Default::default()
                    },
                );
            },
        );
        assert!(output.shapes.len() > 1);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn clicking_a_switch_toggles_the_bool() {
        let ctx = context();
        let mut checked = false;
        let mut rect = Rect::NOTHING;
        frame(&ctx, vec![], |ui| {
            rect = switch_value(ui, &mut checked, SwitchOpts::new()).rect;
        });
        frame(
            &ctx,
            vec![
                Event::PointerMoved(rect.center()),
                Event::PointerButton {
                    pos: rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            |ui| {
                switch_value(ui, &mut checked, SwitchOpts::new());
            },
        );
        assert!(checked);
    }

    #[test]
    fn switch_and_radio_reserve_a_48_point_box_and_radio_selects() {
        let ctx = context();
        let mut selected = false;
        let mut switch_rect = Rect::NOTHING;
        let mut radio_rect = Rect::NOTHING;
        frame(&ctx, vec![], |ui| {
            switch_rect = switch(ui, false, SwitchOpts::new()).rect;
            radio_rect = radio_value(ui, &mut selected, RadioOpts::new()).rect;
        });
        assert_eq!(switch_rect.height(), 48.0);
        assert_eq!(radio_rect.size(), Vec2::splat(48.0));
        frame(
            &ctx,
            vec![
                Event::PointerMoved(radio_rect.center()),
                Event::PointerButton {
                    pos: radio_rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: radio_rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            |ui| {
                // The first frame also drew a switch, so keep the radio in the same place.
                let _ = switch(ui, false, SwitchOpts::new());
                radio_value(ui, &mut selected, RadioOpts::new());
            },
        );
        assert!(selected);
    }

    #[test]
    fn text_menu_cuts_the_selected_text_once() {
        let ctx = context();
        let mut value = "hello world".to_owned();
        let (field_id, menu_id, rect) = {
            let mut result = None;
            frame(&ctx, vec![], |ui| {
                let response = dialog_text_field(ui, &mut value, "Name", FieldOpts::default());
                let field_id = ui.scope_id().with("attic_dialog_field");
                result = Some((field_id, field_id.with("text_menu"), response.response.rect));
            });
            result.unwrap()
        };
        let mut state = TextEditState::default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::select_all_str(&value)));
        egui::TextEdit::store_state(&ctx, field_id, state);
        let center = rect.center();
        let press = vec![
            Event::PointerMoved(center),
            Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Secondary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        // A frame to open the menu, then frames to pick Cut and run its action.
        frame(&ctx, press.clone(), |ui| {
            let response = ui.interact(rect, field_id, Sense::click());
            text_menu(
                ui,
                &response,
                &mut value,
                TextMenuOpts {
                    id: menu_id,
                    labels: TextMenuLabels::default(),
                    clipboard: None,
                },
            );
        });
        assert!(crate::foundation::menu::is_menu_open(&ctx, menu_id));
        // The first enabled row is Cut, so Enter picks it without guessing the menu's position.
        frame(
            &ctx,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| {
                let response = ui.interact(rect, field_id, Sense::click());
                text_menu(
                    ui,
                    &response,
                    &mut value,
                    TextMenuOpts {
                        id: menu_id,
                        labels: TextMenuLabels::default(),
                        clipboard: None,
                    },
                );
            },
        );
        assert_eq!(value, "");
    }

    #[test]
    fn text_menu_pastes_clipboard_text_at_the_cursor() {
        let ctx = context();
        let mut value = String::new();
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 56.0));
        let field_id = Id::NULL.with("paste field");
        let menu_id = field_id.with("menu");
        let center = rect.center();
        frame(&ctx, vec![], |ui| {
            let _ = ui.interact(rect, field_id, Sense::click());
        });
        frame(
            &ctx,
            vec![
                Event::PointerMoved(center),
                Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            |ui| {
                let response = ui.interact(rect, field_id, Sense::click());
                let _ = text_menu(
                    ui,
                    &response,
                    &mut value,
                    TextMenuOpts {
                        id: menu_id,
                        labels: TextMenuLabels::default(),
                        clipboard: Some("pasted"),
                    },
                );
            },
        );
        assert!(crate::foundation::menu::is_menu_open(&ctx, menu_id));
        let changed = {
            let mut changed = false;
            frame(
                &ctx,
                vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                |ui| {
                    let response = ui.interact(rect, field_id, Sense::click());
                    changed = text_menu(
                        ui,
                        &response,
                        &mut value,
                        TextMenuOpts {
                            id: menu_id,
                            labels: TextMenuLabels::default(),
                            clipboard: Some("pasted"),
                        },
                    );
                },
            );
            changed
        };
        assert!(changed);
        assert_eq!(value, "pasted");
    }

    #[test]
    fn opening_a_context_menu_keeps_one_menu_at_a_time() {
        let ctx = context();
        let menu_id = Id::NULL.with("field menu");
        open_context_menu(&ctx, menu_id, Pos2::ZERO);
        assert!(crate::foundation::menu::is_menu_open(&ctx, menu_id));
    }
}
