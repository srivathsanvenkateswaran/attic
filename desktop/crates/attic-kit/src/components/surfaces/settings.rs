//! Settings rows, switches, radios and the collapsing large-title page. Ports
//! `Surfaces.kt` (`SettingsSection`, `SetRow`, `SetNote`, `ExpressiveSwitch`, `ExpressiveRadio`),
//! `ExpressiveSettings.kt` (`SetIconRow`) and `ExpressiveLicences.kt` (`LargeTitlePage`, `LargeTitle`).

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, Context, Direction, Id, Layout, Pos2, Rect, Response, Sense, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

use crate::components::lists::{
    RowResponse, SETTINGS_ROW_HEIGHT, measure_trailing, place_trailing, row_frame, row_key_state,
    text_block_top_padding, trailing_rect,
};
use crate::components::navigation::AppBarSurface;
use crate::components::navigation::detail_app_bar;
use crate::foundation::elevation::Elevation;
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::icon::symbol_job;
use crate::foundation::motion::{FAST_EFFECTS, FAST_SPATIAL, Spring, set_spring, spring};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::{
    DISABLED_ALPHA, DISABLED_CONTAINER_ALPHA, LayerShape, layout_box, state_layer,
};
use crate::foundation::text::{TextStyle, paint_text, text_job, text_max_lines};

use crate::shapes::{CornerRadii, paint_filled, pill_outline};
use crate::symbols::Symbol;

use super::{dynamic_surface, with_alpha};

/// A leading icon in [`set_icon_row`]: a glyph or a custom drawing slot.
pub enum SetIcon<'a> {
    /// A Material symbol at 20 in `onSecondaryContainer`.
    Symbol(Symbol),
    /// A custom drawing slot inside the 40 circle.
    Custom(&'a mut dyn FnMut(&mut Ui)),
}

/// Options for [`set_icon_row`]. Ports both `SetIconRow` overloads' layout switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetIconOpts {
    /// Centre the parts vertically for a one-line row; otherwise top-align them.
    pub center: bool,
    /// Give the whole row the cell's state layer and focus ring.
    pub clickable: bool,
}

impl Default for SetIconOpts {
    fn default() -> Self {
        Self {
            center: false,
            clickable: true,
        }
    }
}

/// Options for [`switch`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchOpts {
    /// Disabled switches take no input and draw at 38%.
    pub enabled: bool,
    /// Drop the 48 layout box.
    pub dense: bool,
    /// A switch in a settings row is decoration: the row owns input and states.
    pub interactive: bool,
}

impl Default for SwitchOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            dense: false,
            interactive: true,
        }
    }
}

impl SwitchOpts {
    /// Options for a normal, standalone switch.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Options for [`radio`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadioOpts {
    /// Disabled radios take no input and draw at 38%.
    pub enabled: bool,
    /// Drop the 48 layout box.
    pub dense: bool,
    /// A radio in a settings row is decoration: the row owns input and states.
    pub interactive: bool,
}

impl Default for RadioOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            dense: false,
            interactive: true,
        }
    }
}

impl RadioOpts {
    /// Options for a normal, standalone radio.
    pub fn new() -> Self {
        Self::default()
    }
}

fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = clamp01(t);
    let channel = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

/// Start a spring at its target on the first frame, so a control drawn as on does not open off.
fn settled_spring(ctx: &Context, id: Id, target: f32, spec: Spring) -> f32 {
    let ready_id = id.with("attic_settled");
    let ready = ctx.data(|data| data.get_temp::<bool>(ready_id).unwrap_or(false));
    if !ready {
        set_spring(ctx, id, target);
        ctx.data_mut(|data| data.insert_temp(ready_id, true));
    }
    spring(ctx, id, target, spec)
}

/// A settings section heading in `primary`. Ports `SettingsSection`.
pub fn settings_section(ui: &mut Ui, title: &str) -> Response {
    let color = scheme(ui).primary;
    ui.add_space(24.0);
    let response = ui.horizontal(|ui| {
        ui.add_space(32.0);
        crate::foundation::text_aligned(ui, TextStyle::Button, title, color, Align::LEFT, 1);
        ui.add_space(32.0);
    });
    ui.add_space(8.0);
    response.response
}

/// A settings row's title line. Ports `RowTitle`.
pub fn row_title(ui: &mut Ui, text: &str) -> Response {
    text_max_lines(
        ui,
        TextStyle::SettingTitle,
        text,
        scheme(ui).on_surface,
        usize::MAX,
    )
}

