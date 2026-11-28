//! The ten Recap cards. Every card draws into a rect of 9:16 proportions, so the story, the
//! thumbnails, the deck and the share image use one drawing. Canvas units are the design's 360 ×
//! 640; [`Canvas`] scales them to the rect it is given.

use attic_kit::shapes::{COOKIE, CornerRadii, PUFF, SUNNY, Wave, rounded_rect_outline};
use attic_kit::typography::{font_name_for, optical_size_for};
use attic_kit::{CoverShape, Scheme, Symbol, TypeStyle, with_scheme};
use attic_radio::recap::ListenerType;
use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, Pos2, Rect, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::model::recap::{
    CardArtistRow, CardContent, CardSongRow, ClockCardData, Highlight, HighlightsCardData,
    IntroCardData, LanguagesCardData, MinutesCardData, RecapCardData, SummaryBlock,
    SummaryCardData, TopArtistCardData, TopArtistsCardData, TopSongCardData, TopSongsCardData,
};
use crate::screens::Covers;
use crate::services::library::CoverKey;

/// The width the card is designed on. Its height is `CARD_H`.
const CARD_W: f32 = 360.0;
const CARD_H: f32 = 640.0;
const GOLDEN_RATIO: f32 = CARD_H / CARD_W;

/// The fixed seed a card takes when its cover has no art (DESIGN.md, Recap cards).
fn fallback_seed() -> Color32 {
    Color32::from_rgb(0x67, 0x50, 0xA4)
}

/// A font face for a card style. The card's cut instances are not in the kit yet, so the nearest
/// cut the kit ships is used: width and roundness first, then weight, then optical size.
fn face(weight: u16, width: u16, round: u16, opsz: u16) -> &'static str {
    for candidate_opsz in [opsz, 45, 36, 28, 22, 16, 14, 12] {
        for candidate_weight in [weight, 700, 500, 400] {
            for candidate_round in [round, 100, 0] {
                for candidate_width in [width, 100, 75, 50] {
                    if let Some(name) = font_name_for(
                        candidate_weight,
                        candidate_width,
                        candidate_round,
                        candidate_opsz,
                    ) {
                        return name;
                    }
                }
            }
        }
    }
    attic_kit::TYPE_SCALE.body_medium.font
}

/// `cardText` from `ExpressiveRecapCards.kt`: Google Sans Flex at a card size and axes.
fn card_style(
    size: f32,
    line: f32,
    weight: u16,
    width: u16,
    round: u16,
    tracking: f32,
) -> TypeStyle {
    let opsz = optical_size_for(size);
    TypeStyle {
        name: "cardText",
        font: face(weight, width, round, opsz),
        size,
        line_height: line,
        letter_spacing: tracking * size,
        weight,
        width,
        round,
        optical_size: opsz,
    }
}

/// A card's display line: heavy, rounded, tracked in a little.
fn headline(size: f32, line: f32) -> TypeStyle {
    card_style(size, line, 800, 100, 100, -0.02)
}

/// A card's label.
fn label() -> TypeStyle {
    card_style(18.0, 24.0, 600, 100, 0, 0.0)
}

/// The default card body.
fn body() -> TypeStyle {
    card_style(16.0, 23.0, 500, 100, 0, 0.0)
}

/// Mix two scheme roles. Android's `lerp` on sRGB channels.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t.clamp(0.0, 1.0))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        255,
    )
}

/// The same role at a lower opacity, for the 76% lines on the ranked cards and the footer pill.
fn faded(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * alpha) as u8)
}

/// A scaled 360 × 640 canvas anchored at `origin`.
#[derive(Clone, Copy, Debug)]
struct Canvas {
    origin: Pos2,
    scale: f32,
    corners: CornerRadii,
}

impl Canvas {
    fn new(rect: Rect, corners: CornerRadii) -> Self {
        Self {
            origin: rect.min,
            scale: (rect.width() / CARD_W).max(0.0),
            corners,
        }
    }

    /// A rect in canvas units.
    fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + vec2(x, y) * self.scale,
            vec2(w, h) * self.scale,
        )
    }

    fn pt(self, value: f32) -> f32 {
        value * self.scale
    }

    fn style(self, style: TypeStyle) -> TypeStyle {
        TypeStyle {
            size: style.size * self.scale,
            line_height: style.line_height * self.scale,
            letter_spacing: style.letter_spacing * self.scale,
            ..style
        }
    }

    fn job(
        self,
        style: TypeStyle,
        text: &str,
        color: Color32,
        width: f32,
        lines: usize,
    ) -> LayoutJob {
        let style = self.style(style);
        let mut format: TextFormat = style.text_format(color);
        if lines == 1 {
            format.line_height = None;
        }
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = width.max(0.0);
        job.wrap.max_rows = lines.max(1);
        job.wrap.break_anywhere = lines == 1;
        job.wrap.overflow_character = Some('…');
        job
    }

    /// The height of a job, for stacking card text from the bottom.
    fn height(self, ui: &Ui, style: TypeStyle, text: &str, width: f32, lines: usize) -> f32 {
        ui.painter()
            .layout_job(self.job(style, text, Color32::WHITE, width, lines))
            .rect
            .height()
    }

    /// Paint a galley at a point. `ui.put` centres the label in its child layout.
    fn galley(self, ui: &Ui, at: Pos2, job: LayoutJob, color: Color32) {
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(at, galley, color);
    }

    /// Text at the rect's top, wrapping up to `lines`.
    fn text(
        self,
        ui: &mut Ui,
        rect: Rect,
        style: TypeStyle,
        text: &str,
        color: Color32,
        lines: usize,
    ) {
        if rect.width() <= 0.0 {
            return;
        }
        let job = self.job(style, text, color, rect.width(), lines);
        self.galley(ui, rect.min, job, color);
    }

    /// Text starting at the rect's edge, centred vertically.
    fn text_vcenter(
        self,
        ui: &mut Ui,
        rect: Rect,
        style: TypeStyle,
        text: &str,
        color: Color32,
        lines: usize,
    ) {
        if rect.width() <= 0.0 {
            return;
        }
        let job = self.job(style, text, color, rect.width(), lines);
        let galley = ui.painter().layout_job(job);
        let at = pos2(rect.min.x, rect.center().y - galley.rect.height() * 0.5);
        ui.painter().galley(at, galley, color);
    }

    /// Text centred in the rect.
    fn text_center(
        self,
        ui: &mut Ui,
        rect: Rect,
        style: TypeStyle,
        text: &str,
        color: Color32,
        lines: usize,
    ) {
        if rect.width() <= 0.0 {
            return;
        }
        let job = self.job(style, text, color, rect.width(), lines);
        let galley = ui.painter().layout_job(job);
        let at = pos2(
            rect.center().x - galley.rect.width() * 0.5,
            rect.center().y - galley.rect.height() * 0.5,
        );
        ui.painter().galley(at, galley, color);
    }

    /// One line, shrunk to fit instead of wrapping or eliding.
    fn fit(
        self,
        ui: &mut Ui,
        rect: Rect,
        style: TypeStyle,
        text: &str,
        color: Color32,
        center: bool,
    ) {
        if rect.width() <= 0.0 {
            return;
        }
        let mut job = self.job(style, text, color, f32::INFINITY, usize::MAX);
        let width = ui.painter().layout_job(job.clone()).rect.width();
        if width > rect.width() && width > 0.0 {
            let k = rect.width() / width;
            let scaled = self.style(style);
            let mut format: TextFormat = scaled.text_format(color);
            format.font_id.size *= k;
            if let Some(line) = format.line_height.as_mut() {
                *line *= k;
            }
            format.extra_letter_spacing *= k;
            job = LayoutJob::single_section(text.to_owned(), format);
            job.wrap.max_width = f32::INFINITY;
        }
        let galley = ui.painter().layout_job(job);
        let y = if center {
            rect.center().y - galley.rect.height() * 0.5
        } else {
            rect.min.y
        };
        ui.painter().galley(pos2(rect.min.x, y), galley, color);
    }

    /// A square cover at a canvas rect. The texture is asked for at the drawn size.
    fn cover(
        self,
        ui: &mut Ui,
        covers: &dyn Covers,
        key: &CoverKey,
        rect: Rect,
        shape: CoverShape,
    ) {
        if rect.width() <= 0.0 {
            return;
        }
        let art = covers.texture(key, rect.width());
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            attic_kit::cover(ui, art, Some(rect.width()), shape);
        });
    }

    /// An artist's cookie at a canvas rect.
    fn artist(self, ui: &mut Ui, covers: &dyn Covers, key: Option<&CoverKey>, rect: Rect) {
        if rect.width() <= 0.0 {
            return;
        }
        let art = key.and_then(|key| covers.texture(key, rect.width()));
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            attic_kit::artist_cover(ui, art, Some(rect.width()));
        });
    }
}

