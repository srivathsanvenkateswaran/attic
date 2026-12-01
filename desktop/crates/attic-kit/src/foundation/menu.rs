//! Menus, context menus, pop-overs and the macOS title strip.
//!
//! One menu and one pop-over are open at a time. Their state lives in egui's data map, so a row can
//! open its menu on a response and the menu draws itself later in the frame. Both are painted by
//! the kit; egui's own `menu`, `Window` and `Button` are not used.

use std::sync::Arc;

use egui::epaint::text::Galley;
use egui::{
    Align, Area, Color32, Context, Id, Order, Painter, Pos2, Rect, Response, Sense, Ui, Vec2, pos2,
};

use crate::foundation::elevation::Elevation;
use crate::foundation::motion;
use crate::foundation::scheme_scope::scheme;
use crate::foundation::text::{TextStyle, text_job, text_width};
use crate::symbols::Symbol;

const OVERLAY_ID: &str = "attic_kit::open_overlay";
const POPOVER_ID: &str = "attic_kit::open_popover";
const MENU_PADDING: f32 = 8.0;
const ITEM_HEIGHT: f32 = 40.0;
const SECTION_HEIGHT: f32 = 28.0;
const DIVIDER_HEIGHT: f32 = 17.0;
const WINDOW_MARGIN: f32 = 8.0;
const MENU_GAP: f32 = 4.0;
const ITEM_INSET: f32 = 12.0;
const ICON_SIZE: f32 = 24.0;
const ICON_GAP: f32 = 12.0;
const LABEL_TRAILING_GAP: f32 = 24.0;
const TRAILING_INSET: f32 = 12.0;
const CHECK_SIZE: f32 = 24.0;
const CHECK_GAP: f32 = 12.0;

/// Where a menu opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAnchor {
    /// Four points under an element, with its start or end edge aligned to the element's.
    Under(Rect, Align),
    /// At the pointer, used by a context menu.
    AtPointer(Pos2),
}

/// Where a pop-over opens: eight points around an element, centred on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverAnchor(pub Rect);

#[derive(Clone, Copy, Debug)]
struct OverlayState {
    id: Id,
    highlight: usize,
    /// The frame the overlay was opened on, so the opening click cannot dismiss it.
    opened_frame: u64,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            id: Id::NULL,
            highlight: 0,
            opened_frame: 0,
        }
    }
}

fn overlay_id() -> Id {
    Id::NULL.with(OVERLAY_ID)
}

fn popover_id() -> Id {
    Id::NULL.with(POPOVER_ID)
}

fn current_overlay(ctx: &Context) -> Option<OverlayState> {
    ctx.data(|data| data.get_temp::<OverlayState>(overlay_id()))
}

/// Open `id` as the one current menu, anchored under an element.
pub fn open_menu(ctx: &Context, id: Id, _anchor: MenuAnchor) {
    let opened_frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        data.insert_temp(
            overlay_id(),
            OverlayState {
                id,
                highlight: 0,
                opened_frame,
            },
        );
    });
    ctx.request_repaint();
}

/// Open `id` as a context menu at the pointer.
pub fn open_context_menu(ctx: &Context, id: Id, at: Pos2) {
    open_menu(ctx, id, MenuAnchor::AtPointer(at));
}

/// Close the current menu, whatever its id.
pub fn close_menu(ctx: &Context) {
    ctx.data_mut(|data| data.remove_temp::<OverlayState>(overlay_id()));
    ctx.request_repaint();
}

/// Whether `id` is the open menu.
pub fn is_menu_open(ctx: &Context, id: Id) -> bool {
    current_overlay(ctx).is_some_and(|state| state.id == id)
}

/// Open `id` as the one current pop-over.
pub fn open_popover(ctx: &Context, id: Id, _anchor: Rect) {
    let opened_frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|data| {
        data.insert_temp(
            popover_id(),
            OverlayState {
                id,
                highlight: 0,
                opened_frame,
            },
        );
    });
    ctx.request_repaint();
}

/// Close the current pop-over.
pub fn close_popover(ctx: &Context) {
    ctx.data_mut(|data| data.remove_temp::<OverlayState>(popover_id()));
    ctx.request_repaint();
}

/// Whether `id` is the open pop-over.
pub fn is_popover_open(ctx: &Context, id: Id) -> bool {
    ctx.data(|data| data.get_temp::<OverlayState>(popover_id()))
        .is_some_and(|state| state.id == id)
}

/// One row of a menu.
#[derive(Clone, Copy, Debug)]
pub struct MenuItem<'a> {
    /// A leading glyph, or `None` to leave the 24 point slot empty.
    pub symbol: Option<Symbol>,
    /// The row's label.
    pub label: &'a str,
    /// Draw label and glyph in `error`.
    pub danger: bool,
    /// `Some(true)` ticks the row and fills its glyph in `primary`.
    pub checked: Option<bool>,
    /// A shortcut label at the row's end.
    pub shortcut: Option<&'a str>,
    /// Disabled rows draw at 38% and are skipped by the arrow keys.
    pub enabled: bool,
}

