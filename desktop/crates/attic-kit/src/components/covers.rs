//! Covers from DESIGN.md, ported from `Cover.kt` and the cover pieces of `Tiles.kt`.
//!
//! A cover is a non-interactive square. `size: Some(s)` allocates an `s × s` rect; `None` takes the
//! width the parent gives and the same height. The row or tile around the cover handles clicks.
//! Every picture is a square texture the app has already centre-cropped, so the UV is always 0..1.

use egui::{
    Align2, Color32, Context, CornerRadius, Id, Image, Pos2, Rect, Response, Sense, TextureId, Ui,
    Vec2, pos2, vec2,
};

use crate::color::Scheme;
use crate::foundation::icon::symbol_job;
use crate::foundation::motion::COVER_FADE_MS;
use crate::foundation::scheme_scope::scheme;
use crate::shapes::{self, COOKIE, CornerRadii};
use crate::symbols::Symbol;

/// The shape a cover takes, from `CoverShape` in `Shapes.kt`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CoverShape {
    /// A rounded square whose radius follows the cover's measured side. The default.
    #[default]
    BySize,
    /// Square corners, as Compose's `RoundedCornerShape(0)`.
    Square,
    /// A circle, from Compose's `CircleShape`. Artists use [`CoverShape::Cookie`] instead.
    Circle,
    /// The nine-lobed cookie, from `CookieShape`. An artist's cover at every size.
    Cookie,
    /// Explicit whole-point corners, from Android's `RoundedCornerShape`.
    Rounded(u8),
}

/// The no-art note's size as a fraction of the cover side, from `Cover.kt`.
const NOTE_FRACTION: f32 = 0.46;
/// The Favourites heart's size as a fraction of the cover side, from `FavouritesArt`.
const HEART_FRACTION: f32 = 0.5;
/// The whole texture, which the app has already centre-cropped to a square.
const FULL_UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Which symbol sits on the ground when no picture covers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glyph {
    /// `music_note`, outlined, on a cover with no art.
    Note,
    /// `favorite`, filled, on Favourites.
    Heart,
}

/// The ground and glyph roles each variant takes from the scheme.
fn style_colors(colors: &Scheme, glyph: Glyph) -> (Color32, Color32) {
    match glyph {
        Glyph::Note => (colors.surface_container_highest, colors.on_surface_variant),
        Glyph::Heart => (colors.tertiary_container, colors.on_tertiary_container),
    }
}

/// The side to allocate: an explicit size, or all the width the parent gives.
fn cover_side(size: Option<f32>, available_width: f32) -> f32 {
    let side = match size {
        Some(side) if side.is_finite() => side,
        _ => available_width,
    };
    if side.is_finite() { side.max(0.0) } else { 0.0 }
}

/// Allocate the cover's square and return its rect and hover response.
fn cover_box(ui: &mut Ui, size: Option<f32>) -> Response {
    let side = cover_side(size, ui.available_width());
    ui.allocate_response(vec2(side, side), Sense::hover())
}

/// The corner radii of a shape at a measured side. A cookie has no rounded-rect corners.
fn radii(shape: CoverShape, side: f32) -> CornerRadii {
    match shape {
        CoverShape::BySize => shapes::cover(side),
        CoverShape::Square => CornerRadii::same(0.0),
        CoverShape::Circle => CornerRadii::same(0.5 * side),
        CoverShape::Cookie => CornerRadii::same(0.0),
        CoverShape::Rounded(radius) => CornerRadii::same((f32::from(radius)).min(0.5 * side)),
    }
}

/// The closed outline a cover's ground, picture and layer are clipped to.
fn outline(rect: Rect, shape: CoverShape) -> Vec<Pos2> {
    if shape == CoverShape::Cookie {
        COOKIE.outline(rect, 0.0)
    } else {
        shapes::rounded_rect_outline(rect, radii(shape, rect.width().min(rect.height())))
    }
}

/// Paint the ground in its own shape, as Android's `Modifier.clip` + `background` does.
fn paint_ground(ui: &Ui, rect: Rect, shape: CoverShape, color: Color32) {
    shapes::paint_filled(ui.painter(), &outline(rect, shape), color);
}

