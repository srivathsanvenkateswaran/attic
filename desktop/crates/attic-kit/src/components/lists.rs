//! Port of DESIGN.md's Lists section: group cells, song and collection rows, settings rows,
//! reorderable rows and the virtualised list helper. The Android sources are `Lists.kt`,
//! `Surfaces.kt`, `ExpressiveSettings.kt`, `ExpressiveLicences.kt` and `ExpressiveQueue.kt`.
//!
//! A list sits in a group: cells 2 apart, outer corners 20 and inner corners 4. Row components
//! take plain values and closures; they never read app state. A click is reported through
//! [`RowResponse::clicked`], which also covers Enter or Space on a focused row.

use std::ops::Deref;

use egui::epaint::{RectShape, Shape, StrokeKind};
use egui::layers::ShapeIdx;
use egui::{
    Align, Color32, CursorIcon, Direction, Id, Key, Layout, Pos2, Rect, Response, Sense, TextureId,
    Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::Symbol;
use crate::color::Scheme;
use crate::foundation::motion::{DEFAULT_EFFECTS, FAST_EFFECTS, FAST_SPATIAL, WAVE_PERIOD_MS};
use crate::foundation::state::LayoutBox;
use crate::foundation::text::{
    TextStyle, measure_text, text, text_colored, text_job, text_max_lines, text_width,
};
use crate::foundation::{
    Elevation, ScrollOpts, ScrollOutput, command_shortcut, elevation_shadows,
    focus_ring_if_focused, scheme, scroll_area, state_layer, tooltip,
};
use crate::shapes::{self, CornerRadii, NOW_AMPLITUDE, NOW_STROKE, NOW_WAVELENGTH, Wave};

/// A song row's minimum height, from DESIGN.md's Song row entry.
pub const SONG_ROW_HEIGHT: f32 = 64.0;
/// A collection row's minimum height.
pub const COLLECTION_ROW_HEIGHT: f32 = 72.0;
/// A settings row's minimum height.
pub const SETTINGS_ROW_HEIGHT: f32 = 64.0;

const ROW_START: f32 = 12.0;
const ROW_END: f32 = 4.0;
const ROW_VERTICAL: f32 = 8.0;
const ROW_GAP: f32 = 12.0;
const AUTOSCROLL_ZONE: f32 = 48.0;
const AUTOSCROLL_MAX_STEP: f32 = 12.0;

/// Options for [`group_cell`]. Ports `Modifier.groupCell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellOpts {
    /// Space inside each side of the list, 16 by default.
    pub margin: f32,
    /// A colour to use instead of [`group_cell_color`].
    pub color: Option<Color32>,
}

impl Default for CellOpts {
    fn default() -> Self {
        Self {
            margin: 16.0,
            color: None,
        }
    }
}

/// What leads a song row. Ports `RowLead`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowLead {
    /// A 48 point cover.
    Cover(Option<TextureId>),
    /// A track number in place of a cover (album tracks).
    Number(u32),
    /// A rank, then a cover (top songs and Recap).
    RankedCover(u32, Option<TextureId>),
    /// A rank, then an artist's cookie cover (Recap's top artists).
    RankedArtist(u32, Option<TextureId>),
    /// No lead; the text starts 12 from the cell's edge.
    None,
}

impl RowLead {
    /// The width the lead takes before the 12 point gap; 28 for a number, 78 for a ranked cover.
    pub fn width(self) -> f32 {
        match self {
            Self::Cover(_) => 48.0,
            Self::Number(_) => 28.0,
            Self::RankedCover(_, _) | Self::RankedArtist(_, _) => 18.0 + ROW_GAP + 48.0,
            Self::None => 0.0,
        }
    }

    /// Whether this lead has a cover that takes the current song's wave.
    /// Whether this lead has a cover that takes the current song's wave.
    pub fn has_wave_cover(self) -> bool {
        matches!(self, Self::Cover(_) | Self::RankedCover(_, _))
    }
}

/// Options for [`song_row`]. Ports `SongRow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongRowOpts {
    /// This is the song now playing: the row takes `secondaryContainer`.
    pub current: bool,
    /// The playing wave moves; otherwise it lies flat.
    pub playing: bool,
    /// The row is being dragged: highest container, 20 point corners and a dragged layer.
    pub lifted: bool,
    /// Whether the row takes hover, focus, press and click. True by default.
    pub clickable: bool,
    /// Whether a right click or the context-menu key should open the song's menu.
    pub has_menu: bool,
}

impl Default for SongRowOpts {
    fn default() -> Self {
        Self {
            current: false,
            playing: false,
            lifted: false,
            clickable: true,
            has_menu: false,
        }
    }
}

/// Options for [`collection_row`]. Ports `CollectionRow`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollectionRowOpts {
    /// The collection open beside the Library's list.
    pub selected: bool,
    /// Whether the row takes hover, focus, press and click. True by default.
    pub clickable: bool,
    /// Whether a right click or the context-menu key opens the row's menu.
    pub has_menu: bool,
}

impl Default for CollectionRowOpts {
    fn default() -> Self {
        Self {
            selected: false,
            clickable: true,
            has_menu: false,
        }
    }
}

/// A clickable row's response: the pointer response plus keyboard and context-menu actions.
///
/// `clicked()` and `secondary_clicked()` combine the pointer and keyboard paths, so a screen
/// can use the usual egui calls. The underlying [`Response`] is available through `Deref`.
#[derive(Clone, Debug)]
pub struct RowResponse {
    /// The response of the row's own hit area.
    pub response: Response,
    /// Enter or Space was pressed while the row had focus.
    pub activated: bool,
    /// The context-menu key or Shift+F10 was pressed while the row had focus.
    pub menu_requested: bool,
    /// Where a menu should open: the pointer on a right click, else under the row's start edge.
    pub menu_at: Option<Pos2>,
}

impl RowResponse {
    /// A pointer click or a keyboard activation.
    pub fn clicked(&self) -> bool {
        self.response.clicked() || self.activated
    }

    /// A right click or a context-menu key.
    pub fn secondary_clicked(&self) -> bool {
        self.response.secondary_clicked() || self.menu_requested
    }
}

impl Deref for RowResponse {
    type Target = Response;

    fn deref(&self) -> &Self::Target {
        &self.response
    }
}

/// What a reorderable list reports to the screen. The screen applies the move and autoscroll.
#[derive(Clone, Debug)]
pub struct DragResult {
    /// The response of the list area.
    pub response: Response,
    /// A row is being dragged this frame.
    pub dragged: bool,
    /// The index the drag started from, on the frame it starts.
    pub from: Option<usize>,
    /// The row under the pointer while dragging, and the target on release.
    pub to: Option<usize>,
    /// True on release when the target differs from the source.
    pub moved: bool,
    /// Points to add to the list's scroll offset this frame while dragging near an edge.
    pub autoscroll: f32,
    /// The list's scroll offset after this frame.
    pub offset: f32,
}

/// The head of a [`set_icon_row`]. Ports the two `SetIconRow` overloads.
pub enum SetIcon<'a> {
    /// A 20 point glyph in the row's 40 point tonal circle.
    Symbol(Symbol),
    /// Custom art, drawn centred in the 40 point circle.
    Custom(&'a mut dyn FnMut(&mut Ui)),
}

/// Options for [`set_icon_row`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SetIconOpts {
    /// Centre a one-line row's parts instead of top-aligning them.
    pub center: bool,
    /// Give the row the cell's state layer and focus ring. True by default through [`Self::default`]? No: false.
    pub clickable: bool,
}

/// What [`large_title_page`] reports. The same shape as the navigation bar's `BarResponse`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BarResponse {
    /// Whether the back button was clicked.
    pub back: bool,
}

// ---------------------------------------------------------------------------
// Private drawing helpers.
// ---------------------------------------------------------------------------

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * alpha.clamp(0.0, 1.0)).round() as u8,
    )
}

fn lerp_corners(from: CornerRadii, to: CornerRadii, t: f32) -> CornerRadii {
    let mix = |a: f32, b: f32| a + (b - a) * t;
    CornerRadii {
        nw: mix(from.nw, to.nw),
        ne: mix(from.ne, to.ne),
        sw: mix(from.sw, to.sw),
        se: mix(from.se, to.se),
    }
}

fn spring_color(ui: &Ui, id: Id, target: Color32, spring: crate::foundation::Spring) -> Color32 {
    let channels = [
        ("r", target.r()),
        ("g", target.g()),
        ("b", target.b()),
        ("a", target.a()),
    ];
    let values = channels.map(|(name, value)| {
        crate::foundation::spring(ui.ctx(), id.with(name), f32::from(value), spring)
    });
    Color32::from_rgba_unmultiplied(
        values[0].round().clamp(0.0, 255.0) as u8,
        values[1].round().clamp(0.0, 255.0) as u8,
        values[2].round().clamp(0.0, 255.0) as u8,
        values[3].round().clamp(0.0, 255.0) as u8,
    )
}

