//! Symbols, the mark and the wordmark.
//!
//! Symbols are glyphs of the bundled Material Symbols Rounded font. The mark is the Headroom mark:
//! one even-odd path in a 36 by 51.5 box, tessellated once into a mesh and tinted at each draw.

use std::sync::LazyLock;

use egui::epaint::Vertex;
use egui::{Color32, Mesh, Pos2, Rect, Response, Ui, pos2, vec2};

use crate::foundation::scheme_scope::scheme;
use crate::foundation::text::TextStyle;
use crate::symbols::{self, Symbol};

/// The mark's bounding box, in its own units.
pub const MARK_WIDTH: f32 = 36.0;
/// The mark's bounding box, in its own units.
pub const MARK_HEIGHT: f32 = 51.5;
const MARK_STEPS: usize = 256;

/// Draw one Material symbol in a `size` by `size` square.
///
/// The family follows `filled`; the optical size follows the glyph's drawn size (20 below 24, 24
/// below 40, 40 from there). The glyph is not interactive; a caller that needs a tooltip adds one.
pub fn symbol(ui: &mut Ui, symbol: Symbol, size: f32, filled: bool, tint: Color32) -> Response {
    ui.add(egui::Label::new(symbol_job(symbol, size, filled, tint)).selectable(false))
}

/// The single-glyph layout job a symbol paints with.
pub fn symbol_job(
    symbol: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
) -> egui::epaint::text::LayoutJob {
    symbols::layout_job(symbol, filled, size, tint, 400)
}

/// Draw the mark `size` tall, `size · 36 / 51.5` wide, in one colour.
///
/// A justified layout may hand the mark more space than it asked for. The mesh keeps its own size
/// and is centred in that space; only the response covers the whole slot.
pub fn mark(ui: &mut Ui, size: f32, tint: Color32) -> Response {
    let desired_size = vec2(size * MARK_WIDTH / MARK_HEIGHT, size);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
    ui.painter().add(tinted_mark_mesh(rect, tint));
    response
}

/// The mark's even-odd mesh in its own 36 by 51.5 units, coloured white.
///
/// A scanline triangulation pairs crossings of the cabinet and the three circles, which gives the
/// same even-odd result as the SVG fill rule: the cabinet with two circular holes and a filled
/// dust cap inside the larger one.
pub fn mark_mesh() -> &'static Mesh {
    static MESH: LazyLock<Mesh> = LazyLock::new(build_mark_mesh);
    &MESH
}

fn tinted_mark_mesh(rect: Rect, tint: Color32) -> Mesh {
    let mut mesh = mark_mesh().clone();
    let sx = rect.width() / MARK_WIDTH;
    let sy = rect.height() / MARK_HEIGHT;
    for vertex in &mut mesh.vertices {
        vertex.pos = pos2(
            rect.min.x + vertex.pos.x * sx,
            rect.min.y + vertex.pos.y * sy,
        );
        vertex.color = tint;
    }
    mesh
}

/// The mark, 10 points after it, and a one-line text in the given style, centred vertically.
pub fn wordmark(ui: &mut Ui, text: &str, style: TextStyle, mark_size: f32) -> Response {
    let tint = scheme(ui).primary;
    ui.horizontal(|ui| {
        mark(ui, mark_size, tint);
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(crate::foundation::text::text_job(
                style,
                text,
                tint,
                f32::INFINITY,
                1,
                egui::Align::LEFT,
            ))
            .selectable(false),
        );
    })
    .response
}

/// The cabinet, woofer, dust cap and tweeter, as crossings of a horizontal line.
fn crossings(y: f32) -> Vec<f32> {
    let mut xs = Vec::with_capacity(8);
    // Cabinet: (0, 51.5), (0, 20.78), (36, 0), (36, 51.5).
    let edges: [[(f32, f32); 2]; 4] = [
        [(0.0, 51.5), (0.0, 20.78)],
        [(0.0, 20.78), (36.0, 0.0)],
        [(36.0, 0.0), (36.0, 51.5)],
        [(36.0, 51.5), (0.0, 51.5)],
    ];
    for [(x0, y0), (x1, y1)] in edges {
        if y >= y0.min(y1) && y < y0.max(y1) && y0 != y1 {
            xs.push(x0 + (y - y0) / (y1 - y0) * (x1 - x0));
        }
    }
    circle_crossings(&mut xs, y, 18.0, 33.5, 12.0);
    circle_crossings(&mut xs, y, 18.0, 33.5, 4.8);
    circle_crossings(&mut xs, y, 25.8, 15.0, 3.8);
    xs.sort_by(f32::total_cmp);
    xs
}

