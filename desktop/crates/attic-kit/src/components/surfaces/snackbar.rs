//! The snackbar host. Ports `Surfaces.kt` (`ExpressiveSnackbar`, `StaticSnackbar`) and the
//! placement and timing rules in DESIGN.md's Snackbar section.

use egui::{Align2, Area, Id, Order, Rect, Response, Role, Sense, Ui, Vec2};

use crate::foundation::elevation::Elevation;
use crate::foundation::motion::{DEFAULT_SPATIAL, SNACKBAR_ACTION_MS, SNACKBAR_MS, spring};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::text::{TextStyle, measure_text, paint_text, text_job};
use crate::shapes::{CornerRadii, SMALL};
use crate::space::PLAYER_BAR;

use super::with_alpha;

const HOST_ID: &str = "attic_kit::snackbar";
const MIN_WIDTH: f32 = 288.0;
const MAX_WIDTH: f32 = 560.0;
const SIDE_PADDING: f32 = 16.0;
const BOTTOM_GAP: f32 = 16.0;
const OVERLAY_GAP: f32 = 24.0;

/// Where a snackbar sits. `Content` centres it in the content area; `Overlay` centres it in the
/// window near the bottom edge while Now Playing, the queue or lyrics is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnackbarPlacement {
    /// Centred in the content area, above the player bar when one is present.
    Content {
        /// Whether an 80 point player bar covers the content's bottom edge.
        player_bar: bool,
    },
    /// Centred in the window, 24 above its bottom edge.
    Overlay,
}

/// The one message a host holds. A new message replaces it and restarts its timer.
#[derive(Clone, Debug, PartialEq)]
pub struct SnackbarState {
    /// The visible message.
    pub text: String,
    /// The optional action's label.
    pub action: Option<String>,
    /// When the message appeared, in milliseconds of egui time.
    pub shown_at_ms: f64,
}

impl Default for SnackbarState {
    fn default() -> Self {
        Self {
            text: String::new(),
            action: None,
            shown_at_ms: f64::NEG_INFINITY,
        }
    }
}

/// Show `text` in place of whatever the host held, restarting the timer.
///
/// Returns true when the message was new; the same text with the same action does not restart it.
pub fn push_snackbar(
    state: &mut SnackbarState,
    text: &str,
    action: Option<&str>,
    now_ms: f64,
) -> bool {
    let same = state.text == text && state.action.as_deref() == action;
    if same {
        return false;
    }
    state.text = text.to_owned();
    state.action = action.map(str::to_owned);
    state.shown_at_ms = now_ms;
    true
}

/// How long a message stays, in milliseconds: 4 seconds, or 10 with an action.
pub fn snackbar_duration(action: bool) -> f32 {
    if action {
        SNACKBAR_ACTION_MS
    } else {
        SNACKBAR_MS
    }
}

/// Whether a message is still on screen at `now_ms`.
pub fn snackbar_visible(state: &SnackbarState, now_ms: f64) -> bool {
    let elapsed = now_ms - state.shown_at_ms;
    elapsed.is_finite()
        && elapsed >= 0.0
        && (elapsed as f32) < snackbar_duration(state.action.is_some())
}

/// A snackbar hugs its text between 288 and 560 wide, and is 48 or 68 tall.
pub fn snackbar_size(text_width: f32, action_width: Option<f32>, two_lines: bool) -> Vec2 {
    let action = action_width.map_or(0.0, |width| 8.0 + width.max(0.0));
    let width = (2.0 * SIDE_PADDING + text_width.max(0.0) + action).clamp(MIN_WIDTH, MAX_WIDTH);
    Vec2::new(width, if two_lines { 68.0 } else { 48.0 })
}

/// The top-left of a snackbar: centred in its area, above the bar or the window's bottom edge.
pub fn snackbar_position(
    content: Rect,
    window: Rect,
    placement: SnackbarPlacement,
    size: Vec2,
) -> egui::Pos2 {
    let (area, gap) = match placement {
        SnackbarPlacement::Content { player_bar } => (
            content,
            BOTTOM_GAP + if player_bar { PLAYER_BAR } else { 0.0 },
        ),
        SnackbarPlacement::Overlay => (window, OVERLAY_GAP),
    };
    egui::pos2(area.center().x - size.x * 0.5, area.max.y - gap - size.y)
}