fn corners_id(ui: &Ui) -> Id {
    ui.scope_id().with("attic_kit::cell_corners")
}

fn store_corners(ui: &Ui, corners: CornerRadii) {
    ui.ctx()
        .data_mut(|data| data.insert_temp(corners_id(ui), corners));
}

fn cell_corners(ui: &Ui) -> CornerRadii {
    ui.ctx()
        .data(|data| data.get_temp::<CornerRadii>(corners_id(ui)))
        .unwrap_or(CornerRadii::same(0.0))
}

fn group_stack_id() -> Id {
    Id::NULL.with("attic_kit::group_cell_colour")
}

/// The colour a group cell takes: `surfaceContainer`, or what a dialog sets.
pub fn group_cell_color(ui: &Ui) -> Color32 {
    ui.ctx()
        .data(|data| data.get_temp::<Vec<Color32>>(group_stack_id()))
        .and_then(|stack| stack.last().copied())
        .unwrap_or_else(|| scheme(ui).surface_container)
}

/// Draw a subtree whose group cells take `color`, as a dialog does.
pub fn with_group_cell_color<R>(ui: &mut Ui, color: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    ctx.data_mut(|data| {
        let mut stack = data
            .get_temp::<Vec<Color32>>(group_stack_id())
            .unwrap_or_default();
        stack.push(color);
        data.insert_temp(group_stack_id(), stack);
    });
    let result = add(ui);
    ctx.data_mut(|data| {
        if let Some(mut stack) = data.get_temp::<Vec<Color32>>(group_stack_id()) {
            stack.pop();
            data.insert_temp(group_stack_id(), stack);
        }
    });
    result
}

fn paint_cell(
    ui: &Ui,
    at: ShapeIdx,
    rect: Rect,
    corners: CornerRadii,
    color: Color32,
    shadows: bool,
) {
    let mut shapes: Vec<Shape> = if shadows {
        elevation_shadows(Elevation::Level3)
            .iter()
            .map(|shadow| Shape::from(shadow.as_shape(rect, corners.to_egui())))
            .collect()
    } else {
        Vec::new()
    };
    shapes.push(Shape::Rect(RectShape::new(
        rect,
        corners.to_egui(),
        color,
        egui::Stroke::NONE,
        StrokeKind::Inside,
    )));
    ui.painter().set(at, Shape::Vec(shapes));
}

fn row_key_state(ui: &Ui, response: &Response, has_menu: bool) -> (bool, bool, Option<Pos2>) {
    if !response.has_focus() {
        return (false, false, None);
    }
    let activate = ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space));
    let menu = has_menu
        && ui.input(|input| {
            input.key_pressed(Key::Menu)
                || (input.key_pressed(Key::F10) && input.modifiers.shift_only())
        });
    let activated = activate && !menu;
    let menu_at = if menu {
        Some(pos2(response.rect.min.x, response.rect.max.y))
    } else {
        None
    };
    (activated, menu, menu_at)
}

fn active_row_id(title: &str) -> Id {
    Id::NULL.with("attic_kit::row_active").with(title)
}

fn set_row_active(ui: &Ui, title: &str, active: bool) {
    ui.ctx()
        .data_mut(|data| data.insert_temp(active_row_id(title), active));
}

fn row_is_active(ui: &Ui, title: &str) -> bool {
    ui.ctx()
        .data(|data| data.get_temp::<bool>(active_row_id(title)))
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
fn standard_icon(
    ui: &mut Ui,
    glyph: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
    description: &str,
    shortcut: Option<&str>,
    sense: Sense,
) -> Response {
    let boxed = crate::foundation::layout_box(ui, Vec2::splat(48.0), false);
    let response = if sense == Sense::drag() {
        ui.interact(boxed.outer, ui.scope_id().with("drag_handle"), sense)
    } else {
        boxed.response
    };
    if response.hovered() {
        ui.ctx().set_cursor_icon(if sense == Sense::drag() {
            if response.dragged() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            }
        } else {
            CursorIcon::Default
        });
    }
    let visual = boxed.visual;
    let corners = CornerRadii::same(shapes::pill_radius(visual));
    state_layer(
        ui,
        &response,
        crate::foundation::LayerShape::Rect(visual, corners),
        tint,
    );
    focus_ring_if_focused(ui, &response, visual, corners, false);
    let glyph_rect = Rect::from_center_size(visual.center(), Vec2::splat(size));
    ui.put(
        glyph_rect,
        egui::Label::new(symbol_job(glyph, size, filled, tint)).selectable(false),
    );
    tooltip(&response, description, shortcut);
    response
}

fn symbol_job(
    glyph: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
) -> egui::epaint::text::LayoutJob {
    crate::foundation::symbol_job(glyph, size, filled, tint)
}

