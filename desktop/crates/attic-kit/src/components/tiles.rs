//! Port of DESIGN.md's Tiles section and the tile parts of `ExpressiveHome.kt` and
//! `ExpressiveSearch.kt`. Components here take plain values and closures; they never read app state.
//!
//! The art slots are generic closures: [`tile`], [`recap_card`] and [`browse_tile`] draw whatever
//! the caller passes. Tiles that own their art use [`covers`], and the playing wave comes from
//! [`play_controls`] so both styles read the same tokens.

use egui::containers::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, Event, Id, Key, Layout, Pos2, Rect, Response, Sense, TextureId,
    Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::components::covers::{self, CoverShape};
use crate::components::play_controls::now_playing_wave;
use crate::foundation;
use crate::foundation::motion::SCROLL_SETTLE_MS;
use crate::foundation::spacing::{columns, space};
use crate::shapes::{self, CornerRadii};
use crate::typography::{TypeStyle, font_name_for};
use crate::{Symbol, TextStyle};

/// egui treats `usize::MAX` as "do not wrap"; one less wraps with no practical line limit.
const WRAP_ALL_LINES: usize = usize::MAX - 1;

/// The options of [`tile`], porting `Tile`'s named parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileOpts {
    /// The column's width. `None` fills the cell it is laid out in.
    pub width: Option<f32>,
    /// Centre the art and title, as Android's artist tile does.
    pub artist: bool,
    /// Mark the tile as the song that is playing.
    pub now: bool,
    /// Whether the now-playing wave moves.
    pub playing: bool,
    /// How many lines the title may take.
    pub title_lines: usize,
    /// Whether a right click should open the song menu.
    pub has_menu: bool,
}

impl Default for TileOpts {
    fn default() -> Self {
        Self {
            width: Some(148.0),
            artist: false,
            now: false,
            playing: false,
            title_lines: 1,
            has_menu: false,
        }
    }
}

/// The options of [`hero_carousel`], from Home's height rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeroOpts {
    /// The height of every slot.
    pub height: f32,
    /// The width of a large slot, and of the caption box.
    pub preferred_item_width: f32,
}

impl Default for HeroOpts {
    fn default() -> Self {
        Self {
            height: 200.0,
            preferred_item_width: 260.0,
        }
    }
}

/// A carousel picture: one cover or a mosaic of four covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeroArt {
    /// A cover, or no art at all.
    Cover(Option<TextureId>),
    /// A mosaic of four covers, in reading order.
    Mosaic([TextureId; 4]),
}

// ---------------------------------------------------------------------------
// Pure layout
// ---------------------------------------------------------------------------

/// `browseColumns` for Search: cells at least 180 wide, 8 between them.
pub fn browse_columns(pane: f32) -> usize {
    columns(
        pane - 2.0 * space::PAGE_MARGIN,
        space::BROWSE_MIN,
        space::CHIP_GAP,
    )
}

/// The cell width and row gap of [`tile_grid`] for `columns` cells across `available` points.
///
/// `available` is the grid's own width, after the page's margins; the 12 point column gaps are the
/// only insets taken out here.
pub fn tile_grid_geometry(available: f32, columns: usize) -> (f32, f32) {
    let columns = columns.max(1) as f32;
    let insets = (columns - 1.0) * space::SHELF_GAP;
    let cell = ((available - insets) / columns).max(0.0);
    let row_gap = if columns >= 3.0 {
        space::GRID_ROW_GAP
    } else {
        20.0
    };
    (cell, row_gap)
}

/// The height of a tile: a square of `width`, 8, the title lines and the subtitle.
pub fn tile_height(width: f32, title_lines: usize, subtitle: bool) -> f32 {
    let title = (title_lines.max(1) as f32) * 20.0;
    let subtitle = if subtitle { 16.0 } else { 0.0 };
    width.max(0.0) + 8.0 + title + subtitle
}

/// How far a shelf moves for one click of a scroll button.
///
/// The step is the viewport less one tile and its gap, snapped out to a tile boundary at least one
/// pitch away.
pub fn shelf_step(viewport: f32, tile_width: f32) -> f32 {
    let pitch = tile_width + space::SHELF_GAP;
    if !pitch.is_finite() || pitch <= 0.0 {
        return 0.0;
    }
    let wanted = viewport - pitch;
    let steps = if wanted > 0.0 {
        (wanted / pitch).round().max(1.0)
    } else {
        1.0
    };
    steps * pitch
}

/// Desktop's instant-mix grid: three equal columns, filled row by row.
pub const INSTANT_MIX_COLUMNS: usize = 3;

/// The number of rows the instant-mix grid needs for `count` pills.
pub fn instant_mix_rows(count: usize) -> usize {
    count.div_ceil(INSTANT_MIX_COLUMNS)
}

/// The width of one pill in an instant-mix grid of `available` points, after the 12 point page
/// insets and with 8 point gaps.
pub fn instant_mix_cell(available: f32) -> f32 {
    let insets = (INSTANT_MIX_COLUMNS as f32 - 1.0) * space::CHIP_GAP;
    ((available - insets) / INSTANT_MIX_COLUMNS as f32).max(0.0)
}