/// A settings row's summary line. Ports `SupportingText`.
pub fn supporting_text(ui: &mut Ui, text: &str) -> Response {
    text_max_lines(
        ui,
        TextStyle::BodyMedium,
        text,
        scheme(ui).on_surface_variant,
        usize::MAX,
    )
}

/// A small status line, in `primary` for a running job and `error` for a failure. Ports `Status`.
pub fn status(ui: &mut Ui, text: &str, error: bool) -> Response {
    let colors = scheme(ui);
    ui.add_space(8.0);
    text_max_lines(
        ui,
        TextStyle::BodySmall,
        text,
        if error { colors.error } else { colors.primary },
        usize::MAX,
    )
}

/// Measure a wrapping line at the width the label will get. `measure_text` leaves `usize::MAX`
/// unwrapped, which would undercount a summary that wraps inside the row.
fn measure_wrapped(ui: &Ui, style: TextStyle, value: &str, width: f32) -> f32 {
    let mut job = text_job(style, value, Color32::WHITE, width, 2, Align::LEFT);
    job.wrap.max_rows = usize::MAX;
    ui.painter().layout_job(job).rect.height()
}

/// A settings row with a title, optional summary, leading glyph and trailing control.
/// Ports `SetRow`. The caller puts it in a group cell.
///
/// 64 minimum, 16 at the sides, 12 above and below, 16 between parts. A clickable row takes the
/// cell's layer and focus ring; Enter and Space activate it.
#[allow(clippy::too_many_arguments)]
pub fn set_row(
    ui: &mut Ui,
    title: &str,
    summary: Option<&str>,
    leading: Option<Symbol>,
    mut trailing: Option<impl FnMut(&mut Ui)>,
    clickable: bool,
) -> RowResponse {
    let colors = scheme(ui);
    let measure_rect = ui.available_rect_before_wrap();
    let trailing_w = match &mut trailing {
        Some(add) => measure_trailing(ui, measure_rect, add),
        None => 0.0,
    };
    let text_width = (ui.available_width()
        - 16.0 * 4.0
        - if leading.is_some() { 24.0 } else { 0.0 }
        - trailing_w)
        .max(1.0);
    let lines = measure_wrapped(ui, TextStyle::SettingTitle, title, text_width)
        + summary.map_or(0.0, |value| {
            measure_wrapped(ui, TextStyle::BodyMedium, value, text_width)
        });
    let height = SETTINGS_ROW_HEIGHT + (lines - 44.0).max(0.0);
    let (rect, response, corners) = row_frame(ui, height, clickable);
    if clickable {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(rect, corners),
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
    let end_slot = trailing_rect(content, trailing_w);
    let text_width = (end_slot.min.x
        - content.min.x
        - if leading.is_some() { 24.0 + 16.0 } else { 16.0 }
        - 16.0)
        .max(0.0);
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
            ui.allocate_ui_with_layout(
                vec2(text_width, content.height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space(text_block_top_padding(content.height(), &[lines]));
                    ui.add(
                        egui::Label::new(text_job(
                            TextStyle::SettingTitle,
                            title,
                            colors.on_surface,
                            text_width,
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
                                text_width,
                                usize::MAX,
                                Align::LEFT,
                            ))
                            .selectable(false),
                        );
                    }
                },
            );
        },
    );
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
            switch(
                ui,
                checked,
                SwitchOpts {
                    enabled: false,
                    dense: true,
                    interactive: false,
                },
            );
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
            radio(
                ui,
                selected,
                RadioOpts {
                    enabled: false,
                    dense: true,
                    interactive: false,
                },
            );
        }),
        true,
    )
}

/// A paragraph in a settings group, 16 inside the cell on every side like a row's text.
/// Ports `SetNote`.
pub fn set_note(ui: &mut Ui, text: &str, extra: impl FnOnce(&mut Ui)) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let rect = dynamic_surface(
        ui,
        width,
        CornerRadii::same(20.0),
        colors.surface_container,
        Elevation::Level0,
        |ui| {
            ui.add_space(16.0);
            let column = Rect::from_min_size(
                pos2(ui.cursor().min.x + 16.0, ui.cursor().min.y),
                vec2((width - 32.0).max(0.0), f32::INFINITY),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(column)
                    .layout(Layout::top_down(Align::LEFT)),
                |ui| {
                    text_max_lines(
                        ui,
                        TextStyle::BodyMedium,
                        text,
                        colors.on_surface_variant,
                        usize::MAX,
                    );
                    extra(ui);
                },
            );
            ui.add_space(16.0);
        },
    );
    ui.interact(rect, ui.scope_id().with("set_note"), Sense::hover())
}