/// Centre a symbol in the cover without advancing the layout cursor, as `SymbolIcon` does.
fn paint_glyph(
    ui: &mut Ui,
    rect: Rect,
    symbol: Symbol,
    filled: bool,
    fraction: f32,
    tint: Color32,
) {
    let size = rect.width().min(rect.height()) * fraction;
    let glyph_rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
    crate::paint_text(
        ui,
        glyph_rect,
        symbol_job(symbol, size, filled, tint),
        Align2::CENTER_CENTER,
        None,
    );
}

/// The data-map key for the first paint of a texture, shared by every cover on this context.
fn fade_id(texture: TextureId) -> Id {
    Id::unique(("attic_kit::cover_fade", texture))
}

/// A picture's fade-in alpha and whether another frame is needed, from `COVER_FADE_MS`.
fn fade_alpha(first_seen_ms: Option<f64>, now_ms: f64) -> (f32, bool) {
    let elapsed = (now_ms - first_seen_ms.unwrap_or(now_ms)).max(0.0) as f32 * 1000.0;
    let alpha = (elapsed / COVER_FADE_MS).clamp(0.0, 1.0);
    (alpha, alpha < 1.0)
}

/// Record the first paint of a texture and return its alpha now, requesting repaints while it fades.
fn cover_fade(ctx: &Context, texture: TextureId, now_ms: f64) -> f32 {
    let id = fade_id(texture);
    let first = ctx.data(|data| data.get_temp::<f64>(id));
    let (alpha, pending) = fade_alpha(first, now_ms);
    if first.is_none() {
        ctx.data_mut(|data| data.insert_temp(id, now_ms));
    }
    if pending {
        ctx.request_repaint();
    }
    alpha
}

/// Tint that multiplies a texture down to `alpha`, keeping its hue.
fn fade_tint(alpha: f32) -> Color32 {
    Color32::from_white_alpha((255.0 * alpha.clamp(0.0, 1.0)).round() as u8)
}

/// Paint one cover picture, clipped to the cover's shape and faded from its ground.
fn paint_picture(ui: &Ui, texture: TextureId, rect: Rect, shape: CoverShape, alpha: f32) {
    if alpha <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let tint = fade_tint(alpha);
    if shape == CoverShape::Cookie {
        let mesh_outline = COOKIE.outline(rect, 0.0);
        shapes::paint_texture(ui.painter(), texture, &mesh_outline, rect, FULL_UV, tint);
    } else {
        Image::from_texture((texture, rect.size()))
            .corner_radius(radii(shape, rect.width().min(rect.height())).to_egui())
            .uv(FULL_UV)
            .tint(tint)
            .paint_at(ui, rect);
    }
}

/// The quarter of a mosaic at `row` and `column`; each quarter is exactly half the side.
fn mosaic_quarter(rect: Rect, row: usize, column: usize) -> Rect {
    let half = vec2(0.5 * rect.width(), 0.5 * rect.height());
    Rect::from_min_size(
        rect.min + vec2(column as f32 * half.x, row as f32 * half.y),
        half,
    )
}

/// Only the outer corner of a mosaic quarter takes the cover's radius; the inner three are square.
fn mosaic_corners(shape: CoverShape, side: f32, row: usize, column: usize) -> CornerRadius {
    let radius = radii(shape, side).to_egui();
    CornerRadius {
        nw: if row == 0 && column == 0 {
            radius.nw
        } else {
            0
        },
        ne: if row == 0 && column == 1 {
            radius.ne
        } else {
            0
        },
        sw: if row == 1 && column == 0 {
            radius.sw
        } else {
            0
        },
        se: if row == 1 && column == 1 {
            radius.se
        } else {
            0
        },
    }
}

/// An album, playlist or folder cover, ported from `Cover`.
///
/// The ground is `surfaceContainerHighest` in `shape`, with an outlined `music_note` at 46% of the
/// side in `onSurfaceVariant` when no picture covers it. `size: None` fills the available width.
/// The cover itself is not clickable; the row or tile around it is.
pub fn cover(
    ui: &mut Ui,
    art: Option<TextureId>,
    size: Option<f32>,
    shape: CoverShape,
) -> Response {
    let response = cover_box(ui, size);
    let rect = response.rect;
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return response;
    }
    let colors = scheme(ui);
    let (ground, glyph_tint) = style_colors(&colors, Glyph::Note);
    paint_ground(ui, rect, shape, ground);
    paint_glyph(
        ui,
        rect,
        Symbol::MusicNote,
        false,
        NOTE_FRACTION,
        glyph_tint,
    );
    if let Some(texture) = art {
        let alpha = cover_fade(ui.ctx(), texture, ui.input(|input| input.time));
        paint_picture(ui, texture, rect, shape, alpha);
    }
    response
}

