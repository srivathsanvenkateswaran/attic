//! Port of DESIGN.md's Buttons section from `Buttons.kt`: labelled buttons, icon buttons, toggles,
//! the heart, button groups, FABs, split buttons and floating toolbars.
//!
//! Every control is drawn with `allocate_response` and the painter. States come from the kit's
//! state layer and focus ring helpers; sizes, radii, colours and springs come from tokens.

use std::sync::Arc;

use egui::epaint::{PathStroke, text::Galley};
use egui::{
    Align, Color32, Context, Id, Key, Painter, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2,
    pos2, vec2,
};

use crate::color::Scheme;
use crate::foundation::elevation::{Elevation, paint_elevation};
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::icon::symbol_job;
use crate::foundation::motion::{DEFAULT_SPATIAL, FAST_EFFECTS, FAST_SPATIAL, set_spring, spring};
use crate::foundation::scheme_scope::{scheme, scheme_ctx};
use crate::foundation::spacing::space;
use crate::foundation::state::{LayerShape, layout_box, state_layer};
use crate::foundation::text::{TextStyle, text_job, text_width};
use crate::foundation::tooltip::{command_shortcut, tooltip};
use crate::shapes::{self, CornerRadii, LARGE, MEDIUM};
use crate::symbols::Symbol;

const TINT_ID: &str = "attic_kit::buttons::icon_tint";
const HEART_ID: &str = "attic_kit::buttons::heart";

fn tint_id() -> Id {
    Id::NULL.with(TINT_ID)
}

// ---------------------------------------------------------------------------
// Colour and geometry helpers private to this module.

/// Blend two opaque colours in sRGB, as Compose's `animateColorAsState` does.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        channel(a.a(), b.a()),
    )
}

fn alpha(color: Color32, fraction: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(
        r,
        g,
        b,
        (f32::from(a) * fraction.clamp(0.0, 1.0)).round() as u8,
    )
}

fn disabled_content(color: Color32) -> Color32 {
    alpha(color, 0.38)
}

fn standard_icon_tint(ctx: &Context) -> Color32 {
    ctx.data(|data| {
        data.get_temp::<Vec<Color32>>(tint_id())
            .and_then(|stack| stack.last().copied())
    })
    .unwrap_or_else(|| scheme_ctx(ctx).on_surface_variant)
}

/// The standard icon tint for this `Ui`, including an enclosing [`with_icon_tint`].
fn icon_tint(ui: &Ui) -> Color32 {
    standard_icon_tint(ui.ctx())
}

fn paint_galley(painter: &Painter, galley: Arc<Galley>, x: f32, center_y: f32) {
    let y = center_y - galley.rect.height() * 0.5 - galley.rect.min.y;
    painter.galley(pos2(x, y), galley, Color32::WHITE);
}

fn paint_symbol(
    ui: &Ui,
    symbol: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
    x: f32,
    center_y: f32,
) {
    let galley = ui
        .painter()
        .layout_job(symbol_job(symbol, size, filled, tint));
    paint_galley(ui.painter(), galley, x, center_y);
}

fn paint_label(
    ui: &Ui,
    text: &str,
    style: TextStyle,
    color: Color32,
    x: f32,
    center_y: f32,
    max_width: f32,
) {
    let galley = ui
        .painter()
        .layout_job(text_job(style, text, color, max_width, 1, Align::LEFT));
    paint_galley(ui.painter(), galley, x, center_y);
}

fn outline(rect: Rect, radii: CornerRadii) -> Vec<Pos2> {
    shapes::rounded_rect_outline(rect, radii)
}

/// Paint an inside 1 pt outline by shrinking the rect and the radii by half a point.
fn paint_border(painter: &Painter, rect: Rect, radii: CornerRadii, color: Color32) {
    let inset = rect.shrink(0.5);
    let radii = CornerRadii {
        nw: (radii.nw - 0.5).max(0.0),
        ne: (radii.ne - 0.5).max(0.0),
        sw: (radii.sw - 0.5).max(0.0),
        se: (radii.se - 0.5).max(0.0),
    };
    shapes::stroke_shape(painter, &outline(inset, radii), PathStroke::new(1.0, color));
}

fn decorate(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    radii: CornerRadii,
    content: Color32,
    enabled: bool,
) {
    if !enabled {
        return;
    }
    state_layer(ui, response, LayerShape::Rect(rect, radii), content);
    focus_ring_if_focused(ui, response, rect, radii, false);
}

fn enabled_response(ui: &mut Ui, size: Vec2, enabled: bool) -> Response {
    if enabled {
        ui.allocate_response(size, Sense::click())
    } else {
        ui.add_enabled_ui(false, |ui| ui.allocate_response(size, Sense::click()))
            .inner
    }
}

fn enabled_layout_box(
    ui: &mut Ui,
    size: Vec2,
    dense: bool,
    enabled: bool,
) -> crate::foundation::state::LayoutBox {
    if enabled {
        layout_box(ui, size, dense)
    } else {
        ui.add_enabled_ui(false, |ui| layout_box(ui, size, dense))
            .inner
    }
}

/// Draw a closure in an exact rect without letting it move the parent's cursor early.
fn draw_in_rect<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let layout = *ui.layout();
    let inner = ui.scope_dyn(
        UiBuilder::new().max_rect(rect).layout(layout),
        Box::new(add),
    );
    ui.advance_cursor_after_rect(rect);
    inner.inner
}

// ---------------------------------------------------------------------------
// Button

/// How a [`button`] is filled and inked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    /// `primary` container, `onPrimary` content.
    Filled,
    /// `secondaryContainer` container, `onSecondaryContainer` content.
    Tonal,
    /// No container, an `outlineVariant` border and `onSurfaceVariant` content.
    Outlined,
    /// No container, `primary` content, optionally recoloured.
    Text,
}

/// The two heights of a [`button`], 40 and 56 points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    /// 40 points tall, with 20 point corners.
    Small,
    /// 56 points tall, with 28 point corners.
    Medium,
}

/// Options for [`button`], porting `ExpressiveButton`'s parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonOpts {
    /// Filled, tonal, outlined or text.
    pub variant: ButtonVariant,
    /// Small (40) or medium (56).
    pub size: ButtonSize,
    /// An optional glyph before the label.
    pub leading: Option<Symbol>,
    /// Whether the leading glyph is filled; defaults to true.
    pub leading_filled: bool,
    /// An optional outlined glyph after the label.
    pub trailing: Option<Symbol>,
    /// Squared off while on, as a collection's Play button reads Pause.
    pub squared: bool,
    /// Whether the button reacts to input.
    pub enabled: bool,
    /// Overrides a text button's content, for example with `error`.
    pub content_color: Option<Color32>,
    /// Stretch to the available width and centre the content.
    pub fill_width: bool,
}