/// A 360-unit canvas style, for the Recap page's own card-text instances.
pub(crate) fn card_text_style(
    size: f32,
    line: f32,
    weight: u16,
    width: u16,
    round: u16,
    tracking: f32,
) -> TypeStyle {
    card_style(size, line, weight, width, round, tracking)
}

/// Card text at a page rect, in points rather than canvas units.
pub(crate) fn card_text(
    ui: &mut Ui,
    rect: Rect,
    style: TypeStyle,
    text: &str,
    color: Color32,
    lines: usize,
    center: bool,
) {
    let c = Canvas {
        origin: rect.min,
        scale: 1.0,
        corners: CornerRadii::same(0.0),
    };
    if center {
        c.text_center(ui, rect, style, text, color, lines);
    } else {
        c.text(ui, rect, style, text, color, lines);
    }
}

/// One line of card text scaled down to fit `rect`.
pub(crate) fn fit_text(
    ui: &mut Ui,
    rect: Rect,
    style: TypeStyle,
    text: &str,
    color: Color32,
    center: bool,
) {
    let c = Canvas {
        origin: rect.min,
        scale: 1.0,
        corners: CornerRadii::same(0.0),
    };
    c.fit(ui, rect, style, text, color, center);
}

/// The scheme roles a card takes. Ground and ink are the pair DESIGN.md gives the card.
#[derive(Clone, Copy, Debug)]
struct Ink {
    ground: Color32,
    ink: Color32,
}

impl Ink {
    fn surface(s: &Scheme) -> Self {
        Self {
            ground: s.surface_container,
            ink: s.on_surface,
        }
    }
    fn primary(s: &Scheme) -> Self {
        Self {
            ground: s.primary,
            ink: s.on_primary,
        }
    }
    fn primary_container(s: &Scheme) -> Self {
        Self {
            ground: s.primary_container,
            ink: s.on_primary_container,
        }
    }
    fn tertiary_container(s: &Scheme) -> Self {
        Self {
            ground: s.tertiary_container,
            ink: s.on_tertiary_container,
        }
    }
}

fn paint_ground(ui: &Ui, c: Canvas, ink: Ink, corners: CornerRadii) {
    let outline = rounded_rect_outline(c.rect(0.0, 0.0, CARD_W, CARD_H), corners);
    attic_kit::shapes::paint_filled(ui.painter(), &outline, ink.ground);
}

/// Corners given in canvas units, scaled to the drawn card.
fn scale_corners(c: Canvas, corners: CornerRadii) -> CornerRadii {
    CornerRadii {
        nw: c.pt(corners.nw),
        ne: c.pt(corners.ne),
        sw: c.pt(corners.sw),
        se: c.pt(corners.se),
    }
}

/// The mark, the name and the period at the card's foot.
fn footer(ui: &mut Ui, c: Canvas, period: &str, ink: Ink) {
    let y = CARD_H - 20.0 - 28.0;
    let mark = c.rect(24.0, y, 28.0, 28.0);
    ui.painter()
        .rect_filled(mark, c.pt(9.0).round() as u8, ink.ink);
    let mark_h = c.pt(16.0);
    let mark_at = Rect::from_center_size(mark.center(), vec2(c.pt(16.0 * 36.0 / 51.5), mark_h));
    ui.scope_builder(UiBuilder::new().max_rect(mark_at), |ui| {
        attic_kit::mark(ui, mark_h, ink.ground);
    });

    let period_style = card_style(13.0, 16.0, 600, 100, 0, 0.0);
    let period_w = ui
        .painter()
        .layout_job(c.job(period_style, period, ink.ink, f32::INFINITY, 1))
        .rect
        .width()
        + c.pt(20.0);
    let pill = Rect::from_min_size(
        pos2(
            c.origin.x + c.pt(CARD_W - 24.0) - period_w,
            c.origin.y + c.pt(y),
        ),
        vec2(period_w, c.pt(28.0)),
    );
    ui.painter().rect_filled(
        pill,
        c.pt(14.0).min(pill.height() * 0.5),
        faded(ink.ink, 0.14),
    );
    c.text_center(
        ui,
        Rect::from_min_size(
            pos2(pill.min.x + c.pt(10.0), pill.min.y),
            vec2(period_w - c.pt(20.0), pill.height()),
        ),
        period_style,
        period,
        ink.ink,
        1,
    );
    let name_x = mark.max.x + c.pt(8.0);
    let name_w = pill.min.x - c.pt(8.0) - name_x;
    c.text_vcenter(
        ui,
        Rect::from_min_size(pos2(name_x, c.origin.y + c.pt(y)), vec2(name_w, c.pt(28.0))),
        card_style(16.0, 20.0, 700, 100, 100, 0.0),
        attic_core::strings::CARD_FOOTER_NAME,
        ink.ink,
        1,
    );
}