/// The nearest carousel rest position: whole pitches, with the end counted as a rest.
pub fn hero_rest_position(offset: f32, pitch: f32, max_offset: f32) -> f32 {
    if !pitch.is_finite() || pitch <= 0.0 {
        return 0.0;
    }
    let steps = if offset.is_finite() {
        (offset / pitch).round().max(0.0)
    } else {
        0.0
    };
    (steps * pitch).min(max_offset.max(0.0)).max(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Arrangement {
    priority: f32,
    large: f32,
    large_count: usize,
    medium: f32,
    medium_count: usize,
    small: f32,
    small_count: usize,
}

// The argument list follows the formula in DESIGN.md, one value per named term.
#[allow(clippy::too_many_arguments)]
fn fit(
    priority: f32,
    width: f32,
    target_l: f32,
    target_m: f32,
    target_s: f32,
    n_l: usize,
    n_m: usize,
    n_s: usize,
) -> Arrangement {
    let space_left = width - (n_l + n_m + n_s).saturating_sub(1) as f32 * 8.0;
    let mut small = target_s;
    let delta = space_left - (target_l * n_l as f32 + target_m * n_m as f32 + small * n_s as f32);
    if n_s > 0 && delta > 0.0 {
        small += (delta / n_s as f32).min(56.0 - small);
    }
    if n_s > 0 && delta < 0.0 {
        small += (delta / n_s as f32).max(40.0 - small);
    }
    if n_s == 0 {
        small = 0.0;
    }
    let denom = n_l as f32 + n_m as f32 * 0.5;
    let mut large = if denom > 0.0 {
        (space_left - (n_s as f32 + n_m as f32 * 0.5) * small) / denom
    } else {
        target_l
    };
    let mut medium = (large + small) * 0.5;
    if n_m > 0 && large != target_l {
        let adjust = (target_l - large) * n_l as f32;
        let give = adjust.abs().min(medium * 0.1 * n_m as f32);
        if adjust > 0.0 {
            medium -= give / n_m as f32;
            large += give / n_l as f32;
        } else {
            medium += give / n_m as f32;
            large -= give / n_l as f32;
        }
    }
    Arrangement {
        priority,
        large,
        large_count: n_l,
        medium,
        medium_count: n_m,
        small,
        small_count: n_s,
    }
}

fn cost(a: Arrangement, target_l: f32) -> f32 {
    let ordered = if a.medium_count > 0 && a.small_count > 0 {
        a.large > a.medium && a.medium > a.small
    } else if a.small_count > 0 {
        a.large > a.small
    } else {
        true
    };
    if !ordered || !a.large.is_finite() {
        f32::INFINITY
    } else {
        (target_l - a.large).abs() * a.priority
    }
}

fn arrangement_search(
    width: f32,
    target_l: f32,
    target_m: f32,
    target_s: f32,
    small_counts: &[usize],
    medium_counts: &[usize],
) -> Arrangement {
    let max_small = small_counts.iter().copied().max().unwrap_or(0);
    let max_medium = medium_counts.iter().copied().max().unwrap_or(0);
    let lo = (((width - target_m * max_medium as f32 - 56.0 * max_small as f32) / target_l).floor()
        as isize)
        .max(1);
    let hi = (width / target_l).ceil() as isize;
    let mut best: Option<Arrangement> = None;
    let mut priority = 1.0_f32;
    for large_count in (lo..=hi).rev() {
        for &medium_count in medium_counts {
            for &small_count in small_counts {
                let a = fit(
                    priority,
                    width,
                    target_l,
                    target_m,
                    target_s,
                    large_count as usize,
                    medium_count,
                    small_count,
                );
                if best.is_none_or(|b| cost(a, target_l) < cost(b, target_l)) {
                    best = Some(a);
                    if cost(a, target_l) == 0.0 {
                        return a;
                    }
                }
                priority += 1.0;
            }
        }
    }
    best.unwrap_or_else(|| fit(1.0, width, target_l, target_m, target_s, 1, 0, 0))
}

/// Material's multi-browse arrangement, as `hero_arrangement` in DESIGN.md.
///
/// Returns `(large_width, large_count, medium_width, medium_count, small_width, small_count)`.
pub fn hero_arrangement(
    width: f32,
    preferred: f32,
    count: usize,
) -> (f32, usize, f32, usize, f32, usize) {
    let width = width.max(1.0);
    let target_l = preferred.min(width).max(1.0);
    let target_s = (target_l / 3.0).clamp(40.0, 56.0);
    let target_m = (target_l + target_s) * 0.5;
    let small_counts: &[usize] = if width < 80.0 { &[] } else { &[1] };
    let medium_counts: &[usize] = &[1, 0];
    let best = arrangement_search(
        width,
        target_l,
        target_m,
        target_s,
        small_counts,
        medium_counts,
    );
    let slots = best.large_count + best.medium_count + best.small_count;
    let best = if slots > count {
        // Take the small slot away first; a medium one goes only while more than one remains.
        let small = best.small_count.min(slots - count);
        let mut medium = best.medium_count;
        let mut surplus = slots - count - small;
        if surplus > 0 && medium > 1 {
            let removed = surplus.min(medium - 1);
            medium -= removed;
            surplus -= removed;
        }
        if surplus > 0 {
            medium = medium.saturating_sub(surplus);
        }
        let fixed_small: &[usize] = if small > 0 { &[small] } else { &[] };
        let mut revised =
            arrangement_search(width, target_l, target_m, target_s, fixed_small, &[medium]);
        if revised.large_count + revised.medium_count + revised.small_count > count {
            revised = fit(
                1.0,
                width,
                target_l,
                target_m,
                target_s,
                count.max(1),
                medium,
                small,
            );
        }
        revised
    } else {
        best
    };
    let slots = best.large_count + best.medium_count + best.small_count;
    if slots > count {
        // Fewer items than slots leave empty space at the end. Keep each item at the preferred
        // size instead of stretching the last slot across the whole carousel.
        let count = count.max(1);
        let fit = (width - (count - 1) as f32 * 8.0) / count as f32;
        return (target_l.min(fit).max(1.0), count, 0.0, 0, 0.0, 0);
    }
    (
        best.large,
        best.large_count,
        best.medium,
        best.medium_count,
        best.small,
        best.small_count,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct KeyLine {
    size: f32,
    m: f32,
    u: f32,
}

fn keylines(slots: &[f32], first_large: usize, first_large_left: f32, pitch: f32) -> Vec<KeyLine> {
    if slots.is_empty() || first_large >= slots.len() {
        return Vec::new();
    }
    let mut centers = vec![0.0_f32; slots.len()];
    centers[first_large] = first_large_left + slots[first_large] * 0.5;
    for i in (first_large + 1)..slots.len() {
        centers[i] = centers[i - 1] + (slots[i - 1] + slots[i]) * 0.5 + 8.0;
    }
    for i in (0..first_large).rev() {
        centers[i] = centers[i + 1] - (slots[i] + slots[i + 1]) * 0.5 - 8.0;
    }
    let first_u = centers[first_large];
    slots
        .iter()
        .zip(centers)
        .enumerate()
        .map(|(i, (&size, m))| KeyLine {
            size,
            m,
            u: first_u + (i as f32 - first_large as f32) * pitch,
        })
        .collect()
}

fn blend_keys(a: &[KeyLine], b: &[KeyLine], t: f32) -> Vec<KeyLine> {
    let t = t.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(a.len().max(b.len()));
    for i in 0..a.len().max(b.len()) {
        let from = a
            .get(i)
            .copied()
            .or_else(|| a.last().copied())
            .unwrap_or(KeyLine {
                size: 0.0,
                m: 0.0,
                u: 0.0,
            });
        let to = b
            .get(i)
            .copied()
            .or_else(|| b.last().copied())
            .unwrap_or(from);
        out.push(KeyLine {
            size: from.size + (to.size - from.size) * t,
            m: from.m + (to.m - from.m) * t,
            u: from.u + (to.u - from.u) * t,
        });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HeroMask {
    index: usize,
    rect: Rect,
    radius: f32,
    width: f32,
}

fn hero_masks(
    width: f32,
    height: f32,
    count: usize,
    offset: f32,
    arrangement: (f32, usize, f32, usize, f32, usize),
) -> Vec<HeroMask> {
    let (large, n_l, medium, n_m, small, n_s) = arrangement;
    if count == 0 || !width.is_finite() || width <= 0.0 {
        return Vec::new();
    }
    let pitch = large + 8.0;
    let s_max = (count as f32 * large + (count.saturating_sub(1)) as f32 * 8.0 - width).max(0.0);
    let offset = offset.clamp(0.0, s_max);
    let mut sizes = vec![10.0_f32];
    for _ in 0..n_l {
        sizes.push(large);
    }
    if n_m > 0 {
        sizes.push(medium);
    }
    if n_s > 0 {
        sizes.push(small);
    }
    sizes.push(10.0);
    let k0 = keylines(&sizes, 1, 0.0, pitch);
    let mut keys = k0.clone();
    if n_s > 0 {
        let mut sizes1 = vec![10.0_f32, small];
        for _ in 0..n_l {
            sizes1.push(large);
        }
        if n_m > 0 {
            sizes1.push(medium);
        }
        sizes1.push(10.0);
        let k1 = keylines(&sizes1, 2, small + 8.0, pitch);
        let shift1 = small + 8.0;
        let shift2 = if n_m > 0 { medium + 8.0 } else { 0.0 };
        let shift = shift1 + shift2;
        let start = (s_max - shift).max(0.0);
        if offset > start && shift > 0.0 {
            let t = (offset - start) / (s_max - start).max(1.0);
            let p1 = shift1 / shift;
            if n_m > 0 {
                let mut sizes2 = vec![10.0_f32, small, medium];
                for _ in 0..n_l {
                    sizes2.push(large);
                }
                sizes2.push(10.0);
                let k2 = keylines(&sizes2, 3, small + 8.0 + medium + 8.0, pitch);
                keys = if t <= p1 {
                    blend_keys(&k0, &k1, t / p1.max(0.0001))
                } else {
                    blend_keys(&k1, &k2, (t - p1) / (1.0 - p1).max(0.0001))
                };
            } else {
                keys = blend_keys(&k0, &k1, t);
            }
        }
    }
    if keys.len() < 2 {
        return Vec::new();
    }
    let first_u = keys.first().map_or(0.0, |k| k.u);
    let last_u = keys.last().map_or(0.0, |k| k.u);
    let mut out = Vec::new();
    for i in 0..count {
        let u = i as f32 * pitch + large * 0.5 - offset;
        if u < first_u || u > last_u {
            continue;
        }
        let mut before = keys[0];
        let mut after = keys[keys.len() - 1];
        for pair in keys.windows(2) {
            if u >= pair[0].u && u <= pair[1].u {
                before = pair[0];
                after = pair[1];
                break;
            }
        }
        let t = if before == after {
            0.0
        } else {
            (u - before.u) / (after.u - before.u)
        };
        let item_width = (before.size + (after.size - before.size) * t).max(0.0);
        let center_x = before.m + (after.m - before.m) * t;
        let rect = Rect::from_center_size(pos2(center_x, height * 0.5), vec2(item_width, height));
        if rect.max.x < 0.0 || rect.min.x > width {
            continue;
        }
        out.push(HeroMask {
            index: i,
            rect,
            radius: 28.0f32.min(item_width * 0.5),
            width: item_width,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Drawing helpers private to this module
// ---------------------------------------------------------------------------

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * alpha.clamp(0.0, 1.0)).round() as u8,
    )
}

/// Paint kit text inside an exact rect without moving the caller's cursor.
fn paint_text(
    ui: &Ui,
    style: TextStyle,
    text: &str,
    color: Color32,
    rect: Rect,
    align: Align,
    max_lines: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let job = foundation::text_job(style, text, color, rect.width(), max_lines, align);
    let galley = ui.painter().layout_job(job);
    let top = if max_lines == 1 {
        rect.min.y + (rect.height() - galley.rect.height()) * 0.5
    } else {
        rect.min.y
    };
    // A centred job's glyphs sit around x = 0, so it is painted at the rect's centre.
    let x = if align == Align::Center {
        rect.center().x
    } else {
        rect.min.x
    };
    ui.painter().galley(pos2(x, top), galley, color);
}

/// Paint kit text centred in an exact rect. `LayoutJob::halign` only applies to a `Label`, so a
/// galley painted directly needs its x set from the laid-out width.
fn paint_text_centered(
    ui: &Ui,
    style: TextStyle,
    text: &str,
    color: Color32,
    rect: Rect,
    max_lines: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let job = foundation::text_job(style, text, color, rect.width(), max_lines, Align::Center);
    let galley = ui.painter().layout_job(job);
    // egui places a centred job's glyphs around x = 0, so the paint position is the target centre.
    let x = rect.center().x;
    let y = rect.center().y - galley.rect.height() * 0.5;
    ui.painter().galley(pos2(x, y), galley, color);
}

/// Draw an art closure at an exact rect without moving the caller's cursor.
fn place_art(ui: &mut Ui, rect: Rect, art: impl FnOnce(&mut Ui, f32)) {
    let _ = ui.place(rect, |ui: &mut Ui| {
        art(ui, rect.width());
        ui.allocate_response(Vec2::ZERO, Sense::hover())
    });
}

fn paint_edge_fade(
    painter: &egui::Painter,
    rect: Rect,
    ground: Color32,
    strength: f32,
    at_start: bool,
) {
    let strength = strength.clamp(0.0, 1.0);
    if strength <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let band = 24.0f32.min(rect.width());
    let fade = if at_start {
        Rect::from_min_size(rect.min, vec2(band, rect.height()))
    } else {
        Rect::from_min_size(
            pos2(rect.max.x - band, rect.min.y),
            vec2(band, rect.height()),
        )
    };
    let alpha = |t: f32| {
        let fraction = if at_start { t } else { 1.0 - t };
        with_alpha(ground, strength * (1.0 - fraction)).a()
    };
    let vertices = vec![
        Vertex {
            pos: fade.min,
            uv: WHITE_UV,
            color: Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), alpha(0.0)),
        },
        Vertex {
            pos: pos2(fade.max.x, fade.min.y),
            uv: WHITE_UV,
            color: Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), alpha(1.0)),
        },
        Vertex {
            pos: pos2(fade.min.x, fade.max.y),
            uv: WHITE_UV,
            color: Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), alpha(0.0)),
        },
        Vertex {
            pos: fade.max,
            uv: WHITE_UV,
            color: Color32::from_rgba_unmultiplied(ground.r(), ground.g(), ground.b(), alpha(1.0)),
        },
    ];
    let mut mesh = Mesh {
        vertices,
        ..Default::default()
    };
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(mesh);
}

fn scroll_buttons(
    ui: &mut Ui,
    id: Id,
    viewport: Rect,
    center_y: f32,
    hidden_start: bool,
    hidden_end: bool,
    over: bool,
) -> (Response, bool, bool) {
    let ctx = ui.ctx().clone();
    let alpha_back = foundation::animate_alpha(&ctx, id.with("back_alpha"), over && hidden_start);
    let alpha_forward =
        foundation::animate_alpha(&ctx, id.with("forward_alpha"), over && hidden_end);
    let scheme = foundation::scheme(ui);
    let mut result = ui.interact(Rect::NOTHING, id.with("none"), Sense::hover());
    let mut back_clicked = false;
    let mut forward_clicked = false;
    if hidden_start {
        let center = pos2(viewport.min.x + 28.0, center_y);
        let circle = Rect::from_center_size(center, vec2(40.0, 40.0));
        let visible = over && alpha_back > 0.001;
        let response = ui.interact(
            if visible { circle } else { Rect::NOTHING },
            id.with("back"),
            Sense::click(),
        );
        if visible {
            foundation::paint_elevation(
                ui.painter(),
                circle,
                CornerRadius::same(20),
                foundation::Elevation::Level2,
            );
            shapes::paint_filled(
                ui.painter(),
                &shapes::pill_outline(circle),
                with_alpha(scheme.surface_container_high, alpha_back),
            );
            // The arrow is painted at the button's absolute position. Adding it to the parent
            // flow would shift everything below the shelf when the button appears on hover.
            ui.place(
                circle,
                egui::Label::new(foundation::symbol_job(
                    Symbol::ArrowBack,
                    24.0,
                    false,
                    with_alpha(scheme.on_surface, alpha_back),
                ))
                .selectable(false),
            );
            foundation::tooltip(&response, "Scroll back", None);
            let _ = foundation::state_layer(
                ui,
                &response,
                foundation::LayerShape::Outline(shapes::pill_outline(circle)),
                scheme.on_surface,
            );
        }
        if response.clicked() {
            back_clicked = true;
        }
        result = result.union(response);
    }
    if hidden_end {
        let center = pos2(viewport.max.x - 28.0, center_y);
        let circle = Rect::from_center_size(center, vec2(40.0, 40.0));
        let visible = over && alpha_forward > 0.001;
        let response = ui.interact(
            if visible { circle } else { Rect::NOTHING },
            id.with("forward"),
            Sense::click(),
        );
        if visible {
            foundation::paint_elevation(
                ui.painter(),
                circle,
                CornerRadius::same(20),
                foundation::Elevation::Level2,
            );
            shapes::paint_filled(
                ui.painter(),
                &shapes::pill_outline(circle),
                with_alpha(scheme.surface_container_high, alpha_forward),
            );
            // Keep the glyph out of the parent flow: the shelf must not grow when it appears.
            ui.place(
                circle,
                egui::Label::new(foundation::symbol_job(
                    Symbol::ArrowForward,
                    24.0,
                    false,
                    with_alpha(scheme.on_surface, alpha_forward),
                ))
                .selectable(false),
            );
            foundation::tooltip(&response, "Scroll forward", None);
            let _ = foundation::state_layer(
                ui,
                &response,
                foundation::LayerShape::Outline(shapes::pill_outline(circle)),
                scheme.on_surface,
            );
        }
        if response.clicked() {
            forward_clicked = true;
        }
        result = result.union(response);
    }
    (result, back_clicked, forward_clicked)
}

fn focus_ring_outline(ui: &Ui, response: &Response, outline: &[Pos2]) {
    if !response.has_focus() || !foundation::keyboard_focus(ui.ctx()) {
        return;
    }
    let center = Rect::from_points(outline).center();
    let offset: Vec<Pos2> = outline
        .iter()
        .enumerate()
        .map(|(i, &point)| {
            let before = outline[i.saturating_sub(1)];
            let after = outline[(i + 1).min(outline.len() - 1)];
            let tangent = after - before;
            let mut normal = pos2(-tangent.y, tangent.x);
            let length = normal.x.hypot(normal.y);
            if length > 0.0 {
                normal.x /= length;
                normal.y /= length;
                if (point.x - center.x) * normal.x + (point.y - center.y) * normal.y < 0.0 {
                    normal = pos2(-normal.x, -normal.y);
                }
                pos2(point.x + normal.x * 3.0, point.y + normal.y * 3.0)
            } else {
                point
            }
        })
        .collect();
    let mut stroke = egui::epaint::PathStroke::new(2.0, foundation::scheme(ui).secondary);
    stroke.kind = egui::epaint::StrokeKind::Outside;
    shapes::stroke_shape(ui.painter(), &offset, stroke);
}

#[derive(Clone, Copy, Debug)]
struct ShelfInfo {
    content: f32,
    viewport: f32,
}

fn shelf_info_id(id: Id) -> Id {
    id.with("attic_shelf_info")
}

fn shelf_pending_id(id: Id) -> Id {
    id.with("attic_shelf_pending")
}

fn horizontal_scroller(
    ui: &mut Ui,
    id: Id,
    ground: Color32,
    tile_width: f32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let ctx = ui.ctx().clone();
    let pending = ctx.data_mut(|data| data.remove_temp::<f32>(shelf_pending_id(id)));
    let outer = ui.available_rect_before_wrap();
    let viewport = Rect::from_min_max(pos2(outer.min.x + 8.0, outer.min.y), outer.max);
    let mut area = egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true])
        .scroll_source(ScrollSource {
            scroll_bar: false,
            drag: DragScroll::Always,
            mouse_wheel: true,
        });
    if let Some(offset) = pending {
        area = area.horizontal_scroll_offset(offset);
    }
    let output = ui.scope_builder(UiBuilder::new().max_rect(viewport), |ui| {
        ui.style_mut().always_scroll_the_only_direction = false;
        area.show(ui, |ui| {
            ui.add_space(space::COMPONENT_MARGIN);
            let _ = ui.scope_builder(
                UiBuilder::new().layout(Layout::left_to_right(Align::LEFT)),
                add,
            );
            ui.add_space(space::COMPONENT_MARGIN);
        })
    });
    let scroll = output.inner;
    let offset = scroll.state.clamped_offset().x.max(0.0);
    let info = ShelfInfo {
        content: scroll.content_size.x,
        viewport: scroll.inner_rect.width(),
    };
    ctx.data_mut(|data| data.insert_temp(shelf_info_id(id), info));

    let over = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|p| viewport.contains(p))
    });
    let hidden_start = offset > 0.5;
    let hidden_end = offset + info.viewport + 0.5 < info.content;
    paint_edge_fade(
        ui.painter(),
        viewport,
        ground,
        (offset / 24.0).min(1.0),
        true,
    );
    paint_edge_fade(
        ui.painter(),
        viewport,
        ground,
        ((info.content - offset - info.viewport) / 24.0).min(1.0),
        false,
    );
    let step = shelf_step(info.viewport, tile_width);
    let (buttons, back, forward) = scroll_buttons(
        ui,
        id.with("buttons"),
        viewport,
        viewport.min.y + tile_width * 0.5,
        hidden_start,
        hidden_end,
        over,
    );
    if back || forward {
        let next = if back { offset - step } else { offset + step };
        ctx.data_mut(|data| {
            data.insert_temp(
                shelf_pending_id(id),
                next.max(0.0).min(info.content - info.viewport),
            )
        });
        ctx.request_repaint();
    }
    ui.interact(viewport, id.with("viewport"), Sense::hover())
        .union(output.response)
        .union(buttons)
}

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