impl<'a> MenuItem<'a> {
    /// A plain, enabled item with no glyph, shortcut or check.
    pub fn new(label: &'a str) -> Self {
        Self {
            symbol: None,
            label,
            danger: false,
            checked: None,
            shortcut: None,
            enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Entry<'a> {
    Section(&'a str),
    Item(MenuItem<'a>),
    Divider,
}

/// The menu an `add` closure fills. `item` reports whether that row was picked.
pub struct Menu<'a> {
    entries: Vec<Entry<'a>>,
    picked: Option<usize>,
    next: usize,
    collecting: bool,
}

impl<'a> Menu<'a> {
    fn collect() -> Self {
        Self {
            entries: Vec::new(),
            picked: None,
            next: 0,
            collecting: true,
        }
    }

    fn responding(picked: Option<usize>) -> Self {
        Self {
            entries: Vec::new(),
            picked,
            next: 0,
            collecting: false,
        }
    }

    /// Add a section label. It is not a row and never takes focus or input.
    pub fn section(&mut self, label: &'a str) {
        self.entries.push(Entry::Section(label));
    }

    /// Add one row. Returns true on the frame the row is picked.
    pub fn item(&mut self, item: MenuItem<'a>) -> bool {
        let index = self.next;
        self.next += 1;
        if self.collecting {
            self.entries.push(Entry::Item(item));
            false
        } else {
            let picked = self.picked == Some(index);
            self.entries.push(Entry::Item(item));
            picked
        }
    }

    /// Add a 1 pt divider, 8 above and below.
    pub fn divider(&mut self) {
        self.entries.push(Entry::Divider);
    }

    fn enabled_indices(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                Entry::Item(item) if item.enabled => Some(index),
                _ => None,
            })
            .collect()
    }
}

/// What a menu reports to its caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuResponse {
    /// True on the frame the menu closes.
    pub closed: bool,
}

/// Where a menu's top-left corner goes, including the flip rules.
///
/// `Under` opens 4 below its anchor and flips 4 above when it would cross the window's end edge.
/// `AtPointer` starts at the pointer, opens to its start when it would cross the end edge, and
/// upwards when it would cross the bottom. Every result stays 8 inside the window.
pub fn menu_position(anchor: MenuAnchor, size: Vec2, window: Rect) -> Pos2 {
    let high = window.min.y + WINDOW_MARGIN;
    let low_y = window.max.y - WINDOW_MARGIN;
    let low_x = window.max.x - WINDOW_MARGIN;
    match anchor {
        MenuAnchor::Under(rect, align) => {
            let x = match align {
                Align::Min => rect.min.x,
                Align::Center => rect.center().x - size.x * 0.5,
                Align::Max => rect.max.x - size.x,
            };
            let mut y = rect.max.y + MENU_GAP;
            if y + size.y > low_y {
                y = rect.min.y - MENU_GAP - size.y;
            }
            Pos2::new(
                x.clamp(window.min.x + WINDOW_MARGIN, low_x - size.x),
                y.clamp(high, low_y - size.y),
            )
        }
        MenuAnchor::AtPointer(pointer) => {
            let mut x = pointer.x;
            if x + size.x > low_x {
                x = pointer.x - size.x;
            }
            let mut y = pointer.y;
            if y + size.y > low_y {
                y = pointer.y - size.y;
            }
            Pos2::new(
                x.clamp(window.min.x + WINDOW_MARGIN, low_x - size.x),
                y.clamp(high, low_y - size.y),
            )
        }
    }
}

/// Where a pop-over's top-left corner goes: 8 from its anchor, above it in the bottom half of the
/// window, below it otherwise, centred on it and kept 8 inside the window.
pub fn popover_position(anchor: Rect, size: Vec2, window: Rect) -> Pos2 {
    let below = anchor.center().y < window.center().y;
    let y = if below {
        anchor.max.y + MENU_GAP * 2.0
    } else {
        anchor.min.y - MENU_GAP * 2.0 - size.y
    };
    Pos2::new(
        (anchor.center().x - size.x * 0.5).clamp(
            window.min.x + WINDOW_MARGIN,
            window.max.x - WINDOW_MARGIN - size.x,
        ),
        y.clamp(
            window.min.y + WINDOW_MARGIN,
            window.max.y - WINDOW_MARGIN - size.y,
        ),
    )
}

/// Where an item's three columns go inside its row. The label always starts at the same x; the
/// value and the check are measured from the row's end, so a long label can be cut without
/// pushing them out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ItemGeometry {
    icon: Rect,
    label_x: f32,
    label_width: f32,
    trailing_right: f32,
    check: Option<Rect>,
}

fn item_geometry(row: Rect, has_check: bool, value_width: f32) -> ItemGeometry {
    let icon = Rect::from_center_size(
        pos2(row.min.x + ITEM_INSET + ICON_SIZE * 0.5, row.center().y),
        Vec2::splat(ICON_SIZE),
    );
    let label_x = icon.max.x + ICON_GAP;
    let check = has_check.then(|| {
        Rect::from_center_size(
            pos2(
                row.max.x - TRAILING_INSET - CHECK_SIZE * 0.5,
                row.center().y,
            ),
            Vec2::splat(CHECK_SIZE),
        )
    });
    let trailing_right = check.map_or(row.max.x - TRAILING_INSET, |slot| slot.min.x - CHECK_GAP);
    let label_end = if value_width > 0.0 {
        trailing_right - value_width - LABEL_TRAILING_GAP
    } else {
        check.map_or(trailing_right, |slot| slot.min.x - LABEL_TRAILING_GAP)
    };
    ItemGeometry {
        icon,
        label_x,
        label_width: (label_end - label_x).max(0.0),
        trailing_right,
        check,
    }
}