/// The wave `drawWave` uses, in canvas units.
#[derive(Clone, Copy, Debug)]
struct WaveSpec {
    x: f32,
    y: f32,
    w: f32,
    wavelength: f32,
    amplitude: f32,
    phase: f32,
    stroke: f32,
    color: Color32,
}

fn wave(c: Canvas, spec: WaveSpec, painter: &egui::Painter) {
    let w = Wave {
        start_x: c.origin.x + c.pt(spec.x),
        end_x: c.origin.x + c.pt(spec.x + spec.w),
        center_y: c.origin.y + c.pt(spec.y),
        wavelength: c.pt(spec.wavelength),
        amplitude: c.pt(spec.amplitude),
        phase: spec.phase,
        stroke: c.pt(spec.stroke),
    };
    w.paint(painter, spec.color);
}

fn intro(ui: &mut Ui, c: Canvas, s: &Scheme, data: &IntroCardData, period: &str) {
    let ink = Ink::surface(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 40.0, 312.0, 160.0),
        headline(54.0, 52.0),
        &data.line,
        s.on_surface,
        3,
    );
    let side = 148.0;
    let gap = 8.0;
    let bottom = CARD_H - 74.0;
    // The second row of digits starts here. Give the body exactly the room above it, so the
    // bottom line cannot run into the tiles at any card size.
    let grid_top = bottom - 2.0 * side - gap;
    c.text(
        ui,
        c.rect(24.0, 214.0, 312.0, grid_top - 214.0),
        card_style(17.0, 24.0, 500, 100, 0, 0.0),
        &data.body,
        s.on_surface_variant,
        4,
    );

    for (index, ch) in data.word.chars().enumerate() {
        let row = index / 2;
        let column = index % 2;
        let rect = c.rect(
            28.0 + column as f32 * (side + gap),
            bottom - (row + 1) as f32 * side - row as f32 * gap,
            side,
            side,
        );
        let (fill, ink_color) = match index {
            0 => (s.primary, s.on_primary),
            1 => (s.primary_container, s.on_primary_container),
            2 => (s.surface_container_highest, s.primary),
            _ => (s.tertiary_container, s.on_tertiary_container),
        };
        match index {
            0 => {
                ui.painter()
                    .circle_filled(rect.center(), rect.width() * 0.5, fill);
            }
            1 => {
                let outline = COOKIE.outline(rect, 0.0);
                attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
            }
            2 => {
                let outline = rounded_rect_outline(
                    rect,
                    CornerRadii {
                        nw: c.pt(74.0),
                        ne: c.pt(74.0),
                        sw: c.pt(24.0),
                        se: c.pt(24.0),
                    },
                );
                attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
            }
            _ => {
                let outline = PUFF.outline(rect, 0.0);
                attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
            }
        }
        c.text_center(
            ui,
            rect,
            card_style(104.0, 104.0, 800, 100, 100, 0.0),
            &ch.to_string(),
            ink_color,
            1,
        );
    }
    footer(ui, c, period, ink);
}

fn minutes(ui: &mut Ui, c: Canvas, s: &Scheme, data: &MinutesCardData, period: &str, figure: &str) {
    let ink = Ink::primary(s);
    paint_ground(ui, c, ink, c.corners);
    let band = c.rect(0.0, 72.0, CARD_W, 112.0);
    let thumb = 348.0 * data.progress.clamp(0.0, 1.0);
    let mut painter = ui.painter().clone();
    painter.set_clip_rect(band.intersect(ui.clip_rect()));
    wave(
        c,
        WaveSpec {
            x: -48.0,
            y: 72.0 + 56.0,
            w: thumb - 22.0 + 48.0,
            wavelength: 96.0,
            amplitude: 26.0,
            phase: 0.5,
            stroke: 18.0,
            color: s.on_primary,
        },
        &painter,
    );
    let handle = c.rect(thumb, 72.0, 12.0, 112.0);
    painter.rect_filled(handle, c.pt(6.0).min(handle.height() * 0.5), s.on_primary);
    let off_start = thumb + 26.0;
    if off_start < CARD_W {
        let rest = c.rect(off_start, 72.0 + 47.0, 372.0 - off_start, 18.0);
        painter.rect_filled(rest, c.pt(9.0).min(rest.height() * 0.5), s.inverse_primary);
    }

    let bottom = CARD_H - 80.0;
    let detail_style = card_style(18.0, 26.0, 500, 100, 0, 0.0);
    let detail_h = c.height(ui, detail_style, &data.detail, 312.0, 3);
    let unit_style = card_style(49.0, 52.0, 800, 100, 100, 0.0);
    let unit_h = c.height(ui, unit_style, &data.unit, 312.0, 1);
    let figure_style = card_style(156.0, 128.0, 800, 50, 100, -0.01);
    let figure_h = c.height(ui, figure_style, figure, 312.0, 1);
    let label = label();
    let label_h = c.height(ui, label, &data.lead, 312.0, 1);
    let mut y = bottom - detail_h;
    c.text(
        ui,
        Rect::from_min_size(
            pos2(c.origin.x + c.pt(24.0), y),
            vec2(c.pt(312.0), detail_h),
        ),
        detail_style,
        &data.detail,
        s.on_primary,
        3,
    );
    y -= 14.0 * c.scale;
    y -= unit_h;
    c.text(
        ui,
        Rect::from_min_size(pos2(c.origin.x + c.pt(22.0), y), vec2(c.pt(312.0), unit_h)),
        unit_style,
        &data.unit,
        s.on_primary,
        1,
    );
    y -= figure_h;
    c.fit(
        ui,
        Rect::from_min_size(
            pos2(c.origin.x + c.pt(21.0), y),
            vec2(c.pt(312.0), figure_h),
        ),
        figure_style,
        figure,
        s.on_primary,
        false,
    );
    y -= label_h;
    c.text(
        ui,
        Rect::from_min_size(pos2(c.origin.x + c.pt(24.0), y), vec2(c.pt(312.0), label_h)),
        label,
        &data.lead,
        s.on_primary,
        1,
    );
    footer(ui, c, period, ink);
}

/// The geometry and palette of a ranked row on card 4.
#[derive(Clone, Copy, Debug)]
struct SongRowOpts {
    y: f32,
    height: f32,
    corners: CornerRadii,
    palette: Ink,
}