/// A tile with art above its title and optional subtitle, porting `Tiles.kt` · `Tile`.
///
/// The `art` closure receives the column width and draws a square. A click opens the item; when
/// `opts.has_menu` is set the caller opens the song menu on `response.secondary_clicked()`.
pub fn tile(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    opts: TileOpts,
    art: impl FnOnce(&mut Ui, f32),
) -> Response {
    let width = opts.width.unwrap_or_else(|| ui.available_width()).max(1.0);
    let height = tile_height(width, opts.title_lines, subtitle.is_some());
    let response = ui.allocate_response(vec2(width, height), Sense::click());
    let rect = response.rect;
    let scheme = foundation::scheme(ui);
    let art_rect = Rect::from_min_size(rect.min, vec2(width, width));
    place_art(ui, art_rect, art);

    let cookie_outline = if opts.artist {
        Some(shapes::COOKIE.outline(art_rect, 0.0))
    } else {
        None
    };
    let outline = cookie_outline
        .clone()
        .unwrap_or_else(|| shapes::cover_outline(art_rect));
    let _ = foundation::state_layer(
        ui,
        &response,
        foundation::LayerShape::Outline(outline.clone()),
        scheme.on_surface,
    );
    if let Some(outline) = cookie_outline {
        focus_ring_outline(ui, &response, &outline);
    } else {
        foundation::focus_ring_if_focused(
            ui,
            &response,
            art_rect,
            shapes::cover(art_rect.width().min(art_rect.height())),
            false,
        );
    }

    let mut text_left = rect.min.x;
    let text_width = width;
    if opts.now {
        let wave_rect = Rect::from_min_size(
            pos2(rect.min.x, rect.min.y + width + 8.0 + 5.0),
            vec2(20.0, 10.0),
        );
        let _ = ui.place(wave_rect, |ui: &mut Ui| {
            now_playing_wave(ui, opts.playing, Some(scheme.primary));
            ui.allocate_response(Vec2::ZERO, Sense::hover())
        });
        text_left += 26.0;
    }
    let title_width = (text_width - 26.0 * opts.now as usize as f32).max(1.0);
    let title_rect = Rect::from_min_size(
        pos2(text_left, rect.min.y + width + 8.0),
        vec2(title_width, (opts.title_lines.max(1) as f32) * 20.0),
    );
    let align = if opts.artist {
        Align::Center
    } else {
        Align::LEFT
    };
    let title_color = if opts.now {
        scheme.primary
    } else {
        scheme.on_surface
    };
    paint_text(
        ui,
        TextStyle::TileTitle,
        title,
        title_color,
        title_rect,
        align,
        opts.title_lines.max(1),
    );
    if let Some(subtitle) = subtitle {
        let sub_rect = Rect::from_min_size(pos2(rect.min.x, title_rect.max.y), vec2(width, 16.0));
        paint_text(
            ui,
            TextStyle::BodySmall,
            subtitle,
            scheme.on_surface_variant,
            sub_rect,
            align,
            1,
        );
    }
    if !foundation::text_fits(ui, TextStyle::TileTitle, title, title_width) {
        foundation::tooltip(&response, title, None);
    }
    response
}

/// A horizontal scroller of tiles, porting `Shelf` and `Modifier.bleed`.
///
/// The viewport starts 8 inside the caller's start edge and ends at its end edge. Tiles have 16 at
/// each end and 12 between them; `tile_width` sets the scroll button's step and vertical centre.
pub fn shelf_with_tile_width(
    ui: &mut Ui,
    id: Id,
    ground: Color32,
    tile_width: f32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    horizontal_scroller(ui, id, ground, tile_width, add)
}

/// [`shelf_with_tile_width`] with Android's default tile width of 148.
pub fn shelf(ui: &mut Ui, id: Id, ground: Color32, add: impl FnOnce(&mut Ui)) -> Response {
    shelf_with_tile_width(ui, id, ground, 148.0, add)
}

/// A grid of equal cells with 12 between columns and 16 (20 with two columns) between rows.
pub fn tile_grid<T>(
    ui: &mut Ui,
    items: &[T],
    columns: usize,
    mut tile_item: impl FnMut(&mut Ui, &T),
) -> Response {
    let columns = columns.max(1);
    let (cell, row_gap) = tile_grid_geometry(ui.available_width(), columns);
    let response = ui.allocate_response(Vec2::ZERO, Sense::hover());
    ui.vertical(|ui| {
        for (row_index, row) in items.chunks(columns).enumerate() {
            // Top-aligned with no item spacing: a centred row drops each cell lower than the one
            // before, and the default 8 points of spacing on top of the gap pushes the last
            // column past the grid's width.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for column in 0..columns {
                    if column > 0 {
                        ui.add_space(space::SHELF_GAP);
                    }
                    let _ = ui.allocate_ui_with_layout(
                        vec2(cell, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            if let Some(item) = row.get(column) {
                                tile_item(ui, item);
                            }
                        },
                    );
                }
            });
            if row_index + 1 < items.len().div_ceil(columns) {
                ui.add_space(row_gap);
            }
        }
    });
    response
}

/// The Favourites pill beside Home's carousel, porting `FavouritesPill`.
pub fn favourites_pill(
    ui: &mut Ui,
    count: &str,
    unit: &str,
    description: &str,
    height: f32,
) -> Response {
    let height = height.max(64.0);
    let response = ui.allocate_response(vec2(64.0, height), Sense::click());
    let rect = response.rect;
    let scheme = foundation::scheme(ui);
    let corners = CornerRadii::same(32.0);
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(rect, corners),
        scheme.tertiary_container,
    );
    let _ = foundation::state_layer(
        ui,
        &response,
        foundation::LayerShape::Outline(shapes::rounded_rect_outline(rect, corners)),
        scheme.on_tertiary_container,
    );
    foundation::focus_ring_if_focused(ui, &response, rect, corners, false);

    let glyph_rect = Rect::from_min_size(
        pos2(rect.center().x - 14.0, rect.min.y + 18.0),
        vec2(28.0, 28.0),
    );
    let _ = ui.place(glyph_rect, |ui: &mut Ui| {
        foundation::symbol(
            ui,
            Symbol::Favorite,
            28.0,
            true,
            scheme.on_tertiary_container,
        );
        ui.allocate_response(Vec2::ZERO, Sense::hover())
    });
    let text_rect = Rect::from_min_max(
        pos2(rect.min.x + 4.0, rect.max.y - 16.0 - 40.0),
        pos2(rect.max.x - 4.0, rect.max.y - 16.0),
    );
    paint_text_centered(
        ui,
        TextStyle::FavouritesCount,
        count,
        scheme.on_tertiary_container,
        Rect::from_min_size(text_rect.min, vec2(text_rect.width(), 24.0)),
        1,
    );
    paint_text_centered(
        ui,
        TextStyle::LabelSmall,
        unit,
        scheme.on_tertiary_container,
        Rect::from_min_size(
            pos2(text_rect.min.x, text_rect.min.y + 24.0),
            vec2(text_rect.width(), 16.0),
        ),
        1,
    );
    foundation::tooltip(&response, description, None);
    response
}

/// The hero caption under the carousel, porting `HeroCaption`.
pub fn hero_caption(ui: &mut Ui, title: &str, subtitle: &str) -> Response {
    let scheme = foundation::scheme(ui);
    ui.vertical(|ui| {
        foundation::text_aligned(
            ui,
            TextStyle::CaptionTitle,
            title,
            scheme.on_surface,
            Align::LEFT,
            1,
        );
        foundation::text_aligned(
            ui,
            TextStyle::BodySmall,
            subtitle,
            scheme.on_surface_variant,
            Align::LEFT,
            1,
        );
    })
    .response
}

