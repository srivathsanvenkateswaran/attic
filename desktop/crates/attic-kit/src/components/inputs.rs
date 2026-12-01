//! The desktop text menu and the general slider. Ports the `text_menu` entry in DESIGN.md's
//! Desktop-only table and the volume slider's rule. The search field, dialog field, switch and
//! radio live in the modules the Components chapter places them in.

use std::ops::{Range, RangeInclusive};

use egui::text_selection::CCursorRange;
use egui::{Color32, Event, Id, Key, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};

use crate::foundation::focus_ring_if_focused;
use crate::foundation::menu::{MenuItem, context_menu, open_context_menu};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::DISABLED_ALPHA;
use crate::foundation::tooltip::tooltip;
use crate::shapes::{CornerRadii, EXTRA_SMALL};

// Component-local measures, all quoted in DESIGN.md.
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

// ---------------------------------------------------------------------------
// Private helpers.
// ---------------------------------------------------------------------------
fn clamp(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * clamp(alpha)).round() as u8,
    )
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
    use crate::components::surfaces::{FieldOpts, dialog_text_field};
    use crate::foundation::menu::open_context_menu;
    use crate::{install, set_app_scheme};
    use egui::{Context, widgets::text_edit::TextEditState};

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