fn song_row(ui: &mut Ui, c: Canvas, covers: &dyn Covers, row: &CardSongRow, opts: SongRowOpts) {
    let (y, height) = (opts.y, opts.height);
    let (fill, ink) = (opts.palette.ground, opts.palette.ink);
    let rect = c.rect(24.0, y, 312.0, height);
    let outline = rounded_rect_outline(rect, scale_corners(c, opts.corners));
    attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
    let first = row.rank == 1;
    let rank = c.rect(24.0 + 12.0, y + (height - 22.0) * 0.5, 20.0, 22.0);
    c.text_center(
        ui,
        rank,
        card_style(22.0, 22.0, 800, 100, 100, 0.0),
        &row.rank.to_string(),
        ink,
        1,
    );
    let cover_size = if first { 72.0 } else { 48.0 };
    let cover_x = 24.0 + 12.0 + 20.0 + 10.0;
    c.cover(
        ui,
        covers,
        &row.cover,
        c.rect(
            cover_x,
            y + (height - cover_size) * 0.5,
            cover_size,
            cover_size,
        ),
        CoverShape::Rounded(if first { 16 } else { 12 }),
    );
    let text_x = cover_x + cover_size + 10.0;
    let text_w = 312.0 - (text_x - 24.0) - 16.0 - 56.0;
    if first {
        c.text(
            ui,
            c.rect(text_x, y + (height - 52.0) * 0.5, text_w, 26.0),
            card_style(20.0, 23.0, 800, 100, 100, 0.0),
            &row.title,
            ink,
            2,
        );
        c.text(
            ui,
            c.rect(text_x, y + (height - 52.0) * 0.5 + 28.0, text_w, 17.0),
            card_style(13.0, 17.0, 500, 100, 0, 0.0),
            &row.artist,
            faded(ink, 0.76),
            1,
        );
    } else {
        c.text(
            ui,
            c.rect(text_x, y + (height - 42.0) * 0.5, text_w, 21.0),
            card_style(16.0, 21.0, 700, 100, 0, 0.0),
            &row.title,
            ink,
            1,
        );
        c.text(
            ui,
            c.rect(text_x, y + (height - 42.0) * 0.5 + 22.0, text_w, 17.0),
            card_style(13.0, 17.0, 500, 100, 0, 0.0),
            &row.artist,
            faded(ink, 0.76),
            1,
        );
    }
    let count = c.rect(
        24.0 + 312.0 - 16.0 - 56.0,
        y + (height - 34.0) * 0.5,
        56.0,
        20.0,
    );
    c.text_center(
        ui,
        count,
        card_style(19.0, 20.0, 800, 100, 0, 0.0),
        &row.plays_figure,
        ink,
        1,
    );
    c.text_center(
        ui,
        c.rect(count.min.x, count.min.y + c.pt(21.0), 56.0, 12.0),
        card_style(10.0, 12.0, 600, 100, 0, 0.0),
        &row.plays_word,
        faded(ink, 0.76),
        1,
    );
}

fn top_song(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    data: &TopSongCardData,
    period: &str,
) {
    let ink = Ink::primary_container(s);
    paint_ground(ui, c, ink, c.corners);
    if let Some(key) = &data.cover {
        c.cover(
            ui,
            covers,
            key,
            c.rect(24.0, 24.0, 312.0, 312.0),
            CoverShape::Rounded(28),
        );
    } else {
        attic_kit::no_art(ui, Some(c.pt(312.0)), CoverShape::Rounded(28));
    }
    let y = 24.0 + 312.0 + 18.0;
    let badge = c.rect(224.0, y, 112.0, 112.0);
    let outline = SUNNY.outline(badge, 0.0);
    attic_kit::shapes::paint_filled(ui.painter(), &outline, s.primary);
    let text_x = 24.0;
    let text_w = 224.0 - 8.0 - 24.0;
    c.text(
        ui,
        c.rect(text_x, y + 2.0, text_w, 24.0),
        label(),
        &data.label,
        s.on_primary_container,
        1,
    );
    c.text(
        ui,
        c.rect(text_x, y + 34.0, text_w, 72.0),
        headline(34.0, 36.0),
        &data.title,
        s.on_primary_container,
        2,
    );
    c.text(
        ui,
        c.rect(text_x, y + 112.0, text_w, 40.0),
        card_style(15.0, 20.0, 500, 100, 0, 0.0),
        &data.artist,
        s.on_surface_variant,
        2,
    );
    c.fit(
        ui,
        Rect::from_min_size(
            pos2(badge.min.x + c.pt(14.0), badge.center().y - c.pt(20.0)),
            vec2(badge.width() - c.pt(28.0), c.pt(34.0)),
        ),
        card_style(36.0, 34.0, 800, 100, 100, 0.0),
        &data.plays_figure,
        s.on_primary,
        false,
    );
    c.text_center(
        ui,
        Rect::from_min_size(
            pos2(badge.min.x, badge.center().y + c.pt(10.0)),
            vec2(badge.width(), c.pt(16.0)),
        ),
        card_style(13.0, 16.0, 700, 100, 100, 0.0),
        &data.plays_word,
        s.on_primary,
        1,
    );
    footer(ui, c, period, ink);
}

fn top_songs(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    data: &TopSongsCardData,
    period: &str,
) {
    let ink = Ink::primary(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 32.0, 312.0, 48.0),
        headline(36.0, 38.0),
        &data.headline,
        s.on_primary,
        2,
    );
    let mut y = 32.0 + 42.0 + 20.0;
    let count = data.rows.len();
    for (index, row) in data.rows.iter().enumerate() {
        let first = index == 0;
        let height = if first { 104.0 } else { 72.0 };
        let corners = CornerRadii {
            nw: if first { 28.0 } else { 6.0 },
            ne: if first { 28.0 } else { 6.0 },
            sw: if index + 1 == count { 28.0 } else { 6.0 },
            se: if index + 1 == count { 28.0 } else { 6.0 },
        };
        let palette = if first {
            Ink {
                ground: s.on_primary,
                ink: s.primary,
            }
        } else {
            Ink {
                ground: s.inverse_surface,
                ink: s.on_primary,
            }
        };
        song_row(
            ui,
            c,
            covers,
            row,
            SongRowOpts {
                y,
                height,
                corners,
                palette,
            },
        );
        y += height + 3.0;
    }
    footer(ui, c, period, ink);
}

fn top_artist(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    data: &TopArtistCardData,
    period: &str,
) {
    let ink = Ink::primary_container(s);
    paint_ground(ui, c, ink, c.corners);
    let box_ = c.rect(30.0, 36.0, 300.0, 300.0);
    let behind = Rect::from_center_size(box_.center(), vec2(c.pt(316.0), c.pt(316.0)));
    let outline = COOKIE.outline(behind, 20.0_f32.to_radians());
    attic_kit::shapes::paint_filled(ui.painter(), &outline, s.primary);
    c.artist(ui, covers, data.cover.as_ref(), box_);
    c.text(
        ui,
        c.rect(24.0, 370.0, 312.0, 24.0),
        label(),
        &data.label,
        s.on_primary_container,
        1,
    );
    c.text(
        ui,
        c.rect(24.0, 400.0, 312.0, 60.0),
        headline(52.0, 60.0),
        &data.name,
        s.on_primary_container,
        1,
    );
    c.text(
        ui,
        c.rect(24.0, 468.0, 312.0, 96.0),
        body(),
        &data.body,
        s.on_primary_container,
        4,
    );
    footer(ui, c, period, ink);
}