#[derive(Clone, Copy, Debug)]
struct HeroState {
    offset: f32,
    target: f32,
    last_scroll: f64,
    focus: usize,
    current: usize,
    caption_current: usize,
}

fn hero_state_id(id: Id) -> Id {
    id.with("attic_hero_state")
}

/// The no-art note is sized from the slot it sits in, never from the larger picture square.
fn hero_placeholder_glyph(mask: Rect) -> f32 {
    mask.width().min(mask.height()).max(1.0) * 0.46
}

fn paint_hero_picture(ui: &mut Ui, art: HeroArt, mask: HeroMask, height: f32, large: f32) {
    let scheme = foundation::scheme(ui);
    let painter = ui.painter().with_clip_rect(mask.rect);
    let outline = shapes::rounded_rect_outline(mask.rect, CornerRadii::same(mask.radius));
    shapes::paint_filled(&painter, &outline, scheme.surface_container_highest);
    let side = large.max(height).max(1.0);
    let picture = Rect::from_center_size(mask.rect.center(), vec2(side, side));
    let uv_for = |rect: Rect| {
        Rect::from_min_max(
            pos2(
                (rect.min.x - picture.min.x) / side,
                (rect.min.y - picture.min.y) / side,
            ),
            pos2(
                (rect.max.x - picture.min.x) / side,
                (rect.max.y - picture.min.y) / side,
            ),
        )
    };
    let paint = |texture: TextureId, rect: Rect, radii: CornerRadii| {
        let shape = shapes::rounded_rect_outline(rect, radii);
        let mut mesh = shapes::textured_mesh(&shape, picture, uv_for(rect), Color32::WHITE);
        mesh.texture_id = texture;
        painter.add(mesh);
    };
    match art {
        HeroArt::Cover(None) => {
            let glyph = hero_placeholder_glyph(mask.rect);
            let mut art_ui = ui.new_child(UiBuilder::new().max_rect(mask.rect));
            art_ui.set_clip_rect(mask.rect);
            let _ = art_ui.place(
                Rect::from_center_size(mask.rect.center(), vec2(glyph, glyph)),
                |ui: &mut Ui| {
                    foundation::symbol(
                        ui,
                        Symbol::MusicNote,
                        glyph,
                        false,
                        scheme.on_surface_variant,
                    );
                    ui.allocate_response(Vec2::ZERO, Sense::hover())
                },
            );
        }
        HeroArt::Cover(Some(texture)) => paint(texture, mask.rect, CornerRadii::same(mask.radius)),
        HeroArt::Mosaic(textures) => {
            let mid = picture.center();
            let quarters = [
                (Rect::from_min_max(picture.min, mid), textures[0]),
                (
                    Rect::from_min_max(pos2(mid.x, picture.min.y), pos2(picture.max.x, mid.y)),
                    textures[1],
                ),
                (
                    Rect::from_min_max(pos2(picture.min.x, mid.y), pos2(mid.x, picture.max.y)),
                    textures[2],
                ),
                (Rect::from_min_max(mid, picture.max), textures[3]),
            ];
            for (quarter, texture) in quarters {
                let rect = mask.rect.intersect(quarter);
                if rect.width() > 0.0 && rect.height() > 0.0 {
                    let radii = CornerRadii {
                        nw: if rect.min.x <= mask.rect.min.x + 0.01
                            && rect.min.y <= mask.rect.min.y + 0.01
                        {
                            mask.radius
                        } else {
                            0.0
                        },
                        ne: if rect.max.x >= mask.rect.max.x - 0.01
                            && rect.min.y <= mask.rect.min.y + 0.01
                        {
                            mask.radius
                        } else {
                            0.0
                        },
                        sw: if rect.min.x <= mask.rect.min.x + 0.01
                            && rect.max.y >= mask.rect.max.y - 0.01
                        {
                            mask.radius
                        } else {
                            0.0
                        },
                        se: if rect.max.x >= mask.rect.max.x - 0.01
                            && rect.max.y >= mask.rect.max.y - 0.01
                        {
                            mask.radius
                        } else {
                            0.0
                        },
                    };
                    paint(texture, rect, radii);
                }
            }
        }
    }
}

/// Home's hero carousel, porting `Tiles.kt` · `HeroCarousel`.
///
/// Returns the index of the clicked item. `leading` is drawn in a 64 point column before the
/// carousel, eight points away, and the caption under it is as wide as `preferred_item_width`.
pub fn hero_carousel(
    ui: &mut Ui,
    id: Id,
    count: usize,
    opts: HeroOpts,
    leading: Option<impl FnOnce(&mut Ui)>,
    mut item: impl FnMut(usize) -> HeroArt,
    caption: impl FnOnce(&mut Ui, usize),
) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let height = opts.height.max(1.0);
    let mut state = ctx
        .data(|data| data.get_temp::<HeroState>(hero_state_id(id)))
        .unwrap_or(HeroState {
            offset: 0.0,
            target: 0.0,
            last_scroll: 0.0,
            focus: 0,
            current: 0,
            caption_current: 0,
        });
    state.focus = state.focus.min(count.saturating_sub(1));

    let total_height = height + 10.0 + 40.0;
    let mut clicked = None;
    let draw_carousel = |ui: &mut Ui| {
        // Inside the leading column's row this is the carousel's own width, with the 64 point pill
        // and its 8 point gap already taken out by the layout.
        let width = ui.available_width().max(1.0);
        let arrangement = hero_arrangement(width, opts.preferred_item_width, count);
        let (large, n_l, medium, n_m, small, n_s) = arrangement;
        let pitch = large + 8.0;
        let s_max = (count as f32 * large + count.saturating_sub(1) as f32 * 8.0 - width).max(0.0);
        ui.allocate_ui_with_layout(
            vec2(width, total_height),
            Layout::top_down(Align::LEFT),
            |ui| {
                let response = ui.allocate_response(vec2(width, height), Sense::click_and_drag());
                let viewport = response.rect;
                let over = ui.input(|input| {
                    input
                        .pointer
                        .hover_pos()
                        .is_some_and(|p| viewport.contains(p))
                });
                let now = ui.input(|input| input.time);
                let mut scrolled = false;
                if over {
                    let events = ui.input(|input| input.events.clone());
                    for event in events {
                        if let Event::MouseWheel {
                            delta, modifiers, ..
                        } = event
                        {
                            let x = delta.x + if modifiers.shift { delta.y } else { 0.0 };
                            if x != 0.0 {
                                state.target = (state.target - x).clamp(0.0, s_max);
                                state.last_scroll = now;
                                scrolled = true;
                            }
                        }
                    }
                }
                let pointer_delta = if response.dragged() {
                    ui.input(|input| input.pointer.delta().x)
                } else {
                    0.0
                };
                if pointer_delta != 0.0 {
                    state.target = (state.target - pointer_delta).clamp(0.0, s_max);
                    state.last_scroll = now;
                    scrolled = true;
                }
                if !response.dragged()
                    && now - state.last_scroll > (SCROLL_SETTLE_MS as f64) / 1000.0
                {
                    state.target = hero_rest_position(state.target, pitch, s_max);
                }
                if response.has_focus() {
                    let events = ui.input(|input| input.events.clone());
                    for event in events {
                        if let Event::Key {
                            key, pressed: true, ..
                        } = event
                        {
                            match key {
                                Key::ArrowRight | Key::ArrowLeft => {
                                    let step = if key == Key::ArrowRight { 1 } else { -1 };
                                    state.focus = (state.focus as isize + step)
                                        .clamp(0_isize, count.saturating_sub(1) as isize)
                                        as usize;
                                    state.target = (state.focus as f32 * pitch).min(s_max);
                                    foundation::set_keyboard_focus(&ctx, true);
                                }
                                Key::Enter | Key::Space if count > 0 => clicked = Some(state.focus),
                                _ => {}
                            }
                        }
                    }
                }
                if response.clicked() {
                    state.target = hero_rest_position(state.target, pitch, s_max);
                }
                state.offset = foundation::spring(
                    &ctx,
                    id.with("offset"),
                    state.target,
                    foundation::DEFAULT_SPATIAL,
                );
                let masks = hero_masks(width, height, count, state.offset, arrangement);
                state.current = (state.offset / pitch).round().max(0.0) as usize;
                state.current = state.current.min(count.saturating_sub(1));
                for mask in &masks {
                    paint_hero_picture(ui, item(mask.index), *mask, height, large);
                }
                if let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
                    && response.hovered()
                    && !response.dragged()
                    && let Some(mask) = masks.iter().find(|mask| mask.rect.contains(pointer))
                {
                    let _ = foundation::state_layer(
                        ui,
                        &response,
                        foundation::LayerShape::Outline(shapes::rounded_rect_outline(
                            mask.rect,
                            CornerRadii::same(mask.radius),
                        )),
                        foundation::scheme(ui).on_surface,
                    );
                    if response.clicked() {
                        clicked = Some(mask.index);
                    }
                }
                if response.has_focus()
                    && foundation::keyboard_focus(&ctx)
                    && let Some(mask) = masks.iter().find(|mask| mask.index == state.focus)
                {
                    foundation::focus_ring_if_focused(
                        ui,
                        &response,
                        mask.rect,
                        CornerRadii::same(mask.radius),
                        true,
                    );
                }
                let hidden_start = state.offset > 0.5;
                let hidden_end = state.offset + 0.5 < s_max;
                let (_, back, forward) = scroll_buttons(
                    ui,
                    id.with("buttons"),
                    viewport,
                    viewport.min.y + height * 0.5,
                    hidden_start,
                    hidden_end,
                    over,
                );
                if back {
                    state.target = hero_rest_position(state.target - pitch, pitch, s_max);
                }
                if forward {
                    state.target = hero_rest_position(state.target + pitch, pitch, s_max);
                }
                let _ = (n_l, n_m, n_s, small, medium, scrolled);
                ui.add_space(10.0);
                let caption_rect =
                    Rect::from_min_size(ui.cursor().min, vec2(opts.preferred_item_width, 40.0));
                let caption_id = id.with("caption").with(state.current);
                if state.current != state.caption_current {
                    foundation::set_spring(&ctx, caption_id, 0.0);
                    state.caption_current = state.current;
                }
                let alpha = foundation::animate_effects(&ctx, caption_id, 1.0);
                ui.scope_builder(UiBuilder::new().max_rect(caption_rect), |ui| {
                    ui.set_opacity(alpha);
                    caption(ui, state.current);
                });
            },
        );
    };
    if let Some(leading) = leading {
        ui.horizontal(|ui| {
            let _ =
                ui.allocate_ui_with_layout(vec2(64.0, 0.0), Layout::top_down(Align::LEFT), |ui| {
                    leading(ui)
                });
            ui.add_space(8.0);
            draw_carousel(ui);
        });
    } else {
        draw_carousel(ui);
    }
    ctx.data_mut(|data| data.insert_temp(hero_state_id(id), state));
    clicked
}