/// Paint a galley with its left edge at `x` and its lines centred on `center_y`.
/// `ui.put` is deliberately not used: it centres its child in the slot it is given.
fn paint_galley(painter: &Painter, galley: Arc<Galley>, x: f32, center_y: f32) {
    let y = center_y - galley.rect.height() * 0.5 - galley.rect.min.y;
    painter.galley(pos2(x, y), galley, Color32::WHITE);
}

fn paint_glyph(painter: &Painter, galley: Arc<Galley>, slot: Rect) {
    let x = slot.center().x - galley.rect.width() * 0.5;
    paint_galley(painter, galley, x, slot.center().y);
}

fn menu_size(ui: &Ui, entries: &[Entry<'_>], window: Rect) -> Vec2 {
    let mut widest = 180.0_f32;
    let mut height = MENU_PADDING * 2.0;
    for entry in entries {
        match entry {
            Entry::Section(label) => {
                widest =
                    widest.max(text_width(ui, TextStyle::LabelMedium, label) + ITEM_INSET * 2.0);
                height += SECTION_HEIGHT;
            }
            Entry::Item(item) => {
                let mut width =
                    ITEM_INSET + ICON_SIZE + ICON_GAP + LABEL_TRAILING_GAP + TRAILING_INSET;
                width += text_width(ui, TextStyle::LabelLarge, item.label);
                if let Some(shortcut) = item.shortcut {
                    width += text_width(ui, TextStyle::LabelMedium, shortcut);
                }
                if item.checked.is_some() {
                    width += CHECK_GAP + CHECK_SIZE;
                }
                widest = widest.max(width);
                height += ITEM_HEIGHT;
            }
            Entry::Divider => height += DIVIDER_HEIGHT,
        }
    }
    let inner = widest.clamp(180.0, 280.0);
    Vec2::new(
        inner + MENU_PADDING * 2.0,
        height.min(window.height() - WINDOW_MARGIN * 2.0),
    )
}

/// Draw the current menu under `id`. The `add` closure is called once to measure and once to paint;
/// it must be free of side effects so an item's action runs only on the paint pass.
pub fn menu<'a>(
    ui: &mut Ui,
    id: Id,
    anchor: MenuAnchor,
    mut add: impl FnMut(&mut Menu<'a>),
) -> MenuResponse {
    let Some(state) = current_overlay(ui.ctx()).filter(|state| state.id == id) else {
        return MenuResponse { closed: false };
    };
    let mut measure = Menu::collect();
    add(&mut measure);
    let colors = scheme(ui);
    let window = ui.ctx().viewport_rect();
    let size = menu_size(ui, &measure.entries, window);
    let pos = menu_position(anchor, size, window);
    let rect = Rect::from_min_size(pos, size);
    let enabled = measure.enabled_indices();

    let input = ui.input(|input| {
        let up = input.key_pressed(egui::Key::ArrowUp);
        let down = input.key_pressed(egui::Key::ArrowDown);
        let home = input.key_pressed(egui::Key::Home);
        let end = input.key_pressed(egui::Key::End);
        let enter = input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space);
        let escape = input.key_pressed(egui::Key::Escape);
        let mut letter = None;
        for event in &input.events {
            if let egui::Event::Text(text) = event
                && let Some(ch) = text.chars().next()
                && ch.is_ascii_alphanumeric()
            {
                letter = Some(ch.to_ascii_lowercase());
            }
        }
        let click = input
            .pointer
            .primary_clicked()
            .then(|| input.pointer.interact_pos().unwrap_or(Pos2::ZERO));
        (up, down, home, end, enter, escape, letter, click)
    });
    let (up, down, home, end, enter, escape, letter, click) = input;
    let mut highlight = state.highlight.min(enabled.len().saturating_sub(1));
    if down {
        highlight = (highlight + 1) % enabled.len().max(1);
    } else if up {
        highlight = (highlight + enabled.len().saturating_sub(1)) % enabled.len().max(1);
    } else if home {
        highlight = 0;
    } else if end {
        highlight = enabled.len().saturating_sub(1);
    } else if let Some(ch) = letter
        && let Some((offset, _)) = enabled
            .iter()
            .enumerate()
            .find(|(_, index)| matches!(measure.entries[**index], Entry::Item(item) if item.label.to_ascii_lowercase().starts_with(ch)))
    {
        highlight = offset;
    }
    let mut picked = None;
    if enter && !enabled.is_empty() {
        picked = Some(enabled[highlight]);
    }
    if escape {
        close_menu(ui.ctx());
        return MenuResponse { closed: true };
    }
    ui.ctx().data_mut(|data| {
        if let Some(mut current) = data.get_temp::<OverlayState>(overlay_id()) {
            current.highlight = highlight;
            data.insert_temp(overlay_id(), current);
        }
    });

    let area_id = id.with("attic_menu_area");
    let mut clicked_outside = false;
    Area::new(area_id)
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            let painter = egui::Painter::new(ui.ctx().clone(), ui.layer_id(), ui.clip_rect());
            let radius = egui::CornerRadius::same(16);
            crate::foundation::elevation::paint_elevation(
                &painter,
                rect,
                radius,
                Elevation::Level2,
            );
            painter.rect_filled(rect, radius, colors.surface_container);
            let mut y = pos.y + MENU_PADDING;
            let inner_width = size.x - MENU_PADDING * 2.0;
            let mut item_index = 0;
            for entry in &measure.entries {
                match entry {
                    Entry::Section(label) => {
                        let galley = painter.layout_job(text_job(
                            TextStyle::LabelMedium,
                            *label,
                            colors.on_surface_variant,
                            inner_width,
                            1,
                            Align::LEFT,
                        ));
                        paint_galley(
                            &painter,
                            galley,
                            pos.x + MENU_PADDING,
                            y + SECTION_HEIGHT * 0.5,
                        );
                        y += SECTION_HEIGHT;
                    }
                    Entry::Divider => {
                        painter.line_segment(
                            [
                                egui::pos2(pos.x + MENU_PADDING, y + 8.0),
                                egui::pos2(pos.x + size.x - MENU_PADDING, y + 8.0),
                            ],
                            egui::Stroke::new(1.0, colors.outline_variant),
                        );
                        y += DIVIDER_HEIGHT;
                    }
                    Entry::Item(item) => {
                        let row = Rect::from_min_size(
                            egui::pos2(pos.x + MENU_PADDING, y),
                            Vec2::new(inner_width, ITEM_HEIGHT),
                        );
                        let response =
                            ui.interact(row, id.with(("item", item_index)), Sense::click());
                        response.widget_info(|| match item.checked {
                            Some(checked) => egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                item.enabled,
                                checked,
                                item.label,
                            ),
                            None => egui::WidgetInfo::labeled(
                                egui::Role::Button,
                                item.enabled,
                                item.label,
                            ),
                        });
                        let selected = enabled.contains(&item_index)
                            && (Some(item_index) == picked || response.clicked());
                        if selected {
                            picked = Some(item_index);
                        }
                        let tint = if item.danger {
                            colors.error
                        } else if item.enabled {
                            colors.on_surface
                        } else {
                            colors.on_surface.gamma_multiply(0.38)
                        };
                        if item.enabled && (response.hovered() || selected) {
                            let alpha = if selected { 0.10 } else { 0.08 };
                            painter.rect_filled(
                                row,
                                egui::CornerRadius::same(4),
                                Color32::from_rgba_unmultiplied(
                                    tint.r(),
                                    tint.g(),
                                    tint.b(),
                                    (f32::from(tint.a()) * alpha).round() as u8,
                                ),
                            );
                        }
                        let value_width = item.shortcut.map_or(0.0, |shortcut| {
                            painter
                                .layout_job(text_job(
                                    TextStyle::LabelMedium,
                                    shortcut,
                                    colors.on_surface_variant,
                                    f32::INFINITY,
                                    1,
                                    Align::LEFT,
                                ))
                                .rect
                                .width()
                        });
                        let geometry = item_geometry(row, item.checked.is_some(), value_width);
                        if let Some(symbol) = item.symbol {
                            let glyph = if item.checked == Some(true) {
                                colors.primary
                            } else {
                                colors.on_surface_variant
                            };
                            let galley = painter.layout_job(crate::foundation::icon::symbol_job(
                                symbol,
                                ICON_SIZE,
                                item.checked == Some(true),
                                if item.danger { colors.error } else { glyph },
                            ));
                            paint_glyph(&painter, galley, geometry.icon);
                        }
                        let label_galley = painter.layout_job(text_job(
                            TextStyle::LabelLarge,
                            item.label,
                            tint,
                            geometry.label_width,
                            1,
                            Align::LEFT,
                        ));
                        paint_galley(
                            &painter,
                            label_galley.clone(),
                            geometry.label_x,
                            row.center().y,
                        );
                        if label_galley.elided {
                            crate::foundation::tooltip::tooltip(&response, item.label, None);
                        }
                        if let Some(shortcut) = item.shortcut {
                            let galley = painter.layout_job(text_job(
                                TextStyle::LabelMedium,
                                shortcut,
                                if item.enabled {
                                    colors.on_surface_variant
                                } else {
                                    colors.on_surface_variant.gamma_multiply(0.38)
                                },
                                f32::INFINITY,
                                1,
                                Align::LEFT,
                            ));
                            let x = geometry.trailing_right - galley.rect.width();
                            paint_galley(&painter, galley, x, row.center().y);
                        }
                        if let Some(slot) = geometry.check.filter(|_| item.checked == Some(true)) {
                            let galley = painter.layout_job(crate::foundation::icon::symbol_job(
                                Symbol::Check,
                                CHECK_SIZE,
                                true,
                                colors.primary,
                            ));
                            paint_glyph(&painter, galley, slot);
                        }
                        item_index += 1;
                        y += ITEM_HEIGHT;
                    }
                }
            }
        });
    if let Some(pointer) = click
        && state.opened_frame != ui.ctx().cumulative_frame_nr()
        && !rect.contains(pointer)
    {
        clicked_outside = true;
    }
    if picked.is_some() || clicked_outside {
        close_menu(ui.ctx());
        let mut respond = Menu::responding(picked);
        add(&mut respond);
        return MenuResponse { closed: true };
    }
    let mut respond = Menu::responding(None);
    add(&mut respond);
    MenuResponse { closed: false }
}