/// The corners and rank ink of one cell on card 6.
#[derive(Clone, Copy, Debug)]
struct ArtistCellOpts {
    corners: CornerRadii,
    rank_color: Color32,
}

fn artist_cell(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    row: &CardArtistRow,
    rect: Rect,
    opts: ArtistCellOpts,
) {
    let outline = rounded_rect_outline(rect, scale_corners(c, opts.corners));
    attic_kit::shapes::paint_filled(ui.painter(), &outline, s.surface_container_highest);
    let x = rect.min.x + c.pt(14.0);
    let y = rect.min.y + c.pt(14.0);
    let side = c.pt(60.0);
    c.artist(
        ui,
        covers,
        row.cover.as_ref(),
        Rect::from_min_size(pos2(x, y), vec2(side, side)),
    );
    c.text(
        ui,
        Rect::from_min_size(
            pos2(x, y + side + c.pt(10.0)),
            vec2(rect.width() - c.pt(28.0), c.pt(21.0)),
        ),
        card_style(16.0, 21.0, 700, 100, 0, 0.0),
        &row.name,
        s.on_surface,
        1,
    );
    c.text(
        ui,
        Rect::from_min_size(
            pos2(x, y + side + c.pt(32.0)),
            vec2(rect.width() - c.pt(28.0), c.pt(17.0)),
        ),
        card_style(13.0, 17.0, 500, 100, 0, 0.0),
        &row.minutes_label,
        s.on_surface_variant,
        1,
    );
    c.text_center(
        ui,
        Rect::from_min_size(
            pos2(rect.max.x - c.pt(24.0), rect.min.y + c.pt(2.0)),
            vec2(c.pt(20.0), c.pt(22.0)),
        ),
        card_style(22.0, 22.0, 800, 100, 100, 0.0),
        &row.rank.to_string(),
        opts.rank_color,
        1,
    );
}

fn top_artists(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    data: &TopArtistsCardData,
    period: &str,
) {
    let ink = Ink::surface(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 32.0, 312.0, 80.0),
        headline(36.0, 38.0),
        &data.headline,
        s.primary,
        2,
    );
    let mut y = 32.0 + 76.0 + 20.0;
    if let Some(top) = &data.first {
        let rect = c.rect(24.0, y, 312.0, 132.0);
        let has_rest = !data.rest.is_empty();
        let outline = rounded_rect_outline(
            rect,
            scale_corners(
                c,
                CornerRadii {
                    nw: 28.0,
                    ne: 28.0,
                    sw: if has_rest { 6.0 } else { 28.0 },
                    se: if has_rest { 6.0 } else { 28.0 },
                },
            ),
        );
        attic_kit::shapes::paint_filled(ui.painter(), &outline, s.primary);
        let x = rect.min.x + c.pt(14.0);
        let cover_y = rect.center().y - c.pt(52.0);
        c.artist(
            ui,
            covers,
            top.cover.as_ref(),
            Rect::from_min_size(pos2(x, cover_y), vec2(c.pt(104.0), c.pt(104.0))),
        );
        let tx = x + c.pt(104.0) + c.pt(16.0);
        c.text(
            ui,
            Rect::from_min_size(
                pos2(tx, rect.min.y + c.pt(22.0)),
                vec2(c.pt(140.0), c.pt(22.0)),
            ),
            card_style(22.0, 22.0, 800, 100, 100, 0.0),
            "1",
            s.on_primary,
            1,
        );
        c.text(
            ui,
            Rect::from_min_size(
                pos2(tx, rect.min.y + c.pt(48.0)),
                vec2(c.pt(140.0), c.pt(28.0)),
            ),
            card_style(24.0, 28.0, 800, 100, 100, 0.0),
            &top.name,
            s.on_primary,
            1,
        );
        c.text(
            ui,
            Rect::from_min_size(
                pos2(tx, rect.min.y + c.pt(82.0)),
                vec2(c.pt(140.0), c.pt(20.0)),
            ),
            card_style(14.0, 20.0, 500, 100, 0, 0.0),
            &top.minutes_label,
            s.on_primary,
            1,
        );
        y += 132.0 + 3.0;
    }
    let rest: Vec<&CardArtistRow> = data.rest.iter().collect();
    for (row_index, pair) in rest.chunks(2).enumerate() {
        let last = row_index + 1 == rest.len().div_ceil(2);
        let cell_w = (312.0 - 3.0) * 0.5;
        for (column, row) in pair.iter().enumerate() {
            let rect = c.rect(24.0 + column as f32 * (cell_w + 3.0), y, cell_w, 132.0);
            let corners = CornerRadii {
                nw: 6.0,
                ne: 6.0,
                sw: if last && column == 0 { 28.0 } else { 6.0 },
                se: if last { 28.0 } else { 6.0 },
            };
            artist_cell(
                ui,
                c,
                s,
                covers,
                row,
                rect,
                ArtistCellOpts {
                    corners,
                    rank_color: s.primary,
                },
            );
        }
        y += 132.0 + 3.0;
    }
    footer(ui, c, period, ink);
}

/// A treemap tile: the four edges in canvas units.
#[derive(Clone, Copy, Debug)]
struct Tile {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// First tile takes a full-height column; each next cuts the remaining room across its longer side.
fn treemap(shares: &[f32], width: f32, height: f32, gap: f32) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let (mut w, mut h) = (width, height);
    let mut remaining: f32 = shares.iter().sum();
    for (index, &share) in shares.iter().enumerate() {
        if index + 1 == shares.len() || remaining <= 0.0 {
            tiles.push(Tile { x, y, w, h });
            break;
        }
        let fraction = share / remaining;
        if index == 0 || w > h {
            let a = (w - gap) * fraction;
            tiles.push(Tile { x, y, w: a, h });
            x += a + gap;
            w -= a + gap;
        } else {
            let a = (h - gap) * fraction;
            tiles.push(Tile { x, y, w, h: a });
            y += a + gap;
            h -= a + gap;
        }
        remaining -= share;
    }
    tiles
}