/// An instant-mix pill, porting `InstantMixPill`. A click starts the radio; a right click opens the
/// song menu, which the caller draws with `context_menu`.
pub fn instant_mix_pill(
    ui: &mut Ui,
    title: &str,
    art: Option<TextureId>,
    now: bool,
    fill_width: bool,
) -> Response {
    let scheme = foundation::scheme(ui);
    let title_style = TextStyle::Button;
    let title_width = if fill_width {
        ui.available_width() - 56.0 - 8.0 - 20.0
    } else {
        foundation::text_width(ui, title_style, title)
    };
    let width = if fill_width {
        ui.available_width().max(56.0)
    } else {
        (56.0 + 8.0 + 10.0 + title_width + 20.0).max(56.0)
    };
    let response = ui.allocate_response(vec2(width, 56.0), Sense::click());
    let rect = response.rect;
    let container = if now {
        scheme.secondary_container
    } else {
        scheme.surface_container_high
    };
    let content = if now {
        scheme.on_secondary_container
    } else {
        scheme.on_surface
    };
    let outline = shapes::pill_outline(rect);
    shapes::paint_filled(ui.painter(), &outline, container);
    let _ = foundation::state_layer(
        ui,
        &response,
        foundation::LayerShape::Outline(outline.clone()),
        content,
    );
    foundation::focus_ring_if_focused(ui, &response, rect, CornerRadii::same(28.0), false);

    let disc = Rect::from_min_size(
        pos2(rect.min.x + 8.0, rect.center().y - 20.0),
        vec2(40.0, 40.0),
    );
    place_art(ui, disc, |ui, _| {
        covers::cover(ui, art, Some(40.0), CoverShape::Circle);
    });
    // With a picture the dot reads as the disc's centre. With no art it would cover the
    // placeholder note, leaving only a fragment of it visible.
    if art.is_some() {
        let dot = Rect::from_center_size(disc.center(), vec2(8.0, 8.0));
        shapes::paint_filled(ui.painter(), &shapes::pill_outline(dot), container);
    }
    let text_rect = Rect::from_min_max(
        pos2(disc.max.x + 10.0, rect.min.y),
        pos2(rect.max.x - 20.0, rect.max.y),
    );
    paint_text(ui, title_style, title, content, text_rect, Align::LEFT, 1);
    if !foundation::text_fits(ui, title_style, title, text_rect.width()) {
        foundation::tooltip(&response, title, None);
    }
    response
}

/// Desktop's instant-mix grid: three equal columns, eight apart, filled row by row.
///
/// `rows` is kept for parity with Android's sideways scroller; desktop fills the width instead, so
/// no scroll buttons are needed. The nine Home mixes fit in three rows.
pub fn instant_mixes<T>(
    ui: &mut Ui,
    items: &[T],
    rows: usize,
    mut pill: impl FnMut(&mut Ui, &T),
) -> Response {
    let _ = rows;
    let box_rect = ui.available_rect_before_wrap();
    let available = box_rect.width();
    let cell = instant_mix_cell(available);
    let response = ui.allocate_response(Vec2::ZERO, Sense::hover());
    // Place the pills at explicit positions: `ui.columns` reads the caller's cursor and item
    // spacing, which adds a second gap once the grid sits inside another layout box. The grid
    // fills the box it was given, even when a preceding child moved the cursor horizontally.
    let origin = box_rect.min;
    let mut y = origin.y;
    for row in items.chunks(INSTANT_MIX_COLUMNS) {
        for (column, item) in row.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(origin.x + column as f32 * (cell + space::CHIP_GAP), y),
                vec2(cell, 56.0),
            );
            ui.place(rect, |ui: &mut Ui| {
                pill(ui, item);
                ui.allocate_response(Vec2::ZERO, Sense::hover())
            });
        }
        y += 56.0 + space::CHIP_GAP;
    }
    let height = if items.is_empty() {
        0.0
    } else {
        items.chunks(INSTANT_MIX_COLUMNS).count() as f32 * 56.0
            + (items.chunks(INSTANT_MIX_COLUMNS).count() - 1) as f32 * space::CHIP_GAP
    };
    ui.allocate_space(vec2(available, height));
    response
}

/// Home's Recap card, porting `RecapCard` from `Tiles.kt`.
pub fn recap_card(
    ui: &mut Ui,
    title: &str,
    body: &str,
    art: impl FnOnce(&mut Ui, f32),
) -> Response {
    recap_card_with_height(ui, title, body, art, 0.0)
}

/// The same card, stretched to at least `min_height` so Home can match the last row of mixes.
pub fn recap_card_with_height(
    ui: &mut Ui,
    title: &str,
    body: &str,
    art: impl FnOnce(&mut Ui, f32),
    min_height: f32,
) -> Response {
    let scheme = foundation::scheme(ui);
    let outer = ui.available_rect_before_wrap();
    let card_rect = Rect::from_min_size(
        pos2(
            outer.min.x + space::COMPONENT_MARGIN,
            outer.min.y + space::COMPONENT_MARGIN,
        ),
        vec2(
            (outer.width() - 2.0 * space::COMPONENT_MARGIN).max(0.0),
            0.0,
        ),
    );
    let text_width = (card_rect.width() - 24.0 - 20.0 - 16.0 - 72.0).max(1.0);
    let title_size = foundation::measure_text(ui, TextStyle::RecapCardTitle, title, text_width, 2);
    let body_size =
        foundation::measure_text(ui, TextStyle::BodyMedium, body, text_width, WRAP_ALL_LINES);
    let card_height = (20.0 + title_size.y.max(28.0) + 6.0 + body_size.y + 20.0).max(min_height);
    let card_rect = Rect::from_min_size(card_rect.min, vec2(card_rect.width(), card_height));
    let response = ui.allocate_response(
        vec2(outer.width(), card_height + space::COMPONENT_MARGIN),
        Sense::click(),
    );
    let corners = CornerRadii::same(28.0);
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(card_rect, corners),
        scheme.primary_container,
    );
    let _ = foundation::state_layer(
        ui,
        &response,
        foundation::LayerShape::Outline(shapes::rounded_rect_outline(card_rect, corners)),
        scheme.on_primary_container,
    );
    foundation::focus_ring_if_focused(ui, &response, card_rect, corners, false);
    let text_rect = Rect::from_min_max(
        pos2(card_rect.min.x + 24.0, card_rect.min.y + 20.0),
        pos2(card_rect.min.x + 24.0 + text_width, card_rect.max.y - 20.0),
    );
    paint_text(
        ui,
        TextStyle::RecapCardTitle,
        title,
        scheme.on_primary_container,
        Rect::from_min_size(text_rect.min, vec2(text_rect.width(), title_size.y)),
        Align::LEFT,
        2,
    );
    paint_text(
        ui,
        TextStyle::BodyMedium,
        body,
        scheme.on_primary_container,
        Rect::from_min_size(
            pos2(text_rect.min.x, text_rect.min.y + title_size.y + 6.0),
            vec2(text_rect.width(), body_size.y),
        ),
        Align::LEFT,
        WRAP_ALL_LINES,
    );
    let art_rect = Rect::from_center_size(
        pos2(card_rect.max.x - 20.0 - 36.0, card_rect.center().y),
        vec2(72.0, 72.0),
    );
    place_art(ui, art_rect, art);
    response
}

/// A "More from" block, porting `Spotlight`. The response belongs to the head; the arrow is
/// decoration and the content slot is drawn under it, usually as a shelf.
pub fn spotlight(
    ui: &mut Ui,
    overline: &str,
    title: &str,
    art: Option<TextureId>,
    content: impl FnOnce(&mut Ui),
) -> Response {
    let scheme = foundation::scheme(ui);
    let outer = ui.available_rect_before_wrap();
    let block_width = (outer.width() - 2.0 * space::COMPONENT_MARGIN).max(0.0);
    let block_top = outer.min.y + 28.0;
    let block = Rect::from_min_size(
        pos2(outer.min.x + space::COMPONENT_MARGIN, block_top),
        vec2(block_width, (outer.height() - 28.0).max(0.0)),
    );
    ui.add_space(28.0 + 16.0);
    let response = ui.allocate_response(vec2(block_width, 56.0 + 16.0), Sense::click());
    let head = response.rect;
    let head_inner = Rect::from_min_max(
        pos2(head.min.x + 16.0, head.min.y),
        pos2(head.max.x - 8.0, head.max.y),
    );
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(block, CornerRadii::same(28.0)),
        scheme.surface_container,
    );
    let head_outline = shapes::rounded_rect_outline(
        head,
        CornerRadii {
            nw: 28.0,
            ne: 28.0,
            sw: 0.0,
            se: 0.0,
        },
    );
    let _ = foundation::state_layer(
        ui,
        &response,
        foundation::LayerShape::Outline(head_outline),
        scheme.on_surface,
    );
    foundation::focus_ring_if_focused(
        ui,
        &response,
        head,
        CornerRadii {
            nw: 28.0,
            ne: 28.0,
            sw: 0.0,
            se: 0.0,
        },
        true,
    );
    let cover_rect = Rect::from_min_size(head_inner.min, vec2(56.0, 56.0));
    place_art(ui, cover_rect, |ui, _| {
        covers::artist_cover(ui, art, Some(56.0));
    });
    let text_left = cover_rect.max.x + 12.0;
    let text_top = head_inner.center().y - 22.0;
    let text_width = (head_inner.max.x - text_left - 48.0).max(1.0);
    paint_text(
        ui,
        TextStyle::LabelMedium,
        overline,
        scheme.on_surface_variant,
        Rect::from_min_size(pos2(text_left, text_top), vec2(text_width, 16.0)),
        Align::LEFT,
        1,
    );
    paint_text(
        ui,
        TextStyle::TitleLargeEmphasized,
        title,
        scheme.on_surface,
        Rect::from_min_size(pos2(text_left, text_top + 16.0), vec2(text_width, 28.0)),
        Align::LEFT,
        1,
    );
    let arrow = Rect::from_center_size(
        pos2(head_inner.max.x - 24.0, head_inner.center().y),
        vec2(48.0, 48.0),
    );
    let _ = ui.place(arrow, |ui: &mut Ui| {
        foundation::symbol(
            ui,
            Symbol::ArrowForward,
            24.0,
            false,
            scheme.on_surface_variant,
        );
        ui.allocate_response(Vec2::ZERO, Sense::hover())
    });
    if !foundation::text_fits(ui, TextStyle::TitleLargeEmphasized, title, text_width) {
        foundation::tooltip(&response, title, None);
    }
    ui.add_space(16.0);
    ui.vertical(|ui| content(ui));
    response
}

/// `browseTitleLarge` on a static cut that actually has narrow faces. The font set has no 700,
/// round, optical-size-16 cuts, so `TextStyle::narrowed` would keep the full-width face and cut
/// names that have room on a narrower one. Optical size 22 is the nearest cut for this weight.
fn browse_title_face(width: u16) -> Option<TypeStyle> {
    let mut style = TextStyle::BrowseTitleLarge.type_style();
    style.font = font_name_for(style.weight, width, style.round, 22)?;
    style.width = width;
    Some(style)
}