fn cover_picture(ui: &mut Ui, art: Option<TextureId>, size: f32, cookie: bool) -> Response {
    let response = ui.allocate_response(Vec2::splat(size), Sense::hover());
    let rect = response.rect;
    let colors = scheme(ui);
    if cookie {
        let outline = shapes::COOKIE.outline(rect, 0.0);
        shapes::paint_filled(ui.painter(), &outline, colors.surface_container_highest);
        if let Some(texture) = art {
            shapes::paint_texture(
                ui.painter(),
                texture,
                &outline,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    } else {
        let outline = shapes::cover_outline(rect);
        shapes::paint_filled(ui.painter(), &outline, colors.surface_container_highest);
        if let Some(texture) = art {
            shapes::paint_texture(
                ui.painter(),
                texture,
                &outline,
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.put(
                Rect::from_center_size(rect.center(), Vec2::splat(size * 0.5)),
                egui::Label::new(symbol_job(
                    Symbol::MusicNote,
                    size * 0.5,
                    false,
                    colors.on_surface_variant,
                ))
                .selectable(false),
            );
        }
    }
    response
}

fn wave(ui: &Ui, rect: Rect, playing: bool, color: Color32) {
    let phase = if playing {
        let time = ui.input(|input| input.time);
        ((time * 1000.0 / f64::from(WAVE_PERIOD_MS)) % 1.0) as f32
    } else {
        0.0
    };
    Wave {
        start_x: rect.min.x + 1.2,
        end_x: rect.max.x - 1.2,
        center_y: rect.center().y,
        wavelength: NOW_WAVELENGTH,
        amplitude: if playing { NOW_AMPLITUDE } else { 0.0 },
        phase,
        stroke: NOW_STROKE,
    }
    .paint(ui.painter(), color);
}

fn wave_box(ui: &Ui, center: Pos2, playing: bool, color: Color32) {
    wave(
        ui,
        Rect::from_center_size(center, vec2(20.0, 10.0)),
        playing,
        color,
    );
}

/// Scroll speed towards an edge: 0 outside the 48 point zone, up to 12 inside it.
fn autoscroll_speed(distance_to_edge: f32) -> f32 {
    if !distance_to_edge.is_finite() || distance_to_edge >= AUTOSCROLL_ZONE {
        return 0.0;
    }
    (AUTOSCROLL_ZONE - distance_to_edge.max(0.0)) / AUTOSCROLL_ZONE * AUTOSCROLL_MAX_STEP
}

// ---------------------------------------------------------------------------
// Cells and grouped lists.
// ---------------------------------------------------------------------------

/// One cell of a group. Ports `Modifier.groupCell`.
///
/// The cell is `opts.margin` in from each side, 2 below the cell above (0 for the first) and
/// filled with the group cell colour in `group_corners(index, count)`. The returned response
/// covers the whole cell, including its margin.
pub fn group_cell(
    ui: &mut Ui,
    index: usize,
    count: usize,
    opts: CellOpts,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let previous_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let margin = opts.margin.max(0.0);
    let gap = if index == 0 { 0.0 } else { shapes::GROUP_GAP };
    if gap > 0.0 {
        ui.add_space(gap);
    }
    let start = ui.cursor().min;
    let bounds = ui.available_rect_before_wrap();
    let left = start.x + margin;
    let right = (bounds.max.x - margin).max(left);
    let corners = shapes::group_item_shape(index, count);
    let background = ui.painter().add(Shape::Noop);
    let builder = UiBuilder::new()
        .id_salt("attic_kit::group_cell")
        .max_rect(Rect::from_min_max(
            pos2(left, start.y),
            pos2(right, bounds.max.y),
        ));
    let inner = ui.scope_builder(builder, |ui| {
        store_corners(ui, corners);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        add(ui);
    });
    let bottom = inner.response.rect.max.y.max(start.y);
    let color = opts.color.unwrap_or_else(|| group_cell_color(ui));
    paint_cell(
        ui,
        background,
        Rect::from_min_max(pos2(left, start.y), pos2(right, bottom)),
        corners,
        color,
        false,
    );
    let response = ui.allocate_rect(
        Rect::from_min_max(pos2(start.x, start.y), pos2(bounds.max.x, bottom)),
        Sense::hover(),
    );
    ui.spacing_mut().item_spacing = previous_spacing;
    response
}

/// A cell that can be picked up. Ports `Modifier.liftableCell`.
///
/// At rest this is a [`group_cell`]; while lifted all four corners move to 20 on
/// `FAST_SPATIAL` and the cell takes `Elevation::Level3` under it.
pub fn liftable_cell(
    ui: &mut Ui,
    index: usize,
    count: usize,
    lifted: bool,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let previous_spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let opts = CellOpts::default();
    let margin = opts.margin;
    let gap = if index == 0 { 0.0 } else { shapes::GROUP_GAP };
    if gap > 0.0 {
        ui.add_space(gap);
    }
    let start = ui.cursor().min;
    let bounds = ui.available_rect_before_wrap();
    let left = start.x + margin;
    let right = (bounds.max.x - margin).max(left);
    let rest = shapes::group_item_shape(index, count);
    let id = ui.scope_id().with("attic_kit::liftable").with(index);
    let top = crate::foundation::spring(
        ui.ctx(),
        id.with("top"),
        if lifted {
            shapes::LARGE_INCREASED
        } else {
            rest.nw
        },
        FAST_SPATIAL,
    );
    let bottom_radius = crate::foundation::spring(
        ui.ctx(),
        id.with("bottom"),
        if lifted {
            shapes::LARGE_INCREASED
        } else {
            rest.sw
        },
        FAST_SPATIAL,
    );
    let corners = CornerRadii {
        nw: top,
        ne: top,
        sw: bottom_radius,
        se: bottom_radius,
    };
    let background = ui.painter().add(Shape::Noop);
    let builder = UiBuilder::new()
        .id_salt("attic_kit::liftable_cell")
        .max_rect(Rect::from_min_max(
            pos2(left, start.y),
            pos2(right, bounds.max.y),
        ));
    let inner = ui.scope_builder(builder, |ui| {
        store_corners(ui, corners);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        add(ui);
    });
    let bottom = inner.response.rect.max.y.max(start.y);
    paint_cell(
        ui,
        background,
        Rect::from_min_max(pos2(left, start.y), pos2(right, bottom)),
        corners,
        opts.color.unwrap_or_else(|| group_cell_color(ui)),
        lifted,
    );
    let response = ui.allocate_rect(
        Rect::from_min_max(pos2(start.x, start.y), pos2(bounds.max.x, bottom)),
        Sense::hover(),
    );
    ui.spacing_mut().item_spacing = previous_spacing;
    response
}

/// `count` cells top to bottom, full width. Ports `ListGroup`.
///
/// Two groups in a row are `GROUP_SPACING` apart; the caller adds that gap between calls.
pub fn list_group(ui: &mut Ui, count: usize, mut cell: impl FnMut(&mut Ui, usize)) {
    for index in 0..count {
        group_cell(ui, index, count, CellOpts::default(), |ui| cell(ui, index));
    }
}

struct VirtualRows {
    offset: f32,
    content_height: f32,
    area: Rect,
}

/// Lay out only the rows that cross the viewport, using the kit's scroll area and a fixed pitch.
fn virtual_rows<T>(
    ui: &mut Ui,
    id: Id,
    items: &[T],
    row_height: f32,
    order: Option<&[usize]>,
    mut build: impl FnMut(&mut Ui, usize, &T, Rect),
) -> VirtualRows {
    let area = ui.available_rect_before_wrap();
    let height = row_height.max(1.0);
    let pitch = height + shapes::GROUP_GAP;
    let content_height = (pitch * items.len() as f32 - shapes::GROUP_GAP).max(0.0);
    let output = scroll_area(ui, id, ScrollOpts::default(), |ui| {
        ui.set_height(content_height);
        if items.is_empty() {
            return;
        }
        let content_top = ui.max_rect().top();
        let scrolled = (area.min.y - content_top).max(0.0);
        let first = (scrolled / pitch).floor() as usize;
        let last = (((scrolled + area.height()) / pitch).ceil() as usize + 1).min(items.len());
        if first >= last {
            return;
        }
        let strip = Rect::from_x_y_ranges(
            ui.max_rect().x_range(),
            content_top + first as f32 * pitch..=content_top + last as f32 * pitch,
        );
        let mut indices: Vec<usize> = (first..last).collect();
        if let Some(order) = order {
            // Listed indices are painted last, in the order given; the rest keep their order.
            indices.sort_by_key(|index| {
                order
                    .iter()
                    .position(|&candidate| candidate == *index)
                    .map_or(0, |position| position + 1)
            });
        }
        for index in indices {
            let row_rect = Rect::from_min_max(
                pos2(strip.min.x, content_top + index as f32 * pitch),
                pos2(strip.max.x, content_top + index as f32 * pitch + pitch),
            );
            let builder = UiBuilder::new().id_salt(index).max_rect(row_rect);
            let mut row_ui = ui.new_child(builder);
            row_ui.spacing_mut().item_spacing = Vec2::ZERO;
            build(&mut row_ui, index, &items[index], row_rect);
        }
        ui.allocate_space(vec2(strip.width(), (last - first) as f32 * pitch));
    });
    VirtualRows {
        offset: output.offset,
        content_height: output.content_height,
        area,
    }
}

/// A long list in a vertical scroller, with only the visible rows built. Ports `groupItems`.
///
/// Rows have one height: 64 for song rows, 72 for collection rows. Row `i` starts at
/// `i * (row_height + 2)`.
pub fn group_items<T>(
    ui: &mut Ui,
    items: &[T],
    row_height: f32,
    mut cell: impl FnMut(&mut Ui, usize, &T),
) -> ScrollOutput {
    let id = ui.scope_id().with("attic_kit::group_items");
    let rows = virtual_rows(ui, id, items, row_height, None, |ui, index, item, _| {
        group_cell(ui, index, items.len(), CellOpts::default(), |ui| {
            cell(ui, index, item);
        });
    });
    ScrollOutput {
        offset: rows.offset,
        content_height: rows.content_height,
    }
}

/// A reorderable list for the queue and a playlist's reorder mode.
///
/// Drag starts after egui's 4 point threshold, from the row or its handle. The row being dragged
/// lifts through [`liftable_cell`] and is painted last. The list autoscrolls when the pointer is
/// within 48 points of its top or bottom edge. Apply [`DragResult::moved`] by removing `from` and
/// inserting at `to`, and add [`DragResult::autoscroll`] to your scroll offset.
pub fn reorderable_items<T>(
    ui: &mut Ui,
    id: Id,
    items: &[T],
    row_height: f32,
    mut cell: impl FnMut(&mut Ui, usize, &T, bool),
) -> DragResult {
    let ctx = ui.ctx().clone();
    let drag_id = id.with("attic_kit::reorder_state");
    #[derive(Clone, Copy, Debug, Default)]
    struct State {
        active: bool,
        from: usize,
        target: usize,
    }
    let mut state = ctx
        .data(|data| data.get_temp::<State>(drag_id))
        .unwrap_or_default();
    let lift_order = [state.from];
    let order = state.active.then_some(&lift_order[..]);

    let rows = virtual_rows(ui, id, items, row_height, order, |ui, index, item, rect| {
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let lifted = state.active && index == state.from;
        liftable_cell(ui, index, items.len(), lifted, |ui| {
            cell(ui, index, item, lifted);
        });
        if response.drag_started() {
            state = State {
                active: true,
                from: index,
                target: index,
            };
        }
    });

    let mut result = DragResult {
        response: ui.interact(rows.area, id.with("drag_area"), Sense::hover()),
        dragged: false,
        from: None,
        to: None,
        moved: false,
        autoscroll: 0.0,
        offset: rows.offset,
    };

    let pointer = ctx.input(|input| {
        input
            .pointer
            .hover_pos()
            .or_else(|| input.pointer.interact_pos())
    });
    let released = ctx.input(|input| input.pointer.primary_released());
    if state.active {
        let mut dragging = false;
        let mut closest = state.target;
        let mut best = f32::INFINITY;
        for row in 0..items.len() {
            let y = rows.area.min.y - rows.offset
                + row as f32 * (row_height.max(1.0) + shapes::GROUP_GAP);
            let distance = pointer.map_or(f32::INFINITY, |point| (point.y - y).abs());
            if distance < best {
                best = distance;
                closest = row;
            }
        }
        if let Some(point) = pointer {
            if rows.area.contains(point) {
                state.target = closest.min(items.len().saturating_sub(1));
                dragging = true;
            }
            let above = (point.y - rows.area.min.y).max(0.0);
            let below = (rows.area.max.y - point.y).max(0.0);
            let step = autoscroll_speed(above.min(below));
            result.autoscroll = if above < below { -step } else { step };
            if step > 0.0 {
                ctx.request_repaint();
            }
        }
        result.dragged = dragging;
        result.to = Some(state.target);
        if released {
            result.moved = state.target != state.from;
            result.from = Some(state.from);
            result.to = Some(state.target);
            state = State::default();
        }
    }
    ctx.data_mut(|data| data.insert_temp(drag_id, state));
    result
}

/// Apply a drag's autoscroll to an offset, clamped so the list cannot overscroll.
pub fn apply_autoscroll(offset: f32, amount: f32, content_height: f32, viewport: f32) -> f32 {
    let max = (content_height - viewport).max(0.0);
    (offset + amount).clamp(0.0, max)
}

// ---------------------------------------------------------------------------
// Rows.
// ---------------------------------------------------------------------------

fn row_fill(ui: &Ui, id: Id, opts: SongRowOpts, lifted: bool) -> Color32 {
    let colors = scheme(ui);
    let target = if lifted || opts.lifted {
        colors.surface_container_highest
    } else if opts.current {
        colors.secondary_container
    } else {
        Color32::TRANSPARENT
    };
    spring_color(ui, id.with("row_fill"), target, DEFAULT_EFFECTS)
}

fn row_frame(ui: &mut Ui, height: f32, clickable: bool) -> (Rect, Response, CornerRadii) {
    let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_rect(rect, sense);
    let corners = cell_corners(ui);
    (rect, response, corners)
}

fn paint_row_background(ui: &Ui, rect: Rect, corners: CornerRadii, fill: Color32) {
    if fill.a() > 0 {
        let outline = shapes::rounded_rect_outline(rect, corners);
        shapes::paint_filled(ui.painter(), &outline, fill);
    }
}

/// A song row. Ports `SongRow`.
///
/// The layout is 12, lead, 12, title over subtitle, 12, trailing, 4; the row is at least 64 tall
/// with 8 above and below its content. A current song takes `secondaryContainer` and shows the
/// wave over its cover or in place of its number. With `has_menu`, a right click, the
/// context-menu key or Shift+F10 reports [`RowResponse::secondary_clicked`].
#[allow(clippy::too_many_arguments)]
pub fn song_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    lead: RowLead,
    opts: SongRowOpts,
    trailing: impl FnOnce(&mut Ui),
) -> RowResponse {
    let (rect, response, cell_corners) = row_frame(ui, SONG_ROW_HEIGHT, opts.clickable);
    let lift = crate::foundation::spring(
        ui.ctx(),
        response.id.with("attic_kit::row_lift"),
        if opts.lifted { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    )
    .clamp(0.0, 1.0);
    let corners = lerp_corners(
        cell_corners,
        CornerRadii::same(shapes::LARGE_INCREASED),
        lift,
    );
    let colors = scheme(ui);
    let fill = row_fill(ui, response.id, opts, false);
    paint_row_background(ui, rect, corners, fill);

    let layer_color = if opts.current {
        colors.on_secondary_container
    } else {
        colors.on_surface
    };
    if opts.clickable {
        state_layer(
            ui,
            &response,
            crate::foundation::LayerShape::Rect(rect, corners),
            layer_color,
        );
        focus_ring_if_focused(ui, &response, rect, corners, true);
    }
    let (activated, menu_requested, menu_at) = if opts.clickable && opts.has_menu {
        row_key_state(ui, &response, true)
    } else if opts.clickable {
        let (activated, _, _) = row_key_state(ui, &response, false);
        (activated, false, None)
    } else {
        (false, false, None)
    };
    set_row_active(ui, title, response.hovered() || response.has_focus());

    let content = Rect::from_min_max(
        pos2(rect.min.x + ROW_START, rect.min.y + ROW_VERTICAL),
        pos2(rect.max.x - ROW_END, rect.max.y - ROW_VERTICAL),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            draw_song_lead(ui, lead, opts, colors);
            if lead != RowLead::None {
                ui.add_space(ROW_GAP);
            }
            let text_column = ui.available_width().max(0.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let style = if opts.current {
                    TextStyle::RowTitleCurrent
                } else {
                    TextStyle::RowTitle
                };
                let ink = if opts.current {
                    colors.on_secondary_container
                } else {
                    colors.on_surface
                };
                if subtitle.is_empty() {
                    let height = measure_text(ui, style, title, text_column, 1).y;
                    ui.add_space((content.height() - height) * 0.5);
                    ui.add(
                        egui::Label::new(text_job(style, title, ink, text_column, 1, Align::LEFT))
                            .selectable(false),
                    );
                } else {
                    ui.add(
                        egui::Label::new(text_job(style, title, ink, text_column, 1, Align::LEFT))
                            .selectable(false),
                    );
                    ui.add(
                        egui::Label::new(text_job(
                            TextStyle::BodyMedium,
                            subtitle,
                            if opts.current {
                                colors.on_secondary_container
                            } else {
                                colors.on_surface_variant
                            },
                            text_column,
                            1,
                            Align::LEFT,
                        ))
                        .selectable(false),
                    );
                }
            });
            if !text_fits_width(ui, TextStyle::RowTitle, title, text_column) {
                tooltip(&response, title, None);
            }
            ui.add_space(ROW_GAP);
            trailing(ui);
        },
    );

    RowResponse {
        response,
        activated,
        menu_requested,
        menu_at,
    }
}

fn text_fits_width(ui: &Ui, style: TextStyle, value: &str, width: f32) -> bool {
    text_width(ui, style, value) <= width
}

fn draw_song_lead(ui: &mut Ui, lead: RowLead, opts: SongRowOpts, colors: Scheme) {
    match lead {
        RowLead::Cover(art) => {
            let cover = cover_picture(ui, art, 48.0, false);
            if opts.current {
                let rect = cover.rect;
                let outline = shapes::cover_outline(rect);
                shapes::paint_filled(
                    ui.painter(),
                    &outline,
                    with_alpha(colors.secondary_container, 0.8),
                );
                wave_box(
                    ui,
                    rect.center(),
                    opts.playing,
                    colors.on_secondary_container,
                );
            }
        }
        RowLead::Number(number) => {
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 48.0), Sense::hover());
            if opts.current {
                wave_box(
                    ui,
                    rect.center(),
                    opts.playing,
                    colors.on_secondary_container,
                );
            } else {
                ui.put(
                    rect,
                    egui::Label::new(text_job(
                        TextStyle::RowNumber,
                        number.to_string(),
                        colors.on_surface_variant,
                        28.0,
                        1,
                        Align::Center,
                    ))
                    .selectable(false),
                );
            }
        }
        RowLead::RankedCover(rank, art) => {
            draw_rank(ui, rank, colors);
            ui.add_space(ROW_GAP);
            let cover = cover_picture(ui, art, 48.0, false);
            if opts.current {
                let outline = shapes::cover_outline(cover.rect);
                shapes::paint_filled(
                    ui.painter(),
                    &outline,
                    with_alpha(colors.secondary_container, 0.8),
                );
                wave_box(
                    ui,
                    cover.rect.center(),
                    opts.playing,
                    colors.on_secondary_container,
                );
            }
        }
        RowLead::RankedArtist(rank, art) => {
            draw_rank(ui, rank, colors);
            ui.add_space(ROW_GAP);
            cover_picture(ui, art, 48.0, true);
        }
        RowLead::None => {}
    }
}

