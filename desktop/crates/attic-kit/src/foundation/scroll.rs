//! The kit's vertical scroll area and its overlay scrollbar.
//!
//! egui does the scrolling with its bar hidden; the kit paints the bar over the content. There is
//! no track. The thumb is 8 wide, fully round and 2 from the area's end edge.

use egui::containers::scroll_area::ScrollBarVisibility;
use egui::{Color32, Id, Rect, Sense, Ui, Vec2};

use crate::foundation::motion::SCROLLBAR_FADE_MS;
use crate::foundation::scheme_scope::scheme;

const EDGE_PROXIMITY: f32 = 16.0;
const BAR_WIDTH: f32 = 8.0;
const BAR_INSET: f32 = 2.0;
/// The shortest thumb the bar draws.
pub const MIN_THUMB: f32 = 32.0;

/// Options for [`scroll_area`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollOpts {
    /// How far the bottom of the bar sits above the area's edge while the player bar covers it.
    pub bottom_inset: f32,
}

impl Default for ScrollOpts {
    fn default() -> Self {
        Self { bottom_inset: 0.0 }
    }
}

/// What [`scroll_area`] reports back to a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollOutput {
    /// The scroll offset in points, for `scrolled_fraction`.
    pub offset: f32,
    /// The full height of the scrolled content.
    pub content_height: f32,
}

/// The thumb of an overlay scrollbar.
///
/// Its length is the track length times `viewport / content`, at least 32, and it travels between
/// the track's ends in proportion to the offset.
pub fn scrollbar_thumb(
    track: Rect,
    viewport: f32,
    content: f32,
    offset: f32,
    min_length: f32,
) -> Rect {
    if !(viewport > 0.0 && content > viewport && track.height() > 0.0) {
        return Rect::from_min_size(track.min, Vec2::new(track.width(), track.height().max(0.0)));
    }
    let travel = track.height();
    let length = (travel * viewport / content).max(min_length.min(travel));
    let fraction = (offset / (content - viewport)).clamp(0.0, 1.0);
    Rect::from_min_size(
        egui::pos2(track.min.x, track.min.y + (travel - length) * fraction),
        Vec2::new(track.width(), length),
    )
}

#[derive(Clone, Copy, Debug)]
struct BarState {
    offset: f32,
    activity: f64,
}

fn bar_state_id(id: Id) -> Id {
    id.with("attic_scroll_bar")
}

fn pending_id(id: Id) -> Id {
    id.with("attic_scroll_pending")
}