/// Paint a large browse title at `rect`'s left edge. Narrow the face until the name fits; if even
/// the narrowest face cuts it, wrap onto two lines at that face before using an ellipsis.
/// Returns the number of lines and whether the text was cut.
///
/// The second line starts only at a space: a name is never split inside a word. A first word too
/// wide for the line is cut with an ellipsis on one line instead.
fn paint_browse_title(ui: &Ui, title: &str, color: Color32, rect: Rect) -> (usize, bool) {
    for width in [100, 75, 50] {
        let Some(face) = browse_title_face(width) else {
            continue;
        };
        let mut format = face.text_format(color);
        format.line_height = None;
        let galley = ui
            .painter()
            .layout_job(one_line_job(title, format, rect.width()));
        if !galley.elided {
            let top = rect.center().y - galley.rect.height() * 0.5;
            ui.painter()
                .galley(pos2(rect.min.x, top - galley.rect.min.y), galley, color);
            return (1, false);
        }
    }
    let face = browse_title_face(50).expect("the narrow browse face is cut");
    let format = face.text_format(color);
    let fits = |text: &str| {
        let mut job = LayoutJob::single_section(text.to_owned(), format.clone());
        job.wrap.max_width = f32::INFINITY;
        ui.painter().layout_job(job).rect.width() <= rect.width()
    };
    // The longest run of whole words that fits the first line.
    let first = title
        .char_indices()
        .filter(|(_, c)| c.is_whitespace())
        .map(|(at, _)| title[..at].trim_end())
        .filter(|head| !head.is_empty())
        .take_while(|head| fits(head))
        .last();
    let Some(first) = first else {
        let mut one_line = format.clone();
        one_line.line_height = None;
        let galley = ui
            .painter()
            .layout_job(one_line_job(title, one_line, rect.width()));
        let cut = galley.elided;
        let top = rect.center().y - galley.rect.height() * 0.5;
        ui.painter()
            .galley(pos2(rect.min.x, top - galley.rect.min.y), galley, color);
        return (1, cut);
    };
    let rest = title[first.len()..].trim_start();
    // The forced line break keeps the first line as measured; the second is cut if it is too long.
    let mut job = LayoutJob::single_section(format!("{first}\n{rest}"), format);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    let cut = galley.elided;
    ui.painter().galley(
        pos2(rect.min.x, rect.min.y - galley.rect.min.y),
        galley,
        color,
    );
    (2, cut)
}

/// One line of `text` in `width`, cut with an ellipsis where it runs out.
fn one_line_job(text: &str, format: TextFormat, width: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    job
}

/// A Search browse tile, porting `BrowseTile`. The tile is drawn on the cover's scheme when `seed`
/// is set, as Android's `FromArt` does.
pub fn browse_tile(
    ui: &mut Ui,
    title: &str,
    subtitle: Option<&str>,
    seed: Option<Color32>,
    art: impl FnOnce(&mut Ui, f32),
) -> Response {
    let add = |ui: &mut Ui| {
        let scheme = foundation::scheme(ui);
        let large = subtitle.is_some();
        let height = if large { 88.0 } else { 72.0 };
        let width = ui.available_width().max(1.0);
        let response = ui.allocate_response(vec2(width, height), Sense::click());
        let rect = response.rect;
        let corners = CornerRadii::same(20.0);
        shapes::paint_filled(
            ui.painter(),
            &shapes::rounded_rect_outline(rect, corners),
            scheme.secondary_container,
        );
        let _ = foundation::state_layer(
            ui,
            &response,
            foundation::LayerShape::Outline(shapes::rounded_rect_outline(rect, corners)),
            scheme.on_secondary_container,
        );
        foundation::focus_ring_if_focused(ui, &response, rect, corners, true);
        let art_size = if large { 64.0 } else { 56.0 };
        let end_padding = if large { 12.0 } else { 8.0 };
        let text_width = (width - 16.0 - end_padding - 8.0 - art_size).max(1.0);
        let title_size = if large {
            Vec2::ZERO
        } else {
            foundation::measure_text(ui, TextStyle::BrowseTitle, title, text_width, 2)
        };
        let text_height = if large {
            24.0 + 2.0 + 16.0
        } else {
            title_size.y
        };
        let text_top = rect.center().y - text_height * 0.5;
        let text_rect = Rect::from_min_max(
            pos2(rect.min.x + 16.0, text_top),
            pos2(rect.min.x + 16.0 + text_width, text_top + text_height),
        );
        let mut cut = false;
        if let Some(subtitle) = subtitle {
            let title_rect = Rect::from_min_size(text_rect.min, vec2(text_width, 24.0));
            let (lines, truncated) =
                paint_browse_title(ui, title, scheme.on_secondary_container, title_rect);
            cut = truncated;
            paint_text(
                ui,
                TextStyle::LabelMedium,
                subtitle,
                scheme.on_surface_variant,
                Rect::from_min_size(
                    pos2(text_rect.min.x, text_rect.min.y + lines as f32 * 24.0 + 2.0),
                    vec2(text_width, 16.0),
                ),
                Align::LEFT,
                1,
            );
        } else {
            paint_text(
                ui,
                TextStyle::BrowseTitle,
                title,
                scheme.on_secondary_container,
                text_rect,
                Align::LEFT,
                2,
            );
        }
        let art_rect = Rect::from_center_size(
            pos2(rect.max.x - end_padding - art_size * 0.5, rect.center().y),
            vec2(art_size, art_size),
        );
        place_art(ui, art_rect, art);
        if cut {
            foundation::tooltip(&response, title, None);
        }
        response
    };
    match seed {
        Some(seed) => foundation::from_art(ui, seed, add),
        None => add(ui),
    }
}

