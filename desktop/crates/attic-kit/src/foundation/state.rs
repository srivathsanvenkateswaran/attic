//! State layers, the 48 point layout box, the scrim and the drop-target outline.
//!
//! A state layer is the component's content colour at a fixed alpha over its container, clipped to
//! the component's shape. It fades on `FAST_EFFECTS`; there is no ripple. A disabled component has
//! no layer, focus or press.

use egui::{Color32, Context, Id, Painter, Rect, Response, Sense, Ui, Vec2};

use crate::foundation::focus::keyboard_focus;
use crate::foundation::motion;
use crate::foundation::scheme_scope::scheme;
use crate::shapes::{self, CornerRadii};

/// The alpha of each state layer, from DESIGN.md's State layers table.
pub const HOVERED_ALPHA: f32 = 0.08;
/// Keyboard focus and press share the same alpha.
pub const FOCUSED_ALPHA: f32 = 0.10;
/// The dragged layer.
pub const DRAGGED_ALPHA: f32 = 0.16;
/// Disabled content alpha.
pub const DISABLED_ALPHA: f32 = 0.38;
/// A disabled filled or tonal container.
pub const DISABLED_CONTAINER_ALPHA: f32 = 0.12;
/// The side of a minimum interactive layout box.
pub const LAYOUT_BOX: f32 = 48.0;

/// The shape a state layer takes: a rounded rectangle or a closed outline from `shapes`.
pub enum LayerShape {
    /// A rect and its corner radii.
    Rect(Rect, CornerRadii),
    /// A closed outline, for a cookie, a wave or another radial shape.
    Outline(Vec<egui::Pos2>),
}

/// The state layer's current alpha and the role it came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateLayer {
    /// The animated alpha, 0 to 1.
    pub alpha: f32,
    /// The alpha the component is settling towards.
    pub target: f32,
}

fn layer_alpha(ctx: &Context, id: Id, target: f32) -> f32 {
    let alpha = motion::spring(ctx, id, target, motion::FAST_EFFECTS);
    alpha.clamp(0.0, 1.0)
}

/// Paint the state layer for a response, from its hover, focus, press and drag flags.
///
/// Disabled components skip this call entirely. The focus layer shows only after a key moved
/// focus; a click focuses without painting 10% under the glyph.
pub fn state_layer(
    ui: &Ui,
    response: &Response,
    shape: LayerShape,
    content_color: Color32,
) -> StateLayer {
    let target = if response.dragged() {
        DRAGGED_ALPHA
    } else if response.hovered() {
        HOVERED_ALPHA
    } else if (response.has_focus() && keyboard_focus(ui.ctx()))
        || response.is_pointer_button_down_on()
    {
        FOCUSED_ALPHA
    } else {
        0.0
    };
    let alpha = layer_alpha(ui.ctx(), response.id.with("state_layer"), target);
    let color = Color32::from_rgba_unmultiplied(
        content_color.r(),
        content_color.g(),
        content_color.b(),
        (f32::from(content_color.a()) * alpha)
            .round()
            .clamp(0.0, 255.0) as u8,
    );
    let outline = match shape {
        LayerShape::Rect(rect, radii) => shapes::rounded_rect_outline(rect, radii),
        LayerShape::Outline(points) => points,
    };
    shapes::paint_filled(ui.painter(), &outline, color);
    StateLayer { alpha, target }
}

/// A component's layout box: a visual centred in at least a 48 by 48 hit area.
#[derive(Clone, Debug)]
pub struct LayoutBox {
    /// The allocated hit area, which is the whole 48 box unless `dense` was set.
    pub outer: Rect,
    /// The visual centred in `outer`, for the state layer and focus ring.
    pub visual: Rect,
    /// The response for the hit area.
    pub response: Response,
}

/// Allocate a 48 point layout box with a smaller visual centred in it.
pub fn layout_box(ui: &mut Ui, visual_size: Vec2, dense: bool) -> LayoutBox {
    let outer_size = if dense {
        visual_size
    } else {
        visual_size.max(Vec2::splat(LAYOUT_BOX))
    };
    let response = ui.allocate_response(outer_size, Sense::click());
    layout_box_from_response(response, visual_size, dense)
}

/// [`layout_box`] with an explicit id, for a control whose id must stay stable across scopes.
pub fn layout_box_with_id(ui: &mut Ui, id: Id, visual_size: Vec2, dense: bool) -> LayoutBox {
    let outer_size = if dense {
        visual_size
    } else {
        visual_size.max(Vec2::splat(LAYOUT_BOX))
    };
    let outer = ui.allocate_space(outer_size).1;
    let response = ui.interact(outer, id, Sense::click());
    layout_box_from_response(response, visual_size, dense)
}

fn layout_box_from_response(response: Response, visual_size: Vec2, dense: bool) -> LayoutBox {
    let outer = response.rect;
    let visual = if dense {
        outer
    } else {
        Rect::from_center_size(outer.center(), visual_size)
    };
    LayoutBox {
        outer,
        visual,
        response,
    }
}

/// Paint a scrim at 32% over the whole window, including the title strip.
///
/// Clicking it returns a response; the top 28 points stay free for dragging the window, so the
/// interactive part starts below the strip. The scrim fades in on `DEFAULT_EFFECTS`.
pub fn scrim(ui: &Ui, id: Id, visible: bool) -> Response {
    let alpha = motion::animate_alpha(ui.ctx(), id, visible);
    let screen = ui.ctx().viewport_rect();
    let color = scheme(ui).scrim;
    ui.painter().rect_filled(
        screen,
        0.0,
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (f32::from(color.a()) * alpha * 0.32)
                .round()
                .clamp(0.0, 255.0) as u8,
        ),
    );
    let below = Rect::from_min_max(egui::pos2(screen.min.x, screen.min.y + 28.0), screen.max);
    ui.interact(below, id.with("click"), Sense::click())
}

/// The dashed outline of the area that will take dropped files.
///
/// Inset 16 from `rect`, corners 28, a 2 pt `outlineVariant` stroke with 8 pt dashes and 6 pt gaps,
/// filled with `primary` at 8%.
pub fn drop_target_outline(painter: &Painter, rect: Rect, fill: Color32, outline: Color32) {
    let rect = rect.shrink(16.0);
    let points = shapes::rounded_rect_outline(rect, shapes::CornerRadii::same(28.0));
    shapes::paint_filled(
        painter,
        &points,
        Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), 20),
    );
    if points.len() < 3 {
        return;
    }
    let stroke = egui::Stroke::new(2.0, outline);
    painter.add(egui::epaint::Shape::dashed_line(&points, stroke, 8.0, 6.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_alphas_follow_the_table() {
        assert_eq!(HOVERED_ALPHA, 0.08);
        assert_eq!(FOCUSED_ALPHA, 0.10);
        assert_eq!(DRAGGED_ALPHA, 0.16);
        assert_eq!(DISABLED_ALPHA, 0.38);
        assert_eq!(DISABLED_CONTAINER_ALPHA, 0.12);
        assert_eq!(LAYOUT_BOX, 48.0);
    }

    #[test]
    fn a_visual_is_centred_in_its_layout_box() {
        let ctx = Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let regular = layout_box(ui, Vec2::splat(24.0), false);
            assert_eq!(regular.outer.size(), Vec2::splat(48.0));
            assert_eq!(regular.visual.center(), regular.outer.center());
            assert_eq!(regular.visual.size(), Vec2::splat(24.0));
            let dense = layout_box(ui, Vec2::new(40.0, 32.0), true);
            assert_eq!(dense.outer, dense.visual);
        });
        output.drop_without_applying_deltas();
    }
}
