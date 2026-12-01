//! Layout helpers from DESIGN.md, porting `ExpressiveAdaptive.kt`: column counts, column groups,
//! bleed, cover slots, edge fades and the readable inset.

use egui::{Color32, Mesh, Pos2, Rect, Ui, UiBuilder, Vec2, epaint::Vertex, epaint::WHITE_UV};

use crate::foundation::scheme_scope::scheme;
use crate::foundation::spacing::{columns, readable_inset};
use crate::shapes::{GROUP_GAP, GROUP_SPACING, group_item_shape};

/// How many song or collection columns fit in a pane. Ports `rowColumns`.
pub fn row_columns(pane: f32) -> usize {
    columns(pane - 48.0, 360.0, 12.0)
}

/// How many tile columns fit in a pane. Ports `tileColumns`.
pub fn tile_columns(pane: f32) -> usize {
    columns(pane - 48.0, 160.0, 12.0)
}

/// Lay items out in independent columns of group cells. Ports `columnGroupItems`.
///
/// Column `c` holds items `c · per_column` upwards; a line of the list is one cell from each
/// column. Rows that cross the viewport are virtualised, so a long list stays cheap.
pub fn column_group_items<T>(
    ui: &mut Ui,
    items: &[T],
    columns: usize,
    row_height: f32,
    mut cell: impl FnMut(&mut Ui, usize, &T),
) {
    let columns = columns.max(1);
    if items.is_empty() || !row_height.is_finite() || row_height <= 0.0 {
        return;
    }
    let colors = scheme(ui);
    let outer = ui.available_rect_before_wrap();
    let gap = if columns > 1 { GROUP_SPACING } else { 0.0 };
    let column_width =
        ((outer.width() - 32.0 - gap * (columns - 1) as f32) / columns as f32).max(0.0);
    let per_column = items.len().div_ceil(columns);
    let lines = per_column;
    let pitch = row_height + GROUP_GAP;
    let clip_top = ui.clip_rect().min.y;
    let first =
        (((clip_top - outer.min.y).max(0.0) / pitch).floor() as usize).min(lines.saturating_sub(1));
    let last = (((ui.clip_rect().max.y - outer.min.y).max(0.0) / pitch).ceil() as usize).min(lines);
    for line in first..last.max(first + 1) {
        for column in 0..columns {
            let index = column * per_column + line;
            let Some(item) = items.get(index) else {
                continue;
            };
            let x = outer.min.x + 16.0 + column as f32 * (column_width + gap);
            let y = outer.min.y + line as f32 * pitch;
            let rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(column_width, row_height));
            let index_in_column = line.min(per_column.saturating_sub(1));
            let radii = group_item_shape(index_in_column, per_column);
            ui.painter()
                .rect_filled(rect, radii.to_egui(), colors.surface_container);
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            child.set_width(column_width);
            cell(&mut child, index, item);
        }
    }
    ui.advance_cursor_after_rect(Rect::from_min_max(
        outer.min,
        egui::pos2(outer.max.x, outer.min.y + lines as f32 * pitch - GROUP_GAP),
    ));
}

/// Lay content out wider than the space it takes. Ports `Modifier.bleed`.
pub fn bleed<R>(ui: &mut Ui, start: f32, end: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let available = ui.available_rect_before_wrap();
    let rect = Rect::from_min_max(
        egui::pos2(available.min.x - start, available.min.y),
        egui::pos2(available.max.x + end, available.max.y),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    let result = add(&mut child);
    ui.advance_cursor_after_rect(available);
    result
}

/// The square a cover is drawn in so it fills a slot wider than it is tall. Ports `coverSlot`.
pub fn cover_slot(slot: Rect) -> Rect {
    let side = slot.width().max(slot.height()).max(0.0);
    Rect::from_center_size(slot.center(), Vec2::splat(side))
}

fn fade_mesh(rect: Rect, ground: Color32, top: bool, edge: f32) -> Mesh {
    let mut mesh = Mesh::default();
    if !(rect.width() > 0.0 && edge > 0.0) {
        return mesh;
    }
    let edge = edge.min(rect.height() * 0.5);
    let (near, far) = if top {
        (rect.min.y, rect.min.y + edge)
    } else {
        (rect.max.y, rect.max.y - edge)
    };
    let opaque = ground;
    let clear = Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), 0);
    let vertices = [
        Pos2::new(rect.min.x, near),
        Pos2::new(rect.max.x, near),
        Pos2::new(rect.min.x, far),
        Pos2::new(rect.max.x, far),
    ];
    let colors = [opaque, opaque, clear, clear];
    mesh.vertices
        .extend(vertices.into_iter().zip(colors).map(|(pos, color)| Vertex {
            pos,
            color,
            uv: WHITE_UV,
        }));
    mesh.indices.extend([0, 1, 2, 1, 3, 2]);
    mesh
}