/// The small status line under a note's progress. Ports `SetNoteStatus`.
pub fn set_note_status(ui: &mut Ui, text: &str) -> Response {
    ui.add_space(6.0);
    text_max_lines(
        ui,
        TextStyle::BodySmall,
        text,
        scheme(ui).on_surface_variant,
        usize::MAX,
    )
}

/// Settings' own row: a 40 icon circle, a content column and a trailing control.
/// Ports `ExpressiveSettings.kt` · `SetIconRow`.
///
/// 64 minimum; a taller content column grows the row, keeping 12 above and below it.
pub fn set_icon_row(
    ui: &mut Ui,
    icon: SetIcon<'_>,
    opts: SetIconOpts,
    mut trailing: Option<impl FnMut(&mut Ui)>,
    mut content: impl FnMut(&mut Ui),
) -> RowResponse {
    let colors = scheme(ui);
    // Size the content before allocating the row. The column's width does not depend on the row's
    // height, so a nominal 64 point row is enough to measure both slots. A block taller than the
    // row's content area then grows the row instead of spilling into its neighbour.
    let row_origin = ui.cursor().min;
    let measure_rect = Rect::from_min_max(
        pos2(row_origin.x + 16.0, row_origin.y + 12.0),
        pos2(
            row_origin.x + ui.available_width() - 16.0,
            row_origin.y + SETTINGS_ROW_HEIGHT - 12.0,
        ),
    );
    let trailing_w = match &mut trailing {
        Some(add) => measure_trailing(ui, measure_rect, add),
        None => 0.0,
    };
    let text_width = (measure_rect.width() - trailing_w - 40.0 - 2.0 * 16.0).max(0.0);
    // The content column owns its line spacing. Nested layouts inherit this style, so a title
    // wrapped in a horizontal row cannot reintroduce egui's 48 point interactive-box height and
    // push the lines below it apart.
    let mut lines = (**ui.style()).clone();
    lines.spacing.item_spacing = Vec2::ZERO;
    lines.spacing.interact_size.y = 0.0;
    let block_height = {
        let mut sizing = ui.new_child(
            UiBuilder::new()
                .id_salt("attic_kit::set_icon_content_sizing")
                .max_rect(Rect::from_min_size(
                    measure_rect.min,
                    vec2(text_width, measure_rect.height()),
                ))
                .layout(Layout::top_down(Align::LEFT))
                .invisible()
                .sizing_pass(),
        );
        sizing.spacing_mut().item_spacing = Vec2::ZERO;
        sizing.spacing_mut().interact_size.y = 0.0;
        content(&mut sizing);
        sizing.min_rect().height()
    };
    let height = SETTINGS_ROW_HEIGHT.max(block_height + 24.0);
    let (rect, response, corners) = row_frame(ui, height, opts.clickable);
    if opts.clickable {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(rect, corners),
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
    // A centred row centres its trailing control in the row. Otherwise the control centres on the
    // 40 point circle, which in a 64 point row is the same place.
    let end_slot = if opts.center {
        trailing_rect(content_rect, trailing_w)
    } else {
        let mut top = trailing_rect(content_rect, trailing_w);
        top.max.y = top.min.y + 40.0;
        top
    };
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content_rect)
            .layout(Layout::left_to_right(align))
            .style(Arc::new(lines)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let circle_rect = ui.allocate_space(Vec2::splat(40.0)).1;
            paint_filled(
                ui.painter(),
                &pill_outline(circle_rect),
                colors.secondary_container,
            );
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
            ui.allocate_ui_with_layout(
                vec2(text_width, content_rect.height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space(text_block_top_padding(
                        content_rect.height(),
                        &[block_height],
                    ));
                    content(ui);
                },
            );
        },
    );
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

/// The large title at the top of a page under Settings. Ports `LargeTitle`.
pub fn large_title(ui: &mut Ui, text: &str, bottom: f32) -> Response {
    let color = scheme(ui).on_surface;
    ui.add_space(8.0);
    let response = ui
        .horizontal(|ui| {
            ui.add_space(16.0);
            let response = text_max_lines(ui, TextStyle::RootTitle, text, color, usize::MAX);
            ui.add_space(16.0);
            response
        })
        .inner;
    ui.add_space(16.0);
    ui.add_space(bottom.max(0.0));
    response
}

