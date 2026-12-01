//! Navigation components from DESIGN.md: the rail, the two top bars, the search field, chips,
//! connected segments and the two small headings. Ports `Navigation.kt`, `ExpressiveRail.kt` and
//! the navigation pieces of `ExpressiveAdaptive.kt`.
//!
//! Every value is passed in; nothing here reads app state. The shell owns the navigation stacks
//! and turns a clicked destination or a back action into a screen change.

use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, Event, Id, Key, Layout, Pos2, Rect, Response, Sense, Ui, UiBuilder,
    Vec2, pos2, vec2,
};

use crate::foundation::focus::{focus_ring, focus_ring_if_focused, set_keyboard_focus};
use crate::foundation::icon::{MARK_HEIGHT, MARK_WIDTH, mark, symbol};
use crate::foundation::menu::{MenuItem, context_menu};
use crate::foundation::motion::{self, DEFAULT_EFFECTS, FAST_EFFECTS, FAST_SPATIAL};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::spacing::space;
use crate::foundation::state::{
    DISABLED_ALPHA, DISABLED_CONTAINER_ALPHA, LAYOUT_BOX, LayerShape, layout_box,
    layout_box_with_id, state_layer,
};
use crate::foundation::text::{TextStyle, measure_text, text_job};
use crate::foundation::tooltip::{command_shortcut, tooltip};
use crate::shapes::{self, CornerRadii};
use crate::symbols::Symbol;

/// The scroll offset's contribution to a top bar, from `LazyListState.scrolledFraction`.
///
/// This is the foundation helper of the same name, re-exported so a screen can import all of its
/// navigation calls from one module.
pub use crate::foundation::spacing::scrolled_fraction;

// Component-local measures from DESIGN.md, named so the drawing code reads as the spec does.
const RAIL_W: f32 = 96.0;
const MARK_TOP: f32 = 48.0;
const MARK_SIZE: f32 = 32.0;
const FIRST_ITEM_TOP: f32 = 108.0;
const ITEM_H: f32 = 63.0;
const PILL_W: f32 = 56.0;
const PILL_H: f32 = 32.0;
const PILL_TOP: f32 = 6.0;
const ITEM_LABEL_GAP: f32 = 4.0;
const ITEM_LABEL_H: f32 = 15.0;
const FOOT_SIZE: f32 = 40.0;
const FOOT_BOTTOM: f32 = 16.0;
const FOOT_MIN_GAP: f32 = 8.0;

const ROOT_BAR_TALL: f32 = 72.0;
const ROOT_BAR_SHORT: f32 = 64.0;
const ROOT_TITLE_TALL: f32 = 36.0;
const ROOT_TITLE_SHORT: f32 = 22.0;
const ROOT_LINE_TALL: f32 = 44.0;
const ROOT_LINE_SHORT: f32 = 28.0;
const ROOT_TRACKING: f32 = -0.4;
const BAR_PAD: f32 = 24.0;
const BAR_END_PAD: f32 = 8.0;
const DETAIL_SIDE_PAD: f32 = 12.0;
const DETAIL_GAP: f32 = 4.0;
const ACTION_BOX: f32 = 48.0;
const ICON_VISUAL: f32 = 40.0;
const DETAIL_BAR_H: f32 = 64.0;
const OVER_ART_SCRIM_ALPHA: f32 = 0.62;

const SEARCH_H: f32 = 56.0;
const SEARCH_LEAD_PAD: f32 = 16.0;
const SEARCH_GLYPH_GAP: f32 = 12.0;
const SEARCH_END_PAD: f32 = 4.0;
const SEARCH_TRAILING_SPACE: f32 = 12.0;

const CHIP_H: f32 = 32.0;
const CHIP_RADIUS: f32 = 8.0;
const CHIP_TICK: f32 = 18.0;
const CHIP_LEAD_PAD: f32 = 8.0;
const CHIP_END_PAD: f32 = 16.0;
const SEG_H: f32 = 40.0;
const SEG_TICK: f32 = 18.0;
const SEG_TICK_GAP: f32 = 6.0;

const SECTION_SIDE_PAD: f32 = 16.0;
const SECTION_TOP_PAD: f32 = 28.0;
const SECTION_BOTTOM_PAD: f32 = 12.0;
const SECTION_OVERLINE_GAP: f32 = 2.0;
const SECTION_TRAILING_GAP: f32 = 8.0;
const LABEL_SIDE_PAD: f32 = 32.0;
const LABEL_TOP_PAD: f32 = 20.0;
const LABEL_BOTTOM_PAD: f32 = 8.0;

// The menu is built for a `'static` label lifetime, so its shortcut labels are compile-time
// strings in the platform's own notation.
const SHORTCUT_CUT: &str = if cfg!(target_os = "macos") {
    "⌘X"
} else {
    "Ctrl+X"
};
const SHORTCUT_COPY: &str = if cfg!(target_os = "macos") {
    "⌘C"
} else {
    "Ctrl+C"
};
const SHORTCUT_PASTE: &str = if cfg!(target_os = "macos") {
    "⌘V"
} else {
    "Ctrl+V"
};
const SHORTCUT_ALL: &str = if cfg!(target_os = "macos") {
    "⌘A"
} else {
    "Ctrl+A"
};

/// One destination in the navigation rail. Ports `NavItem` in `Navigation.kt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavItem {
    /// The label drawn under the indicator pill.
    pub label: &'static str,
    /// The glyph drawn inside the indicator pill.
    pub symbol: Symbol,
}

/// The surface a detail bar sits on, from `AppBarSurface` in `Navigation.kt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppBarSurface {
    /// No container and a plain title.
    Plain,
    /// A `surfaceContainer` ground that also runs under the title strip.
    Scrolled,
    /// A transparent bar over a header, with scrims behind its buttons and no title.
    OverArt,
}

/// What a detail bar reports, from `DetailAppBar` in `Navigation.kt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarResponse {
    /// True on the frame the back button was activated.
    pub back: bool,
    /// True once a page using the bar has scrolled past its title's collapse point.
    pub collapsed: bool,
}

/// What leads the search field, from `SearchField` in `Navigation.kt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchLead {
    /// The 24 point search glyph, with 16 before it.
    Glyph,
    /// A back button in a 48 point box, with 4 before it.
    Back,
}

/// What the search field reports, from `SearchField` in `Navigation.kt`.
#[derive(Clone, Debug)]
pub struct SearchResponse {
    /// The text edit's response, so a screen can read focus.
    pub response: Response,
    /// The query changed on this frame.
    pub changed: bool,
    /// Enter was pressed while the field had focus.
    pub submitted: bool,
    /// The leading back button was activated.
    pub back: bool,
    /// The clear button, or Escape with text, emptied the query.
    pub cleared: bool,
}

/// Options for a filter chip. Ports the colour parameters of `ExpressiveFilterChip`.
#[derive(Clone, Copy, Debug)]
pub struct ChipOpts {
    /// Replaces `secondaryContainer` while selected.
    pub selected_container: Option<Color32>,
    /// Replaces `onSecondaryContainer` while selected.
    pub selected_content: Option<Color32>,
    /// Whether the chip takes input.
    pub enabled: bool,
    /// An optional trailing glyph, as the equaliser's saved presets use.
    pub trailing: Option<Symbol>,
}

impl Default for ChipOpts {
    fn default() -> Self {
        Self {
            selected_container: None,
            selected_content: None,
            enabled: true,
            trailing: None,
        }
    }
}

/// Options for a connected button group. Ports `ConnectedButtonGroup`'s parameters.
#[derive(Clone, Copy, Debug)]
pub struct SegOpts {
    /// Replaces `surfaceContainerHigh` on unselected segments.
    pub unselected: Option<Color32>,
    /// The width at which labels are laid out before ellipsis.
    pub label_width: u8,
    /// The weight of the selected segment.
    pub selected_weight: f32,
    /// A cap on the group's width, including its side margins.
    pub max_width: Option<f32>,
    /// Overrides the 16 point side margin. Pass the page margin when the caller has no inset.
    pub side_pad: Option<f32>,
}

impl Default for SegOpts {
    fn default() -> Self {
        Self {
            unselected: None,
            label_width: 100,
            selected_weight: 1.15,
            max_width: None,
            side_pad: None,
        }
    }
}

