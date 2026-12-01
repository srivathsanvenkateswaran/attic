//! Material's plain progress indicators, kept here so nothing falls between chapters.
//! Ports `PlayControls.kt` (`LinearProgress`, `CircularProgress`).

use std::f32::consts::{PI, TAU};

use egui::{Pos2, Rect, Sense, Ui, Vec2};

use crate::foundation::scheme_scope::scheme;
use crate::shapes::stroke_open_path;

const GAP: f32 = 4.0;
const STROKE: f32 = 4.0;
const INDETERMINATE_MS: f32 = 1333.0;

/// The active line, the remaining track and the stop dot of a linear indicator.
pub fn linear_progress_parts(width: f32, fraction: f32) -> (Rect, Rect, Pos2) {
    let width = width.max(0.0);
    let fraction = fraction.clamp(0.0, 1.0);
    let done = width * fraction;
    let mid = 2.0;
    let active = Rect::from_min_max(Pos2::new(0.0, mid), Pos2::new(done, mid));
    let track_start = if done > 0.0 {
        (done + GAP).min(width)
    } else {
        0.0
    };
    let track = Rect::from_min_max(
        Pos2::new(track_start, mid),
        Pos2::new(width.max(track_start), mid),
    );
    (active, track, Pos2::new(width - 2.0, mid))
}

/// A 4 point line in `primary`, a 4 gap, and the rest in `secondaryContainer`. Ports `LinearProgress`.
pub fn linear_progress(ui: &mut Ui, fraction: f32) -> egui::Response {
    let response = ui.allocate_response(Vec2::new(ui.available_width(), 4.0), Sense::hover());
    let rect = response.rect;
    let colors = scheme(ui);
    let (active, track, dot) = linear_progress_parts(rect.width(), fraction);
    let shift = |p: Pos2| Pos2::new(rect.min.x + p.x, rect.min.y + p.y);
    if active.width() > 0.0 {
        ui.painter().line_segment(
            [shift(active.min), shift(active.max)],
            egui::Stroke::new(STROKE, colors.primary),
        );
    }
    if track.width() > 0.0 {
        ui.painter().line_segment(
            [shift(track.min), shift(track.max)],
            egui::Stroke::new(STROKE, colors.secondary_container),
        );
    }
    ui.painter().circle_filled(shift(dot), 2.0, colors.primary);
    response
}

/// The points of a stroke arc from 12 o'clock, with a 4 point gap at each end.
///
/// A fraction of 1 draws a nearly complete circle; a fraction of 0 draws nothing.
pub fn circular_sweep(center: Pos2, diameter: f32, fraction: f32) -> Vec<Pos2> {
    let diameter = diameter.max(0.0);
    let fraction = fraction.clamp(0.0, 1.0);
    let circumference = PI * diameter;
    if circumference <= 0.0 || fraction <= 0.0 {
        return Vec::new();
    }
    let gap_angle = (GAP / circumference) * TAU;
    let sweep = fraction * TAU - 2.0 * gap_angle;
    if sweep <= 0.0 {
        return Vec::new();
    }
    let steps = (sweep * diameter * 0.5 / 1.5).ceil().max(2.0) as usize;
    let start = -PI * 0.5 + gap_angle;
    let radius = diameter * 0.5 - STROKE * 0.5;
    (0..=steps)
        .map(|i| {
            let angle = start + sweep * i as f32 / steps as f32;
            Pos2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

/// The indeterminate arc sweeps between 10% and 75% and back once every 1333 ms.
pub fn circular_sweep_fraction(time_ms: f32) -> f32 {
    if !time_ms.is_finite() {
        return 0.1;
    }
    let phase = (time_ms.rem_euclid(INDETERMINATE_MS)) / INDETERMINATE_MS;
    let up = if phase <= 0.5 {
        phase * 2.0
    } else {
        (1.0 - phase) * 2.0
    };
    0.1 + 0.65 * up
}

/// A 40 or 24 point circular indicator, determinate or indeterminate. Ports `CircularProgress`.
pub fn circular_progress(ui: &mut Ui, fraction: Option<f32>, small: bool) -> egui::Response {
    let colors = scheme(ui);
    let size = if small { 24.0 } else { 40.0 };
    let response = ui.allocate_response(Vec2::splat(size), Sense::hover());
    let rect = response.rect;
    let center = rect.center();
    let fraction = fraction
        .unwrap_or_else(|| circular_sweep_fraction((ui.input(|input| input.time) * 1000.0) as f32));
    let rest = circular_sweep(center, size, 1.0);
    if rest.len() >= 2 {
        stroke_open_path(
            ui.painter(),
            &rest,
            egui::epaint::PathStroke::new(STROKE, colors.secondary_container),
        );
    }
    let done = circular_sweep(center, size, fraction);
    if done.len() >= 2 {
        stroke_open_path(
            ui.painter(),
            &done,
            egui::epaint::PathStroke::new(STROKE, colors.primary),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_parts_start_at_the_edge_and_leave_a_gap() {
        let (active, track, _dot) = linear_progress_parts(200.0, 0.5);
        assert_eq!(active.max.x, 100.0);
        assert_eq!(track.min.x, 104.0);
        assert_eq!(track.max.x, 200.0);
        let (active, track, _) = linear_progress_parts(200.0, 0.0);
        assert_eq!(active.width(), 0.0);
        assert_eq!(track.min.x, 0.0);
        let (_, _, dot) = linear_progress_parts(200.0, 1.0);
        assert_eq!(dot.x, 198.0);
    }

    #[test]
    fn an_arc_starts_at_twelve_oclock_and_ends_at_the_fraction() {
        let points = circular_sweep(Pos2::ZERO, 40.0, 0.25);
        assert!(points.len() >= 2);
        assert!(points[0].y < 0.0, "the arc begins above the centre");
        assert!(points[0].x.abs() < 5.0, "the arc begins near 12 o'clock");
        assert!(points.last().is_some_and(|p| p.x > 0.0));
        assert!(circular_sweep(Pos2::ZERO, 40.0, 0.0).is_empty());
        assert!(circular_sweep(Pos2::ZERO, 0.0, 0.5).is_empty());
    }

    #[test]
    fn the_indeterminate_sweep_stays_between_ten_and_seventy_five_percent() {
        assert!((circular_sweep_fraction(0.0) - 0.1).abs() < 0.001);
        assert!((circular_sweep_fraction(666.5) - 0.75).abs() < 0.001);
        assert!((circular_sweep_fraction(1333.0) - 0.1).abs() < 0.001);
        for step in 0..200 {
            let value = circular_sweep_fraction(step as f32 * 10.0);
            assert!((0.1..=0.75).contains(&value));
        }
    }

    #[test]
    fn the_ring_arcs_are_open_paths() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            circular_progress(ui, Some(0.07), false);
        });
        let closed: Vec<bool> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Path(path) => Some(path.closed),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        assert_eq!(closed.len(), 2, "the track and the done arc");
        assert!(closed.iter().all(|c| !c), "an arc must not join its ends");
    }

    #[test]
    fn both_progress_indicators_render() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            assert_eq!(linear_progress(ui, 0.4).rect.height(), 4.0);
            assert_eq!(circular_progress(ui, Some(0.5), false).rect.width(), 40.0);
            assert_eq!(circular_progress(ui, None, true).rect.width(), 24.0);
        });
        assert!(!output.shapes.is_empty());
        output.drop_without_applying_deltas();
    }
}