/// A menu at the pointer. Open it with [`open_context_menu`] on a secondary click.
pub fn context_menu<'a>(
    ui: &mut Ui,
    id: Id,
    at: Pos2,
    add: impl FnMut(&mut Menu<'a>),
) -> MenuResponse {
    menu(ui, id, MenuAnchor::AtPointer(at), add)
}

/// What a pop-over reports to its caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverResponse {
    /// True on the frame the pop-over closes.
    pub closed: bool,
}

/// An anchored surface for one control, painted with the kit's own frame.
pub fn popover(ui: &mut Ui, id: Id, anchor: Rect, add: impl FnOnce(&mut Ui)) -> PopoverResponse {
    let Some(_state) = ui
        .ctx()
        .data(|data| data.get_temp::<OverlayState>(popover_id()))
        .filter(|state| state.id == id)
    else {
        return PopoverResponse { closed: false };
    };
    let colors = scheme(ui);
    let window = ui.ctx().viewport_rect();
    let size = Vec2::new(240.0, 160.0).min(Vec2::new(
        window.width() - WINDOW_MARGIN * 2.0,
        window.height() - WINDOW_MARGIN * 2.0,
    ));
    let pos = popover_position(anchor, size, window);
    let rect = Rect::from_min_size(pos, size);
    let input = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input
                .pointer
                .primary_clicked()
                .then(|| input.pointer.interact_pos().unwrap_or(Pos2::ZERO)),
        )
    });
    if input.0
        || input
            .1
            .is_some_and(|pointer| !rect.contains(pointer) && !anchor.contains(pointer))
    {
        close_popover(ui.ctx());
        return PopoverResponse { closed: true };
    }
    let alpha = motion::animate_alpha(ui.ctx(), id.with("popover_alpha"), true);
    Area::new(id.with("attic_popover_area"))
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            let fg = Color32::from_rgba_unmultiplied(
                colors.surface_container_high.r(),
                colors.surface_container_high.g(),
                colors.surface_container_high.b(),
                (f32::from(colors.surface_container_high.a()) * alpha).round() as u8,
            );
            let radius = egui::CornerRadius::same(16);
            crate::foundation::elevation::paint_elevation(
                ui.painter(),
                rect,
                radius,
                Elevation::Level2,
            );
            ui.painter().rect_filled(rect, radius, fg);
            ui.add_space(16.0);
            ui.allocate_ui(Vec2::new(size.x - 32.0, size.y - 32.0), |ui| {
                ui.set_clip_rect(rect.shrink(16.0));
                add(ui);
            });
        });
    PopoverResponse { closed: false }
}