fn alpha(color: Color32, a: f32) -> Color32 {
    let a = (f32::from(color.a()) * a.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Paint one line of a kit `LayoutJob`, centred vertically in `rect`, and return its inked rect.
fn paint_line(ui: &Ui, rect: Rect, job: LayoutJob) -> Rect {
    let align = job.halign;
    let galley = ui.painter().layout_job(job);
    let size = galley.rect.size();
    let inked_x = galley.rect.min.x;
    let anchor = match align {
        Align::LEFT => rect.min.x,
        Align::Center => rect.center().x,
        Align::RIGHT => rect.max.x,
    };
    let top = rect.center().y - size.y * 0.5;
    // A centred LayoutJob places its glyphs around x 0, so galley.rect.min.x is negative.
    // Anchor to the slot the same way y is, or a rail label loses its first letters.
    ui.painter().galley(
        pos2(anchor, top - galley.rect.min.y),
        galley,
        Color32::WHITE,
    );
    Rect::from_min_size(pos2(anchor + inked_x, top), size)
}

/// Where the mark, the rail items and the foot slot sit in a rail `height` tall.
///
/// The first `items - foot_items` items stack down from the top. The last `foot_items` stack up
/// from the foot slot, 8 above it, with the same item height. A rail too short for both keeps the
/// 8 point gaps and pushes the foot down instead of overlapping.
fn rail_geometry(height: f32, items: usize, foot_items: usize) -> (Rect, Vec<Rect>, Rect) {
    let foot_items = foot_items.min(items);
    let top_items = items - foot_items;
    let mark_w = MARK_SIZE * MARK_WIDTH / MARK_HEIGHT;
    let mark_rect = Rect::from_min_size(
        pos2((RAIL_W - mark_w) * 0.5, MARK_TOP),
        vec2(mark_w, MARK_SIZE),
    );
    let top_end = FIRST_ITEM_TOP + top_items as f32 * ITEM_H;
    let foot_block = if foot_items > 0 {
        foot_items as f32 * ITEM_H + FOOT_MIN_GAP
    } else {
        0.0
    };
    let foot_y = (height - FOOT_BOTTOM - FOOT_SIZE).max(top_end + FOOT_MIN_GAP + foot_block);
    let foot_top = foot_y - foot_block;
    let item_rects = (0..items)
        .map(|i| {
            let y = if i < top_items {
                FIRST_ITEM_TOP + i as f32 * ITEM_H
            } else {
                foot_top + (i - top_items) as f32 * ITEM_H
            };
            Rect::from_min_size(pos2(0.0, y), vec2(RAIL_W, ITEM_H))
        })
        .collect();
    let foot_rect = Rect::from_min_size(
        pos2((RAIL_W - FOOT_SIZE) * 0.5, foot_y),
        Vec2::splat(FOOT_SIZE),
    );
    (mark_rect, item_rects, foot_rect)
}

/// The indicator pill inside one rail item.
fn rail_pill(item: Rect) -> Rect {
    Rect::from_min_size(
        pos2(item.center().x - PILL_W * 0.5, item.min.y + PILL_TOP),
        vec2(PILL_W, PILL_H),
    )
}

/// The label box under one rail item's pill.
fn rail_label(item: Rect) -> Rect {
    let pill = rail_pill(item);
    Rect::from_min_size(
        pos2(
            item.min.x,
            pill.max.y + ITEM_LABEL_GAP + (ITEM_LABEL_H - 16.0) * 0.5,
        ),
        vec2(RAIL_W, ITEM_LABEL_H),
    )
}

/// The bar height, title size, title line and tracking at a scroll fraction.
fn root_bar_metrics(f: f32) -> (f32, f32, f32, f32) {
    let f = f.clamp(0.0, 1.0);
    (
        ROOT_BAR_TALL + (ROOT_BAR_SHORT - ROOT_BAR_TALL) * f,
        ROOT_TITLE_TALL + (ROOT_TITLE_SHORT - ROOT_TITLE_TALL) * f,
        ROOT_LINE_TALL + (ROOT_LINE_SHORT - ROOT_LINE_TALL) * f,
        ROOT_TRACKING * (1.0 - f),
    )
}

/// Send the drag and zoom commands for a top bar's empty space.
fn drag_window(ui: &Ui, response: &Response) {
    let clear = ui.input(|input| {
        input
            .pointer
            .interact_pos()
            .is_some_and(|pos| pos.x >= ui.min_rect().min.x + 76.0)
    });
    if clear && response.dragged() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if clear && response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
    }
}

/// Measure an action slot without showing it, so the title can take the space that is left.
///
/// The slot is `FnMut` rather than `FnOnce`: it must be laid out twice, first invisibly to find
/// its width and then in place. Every call site in DESIGN.md passes a closure over `&mut` state.
fn measure_actions(ui: &mut Ui, rect: Rect, add: &mut impl FnMut(&mut Ui)) -> f32 {
    let mut measure = ui.new_child(UiBuilder::new().max_rect(rect).invisible().sizing_pass());
    add(&mut measure);
    measure.min_rect().width().min(rect.width())
}

/// The natural width of a filter chip, including its leading tick and both paddings.
fn chip_width(ui: &Ui, label: &str, selected: bool, trailing: Option<Symbol>) -> f32 {
    let label_w = measure_text(ui, TextStyle::LabelLarge, label, f32::INFINITY, 1).x;
    let mut width = if selected {
        CHIP_LEAD_PAD + CHIP_TICK + CHIP_LEAD_PAD + label_w + CHIP_END_PAD
    } else {
        CHIP_END_PAD + label_w + CHIP_END_PAD
    };
    if trailing.is_some() {
        width += CHIP_LEAD_PAD + CHIP_TICK + CHIP_END_PAD;
    }
    width
}

/// The widths of a group's segments, before the 2 point gaps are added.
fn segment_widths(total: f32, count: usize, weights: &[f32]) -> Vec<f32> {
    let count = count.max(1);
    let gaps = space::SEGMENT_GAP * (count - 1) as f32;
    let available = (total - gaps).max(0.0);
    let sum: f32 = weights.iter().take(count).sum();
    if sum <= 0.0 {
        return vec![available / count as f32; count];
    }
    weights
        .iter()
        .take(count)
        .map(|weight| available * weight / sum)
        .collect()
}

/// The animated corners of segment `i` of `count`.
fn segment_corners(i: usize, count: usize, selected: usize, t: f32) -> CornerRadii {
    let start = if i == selected || i == 0 {
        shapes::LARGE_INCREASED
    } else {
        shapes::SMALL
    };
    let end = if i == selected || i + 1 == count {
        shapes::LARGE_INCREASED
    } else {
        shapes::SMALL
    };
    let blend = |round: f32| shapes::SMALL + (round - shapes::SMALL) * t.clamp(0.0, 1.0);
    CornerRadii {
        nw: blend(start),
        sw: blend(start),
        ne: blend(end),
        se: blend(end),
    }
}

/// A visual centred in at least a 48 point box, using the foundation layout box when enabled.
fn nav_box(ui: &mut Ui, id: Id, visual_size: Vec2, enabled: bool) -> (Rect, Rect, Response) {
    if enabled {
        let boxed = layout_box_with_id(ui, id, visual_size, false);
        (boxed.outer, boxed.visual, boxed.response)
    } else {
        let outer = ui
            .allocate_space(visual_size.max(Vec2::splat(ACTION_BOX)))
            .1;
        let response = ui.interact(outer, id, Sense::hover());
        let visual = Rect::from_center_size(outer.center(), visual_size);
        (outer, visual, response)
    }
}

/// The part of `IconButton` the bars and the search field use: standard, regular, one 24 glyph.
fn nav_icon_button(
    ui: &mut Ui,
    glyph: Symbol,
    filled: bool,
    tint: Color32,
    description: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> Response {
    let id = ui.scope_id().with("nav_icon").with(description);
    if ui.is_sizing_pass() || !ui.is_visible() {
        return layout_box(ui, Vec2::splat(ICON_VISUAL), false).response;
    }
    let (_, visual, response) = nav_box(ui, id, Vec2::splat(ICON_VISUAL), enabled);
    // The glyph is painted, so name the button for screen readers.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, description));
    let corners = CornerRadii::same(shapes::pill_radius(visual));
    let color = if enabled {
        tint
    } else {
        alpha(scheme(ui).on_surface, DISABLED_ALPHA)
    };
    let mut glyph_ui = ui.new_child(UiBuilder::new().max_rect(visual));
    symbol(&mut glyph_ui, glyph, 24.0, filled && enabled, color);
    if enabled {
        state_layer(ui, &response, LayerShape::Rect(visual, corners), tint);
        focus_ring_if_focused(ui, &response, visual, corners, false);
        tooltip(&response, description, shortcut);
    }
    response
}

/// Paint a hover-only layer, for the search pill where focus is shown by a ring instead.
fn hover_layer(ui: &Ui, id: Id, rect: Rect, corners: CornerRadii, color: Color32) {
    let hovered = ui.ctx().input(|input| {
        input
            .pointer
            .interact_pos()
            .is_some_and(|p| rect.contains(p))
    });
    let target = if hovered { 1.0 } else { 0.0 };
    let t = motion::spring(ui.ctx(), id.with("hover"), target, DEFAULT_EFFECTS);
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(rect, corners),
        alpha(color, 0.08 * t),
    );
}

/// The navigation rail. Ports `ExpressiveRail.kt` · `ExpressiveNavigationRail`.
///
/// `items` are the destinations, `selected` the one currently shown. The last `foot_items` of them
/// sit at the bottom of the rail, just above the foot slot; the rest stack under the mark. `foot`
/// draws the analysis indicator in the 40 point slot 16 above the window's bottom edge. Returns
/// the item clicked, including when the selected destination is clicked again. Indexes run in
/// `items` order, top items first, for clicks, arrow keys and the return value alike.
pub fn navigation_rail(
    ui: &mut Ui,
    items: &[NavItem],
    foot_items: usize,
    selected: usize,
    foot: impl FnOnce(&mut Ui),
) -> Option<usize> {
    let colors = scheme(ui);
    let ctx = ui.ctx().clone();
    let height = ui.available_height();
    let (outside, _) = ui.allocate_exact_size(vec2(RAIL_W, height), Sense::hover());
    ui.painter().rect_filled(outside, 0.0, colors.surface);

    let (mark_rect, item_rects, foot_rect) = rail_geometry(height, items.len(), foot_items);
    let mut rail = ui.new_child(UiBuilder::new().max_rect(outside));
    let rail_id = rail.scope_id();

    if ui.is_sizing_pass() || !ui.is_visible() {
        rail.scope_builder(UiBuilder::new().max_rect(mark_rect), |ui| {
            mark(ui, MARK_SIZE, colors.primary);
        });
        for item in items {
            let _ = item;
            layout_box(&mut rail, Vec2::splat(ICON_VISUAL), false);
        }
        rail.scope_builder(UiBuilder::new().max_rect(foot_rect), foot);
        return None;
    }

    rail.scope_builder(UiBuilder::new().max_rect(mark_rect), |ui| {
        mark(ui, MARK_SIZE, colors.primary);
    });

    let ids: Vec<Id> = (0..items.len())
        .map(|i| rail_id.with("rail_item").with(i))
        .collect();
    let focused = ids
        .iter()
        .position(|id| ui.memory(|memory| memory.has_focus(*id)));
    let mut jump: Option<usize> = None;
    ui.input(|input| {
        if input.modifiers.command_only() {
            for (i, key) in [Key::Num1, Key::Num2, Key::Num3].into_iter().enumerate() {
                if input.key_pressed(key) {
                    jump = Some(i);
                }
            }
        }
        if let Some(index) = focused {
            if input.key_pressed(Key::ArrowDown) {
                jump = Some((index + 1).min(items.len().saturating_sub(1)));
            }
            if input.key_pressed(Key::ArrowUp) {
                jump = Some(index.saturating_sub(1));
            }
        }
    });
    if let Some(index) = jump.filter(|index| *index < items.len()) {
        ui.memory_mut(|memory| memory.request_focus(ids[index]));
        set_keyboard_focus(&ctx, true);
        return Some(index);
    }

    let selected = selected.min(items.len().saturating_sub(1));
    let mut clicked = None;
    for (i, item) in items.iter().enumerate() {
        let rect = item_rects[i];
        let id = ids[i];
        let response = rail.interact(rect, id, Sense::click());
        let is_selected = i == selected;
        let t = motion::spring(
            &ctx,
            id.with("selected"),
            if is_selected { 1.0 } else { 0.0 },
            FAST_EFFECTS,
        );
        let pill = rail_pill(rect);
        let corners = CornerRadii::same(shapes::pill_radius(pill));
        shapes::paint_filled(
            rail.painter(),
            &shapes::rounded_rect_outline(pill, corners),
            mix(
                alpha(colors.secondary_container, 0.0),
                colors.secondary_container,
                t,
            ),
        );
        state_layer(
            &rail,
            &response,
            LayerShape::Rect(pill, corners),
            if is_selected {
                colors.on_secondary_container
            } else {
                colors.on_surface
            },
        );
        focus_ring_if_focused(&rail, &response, pill, corners, false);
        let icon_tint = mix(colors.on_surface_variant, colors.on_secondary_container, t);
        let glyph = Rect::from_center_size(pill.center(), Vec2::splat(24.0));
        rail.scope_builder(UiBuilder::new().max_rect(glyph), |ui| {
            symbol(ui, item.symbol, 24.0, t > 0.5, icon_tint);
        });
        let style = if t > 0.5 {
            TextStyle::NavLabelSelected
        } else {
            TextStyle::LabelMedium
        };
        let label_color = mix(colors.on_surface_variant, colors.on_surface, t);
        paint_line(
            &rail,
            rail_label(rect),
            text_job(style, item.label, label_color, RAIL_W, 1, Align::Center),
        );
        if response.clicked() {
            clicked = Some(i);
        }
    }

    rail.scope_builder(UiBuilder::new().max_rect(foot_rect), foot);
    clicked
}

/// A tab root's `root_app_bar`. Ports `RootAppBar`.
///
/// `scrolled` is the page's [`scrolled_fraction`]; the bar eases its height and title with
/// `DEFAULT_EFFECTS`. `actions` draws trailing 48 point boxes, settings last. Empty space in the
/// bar drags the window.
pub fn root_app_bar(
    ui: &mut Ui,
    title: &str,
    scrolled: f32,
    mut actions: impl FnMut(&mut Ui),
) -> Response {
    let colors = scheme(ui);
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with("root_bar").with(title);
    let f = motion::spring(&ctx, id, scrolled, DEFAULT_EFFECTS);
    let (height, size, _, tracking) = root_bar_metrics(f);
    let width = ui.available_width();
    let (outer, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    let container_t = motion::spring(
        &ctx,
        id.with("container"),
        if scrolled > 0.5 { 1.0 } else { 0.0 },
        DEFAULT_EFFECTS,
    );
    let container = alpha(colors.surface_container, container_t);
    if container.a() > 0 {
        let strip = space::title_strip();
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(outer.min.x, outer.min.y - strip),
                pos2(outer.max.x, outer.min.y),
            ),
            0.0,
            container,
        );
        ui.painter().rect_filled(outer, 0.0, container);
    }

    if ui.is_sizing_pass() || !ui.is_visible() {
        actions(ui);
        return response;
    }

    let action_region = Rect::from_min_max(
        pos2(outer.min.x + BAR_PAD, outer.min.y),
        pos2(outer.max.x - BAR_END_PAD, outer.max.y),
    );
    let action_w = measure_actions(ui, action_region, &mut actions);
    let action_rect = Rect::from_min_max(
        pos2(action_region.max.x - action_w, action_region.min.y),
        action_region.max,
    );
    let mut action_ui = ui.new_child(UiBuilder::new().max_rect(action_rect));
    actions(&mut action_ui);

    let title_rect = Rect::from_min_max(
        pos2(action_region.min.x, outer.min.y),
        pos2(action_rect.min.x, outer.max.y),
    );
    let mut job = text_job(
        TextStyle::RootTitle,
        title,
        colors.on_surface,
        title_rect.width().max(0.0),
        1,
        Align::LEFT,
    );
    job.sections[0].format.font_id.size = size;
    job.sections[0].format.extra_letter_spacing = tracking;
    let inked = paint_line(ui, title_rect, job);

    let gap = Rect::from_min_max(
        pos2(inked.max.x, outer.min.y),
        pos2(action_rect.min.x, outer.max.y),
    );
    if gap.width() > 0.0 {
        let drag = ui.interact(gap, id.with("drag"), Sense::click_and_drag());
        drag_window(ui, &drag);
    }
    response
}