fn draw_rank(ui: &mut Ui, rank: u32, colors: Scheme) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 48.0), Sense::hover());
    ui.put(
        rect,
        egui::Label::new(text_job(
            TextStyle::RowRank,
            rank.to_string(),
            colors.on_surface_variant,
            18.0,
            1,
            Align::Center,
        ))
        .selectable(false),
    );
}

/// The kebab at the end of a song row. Ports `RowMoreButton`.
pub fn row_more_button(ui: &mut Ui, title: &str) -> Response {
    let description = format!("More options for {title}");
    standard_icon(
        ui,
        Symbol::MoreVert,
        24.0,
        false,
        scheme(ui).on_surface_variant,
        &description,
        None,
        Sense::click(),
    )
}

/// A drag handle for a reorderable row. Ports `RowDragHandle`.
///
/// The handle is a 48 point box with a 24 point glyph, a 40 point state layer and a grab cursor.
/// [`crate::components::lists::reorderable_items`] reads drags from the row's own hit area, so the
/// handle may also be used on its own with `Sense::drag()` through [`Response::dragged`].
pub fn row_drag_handle(ui: &mut Ui, title: &str) -> Response {
    let description = format!("Drag {title} to reorder");
    let response = standard_icon(
        ui,
        Symbol::DragHandle,
        24.0,
        false,
        scheme(ui).on_surface_variant,
        &description,
        None,
        Sense::drag(),
    );
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    response
}