fn circle_crossings(xs: &mut Vec<f32>, y: f32, cx: f32, cy: f32, radius: f32) {
    let dy = y - cy;
    if dy.abs() < radius {
        let dx = (radius * radius - dy * dy).sqrt();
        xs.push(cx - dx);
        xs.push(cx + dx);
    }
}

fn build_mark_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    mesh.reserve_vertices(2 * MARK_STEPS * 8);
    mesh.reserve_triangles(MARK_STEPS * 8);
    let step = MARK_HEIGHT / MARK_STEPS as f32;
    for row in 0..MARK_STEPS {
        let y0 = row as f32 * step;
        let y1 = y0 + step;
        let top = crossings(y0);
        let bottom = crossings(y1);
        let (top, bottom) = if top.len() == bottom.len() && !top.is_empty() {
            (top, bottom)
        } else {
            let mid = crossings(y0 + step * 0.5);
            (mid.clone(), mid)
        };
        for pair in top.as_chunks::<2>().0.iter().zip(bottom.as_chunks::<2>().0) {
            let (t0, t1) = (pair.0[0], pair.0[1]);
            let (b0, b1) = (pair.1[0], pair.1[1]);
            let base = mesh.vertices.len() as u32;
            for pos in [pos2(t0, y0), pos2(t1, y0), pos2(b0, y1), pos2(b1, y1)] {
                mesh.vertices.push(Vertex {
                    pos,
                    uv: egui::epaint::WHITE_UV,
                    color: Color32::WHITE,
                });
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    mesh
}

/// The four outline points of an even-odd crossing at a given height, for tests.
#[doc(hidden)]
pub fn mark_crossings(y: f32) -> Vec<Pos2> {
    crossings(y).into_iter().map(|x| pos2(x, y)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_geometry_has_the_documented_contours() {
        // Half way down the woofer: cabinet, woofer and dust cap crossings.
        let middle = crossings(33.5);
        assert_eq!(middle.len(), 6);
        assert!((middle[0]).abs() < 0.01);
        assert!((middle[1] - 6.0).abs() < 0.01);
        assert!((middle[2] - 13.2).abs() < 0.01);
        assert!((middle[3] - 22.8).abs() < 0.01);
        assert!((middle[4] - 30.0).abs() < 0.01);
        assert!((middle[5] - 36.0).abs() < 0.01);
        // At the tweeter's centre only the cabinet and the tweeter are crossed.
        let top = crossings(15.0);
        assert_eq!(top.len(), 4);
        assert!((top[1] - 22.0).abs() < 0.01);
        assert!((top[2] - 29.6).abs() < 0.01);
    }

    #[test]
    fn mark_mesh_is_built_once_and_fits_the_box() {
        let mesh = mark_mesh();
        assert!(mesh.triangles().count() > 100);
        for vertex in &mesh.vertices {
            assert!(vertex.pos.x >= -0.01 && vertex.pos.x <= MARK_WIDTH + 0.01);
            assert!(vertex.pos.y >= -0.01 && vertex.pos.y <= MARK_HEIGHT + 0.01);
        }
    }

    #[test]
    fn mark_keeps_its_ratio_in_a_justified_layout() {
        let ctx = egui::Context::default();
        let slot = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 120.0));
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(slot),
                ..Default::default()
            },
            |ui| {
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(slot).layout(
                        egui::Layout::centered_and_justified(egui::Direction::TopDown),
                    ),
                    |ui| {
                        let response = mark(ui, 48.0, Color32::WHITE);
                        assert_eq!(slot, response.rect);
                    },
                );
            },
        );
        let bounds = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(1, bounds.len());
        let bounds = bounds[0];
        assert!((bounds.width() / bounds.height() - MARK_WIDTH / MARK_HEIGHT).abs() < 0.001);
        assert!((bounds.height() - 48.0).abs() < 0.001);
        assert!((bounds.center() - slot.center()).length() < 0.001);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn symbols_resolve_their_faces_and_optical_sizes() {
        use crate::symbols::optical_size_for;
        assert_eq!(optical_size_for(18.0), 20);
        assert_eq!(optical_size_for(24.0), 24);
        assert_eq!(optical_size_for(40.0), 40);
        let job = symbol_job(Symbol::QueueMusic, 24.0, true, Color32::RED);
        assert!(job.text.chars().count() == 1);
        assert_eq!(job.sections[0].format.color, Color32::RED);
        assert_eq!(job.sections[0].format.font_id.size, 24.0);
        assert!(crate::typography::TYPE_SCALE.body_medium.font_id().size > 0.0);
    }
}