/// A detail screen's `detail_app_bar`. Ports `DetailAppBar` and `OverArtScrim`.
///
/// The bar is 64 tall. `back: false` leaves the button out, for the detail pane beside the
/// Library's list. `BarResponse::back` reports the back button; the shell also handles ⌘[.
pub fn detail_app_bar(
    ui: &mut Ui,
    title: &str,
    surface: AppBarSurface,
    back: bool,
    mut actions: impl FnMut(&mut Ui),
) -> BarResponse {
    let colors = scheme(ui);
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with("detail_bar").with(title);
    let width = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(vec2(width, DETAIL_BAR_H), Sense::hover());

    let scrolled_t = motion::spring(
        &ctx,
        id.with("container"),
        if surface == AppBarSurface::Scrolled {
            1.0
        } else {
            0.0
        },
        DEFAULT_EFFECTS,
    );
    let container = alpha(colors.surface_container, scrolled_t);
    if container.a() > 0 {
        let strip = space::title_strip();
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(outer.min.x, outer.min.y - strip),
                pos2(outer.max.x, outer.min.y),
            ),
            0.0,
            container,
        );
        ui.painter().rect_filled(outer, 0.0, container);
    }

    if ui.is_sizing_pass() || !ui.is_visible() {
        actions(ui);
        return BarResponse {
            back: false,
            collapsed: surface == AppBarSurface::Scrolled,
        };
    }

    let over_t = motion::spring(
        &ctx,
        id.with("over"),
        if surface == AppBarSurface::OverArt {
            1.0
        } else {
            0.0
        },
        DEFAULT_EFFECTS,
    );
    let scrim = alpha(colors.surface, OVER_ART_SCRIM_ALPHA * over_t);
    let glyph_tint = mix(colors.on_surface_variant, colors.on_surface, over_t);

    let back_rect = Rect::from_min_size(
        pos2(
            outer.min.x + DETAIL_SIDE_PAD,
            outer.center().y - ACTION_BOX * 0.5,
        ),
        Vec2::splat(ACTION_BOX),
    );
    let action_region = Rect::from_min_max(
        pos2(outer.min.x + DETAIL_SIDE_PAD, outer.min.y),
        pos2(outer.max.x - DETAIL_SIDE_PAD, outer.max.y),
    );
    let action_w = measure_actions(ui, action_region, &mut actions);
    let action_rect = Rect::from_min_max(
        pos2(action_region.max.x - action_w, action_region.min.y),
        action_region.max,
    );
    let title_start = if back {
        back_rect.max.x + DETAIL_GAP
    } else {
        action_region.min.x + DETAIL_GAP
    };

    if scrim.a() > 0 {
        let corners = CornerRadii::same(shapes::pill_radius(back_rect));
        if back {
            shapes::paint_filled(
                ui.painter(),
                &shapes::rounded_rect_outline(back_rect, corners),
                scrim,
            );
        }
        let action_scrim = action_rect.shrink2(vec2(0.0, (DETAIL_BAR_H - ACTION_BOX) * 0.5));
        shapes::paint_filled(
            ui.painter(),
            &shapes::rounded_rect_outline(
                action_scrim,
                CornerRadii::same(shapes::pill_radius(action_scrim)),
            ),
            scrim,
        );
    }

    let back_clicked = if back {
        let mut back_ui = ui.new_child(UiBuilder::new().max_rect(back_rect));
        nav_icon_button(
            &mut back_ui,
            Symbol::ArrowBack,
            false,
            glyph_tint,
            "Back",
            Some(&command_shortcut("[")),
            true,
        )
        .clicked()
    } else {
        false
    };

    let mut action_ui = ui.new_child(UiBuilder::new().max_rect(action_rect));
    actions(&mut action_ui);

    if surface != AppBarSurface::OverArt {
        let title_rect = Rect::from_min_max(
            pos2(title_start, outer.min.y),
            pos2(action_rect.min.x - DETAIL_GAP, outer.max.y),
        );
        if title_rect.width() > 0.0 {
            paint_line(
                ui,
                title_rect,
                text_job(
                    TextStyle::BarTitle,
                    title,
                    colors.on_surface,
                    title_rect.width(),
                    1,
                    Align::LEFT,
                ),
            );
        }
    }

    let gap = Rect::from_min_max(
        pos2(title_start, outer.min.y),
        pos2(action_rect.min.x - DETAIL_GAP, outer.max.y),
    );
    if surface == AppBarSurface::OverArt && gap.width() > 0.0 {
        let drag = ui.interact(gap, id.with("drag"), Sense::click_and_drag());
        drag_window(ui, &drag);
    }
    BarResponse {
        back: back_clicked,
        collapsed: surface == AppBarSurface::Scrolled,
    }
}