/// The add control in Add songs. Ports `RowAddToggle`.
pub fn row_add_toggle(ui: &mut Ui, title: &str, added: bool) -> Response {
    let description = if added {
        format!("Remove {title}")
    } else {
        format!("Add {title}")
    };
    let colors = scheme(ui);
    let boxed = crate::foundation::layout_box(ui, Vec2::splat(40.0), false);
    let response = boxed.response;
    let visual = boxed.visual;
    // The corner morph runs from fully round (off) to `on_corner` (on) on FAST_SPATIAL.
    let amount = crate::foundation::spring(
        ui.ctx(),
        response.id.with("add_corner"),
        if added { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let corner = 20.0 + (shapes::on_corner(40.0) - 20.0) * amount.clamp(0.0, 1.0);
    let corners = CornerRadii::same(corner);
    let container = if added {
        colors.primary
    } else {
        Color32::TRANSPARENT
    };
    let fill = spring_color(
        ui,
        response.id.with("add_container"),
        container,
        FAST_EFFECTS,
    );
    if fill.a() > 0 {
        let outline = shapes::rounded_rect_outline(visual, corners);
        shapes::paint_filled(ui.painter(), &outline, fill);
    }
    state_layer(
        ui,
        &response,
        crate::foundation::LayerShape::Rect(visual, corners),
        if added {
            colors.on_primary
        } else {
            colors.on_surface_variant
        },
    );
    focus_ring_if_focused(ui, &response, visual, corners, false);
    ui.put(
        Rect::from_center_size(visual.center(), Vec2::splat(24.0)),
        egui::Label::new(symbol_job(
            if added { Symbol::Check } else { Symbol::Add },
            24.0,
            added,
            if added {
                colors.on_primary
            } else {
                colors.on_surface_variant
            },
        ))
        .selectable(false),
    );
    tooltip(&response, &description, None);
    response
}

/// A figure at the end of a row ("187 plays"). Ports `RowCount`.
pub fn row_count(ui: &mut Ui, value: &str) -> Response {
    let response = text_colored(ui, TextStyle::Figures, value, scheme(ui).on_surface_variant);
    ui.add_space(12.0);
    response
}

/// The smart-shuffle mark before a queue row's handle. Ports `RowSmartPickMark`.
pub fn row_smart_pick_mark(ui: &mut Ui) -> Response {
    let colors = scheme(ui);
    standard_icon(
        ui,
        Symbol::Sensors,
        20.0,
        false,
        colors.primary,
        "Added by smart shuffle",
        None,
        Sense::hover(),
    )
}

/// A remove button that keeps its space while hidden. Replaces Android's `SwipeToRemove`.
///
/// Draw it before the drag handle in the trailing slot. It shows while the row is hovered or
/// focused; its 48 point box still takes space while hidden, so the row's content does not move.
pub fn row_remove_button(ui: &mut Ui, title: &str) -> Response {
    let visible = row_is_active(ui, title);
    let colors = scheme(ui);
    if !visible {
        let rect = ui.allocate_space(Vec2::splat(48.0)).1;
        return ui.interact(rect, ui.scope_id().with("hidden_remove"), Sense::hover());
    }
    let boxed = crate::foundation::layout_box(ui, Vec2::splat(48.0), false);
    standard_icon_at(
        ui,
        boxed,
        Symbol::Close,
        24.0,
        false,
        colors.on_surface_variant,
        "Remove",
        None,
        Sense::click(),
    )
}

#[allow(clippy::too_many_arguments)]
fn standard_icon_at(
    ui: &mut Ui,
    boxed: LayoutBox,
    glyph: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
    description: &str,
    shortcut: Option<&str>,
    sense: Sense,
) -> Response {
    let response = boxed.response;
    let visual = boxed.visual;
    let corners = CornerRadii::same(shapes::pill_radius(visual));
    state_layer(
        ui,
        &response,
        crate::foundation::LayerShape::Rect(visual, corners),
        tint,
    );
    focus_ring_if_focused(ui, &response, visual, corners, false);
    ui.put(
        Rect::from_center_size(visual.center(), Vec2::splat(size)),
        egui::Label::new(symbol_job(glyph, size, filled, tint)).selectable(false),
    );
    tooltip(&response, description, shortcut);
    let _ = sense;
    response
}

/// A collection row. Ports `CollectionRow`.
///
/// 72 minimum: 12, a 56 point lead box, 12, title over subtitle, the trailing slot or 8 of space,
/// 4. `clickable: false` leaves the row inert, for a list whose only action is in `trailing`.
pub fn collection_row(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    opts: CollectionRowOpts,
    lead: impl FnOnce(&mut Ui),
    trailing: Option<impl FnOnce(&mut Ui)>,
) -> RowResponse {
    let (rect, response, corners) = row_frame(ui, COLLECTION_ROW_HEIGHT, opts.clickable);
    let colors = scheme(ui);
    if opts.selected {
        paint_row_background(ui, rect, corners, colors.secondary_container);
    }
    if opts.clickable {
        let tint = if opts.selected {
            colors.on_secondary_container
        } else {
            colors.on_surface
        };
        state_layer(
            ui,
            &response,
            crate::foundation::LayerShape::Rect(rect, corners),
            tint,
        );
        focus_ring_if_focused(ui, &response, rect, corners, true);
    }
    let (activated, menu_requested, menu_at) = if opts.clickable && opts.has_menu {
        row_key_state(ui, &response, true)
    } else if opts.clickable {
        let (activated, _, _) = row_key_state(ui, &response, false);
        (activated, false, None)
    } else {
        (false, false, None)
    };
    set_row_active(ui, title, response.hovered() || response.has_focus());

    let content = Rect::from_min_max(
        pos2(rect.min.x + ROW_START, rect.min.y + ROW_VERTICAL),
        pos2(rect.max.x - ROW_END, rect.max.y - ROW_VERTICAL),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.allocate_ui_with_layout(
                Vec2::splat(56.0),
                Layout::centered_and_justified(Direction::TopDown),
                |ui| {
                    lead(ui);
                },
            );
            ui.add_space(ROW_GAP);
            let text_column = ui.available_width().max(0.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                text(ui, TextStyle::RowTitle, title);
                if !subtitle.is_empty() {
                    let color = if opts.selected {
                        colors.on_secondary_container
                    } else {
                        colors.on_surface_variant
                    };
                    ui.add(
                        egui::Label::new(text_job(
                            TextStyle::BodyMedium,
                            subtitle,
                            color,
                            text_column,
                            1,
                            Align::LEFT,
                        ))
                        .selectable(false),
                    );
                }
            });
            ui.add_space(ROW_GAP);
            match trailing {
                Some(add) => add(ui),
                None => ui.add_space(8.0),
            }
        },
    );
    RowResponse {
        response,
        activated,
        menu_requested,
        menu_at,
    }
}

// ---------------------------------------------------------------------------
// Labels.
// ---------------------------------------------------------------------------

/// A section heading. Ports `SectionHeader`.
///
/// 16 at the sides, 28 above, 12 below; an optional overline sits 2 above the title, and a
/// trailing control sits 8 after the text with its bottom on the title's bottom.
pub fn section_header(
    ui: &mut Ui,
    title: &str,
    overline: Option<&str>,
    trailing: Option<impl FnOnce(&mut Ui)>,
) -> Response {
    let colors = scheme(ui);
    ui.add_space(28.0);
    let start = ui.cursor().min;
    let width = ui.available_width();
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                pos2(start.x + 16.0, start.y),
                pos2(start.x + width - 16.0, start.y + 400.0),
            ))
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if let Some(overline) = overline {
                ui.add(
                    egui::Label::new(text_job(
                        TextStyle::BodyMedium,
                        overline,
                        colors.on_surface_variant,
                        ui.available_width(),
                        usize::MAX,
                        Align::LEFT,
                    ))
                    .selectable(false),
                );
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let available = ui.available_width();
                ui.add(
                    egui::Label::new(text_job(
                        TextStyle::TitleLargeEmphasized,
                        title,
                        colors.on_surface,
                        available,
                        usize::MAX,
                        Align::LEFT,
                    ))
                    .selectable(false),
                );
                if let Some(add) = trailing {
                    ui.add_space(8.0);
                    add(ui);
                }
            });
        },
    );
    let bottom = ui.cursor().min.y;
    ui.add_space(12.0);
    ui.interact(
        Rect::from_min_max(start, pos2(start.x + width, bottom)),
        ui.scope_id().with("section_header"),
        Sense::hover(),
    )
}