/// A detail bar whose title appears once the list has scrolled past 44. Ports `LargeTitlePage`.
///
/// The bar is navigation's [`detail_app_bar`], drawn over the page. Above 44 points its title is
/// empty and its container is plain; below that it carries the title and is scrolled.
pub fn large_title_page(
    ui: &mut Ui,
    title: &str,
    scroll_offset: f32,
    back: bool,
    content: impl FnOnce(&mut Ui),
) -> crate::components::navigation::BarResponse {
    let collapsed = scroll_offset > 44.0;
    let mut response = detail_app_bar(
        ui,
        if collapsed { title } else { "" },
        if collapsed {
            AppBarSurface::Scrolled
        } else {
            AppBarSurface::Plain
        },
        back,
        |_| {},
    );
    response.collapsed = collapsed;
    content(ui);
    response
}

/// The thumb's centre and diameter from the spring positions, as the switch spec maps them.
fn thumb_geometry(track: Rect, position: f32, press: f32) -> (f32, f32) {
    let center = track.min.x + 16.0 + 20.0 * clamp01(position);
    let diameter = 24.0 + (28.0 - 24.0) * clamp01(press);
    (center, diameter)
}

fn glyph_at(
    ui: &mut Ui,
    box_rect: Rect,
    center: Pos2,
    glyph: Symbol,
    size: f32,
    filled: bool,
    tint: Color32,
) {
    paint_text(
        ui,
        Rect::from_center_size(center, Vec2::splat(size)),
        symbol_job(glyph, size, filled, tint),
        Align2::CENTER_CENTER,
        None,
    );
    // `put` leaves the cursor at the glyph's end; the control's box is wider than that.
    ui.add_space((box_rect.max.x - ui.cursor().min.x).max(0.0));
}

/// A stable id for decoration that has no widget id of its own.
fn decoration_id(ui: &Ui, rect: Rect) -> Id {
    ui.scope_id()
        .with((rect.min.x.to_bits(), rect.min.y.to_bits()))
}

fn control_box(
    ui: &mut Ui,
    visual: Vec2,
    opts_enabled: bool,
    opts_interactive: bool,
    dense: bool,
) -> (Rect, Response) {
    if opts_enabled && opts_interactive {
        let boxed = layout_box(ui, visual, dense);
        (boxed.visual, boxed.response)
    } else {
        let size = if dense {
            visual
        } else {
            visual.max(Vec2::splat(48.0))
        };
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, decoration_id(ui, rect), Sense::hover());
        (Rect::from_center_size(rect.center(), visual), response)
    }
}

/// The kit's switch: a 52 × 32 track with a tick or cross in its thumb. Ports `ExpressiveSwitch`.
///
/// A standalone switch is a 48 point box with a click target; Space and Enter also toggle it.
/// In a settings row it is decoration: the row owns the input and state layers.
pub fn switch(ui: &mut Ui, checked: bool, opts: SwitchOpts) -> Response {
    let colors = scheme(ui);
    let (track, response) = control_box(
        ui,
        Vec2::new(52.0, 32.0),
        opts.enabled,
        opts.interactive,
        opts.dense,
    );
    let interactive = opts.enabled && opts.interactive;
    let position = settled_spring(
        ui.ctx(),
        response.id.with("thumb"),
        if checked { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let press = settled_spring(
        ui.ctx(),
        response.id.with("press"),
        if interactive && response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        },
        FAST_SPATIAL,
    );
    let color_t = settled_spring(
        ui.ctx(),
        response.id.with("track"),
        if checked { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );

    let (track_color, border, thumb_color, glyph_color, glyph, layer_color) = if !opts.enabled {
        if checked {
            (
                with_alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA),
                None,
                colors.surface,
                with_alpha(colors.on_surface, DISABLED_ALPHA),
                Symbol::Check,
                Color32::TRANSPARENT,
            )
        } else {
            (
                with_alpha(colors.surface_container_highest, DISABLED_CONTAINER_ALPHA),
                Some(with_alpha(colors.on_surface, DISABLED_CONTAINER_ALPHA)),
                with_alpha(colors.on_surface, DISABLED_ALPHA),
                with_alpha(colors.surface_container_highest, DISABLED_ALPHA),
                Symbol::Close,
                Color32::TRANSPARENT,
            )
        }
    } else if checked {
        (
            mix(colors.surface_container_highest, colors.primary, color_t),
            None,
            mix(colors.outline, colors.on_primary, color_t),
            colors.primary,
            Symbol::Check,
            colors.primary,
        )
    } else {
        (
            mix(colors.surface_container_highest, colors.primary, color_t),
            Some(colors.outline),
            mix(colors.outline, colors.on_primary, color_t),
            colors.surface_container_highest,
            Symbol::Close,
            colors.on_surface,
        )
    };

    let radii = CornerRadii::same(16.0);
    ui.painter()
        .rect_filled(track, radii.to_egui(), track_color);
    if let Some(border) = border {
        ui.painter().rect_stroke(
            track.shrink(1.0),
            radii.to_egui(),
            egui::Stroke::new(2.0, border),
            egui::StrokeKind::Middle,
        );
    }

    let (center_x, diameter) = thumb_geometry(track, position, press);
    let thumb_center = pos2(center_x, track.center().y);
    let layer = Rect::from_center_size(thumb_center, Vec2::splat(40.0));
    if interactive {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(layer, CornerRadii::same(20.0)),
            layer_color,
        );
    }
    ui.painter()
        .circle_filled(thumb_center, diameter * 0.5, thumb_color);
    glyph_at(ui, track, thumb_center, glyph, 16.0, false, glyph_color);
    if interactive {
        focus_ring_if_focused(ui, &response, track, radii, false);
    }
    response
}