/// A Recap or analysis figure over its label, porting `StatTile`. Not interactive.
pub fn stat_tile(ui: &mut Ui, value: &str, label: &str, accent: bool) -> Response {
    let scheme = foundation::scheme(ui);
    let value_size = foundation::measure_text(ui, TextStyle::StatValue, value, f32::INFINITY, 1);
    let label_size = foundation::measure_text(ui, TextStyle::BodySmall, label, f32::INFINITY, 1);
    let width = (32.0 + value_size.x).max(32.0 + label_size.x);
    let height = 32.0 + value_size.y + label_size.y;
    let response = ui.allocate_response(vec2(width, height), Sense::hover());
    let rect = response.rect;
    let corners = CornerRadii::same(20.0);
    let (container, value_color, label_color) = if accent {
        (
            scheme.primary_container,
            scheme.on_primary_container,
            scheme.on_primary_container,
        )
    } else {
        (
            scheme.surface_container,
            scheme.on_surface,
            scheme.on_surface_variant,
        )
    };
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(rect, corners),
        container,
    );
    let text_rect = rect.shrink(16.0);
    paint_text(
        ui,
        TextStyle::StatValue,
        value,
        value_color,
        Rect::from_min_size(text_rect.min, vec2(text_rect.width(), value_size.y)),
        Align::LEFT,
        1,
    );
    paint_text(
        ui,
        TextStyle::BodySmall,
        label,
        label_color,
        Rect::from_min_size(
            pos2(text_rect.min.x, text_rect.min.y + value_size.y),
            vec2(text_rect.width(), label_size.y),
        ),
        Align::LEFT,
        1,
    );
    response
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;

    fn frame(ctx: &egui::Context, input: egui::RawInput, add: impl FnMut(&mut Ui)) {
        ctx.run_ui(input, add).drop_without_applying_deltas();
    }

    /// Run one headless frame and return the painted text as (rect, text, elided) tuples.
    fn painted_text(
        ctx: &egui::Context,
        size: Vec2,
        add: impl FnOnce(&mut Ui),
    ) -> Vec<(Rect, String, bool)> {
        let mut add = Some(add);
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(add) = add.take() {
                ui.scope_builder(
                    UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                    add,
                );
            }
        });
        let mut painted = Vec::new();
        for clipped in &output.shapes {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                painted.push((
                    text.galley.rect.translate(text.pos.to_vec2()),
                    text.galley.text().to_owned(),
                    text.galley.elided,
                ));
            }
        }
        output.drop_without_applying_deltas();
        painted
    }

    fn click_frame(
        ctx: &egui::Context,
        pos: Pos2,
        mut add: impl FnMut(&mut Ui) -> Response,
    ) -> bool {
        let warm = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            events: vec![Event::PointerMoved(pos)],
            ..Default::default()
        };
        frame(ctx, warm, |ui| {
            add(ui);
        });
        let pressed = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        frame(ctx, pressed, |ui| {
            add(ui);
        });
        let released = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0))),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut clicked = false;
        frame(ctx, released, |ui| {
            clicked = add(ui).clicked();
        });
        clicked
    }

    fn gradient_texture(ctx: &egui::Context) -> TextureId {
        let mut image = egui::ColorImage::new([8, 8], vec![Color32::from_rgb(124, 49, 29); 64]);
        for (index, sample) in image.pixels.iter_mut().enumerate() {
            *sample = Color32::from_rgb((index * 9) as u8, 60, 120);
        }
        ctx.load_texture("tiles_test", image, egui::TextureOptions::NEAREST)
            .id()
    }

    #[test]
    fn tile_sizes_follow_the_available_width_and_line_count() {
        assert_eq!(tile_height(148.0, 1, false), 148.0 + 8.0 + 20.0);
        assert_eq!(tile_height(112.0, 1, true), 112.0 + 8.0 + 20.0 + 16.0);
        assert_eq!(tile_height(148.0, 2, true), 148.0 + 8.0 + 40.0 + 16.0);
        assert_eq!(TileOpts::default().width, Some(148.0));
        assert_eq!(TileOpts::default().title_lines, 1);
    }

    #[test]
    fn grid_columns_match_the_three_frames() {
        assert_eq!(crate::components::surfaces::tile_columns(864.0), 4);
        assert_eq!(crate::components::surfaces::tile_columns(1184.0), 6);
        assert_eq!(crate::components::surfaces::tile_columns(1504.0), 8);
        assert_eq!(browse_columns(1184.0), 6);
        let (cell, gap) = tile_grid_geometry(1136.0, 6);
        assert_eq!(gap, 16.0);
        assert!((cell - 179.333_33).abs() < 0.01, "{cell}");
        let (cell, gap) = tile_grid_geometry(816.0, 4);
        assert_eq!(gap, 16.0);
        assert!((cell - 195.0).abs() < 0.01, "{cell}");
        let (_, gap) = tile_grid_geometry(1184.0, 2);
        assert_eq!(gap, 20.0);
    }

    #[test]
    fn shelf_steps_land_on_tile_boundaries() {
        assert_eq!(shelf_step(640.0, 148.0), 3.0 * 160.0);
        assert_eq!(shelf_step(640.0, 112.0), 4.0 * 124.0);
        assert_eq!(shelf_step(100.0, 148.0), 160.0);
        assert_eq!(shelf_step(0.0, 148.0), 160.0);
    }

    #[test]
    fn instant_mixes_fill_nine_cells_in_three_rows() {
        assert_eq!(INSTANT_MIX_COLUMNS, 3);
        assert_eq!(instant_mix_rows(9), 3);
        assert_eq!(instant_mix_rows(1), 1);
        assert_eq!(instant_mix_rows(0), 0);
        let cell = instant_mix_cell(640.0);
        assert!((cell - 208.0).abs() < 0.01, "{cell}");
        for available in [960.0, 1280.0, 1600.0] {
            let cell = instant_mix_cell(available);
            let total = INSTANT_MIX_COLUMNS as f32 * cell
                + (INSTANT_MIX_COLUMNS as f32 - 1.0) * space::CHIP_GAP;
            assert!(
                (total - available).abs() < 0.001,
                "three cells and two gaps at {available}: {total}"
            );
            assert!(
                total <= available + 0.001,
                "columns stay inside {available}"
            );
        }
    }

    #[test]
    fn hero_arrangements_match_the_spec_frames() {
        let check =
            |w: f32, p: f32, count: usize, expected: (f32, usize, f32, usize, f32, usize)| {
                let got = hero_arrangement(w, p, count);
                assert_eq!(got.1, expected.1, "count at {w}");
                assert_eq!(got.3, expected.3, "medium count at {w}");
                assert_eq!(got.5, expected.5, "small count at {w}");
                assert!((got.0 - expected.0).abs() < 0.01, "large at {w}: {:?}", got);
                if expected.3 > 0 {
                    assert!(
                        (got.2 - expected.2).abs() < 0.01,
                        "medium at {w}: {:?}",
                        got
                    );
                }
                if expected.5 > 0 {
                    assert!((got.4 - expected.4).abs() < 0.01, "small at {w}: {:?}", got);
                }
            };
        check(768.0, 260.0, 5, (260.0, 2, 168.0, 1, 56.0, 1));
        check(1088.0, 260.0, 5, (254.0, 4, 147.0, 0, 40.0, 1));
        check(1408.0, 360.0, 5, (362.057_14, 3, 233.828_57, 1, 56.0, 1));
        check(960.0, 260.0, 5, (252.8, 3, 129.6, 1, 40.0, 1));
        check(1248.0, 360.0, 5, (336.457_14, 3, 166.628_57, 1, 40.0, 1));
        check(528.0, 360.0, 5, (318.4, 1, 153.6, 1, 40.0, 1));
    }

    #[test]
    fn hero_slots_keep_their_size_with_one_two_or_five_items() {
        for (width, preferred) in [(768.0, 260.0), (1088.0, 260.0), (1408.0, 360.0)] {
            for count in [1, 2] {
                let (large, large_count, medium, medium_count, small, small_count) =
                    hero_arrangement(width, preferred, count);
                assert_eq!(large_count, count, "{width}, {count} items");
                assert_eq!(medium_count, 0, "{width}, {count} items");
                assert_eq!(small_count, 0, "{width}, {count} items");
                assert!(
                    (large - preferred).abs() < 0.01,
                    "{width}, {count} items: {large}"
                );
                let masks = hero_masks(
                    width,
                    if preferred == 260.0 { 200.0 } else { 280.0 },
                    count,
                    0.0,
                    (large, large_count, medium, medium_count, small, small_count),
                );
                assert_eq!(masks.len(), count, "{width}, {count} items");
                assert!(
                    masks
                        .iter()
                        .all(|mask| mask.rect.width() <= preferred + 0.01),
                    "{width}, {count} items: {:?}",
                    masks
                );
                assert!(
                    masks.iter().all(|mask| {
                        let glyph = hero_placeholder_glyph(mask.rect);
                        glyph > 0.0 && glyph <= mask.rect.width() && glyph <= mask.rect.height()
                    }),
                    "{width}, {count} items: the placeholder must fit its slot"
                );
            }
            let arrangement = hero_arrangement(width, preferred, 5);
            assert!(
                arrangement.0 <= preferred + 3.0,
                "{width}, five items: {arrangement:?}"
            );
            let height = if preferred == 260.0 { 200.0 } else { 280.0 };
            let masks = hero_masks(width, height, 5, 0.0, arrangement);
            assert_eq!(
                masks.len(),
                arrangement.1 + arrangement.3 + arrangement.5,
                "{width}, five items"
            );
            assert!(
                masks.iter().all(|mask| {
                    let glyph = hero_placeholder_glyph(mask.rect);
                    glyph > 0.0 && glyph <= mask.rect.width() && glyph <= mask.rect.height()
                }),
                "{width}, five items: the placeholder must fit its slot"
            );
        }
    }

    #[test]
    fn carousel_rest_positions_are_whole_pitches_or_the_end() {
        let pitch = 262.0;
        let max: f32 = 3.0_f32 * pitch + 40.0 - 1088.0;
        let max = max.max(0.0);
        assert_eq!(hero_rest_position(10.0, 262.0, 1000.0), 0.0);
        assert_eq!(hero_rest_position(150.0, 262.0, 1000.0), 262.0);
        assert_eq!(hero_rest_position(540.0, 262.0, 1000.0), 524.0);
        assert_eq!(hero_rest_position(9999.0, 262.0, max), max);
        assert_eq!(hero_rest_position(100.0, 0.0, 100.0), 0.0);
    }

    #[test]
    fn carousel_masks_have_large_slots_at_the_start() {
        let arrangement = hero_arrangement(1088.0, 260.0, 5);
        let masks = hero_masks(1088.0, 200.0, 5, 0.0, arrangement);
        assert_eq!(masks.len(), 5, "{:?}", masks);
        for (index, mask) in masks.iter().enumerate() {
            assert_eq!(mask.index, index);
            if index < 4 {
                assert!((mask.rect.width() - 254.0).abs() < 0.01, "{mask:?}");
                assert!((mask.rect.min.x - index as f32 * 262.0).abs() < 0.01);
            } else {
                assert!((mask.rect.width() - 40.0).abs() < 0.01, "{mask:?}");
                assert!((mask.rect.max.x - 1088.0).abs() < 0.01);
            }
        }
        assert_eq!(masks[0].radius, 28.0);
        assert!(masks.iter().all(|m| m.rect.max.x <= 1088.0 + 0.01));
        let last = hero_masks(1088.0, 200.0, 5, 1000.0, arrangement);
        assert!(last.iter().all(|m| m.rect.max.x <= 1088.0 + 0.01));
    }

    #[test]
    fn tile_renders_at_the_spec_size_and_clicks() {
        let ctx = egui::Context::default();
        let mut bounds = Rect::NOTHING;
        let clicked = click_frame(&ctx, pos2(40.0, 40.0), |ui| {
            let response = tile(
                ui,
                "Paper Lanterns",
                None,
                TileOpts::default(),
                |ui, width| {
                    ui.allocate_space(vec2(width, width));
                },
            );
            bounds = response.rect;
            response
        });
        assert!(clicked);
        assert_eq!(bounds.size(), vec2(148.0, 176.0));
        assert_eq!(bounds.min, Pos2::ZERO);
    }

    #[test]
    fn shelf_renders_and_its_scroll_button_steps() {
        let ctx = egui::Context::default();
        let info_id = shelf_info_id(Id::NULL.with("shelf_test"));
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(640.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                shelf_with_tile_width(
                    ui,
                    Id::NULL.with("shelf_test"),
                    Color32::WHITE,
                    148.0,
                    |ui| {
                        for _ in 0..8 {
                            tile(ui, "Album", None, TileOpts::default(), |ui, width| {
                                ui.allocate_space(vec2(width, width));
                            });
                            ui.add_space(space::SHELF_GAP);
                        }
                    },
                );
            });
        });
        let info = ctx
            .data(|data| data.get_temp::<ShelfInfo>(info_id))
            .expect("shelf info");
        assert!(info.content > info.viewport);
        assert_eq!(info.viewport, 632.0);
    }

    #[test]
    fn tile_grid_renders_equal_cells() {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(400.0, 500.0), Layout::top_down(Align::LEFT), |ui| {
                tile_grid(ui, &["a", "b", "c"], 2, |ui, label| {
                    rects.push(
                        tile(
                            ui,
                            label,
                            None,
                            TileOpts {
                                width: None,
                                ..TileOpts::default()
                            },
                            |ui, width| {
                                ui.allocate_space(vec2(width, width));
                            },
                        )
                        .rect,
                    );
                });
            });
        });
        assert_eq!(rects.len(), 3);
        assert!((rects[0].width() - rects[1].width()).abs() < 0.01);
    }

    #[test]
    fn tile_grid_rows_line_up_and_fit_the_width() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut rects = Vec::new();
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(852.0, 900.0), Layout::top_down(Align::LEFT), |ui| {
                let left = ui.max_rect().left();
                tile_grid(ui, &["a", "b", "c", "d", "e", "f"], 5, |ui, label| {
                    let rect = tile(
                        ui,
                        label,
                        Some("Album"),
                        TileOpts {
                            width: None,
                            ..TileOpts::default()
                        },
                        |ui, width| {
                            ui.allocate_space(vec2(width, width));
                        },
                    )
                    .rect;
                    rects.push(rect.translate(vec2(-left, 0.0)));
                });
            });
        });
        assert_eq!(rects.len(), 6);
        let (cell, _) = tile_grid_geometry(852.0, 5);
        for (index, rect) in rects.iter().take(5).enumerate() {
            assert!(
                (rect.top() - rects[0].top()).abs() < 0.01,
                "tile {index} at {rect:?}, the first at {:?}",
                rects[0]
            );
            let left = index as f32 * (cell + space::SHELF_GAP);
            assert!(
                (rect.left() - left).abs() < 0.1,
                "tile {index} starts at {}, wanted {left}",
                rect.left()
            );
        }
        assert!(
            rects[4].right() <= 852.5,
            "the last column ends at {:?}",
            rects[4]
        );
    }

    #[test]
    fn an_artist_tile_centres_its_lines_under_the_art() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut bounds = Rect::NOTHING;
        let painted = painted_text(&ctx, vec2(400.0, 300.0), |ui| {
            ui.add_space(0.0);
            let inner = Rect::from_min_size(pos2(24.0, 0.0), vec2(160.0, 300.0));
            let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
            bounds = tile(
                &mut child,
                "Artist 5",
                Some("Artist"),
                TileOpts {
                    width: None,
                    artist: true,
                    ..TileOpts::default()
                },
                |ui, width| {
                    ui.allocate_space(vec2(width, width));
                },
            )
            .rect;
        });
        for line in ["Artist 5", "Artist"] {
            let (rect, _, _) = painted
                .iter()
                .find(|(_, text, _)| text == line)
                .unwrap_or_else(|| panic!("{line} is painted"));
            assert!(
                (rect.center().x - bounds.center().x).abs() <= 1.0,
                "{line} at {rect:?}, the tile at {bounds:?}"
            );
            assert!(
                bounds.contains_rect(*rect),
                "{line} at {rect:?} leaves {bounds:?}"
            );
        }
    }

    #[test]
    fn favourites_pill_renders_and_clicks() {
        let ctx = egui::Context::default();
        let mut bounds = Rect::NOTHING;
        let clicked = click_frame(&ctx, pos2(30.0, 100.0), |ui| {
            let response = favourites_pill(ui, "42", "songs", "Favourites", 248.0);
            bounds = response.rect;
            response
        });
        assert!(clicked);
        assert_eq!(bounds.size(), vec2(64.0, 248.0));
    }

    #[test]
    fn favourites_pill_centres_its_label_inside_the_pill() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let draw = |ui: &mut Ui, count: &str| {
            ui.allocate_ui_with_layout(vec2(64.0, 248.0), Layout::top_down(Align::LEFT), |ui| {
                favourites_pill(ui, count, "songs", "Favourites", 248.0);
            });
        };
        let painted = painted_text(&ctx, vec2(200.0, 300.0), |ui| draw(ui, "42"));
        let count = painted
            .iter()
            .find(|(_, text, _)| text == "42")
            .expect("the count is painted");
        let unit = painted
            .iter()
            .find(|(_, text, _)| text == "songs")
            .expect("the unit is painted");
        assert!(
            (count.0.center().x - 32.0).abs() <= 1.0,
            "count at {:?}",
            count.0
        );
        assert!(
            (unit.0.center().x - 32.0).abs() <= 1.0,
            "unit at {:?}",
            unit.0
        );
        for (rect, _, _) in &painted {
            assert!(rect.min.x >= 3.0 && rect.max.x <= 61.0, "text at {rect:?}");
        }

        let painted = painted_text(&ctx, vec2(200.0, 300.0), |ui| draw(ui, "1,234,567"));
        assert!(
            painted.iter().any(|(_, _, elided)| *elided),
            "a count wider than the pill is elided"
        );
        for (rect, _, _) in &painted {
            assert!(rect.min.x >= 3.0 && rect.max.x <= 61.0, "text at {rect:?}");
        }
    }

    #[test]
    fn hero_carousel_renders_and_clicks_a_slot() {
        let ctx = egui::Context::default();
        let texture = gradient_texture(&ctx);
        let mut clicked_index = None;
        let draw = |ui: &mut Ui| -> Option<usize> {
            ui.allocate_ui_with_layout(vec2(1100.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                hero_carousel(
                    ui,
                    Id::NULL.with("hero_test"),
                    5,
                    HeroOpts::default(),
                    Some(|ui: &mut Ui| {
                        favourites_pill(ui, "42", "songs", "Favourites", 248.0);
                    }),
                    |_| HeroArt::Cover(Some(texture)),
                    |ui, index| {
                        hero_caption(ui, &format!("Place {index}"), "Mira Okafor");
                    },
                )
            })
            .inner
        };
        let warm = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events: vec![Event::PointerMoved(pos2(100.0, 100.0))],
            ..Default::default()
        };
        frame(&ctx, warm, |ui| {
            draw(ui);
        });
        let pressed = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events: vec![
                Event::PointerMoved(pos2(100.0, 100.0)),
                Event::PointerButton {
                    pos: pos2(100.0, 100.0),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        frame(&ctx, pressed, |ui| {
            draw(ui);
        });
        let released = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events: vec![
                Event::PointerMoved(pos2(100.0, 100.0)),
                Event::PointerButton {
                    pos: pos2(100.0, 100.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        frame(&ctx, released, |ui| {
            clicked_index = draw(ui);
        });
        assert!(
            clicked_index.is_some(),
            "a click on the first slot must open it"
        );
    }

    #[test]
    fn instant_mix_pill_renders_and_clicks() {
        let ctx = egui::Context::default();
        let texture = gradient_texture(&ctx);
        let mut bounds = Rect::NOTHING;
        let clicked = click_frame(&ctx, pos2(100.0, 28.0), |ui| {
            let response = instant_mix_pill(ui, "Porch Light", Some(texture), true, true);
            bounds = response.rect;
            response
        });
        assert!(clicked);
        assert_eq!(bounds.height(), 56.0);
    }

    #[test]
    fn recap_card_renders_and_clicks() {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        let clicked = click_frame(&ctx, pos2(200.0, 40.0), |ui| {
            ui.allocate_ui_with_layout(vec2(600.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                let response = recap_card(ui, "Your 2026 so far", "18,420 minutes.", |ui, size| {
                    rects.push(ui.allocate_space(vec2(size, size)).1);
                });
                assert_eq!(rects[0].size(), vec2(72.0, 72.0));
                response
            })
            .inner
        });
        assert!(clicked);
    }

    #[test]
    fn recap_card_wraps_the_body_and_grows_with_it() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let body = "18,420 minutes. See your top songs and cards to share.";
        let mut card = Rect::NOTHING;
        let painted = painted_text(&ctx, vec2(600.0, 300.0), |ui| {
            ui.allocate_ui_with_layout(vec2(408.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                card = recap_card(ui, "Your 2026 so far", body, |ui, size| {
                    ui.allocate_space(vec2(size, size));
                })
                .rect;
            });
        });
        let wrapped = painted
            .iter()
            .find(|(_, text, _)| text.contains("18,420 minutes"))
            .expect("the body is painted");
        assert!(
            wrapped.0.height() > 20.0,
            "the body takes more than one line: {:?}",
            wrapped.0
        );
        assert!(
            card.height() >= 20.0 + 28.0 + 6.0 + wrapped.0.height() + 20.0 - 1.0,
            "the card grows to the wrapped body: {:?}",
            card
        );
        assert!(
            wrapped.0.min.x >= card.min.x + 24.0 - 1.0
                && wrapped.0.max.x <= card.max.x - 20.0 - 16.0 - 72.0 + 1.0,
            "the body stays clear of the art: {:?}",
            wrapped.0
        );
    }

    #[test]
    fn spotlight_renders_and_clicks_the_head() {
        let ctx = egui::Context::default();
        let texture = gradient_texture(&ctx);
        let mut head = Rect::NOTHING;
        let clicked = click_frame(&ctx, pos2(200.0, 40.0), |ui| {
            ui.allocate_ui_with_layout(vec2(600.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                let response = spotlight(ui, "More from", "Mira Okafor", Some(texture), |ui| {
                    ui.add_space(20.0);
                });
                head = response.rect;
                response
            })
            .inner
        });
        assert!(clicked);
        assert_eq!(head.height(), 72.0);
    }

    #[test]
    fn browse_tile_renders_in_both_heights_and_clicks() {
        let ctx = egui::Context::default();
        let texture = gradient_texture(&ctx);
        let mut bounds = Rect::NOTHING;
        let clicked = click_frame(&ctx, pos2(100.0, 30.0), |ui| {
            ui.allocate_ui_with_layout(vec2(400.0, 100.0), Layout::top_down(Align::LEFT), |ui| {
                let response = browse_tile(ui, "Folders", Some("24 songs"), None, |ui, size| {
                    ui.allocate_space(vec2(size, size));
                });
                bounds = response.rect;
                response
            })
            .inner
        });
        assert!(clicked);
        assert_eq!(bounds.height(), 88.0);
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(400.0, 100.0), Layout::top_down(Align::LEFT), |ui| {
                let response = browse_tile(ui, "Genres", None, None, |ui, size| {
                    ui.allocate_space(vec2(size, size));
                });
                assert_eq!(response.rect.height(), 72.0);
            });
        });
        let _ = texture;
    }

    #[test]
    fn browse_tile_aligns_the_text_column_and_keeps_a_long_title() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut art = Vec::new();
        let painted = painted_text(&ctx, vec2(400.0, 100.0), |ui| {
            ui.allocate_ui_with_layout(vec2(182.67, 100.0), Layout::top_down(Align::LEFT), |ui| {
                browse_tile(ui, "Bollywood", Some("12 songs"), None, |ui, size| {
                    art.push(ui.allocate_space(vec2(size, size)).1);
                });
            });
        });
        let (title, text, elided) = painted
            .iter()
            .find(|(_, text, _)| text == "Bollywood")
            .expect("the title is painted");
        let (count, _, _) = painted
            .iter()
            .find(|(_, text, _)| text == "12 songs")
            .expect("the count is painted");
        assert!(
            (title.min.x - count.min.x).abs() <= 1.0,
            "title at {:?}, count at {:?}",
            title,
            count
        );
        assert_eq!(text, "Bollywood");
        assert!(!elided, "a nine-character title fits the browse tile");
        assert_eq!(art.len(), 1);
        assert_eq!(art[0].size(), Vec2::splat(64.0));
        assert!((art[0].max.x - (182.67 - 12.0)).abs() <= 0.1);
        assert!((art[0].center().y - 44.0).abs() <= 0.1);
    }

    #[test]
    fn browse_tile_centres_the_text_block_against_its_art() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let painted = painted_text(&ctx, vec2(400.0, 100.0), |ui| {
            ui.allocate_ui_with_layout(vec2(182.67, 100.0), Layout::top_down(Align::LEFT), |ui| {
                browse_tile(ui, "Bollywood", Some("12 songs"), None, |ui, size| {
                    ui.allocate_space(vec2(size, size));
                });
            });
        });
        let title = painted
            .iter()
            .find(|(_, text, _)| text == "Bollywood")
            .expect("the title is painted");
        let count = painted
            .iter()
            .find(|(_, text, _)| text == "12 songs")
            .expect("the count is painted");
        let block_center = (title.0.min.y + count.0.max.y) * 0.5;
        assert!(
            (block_center - 44.0).abs() <= 2.0,
            "text at {block_center}, art centred at 44"
        );

        let painted = painted_text(&ctx, vec2(400.0, 100.0), |ui| {
            ui.allocate_ui_with_layout(vec2(182.67, 100.0), Layout::top_down(Align::LEFT), |ui| {
                browse_tile(
                    ui,
                    "A very long name for a playlist",
                    None,
                    None,
                    |ui, size| {
                        ui.allocate_space(vec2(size, size));
                    },
                );
            });
        });
        assert!(
            painted
                .iter()
                .any(|(_, text, _)| text.contains("A very long")),
            "the long title is painted"
        );
        let top = painted
            .iter()
            .map(|(rect, _, _)| rect.min.y)
            .fold(f32::INFINITY, f32::min);
        let bottom = painted
            .iter()
            .map(|(rect, _, _)| rect.max.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            ((top + bottom) * 0.5 - 36.0).abs() <= 2.0,
            "text block at {}..{}, art centred at 36",
            top,
            bottom
        );
    }

    #[test]
    fn stat_tile_and_caption_render() {
        let ctx = egui::Context::default();
        frame(&ctx, egui::RawInput::default(), |ui| {
            let stat = stat_tile(ui, "18,420", "minutes", true);
            assert!(stat.rect.width() > 32.0);
            let caption = hero_caption(ui, "Paper Lanterns", "Mira Okafor, 2025");
            assert!(caption.rect.height() > 0.0);
        });
    }

    #[test]
    fn instant_mixes_grid_renders_nine_pills() {
        let ctx = egui::Context::default();
        let texture = gradient_texture(&ctx);
        let mut count = 0;
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(640.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                instant_mixes(ui, &[0, 1, 2, 3, 4, 5, 6, 7, 8], 3, |ui, _| {
                    count += 1;
                    instant_mix_pill(ui, "Porch Light", Some(texture), false, true);
                });
            });
        });
        assert_eq!(count, 9);
    }

    #[test]
    fn a_mix_without_art_keeps_its_placeholder_note_uncovered() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(208.0, 56.0), Layout::top_down(Align::LEFT), |ui| {
                instant_mix_pill(ui, "Porch Light", None, false, true);
            });
        });
        let dot = output.shapes.iter().filter(|clipped| {
            let egui::Shape::Path(path) = &clipped.shape else {
                return false;
            };
            let size = path.visual_bounding_rect().size();
            (size.x - 8.0).abs() < 1.0 && (size.y - 8.0).abs() < 1.0
        });
        assert_eq!(
            dot.count(),
            0,
            "no centre dot is painted over the no-art note"
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn recap_card_stretches_to_the_height_its_caller_allocates() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let draw = |stretched: bool| {
            let mut height = 0.0;
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.allocate_ui_with_layout(
                    vec2(488.0, 300.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        let response = if stretched {
                            recap_card_with_height(
                                ui,
                                "Your 2026 so far",
                                "18,420 minutes.",
                                |ui, size| {
                                    ui.allocate_space(vec2(size, size));
                                },
                                236.0,
                            )
                        } else {
                            recap_card(ui, "Your 2026 so far", "18,420 minutes.", |ui, size| {
                                ui.allocate_space(vec2(size, size));
                            })
                        };
                        height = response.rect.height();
                    },
                );
            });
            output.drop_without_applying_deltas();
            height
        };
        let natural = draw(false);
        let stretched = draw(true);
        assert_eq!(stretched, natural.max(236.0) + 16.0);
        assert!(stretched > natural);
    }

    #[test]
    fn instant_mixes_keep_three_columns_inside_the_content_width() {
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui_with_layout(vec2(640.0, 300.0), Layout::top_down(Align::LEFT), |ui| {
                instant_mixes(ui, &[0, 1, 2], 1, |ui, _| {
                    rects.push(instant_mix_pill(ui, "Porch Light", None, false, true).rect);
                });
            });
        });
        assert_eq!(rects.len(), 3);
        for pair in rects.windows(2) {
            let gap = pair[1].min.x - pair[0].max.x;
            assert!((gap - space::CHIP_GAP).abs() < 0.5, "gap {gap}");
        }
        assert!(
            (rects[2].max.x - 640.0).abs() < 0.5,
            "the last column ends at {:?}",
            rects[2]
        );
        assert!((rects[0].width() - instant_mix_cell(640.0)).abs() < 0.5);
    }
}