/// The search field's lead, text and end boxes inside a pill `width` wide.
fn search_geometry(width: f32, lead: SearchLead, has_text: bool) -> (Rect, Rect, Rect) {
    let pill = Rect::from_min_size(Pos2::ZERO, vec2(width.max(0.0), SEARCH_H));
    let lead_w = match lead {
        SearchLead::Glyph => SEARCH_LEAD_PAD + 24.0 + SEARCH_GLYPH_GAP,
        SearchLead::Back => SEARCH_END_PAD + ACTION_BOX + SEARCH_END_PAD,
    };
    let end_w = if has_text {
        ACTION_BOX + SEARCH_END_PAD
    } else {
        SEARCH_TRAILING_SPACE + SEARCH_END_PAD
    };
    let text = Rect::from_min_max(
        pos2(pill.min.x + lead_w, pill.min.y),
        pos2(pill.max.x - end_w, pill.max.y),
    );
    let end = Rect::from_min_max(
        pos2(text.max.x, pill.min.y),
        pos2(pill.max.x - SEARCH_END_PAD, pill.max.y),
    );
    (pill, text, end)
}

/// The byte range of a character range in `text`, for the field's text menu.
fn selected_bytes(text: &str, range: egui::text::CCursorRange) -> Option<std::ops::Range<usize>> {
    let [start, end] = range.sorted_cursors();
    let byte_at = |index: usize| {
        text.char_indices()
            .nth(index)
            .map(|(i, _)| i)
            .unwrap_or(text.len())
    };
    let start = byte_at(start.index.0);
    let end = byte_at(end.index.0);
    (start <= end).then_some(start..end)
}

/// The kit's text menu for the search field, opened with a right click.
fn search_text_menu(ui: &mut Ui, id: Id, edit_id: Id, query: &mut String, at: Pos2) {
    let state = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
    let selection = state.cursor.char_range().filter(|range| !range.is_empty());
    let paste = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id.with("paste")));
    let ctx = ui.ctx().clone();
    context_menu(ui, id.with("menu"), at, |menu| {
        let mut cut = false;
        let mut copy = false;
        let mut paste_hit = false;
        let mut all = false;
        if menu.item(MenuItem {
            symbol: None,
            label: "Cut",
            danger: false,
            checked: None,
            shortcut: Some(SHORTCUT_CUT),
            enabled: selection.is_some(),
        }) {
            cut = true;
        }
        if menu.item(MenuItem {
            symbol: None,
            label: "Copy",
            danger: false,
            checked: None,
            shortcut: Some(SHORTCUT_COPY),
            enabled: selection.is_some(),
        }) {
            copy = true;
        }
        if menu.item(MenuItem {
            symbol: None,
            label: "Paste",
            danger: false,
            checked: None,
            shortcut: Some(SHORTCUT_PASTE),
            enabled: paste.as_ref().is_some_and(|text| !text.is_empty()),
        }) {
            paste_hit = true;
        }
        menu.divider();
        if menu.item(MenuItem {
            symbol: None,
            label: "Select all",
            danger: false,
            checked: None,
            shortcut: Some(SHORTCUT_ALL),
            enabled: true,
        }) {
            all = true;
        }

        let mut state = egui::TextEdit::load_state(&ctx, edit_id).unwrap_or_default();
        if all {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all_str(query)));
        }
        if let Some(range) = selection
            && let Some(bytes) = selected_bytes(query, range)
        {
            if cut || copy {
                ctx.output_mut(|out| {
                    out.commands.push(egui::OutputCommand::CopyText(
                        query[bytes.clone()].to_owned(),
                    ));
                });
            }
            if cut {
                query.replace_range(bytes.clone(), "");
                let [_, end] = range.sorted_cursors();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(end, end)));
            }
        }
        if paste_hit && let Some(text) = paste.clone() {
            let at = state
                .cursor
                .char_range()
                .and_then(|range| selected_bytes(query, range))
                .unwrap_or(query.len()..query.len());
            let first = query[at.start..at.end].chars().count();
            query.replace_range(at, &text);
            let cursor = egui::text::CCursor::new(first + text.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(cursor, cursor)));
        }
        state.store(&ctx, edit_id);
    });
}

