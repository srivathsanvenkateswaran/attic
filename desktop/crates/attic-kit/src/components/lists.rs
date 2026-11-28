//! Port of DESIGN.md's Lists section: group cells, song and collection rows, reorderable rows
//! and the virtualised list helper. The Android source is `Lists.kt`.
//!
//! A list sits in a group: cells 2 apart, outer corners 20 and inner corners 4. Row components
//! take plain values and closures; they never read app state. A click is reported through
//! [`RowResponse::clicked`], which also covers Enter or Space on a focused row.

use std::ops::Deref;

use egui::epaint::{RectShape, Shape, StrokeKind};
use egui::layers::ShapeIdx;
use egui::{
    Align, Align2, Color32, CursorIcon, Direction, Id, Key, Layout, Pos2, Rect, Response, Sense,
    TextureId, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::Symbol;
use crate::color::Scheme;
use crate::foundation::motion::{DEFAULT_EFFECTS, FAST_EFFECTS, FAST_SPATIAL, WAVE_PERIOD_MS};
use crate::foundation::state::LayoutBox;
use crate::foundation::text::{
    TextStyle, measure_text, paint_text, text_colored, text_job, text_width,
};
use crate::foundation::{
    Elevation, ScrollOpts, ScrollOutput, elevation_shadows, focus_ring_if_focused, scheme,
    scroll_area, state_layer, tooltip,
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

pub(crate) fn row_key_state(
    ui: &Ui,
    response: &Response,
    has_menu: bool,
) -> (bool, bool, Option<Pos2>) {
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
    paint_in_box(
        ui,
        boxed.outer,
        glyph_rect,
        symbol_job(glyph, size, filled, tint),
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
            paint_in_box(
                ui,
                rect,
                Rect::from_center_size(rect.center(), Vec2::splat(size * 0.5)),
                symbol_job(
                    Symbol::MusicNote,
                    size * 0.5,
                    false,
                    colors.on_surface_variant,
                ),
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

fn reordering_flag_id() -> Id {
    Id::NULL.with("attic_kit::reordering_rows")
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
        let response = ui.interact(rect, id.with(index).with("drag"), Sense::click_and_drag());
        let lifted = state.active && index == state.from;
        let ctx = ui.ctx().clone();
        ctx.data_mut(|data| data.insert_temp(reordering_flag_id(), true));
        liftable_cell(ui, index, items.len(), lifted, |ui| {
            cell(ui, index, item, lifted);
        });
        ctx.data_mut(|data| data.remove_temp::<bool>(reordering_flag_id()));
        if response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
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

pub(crate) fn row_frame(
    ui: &mut Ui,
    height: f32,
    clickable: bool,
) -> (Rect, Response, CornerRadii) {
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

/// Paint a glyph inside an already allocated box without rewinding the row's cursor.
///
/// Painting the job leaves the cursor where it was. A row control's hit box is wider than its
/// glyph, so advance the rest of the box after painting. Without this the next control overlaps
/// the one before it.
fn paint_in_box(ui: &mut Ui, box_rect: Rect, glyph_rect: Rect, job: egui::text::LayoutJob) {
    paint_text(ui, glyph_rect, job, Align2::CENTER_CENTER, None);
    ui.add_space((box_rect.max.x - ui.cursor().min.x).max(0.0));
}

/// Measure an end-aligned row slot without showing it, so the text column can take the rest.
///
/// Like the app bars' `measure_actions`, this lays the slot out twice: once invisibly to find
/// its width, then in place. Callers pass closures over `&mut` state, so the slot is `FnMut`.
pub(crate) fn measure_trailing(ui: &mut Ui, rect: Rect, add: &mut impl FnMut(&mut Ui)) -> f32 {
    let mut measure = ui.new_child(
        UiBuilder::new()
            .id_salt("attic_kit::trailing_sizing")
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center))
            .invisible()
            .sizing_pass(),
    );
    measure.spacing_mut().item_spacing = Vec2::ZERO;
    add(&mut measure);
    measure.min_rect().width().min(rect.width())
}

/// Space above a text block so its centre matches the row's centre.
pub(crate) fn text_block_top_padding(content_height: f32, lines: &[f32]) -> f32 {
    let block: f32 = lines.iter().sum();
    (content_height - block) * 0.5
}

/// The part of a row's content that the trailing slot occupies, hugging `content.max.x`.
pub(crate) fn trailing_rect(content: Rect, width: f32) -> Rect {
    let left = (content.max.x - width).max(content.min.x);
    Rect::from_min_max(pos2(left, content.min.y), content.max)
}

/// Lay a measured trailing slot out from the row's end edge, keeping the caller's item order.
pub(crate) fn place_trailing(ui: &mut Ui, rect: Rect, add: &mut impl FnMut(&mut Ui)) {
    ui.scope_builder(
        UiBuilder::new()
            .id_salt("attic_kit::trailing")
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add(ui);
        },
    );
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
    mut trailing: impl FnMut(&mut Ui),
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
    let trailing_w = measure_trailing(ui, content, &mut trailing);
    let end_slot = trailing_rect(content, trailing_w);
    let lead_gap = if lead == RowLead::None { 0.0 } else { ROW_GAP };
    let text_column = (end_slot.min.x - content.min.x - lead.width() - lead_gap - ROW_GAP).max(0.0);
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
            ui.allocate_ui_with_layout(
                vec2(text_column, content.height()),
                Layout::top_down(Align::LEFT),
                |ui| {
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
                    let title_height = measure_text(ui, style, title, text_column, 1).y;
                    let subtitle_height = if subtitle.is_empty() {
                        0.0
                    } else {
                        measure_text(ui, TextStyle::BodyMedium, subtitle, text_column, 1).y
                    };
                    ui.add_space(text_block_top_padding(
                        content.height(),
                        &[title_height, subtitle_height],
                    ));
                    if subtitle.is_empty() {
                        ui.add(
                            egui::Label::new(text_job(
                                style,
                                title,
                                ink,
                                text_column,
                                1,
                                Align::LEFT,
                            ))
                            .selectable(false),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(text_job(
                                style,
                                title,
                                ink,
                                text_column,
                                1,
                                Align::LEFT,
                            ))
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
                },
            );
        },
    );
    let mut cut = Vec::new();
    if !text_fits_width(ui, TextStyle::RowTitle, title, text_column) {
        cut.push(title.to_owned());
    }
    if !subtitle.is_empty() && !text_fits_width(ui, TextStyle::BodyMedium, subtitle, text_column) {
        cut.push(subtitle.to_owned());
    }
    if !cut.is_empty() {
        tooltip(&response, &cut.join("\n"), None);
    }
    place_trailing(ui, end_slot, &mut trailing);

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
                paint_in_box(
                    ui,
                    rect,
                    rect,
                    text_job(
                        TextStyle::RowNumber,
                        number.to_string(),
                        colors.on_surface_variant,
                        28.0,
                        1,
                        Align::Center,
                    ),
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
    paint_text(
        ui,
        rect,
        text_job(
            TextStyle::RowRank,
            rank.to_string(),
            colors.on_surface_variant,
            18.0,
            1,
            Align::Center,
        ),
        Align2::CENTER_CENTER,
        None,
    );
}

/// The kebab at the end of a song row. Ports `RowMoreButton`.
pub fn row_more_button(ui: &mut Ui, title: &str) -> Response {
    let description = attic_core::strings::fmt(attic_core::strings::MORE_OPTIONS_FOR_CD, &[&title]);
    let response = standard_icon(
        ui,
        Symbol::MoreVert,
        24.0,
        false,
        scheme(ui).on_surface_variant,
        &description,
        None,
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, description.clone()));
    response
}

/// A drag handle for a reorderable row. Ports `RowDragHandle`.
///
/// The handle is a 48 point box with a 24 point glyph, a 40 point state layer and a grab cursor.
/// [`crate::components::lists::reorderable_items`] reads drags from the row's own hit area, so the
/// handle may also be used on its own with `Sense::drag()` through [`Response::dragged`].
pub fn row_drag_handle(ui: &mut Ui, title: &str) -> Response {
    let description = format!("Drag {title} to reorder");
    // Inside a reorderable list the row's own hit area owns the drag, so the handle must not
    // claim the pointer for itself. Outside one, the handle is draggable on its own.
    let in_reorder = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(reordering_flag_id()))
        .unwrap_or(false);
    let sense = if in_reorder {
        Sense::hover()
    } else {
        Sense::drag()
    };
    let response = standard_icon(
        ui,
        Symbol::DragHandle,
        24.0,
        false,
        scheme(ui).on_surface_variant,
        &description,
        None,
        sense,
    );
    if in_reorder && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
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
    paint_in_box(
        ui,
        boxed.outer,
        Rect::from_center_size(visual.center(), Vec2::splat(24.0)),
        symbol_job(
            if added { Symbol::Check } else { Symbol::Add },
            24.0,
            added,
            if added {
                colors.on_primary
            } else {
                colors.on_surface_variant
            },
        ),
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
    paint_in_box(
        ui,
        boxed.outer,
        Rect::from_center_size(visual.center(), Vec2::splat(size)),
        symbol_job(glyph, size, filled, tint),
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
    mut trailing: Option<impl FnMut(&mut Ui)>,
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
    let trailing_w = match &mut trailing {
        Some(add) => measure_trailing(ui, content, add),
        None => 8.0 + ROW_GAP,
    };
    let end_slot = trailing_rect(content, trailing_w);
    let text_column = (end_slot.min.x - content.min.x - 56.0 - 2.0 * ROW_GAP).max(0.0);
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
            ui.allocate_ui_with_layout(
                vec2(text_column, content.height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let title_height =
                        measure_text(ui, TextStyle::RowTitle, title, text_column, 1).y;
                    let subtitle_height = if subtitle.is_empty() {
                        0.0
                    } else {
                        measure_text(ui, TextStyle::BodyMedium, subtitle, text_column, 1).y
                    };
                    ui.add_space(text_block_top_padding(
                        content.height(),
                        &[title_height, subtitle_height],
                    ));
                    let title_color = if opts.selected {
                        colors.on_secondary_container
                    } else {
                        colors.on_surface
                    };
                    ui.add(
                        egui::Label::new(text_job(
                            TextStyle::RowTitle,
                            title,
                            title_color,
                            text_column,
                            1,
                            Align::LEFT,
                        ))
                        .selectable(false),
                    );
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
                },
            );
        },
    );
    let mut cut = Vec::new();
    if !text_fits_width(ui, TextStyle::RowTitle, title, text_column) {
        cut.push(title.to_owned());
    }
    if !subtitle.is_empty() && !text_fits_width(ui, TextStyle::BodyMedium, subtitle, text_column) {
        cut.push(subtitle.to_owned());
    }
    if !cut.is_empty() {
        tooltip(&response, &cut.join("\n"), None);
    }
    if let Some(mut add) = trailing {
        place_trailing(ui, end_slot, &mut add);
    }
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

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{install, set_app_scheme};
    use egui::Context;
    use egui_kittest::{Harness, kittest::Queryable};

    struct ClickLog {
        row_clicks: usize,
        control_clicks: usize,
        control_down: usize,
        control_rect: Rect,
    }

    impl Default for ClickLog {
        fn default() -> Self {
            Self {
                row_clicks: 0,
                control_clicks: 0,
                control_down: 0,
                control_rect: Rect::NOTHING,
            }
        }
    }

    /// An overflowing shelf with a forward button that appears when the pointer enters it. Home
    /// has one above its song rows; the arrow must not shift the rows below it on hover.
    fn overflowing_shelf(ui: &mut Ui) {
        crate::shelf_with_tile_width(
            ui,
            Id::NULL.with("hover_shelf"),
            scheme(ui).surface,
            112.0,
            |ui| {
                for _ in 0..8 {
                    let (rect, _) = ui.allocate_exact_size(vec2(112.0, 156.0), Sense::hover());
                    ui.painter().rect_filled(rect, 4.0, Color32::LIGHT_BLUE);
                }
            },
        );
    }

    fn click_rect(harness: &mut Harness<'_, ClickLog>, at: Pos2) {
        harness.event(egui::Event::PointerMoved(at));
        harness.step();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.step();
        }
        harness.run_steps(2);
    }

    fn frame(add: impl FnOnce(&mut Ui)) {
        frame_in(600.0, add);
    }

    fn frame_in(width: f32, add: impl FnOnce(&mut Ui)) {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut add = Some(add);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(add) = add.take() {
                ui.scope_builder(
                    UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, vec2(width, 900.0))),
                    add,
                );
            }
        })
        .drop_without_applying_deltas();
    }

    fn collect_text(shapes: &[Shape], text: &str, found: &mut Vec<egui::epaint::TextShape>) {
        for shape in shapes {
            match shape {
                Shape::Vec(nested) => collect_text(nested, text, found),
                Shape::Text(candidate) if candidate.galley.job.text == text => {
                    found.push(candidate.clone());
                }
                _ => {}
            }
        }
    }

    /// The painted vertical bounds of a text block, from its first to its last line.
    fn text_block_bounds(shapes: &[egui::epaint::ClippedShape], lines: &[&str]) -> (f32, f32) {
        let mut top = f32::INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for line in lines {
            let mut found = Vec::new();
            for clipped in shapes {
                collect_text(std::slice::from_ref(&clipped.shape), line, &mut found);
            }
            let shape = found
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("no painted text for {line}"));
            top = top.min(shape.pos.y + shape.galley.rect.min.y);
            bottom = bottom.max(shape.pos.y + shape.galley.rect.max.y);
        }
        (top, bottom)
    }

    #[test]
    fn a_selected_collection_row_uses_the_on_colour_of_its_fill() {
        for dark in [false, true] {
            let ctx = Context::default();
            install(&ctx);
            let scheme = Scheme::app(dark);
            set_app_scheme(&ctx, &scheme);
            let mut output: Option<egui::FullOutput> = None;
            for _ in 0..3 {
                if let Some(previous) = output.take() {
                    previous.drop_without_applying_deltas();
                }
                output = Some(ctx.run_ui(egui::RawInput::default(), |ui| {
                    ui.set_width(600.0);
                    collection_row(
                        ui,
                        "Paper Lanterns",
                        "Album, Mira Okafor",
                        CollectionRowOpts {
                            selected: true,
                            ..CollectionRowOpts::default()
                        },
                        |ui| {
                            ui.allocate_space(vec2(56.0, 56.0));
                        },
                        None::<&mut dyn FnMut(&mut Ui)>,
                    );
                }));
            }
            let output = output.expect("frames ran");
            let mut found = Vec::new();
            for clipped in &output.shapes {
                for line in ["Paper Lanterns", "Album, Mira Okafor"] {
                    collect_text(std::slice::from_ref(&clipped.shape), line, &mut found);
                }
            }
            assert_eq!(found.len(), 2, "both lines were painted in {dark} mode");
            for shape in found {
                assert_eq!(
                    shape.galley.job.sections[0].format.color, scheme.on_secondary_container,
                    "selected row text in {dark} mode"
                );
            }
            output.drop_without_applying_deltas();
        }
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
    fn song_row_trailing_hugs_the_end_edge() {
        frame_in(620.0, |ui| {
            let mut more = Rect::NOTHING;
            let row = song_row(
                ui,
                "Paper Lanterns",
                "Mira Okafor",
                RowLead::Cover(None),
                SongRowOpts::default(),
                |ui| {
                    more = row_more_button(ui, "Paper Lanterns").rect;
                },
            );
            assert!(
                (more.right() - (row.rect.right() - ROW_END)).abs() <= 1.0,
                "overflow at {}, row ends at {}",
                more.right(),
                row.rect.right()
            );
        });
    }

    #[test]
    fn song_and_collection_row_text_blocks_are_centred() {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let max_rect = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 900.0));
        for (title, subtitle) in [("Solo", ""), ("Paper Lanterns", "Mira Okafor")] {
            let mut row = Rect::NOTHING;
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
                    row = song_row(
                        ui,
                        title,
                        subtitle,
                        RowLead::Cover(None),
                        SongRowOpts::default(),
                        |_| {},
                    )
                    .rect;
                });
            });
            let shapes = output.shapes.clone();
            output.drop_without_applying_deltas();
            let lines = if subtitle.is_empty() {
                vec![title]
            } else {
                vec![title, subtitle]
            };
            let (top, bottom) = text_block_bounds(&shapes, &lines);
            assert!(
                ((top + bottom) * 0.5 - row.center().y).abs() <= 1.0,
                "song text [{top}, {bottom}] against row centre {}",
                row.center().y
            );
        }
        for (title, subtitle) in [("Solo", ""), ("Paper Lanterns", "Mira Okafor")] {
            let mut row = Rect::NOTHING;
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
                    row = collection_row(
                        ui,
                        title,
                        subtitle,
                        CollectionRowOpts::default(),
                        |ui| {
                            ui.allocate_space(Vec2::splat(56.0));
                        },
                        None::<fn(&mut Ui)>,
                    )
                    .rect;
                });
            });
            let shapes = output.shapes.clone();
            output.drop_without_applying_deltas();
            let lines = if subtitle.is_empty() {
                vec![title]
            } else {
                vec![title, subtitle]
            };
            let (top, bottom) = text_block_bounds(&shapes, &lines);
            assert!(
                ((top + bottom) * 0.5 - row.center().y).abs() <= 1.0,
                "collection text [{top}, {bottom}] against row centre {}",
                row.center().y
            );
        }
    }

    #[test]
    fn a_long_title_does_not_push_the_song_rows_trailing_slot() {
        let long =
            "A song with a name that runs on and on and cannot fit beside a cover and a menu";
        frame_in(620.0, |ui| {
            let mut handle = Rect::NOTHING;
            let row = song_row(
                ui,
                long,
                "Mira Okafor · from the album with the particularly long name",
                RowLead::Cover(None),
                SongRowOpts::default(),
                |ui| {
                    handle = row_drag_handle(ui, long).rect;
                },
            );
            assert!(
                (handle.right() - (row.rect.right() - ROW_END)).abs() <= 1.0,
                "handle at {}, row ends at {}",
                handle.right(),
                row.rect.right()
            );
            assert!(text_width(ui, TextStyle::RowTitle, long) > 400.0);
        });
    }

    #[test]
    fn several_trailing_controls_keep_their_order_at_the_end() {
        frame_in(620.0, |ui| {
            let mut rects = [Rect::NOTHING; 3];
            let row = song_row(
                ui,
                "Blue Hour",
                "Mira Okafor",
                RowLead::Cover(None),
                SongRowOpts::default(),
                |ui| {
                    rects[0] = row_smart_pick_mark(ui).rect;
                    rects[1] = row_add_toggle(ui, "Blue Hour", false).rect;
                    rects[2] = row_drag_handle(ui, "Blue Hour").rect;
                },
            );
            assert!(rects[0].right() <= rects[1].left());
            assert!(rects[1].right() <= rects[2].left());
            assert!(
                (rects[2].right() - (row.rect.right() - ROW_END)).abs() <= 1.0,
                "handle at {}, row ends at {}",
                rects[2].right(),
                row.rect.right()
            );
        });
    }

    #[test]
    fn a_cut_song_title_is_ellipsised() {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let long =
            "A song with a name that runs on and on and cannot fit beside a cover and a menu";
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, vec2(620.0, 900.0))),
                |ui| {
                    song_row(
                        ui,
                        long,
                        "",
                        RowLead::Cover(None),
                        SongRowOpts::default(),
                        |ui| {
                            row_more_button(ui, long);
                        },
                    );
                },
            );
        });
        let cut = output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, Shape::Text(shape)
                if shape.galley.elided && shape.galley.job.text == long)
        });
        output.textures_delta.clear();
        assert!(cut, "the long title should be drawn with an ellipsis");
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
    fn collection_row_trailing_hugs_the_end_edge() {
        frame_in(620.0, |ui| {
            let mut more = Rect::NOTHING;
            let row = collection_row(
                ui,
                "An album with a name that will not fit beside a menu",
                "Album · 11 songs",
                CollectionRowOpts::default(),
                |ui| {
                    ui.allocate_space(vec2(56.0, 56.0));
                },
                Some(|ui: &mut Ui| {
                    more = row_more_button(ui, "Paper Lanterns").rect;
                }),
            );
            assert!(
                (more.right() - (row.rect.right() - ROW_END)).abs() <= 1.0,
                "overflow at {}, row ends at {}",
                more.right(),
                row.rect.right()
            );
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
            crate::components::navigation::section_header(
                ui,
                "All songs",
                Some("Library"),
                None::<fn(&mut Ui)>,
            );
            assert!(ui.cursor().min.y > before + 28.0);
            let before = ui.cursor().min.y;
            crate::components::navigation::list_label(ui, "Up next, 9 songs");
            assert!(ui.cursor().min.y > before + 28.0);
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
    fn dragging_by_a_painted_handle_reports_the_row_under_it() {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let id = Id::NULL.with("drag_painted_handle");
        let titles = ["One", "Two", "Three", "Four"];
        let pitch = SONG_ROW_HEIGHT + shapes::GROUP_GAP;
        let max_rect = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 900.0));
        let mut handles = Vec::new();
        let mut moved = None;
        let frame =
            |input: egui::RawInput, handles: &mut Vec<Rect>, moved: &mut Option<(usize, usize)>| {
                let output = ctx.run_ui(input, |ui| {
                    ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
                        handles.clear();
                        let drag = reorderable_items(
                            ui,
                            id,
                            &titles,
                            SONG_ROW_HEIGHT,
                            |ui, index, title, lifted| {
                                let mut handle = Rect::NOTHING;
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
                                        handle = row_drag_handle(ui, title).rect;
                                    },
                                );
                                handles.push(handle);
                            },
                        );
                        if drag.moved {
                            *moved = Some((drag.from.unwrap(), drag.to.unwrap()));
                        }
                    });
                });
                output.drop_without_applying_deltas();
            };

        frame(egui::RawInput::default(), &mut handles, &mut moved);
        assert_eq!(handles.len(), titles.len());
        let from = handles[2].center();
        let to = pos2(from.x, from.y + pitch);
        let button = |pos: Pos2, pressed: bool, time: f64| egui::RawInput {
            time: Some(time),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        frame(
            egui::RawInput {
                time: Some(0.01),
                events: vec![egui::Event::PointerMoved(from)],
                ..Default::default()
            },
            &mut handles,
            &mut moved,
        );
        frame(button(from, true, 0.02), &mut handles, &mut moved);
        frame(
            egui::RawInput {
                time: Some(0.025),
                ..Default::default()
            },
            &mut handles,
            &mut moved,
        );
        frame(
            egui::RawInput {
                time: Some(0.03),
                events: vec![egui::Event::PointerMoved(to)],
                ..Default::default()
            },
            &mut handles,
            &mut moved,
        );
        frame(button(to, false, 0.04), &mut handles, &mut moved);
        assert_eq!(moved, Some((2, 3)), "hit boxes should match painted rows");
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

    #[test]
    fn a_pointer_click_on_a_song_rows_more_button_does_not_play_the_row() {
        let title = "Paper Lanterns";
        let label = attic_core::strings::fmt(attic_core::strings::MORE_OPTIONS_FOR_CD, &[&title]);
        let mut harness = Harness::builder()
            .with_size(vec2(620.0, 600.0))
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                install(ctx);
                set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                |ui, log: &mut ClickLog| {
                    overflowing_shelf(ui);
                    let row = song_row(
                        ui,
                        title,
                        "Mira Okafor",
                        RowLead::Cover(None),
                        SongRowOpts::default(),
                        |ui| {
                            let more = row_more_button(ui, title);
                            log.control_rect = more.rect;
                            if more.clicked() {
                                log.control_clicks += 1;
                            }
                            if more.is_pointer_button_down_on() {
                                log.control_down += 1;
                            }
                        },
                    );
                    if row.clicked() {
                        log.row_clicks += 1;
                    }
                },
                ClickLog::default(),
            );
        harness.run_steps(2);
        harness.get_by_label(&label).click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().control_down,
            1,
            "the press missed the button"
        );
        assert_eq!(
            harness.state().control_clicks,
            1,
            "the menu button did not click"
        );
        assert_eq!(harness.state().row_clicks, 0, "the row played instead");
    }

    #[test]
    fn a_pointer_click_on_a_queue_rows_drag_handle_does_not_play_the_row() {
        let title = "Paper Lanterns";
        let mut harness = Harness::builder()
            .with_size(vec2(620.0, 600.0))
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                install(ctx);
                set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                |ui, log: &mut ClickLog| {
                    overflowing_shelf(ui);
                    let row = song_row(
                        ui,
                        title,
                        "Mira Okafor",
                        RowLead::Cover(None),
                        SongRowOpts::default(),
                        |ui| {
                            let handle = row_drag_handle(ui, title);
                            log.control_rect = handle.rect;
                            if handle.is_pointer_button_down_on() {
                                log.control_down += 1;
                            }
                        },
                    );
                    if row.clicked() {
                        log.row_clicks += 1;
                    }
                },
                ClickLog::default(),
            );
        harness.run_steps(2);
        let at = harness.state().control_rect.center();
        click_rect(&mut harness, at);
        assert!(
            harness.state().control_down >= 1,
            "the press missed the handle"
        );
        assert_eq!(harness.state().row_clicks, 0, "the row played instead");
    }

    #[test]
    fn a_pointer_click_on_a_collection_rows_more_button_does_not_open_the_collection() {
        let title = "Paper Lanterns";
        let label = attic_core::strings::fmt(attic_core::strings::MORE_OPTIONS_FOR_CD, &[&title]);
        let mut harness = Harness::builder()
            .with_size(vec2(620.0, 600.0))
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                install(ctx);
                set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                |ui, log: &mut ClickLog| {
                    overflowing_shelf(ui);
                    let row = collection_row(
                        ui,
                        title,
                        "Album · 11 songs",
                        CollectionRowOpts::default(),
                        |ui| {
                            ui.allocate_space(vec2(56.0, 56.0));
                        },
                        Some(|ui: &mut Ui| {
                            let more = row_more_button(ui, title);
                            log.control_rect = more.rect;
                            if more.clicked() {
                                log.control_clicks += 1;
                            }
                            if more.is_pointer_button_down_on() {
                                log.control_down += 1;
                            }
                        }),
                    );
                    if row.clicked() {
                        log.row_clicks += 1;
                    }
                },
                ClickLog::default(),
            );
        harness.run_steps(2);
        harness.get_by_label(&label).click();
        harness.run_steps(2);
        assert_eq!(
            harness.state().control_down,
            1,
            "the press missed the button"
        );
        assert_eq!(
            harness.state().control_clicks,
            1,
            "the menu button did not click"
        );
        assert_eq!(harness.state().row_clicks, 0, "the row opened instead");
    }
}