/// A small label directly above a group. Ports `ListLabel`.
pub fn list_label(ui: &mut Ui, value: &str) -> Response {
    let colors = scheme(ui);
    ui.add_space(20.0);
    ui.add_space(32.0);
    let response = ui.add(
        egui::Label::new(text_job(
            TextStyle::Button,
            value,
            colors.on_surface_variant,
            (ui.available_width() - 32.0).max(0.0),
            1,
            Align::LEFT,
        ))
        .selectable(false),
    );
    ui.add_space(32.0);
    ui.add_space(8.0);
    response
}

// ---------------------------------------------------------------------------
// Settings rows.
// ---------------------------------------------------------------------------

/// A settings section heading. Ports `SettingsSection`.
pub fn settings_section(ui: &mut Ui, title: &str) -> Response {
    let colors = scheme(ui);
    ui.add_space(24.0);
    ui.add_space(32.0);
    let response = ui.add(
        egui::Label::new(text_job(
            TextStyle::Button,
            title,
            colors.primary,
            (ui.available_width() - 32.0).max(0.0),
            1,
            Align::LEFT,
        ))
        .selectable(false),
    );
    ui.add_space(8.0);
    response
}

/// A settings row. Ports `SetRow`.
///
/// 64 minimum, 16 at the sides, 12 above and below, 16 between parts. The title wraps over an
/// optional summary and the trailing control. Put the row in a [`group_cell`].
pub fn set_row(
    ui: &mut Ui,
    title: &str,
    summary: Option<&str>,
    leading: Option<Symbol>,
    trailing: Option<impl FnOnce(&mut Ui)>,
    clickable: bool,
) -> RowResponse {
    // A wrapped title or summary grows the row past its 64 point minimum.
    let text_width =
        (ui.available_width() - 16.0 * 4.0 - if leading.is_some() { 24.0 } else { 0.0 } - 52.0)
            .max(1.0);
    let lines = measure_text(ui, TextStyle::SettingTitle, title, text_width, usize::MAX).y
        + summary.map_or(0.0, |value| {
            measure_text(ui, TextStyle::BodyMedium, value, text_width, usize::MAX).y
        });
    let height = SETTINGS_ROW_HEIGHT + (lines - 44.0).max(0.0);
    let (rect, response, corners) = row_frame(ui, height, clickable);
    let colors = scheme(ui);
    if clickable {
        state_layer(
            ui,
            &response,
            crate::foundation::LayerShape::Rect(rect, corners),
            colors.on_surface,
        );
        focus_ring_if_focused(ui, &response, rect, corners, true);
    }
    let (activated, menu_requested, menu_at) = if clickable {
        row_key_state(ui, &response, false)
    } else {
        (false, false, None)
    };

    let content = Rect::from_min_max(
        pos2(rect.min.x + 16.0, rect.min.y + 12.0),
        pos2(rect.max.x - 16.0, rect.max.y - 12.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if let Some(glyph) = leading {
                ui.add_space(16.0);
                crate::foundation::symbol(ui, glyph, 24.0, false, colors.on_surface_variant);
            }
            ui.add_space(16.0);
            let width = ui.available_width().max(0.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add(
                    egui::Label::new(text_job(
                        TextStyle::SettingTitle,
                        title,
                        colors.on_surface,
                        width,
                        usize::MAX,
                        Align::LEFT,
                    ))
                    .selectable(false),
                );
                if let Some(summary) = summary {
                    ui.add(
                        egui::Label::new(text_job(
                            TextStyle::BodyMedium,
                            summary,
                            colors.on_surface_variant,
                            width,
                            usize::MAX,
                            Align::LEFT,
                        ))
                        .selectable(false),
                    );
                }
            });
            ui.add_space(16.0);
            if let Some(add) = trailing {
                add(ui);
            }
        },
    );
    RowResponse {
        response,
        activated,
        menu_requested,
        menu_at,
    }
}

fn switch_decoration(ui: &mut Ui, checked: bool) -> Response {
    let colors = scheme(ui);
    let track = ui.allocate_response(vec2(52.0, 32.0), Sense::hover()).rect;
    let id = ui.scope_id().with("attic_kit::switch_decoration");
    let track_color = spring_color(
        ui,
        id.with("track"),
        if checked {
            colors.primary
        } else {
            colors.surface_container_highest
        },
        FAST_EFFECTS,
    );
    let border = if checked {
        Color32::TRANSPARENT
    } else {
        spring_color(ui, id.with("border"), colors.outline, FAST_EFFECTS)
    };
    let outline = shapes::pill_outline(track);
    shapes::paint_shape(
        ui.painter(),
        &outline,
        track_color,
        egui::epaint::PathStroke::new(2.0, border),
    );
    let t = crate::foundation::spring(
        ui.ctx(),
        id.with("thumb"),
        if checked { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let x = 16.0 + 20.0 * t.clamp(0.0, 1.0);
    let center = pos2(track.min.x + x, track.center().y);
    let glyph_color = if checked {
        colors.primary
    } else {
        colors.surface_container_highest
    };
    ui.painter().circle_filled(
        center,
        12.0,
        if checked {
            colors.on_primary
        } else {
            colors.outline
        },
    );
    let glyph = if checked {
        Symbol::Check
    } else {
        Symbol::Close
    };
    ui.put(
        Rect::from_center_size(center, Vec2::splat(16.0)),
        egui::Label::new(symbol_job(glyph, 16.0, false, glyph_color)).selectable(false),
    );
    ui.response().clone()
}

fn radio_decoration(ui: &mut Ui, selected: bool) -> Response {
    let colors = scheme(ui);
    let rect = ui.allocate_response(Vec2::splat(24.0), Sense::hover()).rect;
    let center = rect.center();
    let color = spring_color(
        ui,
        ui.scope_id().with("attic_kit::radio"),
        if selected {
            colors.primary
        } else {
            colors.on_surface_variant
        },
        FAST_EFFECTS,
    );
    ui.painter()
        .circle_stroke(center, 9.0, egui::Stroke::new(2.0, color));
    let radius = 5.0
        * crate::foundation::spring(
            ui.ctx(),
            ui.scope_id().with("attic_kit::radio_dot"),
            if selected { 1.0 } else { 0.0 },
            FAST_SPATIAL,
        )
        .clamp(0.0, 1.0);
    if radius > 0.01 {
        ui.painter().circle_filled(center, radius, color);
    }
    ui.response().clone()
}

/// A settings row whose whole cell toggles a switch. Ports `SetSwitchRow`.
pub fn set_switch_row(
    ui: &mut Ui,
    title: &str,
    checked: bool,
    summary: Option<&str>,
    leading: Option<Symbol>,
) -> RowResponse {
    set_row(
        ui,
        title,
        summary,
        leading,
        Some(|ui: &mut Ui| {
            switch_decoration(ui, checked);
        }),
        true,
    )
}

/// A settings row whose whole cell selects a radio. Ports `SetRadioRow`.
pub fn set_radio_row(
    ui: &mut Ui,
    title: &str,
    selected: bool,
    summary: Option<&str>,
) -> RowResponse {
    set_row(
        ui,
        title,
        summary,
        None,
        Some(|ui: &mut Ui| {
            radio_decoration(ui, selected);
        }),
        true,
    )
}

/// A paragraph in a group cell, with room under it for progress and a status line.
/// Ports `SetNote`.
pub fn set_note(ui: &mut Ui, value: &str, extra: impl FnOnce(&mut Ui)) -> Response {
    let colors = scheme(ui);
    let start = ui.cursor().min;
    let width = ui.available_width();
    ui.scope_builder(
        UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(start.x + 16.0, start.y + 16.0),
            pos2(start.x + width - 16.0, start.y + 1000.0),
        )),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add(
                egui::Label::new(text_job(
                    TextStyle::BodyMedium,
                    value,
                    colors.on_surface_variant,
                    ui.available_width(),
                    usize::MAX,
                    Align::LEFT,
                ))
                .selectable(false),
            );
            extra(ui);
        },
    );
    let bottom = ui.cursor().min.y + 16.0;
    ui.allocate_rect(
        Rect::from_min_max(start, pos2(start.x + width, bottom)),
        Sense::hover(),
    )
}

/// The small status line under a [`set_note`]'s progress. Ports `SetNoteStatus`.
pub fn set_note_status(ui: &mut Ui, value: &str) -> Response {
    let colors = scheme(ui);
    ui.add_space(6.0);
    secondary_text_line(ui, TextStyle::BodySmall, value, colors.on_surface_variant)
}