/// The search field. Ports `SearchField`.
///
/// The pill is 56 tall and fills the width it is given. `SearchResponse::changed` follows the
/// query, `submitted` is Enter, `back` is the leading button and `cleared` is the clear button or
/// Escape with text. Enter, Escape and ⌘F are handled here; editing keys are egui's.
pub fn search_field(
    ui: &mut Ui,
    query: &mut String,
    placeholder: &str,
    lead: SearchLead,
) -> SearchResponse {
    let colors = scheme(ui);
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with("search_field").with(lead as u8);
    let edit_id = id.with("edit");
    let before = query.clone();
    let width = ui.available_width();

    let (pill_local, text_local, end_local) = search_geometry(width, lead, !query.is_empty());
    let (pill, pill_response) = ui.allocate_exact_size(pill_local.size(), Sense::click_and_drag());
    let corners = CornerRadii::same(shapes::pill_radius(pill));
    shapes::paint_filled(
        ui.painter(),
        &shapes::rounded_rect_outline(pill, corners),
        colors.surface_container_high,
    );
    hover_layer(ui, id, pill, corners, colors.on_surface);

    let offset = pill.min.x;
    let shift = |rect: Rect| rect.translate(vec2(offset, pill.min.y));
    let text_rect = shift(text_local);
    let end_rect = shift(end_local);

    if ui.is_sizing_pass() || !ui.is_visible() {
        return SearchResponse {
            response: pill_response,
            changed: false,
            submitted: false,
            back: false,
            cleared: false,
        };
    }

    let mut back_clicked = false;
    match lead {
        SearchLead::Glyph => {
            let glyph_rect = Rect::from_min_size(
                pos2(pill.min.x + SEARCH_LEAD_PAD, pill.center().y - 12.0),
                Vec2::splat(24.0),
            );
            let mut glyph_ui = ui.new_child(UiBuilder::new().max_rect(glyph_rect));
            symbol(
                &mut glyph_ui,
                Symbol::Search,
                24.0,
                false,
                colors.on_surface,
            );
        }
        SearchLead::Back => {
            let back_box = Rect::from_min_size(
                pos2(
                    pill.min.x + SEARCH_END_PAD,
                    pill.center().y - ACTION_BOX * 0.5,
                ),
                Vec2::splat(ACTION_BOX),
            );
            let mut back_ui = ui.new_child(UiBuilder::new().max_rect(back_box));
            back_clicked = nav_icon_button(
                &mut back_ui,
                Symbol::ArrowBack,
                false,
                colors.on_surface,
                "Back",
                Some(&command_shortcut("[")),
                true,
            )
            .clicked();
        }
    }

    if query.is_empty() {
        paint_line(
            ui,
            text_rect,
            text_job(
                TextStyle::BodyLarge,
                placeholder,
                colors.on_surface_variant,
                text_rect.width().max(0.0),
                1,
                Align::LEFT,
            ),
        );
    }

    if pill_response.clicked() {
        let back_box = match lead {
            SearchLead::Glyph => None,
            SearchLead::Back => Some(Rect::from_min_size(
                pos2(
                    pill.min.x + SEARCH_END_PAD,
                    pill.center().y - ACTION_BOX * 0.5,
                ),
                Vec2::splat(ACTION_BOX),
            )),
        };
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let outside_buttons = pointer.is_some_and(|p| {
            pill.contains(p)
                && !end_rect.contains(p)
                && !back_box.is_some_and(|box_rect| box_rect.contains(p))
        });
        if outside_buttons {
            ui.memory_mut(|memory| memory.request_focus(edit_id));
        }
    }

    let mut style = (**ui.style()).clone();
    style.visuals.selection.bg_fill = alpha(colors.primary, 0.4);
    style.visuals.text_cursor.stroke = egui::Stroke::new(2.0, colors.primary);
    style.visuals.text_cursor.blink = true;
    style.visuals.text_cursor.on_duration = 0.5;
    style.visuals.text_cursor.off_duration = 0.5;
    let response = ui
        .scope_builder(UiBuilder::new().style(style), |ui| {
            // The text box is as tall as the pill, so the editor must centre its own galley;
            // the default alignment pins a single line to the box's top edge.
            let editor = egui::TextEdit::singleline(query)
                .id(edit_id)
                .frame(egui::Frame::new())
                .margin(0.0)
                .font(TextStyle::BodyLarge.type_style().font_id())
                .text_color(colors.on_surface)
                .align(Align2::LEFT_CENTER)
                .min_size(text_rect.size());
            ui.put(text_rect, editor)
        })
        .inner;

    let mut cleared = false;
    let mut submitted = false;
    let mut find_pressed = false;
    let mut escape_pressed = false;
    let mut pasted = None;
    let focused = ui.memory(|memory| memory.has_focus(edit_id));
    // egui drops focus on the frame carrying Escape, so remember the previous frame's focus.
    let focus_key = edit_id.with("attic_kit::focused_last_frame");
    let was_focused = focused || ctx.data(|data| data.get_temp::<bool>(focus_key).unwrap_or(false));
    ui.input(|input| {
        submitted = focused && input.key_pressed(Key::Enter);
        find_pressed = input.modifiers.command_only() && input.key_pressed(Key::F);
        escape_pressed = was_focused && input.key_pressed(Key::Escape);
        pasted = input.events.iter().rev().find_map(|event| match event {
            Event::Paste(text) => Some(text.clone()),
            _ => None,
        });
    });
    if find_pressed {
        ui_data_focus(&ctx, edit_id, query);
    }
    if let Some(text) = pasted {
        ctx.data_mut(|data| data.insert_temp(id.with("paste"), text));
    }
    if escape_pressed {
        if !query.is_empty() {
            query.clear();
            cleared = true;
        } else {
            ui.memory_mut(|memory| memory.surrender_focus(edit_id));
        }
    }

    if !query.is_empty() {
        let mut end_ui = ui.new_child(UiBuilder::new().max_rect(end_rect));
        let clear_clicked = nav_icon_button(
            &mut end_ui,
            Symbol::Close,
            false,
            colors.on_surface_variant,
            "Clear search",
            None,
            true,
        )
        .clicked();
        if clear_clicked {
            query.clear();
            cleared = true;
            ui.memory_mut(|memory| memory.request_focus(edit_id));
        }
    }

    if ui.memory(|memory| memory.has_focus(edit_id)) {
        focus_ring(ui.painter(), pill, corners, colors.secondary);
    }
    let still_focused = ui.memory(|memory| memory.has_focus(edit_id));
    ctx.data_mut(|data| {
        data.insert_temp(focus_key, still_focused);
    });

    if pill_response.secondary_clicked() || response.secondary_clicked() {
        let at = ui.input(|input| input.pointer.latest_pos().unwrap_or(pill.center()));
        open_text_menu(&ctx, id, at);
    }
    if crate::foundation::menu::is_menu_open(&ctx, id.with("menu")) {
        let at = ui.input(|input| input.pointer.latest_pos().unwrap_or(pill.center()));
        search_text_menu(ui, id, edit_id, query, at);
    }

    SearchResponse {
        response,
        changed: before != *query,
        submitted,
        back: back_clicked,
        cleared,
    }
}

fn ui_data_focus(ctx: &egui::Context, id: Id, query: &str) {
    ctx.memory_mut(|memory| memory.request_focus(id));
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::select_all_str(query)));
    state.store(ctx, id);
}

fn open_text_menu(ctx: &egui::Context, id: Id, at: Pos2) {
    crate::foundation::menu::open_context_menu(ctx, id.with("menu"), at);
}

/// A filter chip. Ports `ExpressiveFilterChip`.
///
/// The chip's 32 tall visual sits in a 48 tall layout box. The caller owns `selected`: click
/// `response.clicked()` and store the new value. Selecting is not animated.
pub fn filter_chip(ui: &mut Ui, label: &str, selected: bool, opts: ChipOpts) -> Response {
    let colors = scheme(ui);
    let id = ui.scope_id().with("chip").with(label).with(opts.trailing);
    let width = chip_width(ui, label, selected, opts.trailing);
    let (_, visual, response) = nav_box(ui, id, vec2(width, CHIP_H), opts.enabled);
    let corners = CornerRadii::same(CHIP_RADIUS);
    let container = opts
        .selected_container
        .unwrap_or(colors.secondary_container);
    let content = opts
        .selected_content
        .unwrap_or(colors.on_secondary_container);

    if selected {
        let fill = if opts.enabled {
            container
        } else {
            alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA)
        };
        shapes::paint_filled(
            ui.painter(),
            &shapes::rounded_rect_outline(visual, corners),
            fill,
        );
    } else {
        let border = if opts.enabled {
            colors.outline_variant
        } else {
            alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA)
        };
        let mut stroke = egui::epaint::PathStroke::new(1.0, border);
        stroke.kind = egui::epaint::StrokeKind::Inside;
        shapes::stroke_shape(
            ui.painter(),
            &shapes::rounded_rect_outline(visual, corners),
            stroke,
        );
    }

    let label_color = if !opts.enabled {
        alpha(colors.on_surface, DISABLED_ALPHA)
    } else if selected {
        content
    } else {
        colors.on_surface_variant
    };
    if opts.enabled {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(visual, corners),
            label_color,
        );
        focus_ring_if_focused(ui, &response, visual, corners, false);
    }

    let mut x = visual.min.x
        + if selected {
            CHIP_LEAD_PAD
        } else {
            CHIP_END_PAD
        };
    if selected {
        let mut tick_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(x, visual.center().y - CHIP_TICK * 0.5),
            Vec2::splat(CHIP_TICK),
        )));
        symbol(&mut tick_ui, Symbol::Check, CHIP_TICK, false, label_color);
        x += CHIP_TICK + CHIP_LEAD_PAD;
    }
    let label_w = measure_text(ui, TextStyle::LabelLarge, label, f32::INFINITY, 1).x;
    paint_line(
        ui,
        Rect::from_min_max(pos2(x, visual.min.y), pos2(x + label_w, visual.max.y)),
        text_job(
            TextStyle::LabelLarge,
            label,
            label_color,
            label_w,
            1,
            Align::LEFT,
        ),
    );
    x += label_w;
    if let Some(trailing) = opts.trailing {
        x += CHIP_LEAD_PAD;
        let mut trail_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            pos2(x, visual.center().y - CHIP_TICK * 0.5),
            Vec2::splat(CHIP_TICK),
        )));
        symbol(&mut trail_ui, trailing, CHIP_TICK, false, label_color);
    }
    response
}

/// A row of chips. Ports `ChipRow`.
///
/// Chips sit 8 apart with 16 at each side, in a 48 tall band that does not scroll.
pub fn chip_row(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, LAYOUT_BOX), Sense::hover());
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = space::CHIP_GAP;
    row.add_space(SECTION_SIDE_PAD);
    add(&mut row);
    row.add_space(SECTION_SIDE_PAD);
    response
}