/// Fade a scrolling column out at its top and bottom. Ports `Modifier.fadeEdges`.
///
/// `ground` is the colour behind the list; the caller passes it so the gradient ends in that tone.
pub fn fade_edges(ui: &mut Ui, rect: Rect, ground: Color32, edge: f32) {
    ui.painter().add(fade_mesh(rect, ground, true, edge));
    ui.painter().add(fade_mesh(rect, ground, false, edge));
}

/// Lay content out `amount` higher and take that much less height. Ports `Modifier.trimTop`.
pub fn trim_top<R>(ui: &mut Ui, amount: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let available = ui.available_rect_before_wrap();
    let rect = Rect::from_min_max(
        egui::pos2(available.min.x, available.min.y - amount),
        egui::pos2(available.max.x, available.max.y - amount),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    let result = add(&mut child);
    let used = (child.min_rect().height() - amount).max(0.0);
    ui.advance_cursor_after_rect(Rect::from_min_size(
        available.min,
        Vec2::new(available.width(), used),
    ));
    result
}

/// The side inset that keeps a page at most 720 wide. Ports `WindowLayout.readableInset`.
pub fn readable_padding(content_width: f32) -> f32 {
    readable_inset(content_width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_counts_match_the_three_frames() {
        assert_eq!(row_columns(864.0), 2);
        assert_eq!(row_columns(1184.0), 3);
        assert_eq!(row_columns(1504.0), 3);
        assert_eq!(tile_columns(864.0), 4);
        assert_eq!(tile_columns(1184.0), 6);
        assert_eq!(tile_columns(1504.0), 8);
    }

    #[test]
    fn readable_padding_uses_the_foundation_inset() {
        assert_eq!(readable_padding(864.0), 56.0);
        assert_eq!(readable_padding(1184.0), 216.0);
        assert_eq!(readable_padding(1504.0), 376.0);
    }

    #[test]
    fn a_cover_slot_is_square_and_centred() {
        let slot = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(200.0, 80.0));
        let cover = cover_slot(slot);
        assert_eq!(cover.size(), Vec2::splat(200.0));
        assert_eq!(cover.center(), slot.center());
    }

    #[test]
    fn fade_meshes_have_six_indices_and_four_vertices() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 600.0));
        let mesh = fade_mesh(rect, Color32::BLACK, true, 24.0);
        assert_eq!(mesh.indices.len(), 6);
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.vertices[0].color.a(), 255);
        assert_eq!(mesh.vertices[2].color.a(), 0);
        assert!(
            fade_mesh(rect, Color32::BLACK, true, 0.0)
                .vertices
                .is_empty()
        );
    }

    #[test]
    fn column_groups_put_each_column_in_its_own_group() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        let items = [0, 1, 2, 3, 4, 5];
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(864.0);
            let mut seen = Vec::new();
            column_group_items(ui, &items, 2, 64.0, |ui, index, item| {
                seen.push((index, *item, ui.max_rect().min.x));
            });
            assert_eq!(seen.len(), 6);
            let xs: Vec<f32> = seen.iter().map(|entry| entry.2).collect();
            assert!(xs.contains(&16.0));
            assert!(xs.iter().any(|x| *x > 400.0));
        })
        .drop_without_applying_deltas();
    }
}