/// A vertical scroller with the kit's overlay scrollbar.
pub fn scroll_area(
    ui: &mut Ui,
    id: Id,
    opts: ScrollOpts,
    add: impl FnOnce(&mut Ui),
) -> ScrollOutput {
    let ctx = ui.ctx().clone();
    let outer = ui.available_rect_before_wrap();
    let pending = ctx.data_mut(|data| data.remove_temp::<f32>(pending_id(id)));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(id)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false]);
    if let Some(offset) = pending {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show(ui, add);
    let offset = output.state.clamped_offset().y.max(0.0);
    let content = output.content_size.y;
    let viewport = output.inner_rect.height();
    let scrolls = content > viewport + 1.0;
    let now = ui.input(|input| input.time);
    let state = ctx
        .data(|data| data.get_temp::<BarState>(bar_state_id(id)))
        .unwrap_or(BarState {
            offset,
            activity: now,
        });
    let scrolling = (state.offset - offset).abs() > 0.01;
    let near = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pointer| {
            pointer.x >= outer.max.x - EDGE_PROXIMITY
                && pointer.x <= outer.max.x
                && pointer.y >= outer.min.y
                && pointer.y <= outer.max.y
        });
    let activity = if scrolling || near {
        now
    } else {
        state.activity
    };
    ctx.data_mut(|data| {
        data.insert_temp(bar_state_id(id), BarState { offset, activity });
    });
    let visible =
        scrolls && (scrolling || near || ((now - activity) as f32) * 1000.0 < SCROLLBAR_FADE_MS);
    let alpha = crate::foundation::motion::animate_alpha(&ctx, id.with("scroll_alpha"), visible);
    if !visible && alpha <= 0.001 {
        return ScrollOutput {
            offset,
            content_height: content,
        };
    }

    let track = Rect::from_min_max(
        egui::pos2(outer.max.x - BAR_WIDTH - BAR_INSET, outer.min.y + BAR_INSET),
        egui::pos2(
            outer.max.x - BAR_INSET,
            outer.max.y - BAR_INSET - opts.bottom_inset,
        ),
    );
    if track.height() <= MIN_THUMB || !scrolls {
        return ScrollOutput {
            offset,
            content_height: content,
        };
    }
    let thumb = scrollbar_thumb(track, viewport, content, offset, MIN_THUMB);
    let painter = ui.painter_at(outer);
    let color = scheme(ui).on_surface;
    painter.rect_filled(
        thumb,
        thumb.width() * 0.5,
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (f32::from(color.a()) * alpha * 0.5)
                .round()
                .clamp(0.0, 255.0) as u8,
        ),
    );

    let bar = ui.interact(
        track,
        id.with("attic_scroll_thumb"),
        Sense::click_and_drag(),
    );
    let hovered = bar.hovered() || bar.is_pointer_button_down_on();
    if hovered {
        painter.rect_filled(
            thumb,
            thumb.width() * 0.5,
            Color32::from_rgba_unmultiplied(
                color.r(),
                color.g(),
                color.b(),
                (f32::from(color.a()) * 0.20).round().clamp(0.0, 255.0) as u8,
            ),
        );
    }
    let range = content - viewport;
    if bar.dragged()
        && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
    {
        let travel = (track.height() - thumb.height()).max(1.0);
        let fraction = ((pointer.y - track.min.y - thumb.height() * 0.5) / travel).clamp(0.0, 1.0);
        ctx.data_mut(|data| data.insert_temp(pending_id(id), fraction * range));
        ctx.request_repaint();
    } else if bar.clicked()
        && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
    {
        let step = if pointer.y < thumb.min.y {
            -viewport
        } else {
            viewport
        };
        ctx.data_mut(|data| {
            data.insert_temp(pending_id(id), (offset + step).clamp(0.0, range));
        });
        ctx.request_repaint();
    }
    ScrollOutput {
        offset,
        content_height: content,
    }
}

/// Paint only a scrollbar thumb at a position, for callers that manage their own scroller.
pub fn paint_scrollbar(painter: &egui::Painter, thumb: Rect, color: Color32, alpha: f32) {
    painter.rect_filled(
        thumb,
        thumb.width() * 0.5,
        Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (f32::from(color.a()) * alpha).round().clamp(0.0, 255.0) as u8,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    #[test]
    fn thumb_length_follows_the_viewport_fraction() {
        let track = Rect::from_min_size(Pos2::ZERO, Vec2::new(8.0, 400.0));
        let thumb = scrollbar_thumb(track, 200.0, 400.0, 0.0, MIN_THUMB);
        assert_eq!(thumb.height(), 200.0);
        assert_eq!(thumb.min.y, 0.0);
        let thumb = scrollbar_thumb(track, 200.0, 400.0, 200.0, MIN_THUMB);
        assert_eq!(thumb.min.y, 200.0);
    }

    #[test]
    fn thumb_has_a_minimum_and_a_clamped_travel() {
        let track = Rect::from_min_size(Pos2::ZERO, Vec2::new(8.0, 100.0));
        let thumb = scrollbar_thumb(track, 10.0, 10_000.0, 0.0, MIN_THUMB);
        assert_eq!(thumb.height(), MIN_THUMB);
        let thumb = scrollbar_thumb(track, 10.0, 10_000.0, 99_999.0, MIN_THUMB);
        assert!((thumb.max.y - track.max.y).abs() < 0.01);
    }

    #[test]
    fn content_that_fits_gets_no_bar() {
        let track = Rect::from_min_size(Pos2::ZERO, Vec2::new(8.0, 100.0));
        let thumb = scrollbar_thumb(track, 200.0, 100.0, 0.0, MIN_THUMB);
        assert_eq!(thumb.height(), 100.0);
    }

    #[test]
    fn scroll_output_reports_offset_and_content() {
        let ctx = egui::Context::default();
        let mut result = None;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            result = Some(scroll_area(
                ui,
                Id::NULL.with("page"),
                ScrollOpts::default(),
                |ui| {
                    for _ in 0..40 {
                        ui.add_space(20.0);
                    }
                },
            ));
        });
        output.drop_without_applying_deltas();
        let result = result.expect("scroll area returned");
        assert_eq!(result.offset, 0.0);
        assert!(result.content_height > 0.0);
    }
}
