//! Loading and permission states from `ExpressiveStates.kt` (`ExpressiveLoading`).

use egui::{Id, Rect, Sense, Ui, UiBuilder, Vec2};

use crate::foundation::motion::LOADING_HOLD_MS;
use crate::foundation::scheme_scope::scheme;

use super::circular_progress;

/// A centred loading surface that holds its indicator back so a fast load shows nothing.
///
/// Ports `ExpressiveLoading`. `id` belongs to the screen that is loading, so the 400 ms hold starts
/// when that screen first draws. The response covers the available surface.
pub fn loading_state(ui: &mut Ui, id: Id) -> egui::Response {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let now = ui.input(|input| input.time);
    let first = ctx
        .data(|data| data.get_temp::<f64>(id.with("attic_kit::loading_since")))
        .unwrap_or(now);
    ctx.data_mut(|data| {
        data.insert_temp(id.with("attic_kit::loading_since"), first);
    });
    let available = ui.available_size();
    ui.painter()
        .rect_filled(ui.available_rect_before_wrap(), 0.0, colors.surface);
    let response = ui.allocate_response(available, Sense::hover());
    if now - first >= f64::from(LOADING_HOLD_MS / 1000.0) {
        let center = Rect::from_center_size(response.rect.center(), Vec2::splat(40.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(center));
        circular_progress(&mut child, None, false);
    } else {
        ctx.request_repaint();
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_indicator_waits_400_ms() {
        assert_eq!(LOADING_HOLD_MS, 400.0);
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let early = egui::RawInput {
            time: Some(1.0),
            ..Default::default()
        };
        ctx.run_ui(early, |ui| {
            ui.set_width(400.0);
            let response = loading_state(ui, Id::NULL.with("load"));
            assert_eq!(response.rect.width(), 400.0);
        })
        .drop_without_applying_deltas();
        let late = egui::RawInput {
            time: Some(1.5),
            ..Default::default()
        };
        let output = ctx.run_ui(late, |ui| {
            ui.set_width(400.0);
            loading_state(ui, Id::NULL.with("load"));
        });
        assert!(!output.shapes.is_empty());
        output.drop_without_applying_deltas();
    }
}