fn id() -> Id {
    Id::NULL.with(HOST_ID)
}

/// A snackbar centred in the content area, with an optional text action.
///
/// Ports `ExpressiveSnackbar`. The response is the action's when it was clicked, otherwise the
/// surface's; a click on the surface goes no further. `None` means nothing is showing.
pub fn snackbar(ui: &mut Ui, text: &str, action: Option<&str>) -> Option<Response> {
    snackbar_at(
        ui,
        text,
        action,
        SnackbarPlacement::Content { player_bar: false },
    )
}

/// [`snackbar`] with an explicit placement, for a message raised over an overlay.
pub fn snackbar_at(
    ui: &mut Ui,
    text: &str,
    action: Option<&str>,
    placement: SnackbarPlacement,
) -> Option<Response> {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let host = id();
    let now_ms = ui.input(|input| input.time * 1000.0);
    let mut state = ctx
        .data(|data| data.get_temp::<SnackbarState>(host))
        .unwrap_or_default();
    push_snackbar(&mut state, text, action, now_ms);
    ctx.data_mut(|data| data.insert_temp(host, state.clone()));
    if !snackbar_visible(&state, now_ms) {
        ctx.data_mut(|data| data.remove_temp::<SnackbarState>(host));
        return None;
    }
    let elapsed_ms = (now_ms - state.shown_at_ms) as f32;
    let rise = spring(&ctx, host.with("rise"), 0.0, DEFAULT_SPATIAL);
    if elapsed_ms < 1.0 {
        crate::foundation::motion::set_spring(&ctx, host.with("rise"), 16.0);
    }

    let max_text = MAX_WIDTH - 2.0 * SIDE_PADDING - 16.0;
    let action_width = state
        .action
        .as_deref()
        .map(|label| crate::foundation::text::text_width(ui, TextStyle::Button, label) + 24.0);
    let text_rect = measure_text(ui, TextStyle::BodyMedium, &state.text, max_text, 2);
    let two_lines = text_rect.y > 22.0;
    let size = snackbar_size(text_rect.x.min(max_text), action_width, two_lines);
    let content = ui.available_rect_before_wrap();
    let pos = snackbar_position(content, ctx.viewport_rect(), placement, size);
    let rect = Rect::from_min_size(egui::pos2(pos.x, pos.y + rise), size);
    let alpha = crate::foundation::motion::animate_alpha(&ctx, host.with("alpha"), true);

    let surface_response = Area::new(host.with("area"))
        .order(Order::Middle)
        .interactable(true)
        .fixed_pos(rect.min)
        .sense(Sense::CLICK)
        .show(ui.ctx(), |ui| {
            let fill = with_alpha(colors.inverse_surface, alpha);
            crate::foundation::elevation::paint_elevation(
                ui.painter(),
                rect,
                CornerRadii::same(SMALL).to_egui(),
                Elevation::Level3,
            );
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(SMALL as u8), fill);
            let text_x = rect.min.x + SIDE_PADDING;
            let action_w = action_width.unwrap_or(0.0);
            let text_w = (rect.width()
                - 2.0 * SIDE_PADDING
                - action_w
                - if action_width.is_some() { 8.0 } else { 0.0 })
            .max(0.0);
            paint_text(
                ui,
                Rect::from_min_size(
                    egui::pos2(text_x, rect.center().y - 10.0),
                    Vec2::new(text_w, 20.0),
                ),
                text_job(
                    TextStyle::BodyMedium,
                    &state.text,
                    with_alpha(colors.inverse_on_surface, alpha),
                    text_w,
                    2,
                    egui::Align::LEFT,
                ),
                Align2::LEFT_CENTER,
                None,
            );
            if let (Some(label), Some(width)) = (state.action.as_deref(), action_width) {
                let action_rect = Rect::from_min_size(
                    egui::pos2(rect.max.x - SIDE_PADDING - width, rect.min.y + 4.0),
                    Vec2::new(width, 40.0),
                );
                let response = ui.interact(action_rect, host.with("action"), Sense::CLICK);
                paint_text(
                    ui,
                    Rect::from_center_size(
                        action_rect.center(),
                        Vec2::new(action_rect.width() - 24.0, 20.0),
                    ),
                    text_job(
                        TextStyle::Button,
                        label,
                        with_alpha(colors.inverse_primary, alpha),
                        action_rect.width() - 24.0,
                        1,
                        egui::Align::Center,
                    ),
                    Align2::CENTER_CENTER,
                    Some((&response, Role::Button)),
                );
                let clicked = response.clicked();
                let area_response = ui.response();
                if clicked {
                    return (area_response, Some(response));
                }
                (area_response, None)
            } else {
                (ui.response(), None)
            }
        })
        .inner;
    let (area_response, action_response) = surface_response;
    Some(action_response.unwrap_or(area_response))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_uses_the_four_and_ten_second_tokens() {
        assert_eq!(snackbar_duration(false), 4000.0);
        assert_eq!(snackbar_duration(true), 10_000.0);
        let mut state = SnackbarState::default();
        push_snackbar(&mut state, "Playing next", None, 1000.0);
        assert!(snackbar_visible(&state, 1000.0));
        assert!(snackbar_visible(&state, 4999.0));
        assert!(!snackbar_visible(&state, 5000.0));
        assert!(!snackbar_visible(&state, 999.0));
        push_snackbar(&mut state, "File copied", Some("Undo"), 6000.0);
        assert!(snackbar_visible(&state, 15_000.0));
        assert!(!snackbar_visible(&state, 16_000.0));
    }

    #[test]
    fn a_new_message_replaces_the_old_one() {
        let mut state = SnackbarState::default();
        assert!(push_snackbar(&mut state, "First", None, 10.0));
        assert!(!push_snackbar(&mut state, "First", None, 20.0));
        assert_eq!(state.shown_at_ms, 10.0);
        assert!(push_snackbar(&mut state, "Second", Some("Undo"), 30.0));
        assert_eq!(state.text, "Second");
        assert_eq!(state.action.as_deref(), Some("Undo"));
        assert_eq!(state.shown_at_ms, 30.0);
    }

    #[test]
    fn width_clamps_and_two_lines_are_68_tall() {
        assert_eq!(snackbar_size(20.0, None, false), Vec2::new(288.0, 48.0));
        assert_eq!(snackbar_size(2000.0, None, false), Vec2::new(560.0, 48.0));
        assert_eq!(
            snackbar_size(240.0, Some(80.0), true),
            Vec2::new(360.0, 68.0)
        );
    }

    #[test]
    fn placement_centres_in_the_content_area_or_window() {
        let content = Rect::from_min_max(egui::pos2(96.0, 28.0), egui::pos2(1280.0, 800.0));
        let size = Vec2::new(300.0, 48.0);
        let window = Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1280.0, 800.0));
        let pos = snackbar_position(
            content,
            window,
            SnackbarPlacement::Content { player_bar: false },
            size,
        );
        assert!((pos.x - (688.0 - 150.0)).abs() < 0.01);
        assert!((pos.y - (800.0 - 16.0 - 48.0)).abs() < 0.01);
        let with_bar = snackbar_position(
            content,
            window,
            SnackbarPlacement::Content { player_bar: true },
            size,
        );
        assert!((with_bar.y - (800.0 - 96.0 - 48.0)).abs() < 0.01);
        let overlay = snackbar_position(content, window, SnackbarPlacement::Overlay, size);
        assert!((overlay.x - 490.0).abs() < 0.01);
        assert!((overlay.y - (800.0 - 24.0 - 48.0)).abs() < 0.01);
    }

    #[test]
    fn a_snackbar_renders_above_the_content() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(1184.0);
            let response = snackbar(ui, "Playing next", Some("Undo"));
            assert!(response.is_some());
        });
        assert!(!output.shapes.is_empty());
        output.drop_without_applying_deltas();
    }
}