/// A settings row with a 40 point tonal circle at its head. Ports `SetIconRow`.
pub fn set_icon_row(
    ui: &mut Ui,
    icon: SetIcon<'_>,
    opts: SetIconOpts,
    trailing: Option<impl FnOnce(&mut Ui)>,
    content: impl FnOnce(&mut Ui),
) -> RowResponse {
    let (rect, response, corners) = row_frame(ui, SETTINGS_ROW_HEIGHT, opts.clickable);
    let colors = scheme(ui);
    if opts.clickable {
        state_layer(
            ui,
            &response,
            crate::foundation::LayerShape::Rect(rect, corners),
            colors.on_surface,
        );
        focus_ring_if_focused(ui, &response, rect, corners, true);
    }
    let (activated, menu_requested, menu_at) = if opts.clickable {
        row_key_state(ui, &response, false)
    } else {
        (false, false, None)
    };
    let align = if opts.center {
        Align::Center
    } else {
        Align::TOP
    };
    let content_rect = Rect::from_min_max(
        pos2(rect.min.x + 16.0, rect.min.y + 12.0),
        pos2(rect.max.x - 16.0, rect.max.y - 12.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content_rect)
            .layout(Layout::left_to_right(align)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let circle_rect = ui.allocate_space(Vec2::splat(40.0)).1;
            let outline = shapes::pill_outline(circle_rect);
            shapes::paint_filled(ui.painter(), &outline, colors.secondary_container);
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(circle_rect)
                    .layout(Layout::centered_and_justified(Direction::TopDown)),
                |ui| match icon {
                    SetIcon::Symbol(glyph) => {
                        crate::foundation::symbol(
                            ui,
                            glyph,
                            20.0,
                            false,
                            colors.on_secondary_container,
                        );
                    }
                    SetIcon::Custom(add) => add(ui),
                },
            );
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                content(ui);
            });
            ui.add_space(16.0);
            if let Some(add) = trailing {
                add(ui);
            }
        },
    );
    RowResponse {
        response,
        activated,
        menu_requested,
        menu_at,
    }
}

/// The title line inside a [`set_icon_row`]. Ports `RowTitle`.
pub fn row_title(ui: &mut Ui, value: &str) -> Response {
    let colors = scheme(ui);
    text_max_lines(
        ui,
        TextStyle::SettingTitle,
        value,
        colors.on_surface,
        usize::MAX,
    )
}

/// The supporting line inside a [`set_icon_row`]. Ports `SupportingText`.
pub fn supporting_text(ui: &mut Ui, value: &str) -> Response {
    let colors = scheme(ui);
    text_max_lines(
        ui,
        TextStyle::BodyMedium,
        value,
        colors.on_surface_variant,
        usize::MAX,
    )
}

/// A small line inside a [`set_icon_row`]. Ports `Status`.
pub fn status(ui: &mut Ui, value: &str) -> Response {
    let colors = scheme(ui);
    text_max_lines(
        ui,
        TextStyle::BodySmall,
        value,
        colors.on_surface_variant,
        usize::MAX,
    )
}

fn secondary_text_line(ui: &mut Ui, style: TextStyle, value: &str, color: Color32) -> Response {
    ui.add(
        egui::Label::new(text_job(
            style,
            value,
            color,
            ui.available_width(),
            usize::MAX,
            Align::LEFT,
        ))
        .selectable(false),
    )
}

/// The first item of a page under Settings. Ports `LargeTitle`.
pub fn large_title(ui: &mut Ui, value: &str, bottom: f32) -> Response {
    let colors = scheme(ui);
    ui.add_space(8.0);
    ui.add_space(16.0);
    let response = ui.add(
        egui::Label::new(text_job(
            TextStyle::RootTitle,
            value,
            colors.on_surface,
            (ui.available_width() - 16.0).max(0.0),
            usize::MAX,
            Align::LEFT,
        ))
        .selectable(false),
    );
    ui.add_space(16.0);
    ui.add_space(bottom.max(0.0));
    response
}

/// The side inset that keeps a settings list at most 720 wide. Ports `readablePadding`.
pub fn readable_padding(content_width: f32) -> f32 {
    ((content_width - 752.0) * 0.5).max(8.0)
}