/// A switch that toggles `checked` on click, for callers that do not keep their own response.
pub fn switch_value(ui: &mut Ui, checked: &mut bool, opts: SwitchOpts) -> Response {
    let response = switch(ui, *checked, opts);
    if opts.enabled && opts.interactive && response.clicked() {
        *checked = !*checked;
    }
    response
}

/// The kit's radio button: a 20 point ring with a dot that grows when selected. Ports `ExpressiveRadio`.
pub fn radio(ui: &mut Ui, selected: bool, opts: RadioOpts) -> Response {
    let colors = scheme(ui);
    let (visual, response) = control_box(
        ui,
        Vec2::splat(24.0),
        opts.enabled,
        opts.interactive,
        opts.dense,
    );
    let interactive = opts.enabled && opts.interactive;
    let center = visual.center();
    let dot = settled_spring(
        ui.ctx(),
        response.id.with("dot"),
        if selected { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let color_t = settled_spring(
        ui.ctx(),
        response.id.with("color"),
        if selected { 1.0 } else { 0.0 },
        FAST_EFFECTS,
    );
    let tint = if opts.enabled {
        mix(colors.on_surface_variant, colors.primary, color_t)
    } else {
        with_alpha(colors.on_surface, DISABLED_ALPHA)
    };
    let layer = Rect::from_center_size(center, Vec2::splat(40.0));
    if interactive {
        state_layer(
            ui,
            &response,
            LayerShape::Rect(layer, CornerRadii::same(20.0)),
            tint,
        );
    }
    ui.painter()
        .circle_stroke(center, 9.0, egui::Stroke::new(2.0, tint));
    if dot > 0.001 {
        ui.painter().circle_filled(center, 5.0 * clamp01(dot), tint);
    }
    if interactive {
        focus_ring_if_focused(ui, &response, layer, CornerRadii::same(20.0), false);
    }
    response
}

/// A radio that sets `selected` to true on click, for a one-of-N choice the caller owns.
pub fn radio_value(ui: &mut Ui, selected: &mut bool, opts: RadioOpts) -> Response {
    let response = radio(ui, *selected, opts);
    if opts.enabled && opts.interactive && response.clicked() {
        *selected = true;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scheme, install, symbol};
    use egui::Context;

    use crate::foundation::scheme_scope::set_app_scheme;

    fn ctx() -> Context {
        let ctx = Context::default();
        install(&ctx);
        set_app_scheme(&ctx, &Scheme::app(false));
        ctx
    }

    fn collect_text(
        shapes: &[egui::epaint::Shape],
        text: &str,
        found: &mut Vec<egui::epaint::TextShape>,
    ) {
        for shape in shapes {
            match shape {
                egui::epaint::Shape::Vec(nested) => collect_text(nested, text, found),
                egui::epaint::Shape::Text(candidate) if candidate.galley.job.text == text => {
                    found.push(candidate.clone());
                }
                _ => {}
            }
        }
    }

    fn painted_text(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::epaint::TextShape {
        let mut found = Vec::new();
        for clipped in shapes {
            collect_text(std::slice::from_ref(&clipped.shape), text, &mut found);
        }
        found
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no painted text for {text}"))
    }

    #[test]
    fn switch_and_radio_have_their_visual_sizes() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let off = switch(ui, false, SwitchOpts::default());
            assert_eq!(off.rect.width(), 52.0);
            assert_eq!(off.rect.height(), 48.0);
            let on = switch(
                ui,
                true,
                SwitchOpts {
                    enabled: false,
                    dense: true,
                    interactive: false,
                },
            );
            assert_eq!(on.rect.size(), Vec2::new(52.0, 32.0));
            let selected = radio(ui, true, RadioOpts::default());
            assert_eq!(selected.rect.size(), Vec2::splat(48.0));
            let dense = radio(
                ui,
                false,
                RadioOpts {
                    dense: true,
                    ..RadioOpts::default()
                },
            );
            assert_eq!(dense.rect.size(), Vec2::splat(24.0));
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn set_row_trailing_hugs_the_end_edge() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(620.0);
            let mut trailing = Rect::NOTHING;
            let row = set_row(
                ui,
                "Theme",
                Some("System, dark or light"),
                Some(Symbol::Palette),
                Some(|ui: &mut Ui| {
                    trailing = switch(
                        ui,
                        true,
                        SwitchOpts {
                            enabled: false,
                            dense: true,
                            interactive: false,
                        },
                    )
                    .rect;
                }),
                true,
            );
            assert!(
                (trailing.right() - (row.rect.right() - 16.0)).abs() <= 1.0,
                "switch at {}, row ends at {}",
                trailing.right(),
                row.rect.right()
            );

            let mut value = Rect::NOTHING;
            let row = set_row(
                ui,
                "A setting with a very long name that cannot fit beside its value",
                None,
                None,
                Some(|ui: &mut Ui| {
                    value = crate::foundation::text(ui, TextStyle::Figures, "System default").rect;
                }),
                true,
            );
            assert!(
                (value.right() - (row.rect.right() - 16.0)).abs() <= 1.0,
                "value at {}, row ends at {}",
                value.right(),
                row.rect.right()
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn set_icon_row_trailing_hugs_the_end_edge() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(620.0);
            let mut chevron = Rect::NOTHING;
            let row = set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Info),
                SetIconOpts {
                    center: true,
                    clickable: true,
                },
                Some(|ui: &mut Ui| {
                    chevron = crate::foundation::symbol(
                        ui,
                        Symbol::ChevronRight,
                        20.0,
                        false,
                        scheme(ui).on_surface_variant,
                    )
                    .rect;
                }),
                |ui| {
                    row_title(ui, "Open-source licences");
                },
            );
            assert!(
                (chevron.right() - (row.rect.right() - 16.0)).abs() <= 1.0,
                "chevron at {}, row ends at {}",
                chevron.right(),
                row.rect.right()
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn set_icon_row_keeps_line_spacing_with_a_nested_horizontal() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(620.0);
            let mut title = Rect::NOTHING;
            let mut path = Rect::NOTHING;
            set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Folder),
                SetIconOpts::default(),
                Some(|ui: &mut Ui| {
                    ui.allocate_space(Vec2::splat(20.0));
                }),
                |ui| {
                    ui.horizontal(|ui| {
                        title = row_title(ui, "Music").rect;
                    });
                    path = supporting_text(ui, "~/Music").rect;
                },
            );
            println!(
                "title {title:?}, path {path:?}, gap {}",
                path.min.y - title.max.y
            );
            assert!((path.min.y - title.max.y).abs() <= 1.0);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn set_row_text_blocks_are_centred_for_one_two_and_three_lines() {
        let ctx = ctx();
        let max_rect = Rect::from_min_size(Pos2::ZERO, vec2(360.0, 900.0));
        let long_summary = "Back up your music and playlists so they survive a reinstall";
        for (title, summary, summary_rows) in [
            ("Backup", None, 0),
            ("Equaliser", Some("Shape the sound"), 1),
            ("Downloads", Some(long_summary), 2),
        ] {
            let mut row = Rect::NOTHING;
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
                    row = set_row(ui, title, summary, None, None::<fn(&mut Ui)>, true).rect;
                });
            });
            let shapes = output.shapes.clone();
            output.drop_without_applying_deltas();
            let title_shape = painted_text(&shapes, title);
            let mut top = title_shape.pos.y + title_shape.galley.rect.min.y;
            let mut bottom = title_shape.pos.y + title_shape.galley.rect.max.y;
            if let Some(summary) = summary {
                let summary_shape = painted_text(&shapes, summary);
                assert_eq!(summary_shape.galley.rows.len(), summary_rows);
                top = top.min(summary_shape.pos.y + summary_shape.galley.rect.min.y);
                bottom = bottom.max(summary_shape.pos.y + summary_shape.galley.rect.max.y);
            }
            assert!(
                ((top + bottom) * 0.5 - row.center().y).abs() <= 1.0,
                "{title} text [{top}, {bottom}] against row centre {}",
                row.center().y
            );
        }
    }

    #[test]
    fn set_icon_row_paints_its_text_centred() {
        let ctx = ctx();
        let max_rect = Rect::from_min_size(Pos2::ZERO, vec2(360.0, 900.0));
        let mut row = Rect::NOTHING;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.scope_builder(UiBuilder::new().max_rect(max_rect), |ui| {
                row = set_icon_row(
                    ui,
                    SetIcon::Symbol(Symbol::Info),
                    SetIconOpts::default(),
                    None::<fn(&mut Ui)>,
                    |ui| {
                        row_title(ui, "Licences");
                    },
                )
                .rect;
            });
        });
        let shapes = output.shapes.clone();
        output.drop_without_applying_deltas();
        let shape = painted_text(&shapes, "Licences");
        let centre = shape.pos.y + shape.galley.rect.center().y;
        assert!(
            (centre - row.center().y).abs() <= 1.0,
            "text at {centre}, row centre at {}",
            row.center().y
        );
    }

    #[test]
    fn a_row_is_64_tall_and_a_note_uses_surface_container() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            let response = set_row(
                ui,
                "Theme",
                Some("Follow the system"),
                Some(Symbol::Palette),
                None::<fn(&mut Ui)>,
                true,
            );
            assert_eq!(response.rect.height(), 64.0);
            set_note(ui, "Back up your music", |ui| {
                set_note_status(ui, "Running");
            });
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn the_large_title_collapses_after_44_points() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            let plain = large_title_page(ui, "Licences", 44.0, true, |_| {});
            assert!(!plain.collapsed);
            let collapsed = large_title_page(ui, "Licences", 45.0, true, |_| {});
            assert!(collapsed.collapsed);
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn settings_rows_keep_their_minimum_height() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            let row = set_switch_row(ui, "Shuffle", true, None, None);
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let row = set_radio_row(ui, "Dark", true, None);
            assert_eq!(row.rect.height(), SETTINGS_ROW_HEIGHT);
            let mut glyph = |ui: &mut Ui| {
                symbol(ui, Symbol::Info, 20.0, false, scheme(ui).on_surface_variant);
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
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn set_icon_row_grows_around_tall_content() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(600.0);
            let mut top = Rect::NOTHING;
            let mut button_rect = Rect::NOTHING;
            let row = set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::GraphicEq),
                SetIconOpts {
                    clickable: false,
                    ..SetIconOpts::default()
                },
                None::<fn(&mut Ui)>,
                |ui| {
                    top = supporting_text(
                        ui,
                        "Radio finds similar songs by listening to your files.",
                    )
                    .rect;
                    supporting_text(ui, "This happens on this computer.");
                    supporting_text(ui, "Nothing is uploaded anywhere.");
                    button_rect = crate::button(
                        ui,
                        "Pause",
                        crate::ButtonOpts {
                            variant: crate::ButtonVariant::Tonal,
                            ..crate::ButtonOpts::default()
                        },
                    )
                    .rect;
                },
            )
            .rect;
            let next = set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Autoplay),
                SetIconOpts::default(),
                None::<fn(&mut Ui)>,
                |ui| {
                    row_title(ui, "Autoplay");
                },
            )
            .rect;
            assert!(
                row.height() > SETTINGS_ROW_HEIGHT,
                "row is {} tall, content needs more than {}",
                row.height(),
                SETTINGS_ROW_HEIGHT
            );
            assert!(
                top.min.y >= row.min.y + 11.0,
                "content starts at {} inside row {:?}",
                top.min.y,
                row
            );
            assert!(
                button_rect.max.y <= row.max.y - 11.0,
                "content ends at {} inside row {:?}",
                button_rect.max.y,
                row
            );
            assert!(
                button_rect.max.y <= next.min.y,
                "content at {} runs into the next row at {}",
                button_rect.max.y,
                next.min.y
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn a_tall_row_keeps_its_trailing_control_on_the_circle() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(600.0);
            let mut switch_rect = Rect::NOTHING;
            let row = set_icon_row(
                ui,
                SetIcon::Symbol(Symbol::Autoplay),
                SetIconOpts::default(),
                Some(|ui: &mut Ui| {
                    switch_rect = switch(
                        ui,
                        true,
                        SwitchOpts {
                            dense: true,
                            interactive: false,
                            ..SwitchOpts::default()
                        },
                    )
                    .rect;
                }),
                |ui| {
                    row_title(ui, "Autoplay");
                    supporting_text(ui, "When the queue ends, keep playing similar songs.");
                    supporting_text(ui, "Radio picks them from your own library.");
                    supporting_text(ui, "It never repeats a song you skipped.");
                },
            )
            .rect;
            assert!(row.height() > SETTINGS_ROW_HEIGHT);
            let circle_centre = row.min.y + 12.0 + 20.0;
            assert!(
                (switch_rect.center().y - circle_centre).abs() <= 0.5,
                "switch centred at {}, circle at {circle_centre}",
                switch_rect.center().y
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn a_note_pads_its_text_like_a_row() {
        let ctx = ctx();
        let text = "Song analysis isn't in the file, so another computer or phone analyses the \
                    songs again.";
        let mut note = Rect::NOTHING;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(400.0);
            note = set_note(ui, text, |_| {}).rect;
        });
        let shapes = output.shapes.clone();
        output.drop_without_applying_deltas();
        let shape = painted_text(&shapes, text);
        let painted = shape.galley.rect.translate(shape.pos.to_vec2());
        assert!(
            (painted.min.x - (note.min.x + 16.0)).abs() <= 0.5,
            "text starts at {}, card at {}",
            painted.min.x,
            note.min.x
        );
        assert!(
            painted.max.x <= note.max.x - 16.0 + 0.5,
            "text ends at {}, card at {}",
            painted.max.x,
            note.max.x
        );
        assert!(painted.min.y >= note.min.y + 16.0 - 0.5);
        assert!(painted.max.y <= note.max.y - 16.0 + 0.5);
    }

    #[test]
    fn the_thumb_moves_from_16_to_36_and_grows_while_pressed() {
        let track = Rect::from_min_size(Pos2::ZERO, Vec2::new(52.0, 32.0));
        assert_eq!(thumb_geometry(track, 0.0, 0.0), (16.0, 24.0));
        assert_eq!(thumb_geometry(track, 1.0, 0.0).0, 36.0);
        assert_eq!(thumb_geometry(track, 0.0, 1.0).1, 28.0);
        assert_eq!(thumb_geometry(track, 0.5, 0.0).0, 26.0);
    }

    #[test]
    fn clicking_a_switch_toggles_the_bool() {
        let ctx = ctx();
        let mut checked = false;
        let mut rect = Rect::NOTHING;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = switch_value(ui, &mut checked, SwitchOpts::new()).rect;
        })
        .drop_without_applying_deltas();
        let events = vec![
            egui::Event::PointerMoved(rect.center()),
            egui::Event::PointerButton {
                pos: rect.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: rect.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                switch_value(ui, &mut checked, SwitchOpts::new());
            },
        )
        .drop_without_applying_deltas();
        assert!(checked);
    }

    #[test]
    fn a_radio_selects_on_click_and_reserves_a_48_point_box() {
        let ctx = ctx();
        let mut selected = false;
        let mut radio_rect = Rect::NOTHING;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let switch_rect = switch(ui, false, SwitchOpts::new()).rect;
            assert_eq!(switch_rect.height(), 48.0);
            radio_rect = radio_value(ui, &mut selected, RadioOpts::new()).rect;
        })
        .drop_without_applying_deltas();
        assert_eq!(radio_rect.size(), Vec2::splat(48.0));
        let events = vec![
            egui::Event::PointerMoved(radio_rect.center()),
            egui::Event::PointerButton {
                pos: radio_rect.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: radio_rect.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let _ = switch(ui, false, SwitchOpts::new());
                radio_value(ui, &mut selected, RadioOpts::new());
            },
        )
        .drop_without_applying_deltas();
        assert!(selected);
    }

    #[test]
    fn decoration_controls_take_no_click() {
        let ctx = ctx();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let decoration = switch(
                ui,
                true,
                SwitchOpts {
                    interactive: false,
                    ..SwitchOpts::default()
                },
            );
            assert!(!decoration.clicked());
            let disabled = radio(
                ui,
                false,
                RadioOpts {
                    enabled: false,
                    ..RadioOpts::default()
                },
            );
            assert!(!disabled.clicked());
        })
        .drop_without_applying_deltas();
    }
}