impl Default for ButtonOpts {
    fn default() -> Self {
        Self {
            variant: ButtonVariant::Filled,
            size: ButtonSize::Small,
            leading: None,
            leading_filled: true,
            trailing: None,
            squared: false,
            enabled: true,
            content_color: None,
            fill_width: false,
        }
    }
}

fn button_height(size: ButtonSize) -> f32 {
    match size {
        ButtonSize::Small => 40.0,
        ButtonSize::Medium => 56.0,
    }
}

fn button_side(opts: ButtonOpts, has_glyph: bool) -> f32 {
    let side = match opts.variant {
        ButtonVariant::Text => 12.0,
        _ if opts.size == ButtonSize::Medium => 24.0,
        _ => 16.0,
    };
    side - if has_glyph { 4.0 } else { 0.0 }
}

fn button_corner(size: ButtonSize, squared: bool) -> f32 {
    let height = button_height(size);
    if squared {
        match size {
            ButtonSize::Small => MEDIUM,
            ButtonSize::Medium => LARGE,
        }
    } else {
        height * 0.5
    }
}

fn button_glyph_size(size: ButtonSize) -> f32 {
    match size {
        ButtonSize::Small => 20.0,
        ButtonSize::Medium => 24.0,
    }
}

fn button_label_style(size: ButtonSize) -> TextStyle {
    match size {
        ButtonSize::Small => TextStyle::Button,
        ButtonSize::Medium => TextStyle::ButtonMedium,
    }
}

fn button_natural_width(opts: ButtonOpts, label_width: f32) -> f32 {
    let mut width = button_side(opts, opts.leading.is_some())
        + label_width
        + button_side(opts, opts.trailing.is_some());
    if opts.leading.is_some() {
        width += button_glyph_size(opts.size) + 8.0;
    }
    if opts.trailing.is_some() {
        width += button_glyph_size(opts.size) + 8.0;
    }
    width.max(58.0)
}

fn button_colors(opts: ButtonOpts, s: &Scheme) -> (Option<Color32>, Color32, Option<Color32>) {
    let content = opts.content_color.unwrap_or(match opts.variant {
        ButtonVariant::Filled => s.on_primary,
        ButtonVariant::Tonal => s.on_secondary_container,
        ButtonVariant::Outlined => s.on_surface_variant,
        ButtonVariant::Text => s.primary,
    });
    if !opts.enabled {
        let container = match opts.variant {
            ButtonVariant::Filled | ButtonVariant::Tonal => Some(alpha(s.on_surface, 0.12)),
            _ => None,
        };
        let disabled = match opts.variant {
            ButtonVariant::Filled | ButtonVariant::Tonal => disabled_content(s.on_surface),
            _ => disabled_content(s.on_surface),
        };
        let border = match opts.variant {
            ButtonVariant::Outlined => Some(s.outline_variant),
            _ => None,
        };
        return (container, disabled, border);
    }
    let container = match opts.variant {
        ButtonVariant::Filled => Some(s.primary),
        ButtonVariant::Tonal => Some(s.secondary_container),
        _ => None,
    };
    let border = match opts.variant {
        ButtonVariant::Outlined => Some(s.outline_variant),
        _ => None,
    };
    (container, content, border)
}

/// Draw `ExpressiveButton`: a labelled filled, tonal, outlined or text button.
///
/// `clicked()` on the response means the button was pressed by pointer, Enter or Space.
pub fn button(ui: &mut Ui, text: &str, opts: ButtonOpts) -> Response {
    let scheme = scheme(ui);
    let (container, content, border) = button_colors(opts, &scheme);
    let height = button_height(opts.size);
    let style = button_label_style(opts.size);
    let glyph_size = button_glyph_size(opts.size);
    let label_width = text_width(ui, style, text);
    let natural = button_natural_width(opts, label_width);
    let width = if opts.fill_width {
        natural.max(ui.available_width())
    } else {
        natural.min(ui.available_width())
    };
    let response = enabled_response(ui, vec2(width, height), opts.enabled);
    let rect = response.rect;
    let corner = spring(
        ui.ctx(),
        response.id.with("button_corner"),
        button_corner(opts.size, opts.squared),
        FAST_SPATIAL,
    );
    let radii = CornerRadii::same(corner);
    if let Some(fill) = container {
        shapes::paint_filled(ui.painter(), &outline(rect, radii), fill);
    }
    if let Some(border) = border {
        paint_border(ui.painter(), rect, radii, border);
    }
    decorate(ui, &response, rect, radii, content, opts.enabled);

    let mut content_width = label_width;
    if opts.leading.is_some() {
        content_width += glyph_size + 8.0;
    }
    if opts.trailing.is_some() {
        content_width += glyph_size + 8.0;
    }
    let mut x = if opts.fill_width {
        rect.center().x - content_width * 0.5
    } else {
        rect.left() + button_side(opts, opts.leading.is_some())
    };
    let center_y = rect.center().y;
    if let Some(symbol) = opts.leading {
        paint_symbol(
            ui,
            symbol,
            glyph_size,
            opts.leading_filled,
            content,
            x,
            center_y,
        );
        x += glyph_size + 8.0;
    }
    paint_label(
        ui,
        text,
        style,
        content,
        x,
        center_y,
        label_width.min(width),
    );
    x += label_width;
    if let Some(symbol) = opts.trailing {
        paint_symbol(ui, symbol, glyph_size, false, content, x + 8.0, center_y);
    }
    response
}

// ---------------------------------------------------------------------------
// Icon button

/// The container of an [`icon_button`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButtonVariant {
    /// No container, the standard icon tint.
    Standard,
    /// A `primary` container.
    Filled,
    /// A `secondaryContainer` container.
    Tonal,
    /// No container and a 1 pt `outlineVariant` border.
    Outlined,
}

/// The visual width of an [`icon_button`]; the height follows `medium`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconButtonWidth {
    /// 32 regular, 48 medium.
    Narrow,
    /// 40 regular, 56 medium.
    Default,
    /// 52 regular, 72 medium.
    Wide,
}

/// Options for [`icon_button`], porting `ExpressiveIconButton`'s parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconButtonOpts {
    /// Standard, filled, tonal or outlined.
    pub variant: IconButtonVariant,
    /// Use the medium (56 tall) size.
    pub medium: bool,
    /// Narrow, default or wide.
    pub width: IconButtonWidth,
    /// Draw the filled instance of the glyph.
    pub filled: bool,
    /// Whether the button reacts to input.
    pub enabled: bool,
    /// Replace the glyph colour.
    pub tint: Option<Color32>,
    /// The glyph's square size, 24 by default.
    pub icon_size: f32,
    /// Drop the 48 point layout box, so the box equals the visual.
    pub dense: bool,
}