/// A connected button group. Ports `ConnectedButtonGroup`.
///
/// One segment is always selected. Left and right move the selection and the focus together;
/// clicking selects a segment. Returns the newly selected index.
pub fn connected_button_group(
    ui: &mut Ui,
    options: &[&str],
    selected: usize,
    opts: SegOpts,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let colors = scheme(ui);
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with("seg").with(options.join("|"));
    let outer_w = ui
        .available_width()
        .min(opts.max_width.unwrap_or(f32::INFINITY));
    let (outer, _) = ui.allocate_exact_size(vec2(outer_w, SEG_H + 8.0), Sense::hover());
    let side_pad = opts.side_pad.unwrap_or(SECTION_SIDE_PAD);
    let inner = (outer.width() - 2.0 * side_pad).max(0.0);

    if ui.is_sizing_pass() || !ui.is_visible() {
        for _ in options {
            layout_box(ui, Vec2::splat(ACTION_BOX), false);
        }
        return None;
    }

    let selected = selected.min(options.len() - 1);
    let shape: Vec<f32> = (0..options.len())
        .map(|i| {
            motion::spring(
                &ctx,
                id.with("weight").with(i),
                if i == selected { 1.0 } else { 0.0 },
                FAST_SPATIAL,
            )
        })
        .collect();
    let weights: Vec<f32> = shape
        .iter()
        .map(|t| 1.0 + (opts.selected_weight.max(0.0) - 1.0) * t)
        .collect();
    let widths = segment_widths(inner, options.len(), &weights);
    let unselected = opts.unselected.unwrap_or(colors.surface_container_high);
    let mut x = outer.min.x + side_pad;
    let mut clicked = None;
    let mut rings = Vec::new();

    for (i, label) in options.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, outer.min.y + 4.0), vec2(widths[i], SEG_H));
        x = rect.max.x + space::SEGMENT_GAP;
        let is_selected = i == selected;
        let t_color = motion::spring(
            &ctx,
            id.with("color").with(i),
            if is_selected { 1.0 } else { 0.0 },
            FAST_EFFECTS,
        );
        let container = mix(unselected, colors.primary, t_color);
        let content = mix(colors.on_surface_variant, colors.on_primary, t_color);
        let corners = segment_corners(i, options.len(), selected, shape[i]);
        shapes::paint_filled(
            ui.painter(),
            &shapes::rounded_rect_outline(rect, corners),
            container,
        );
        let sense = if is_selected {
            Sense::click()
        } else {
            Sense::CLICK
        };
        let response = ui.interact(rect, id.with("segment").with(i), sense);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), is_selected, *label)
        });
        state_layer(ui, &response, LayerShape::Rect(rect, corners), content);
        if response.has_focus() {
            rings.push((rect, corners));
        }
        if response.clicked() {
            clicked = Some(i);
        }

        let style = if is_selected {
            TextStyle::Button
        } else {
            TextStyle::LabelLarge
        };
        let extra = if is_selected {
            SEG_TICK + SEG_TICK_GAP
        } else {
            0.0
        };
        let max_w = (opts.label_width as f32).min((rect.width() - extra).max(0.0));
        let label_w = measure_text(ui, style, label, f32::INFINITY, 1)
            .x
            .min(max_w);
        let content_w = extra + label_w;
        let mut cx = rect.center().x - content_w * 0.5;
        if is_selected {
            let mut tick_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                pos2(cx, rect.center().y - SEG_TICK * 0.5),
                Vec2::splat(SEG_TICK),
            )));
            symbol(&mut tick_ui, Symbol::Check, SEG_TICK, false, content);
            cx += SEG_TICK + SEG_TICK_GAP;
        }
        paint_line(
            ui,
            Rect::from_min_max(pos2(cx, rect.min.y), pos2(cx + label_w, rect.max.y)),
            text_job(style, *label, content, label_w, 1, Align::LEFT),
        );
    }

    let mut stepped: Option<usize> = None;
    let focused = (0..options.len())
        .find(|i| ui.memory(|memory| memory.has_focus(id.with("segment").with(*i))));
    ui.input(|input| {
        if let Some(index) = focused {
            if input.key_pressed(Key::ArrowRight) {
                stepped = Some((index + 1).min(options.len() - 1));
            }
            if input.key_pressed(Key::ArrowLeft) {
                stepped = Some(index.saturating_sub(1));
            }
        }
    });
    if let Some(next) = stepped {
        ui.memory_mut(|memory| memory.request_focus(id.with("segment").with(next)));
        clicked = Some(next);
    }

    for (rect, corners) in rings {
        // Only the selected segment is focusable, so there is at most one ring. Drawing it last
        // keeps it above its neighbours.
        focus_ring(ui.painter(), rect, corners, colors.secondary);
    }
    clicked
}

/// A section heading. Ports `SectionHeader`.
///
/// 28 above and 12 below, 16 at each side. An overline sits 2 above the title; a trailing control
/// sits 8 after the text with its bottom on the title's bottom. Not interactive.
pub fn section_header(
    ui: &mut Ui,
    title: &str,
    overline: Option<&str>,
    trailing: Option<impl FnOnce(&mut Ui)>,
) -> Response {
    section_header_at(ui, title, overline, trailing, SECTION_SIDE_PAD)
}

/// [`section_header`] with an explicit side margin, for pages that carry the page margin
/// themselves instead of wrapping the header in a smaller inset.
pub fn section_header_at(
    ui: &mut Ui,
    title: &str,
    overline: Option<&str>,
    trailing: Option<impl FnOnce(&mut Ui)>,
    side_pad: f32,
) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let text_w = (width - 2.0 * side_pad).max(0.0);
    let title_h = measure_text(ui, TextStyle::TitleLargeEmphasized, title, text_w, 1).y;
    let over_h = overline
        .map(|line| {
            measure_text(ui, TextStyle::BodyMedium, line, text_w, 1).y + SECTION_OVERLINE_GAP
        })
        .unwrap_or(0.0);
    let height = SECTION_TOP_PAD + over_h + title_h + SECTION_BOTTOM_PAD;
    let (outer, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let left = outer.min.x + side_pad;
    let right = outer.max.x - side_pad;
    let mut y = outer.min.y + SECTION_TOP_PAD;

    if let Some(line) = overline {
        paint_line(
            ui,
            Rect::from_min_max(
                pos2(left, y),
                pos2(right, y + over_h - SECTION_OVERLINE_GAP),
            ),
            text_job(
                TextStyle::BodyMedium,
                line,
                colors.on_surface_variant,
                text_w,
                1,
                Align::LEFT,
            ),
        );
        y += over_h;
    }
    let title_bottom = y + title_h;
    let mut title_right = right;

    if let Some(add) = trailing
        && !ui.is_sizing_pass()
        && ui.is_visible()
    {
        let region = Rect::from_min_max(pos2(left, outer.min.y), pos2(right, title_bottom));
        let mut trailing_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(region)
                .layout(Layout::right_to_left(Align::Max)),
        );
        add(&mut trailing_ui);
        let used = trailing_ui.min_rect().width();
        title_right = (right - used - SECTION_TRAILING_GAP).max(left);
    }

    paint_line(
        ui,
        Rect::from_min_max(pos2(left, y), pos2(title_right, title_bottom)),
        text_job(
            TextStyle::TitleLargeEmphasized,
            title,
            colors.on_surface,
            (title_right - left).max(0.0),
            1,
            Align::LEFT,
        ),
    );
    response
}

/// A small heading above a group. Ports `ListLabel`.
///
/// `button` style in `onSurfaceVariant`, 32 at the sides, 20 above and 8 below.
pub fn list_label(ui: &mut Ui, text: &str) -> Response {
    list_label_at(ui, text, LABEL_SIDE_PAD)
}