/// A page under Settings whose large title collapses into the bar. Ports `LargeTitlePage`.
///
/// The bar is 64 tall. Above `scroll_offset > 44` it carries the title and `surfaceContainer`;
/// below that its title is empty and the bar is clear.
pub fn large_title_page(
    ui: &mut Ui,
    title: &str,
    scroll_offset: f32,
    back: bool,
    content: impl FnOnce(&mut Ui),
) -> BarResponse {
    let colors = scheme(ui);
    let area = ui.available_rect_before_wrap();
    let bar = Rect::from_min_size(area.min, vec2(area.width(), 64.0));
    let background = ui.painter().add(Shape::Noop);
    let collapsed = scroll_offset > 44.0;
    if collapsed {
        paint_cell(
            ui,
            background,
            bar,
            CornerRadii::same(0.0),
            colors.surface_container,
            false,
        );
    } else {
        ui.painter().set(background, Shape::Noop);
    }

    let mut result = BarResponse::default();
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(bar)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(12.0);
            if back {
                let shortcut = command_shortcut("[");
                if standard_icon(
                    ui,
                    Symbol::ArrowBack,
                    24.0,
                    false,
                    colors.on_surface,
                    "Back",
                    Some(&shortcut),
                    Sense::click(),
                )
                .clicked()
                {
                    result.back = true;
                }
            }
            ui.add_space(4.0);
            if collapsed {
                ui.add(
                    egui::Label::new(text_job(
                        TextStyle::BarTitle,
                        title,
                        colors.on_surface,
                        ui.available_width(),
                        1,
                        Align::LEFT,
                    ))
                    .selectable(false),
                );
            }
        },
    );
    ui.allocate_rect(bar, Sense::hover());
    content(ui);
    result
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::symbol;
    use crate::{install, set_app_scheme};
    use egui::Context;

    fn frame(add: impl FnOnce(&mut Ui)) {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut add = Some(add);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(add) = add.take() {
                ui.scope_builder(
                    UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 900.0))),
                    add,
                );
            }
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn row_leads_report_their_widths() {
        assert_eq!(RowLead::None.width(), 0.0);
        assert_eq!(RowLead::Number(3).width(), 28.0);
        assert_eq!(RowLead::Cover(None).width(), 48.0);
        assert_eq!(RowLead::RankedCover(1, None).width(), 78.0);
        assert_eq!(RowLead::RankedArtist(1, None).width(), 78.0);
        assert!(!RowLead::RankedArtist(1, None).has_wave_cover());
        assert!(RowLead::RankedCover(1, None).has_wave_cover());
    }

    #[test]
    fn autoscroll_only_inside_the_edge_zone() {
        assert_eq!(autoscroll_speed(48.0), 0.0);
        assert_eq!(autoscroll_speed(60.0), 0.0);
        assert!((autoscroll_speed(0.0) - 12.0).abs() < 1e-6);
        assert!((autoscroll_speed(24.0) - 6.0).abs() < 1e-6);
        assert_eq!(autoscroll_speed(-2.0), 12.0);
    }

    #[test]
    fn readable_padding_is_clamped() {
        assert_eq!(readable_padding(864.0), 56.0);
        assert_eq!(readable_padding(1184.0), 216.0);
        assert_eq!(readable_padding(1504.0), 376.0);
        assert_eq!(readable_padding(752.0), 8.0);
        assert_eq!(readable_padding(400.0), 8.0);
    }

    #[test]
    fn cell_corners_follow_the_group_position() {
        let first = shapes::group_item_shape(0, 3);
        assert_eq!(first.nw, 20.0);
        assert_eq!(first.sw, 4.0);
        assert_eq!(shapes::group_item_shape(1, 3), CornerRadii::same(4.0));
        let last = shapes::group_item_shape(2, 3);
        assert_eq!(last.nw, 4.0);
        assert_eq!(last.se, 20.0);
    }

    #[test]
    fn row_fill_chooses_the_reported_role() {
        let ctx = Context::default();
        install(&ctx);
        let scheme = Scheme::app(false);
        set_app_scheme(&ctx, &scheme);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let plain = row_fill(ui, Id::NULL.with("plain"), SongRowOpts::default(), false);
            assert_eq!(plain, Color32::TRANSPARENT);
            let current = row_fill(
                ui,
                Id::NULL.with("current"),
                SongRowOpts {
                    current: true,
                    ..Default::default()
                },
                false,
            );
            assert_eq!(current, scheme.secondary_container);
            let lifted = row_fill(ui, Id::NULL.with("lifted"), SongRowOpts::default(), true);
            assert_eq!(lifted, scheme.surface_container_highest);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn group_cell_uses_the_cell_colour_and_margin() {
        frame(|ui| {
            let response = group_cell(ui, 0, 3, CellOpts::default(), |ui| {
                ui.allocate_space(vec2(100.0, 64.0));
            });
            assert_eq!(response.rect.width(), 600.0);
            assert_eq!(response.rect.height(), 64.0);
            assert_eq!(group_cell_color(ui), scheme(ui).surface_container);
        });
    }

    #[test]
    fn corners_interpolate_for_a_lifted_row() {
        let rest = CornerRadii::same(4.0);
        let lifted = CornerRadii::same(shapes::LARGE_INCREASED);
        assert_eq!(lerp_corners(rest, lifted, 0.0), rest);
        assert_eq!(lerp_corners(rest, lifted, 1.0), lifted);
        assert_eq!(lerp_corners(rest, lifted, 0.5).nw, 12.0);
    }

    #[test]
    fn liftable_cell_keeps_its_height_when_lifted() {
        frame(|ui| {
            for lifted in [false, true] {
                let response = liftable_cell(ui, 0, 2, lifted, |ui| {
                    ui.allocate_space(vec2(100.0, 64.0));
                });
                assert_eq!(response.rect.height(), 64.0);
            }
        });
    }

    #[test]
    fn a_dialog_can_change_the_cell_colour() {
        frame(|ui| {
            let outside = group_cell_color(ui);
            let inside = scheme(ui).surface_container_highest;
            with_group_cell_color(ui, inside, |ui| {
                assert_eq!(group_cell_color(ui), inside);
                group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                    ui.allocate_space(vec2(100.0, 64.0));
                });
            });
            assert_eq!(group_cell_color(ui), outside);
        });
    }

    #[test]
    fn list_group_spaces_its_cells_by_two() {
        frame(|ui| {
            let mut rects = Vec::new();
            list_group(ui, 3, |ui, _| {
                rects.push(ui.cursor().min.y);
                ui.allocate_space(vec2(100.0, 64.0));
            });
            assert_eq!(rects, vec![0.0, 66.0, 132.0]);
        });
    }

    #[test]
    fn song_row_is_sixty_four_tall_and_clickable() {
        frame(|ui| {
            let row = song_row(
                ui,
                "Paper Lanterns",
                "Mira Okafor",
                RowLead::Cover(None),
                SongRowOpts::default(),
                |ui| {
                    row_more_button(ui, "Paper Lanterns");
                },
            );
            assert_eq!(row.rect.height(), SONG_ROW_HEIGHT);
            assert_eq!(row.rect.width(), 600.0);
            assert!(row.response.sense.senses_click());
        });
    }

    #[test]
    fn song_row_without_a_lead_or_subtitle_keeps_its_height() {
        frame(|ui| {
            let row = song_row(
                ui,
                "Mira Okafor",
                "",
                RowLead::RankedArtist(1, None),
                SongRowOpts {
                    current: true,
                    playing: true,
                    ..Default::default()
                },
                |_| {},
            );
            assert_eq!(row.rect.height(), SONG_ROW_HEIGHT);
        });
    }

    #[test]
    fn inert_song_row_takes_no_focus() {
        frame(|ui| {
            let row = song_row(
                ui,
                "Paper Lanterns",
                "Mira Okafor",
                RowLead::Number(1),
                SongRowOpts {
                    clickable: false,
                    ..Default::default()
                },
                |_| {},
            );
            assert!(!row.response.sense.is_focusable());
        });
    }

    #[test]
    fn collection_row_is_seventy_two_tall() {
        frame(|ui| {
            let row = collection_row(
                ui,
                "Paper Lanterns",
                "Mira Okafor",
                CollectionRowOpts::default(),
                |ui| {
                    ui.allocate_space(vec2(56.0, 56.0));
                },
                None::<fn(&mut Ui)>,
            );
            assert_eq!(row.rect.height(), COLLECTION_ROW_HEIGHT);
        });
    }

    #[test]
    fn every_trailing_control_has_its_documented_box() {
        frame(|ui| {
            assert_eq!(row_more_button(ui, "Song").rect.size(), Vec2::splat(48.0));
            assert_eq!(row_drag_handle(ui, "Song").rect.size(), Vec2::splat(48.0));
            assert_eq!(
                row_add_toggle(ui, "Song", false).rect.size(),
                Vec2::splat(48.0)
            );
            assert_eq!(
                row_add_toggle(ui, "Song", true).rect.size(),
                Vec2::splat(48.0)
            );
            assert_eq!(row_smart_pick_mark(ui).rect.size(), Vec2::splat(48.0));
        });
    }

    #[test]
    fn row_count_and_section_labels_keep_their_spacing() {
        frame(|ui| {
            ui.horizontal(|ui| {
                let before = ui.cursor().min.x;
                row_count(ui, "187 plays");
                assert!(ui.cursor().min.x > before);
            });
            let before = ui.cursor().min.y;
            section_header(ui, "All songs", Some("Library"), None::<fn(&mut Ui)>);
            assert!(ui.cursor().min.y > before + 28.0);
            let before = ui.cursor().min.y;
            list_label(ui, "Up next, 9 songs");
            assert!(ui.cursor().min.y > before + 28.0);
        });
    }

    #[test]
    fn settings_rows_are_sixty_four_tall() {
        frame(|ui| {
            let row = set_row(
                ui,
                "Theme",
                Some("System, dark or light"),
                Some(Symbol::Palette),
                None::<fn(&mut Ui)>,
                true,
            );
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let row = set_switch_row(ui, "Shuffle", true, None, None);
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let row = set_radio_row(ui, "Dark", true, None);
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let mut glyph = |ui: &mut Ui| {
                symbol(
                    ui,
                    Symbol::Info,
                    20.0,
                    false,
                    scheme(ui).on_secondary_container,
                );
            };
            let row = set_icon_row(
                ui,
                SetIcon::Custom(&mut glyph),
                SetIconOpts::default(),
                None::<fn(&mut Ui)>,
                |ui| {
                    row_title(ui, "Open-source licences");
                },
            );
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let note = set_note(ui, "Backups stay on this device.", |ui| {
                set_note_status(ui, "Saving…");
            });
            assert!(note.rect.height() >= 48.0);
            settings_section(ui, "Appearance");
            large_title(ui, "Settings", 24.0);
        });
    }

    #[test]
    fn large_title_page_collapses_at_forty_four() {
        frame(|ui| {
            let bar = large_title_page(ui, "Settings", 45.0, true, |ui| {
                ui.allocate_space(vec2(100.0, 10.0));
            });
            assert!(!bar.back);
        });
        frame(|ui| {
            let bar = large_title_page(ui, "Settings", 0.0, false, |_| {});
            assert!(!bar.back);
        });
    }

    #[test]
    fn group_items_builds_only_visible_rows() {
        frame(|ui| {
            let items: Vec<u32> = (0..2000).collect();
            let mut built = Vec::new();
            let output = group_items(ui, &items, SONG_ROW_HEIGHT, |ui, index, _| {
                built.push(index);
                ui.allocate_space(vec2(100.0, SONG_ROW_HEIGHT));
            });
            assert!(built.len() < 40, "built {} rows", built.len());
            assert!(output.content_height > 130_000.0);
        });
    }

    #[test]
    fn reorderable_items_renders_without_a_drag() {
        frame(|ui| {
            let titles = ["One", "Two", "Three"];
            let result = reorderable_items(
                ui,
                Id::NULL.with("test_reorder"),
                &titles,
                SONG_ROW_HEIGHT,
                |ui, index, title, lifted| {
                    song_row(
                        ui,
                        title,
                        "Mira Okafor",
                        RowLead::Number(index as u32 + 1),
                        SongRowOpts {
                            lifted,
                            ..Default::default()
                        },
                        |ui| {
                            row_drag_handle(ui, title);
                        },
                    );
                },
            );
            assert!(!result.dragged);
            assert!(!result.moved);
            assert_eq!(result.from, None);
            assert_eq!(result.to, None);
        });
    }

    #[test]
    fn group_cell_overflow_and_autoscroll_are_clamped() {
        assert_eq!(apply_autoscroll(10.0, -20.0, 1000.0, 400.0), 0.0);
        assert_eq!(apply_autoscroll(10.0, 5000.0, 1000.0, 400.0), 600.0);
    }

    #[test]
    fn clicking_a_row_reports_clicked() {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let point = pos2(100.0, 30.0);
        let hover = egui::RawInput {
            events: vec![egui::Event::PointerMoved(point)],
            ..Default::default()
        };
        let press = egui::RawInput {
            time: Some(0.05),
            events: vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let release = egui::RawInput {
            time: Some(0.1),
            events: vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut clicked = false;
        for input in [hover, press, release] {
            ctx.run_ui(input, |ui| {
                let row = song_row(
                    ui,
                    "Paper Lanterns",
                    "Mira Okafor",
                    RowLead::None,
                    SongRowOpts::default(),
                    |_| {},
                );
                clicked |= row.clicked();
            })
            .drop_without_applying_deltas();
        }
        assert!(clicked);
    }
}