impl Default for IconButtonOpts {
    fn default() -> Self {
        Self {
            variant: IconButtonVariant::Standard,
            medium: false,
            width: IconButtonWidth::Default,
            filled: false,
            enabled: true,
            tint: None,
            icon_size: 24.0,
            dense: false,
        }
    }
}

fn icon_button_visual(medium: bool, width: IconButtonWidth) -> Vec2 {
    let height = if medium { 56.0 } else { 40.0 };
    let w = match width {
        IconButtonWidth::Narrow => {
            if medium {
                48.0
            } else {
                32.0
            }
        }
        IconButtonWidth::Default => height,
        IconButtonWidth::Wide => {
            if medium {
                72.0
            } else {
                52.0
            }
        }
    };
    vec2(w, height)
}

fn icon_button_colors(
    opts: IconButtonOpts,
    tint: Color32,
    s: &Scheme,
) -> (Option<Color32>, Color32) {
    let content = opts.tint.unwrap_or(match opts.variant {
        IconButtonVariant::Filled => s.on_primary,
        IconButtonVariant::Tonal => s.on_secondary_container,
        IconButtonVariant::Standard | IconButtonVariant::Outlined => tint,
    });
    if !opts.enabled {
        return match opts.variant {
            IconButtonVariant::Filled | IconButtonVariant::Tonal => (
                Some(alpha(s.on_surface, 0.12)),
                disabled_content(s.on_surface),
            ),
            IconButtonVariant::Standard | IconButtonVariant::Outlined => {
                (None, disabled_content(content))
            }
        };
    }
    let container = match opts.variant {
        IconButtonVariant::Filled => Some(s.primary),
        IconButtonVariant::Tonal => Some(s.secondary_container),
        IconButtonVariant::Standard | IconButtonVariant::Outlined => None,
    };
    (container, content)
}

/// Draw `ExpressiveIconButton`: a glyph in a 48 point layout box with a tooltip.
///
/// The response's `clicked()` means the icon was pressed by pointer, Enter or Space.
pub fn icon_button(
    ui: &mut Ui,
    symbol: Symbol,
    description: &str,
    opts: IconButtonOpts,
) -> Response {
    let tint = icon_tint(ui);
    let (container, content) = icon_button_colors(opts, tint, &scheme(ui));
    let visual_size = icon_button_visual(opts.medium, opts.width);
    let boxed = enabled_layout_box(ui, visual_size, opts.dense, opts.enabled);
    let response = boxed.response;
    let visual = boxed.visual;
    let radii = CornerRadii::same(shapes::pill_radius(visual));
    if let Some(fill) = container {
        shapes::paint_filled(ui.painter(), &outline(visual, radii), fill);
    }
    if opts.variant == IconButtonVariant::Outlined {
        paint_border(ui.painter(), visual, radii, scheme(ui).outline_variant);
    }
    decorate(ui, &response, visual, radii, content, opts.enabled);
    paint_symbol(
        ui,
        symbol,
        opts.icon_size,
        opts.filled,
        content,
        visual.center().x - opts.icon_size * 0.5,
        visual.center().y,
    );
    if opts.enabled && !description.is_empty() {
        tooltip(&response, description, None);
    }
    response
}

// ---------------------------------------------------------------------------
// Toggle button

/// Options for [`toggle_button`], porting `ExpressiveToggleButton`'s parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleOpts {
    /// Use the medium (56 tall) size.
    pub medium: bool,
    /// Narrow, default or wide.
    pub width: IconButtonWidth,
    /// Take the tonal container while off.
    pub tonal_when_off: bool,
    /// Whether the toggle reacts to input.
    pub enabled: bool,
}

impl Default for ToggleOpts {
    fn default() -> Self {
        Self {
            medium: false,
            width: IconButtonWidth::Default,
            tonal_when_off: false,
            enabled: true,
        }
    }
}

fn toggle_corner(height: f32, checked: bool) -> f32 {
    if checked {
        shapes::on_corner(height)
    } else {
        height * 0.5
    }
}

struct ToggleColors {
    container: Option<Color32>,
    content: Color32,
}

fn toggle_colors(
    opts: ToggleOpts,
    checked: bool,
    tint: Color32,
    s: &Scheme,
    on: f32,
    off_tonal: f32,
) -> ToggleColors {
    if !opts.enabled {
        return if checked || opts.tonal_when_off {
            ToggleColors {
                container: Some(alpha(s.on_surface, 0.12)),
                content: disabled_content(s.on_surface),
            }
        } else {
            ToggleColors {
                container: None,
                content: disabled_content(tint),
            }
        };
    }
    let quiet = mix(Color32::TRANSPARENT, s.secondary_container, off_tonal);
    let container = mix(quiet, s.primary, on);
    let container = (container.a() > 0).then_some(container);
    let content = mix(
        mix(tint, s.on_secondary_container, off_tonal),
        s.on_primary,
        on,
    );
    ToggleColors { container, content }
}