fn languages(ui: &mut Ui, c: Canvas, s: &Scheme, data: &LanguagesCardData, period: &str) {
    let ink = Ink::surface(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 32.0, 312.0, 24.0),
        label(),
        &data.label,
        s.on_surface,
        1,
    );
    let tones = [1.0_f32, 0.68, 0.34, 0.21, 0.11];
    let figures = [
        (68.0_f32, 66.0_f32, 50_u16),
        (60.0, 56.0, 72),
        (44.0, 42.0, 72),
        (24.0, 26.0, 72),
        (24.0, 26.0, 72),
    ];
    let names = [
        (28.0_f32, 34.0_f32, 800_u16),
        (20.0, 26.0, 700),
        (16.0, 22.0, 700),
        (12.0, 16.0, 600),
        (10.5, 16.0, 600),
    ];
    let shares: Vec<f32> = data
        .tiles
        .iter()
        .take(5)
        .map(|tile| tile.share.max(0.005))
        .collect();
    let laid = treemap(&shares, 312.0, 444.0, 3.0);
    let top = 32.0 + 24.0 + 18.0;
    for (index, tile) in laid.iter().enumerate() {
        let Some(lang) = data.tiles.get(index) else {
            break;
        };
        let rect = c.rect(24.0 + tile.x, top + tile.y, tile.w, tile.h);
        let at_left = tile.x < 0.5;
        let at_top = tile.y < 0.5;
        let at_right = (tile.x + tile.w - 312.0).abs() < 0.5;
        let at_bottom = (tile.y + tile.h - 444.0).abs() < 0.5;
        let radius = |outer: bool| if outer { 28.0 } else { 6.0 };
        let outline = rounded_rect_outline(
            rect,
            CornerRadii {
                nw: c.pt(radius(at_left && at_top)),
                ne: c.pt(radius(at_right && at_top)),
                sw: c.pt(radius(at_left && at_bottom)),
                se: c.pt(radius(at_right && at_bottom)),
            },
        );
        let fill = mix(
            s.surface_container,
            s.primary,
            tones.get(index).copied().unwrap_or(0.08),
        );
        let text_ink = if index < 2 {
            s.on_primary
        } else {
            s.on_surface
        };
        attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
        if tile.w < 40.0 || tile.h < 40.0 {
            continue;
        }
        let (px, py, width) = if index < 3 {
            (14.0, 16.0, tile.w - 28.0)
        } else {
            (10.0, 10.0, tile.w - 20.0)
        };
        let (fs, fl, fw) = figures.get(index).copied().unwrap_or(figures[4]);
        let (ns, nl, nw) = names.get(index).copied().unwrap_or(names[4]);
        let text_y = top + tile.y + py;
        c.fit(
            ui,
            c.rect(24.0 + tile.x + px, text_y, width, fl),
            card_style(fs, fl, 800, fw, 100, 0.0),
            &lang.percent_label,
            text_ink,
            false,
        );
        c.fit(
            ui,
            c.rect(24.0 + tile.x + px, text_y + fl + 4.0, width, nl),
            card_style(ns, nl, nw, if index == 4 { 50 } else { 100 }, 100, 0.0),
            &lang.name,
            text_ink,
            false,
        );
    }
    footer(ui, c, period, ink);
}

/// The dial's glyph for a listener type.
fn listener_symbol(kind: ListenerType) -> Symbol {
    match kind {
        ListenerType::NightOwl => Symbol::Bedtime,
        ListenerType::EarlyRiser => Symbol::WbTwilight,
        ListenerType::Daytime => Symbol::WbSunny,
        ListenerType::Evening => Symbol::NightsStay,
    }
}

/// The listener type from the busiest hour, as DESIGN.md names it. Card 8 does not carry the type.
pub fn listener_type_at(hour: usize) -> ListenerType {
    match (hour + 1) % 24 {
        5..=9 => ListenerType::EarlyRiser,
        10..=16 => ListenerType::Daytime,
        17..=21 => ListenerType::Evening,
        _ => ListenerType::NightOwl,
    }
}

fn dial_hour(hour: usize) -> String {
    let twelve = if hour.is_multiple_of(12) {
        12
    } else {
        hour % 12
    };
    if hour < 12 {
        attic_core::strings::fmt(attic_core::strings::HOUR_AM, &[&twelve])
    } else {
        attic_core::strings::fmt(attic_core::strings::HOUR_PM, &[&twelve])
    }
}

/// `ListeningDial` on its 288-unit canvas, used by card 8 and the page's clock.
pub fn draw_dial(
    ui: &mut Ui,
    rect: Rect,
    s: &Scheme,
    hours: &[i64; 24],
    busiest: usize,
    label_size: f32,
    glyph_size: f32,
) {
    if rect.width() <= 0.0 {
        return;
    }
    let scale = rect.width() / 288.0;
    let at = |x: f32, y: f32| -> Pos2 { rect.min + vec2(x, y) * scale };
    let center = at(144.0, 144.0);
    let inner = 34.0 * scale;
    let outer = 100.0 * scale;
    let stroke = 8.5 * scale;
    let most = hours.iter().copied().max().unwrap_or(0).max(1) as f32;
    let painter = ui.painter().clone();
    for (hour, &value) in hours.iter().enumerate() {
        let angle = (hour as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let direction = vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [center + direction * inner, center + direction * outer],
            egui::Stroke::new(stroke, s.surface_container_highest),
        );
        if value > 0 {
            let length = inner + (outer - inner) * (value as f32 / most);
            let color = if hour == busiest {
                s.primary
            } else {
                mix(s.surface_container, s.primary, 0.58)
            };
            painter.line_segment(
                [center + direction * inner, center + direction * length],
                egui::Stroke::new(stroke, color),
            );
        }
    }
    let style = |strong: bool| TypeStyle {
        size: label_size * scale,
        line_height: label_size * scale,
        letter_spacing: 0.0,
        font: face(
            if strong { 800 } else { 600 },
            100,
            0,
            optical_size_for(label_size * scale),
        ),
        name: "cardText",
        weight: if strong { 800 } else { 600 },
        width: 100,
        round: 0,
        optical_size: optical_size_for(label_size * scale),
    };
    let mut label = |text: String, anchor: Pos2, align: Align, strong: bool| {
        let job = LayoutJob::single_section(
            text,
            style(strong).text_format(if strong {
                s.primary
            } else {
                s.on_surface_variant
            }),
        );
        let width = ui.painter().layout_job(job.clone()).rect.width();
        let x = match align {
            Align::LEFT => anchor.x,
            Align::RIGHT => anchor.x - width,
            _ => anchor.x - width * 0.5,
        };
        let height = ui.painter().layout_job(job.clone()).rect.height();
        ui.put(
            Rect::from_min_size(pos2(x, anchor.y - height * 0.5), vec2(width, height)),
            egui::Label::new(job).selectable(false),
        );
    };
    let fixed = [0_usize, 6, 12, 18];
    for &hour in &fixed {
        label(
            dial_hour(hour),
            at(
                if hour == 6 {
                    254.0
                } else if hour == 18 {
                    34.0
                } else {
                    144.0
                },
                if hour == 12 {
                    260.0
                } else if hour == 0 {
                    30.0
                } else {
                    144.0
                },
            ),
            if hour == 6 {
                Align::LEFT
            } else if hour == 18 {
                Align::RIGHT
            } else {
                Align::Center
            },
            busiest == hour,
        );
    }
    if !fixed.contains(&busiest) && hours.get(busiest).copied().unwrap_or(0) > 0 {
        let angle = (busiest as f32 / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let anchor = center + vec2(angle.cos(), angle.sin()) * 115.0 * scale;
        let align = if anchor.x < center.x - 8.0 * scale {
            Align::RIGHT
        } else if anchor.x > center.x + 8.0 * scale {
            Align::LEFT
        } else {
            Align::Center
        };
        label(dial_hour(busiest), anchor, align, true);
    }
    let hub = Rect::from_center_size(rect.center(), rect.size() * 0.23);
    painter.circle_filled(hub.center(), hub.width() * 0.5, s.secondary_container);
    let job = attic_kit::symbol_job(
        listener_symbol(listener_type_at(busiest)),
        glyph_size * scale,
        true,
        s.on_secondary_container,
    );
    ui.put(hub, egui::Label::new(job).selectable(false));
}

fn clock(ui: &mut Ui, c: Canvas, s: &Scheme, data: &ClockCardData, period: &str) {
    let ink = Ink::surface(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 32.0, 312.0, 24.0),
        label(),
        &data.label,
        s.primary,
        1,
    );
    let dial = c.rect(18.0, 56.0, 324.0, 324.0);
    draw_dial(ui, dial, s, &data.hours, data.busiest_hour, 11.0, 20.0);
    c.text(
        ui,
        c.rect(24.0, 384.0, 312.0, 116.0),
        headline(56.0, 58.0),
        &data.listener_title,
        s.on_surface,
        2,
    );
    c.text(
        ui,
        c.rect(24.0, 506.0, 312.0, 70.0),
        body(),
        &data.clock_line,
        s.on_surface_variant,
        3,
    );
    footer(ui, c, period, ink);
}