/// An artist's cookie cover, ported from `ArtistCover`. Never a circle.
pub fn artist_cover(ui: &mut Ui, art: Option<TextureId>, size: Option<f32>) -> Response {
    cover(ui, art, size, CoverShape::Cookie)
}

/// A mosaic of four covers from different albums, ported from `Mosaic`.
///
/// Four or more textures fill a 2 × 2 grid in reading order with no gap; fewer fall back to the
/// first cover. Android does not use a mosaic with the cookie shape, so that shape falls back to its
/// first cover too. Each quarter rounds only its outer corner by the cover's radius.
pub fn mosaic(ui: &mut Ui, arts: &[TextureId], size: Option<f32>, shape: CoverShape) -> Response {
    if arts.len() < 4 || shape == CoverShape::Cookie {
        return cover(ui, arts.first().copied(), size, shape);
    }
    let response = cover_box(ui, size);
    let rect = response.rect;
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return response;
    }
    let ground = style_colors(&scheme(ui), Glyph::Note).0;
    paint_ground(ui, rect, shape, ground);
    let now_ms = ui.input(|input| input.time);
    let ctx = ui.ctx().clone();
    let side = rect.width().min(rect.height());
    for (index, &texture) in arts.iter().take(4).enumerate() {
        let row = index / 2;
        let column = index % 2;
        let quarter = mosaic_quarter(rect, row, column);
        let alpha = cover_fade(&ctx, texture, now_ms);
        if alpha <= 0.0 {
            continue;
        }
        Image::from_texture((texture, quarter.size()))
            .corner_radius(mosaic_corners(shape, side, row, column))
            .uv(FULL_UV)
            .tint(fade_tint(alpha))
            .paint_at(ui, quarter);
    }
    response
}

/// The Favourites art, ported from `FavouritesArt`: a filled heart at half the side on
/// `tertiaryContainer`, in `onTertiaryContainer`.
pub fn favourites_art(ui: &mut Ui, size: Option<f32>, shape: CoverShape) -> Response {
    let response = cover_box(ui, size);
    let rect = response.rect;
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return response;
    }
    let (ground, glyph_tint) = style_colors(&scheme(ui), Glyph::Heart);
    paint_ground(ui, rect, shape, ground);
    paint_glyph(ui, rect, Symbol::Favorite, true, HEART_FRACTION, glyph_tint);
    response
}

/// The ground and note of a cover with no art, ported from `NoArt`.
pub fn no_art(ui: &mut Ui, size: Option<f32>, shape: CoverShape) -> Response {
    cover(ui, None, size, shape)
}