/// Draw `ExpressiveToggleButton`: a round off control that squares off when on.
///
/// The response's `clicked()` means "toggle"; the caller owns the checked state.
pub fn toggle_button(
    ui: &mut Ui,
    symbol: Symbol,
    checked: bool,
    description: &str,
    opts: ToggleOpts,
) -> Response {
    let tint = icon_tint(ui);
    let s = scheme(ui);
    let visual_size = icon_button_visual(opts.medium, opts.width);
    let boxed = enabled_layout_box(ui, visual_size, false, opts.enabled);
    let response = boxed.response;
    let visual = boxed.visual;
    let id = response.id;
    let on = spring(
        ui.ctx(),
        id.with("toggle_on"),
        if checked { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );
    let off_tonal = spring(
        ui.ctx(),
        id.with("toggle_off_tonal"),
        if opts.tonal_when_off && !checked {
            1.0
        } else {
            0.0
        },
        FAST_EFFECTS,
    );
    let colors = toggle_colors(opts, checked, tint, &s, on, off_tonal);
    let corner = spring(
        ui.ctx(),
        id.with("toggle_corner"),
        toggle_corner(visual_size.y, checked),
        FAST_SPATIAL,
    );
    let radii = CornerRadii::same(corner);
    if let Some(container) = colors.container {
        shapes::paint_filled(ui.painter(), &outline(visual, radii), container);
    }
    decorate(ui, &response, visual, radii, colors.content, opts.enabled);
    let size = 24.0;
    paint_symbol(
        ui,
        symbol,
        size,
        checked,
        colors.content,
        visual.center().x - size * 0.5,
        visual.center().y,
    );
    if opts.enabled && !description.is_empty() {
        tooltip(&response, description, None);
    }
    response
}

// ---------------------------------------------------------------------------
// Heart

#[derive(Clone, Copy, Debug)]
struct HeartState {
    shown: bool,
}

/// Draw `HeartButton`: a 40 point circle in a 48 point box, filled in `primary` when liked.
///
/// The response's `clicked()` toggles the like. Its tooltip is the like or unlike action.
pub fn heart_button(ui: &mut Ui, favourite: bool, enabled: bool) -> Response {
    let description = heart_description(favourite, None);
    heart_button_with_description(ui, favourite, enabled, &description)
}

/// Draw [`heart_button`] with a supplied tooltip, for the current song's ⌘L shortcut.
pub fn heart_button_with_description(
    ui: &mut Ui,
    favourite: bool,
    enabled: bool,
    description: &str,
) -> Response {
    let state_id = ui.next_auto_id().with(HEART_ID);
    let previous = ui.ctx().data(|data| data.get_temp::<HeartState>(state_id));
    let changed = previous.is_some_and(|state| state.shown != favourite);
    ui.ctx()
        .data_mut(|data| data.insert_temp(state_id, HeartState { shown: favourite }));
    let pop_id = state_id.with("pop");
    if changed {
        set_spring(ui.ctx(), pop_id, 0.8);
    }
    let scale = spring(ui.ctx(), pop_id, 1.0, FAST_SPATIAL);

    let s = scheme(ui);
    let content = if favourite { s.primary } else { icon_tint(ui) };
    let content = if enabled {
        content
    } else {
        disabled_content(content)
    };
    let boxed = enabled_layout_box(ui, Vec2::splat(40.0), false, enabled);
    let response = boxed.response;
    let visual = boxed.visual;
    let radii = CornerRadii::same(shapes::pill_radius(visual));
    decorate(ui, &response, visual, radii, content, enabled);
    let size = 24.0 * scale;
    paint_symbol(
        ui,
        Symbol::Favorite,
        size,
        favourite,
        content,
        visual.center().x - size * 0.5,
        visual.center().y,
    );
    if enabled && !description.is_empty() {
        tooltip(&response, description, None);
    }
    response
}

// ---------------------------------------------------------------------------
// Button group

type GroupItemFn<'a> = dyn FnOnce(&mut Ui) -> Response + 'a;

struct GroupItem<'a> {
    weight: f32,
    add: Box<GroupItemFn<'a>>,
}

/// The scope passed to [`button_group`]'s closure. See [`ButtonGroup::item`].
pub struct ButtonGroup<'a> {
    items: Vec<GroupItem<'a>>,
}