/// The palette and padding of a highlights cell.
#[derive(Clone, Copy, Debug)]
struct HighlightOpts {
    corners: CornerRadii,
    palette: Ink,
    pad_start: f32,
}

fn highlight_cell(ui: &mut Ui, c: Canvas, item: &Highlight, rect: Rect, opts: HighlightOpts) {
    let outline = rounded_rect_outline(rect, scale_corners(c, opts.corners));
    attic_kit::shapes::paint_filled(ui.painter(), &outline, opts.palette.ground);
    let ink = opts.palette.ink;
    let x = rect.min.x + c.pt(opts.pad_start);
    let y = rect.min.y + c.pt(30.0);
    let width = rect.max.x - c.pt(14.0) - x;
    c.fit(
        ui,
        Rect::from_min_size(pos2(x, y), vec2(width, c.pt(42.0))),
        card_style(40.0, 42.0, 800, 80, 100, 0.0),
        &item.value,
        ink,
        false,
    );
    c.text(
        ui,
        Rect::from_min_size(pos2(x, y + c.pt(50.0)), vec2(width, c.pt(95.0))),
        card_style(14.0, 19.0, 500, 100, 0, 0.0),
        &item.line,
        ink,
        5,
    );
}

fn highlights(ui: &mut Ui, c: Canvas, s: &Scheme, data: &HighlightsCardData, period: &str) {
    let ink = Ink::tertiary_container(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 34.0, 312.0, 48.0),
        headline(48.0, 48.0),
        &data.headline,
        s.on_tertiary_container,
        1,
    );
    let cell_w = (312.0 - 3.0) * 0.5;
    let rows = data.items.len().div_ceil(2).min(2);
    for row in 0..rows {
        let y = 34.0 + 48.0 + 22.0 + row as f32 * (204.0 + 3.0);
        for column in 0..2 {
            let index = row * 2 + column;
            let Some(item) = data.items.get(index) else {
                continue;
            };
            let rect = c.rect(24.0 + column as f32 * (cell_w + 3.0), y, cell_w, 204.0);
            let first_row = row == 0;
            let last_row = row + 1 == rows;
            let lone = index + 1 == data.items.len() && column == 1;
            let corners = CornerRadii {
                nw: if first_row && column == 0 { 64.0 } else { 8.0 },
                ne: if first_row && (column == 1 || lone) {
                    64.0
                } else {
                    8.0
                },
                sw: if last_row && column == 0 { 64.0 } else { 8.0 },
                se: if last_row && (column == 1 || lone) {
                    64.0
                } else {
                    8.0
                },
            };
            let palette = if index == 1 || index == 2 {
                Ink {
                    ground: s.primary_container,
                    ink: s.on_primary_container,
                }
            } else {
                Ink {
                    ground: s.on_tertiary_container,
                    ink: s.tertiary_container,
                }
            };
            highlight_cell(
                ui,
                c,
                item,
                rect,
                HighlightOpts {
                    corners,
                    palette,
                    pad_start: if column == 0 { 26.0 } else { 20.0 },
                },
            );
        }
    }
    footer(ui, c, period, ink);
}

/// How the first and artist blocks of a summary differ.
#[derive(Clone, Copy, Debug)]
struct BlockFlags {
    top: bool,
    artist: bool,
}

fn summary_block(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    block: &SummaryBlock,
    rect: Rect,
    flags: BlockFlags,
) {
    let outline = rounded_rect_outline(
        rect,
        scale_corners(
            c,
            CornerRadii {
                nw: if flags.top { 28.0 } else { 6.0 },
                ne: if flags.top { 28.0 } else { 6.0 },
                sw: 6.0,
                se: 6.0,
            },
        ),
    );
    attic_kit::shapes::paint_filled(ui.painter(), &outline, s.surface_container_highest);
    let x = rect.min.x + c.pt(16.0);
    let y = rect.center().y - c.pt(46.0);
    if flags.artist {
        c.artist(
            ui,
            covers,
            block.cover.as_ref(),
            Rect::from_min_size(pos2(x, y), vec2(c.pt(92.0), c.pt(92.0))),
        );
    } else if let Some(key) = &block.cover {
        c.cover(
            ui,
            covers,
            key,
            Rect::from_min_size(pos2(x, y), vec2(c.pt(92.0), c.pt(92.0))),
            CoverShape::Rounded(16),
        );
    }
    let tx = x + c.pt(92.0) + c.pt(14.0);
    let width = rect.max.x - c.pt(16.0) - tx;
    c.text(
        ui,
        Rect::from_min_size(pos2(tx, rect.min.y + c.pt(24.0)), vec2(width, c.pt(16.0))),
        card_style(13.0, 16.0, 600, 100, 0, 0.0),
        &block.label,
        s.on_surface_variant,
        1,
    );
    c.text(
        ui,
        Rect::from_min_size(pos2(tx, rect.min.y + c.pt(44.0)), vec2(width, c.pt(24.0))),
        card_style(19.0, 24.0, 800, 100, 100, 0.0),
        &block.name,
        s.on_surface,
        1,
    );
    for (index, key) in block.more.iter().take(4).enumerate() {
        let rect = Rect::from_min_size(
            pos2(tx + c.pt(index as f32 * 44.0), rect.min.y + c.pt(76.0)),
            vec2(c.pt(38.0), c.pt(38.0)),
        );
        if flags.artist {
            c.artist(ui, covers, Some(key), rect);
        } else {
            c.cover(ui, covers, key, rect, CoverShape::Rounded(10));
        }
    }
}