/// Whether the cover's outline follows the cookie mesh, for tests of the shape variants.
#[cfg(test)]
fn is_cookie(rect: Rect, shape: CoverShape) -> bool {
    outline(rect, shape).len() == COOKIE.outline(rect, 0.0).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::install;

    fn frame_input(time: f64) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
            time: Some(time),
            ..Default::default()
        }
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        install(&ctx);
        crate::foundation::scheme_scope::set_app_scheme(&ctx, &Scheme::app(false));
        ctx
    }

    #[test]
    fn cover_side_follows_size_or_available_width() {
        assert_eq!(cover_side(Some(48.0), 320.0), 48.0);
        assert_eq!(cover_side(None, 320.0), 320.0);
        assert_eq!(cover_side(Some(f32::NAN), 240.0), 240.0);
        assert_eq!(cover_side(None, f32::INFINITY), 0.0);
        assert_eq!(cover_side(Some(-5.0), 320.0), 0.0);
    }

    #[test]
    fn corner_radii_follow_the_cover_size_and_shape() {
        assert_eq!(radii(CoverShape::BySize, 48.0), CornerRadii::same(8.0));
        assert_eq!(radii(CoverShape::BySize, 64.0), CornerRadii::same(12.0));
        assert_eq!(radii(CoverShape::BySize, 128.0), CornerRadii::same(16.0));
        assert_eq!(radii(CoverShape::BySize, 180.0), CornerRadii::same(20.0));
        assert_eq!(radii(CoverShape::BySize, 200.0), CornerRadii::same(28.0));
        assert_eq!(radii(CoverShape::Square, 200.0), CornerRadii::same(0.0));
        assert_eq!(radii(CoverShape::Circle, 40.0), CornerRadii::same(20.0));
        assert_eq!(radii(CoverShape::Rounded(9), 40.0), CornerRadii::same(9.0));
        assert_eq!(
            radii(CoverShape::Rounded(30), 40.0),
            CornerRadii::same(20.0)
        );
    }

    #[test]
    fn only_the_cookie_uses_the_radial_mesh() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(64.0, 64.0));
        assert!(is_cookie(rect, CoverShape::Cookie));
        assert!(!is_cookie(rect, CoverShape::BySize));
        assert!(!is_cookie(rect, CoverShape::Square));
        assert!(!is_cookie(rect, CoverShape::Circle));
        assert!(!is_cookie(rect, CoverShape::Rounded(12)));
        for shape in [
            CoverShape::BySize,
            CoverShape::Square,
            CoverShape::Circle,
            CoverShape::Cookie,
            CoverShape::Rounded(12),
        ] {
            for point in outline(rect, shape) {
                assert!(
                    rect.contains(point),
                    "{shape:?} leaves its box at {point:?}"
                );
            }
        }
    }

    #[test]
    fn mosaic_quarters_exactly_halve_the_side() {
        let rect = Rect::from_min_size(pos2(20.0, 30.0), vec2(96.0, 96.0));
        assert_eq!(
            mosaic_quarter(rect, 0, 0),
            Rect::from_min_size(pos2(20.0, 30.0), vec2(48.0, 48.0))
        );
        assert_eq!(
            mosaic_quarter(rect, 0, 1),
            Rect::from_min_size(pos2(68.0, 30.0), vec2(48.0, 48.0))
        );
        assert_eq!(
            mosaic_quarter(rect, 1, 0),
            Rect::from_min_size(pos2(20.0, 78.0), vec2(48.0, 48.0))
        );
        assert_eq!(
            mosaic_quarter(rect, 1, 1),
            Rect::from_min_size(pos2(68.0, 78.0), vec2(48.0, 48.0))
        );
        let corners = mosaic_corners(CoverShape::Rounded(12), 96.0, 0, 0);
        assert_eq!(corners.nw, 12);
        assert_eq!((corners.ne, corners.sw, corners.se), (0, 0, 0));
        let corners = mosaic_corners(CoverShape::Rounded(12), 96.0, 1, 1);
        assert_eq!(corners.se, 12);
        assert_eq!((corners.nw, corners.ne, corners.sw), (0, 0, 0));
    }

    #[test]
    fn each_variant_takes_its_own_ground_and_glyph_roles() {
        let colors = Scheme::app(false);
        let (note_ground, note_tint) = style_colors(&colors, Glyph::Note);
        let (heart_ground, heart_tint) = style_colors(&colors, Glyph::Heart);
        assert_eq!(note_ground, colors.surface_container_highest);
        assert_eq!(note_tint, colors.on_surface_variant);
        assert_eq!(heart_ground, colors.tertiary_container);
        assert_eq!(heart_tint, colors.on_tertiary_container);
        assert_eq!(NOTE_FRACTION, 0.46);
        assert_eq!(HEART_FRACTION, 0.5);
    }

    #[test]
    fn fade_starts_empty_and_settles_after_one_hundred_twenty_ms() {
        assert_eq!(fade_alpha(None, 1.0), (0.0, true));
        assert_eq!(fade_alpha(Some(1.0), 1.0), (0.0, true));
        let (half, pending) = fade_alpha(Some(1.0), 1.06);
        assert!((half - 0.5).abs() < 1e-5);
        assert!(pending);
        assert_eq!(fade_alpha(Some(1.0), 1.12), (1.0, false));
        assert_eq!(fade_alpha(Some(1.0), 2.0), (1.0, false));
        assert_eq!(fade_alpha(Some(2.0), 1.0), (0.0, true));
        assert_eq!(fade_tint(0.0).a(), 0);
        assert_eq!(fade_tint(1.0).a(), 255);
    }

    #[test]
    fn covers_render_at_the_spec_sizes_and_are_not_clickable() {
        let ctx = context();
        let texture = TextureId::User(7);
        let output = ctx.run_ui(frame_input(0.0), |ui| {
            for size in [40.0, 48.0, 64.0, 128.0, 180.0, 200.0] {
                let response = cover(ui, Some(texture), Some(size), CoverShape::BySize);
                assert_eq!(response.rect.size(), vec2(size, size));
            }
            for (shape, art) in [
                (CoverShape::BySize, Some(texture)),
                (CoverShape::Square, None),
                (CoverShape::Circle, None),
                (CoverShape::Cookie, None),
                (CoverShape::Rounded(9), Some(texture)),
            ] {
                assert_eq!(
                    cover(ui, art, Some(56.0), shape).rect.size(),
                    vec2(56.0, 56.0)
                );
                assert_eq!(no_art(ui, Some(56.0), shape).rect.size(), vec2(56.0, 56.0));
                assert_eq!(
                    artist_cover(ui, art, Some(56.0)).rect.size(),
                    vec2(56.0, 56.0)
                );
                assert_eq!(
                    favourites_art(ui, Some(56.0), shape).rect.size(),
                    vec2(56.0, 56.0)
                );
                assert_eq!(
                    mosaic(
                        ui,
                        &[
                            texture,
                            TextureId::User(8),
                            TextureId::User(9),
                            TextureId::User(10),
                        ],
                        Some(56.0),
                        shape,
                    )
                    .rect
                    .size(),
                    vec2(56.0, 56.0)
                );
            }
            assert_eq!(
                mosaic(ui, &[texture], Some(56.0), CoverShape::Cookie)
                    .rect
                    .size(),
                vec2(56.0, 56.0)
            );
            assert_eq!(
                mosaic(ui, &[], Some(56.0), CoverShape::BySize).rect.size(),
                vec2(56.0, 56.0)
            );
        });
        assert!(
            ctx.requested_repaint_last_pass(),
            "a new texture must fade in"
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn a_cover_without_a_size_fills_the_width_as_a_square() {
        let ctx = context();
        let output = ctx.run_ui(frame_input(0.0), |ui| {
            let response = no_art(ui, None, CoverShape::BySize);
            assert_eq!(response.rect.size(), vec2(320.0, 320.0));
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn hovering_a_cover_reports_hover_but_no_click() {
        let ctx = context();
        let center = pos2(30.0, 30.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };

        let mut hovered = false;
        for (time, events) in [
            (0.0, vec![egui::Event::PointerMoved(center)]),
            (0.016, vec![egui::Event::PointerMoved(center)]),
        ] {
            let frame = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..frame_input(time)
                },
                |ui| hovered = no_art(ui, Some(60.0), CoverShape::BySize).hovered(),
            );
            frame.drop_without_applying_deltas();
        }
        assert!(hovered, "the cover is a hover target");

        let mut clicked = true;
        for (time, events) in [(0.032, vec![press(true)]), (0.048, vec![press(false)])] {
            let frame = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..frame_input(time)
                },
                |ui| clicked = no_art(ui, Some(60.0), CoverShape::BySize).clicked(),
            );
            frame.drop_without_applying_deltas();
        }
        assert!(!clicked, "covers are not interactive");
    }

    #[test]
    fn textures_fade_in_over_successive_frames() {
        let ctx = context();
        let texture = TextureId::User(11);
        let first = ctx.run_ui(frame_input(0.0), |ui| {
            cover(ui, Some(texture), Some(64.0), CoverShape::BySize);
        });
        assert!(ctx.requested_repaint_last_pass());
        first.drop_without_applying_deltas();
        let start = ctx.data(|data| data.get_temp::<f64>(fade_id(texture)));
        assert_eq!(start, Some(0.0));

        let middle = ctx.run_ui(frame_input(0.06), |ui| {
            cover(ui, Some(texture), Some(64.0), CoverShape::BySize);
        });
        assert!(ctx.requested_repaint_last_pass());
        middle.drop_without_applying_deltas();
        let (alpha, _) = fade_alpha(start, 0.06);
        assert!((alpha - 0.5).abs() < 1e-5);

        let settled = ctx.run_ui(frame_input(0.12), |ui| {
            cover(ui, Some(texture), Some(64.0), CoverShape::BySize);
        });
        settled.drop_without_applying_deltas();
        assert_eq!(fade_alpha(start, 0.12).0, 1.0);
    }
}
