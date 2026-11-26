//! The keyboard-focus flag and the two focus rings.
//!
//! The ring shows only when a key moved focus. Tab, Shift+Tab and the navigation arrows set the
//! flag; a pointer press clears it. Text fields are the exception and draw their own indication.

use egui::{Context, CornerRadius, Event, Key, Painter, Response, Ui};

use crate::foundation::scheme_scope::scheme;
use crate::shapes::{self, CornerRadii};

const FOCUS_FLAG_ID: &str = "attic_kit::keyboard_focus";

fn flag_id() -> egui::Id {
    egui::Id::NULL.with(FOCUS_FLAG_ID)
}

/// The pure transition behind the focus flag: a focus-moving key sets it, a pointer press clears
/// it, and anything else leaves it as it was.
pub fn focus_event(key_moved_focus: bool, pointer_pressed: bool, current: bool) -> bool {
    if pointer_pressed {
        false
    } else if key_moved_focus {
        true
    } else {
        current
    }
}

fn moves_focus(key: Key) -> bool {
    matches!(
        key,
        Key::Tab | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
    )
}

/// Update the flag from this frame's input. Call once at the start of a frame, before screens draw.
pub fn update_focus_mode(ctx: &Context) {
    let (moved, pressed) = ctx.input(|input| {
        let moved = input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } if moves_focus(*key)
            )
        });
        let pressed = input
            .events
            .iter()
            .any(|event| matches!(event, Event::PointerButton { pressed: true, .. }));
        (moved, pressed)
    });
    let current = ctx
        .data(|data| data.get_temp::<bool>(flag_id()))
        .unwrap_or(false);
    let next = focus_event(moved, pressed, current);
    ctx.data_mut(|data| data.insert_temp(flag_id(), next));
}

/// Whether focus last moved by keyboard.
pub fn keyboard_focus(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(flag_id()))
        .unwrap_or(false)
}

/// Set the flag directly, for a control that moves focus itself.
pub fn set_keyboard_focus(ctx: &Context, value: bool) {
    ctx.data_mut(|data| data.insert_temp(flag_id(), value));
}

/// The focus ring: a 2 pt stroke in `secondary`, 2 pt outside the shape, with corners 2 larger.
pub fn focus_ring(painter: &Painter, rect: egui::Rect, corners: CornerRadii, color: egui::Color32) {
    let (rect, radii) = (
        rect.expand(2.0),
        CornerRadii {
            nw: corners.nw + 2.0,
            ne: corners.ne + 2.0,
            sw: corners.sw + 2.0,
            se: corners.se + 2.0,
        },
    );
    let outline = shapes::rounded_rect_outline(rect, radii);
    let mut stroke = egui::epaint::PathStroke::new(2.0, color);
    stroke.kind = egui::epaint::StrokeKind::Outside;
    shapes::stroke_shape(painter, &outline, stroke);
}

/// The focus ring inset 2 pt, with each radius 2 smaller. Used when a component fills its clip.
pub fn focus_ring_inside(
    painter: &Painter,
    rect: egui::Rect,
    corners: CornerRadii,
    color: egui::Color32,
) {
    let shrink = |r: f32| (r - 2.0).max(0.0);
    let radii = CornerRadii {
        nw: shrink(corners.nw),
        ne: shrink(corners.ne),
        sw: shrink(corners.sw),
        se: shrink(corners.se),
    };
    let outline = shapes::rounded_rect_outline(rect.shrink(2.0), radii);
    let mut stroke = egui::epaint::PathStroke::new(2.0, color);
    stroke.kind = egui::epaint::StrokeKind::Outside;
    shapes::stroke_shape(painter, &outline, stroke);
}

/// Draw the ring only when the response has focus and focus last moved by keyboard.
pub fn focus_ring_if_focused(
    ui: &Ui,
    response: &Response,
    rect: egui::Rect,
    corners: CornerRadii,
    inside: bool,
) {
    if !response.has_focus() || !keyboard_focus(ui.ctx()) {
        return;
    }
    let color = scheme(ui).secondary;
    if inside {
        focus_ring_inside(ui.painter(), rect, corners, color);
    } else {
        focus_ring(ui.painter(), rect, corners, color);
    }
}

/// Draw a ring from an egui corner radius, for callers that already hold one.
pub fn focus_ring_egui(
    painter: &Painter,
    rect: egui::Rect,
    corners: CornerRadius,
    color: egui::Color32,
) {
    focus_ring(
        painter,
        rect,
        CornerRadii {
            nw: corners.nw as f32,
            ne: corners.ne as f32,
            sw: corners.sw as f32,
            se: corners.se as f32,
        },
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_flag_changes_on_keys_and_presses() {
        assert!(!focus_event(false, false, false));
        assert!(focus_event(true, false, false));
        assert!(!focus_event(true, true, false)); // a press in the same frame wins
        assert!(!focus_event(false, true, true));
        assert!(focus_event(false, false, true));
        assert!(!focus_event(false, false, false));
    }

    #[test]
    fn focus_flag_tracks_egui_input() {
        let ctx = Context::default();
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .drop_without_applying_deltas();
        let tab = egui::RawInput {
            events: vec![Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_ui(tab, |_| update_focus_mode(&ctx))
            .drop_without_applying_deltas();
        assert!(keyboard_focus(&ctx));
        let press = egui::RawInput {
            events: vec![Event::PointerButton {
                pos: egui::pos2(1.0, 1.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        ctx.run_ui(press, |_| update_focus_mode(&ctx))
            .drop_without_applying_deltas();
        assert!(!keyboard_focus(&ctx));
    }
}