fn summary(
    ui: &mut Ui,
    c: Canvas,
    s: &Scheme,
    covers: &dyn Covers,
    data: &SummaryCardData,
    period: &str,
) {
    let ink = Ink::surface(s);
    paint_ground(ui, c, ink, c.corners);
    c.text(
        ui,
        c.rect(24.0, 28.0, 312.0, 44.0),
        headline(33.0, 38.0),
        &data.headline,
        s.primary,
        1,
    );
    let mut y = 28.0 + 40.0 + 16.0;
    let blocks: Vec<(&SummaryBlock, bool)> = [
        data.top_songs.as_ref().map(|block| (block, false)),
        data.top_artists.as_ref().map(|block| (block, true)),
    ]
    .into_iter()
    .flatten()
    .collect();
    for (index, (block, artist)) in blocks.iter().enumerate() {
        let rect = c.rect(24.0, y, 312.0, 124.0);
        summary_block(
            ui,
            c,
            s,
            covers,
            block,
            rect,
            BlockFlags {
                top: index == 0,
                artist: *artist,
            },
        );
        y += 124.0 + 3.0;
    }
    let top = if blocks.is_empty() { 28.0 } else { 6.0 };
    let row = c.rect(24.0, y, 312.0, 124.0);
    let minutes = Rect::from_min_size(row.min, vec2((312.0 - 3.0 - 112.0) * c.scale, row.height()));
    let mostly = Rect::from_min_size(
        pos2(row.min.x + (312.0 - 112.0) * c.scale, row.min.y),
        vec2(112.0 * c.scale, row.height()),
    );
    for (rect, fill, top_right) in [
        (minutes, s.primary, false),
        (mostly, s.primary_container, true),
    ] {
        let outline = rounded_rect_outline(
            rect,
            scale_corners(
                c,
                CornerRadii {
                    nw: if blocks.is_empty() { 28.0 } else { 6.0 },
                    ne: if top_right { top } else { 6.0 },
                    sw: if !top_right { 28.0 } else { 6.0 },
                    se: if top_right { 28.0 } else { 6.0 },
                },
            ),
        );
        attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
    }
    c.text(
        ui,
        Rect::from_min_size(
            pos2(minutes.min.x + c.pt(18.0), minutes.center().y - c.pt(30.0)),
            vec2(minutes.width() - c.pt(36.0), c.pt(16.0)),
        ),
        card_style(13.0, 16.0, 600, 100, 0, 0.0),
        attic_core::strings::CARD_SUMMARY_MINUTES,
        s.on_primary,
        1,
    );
    c.fit(
        ui,
        Rect::from_min_size(
            pos2(minutes.min.x + c.pt(18.0), minutes.center().y - c.pt(12.0)),
            vec2(minutes.width() - c.pt(36.0), c.pt(58.0)),
        ),
        card_style(56.0, 58.0, 800, 66, 100, 0.0),
        &data.minutes_label,
        s.on_primary,
        false,
    );
    c.text(
        ui,
        Rect::from_min_size(
            pos2(mostly.min.x + c.pt(18.0), mostly.center().y - c.pt(28.0)),
            vec2(mostly.width() - c.pt(36.0), c.pt(16.0)),
        ),
        card_style(13.0, 16.0, 600, 100, 0, 0.0),
        attic_core::strings::CARD_SUMMARY_MOSTLY_IN,
        s.on_primary_container,
        1,
    );
    c.fit(
        ui,
        Rect::from_min_size(
            pos2(mostly.min.x + c.pt(18.0), mostly.center().y - c.pt(8.0)),
            vec2(mostly.width() - c.pt(36.0), c.pt(34.0)),
        ),
        card_style(30.0, 34.0, 800, 100, 100, 0.0),
        &data.mostly_in,
        s.on_primary_container,
        false,
    );
    wave(
        c,
        WaveSpec {
            x: 24.0 + 6.0,
            y: CARD_H - 72.0 + 12.0,
            w: 300.0,
            wavelength: 48.0,
            amplitude: 7.5,
            phase: 0.5,
            stroke: 8.0,
            color: s.primary_container,
        },
        ui.painter(),
    );
    footer(ui, c, period, ink);
}

/// Draw one card at `rect`. `minutes_figure` overrides the Minutes count-up for the share image.
pub fn draw_card(
    ui: &mut Ui,
    card: &RecapCardData,
    covers: &dyn Covers,
    rect: Rect,
    corners: CornerRadii,
    minutes_figure: Option<&str>,
) {
    if ui.is_sizing_pass() || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    ui.set_clip_rect(ui.clip_rect().intersect(rect));
    let seed = card
        .cover
        .as_ref()
        .and_then(|key| covers.seed(key))
        .unwrap_or_else(fallback_seed);
    let scheme = Scheme::from_seed(seed, true);
    let c = Canvas::new(rect, corners);
    with_scheme(ui, &scheme, |ui| {
        let period = &card.period_label;
        match &card.content {
            CardContent::Intro(data) => intro(ui, c, &scheme, data, period),
            CardContent::Minutes(data) => minutes(
                ui,
                c,
                &scheme,
                data,
                period,
                minutes_figure.unwrap_or(&data.figure),
            ),
            CardContent::TopSong(data) => top_song(ui, c, &scheme, covers, data, period),
            CardContent::TopSongs(data) => top_songs(ui, c, &scheme, covers, data, period),
            CardContent::TopArtist(data) => top_artist(ui, c, &scheme, covers, data, period),
            CardContent::TopArtists(data) => top_artists(ui, c, &scheme, covers, data, period),
            CardContent::Languages(data) => languages(ui, c, &scheme, data, period),
            CardContent::Clock(data) => clock(ui, c, &scheme, data, period),
            CardContent::Highlights(data) => highlights(ui, c, &scheme, data, period),
            CardContent::Summary(data) => summary(ui, c, &scheme, covers, data, period),
        }
    });
}

/// The seed a card's scheme takes: its cover's tint, or the fixed fallback.
pub fn card_seed(card: &RecapCardData, covers: &dyn Covers) -> Color32 {
    card.cover
        .as_ref()
        .and_then(|key| covers.seed(key))
        .unwrap_or_else(fallback_seed)
}

/// A closure the shell can run in an offscreen egui pass to write a share image. The rect takes
/// the ui's width and the card's 9:16 height, with square corners and the Minutes figure at its
/// total, so the drawing is deterministic and independent of the story's timer.
pub fn card_painter<'a>(card: &'a RecapCardData, covers: &'a dyn Covers) -> impl Fn(&mut Ui) + 'a {
    move |ui| {
        let width = ui.available_width().max(0.0);
        let rect = Rect::from_min_size(ui.min_rect().min, vec2(width, width * GOLDEN_RATIO));
        draw_card(ui, card, covers, rect, CornerRadii::same(0.0), None);
    }
}