impl<'a> ButtonGroup<'a> {
    /// Add one button to the group with a share of the row when `fill` is set.
    pub fn item(&mut self, weight: f32, add: impl FnOnce(&mut Ui) -> Response + 'a) {
        self.items.push(GroupItem {
            weight: weight.max(0.0),
            add: Box::new(add),
        });
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct GroupItemState {
    pressed: bool,
    natural: f32,
}

/// Split `available` between weights, rounding each share and leaving the remainder on the last.
fn distribute(available: f32, count: usize, weights: &[f32]) -> Vec<f32> {
    if count == 0 {
        return Vec::new();
    }
    let total: f32 = weights.iter().sum();
    let available = available.max(0.0);
    if total <= 0.0 {
        return vec![0.0; count];
    }
    let mut widths = Vec::with_capacity(count);
    let mut used = 0.0;
    for weight in &weights[..count - 1] {
        let w = (available * weight / total).round();
        widths.push(w);
        used += w;
    }
    widths.push((available - used).max(0.0));
    widths
}

fn is_held(ui: &Ui, response: &Response) -> bool {
    response.is_pointer_button_down_on()
        || (response.has_focus()
            && ui.input(|input| input.key_down(Key::Space) || input.key_down(Key::Enter)))
}

/// Draw `ButtonGroup`: buttons `spacing` apart that widen the one being pressed.
///
/// With `fill`, the items share the row by weight; otherwise each keeps its natural width.
pub fn button_group<'a>(
    ui: &mut Ui,
    fill: bool,
    spacing: f32,
    add: impl FnOnce(&mut ButtonGroup<'a>),
) -> Response {
    let mut group = ButtonGroup { items: Vec::new() };
    add(&mut group);
    let ctx = ui.ctx().clone();
    let id = ui.next_auto_id();
    let states: Vec<GroupItemState> = (0..group.items.len())
        .map(|index| {
            let state = ctx.data(|data| {
                data.get_temp::<GroupItemState>(id.with(index))
                    .unwrap_or_default()
            });
            if state.natural > 0.0 {
                state
            } else {
                GroupItemState {
                    pressed: state.pressed,
                    natural: 58.0,
                }
            }
        })
        .collect();
    let factors: Vec<f32> = states
        .iter()
        .enumerate()
        .map(|(index, state)| {
            spring(
                &ctx,
                id.with(index).with("factor"),
                if state.pressed { 1.15 } else { 1.0 },
                FAST_SPATIAL,
            )
        })
        .collect();
    let count = group.items.len();
    let gaps = spacing.max(0.0) * count.saturating_sub(1) as f32;
    let row_width = ui.available_width().max(0.0);
    let weights: Vec<f32> = if fill {
        group
            .items
            .iter()
            .zip(factors.iter())
            .map(|(item, factor)| item.weight * factor)
            .collect()
    } else {
        group
            .items
            .iter()
            .zip(states.iter().zip(factors.iter()))
            .map(|(_, (state, factor))| state.natural * factor)
            .collect()
    };
    let widths = if fill {
        distribute(row_width - gaps, count, &weights)
    } else {
        distribute(widths_sum(&weights, row_width - gaps), count, &weights)
    };
    let total_width: f32 = widths.iter().sum::<f32>() + gaps;
    let row = ui.allocate_response(vec2(total_width, 56.0), Sense::hover());
    let mut x = row.rect.left();
    let mut pressed = Vec::with_capacity(count);
    for (index, (item, width)) in group.items.into_iter().zip(widths.iter()).enumerate() {
        let rect = Rect::from_min_size(pos2(x, row.rect.center().y - 28.0), vec2(*width, 56.0));
        let inner = draw_in_rect(ui, rect, |ui| (item.add)(ui));
        let held = is_held(ui, &inner);
        pressed.push(held);
        let natural = inner
            .intrinsic_size()
            .map_or(inner.rect.width(), |size| size.x)
            / factors[index].max(0.01);
        ctx.data_mut(|data| {
            data.insert_temp(
                id.with(index),
                GroupItemState {
                    pressed: held,
                    natural,
                },
            )
        });
        x += *width + spacing.max(0.0);
    }
    row
}

fn widths_sum(weights: &[f32], cap: f32) -> f32 {
    let total: f32 = weights.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    total.min(cap.max(0.0))
}

// ---------------------------------------------------------------------------
// FABs

/// Draw `ExpressiveFab`: a 56 point FAB with 16 point corners and elevation level 3.
///
/// `primary` swaps `primaryContainer` for `primary`. The tooltip is the description.
pub fn fab(ui: &mut Ui, symbol: Symbol, description: &str, primary: bool) -> Response {
    let s = scheme(ui);
    let container = if primary {
        s.primary
    } else {
        s.primary_container
    };
    let content = if primary {
        s.on_primary
    } else {
        s.on_primary_container
    };
    let boxed = layout_box(ui, Vec2::splat(56.0), false);
    let response = boxed.response;
    let rect = boxed.visual;
    let radii = CornerRadii::same(LARGE);
    paint_elevation(ui.painter(), rect, radii.to_egui(), Elevation::Level3);
    shapes::paint_filled(ui.painter(), &outline(rect, radii), container);
    decorate(ui, &response, rect, radii, content, true);
    let size = 24.0;
    paint_symbol(
        ui,
        symbol,
        size,
        false,
        content,
        rect.center().x - size * 0.5,
        rect.center().y,
    );
    if !description.is_empty() {
        tooltip(&response, description, None);
    }
    response
}

fn extended_fab_width(label_width: f32) -> f32 {
    (16.0 + 24.0 + 12.0 + label_width + 20.0).max(80.0)
}

/// Draw `ExpressiveExtendedFab`: a 56 tall FAB that shrinks to its glyph when collapsed.
///
/// The width moves on `DEFAULT_SPATIAL` and the label fades on `FAST_EFFECTS`. Its tooltip while
/// collapsed is the label.
pub fn extended_fab(ui: &mut Ui, text: &str, symbol: Symbol, expanded: bool) -> Response {
    let s = scheme(ui);
    let label_width = text_width(ui, TextStyle::FabLabel, text);
    let target = if expanded {
        extended_fab_width(label_width)
    } else {
        56.0
    };
    let id = ui.next_auto_id();
    let width = spring(ui.ctx(), id.with("width"), target, DEFAULT_SPATIAL);
    let label_alpha = spring(
        ui.ctx(),
        id.with("label"),
        if expanded { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );
    let response = enabled_response(ui, vec2(width, 56.0), true);
    let rect = response.rect;
    let radii = CornerRadii::same(LARGE);
    let content = s.on_primary_container;
    paint_elevation(ui.painter(), rect, radii.to_egui(), Elevation::Level3);
    shapes::paint_filled(ui.painter(), &outline(rect, radii), s.primary_container);
    decorate(ui, &response, rect, radii, content, true);
    let glyph = 24.0;
    let label_x = if expanded {
        16.0
    } else {
        (width - glyph) * 0.5
    };
    paint_symbol(
        ui,
        symbol,
        glyph,
        false,
        content,
        rect.left() + label_x,
        rect.center().y,
    );
    if label_alpha > 0.0 {
        let label = alpha(content, label_alpha);
        paint_label(
            ui,
            text,
            TextStyle::FabLabel,
            label,
            rect.left() + 16.0 + glyph + 12.0,
            rect.center().y,
            label_width,
        );
    }
    if !expanded && !text.is_empty() {
        tooltip(&response, text, None);
    }
    response
}

// ---------------------------------------------------------------------------
// Split button

/// The two halves of a [`split_button`].
#[derive(Debug)]
pub struct SplitResponse {
    /// The action half.
    pub action: Response,
    /// The menu half, whose click opens the menu under the whole button.
    pub menu: Response,
}

fn split_action_width(label_width: f32, leading: bool) -> f32 {
    16.0 + if leading { 20.0 + 8.0 } else { 0.0 } + label_width + 12.0
}

/// Draw `SplitButton`: an action and its menu, 2 points apart on the tonal container.
pub fn split_button(
    ui: &mut Ui,
    text: &str,
    menu_description: &str,
    leading: Option<Symbol>,
) -> SplitResponse {
    let s = scheme(ui);
    let label_width = text_width(ui, TextStyle::Button, text);
    let action_width = split_action_width(label_width, leading.is_some());
    let total = action_width + shapes::GROUP_GAP + 42.0;
    let left = ui.available_rect_before_wrap().left();
    let top = ui.available_rect_before_wrap().top();
    let action_rect = Rect::from_min_size(pos2(left, top), vec2(action_width, 40.0));
    let menu_rect = Rect::from_min_size(
        pos2(left + action_width + shapes::GROUP_GAP, top),
        vec2(42.0, 40.0),
    );
    let action = ui.allocate_rect(action_rect, Sense::click());
    let menu = ui.allocate_rect(menu_rect, Sense::click());
    let content = s.on_secondary_container;
    let action_radii = CornerRadii {
        nw: 20.0,
        ne: shapes::EXTRA_SMALL,
        sw: 20.0,
        se: shapes::EXTRA_SMALL,
    };
    let menu_radii = CornerRadii {
        nw: shapes::EXTRA_SMALL,
        ne: 20.0,
        sw: shapes::EXTRA_SMALL,
        se: 20.0,
    };
    let total_rect = Rect::from_min_size(pos2(left, top), vec2(total, 40.0));
    let _ = total_rect;
    for (rect, radii, response) in [
        (action_rect, action_radii, &action),
        (menu_rect, menu_radii, &menu),
    ] {
        shapes::paint_filled(ui.painter(), &outline(rect, radii), s.secondary_container);
        decorate(ui, response, rect, radii, content, true);
    }
    let mut x = action_rect.left() + 16.0;
    if let Some(symbol) = leading {
        paint_symbol(ui, symbol, 20.0, false, content, x, action_rect.center().y);
        x += 20.0 + 8.0;
    }
    paint_label(
        ui,
        text,
        TextStyle::Button,
        content,
        x,
        action_rect.center().y,
        label_width,
    );
    let size = 20.0;
    paint_symbol(
        ui,
        Symbol::KeyboardArrowDown,
        size,
        false,
        content,
        menu_rect.center().x - size * 0.5,
        menu_rect.center().y,
    );
    if !menu_description.is_empty() {
        tooltip(&menu, menu_description, None);
    }
    SplitResponse { action, menu }
}

// ---------------------------------------------------------------------------
// Floating toolbar and the icon tint scope

/// Set the glyph colour of standard icon buttons, toggles that are off and the off heart inside.
///
/// Outside any scope the tint is `onSurfaceVariant`. This ports `LocalStandardIconTint`.
pub fn with_icon_tint<R>(ui: &mut Ui, tint: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    ctx.data_mut(|data| {
        let mut stack = data.get_temp::<Vec<Color32>>(tint_id()).unwrap_or_default();
        stack.push(tint);
        data.insert_temp(tint_id(), stack);
    });
    let result = add(ui);
    ctx.data_mut(|data| {
        if let Some(mut stack) = data.get_temp::<Vec<Color32>>(tint_id()) {
            stack.pop();
            if stack.is_empty() {
                data.remove::<Vec<Color32>>(tint_id());
            } else {
                data.insert_temp(tint_id(), stack);
            }
        }
    });
    result
}

/// Draw `FloatingToolbar`: a pill holding icon buttons, with a shadow when floating.
///
/// The toolbar is as wide as it is given; its children are centred vertically with equal gaps.
pub fn floating_toolbar(
    ui: &mut Ui,
    vibrant: bool,
    floating: bool,
    height: f32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let height = if height > 0.0 { height } else { 64.0 };
    let s = scheme(ui);
    let container = if vibrant {
        s.primary_container
    } else {
        s.surface_container_high
    };
    let content = if vibrant {
        s.on_primary_container
    } else {
        s.on_surface_variant
    };
    let response =
        ui.allocate_response(vec2(ui.available_width().max(0.0), height), Sense::hover());
    let rect = response.rect;
    let radii = CornerRadii::same(shapes::pill_radius(rect));
    if floating {
        paint_elevation(ui.painter(), rect, radii.to_egui(), Elevation::Level3);
    }
    shapes::paint_filled(ui.painter(), &outline(rect, radii), container);
    let inner = rect.shrink(8.0);
    let mut add = Some(add);
    draw_in_rect(ui, inner, |ui| {
        with_icon_tint(ui, content, |ui| {
            ui.horizontal_centered(|ui| {
                let previous = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = space::CHIP_GAP;
                if let Some(add) = add.take() {
                    add(ui);
                }
                ui.spacing_mut().item_spacing.x = previous;
            });
        });
    });
    ui.advance_cursor_after_rect(response.rect);
    response
}

// ---------------------------------------------------------------------------

/// The description of a heart tooltip, including the shortcut when the caller supplies it.
pub fn heart_description(favourite: bool, shortcut: Option<&str>) -> String {
    let base = if favourite {
        "Remove from favourites"
    } else {
        "Add to favourites"
    };
    match shortcut {
        Some(key) => format!("{base} {}", command_shortcut(key)),
        None => base.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::scheme_scope::set_app_scheme;
    use crate::foundation::state::DISABLED_ALPHA;
    use crate::theme;
    use egui::{Event, PointerButton, RawInput};

    fn frame(ui_size: Vec2, add: impl FnOnce(&mut Ui)) {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut add = Some(add);
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), ui_size)),
                ..Default::default()
            },
            |ui| {
                if let Some(add) = add.take() {
                    egui::CentralPanel::default().show(ui, |ui| add(ui));
                }
            },
        )
        .drop_without_applying_deltas();
    }

    fn click(ctx: &Context, rect: Rect) -> bool {
        let pos = rect.center();
        let input = |events: Vec<Event>| RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            events,
            ..Default::default()
        };
        let events = |pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        ctx.run_ui(input(events(true)), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = button(ui, "Click", ButtonOpts::default());
            });
        })
        .drop_without_applying_deltas();
        let mut clicked = false;
        ctx.run_ui(input(events(false)), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                clicked = button(ui, "Click", ButtonOpts::default()).clicked();
            });
        })
        .drop_without_applying_deltas();
        clicked
    }

    #[test]
    fn button_metrics_follow_the_table() {
        assert_eq!(button_height(ButtonSize::Small), 40.0);
        assert_eq!(button_height(ButtonSize::Medium), 56.0);
        assert_eq!(button_corner(ButtonSize::Small, false), 20.0);
        assert_eq!(button_corner(ButtonSize::Medium, false), 28.0);
        assert_eq!(button_corner(ButtonSize::Small, true), 12.0);
        assert_eq!(button_corner(ButtonSize::Medium, true), 16.0);
        assert_eq!(button_glyph_size(ButtonSize::Small), 20.0);
        assert_eq!(button_glyph_size(ButtonSize::Medium), 24.0);
        assert_eq!(button_side(ButtonOpts::default(), false), 16.0);
        assert_eq!(button_side(ButtonOpts::default(), true), 12.0);
        assert_eq!(
            button_side(
                ButtonOpts {
                    variant: ButtonVariant::Text,
                    ..Default::default()
                },
                false
            ),
            12.0
        );
        assert_eq!(
            button_side(
                ButtonOpts {
                    size: ButtonSize::Medium,
                    ..Default::default()
                },
                true
            ),
            20.0
        );
    }

    #[test]
    fn natural_button_width_includes_glyphs_and_padding() {
        assert_eq!(button_natural_width(ButtonOpts::default(), 60.0), 92.0);
        let opts = ButtonOpts {
            leading: Some(Symbol::PlayArrow),
            trailing: Some(Symbol::ChevronRight),
            ..Default::default()
        };
        assert_eq!(button_natural_width(opts, 60.0), 140.0);
        assert_eq!(button_natural_width(ButtonOpts::default(), 2.0), 58.0);
    }

    #[test]
    fn button_roles_and_disabled_colours() {
        let s = Scheme::app(false);
        let (container, content, border) = button_colors(ButtonOpts::default(), &s);
        assert_eq!(container, Some(s.primary));
        assert_eq!(content, s.on_primary);
        assert_eq!(border, None);
        let (container, content, _) = button_colors(
            ButtonOpts {
                variant: ButtonVariant::Tonal,
                ..Default::default()
            },
            &s,
        );
        assert_eq!(container, Some(s.secondary_container));
        assert_eq!(content, s.on_secondary_container);
        let (container, _, border) = button_colors(
            ButtonOpts {
                variant: ButtonVariant::Outlined,
                ..Default::default()
            },
            &s,
        );
        assert_eq!(container, None);
        assert_eq!(border, Some(s.outline_variant));
        let (container, content, _) = button_colors(
            ButtonOpts {
                variant: ButtonVariant::Text,
                content_color: Some(s.error),
                ..Default::default()
            },
            &s,
        );
        assert_eq!(container, None);
        assert_eq!(content, s.error);
        let (container, content, _) = button_colors(
            ButtonOpts {
                enabled: false,
                ..Default::default()
            },
            &s,
        );
        assert_eq!(container, Some(alpha(s.on_surface, 0.12)));
        assert_eq!(content.a(), (255.0 * DISABLED_ALPHA).round() as u8);
    }

    #[test]
    fn icon_button_boxes_and_colours() {
        assert_eq!(
            icon_button_visual(false, IconButtonWidth::Narrow),
            vec2(32.0, 40.0)
        );
        assert_eq!(
            icon_button_visual(false, IconButtonWidth::Default),
            vec2(40.0, 40.0)
        );
        assert_eq!(
            icon_button_visual(false, IconButtonWidth::Wide),
            vec2(52.0, 40.0)
        );
        assert_eq!(
            icon_button_visual(true, IconButtonWidth::Narrow),
            vec2(48.0, 56.0)
        );
        assert_eq!(
            icon_button_visual(true, IconButtonWidth::Default),
            vec2(56.0, 56.0)
        );
        assert_eq!(
            icon_button_visual(true, IconButtonWidth::Wide),
            vec2(72.0, 56.0)
        );
        let s = Scheme::app(false);
        let (container, content) =
            icon_button_colors(IconButtonOpts::default(), s.on_surface_variant, &s);
        assert_eq!(container, None);
        assert_eq!(content, s.on_surface_variant);
        let (container, content) = icon_button_colors(
            IconButtonOpts {
                variant: IconButtonVariant::Filled,
                ..Default::default()
            },
            s.on_surface_variant,
            &s,
        );
        assert_eq!(container, Some(s.primary));
        assert_eq!(content, s.on_primary);
        let (container, _) = icon_button_colors(
            IconButtonOpts {
                variant: IconButtonVariant::Tonal,
                enabled: false,
                ..Default::default()
            },
            s.on_surface_variant,
            &s,
        );
        assert_eq!(container, Some(alpha(s.on_surface, 0.12)));
    }

    #[test]
    fn toggle_corner_and_colours() {
        assert_eq!(toggle_corner(40.0, false), 20.0);
        assert_eq!(toggle_corner(40.0, true), 12.0);
        assert_eq!(toggle_corner(56.0, true), 16.0);
        let s = Scheme::app(false);
        let off = toggle_colors(
            ToggleOpts::default(),
            false,
            s.on_surface_variant,
            &s,
            0.0,
            0.0,
        );
        assert_eq!(off.container, None);
        assert_eq!(off.content, s.on_surface_variant);
        let off = toggle_colors(
            ToggleOpts {
                tonal_when_off: true,
                ..Default::default()
            },
            false,
            s.on_surface_variant,
            &s,
            0.0,
            1.0,
        );
        assert_eq!(off.container, Some(s.secondary_container));
        assert_eq!(off.content, s.on_secondary_container);
        let on = toggle_colors(
            ToggleOpts::default(),
            true,
            s.on_surface_variant,
            &s,
            1.0,
            0.0,
        );
        assert_eq!(on.container, Some(s.primary));
        assert_eq!(on.content, s.on_primary);
    }

    #[test]
    fn distribution_keeps_the_full_row() {
        assert_eq!(distribute(100.0, 2, &[1.0, 1.0]), vec![50.0, 50.0]);
        assert_eq!(distribute(101.0, 2, &[1.0, 1.0]), vec![51.0, 50.0]);
        assert_eq!(
            distribute(100.0, 3, &[2.0, 1.0, 1.0]),
            vec![50.0, 25.0, 25.0]
        );
        assert!(distribute(10.0, 0, &[]).is_empty());
    }

    #[test]
    fn split_and_fab_geometry() {
        assert_eq!(split_action_width(60.0, false), 88.0);
        assert_eq!(split_action_width(60.0, true), 116.0);
        assert_eq!(extended_fab_width(60.0), 132.0);
        assert_eq!(extended_fab_width(0.0), 80.0);
    }

    #[test]
    fn heart_tooltip_names_the_action() {
        assert_eq!(heart_description(false, None), "Add to favourites");
        assert_eq!(heart_description(true, None), "Remove from favourites");
    }

    #[test]
    fn button_uses_the_spec_layout_box() {
        let mut clicked = false;
        frame(vec2(800.0, 600.0), |ui| {
            let label = text_width(ui, TextStyle::Button, "Save");
            let response = button(ui, "Save", ButtonOpts::default());
            assert_eq!(response.rect.size(), vec2(32.0 + label, 40.0));
            clicked = response.clicked();
        });
        assert!(!clicked);
    }

    #[test]
    fn clicking_a_button_returns_clicked() {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut rect = Rect::NOTHING;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    rect = button(ui, "Click", ButtonOpts::default()).rect;
                });
            },
        )
        .drop_without_applying_deltas();
        assert!(click(&ctx, rect));
    }

    fn click_draw(ctx: &Context, rect: Rect, add: impl Fn(&mut Ui) -> Response) -> bool {
        let pos = rect.center();
        let input = |pressed| RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        ctx.run_ui(input(true), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = add(ui);
            });
        })
        .drop_without_applying_deltas();
        let mut clicked = false;
        ctx.run_ui(input(false), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                clicked = add(ui).clicked();
            });
        })
        .drop_without_applying_deltas();
        clicked
    }

    #[test]
    fn every_control_clicks_by_pointer() {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut rect = Rect::NOTHING;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    rect = button(ui, "First", ButtonOpts::default()).rect;
                });
            },
        )
        .drop_without_applying_deltas();
        // The first widget's rect is reused below; each control is drawn alone in its own frame.
        let centered = |size: Vec2| Rect::from_center_size(rect.center(), size);
        assert!(click_draw(&ctx, centered(vec2(92.0, 40.0)), |ui| button(
            ui,
            "First",
            ButtonOpts::default()
        )));
        assert!(click_draw(&ctx, centered(Vec2::splat(48.0)), |ui| {
            icon_button(ui, Symbol::Add, "Add", IconButtonOpts::default())
        }));
        assert!(click_draw(&ctx, centered(Vec2::splat(48.0)), |ui| {
            toggle_button(ui, Symbol::Check, false, "Shuffle", ToggleOpts::default())
        }));
        assert!(click_draw(&ctx, centered(Vec2::splat(48.0)), |ui| {
            heart_button(ui, false, true)
        }));
        assert!(click_draw(&ctx, centered(Vec2::splat(56.0)), |ui| {
            fab(ui, Symbol::Add, "New playlist", false)
        }));
        assert!(click_draw(&ctx, centered(vec2(56.0, 56.0)), |ui| {
            extended_fab(ui, "New playlist", Symbol::Add, false)
        }));
        let mut action_rect = Rect::NOTHING;
        let mut menu_rect = Rect::NOTHING;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let split = split_button(ui, "Play", "More", None);
                    action_rect = split.action.rect;
                    menu_rect = split.menu.rect;
                });
            },
        )
        .drop_without_applying_deltas();
        assert!(click_draw(&ctx, action_rect, |ui| {
            split_button(ui, "Play", "More", None).action
        }));
        assert!(click_draw(&ctx, menu_rect, |ui| {
            split_button(ui, "Play", "More", None).menu
        }));
    }

    #[test]
    fn a_disabled_button_does_not_click() {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut rect = Rect::NOTHING;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    rect = button(
                        ui,
                        "Disabled",
                        ButtonOpts {
                            enabled: false,
                            ..Default::default()
                        },
                    )
                    .rect;
                });
            },
        )
        .drop_without_applying_deltas();
        assert!(!click_draw(&ctx, rect, |ui| button(
            ui,
            "Disabled",
            ButtonOpts {
                enabled: false,
                ..Default::default()
            }
        )));
    }

    #[test]
    fn enter_and_space_activate_a_focused_button() {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let mut id = Id::NULL;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    id = button(ui, "Save", ButtonOpts::default()).id;
                });
            },
        )
        .drop_without_applying_deltas();
        ctx.memory_mut(|memory| memory.request_focus(id));
        for key in [Key::Enter, Key::Space] {
            let mut clicked = false;
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
                    events: vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        clicked = button(ui, "Save", ButtonOpts::default()).clicked();
                    });
                },
            )
            .drop_without_applying_deltas();
            assert!(clicked, "{key:?} should activate the focused button");
        }
    }

    #[test]
    fn icon_buttons_use_the_48_box_and_grow_for_medium() {
        frame(vec2(800.0, 600.0), |ui| {
            let response = icon_button(ui, Symbol::Add, "Add", IconButtonOpts::default());
            assert_eq!(response.rect.size(), Vec2::splat(48.0));
            let medium = icon_button(
                ui,
                Symbol::Add,
                "Add",
                IconButtonOpts {
                    medium: true,
                    width: IconButtonWidth::Wide,
                    ..Default::default()
                },
            );
            assert_eq!(medium.rect.size(), vec2(72.0, 56.0));
            let dense = icon_button(
                ui,
                Symbol::Add,
                "Add",
                IconButtonOpts {
                    dense: true,
                    ..Default::default()
                },
            );
            assert_eq!(dense.rect.size(), vec2(40.0, 40.0));
        });
    }

    #[test]
    fn toggles_hearts_and_fabs_have_their_boxes() {
        frame(vec2(800.0, 600.0), |ui| {
            let toggle = toggle_button(ui, Symbol::Check, false, "Shuffle", ToggleOpts::default());
            assert_eq!(toggle.rect.size(), Vec2::splat(48.0));
            let heart = heart_button(ui, true, true);
            assert_eq!(heart.rect.size(), Vec2::splat(48.0));
            let fab = fab(ui, Symbol::Add, "New playlist", false);
            assert_eq!(fab.rect.size(), Vec2::splat(56.0));
            let extended = extended_fab(ui, "New playlist", Symbol::Add, true);
            assert_eq!(extended.rect.height(), 56.0);
            assert!(extended.rect.width() >= 80.0);
            let collapsed = extended_fab(ui, "New playlist", Symbol::Add, false);
            assert_eq!(collapsed.rect.size(), vec2(56.0, 56.0));
        });
    }

    #[test]
    fn split_button_draws_two_halves() {
        frame(vec2(800.0, 600.0), |ui| {
            let split = split_button(ui, "Play", "More", Some(Symbol::PlayArrow));
            assert_eq!(split.action.rect.height(), 40.0);
            assert_eq!(split.menu.rect.height(), 40.0);
            assert_eq!(split.menu.rect.width(), 42.0);
            assert_eq!(split.menu.rect.left() - split.action.rect.right(), 2.0);
        });
    }

    #[test]
    fn group_items_fill_the_row() {
        frame(vec2(800.0, 600.0), |ui| {
            let row = button_group(ui, true, space::CHIP_GAP, |group| {
                group.item(1.0, |ui| {
                    button(
                        ui,
                        "One",
                        ButtonOpts {
                            fill_width: true,
                            ..Default::default()
                        },
                    )
                });
                group.item(2.0, |ui| {
                    button(
                        ui,
                        "Two",
                        ButtonOpts {
                            fill_width: true,
                            ..Default::default()
                        },
                    )
                });
            });
            assert_eq!(row.rect.width(), 800.0 - 16.0);
        });
    }

    #[test]
    fn a_non_filling_group_keeps_natural_widths() {
        let ctx = Context::default();
        theme::install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut widths = 0.0;
        for _ in 0..2 {
            ctx.run_ui(input.clone(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let row = button_group(ui, false, 8.0, |group| {
                        group.item(1.0, |ui| button(ui, "A", ButtonOpts::default()));
                        group.item(1.0, |ui| button(ui, "Longer label", ButtonOpts::default()));
                    });
                    widths = row.rect.width();
                });
            })
            .drop_without_applying_deltas();
        }
        assert!(widths > 96.0);
    }

    #[test]
    fn toolbar_and_tint_scope_draw_their_children() {
        frame(vec2(800.0, 600.0), |ui| {
            let toolbar = floating_toolbar(ui, false, true, 64.0, |ui| {
                icon_button(ui, Symbol::Add, "Add", IconButtonOpts::default());
                icon_button(ui, Symbol::Delete, "Delete", IconButtonOpts::default());
            });
            assert_eq!(toolbar.rect.height(), 64.0);
            let tint = icon_tint(ui);
            assert_eq!(tint, Scheme::app(false).on_surface_variant);
            with_icon_tint(ui, Color32::RED, |ui| {
                assert_eq!(icon_tint(ui), Color32::RED);
                with_icon_tint(ui, Color32::GREEN, |ui| {
                    assert_eq!(icon_tint(ui), Color32::GREEN);
                });
                assert_eq!(icon_tint(ui), Color32::RED);
            });
            assert_eq!(icon_tint(ui), tint);
        });
    }
}