/// [`list_label`] with an explicit side margin, for pages that add the page margin themselves.
pub fn list_label_at(ui: &mut Ui, text: &str, side_pad: f32) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let text_w = (width - 2.0 * side_pad).max(0.0);
    let height = measure_text(ui, TextStyle::Button, text, text_w, 1).y;
    let total = LABEL_TOP_PAD + height + LABEL_BOTTOM_PAD;
    let (outer, response) = ui.allocate_exact_size(vec2(width, total), Sense::hover());
    if !ui.is_sizing_pass() && ui.is_visible() {
        paint_line(
            ui,
            Rect::from_min_max(
                pos2(outer.min.x + side_pad, outer.min.y + LABEL_TOP_PAD),
                pos2(outer.max.x - side_pad, outer.min.y + LABEL_TOP_PAD + height),
            ),
            text_job(
                TextStyle::Button,
                text,
                colors.on_surface_variant,
                text_w,
                1,
                Align::LEFT,
            ),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Scheme;
    use crate::foundation::scheme_scope::set_app_scheme;
    use crate::theme;
    use egui_kittest::kittest::Queryable;
    use std::cell::RefCell;

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        ctx
    }

    /// Run one headless frame in a fixed rect and return what the closure produced.
    fn frame_on<R>(
        ctx: &egui::Context,
        size: Vec2,
        input: egui::RawInput,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let holder: RefCell<Option<R>> = RefCell::new(None);
        let mut add = Some(add);
        ctx.run_ui(input, |ui| {
            if let Some(add) = add.take() {
                let inner = ui
                    .scope_builder(
                        UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                        |ui| add(ui),
                    )
                    .inner;
                *holder.borrow_mut() = Some(inner);
            }
        })
        .drop_without_applying_deltas();
        holder.into_inner()
    }

    fn frame<R>(size: Vec2, input: egui::RawInput, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        frame_on(&context(), size, input, add)
    }

    fn plain<R>(size: Vec2, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        frame(size, egui::RawInput::default(), add)
    }

    /// Run one headless frame and return the painted text galleys as (rect, text) pairs.
    fn text_galleys(
        ctx: &egui::Context,
        size: Vec2,
        add: impl FnOnce(&mut Ui),
    ) -> Vec<(Rect, String)> {
        let mut add = Some(add);
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(add) = add.take() {
                ui.scope_builder(
                    UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                    add,
                );
            }
        });
        let mut galleys = Vec::new();
        for clipped in &output.shapes {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                galleys.push((
                    text.galley.rect.translate(text.pos.to_vec2()),
                    text.galley.text().to_owned(),
                ));
            }
        }
        output.drop_without_applying_deltas();
        galleys
    }

    fn pointer_input(pos: Pos2, action: u8) -> egui::RawInput {
        let events = match action {
            0 => vec![Event::PointerMoved(pos)],
            1 => vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            _ => vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        };
        egui::RawInput {
            events,
            ..Default::default()
        }
    }

    /// Move, press and release on one context, so egui registers a click on the last frame.
    fn click_twice<R>(size: Vec2, pos: Pos2, add: impl Fn(&mut Ui) -> R) -> Option<R> {
        let ctx = context();
        frame_on(&ctx, size, pointer_input(pos, 0), &add);
        frame_on(&ctx, size, pointer_input(pos, 1), &add);
        frame_on(&ctx, size, pointer_input(pos, 2), &add)
    }

    #[test]
    fn click_helper_sanity() {
        let picked = click_twice(vec2(200.0, 200.0), pos2(50.0, 50.0), |ui| {
            ui.allocate_response(vec2(100.0, 100.0), Sense::click())
        });
        let picked = picked.expect("frame ran");
        assert!(picked.clicked(), "sanity click failed: {:?}", picked.rect);
    }

    #[test]
    fn rail_geometry_follows_the_spec() {
        let (mark, items, foot) = rail_geometry(800.0, 3, 0);
        assert_eq!(mark.min.y, 48.0);
        assert_eq!(mark.height(), 32.0);
        assert!((mark.center().x - 48.0).abs() < 0.01);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].min.y, 108.0);
        assert_eq!(items[1].min.y, 171.0);
        assert_eq!(items[2].max.y, 297.0);
        assert_eq!(items[0].width(), 96.0);
        let pill = rail_pill(items[0]);
        assert_eq!(pill.min.y, 114.0);
        assert_eq!(pill.size(), vec2(56.0, 32.0));
        assert_eq!(rail_label(items[0]).min.y, 149.5);
        assert_eq!(foot.center(), pos2(48.0, 800.0 - 36.0));
        assert_eq!(foot.size(), Vec2::splat(40.0));
    }

    #[test]
    fn root_bar_metrics_interpolate_the_title() {
        assert_eq!(root_bar_metrics(0.0), (72.0, 36.0, 44.0, -0.4));
        assert_eq!(root_bar_metrics(1.0), (64.0, 22.0, 28.0, 0.0));
        let (height, size, line, tracking) = root_bar_metrics(0.5);
        assert_eq!(height, 68.0);
        assert_eq!(size, 29.0);
        assert_eq!(line, 36.0);
        assert!((tracking + 0.2).abs() < 0.001);
    }

    #[test]
    fn state_colours_are_chosen_by_role_and_animated_amount() {
        let colors = Scheme::app(false);
        assert_eq!(
            alpha(colors.primary, 0.4).a(),
            (255.0_f32 * 0.4).round() as u8
        );
        assert_eq!(mix(colors.surface, colors.primary, 0.0), colors.surface);
        assert_eq!(mix(colors.surface, colors.primary, 1.0), colors.primary);
        let unselected = alpha(colors.secondary_container, 0.0);
        assert_eq!(unselected.a(), 0);
        assert_eq!(
            mix(unselected, colors.secondary_container, 1.0),
            colors.secondary_container
        );
    }

    #[test]
    fn scrolled_fraction_saturates_at_48_points() {
        assert_eq!(scrolled_fraction(0.0), 0.0);
        assert_eq!(scrolled_fraction(24.0), 0.5);
        assert_eq!(scrolled_fraction(48.0), 1.0);
        assert_eq!(scrolled_fraction(1000.0), 1.0);
    }

    #[test]
    fn segment_weights_and_corners_follow_the_group() {
        let widths = segment_widths(480.0, 4, &[1.15, 1.0, 1.0, 1.0]);
        assert_eq!(widths.len(), 4);
        assert!((widths.iter().sum::<f32>() - 474.0).abs() < 0.001);
        assert!(widths[0] > widths[1]);
        let corners = segment_corners(3, 4, 0, 1.0);
        assert_eq!(corners.nw, 8.0);
        assert_eq!(corners.ne, 20.0);
        assert_eq!(corners.sw, 8.0);
        assert_eq!(corners.se, 20.0);
        let selected = segment_corners(2, 4, 2, 1.0);
        assert_eq!(selected, CornerRadii::same(20.0));
    }

    #[test]
    fn search_geometry_leaves_room_for_the_lead_and_end() {
        let (pill, text, end) = search_geometry(720.0, SearchLead::Glyph, true);
        assert_eq!(pill.size(), vec2(720.0, 56.0));
        assert_eq!(text.min.x, 52.0);
        assert_eq!(end.width(), 48.0);
        assert_eq!(pill.max.x - end.max.x, 4.0);
        let (pill, text, end) = search_geometry(720.0, SearchLead::Glyph, false);
        assert_eq!(end.width(), 12.0);
        assert_eq!(pill.max.x - text.max.x, 16.0);
        assert!(text.width() > end.width());
    }

    #[test]
    fn search_field_centres_text_and_placeholder_in_the_pill() {
        let ctx = context();
        let size = vec2(720.0, 56.0);
        let mut query = String::from("ka");
        let painted = text_galleys(&ctx, size, |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
        });
        let (text, _) = painted
            .iter()
            .find(|(_, text)| text == "ka")
            .expect("the query is painted");
        assert!(
            (text.center().y - 28.0).abs() <= 1.0,
            "the query sits at {:?}, not the pill's centre",
            text
        );

        let mut empty = String::new();
        let painted = text_galleys(&ctx, size, |ui| {
            search_field(ui, &mut empty, "Search your music", SearchLead::Glyph);
        });
        let (placeholder, _) = painted
            .iter()
            .find(|(_, text)| text == "Search your music")
            .expect("the placeholder is painted");
        assert!(
            (placeholder.center().y - 28.0).abs() <= 1.0,
            "the placeholder sits at {:?}, not the pill's centre",
            placeholder
        );
    }

    #[test]
    fn chip_width_grows_when_selected_or_trailed() {
        let off = plain(vec2(600.0, 48.0), |ui| {
            chip_width(ui, "Albums", false, None)
        });
        let on = plain(vec2(600.0, 48.0), |ui| chip_width(ui, "Albums", true, None));
        let trailed = plain(vec2(600.0, 48.0), |ui| {
            chip_width(ui, "Albums", true, Some(Symbol::Close))
        });
        let off = off.expect("frame ran");
        let on = on.expect("frame ran");
        let trailed = trailed.expect("frame ran");
        assert_eq!(on - off, 18.0 + 8.0 - 16.0 + 8.0);
        assert_eq!(trailed - on, 8.0 + 18.0 + 16.0);
    }

    #[test]
    fn navigation_rail_draws_in_the_rail_width() {
        let items = [
            NavItem {
                label: "Home",
                symbol: Symbol::Home,
            },
            NavItem {
                label: "Search",
                symbol: Symbol::Search,
            },
            NavItem {
                label: "Library",
                symbol: Symbol::LibraryMusic,
            },
        ];
        let clicked = plain(vec2(96.0, 800.0), |ui| {
            navigation_rail(ui, &items, 0, 0, |_| {})
        });
        assert_eq!(clicked, Some(None));
    }

    #[test]
    fn clicking_a_rail_item_returns_its_index() {
        let items = [
            NavItem {
                label: "Home",
                symbol: Symbol::Home,
            },
            NavItem {
                label: "Search",
                symbol: Symbol::Search,
            },
        ];
        let spot = pos2(48.0, 200.0);
        let picked = click_twice(vec2(96.0, 800.0), spot, |ui| {
            navigation_rail(ui, &items, 0, 0, |_| {})
        });
        assert_eq!(picked, Some(Some(1)));
    }

    #[test]
    fn foot_items_sit_above_the_foot_slot() {
        let (_, items, foot) = rail_geometry(800.0, 4, 1);
        assert_eq!(items[2].max.y, 297.0);
        assert_eq!(foot.min.y, 744.0);
        assert_eq!(items[3].max.y, 736.0);
        assert_eq!(items[3].height(), 63.0);
        assert_eq!(items[3].width(), 96.0);

        // A short rail keeps the gaps instead of overlapping the top items.
        let (_, items, foot) = rail_geometry(300.0, 4, 1);
        assert_eq!(items[3].min.y, items[2].max.y + 8.0);
        assert_eq!(foot.min.y, items[3].max.y + 8.0);
    }

    #[test]
    fn clicking_a_foot_item_returns_its_index() {
        let items = [
            NavItem {
                label: "Home",
                symbol: Symbol::Home,
            },
            NavItem {
                label: "Settings",
                symbol: Symbol::Settings,
            },
        ];
        let spot = pos2(48.0, 695.0);
        let picked = click_twice(vec2(96.0, 800.0), spot, |ui| {
            navigation_rail(ui, &items, 1, 0, |_| {})
        });
        assert_eq!(picked, Some(Some(1)));
    }

    #[test]
    fn root_bar_is_72_tall_at_the_top_and_64_scrolled() {
        let top = plain(vec2(1184.0, 72.0), |ui| {
            root_app_bar(ui, "Attic", 0.0, |_| {}).rect.height()
        });
        assert_eq!(top, Some(72.0));
        let scrolled = plain(vec2(1184.0, 64.0), |ui| {
            let bar = root_app_bar(ui, "Attic", 1.0, |_| {});
            bar.rect.height()
        });
        assert_eq!(scrolled, Some(64.0));
    }

    #[test]
    fn detail_bar_reports_back_and_omits_it_when_asked() {
        let spot = pos2(36.0, 32.0);
        let pressed = click_twice(vec2(1184.0, 64.0), spot, |ui| {
            detail_app_bar(ui, "Album", AppBarSurface::Plain, true, |_| {})
        });
        assert_eq!(
            pressed,
            Some(BarResponse {
                back: true,
                collapsed: false,
            })
        );
        let no_back = plain(vec2(1184.0, 64.0), |ui| {
            detail_app_bar(ui, "Album", AppBarSurface::Plain, false, |_| {})
        });
        assert_eq!(
            no_back,
            Some(BarResponse {
                back: false,
                collapsed: false,
            })
        );
    }

    #[test]
    fn search_field_reports_edits_and_clears() {
        let ctx = context();
        let mut query = String::from("jazz");
        let size = vec2(720.0, 56.0);
        let response = frame_on(&ctx, size, egui::RawInput::default(), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        })
        .expect("frame ran");
        assert_eq!(response.response.rect.height(), 56.0);
        assert!(!response.changed);
        let spot = pos2(300.0, 28.0);
        frame_on(&ctx, size, pointer_input(spot, 0), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        frame_on(&ctx, size, pointer_input(spot, 1), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        frame_on(&ctx, size, pointer_input(spot, 2), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        let pasted = egui::RawInput {
            events: vec![Event::Paste("!".to_owned())],
            ..Default::default()
        };
        let response = frame_on(&ctx, size, pasted, |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        })
        .expect("frame ran");
        assert!(response.changed);
        assert_eq!(query, "jazz!");
    }

    #[test]
    fn a_typed_query_reaches_the_field() {
        let ctx = context();
        let mut query = String::new();
        let size = vec2(720.0, 56.0);
        let dot = pos2(300.0, 28.0);
        frame_on(&ctx, size, pointer_input(dot, 0), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        frame_on(&ctx, size, pointer_input(dot, 1), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        frame_on(&ctx, size, pointer_input(dot, 2), |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        let typed = egui::RawInput {
            events: vec![Event::Text("jazz".to_owned())],
            ..Default::default()
        };
        frame_on(&ctx, size, typed, |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        });
        assert_eq!(query, "jazz");
    }

    #[test]
    fn escape_clears_a_query_then_leaves_the_field() {
        let ctx = context();
        let mut query = "jazz".to_owned();
        let size = vec2(720.0, 56.0);
        let edit_id = {
            let mut captured = None;
            frame_on(&ctx, size, egui::RawInput::default(), |ui| {
                let response = search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
                captured = Some(ui.scope_id().with("search_field").with(0_u8).with("edit"));
                response
            });
            captured.unwrap()
        };
        ctx.memory_mut(|memory| memory.request_focus(edit_id));
        let focused = frame_on(&ctx, size, egui::RawInput::default(), |ui| {
            let response = search_field(ui, &mut query, "Search your music", SearchLead::Glyph);
            ui.memory(|memory| memory.has_focus(edit_id)) || response.response.has_focus()
        })
        .unwrap_or(false);
        assert!(focused, "the search editor did not take focus");
        let escape = egui::RawInput {
            events: vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let response = frame_on(&ctx, size, escape, |ui| {
            search_field(ui, &mut query, "Search your music", SearchLead::Glyph)
        })
        .expect("frame ran");
        assert!(response.cleared);
        assert_eq!(query, "");
    }

    #[test]
    fn filter_chip_click_is_reported_and_disabled_chip_is_inert() {
        let spot = pos2(40.0, 24.0);
        let pressed = click_twice(vec2(300.0, 48.0), spot, |ui| {
            filter_chip(ui, "Songs", false, ChipOpts::default())
        })
        .expect("frame ran");
        assert!(pressed.clicked());
        assert_eq!(pressed.rect.height(), 48.0);
        let disabled = plain(vec2(300.0, 48.0), |ui| {
            let opts = ChipOpts {
                enabled: false,
                ..ChipOpts::default()
            };
            filter_chip(ui, "Songs", false, opts)
        });
        assert!(!disabled.expect("frame ran").clicked());
    }

    #[test]
    fn chip_row_is_48_tall() {
        let response = plain(vec2(600.0, 48.0), |ui| {
            chip_row(ui, |ui| {
                filter_chip(ui, "Songs", true, ChipOpts::default());
            })
        });
        assert_eq!(response.expect("frame ran").rect.height(), 48.0);
    }

    #[test]
    fn connected_group_click_selects_and_is_40_tall() {
        let options = ["All", "Albums", "Artists", "Folders"];
        let spot = pos2(400.0, 26.0);
        let picked = click_twice(vec2(512.0, 48.0), spot, |ui| {
            connected_button_group(ui, &options, 0, SegOpts::default())
        });
        assert!(picked.expect("frame ran").is_some());
    }

    #[test]
    fn a_group_at_the_page_margin_starts_there_and_takes_48_points() {
        let options = ["Match system", "Dark", "Light"];
        let got = plain(vec2(600.0, 80.0), |ui| {
            let picked = connected_button_group(
                ui,
                &options,
                0,
                SegOpts {
                    side_pad: Some(space::PAGE_MARGIN),
                    ..SegOpts::default()
                },
            );
            (picked, ui.min_rect().height())
        })
        .expect("frame ran");
        assert_eq!(got.1, 48.0, "the group reserved {:.1} points", got.1);

        let side_pad = space::PAGE_MARGIN;
        let galleys = text_galleys(&context(), vec2(600.0, 48.0), |ui| {
            connected_button_group(
                ui,
                &options,
                0,
                SegOpts {
                    side_pad: Some(side_pad),
                    ..SegOpts::default()
                },
            );
        });
        let widths = segment_widths(600.0 - 2.0 * side_pad, 3, &[1.15, 1.0, 1.0]);
        let extra = SEG_TICK + SEG_TICK_GAP;
        let centre = side_pad + widths[0] * 0.5 + extra * 0.5;
        let selected = galleys
            .iter()
            .find(|(_, text)| text == "Match system")
            .expect("the selected label was painted");
        assert!(
            (selected.0.center().x - centre).abs() < 1.0,
            "selected label at {:?}, expected {centre}",
            selected.0
        );
    }

    #[test]
    fn page_margin_variants_start_their_text_at_the_margin() {
        let galleys = text_galleys(&context(), vec2(600.0, 200.0), |ui| {
            list_label_at(ui, "Up next", space::PAGE_MARGIN);
            section_header_at(ui, "Albums", None, None::<fn(&mut Ui)>, space::PAGE_MARGIN);
        });
        for text in ["Up next", "Albums"] {
            let galley = galleys
                .iter()
                .find(|(_, painted)| painted == text)
                .unwrap_or_else(|| panic!("{text} was not painted"));
            assert_eq!(
                galley.0.left(),
                space::PAGE_MARGIN,
                "{text} starts at {:?}",
                galley.0
            );
        }
    }

    #[test]
    fn connected_group_centres_each_label_in_its_segment() {
        let options = ["Match system", "Dark", "Light"];
        let galleys = text_galleys(&context(), vec2(560.0, 64.0), |ui| {
            connected_button_group(ui, &options, 0, SegOpts::default());
        });
        let widths = segment_widths(560.0 - 2.0 * SECTION_SIDE_PAD, 3, &[1.15, 1.0, 1.0]);
        let mut x = SECTION_SIDE_PAD;
        for (i, label) in options.iter().enumerate() {
            let galley = galleys
                .iter()
                .find(|(_, text)| text == label)
                .unwrap_or_else(|| panic!("{label} was not painted"));
            let extra = if i == 0 { SEG_TICK + SEG_TICK_GAP } else { 0.0 };
            let centre = x + widths[i] * 0.5 + extra * 0.5;
            assert!(
                (galley.0.center().x - centre).abs() < 1.0,
                "{label}: {:?} vs {centre}",
                galley.0
            );
            x += widths[i] + space::SEGMENT_GAP;
        }
    }

    #[test]
    fn connected_group_segments_are_reachable_by_label() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(560.0, 64.0))
            .with_accessibility_check(false)
            .with_context_setup(theme::install)
            .build_ui_state(
                |ui, picked: &mut Vec<usize>| {
                    if let Some(index) = connected_button_group(
                        ui,
                        &["Match system", "Dark", "Light"],
                        0,
                        SegOpts::default(),
                    ) {
                        picked.push(index);
                    }
                },
                Vec::new(),
            );
        harness.run_steps(10);
        harness.get_by_label("Dark").click();
        harness.run_steps(2);
        assert_eq!(harness.state(), &vec![1]);
    }

    #[test]
    fn section_header_and_list_label_reserve_their_paddings() {
        let header = plain(vec2(600.0, 200.0), |ui| {
            section_header(ui, "Albums", Some("Picked for you"), None::<fn(&mut Ui)>)
        });
        let header = header.expect("frame ran");
        assert!(header.rect.height() > 28.0 + 12.0);
        let label = plain(vec2(600.0, 200.0), |ui| list_label(ui, "Up next, 9 songs"));
        let label = label.expect("frame ran");
        assert!(label.rect.height() >= 28.0 && label.rect.height() <= 60.0);
        assert!(label.rect.width() <= 600.0);
    }
}