/// The macOS title strip: the top 28 points, empty except for the traffic lights.
///
/// A drag sends `StartDrag`; a double click toggles maximisation. The first 76 points are left
/// empty so the traffic lights keep their own input. On Windows and Linux the strip is zero tall.
pub fn title_strip(ui: &mut Ui) -> Response {
    let height = crate::space::title_strip();
    if height == 0.0 {
        return ui.allocate_response(Vec2::ZERO, Sense::hover());
    }
    let size = Vec2::new(ui.available_width(), height);
    let response = ui.allocate_response(size, Sense::click_and_drag());
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let clear = pointer.is_some_and(|pos| pos.x >= ui.min_rect().min.x + 76.0);
    if clear && response.dragged() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if clear && response.double_clicked() {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
    }
    response
}

/// Whether any menu or pop-over is open. A host that handles Esc for its own layers should check
/// this first, so Esc closes the topmost kit layer instead of the layer underneath it.
pub fn any_open(ctx: &Context) -> bool {
    current_overlay(ctx).is_some()
        || ctx
            .data(|data| data.get_temp::<OverlayState>(popover_id()))
            .is_some()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn window() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))
    }

    fn shot_menu_id() -> Id {
        Id::NULL.with("kit-menu-shot")
    }

    /// Render the menu in a kit harness, next to the design frame named in the brief.
    fn shoot_kit_menu() -> Result<PathBuf, String> {
        let app_scheme = crate::Scheme::app(false);
        let at = pos2(650.0, 200.0);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .with_pixels_per_point(2.0)
            .with_max_steps(240)
            .wgpu()
            .with_context_setup(move |ctx| {
                crate::install(ctx);
                crate::set_app_scheme(ctx, &app_scheme);
                open_context_menu(ctx, shot_menu_id(), at);
            })
            .build_ui(move |ui| {
                let fill = scheme(ui).surface;
                ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
                let _ = menu(ui, shot_menu_id(), MenuAnchor::AtPointer(at), |menu| {
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Bedtime),
                        label: "Sleep timer",
                        shortcut: Some("12 min left"),
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Equalizer),
                        label: "Equaliser",
                        shortcut: Some("This song · Vocal"),
                        ..MenuItem::new("")
                    });
                    menu.divider();
                    menu.item(MenuItem {
                        symbol: Some(Symbol::PlaylistPlay),
                        label: "Play next",
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::QueueMusic),
                        label: "Add to queue",
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Sensors),
                        label: "Start radio",
                        ..MenuItem::new("")
                    });
                    menu.divider();
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Favorite),
                        label: "Remove from favourites",
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::PlaylistAdd),
                        label: "Add to playlist",
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Language),
                        label: "Language: Tamil",
                        ..MenuItem::new("")
                    });
                    menu.divider();
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Album),
                        label: "Go to album",
                        shortcut: Some("Paper Lanterns"),
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Person),
                        label: "Go to artist",
                        shortcut: Some("Anbulla"),
                        ..MenuItem::new("")
                    });
                    menu.item(MenuItem {
                        symbol: Some(Symbol::Share),
                        label: "Share",
                        ..MenuItem::new("")
                    });
                });
            });
        harness.run_steps(30);
        let image = harness.render()?;
        let dir = std::env::var_os("ATTIC_SHOTS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/tmp/attic-shots"));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("kit-menu-after.png");
        image.save(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    #[test]
    fn shot_kit_menu() {
        match shoot_kit_menu() {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }

    #[test]
    fn under_anchor_aligns_and_flips() {
        let anchor = Rect::from_min_size(Pos2::new(500.0, 700.0), Vec2::new(40.0, 20.0));
        let size = Vec2::new(200.0, 200.0);
        let pos = menu_position(MenuAnchor::Under(anchor, Align::Min), size, window());
        assert!((pos.x - 500.0).abs() < 0.01);
        assert!(pos.y < anchor.min.y, "menu should flip above a low anchor");
        let end = menu_position(MenuAnchor::Under(anchor, Align::Max), size, window());
        assert!((end.x - (anchor.max.x - 200.0)).abs() < 0.01);
    }

    #[test]
    fn pointer_anchor_flips_on_both_axes() {
        let size = Vec2::new(200.0, 200.0);
        let at = Pos2::new(1200.0, 760.0);
        let pos = menu_position(MenuAnchor::AtPointer(at), size, window());
        assert!(pos.x + size.x <= window().max.x - 8.0);
        assert!(pos.y + size.y <= window().max.y - 8.0);
        let high = menu_position(MenuAnchor::AtPointer(Pos2::new(20.0, 20.0)), size, window());
        assert_eq!(high, Pos2::new(20.0, 20.0));
    }

    #[test]
    fn menus_stay_eight_points_inside_the_window() {
        let size = Vec2::new(200.0, 200.0);
        for anchor in [
            MenuAnchor::AtPointer(Pos2::new(-20.0, -20.0)),
            MenuAnchor::AtPointer(Pos2::new(2_000.0, 2_000.0)),
            MenuAnchor::Under(
                Rect::from_min_size(Pos2::new(-20.0, -20.0), Vec2::splat(10.0)),
                Align::Min,
            ),
        ] {
            let pos = menu_position(anchor, size, window());
            assert!(pos.x >= 8.0 && pos.y >= 8.0);
            assert!(pos.x + size.x <= 1272.0 && pos.y + size.y <= 792.0);
        }
    }

    #[test]
    fn popover_picks_the_side_with_room() {
        let size = Vec2::new(200.0, 100.0);
        let high = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(40.0, 20.0));
        let pos = popover_position(high, size, window());
        assert_eq!(pos.y, high.max.y + 8.0);
        let low = Rect::from_min_size(Pos2::new(100.0, 700.0), Vec2::new(40.0, 20.0));
        let pos = popover_position(low, size, window());
        assert_eq!(pos.y, low.min.y - 8.0 - size.y);
    }

    #[test]
    fn menu_items_report_the_picked_row() {
        let mut collect = Menu::collect();
        let labels = ["First", "Second"];
        for label in labels {
            assert!(!collect.item(MenuItem::new(label)));
        }
        collect.divider();
        assert_eq!(collect.enabled_indices(), vec![0, 1]);
        let mut respond = Menu::responding(Some(1));
        assert!(!respond.item(MenuItem::new("First")));
        assert!(respond.item(MenuItem::new("Second")));
        respond.divider();
    }

    #[test]
    fn one_menu_is_open_at_a_time() {
        let ctx = Context::default();
        open_menu(&ctx, Id::NULL.with("a"), MenuAnchor::AtPointer(Pos2::ZERO));
        assert!(is_menu_open(&ctx, Id::NULL.with("a")));
        open_menu(
            &ctx,
            Id::NULL.with("b"),
            MenuAnchor::AtPointer(Pos2::new(1.0, 1.0)),
        );
        assert!(!is_menu_open(&ctx, Id::NULL.with("a")));
        assert!(is_menu_open(&ctx, Id::NULL.with("b")));
        close_menu(&ctx);
        assert!(!is_menu_open(&ctx, Id::NULL.with("b")));
    }

    #[test]
    fn a_menu_opened_by_a_click_is_not_dismissed_by_that_click() {
        let ctx = kit_ctx();
        let button = Id::NULL.with("menu_button");
        let menu_id = Id::NULL.with("menu_opened_on_click");
        let anchor = Rect::from_min_size(pos2(100.0, 80.0), Vec2::new(80.0, 32.0));
        let at = anchor.center();
        let frame = |input: egui::RawInput| {
            ctx.run_ui(input, |ui| {
                let response = ui.interact(anchor, button, Sense::click());
                if response.clicked() {
                    open_menu(ui.ctx(), menu_id, MenuAnchor::Under(anchor, Align::Min));
                }
                let _ = menu(
                    ui,
                    menu_id,
                    MenuAnchor::Under(anchor, Align::Min),
                    |items| {
                        items.item(MenuItem::new("First"));
                        items.item(MenuItem::new("Second"));
                    },
                );
            })
            .drop_without_applying_deltas();
        };
        let pointer = |pos: Pos2, pressed: bool| egui::RawInput {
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

        frame(egui::RawInput::default());
        frame(egui::RawInput {
            events: vec![egui::Event::PointerMoved(at)],
            ..Default::default()
        });
        frame(pointer(at, true));
        frame(pointer(at, false));
        assert!(
            is_menu_open(&ctx, menu_id),
            "the opening click dismissed the menu"
        );

        frame(egui::RawInput::default());
        assert!(
            is_menu_open(&ctx, menu_id),
            "the menu closed on the next frame"
        );

        let outside = pos2(500.0, 500.0);
        frame(pointer(outside, true));
        frame(pointer(outside, false));
        assert!(
            !is_menu_open(&ctx, menu_id),
            "a later outside click should close"
        );
    }

    fn kit_ctx() -> Context {
        let ctx = Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        ctx
    }

    #[test]
    fn menu_items_expose_their_labels_and_checked_state() {
        use egui_kittest::kittest::{NodeT, Queryable};

        let id = Id::NULL.with("accessible-menu");
        let at = pos2(200.0, 100.0);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(800.0, 600.0))
            .with_context_setup(move |ctx| {
                crate::install(ctx);
                crate::set_app_scheme(ctx, &crate::Scheme::app(false));
                open_context_menu(ctx, id, at);
            })
            .build_ui(move |ui| {
                let _ = menu(ui, id, MenuAnchor::AtPointer(at), |items| {
                    items.item(MenuItem::new("Artist"));
                    items.item(MenuItem {
                        label: "Smart shuffle",
                        checked: Some(true),
                        ..MenuItem::new("")
                    });
                    items.item(MenuItem {
                        label: "Equaliser",
                        checked: Some(false),
                        ..MenuItem::new("")
                    });
                });
            });
        harness.run_steps(2);

        let artist = harness.get_by_label("Artist");
        assert_eq!(artist.accesskit_node().role(), egui::Role::Button);
        let shuffle = harness.get_by_label("Smart shuffle");
        assert_eq!(shuffle.accesskit_node().role(), egui::Role::CheckBox);
        assert_eq!(
            shuffle.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        let equaliser = harness.get_by_label("Equaliser");
        assert_eq!(
            equaliser.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::False)
        );
    }

    fn text_shapes(shapes: &[egui::epaint::Shape], text: &str) -> Vec<egui::epaint::TextShape> {
        let mut found = Vec::new();
        for shape in shapes {
            match shape {
                egui::epaint::Shape::Vec(nested) => found.extend(text_shapes(nested, text)),
                egui::epaint::Shape::Text(shape) if shape.galley.job.text == text => {
                    found.push(shape.clone());
                }
                _ => {}
            }
        }
        found
    }

    /// Draw a real menu and return its painted shapes and surface rect.
    fn draw_menu(items: &[MenuItem<'static>]) -> (Vec<egui::epaint::ClippedShape>, Rect) {
        let ctx = kit_ctx();
        let id = Id::NULL.with("layout-test-menu");
        let anchor = MenuAnchor::AtPointer(pos2(300.0, 100.0));
        let input = egui::RawInput {
            screen_rect: Some(window()),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            open_menu(ui.ctx(), id, anchor);
            let _ = menu(ui, id, anchor, |menu| {
                for &item in items {
                    menu.item(item);
                }
            });
        });
        let shapes = output.shapes.clone();
        output.drop_without_applying_deltas();
        let fill = crate::Scheme::app(false).surface_container;
        let surface = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(shape) if shape.fill == fill => Some(shape.rect),
                _ => None,
            })
            .max_by(|a, b| {
                (a.width() * a.height())
                    .partial_cmp(&(b.width() * b.height()))
                    .unwrap()
            })
            .expect("menu draws a surface");
        (shapes, surface)
    }

    #[test]
    fn columns_share_a_label_start_and_an_end_inset() {
        let ctx = kit_ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            // A 280 point menu: its rows fill the inner width, 8 in from each side.
            let row = Rect::from_min_size(
                pos2(20.0, 30.0),
                Vec2::new(280.0 - MENU_PADDING * 2.0, ITEM_HEIGHT),
            );
            let items = [
                MenuItem {
                    symbol: Some(Symbol::MusicNote),
                    label: "Sleep timer",
                    shortcut: Some("12 min left"),
                    ..MenuItem::new("")
                },
                MenuItem {
                    symbol: None,
                    label: "Play next",
                    ..MenuItem::new("")
                },
                MenuItem {
                    symbol: Some(Symbol::Album),
                    label: "Equaliser",
                    shortcut: Some("Off"),
                    checked: Some(true),
                    ..MenuItem::new("")
                },
                MenuItem {
                    symbol: Some(Symbol::MusicNote),
                    label: "Disabled row",
                    enabled: false,
                    ..MenuItem::new("")
                },
            ];
            let mut starts = Vec::new();
            for item in &items {
                let value_width = item
                    .shortcut
                    .map_or(0.0, |value| text_width(ui, TextStyle::LabelMedium, value));
                let geometry = item_geometry(row, item.checked.is_some(), value_width);
                assert_eq!(geometry.icon.min.x, row.min.x + ITEM_INSET);
                assert_eq!(geometry.icon.width(), ICON_SIZE);
                assert_eq!(
                    geometry.label_x,
                    row.min.x + ITEM_INSET + ICON_SIZE + ICON_GAP
                );
                if let Some(slot) = geometry.check {
                    assert_eq!(slot.max.x, row.max.x - TRAILING_INSET);
                    assert_eq!(geometry.trailing_right, slot.min.x - CHECK_GAP);
                } else if item.shortcut.is_some() {
                    assert_eq!(geometry.trailing_right, row.max.x - TRAILING_INSET);
                }
                starts.push(geometry.label_x);
            }
            assert!(starts.iter().all(|x| *x == starts[0]));
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn painted_labels_share_a_start_and_values_end_at_the_item_inset() {
        let items = [
            MenuItem {
                symbol: Some(Symbol::Bedtime),
                label: "Sleep timer",
                shortcut: Some("12 min left"),
                ..MenuItem::new("")
            },
            MenuItem {
                symbol: Some(Symbol::Album),
                label: "Go to album",
                shortcut: Some("Paper Lanterns"),
                ..MenuItem::new("")
            },
            MenuItem::new("Play next"),
            MenuItem {
                symbol: Some(Symbol::MusicNote),
                label: "Disabled row",
                enabled: false,
                ..MenuItem::new("")
            },
            MenuItem {
                symbol: Some(Symbol::Check),
                label: "Smart shuffle",
                checked: Some(true),
                ..MenuItem::new("")
            },
        ];
        let (shapes, surface) = draw_menu(&items);
        let shapes: Vec<_> = shapes.iter().map(|clipped| clipped.shape.clone()).collect();
        let label_x = surface.min.x + MENU_PADDING + ITEM_INSET + ICON_SIZE + ICON_GAP;
        for label in [
            "Sleep timer",
            "Go to album",
            "Play next",
            "Disabled row",
            "Smart shuffle",
        ] {
            let found = text_shapes(&shapes, label);
            assert_eq!(found.len(), 1, "one painted label for {label}");
            assert!(
                (found[0].pos.x - label_x).abs() < 0.01,
                "{label} starts at {} not {label_x}",
                found[0].pos.x
            );
        }
        let row_end = surface.max.x - MENU_PADDING - TRAILING_INSET;
        for value in ["12 min left", "Paper Lanterns"] {
            let found = text_shapes(&shapes, value);
            assert!(!found.is_empty(), "a painted value for {value}");
            assert!(
                found
                    .iter()
                    .all(|shape| (shape.pos.x + shape.galley.rect.width() - row_end).abs() < 0.5),
                "{value} ends at the item's end padding"
            );
        }
    }

    #[test]
    fn long_labels_elide_before_the_value_and_checked_rows_keep_their_check() {
        let long = "Remove from this playlist without touching the value";
        let items = [
            MenuItem {
                symbol: Some(Symbol::DoNotDisturbOn),
                label: long,
                shortcut: Some("12 min left"),
                ..MenuItem::new("")
            },
            MenuItem {
                symbol: Some(Symbol::Check),
                label: "Smart shuffle",
                checked: Some(true),
                ..MenuItem::new("")
            },
        ];
        let (shapes, surface) = draw_menu(&items);
        let shapes: Vec<_> = shapes.iter().map(|clipped| clipped.shape.clone()).collect();
        let label = text_shapes(&shapes, long)
            .into_iter()
            .next()
            .expect("the long label is painted");
        assert!(label.galley.elided, "a long label is cut with an ellipsis");
        let label_mid = label.pos.y + label.galley.rect.height() * 0.5;
        let value = text_shapes(&shapes, "12 min left")
            .into_iter()
            .find(|value| (value.pos.y + value.galley.rect.height() * 0.5 - label_mid).abs() < 1.0)
            .expect("the value on the same row");
        assert!(
            label.pos.x + label.galley.rect.width() + LABEL_TRAILING_GAP <= value.pos.x + 0.01,
            "the cut label does not reach the value"
        );
        let check_text =
            crate::foundation::icon::symbol_job(Symbol::Check, CHECK_SIZE, true, Color32::WHITE)
                .text;
        let check = text_shapes(&shapes, &check_text)
            .into_iter()
            .find(|shape| {
                shape.pos.x > surface.max.x - CHECK_SIZE - MENU_PADDING - TRAILING_INSET - 1.0
            })
            .expect("a checked row draws the check at its end");
        assert!(
            check.pos.x + check.galley.rect.width()
                <= surface.max.x - MENU_PADDING - TRAILING_INSET + 0.01
        );
    }
}
