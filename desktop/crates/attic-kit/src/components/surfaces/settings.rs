//! Settings rows, switches, radios and the collapsing large-title page. Ports
//! `Surfaces.kt` (`SettingsSection`, `SetRow`, `SetNote`, `ExpressiveSwitch`, `ExpressiveRadio`),
//! `ExpressiveSettings.kt` (`SetIconRow`) and `ExpressiveLicences.kt` (`LargeTitlePage`, `LargeTitle`).

use egui::{Rect, Response, Sense, Ui, Vec2};

use crate::foundation::elevation::Elevation;
use crate::foundation::focus::focus_ring_if_focused;
use crate::foundation::icon::symbol_job;
use crate::foundation::motion::{FAST_SPATIAL, animate_alpha, spring};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::{LayerShape, state_layer};
use crate::foundation::text::{TextStyle, text_aligned, text_max_lines};
use crate::shapes::{CornerRadii, paint_filled, rounded_rect_outline};
use crate::space::DETAIL_BAR;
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
#[derive(Clone, Copy, Debug, PartialEq)]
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
}

impl Default for SwitchOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            dense: false,
        }
    }
}

/// Options for [`radio`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadioOpts {
    /// Disabled radios take no input and draw at 38%.
    pub enabled: bool,
    /// Drop the 48 layout box.
    pub dense: bool,
}

impl Default for RadioOpts {
    fn default() -> Self {
        Self {
            enabled: true,
            dense: false,
        }
    }
}

/// What a large-title page reports: its back button and whether the title has collapsed.
#[derive(Clone, Debug)]
pub struct BarResponse {
    /// The back button's response.
    pub back: Response,
    /// True once the list scrolled more than 44 points.
    pub collapsed: bool,
}

/// A settings section heading in `primary`. Ports `SettingsSection`.
pub fn settings_section(ui: &mut Ui, title: &str) -> Response {
    let color = scheme(ui).primary;
    ui.add_space(24.0);
    let response = ui.horizontal(|ui| {
        ui.add_space(32.0);
        text_aligned(ui, TextStyle::Button, title, color, egui::Align::LEFT, 1);
        ui.add_space(32.0);
    });
    ui.add_space(8.0);
    response.response
}

fn cell_layer(
    ui: &mut Ui,
    response: &Response,
    rect: Rect,
    radii: CornerRadii,
    color: egui::Color32,
) {
    state_layer(ui, response, LayerShape::Rect(rect, radii), color);
    focus_ring_if_focused(ui, response, rect, radii, true);
}

/// A settings row's title line. Ports `RowTitle`.
pub fn row_title(ui: &mut Ui, text: &str) {
    text_max_lines(
        ui,
        TextStyle::SettingTitle,
        text,
        scheme(ui).on_surface,
        usize::MAX,
    );
}

/// A settings row's summary line. Ports `SupportingText`.
pub fn supporting_text(ui: &mut Ui, text: &str) {
    text_max_lines(
        ui,
        TextStyle::BodyMedium,
        text,
        scheme(ui).on_surface_variant,
        usize::MAX,
    );
}

/// A small status line, in `primary` for a running job and `error` for a failure. Ports `Status`.
pub fn status(ui: &mut Ui, text: &str, error: bool) {
    let colors = scheme(ui);
    ui.add_space(8.0);
    text_max_lines(
        ui,
        TextStyle::BodySmall,
        text,
        if error { colors.error } else { colors.primary },
        usize::MAX,
    );
}

/// A settings row with a title, optional summary, leading glyph and trailing control.
/// Ports `SetRow`. The caller puts it in a group cell.
pub fn set_row(
    ui: &mut Ui,
    title: &str,
    summary: Option<&str>,
    leading: Option<Symbol>,
    trailing: Option<impl FnOnce(&mut Ui)>,
    clickable: bool,
) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_response(Vec2::new(width, 64.0), sense);
    let rect = response.rect;
    if clickable {
        cell_layer(
            ui,
            &response,
            rect,
            CornerRadii::same(20.0),
            colors.on_surface,
        );
    }
    let mut x = rect.min.x + 16.0;
    if let Some(leading) = leading {
        ui.put(
            Rect::from_center_size(egui::pos2(x + 12.0, rect.center().y), Vec2::splat(24.0)),
            egui::Label::new(symbol_job(leading, 24.0, false, colors.on_surface_variant))
                .selectable(false),
        );
        x += 24.0 + 16.0;
    }
    let trailing_width = 52.0;
    let text_width = (rect.max.x - 16.0 - trailing_width - 16.0 - x).max(0.0);
    let title_job = crate::foundation::text::text_job(
        TextStyle::SettingTitle,
        title,
        colors.on_surface,
        text_width,
        usize::MAX,
        egui::Align::LEFT,
    );
    let title_h = ui.painter().layout_job(title_job.clone()).rect.height();
    ui.put(
        Rect::from_min_size(
            egui::pos2(x, rect.center().y - title_h * 0.5 - 10.0),
            Vec2::new(text_width, title_h + 20.0),
        ),
        egui::Label::new(title_job).selectable(false),
    );
    if let Some(summary) = summary {
        let job = crate::foundation::text::text_job(
            TextStyle::BodyMedium,
            summary,
            colors.on_surface_variant,
            text_width,
            usize::MAX,
            egui::Align::LEFT,
        );
        let h = ui.painter().layout_job(job.clone()).rect.height();
        ui.put(
            Rect::from_min_size(
                egui::pos2(x, rect.center().y + 2.0),
                Vec2::new(text_width, h),
            ),
            egui::Label::new(job).selectable(false),
        );
    }
    if let Some(trailing) = trailing {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            egui::pos2(rect.max.x - 16.0 - trailing_width, rect.min.y + 6.0),
            Vec2::new(trailing_width, 52.0),
        )));
        trailing(&mut child);
    }
    response
}

/// A settings row whose whole cell toggles a switch. Ports `SetSwitchRow`.
pub fn set_switch_row(
    ui: &mut Ui,
    title: &str,
    checked: bool,
    summary: Option<&str>,
    leading: Option<Symbol>,
) -> Response {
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
                },
            );
        }),
        true,
    )
}

/// A settings row whose whole cell selects a radio. Ports `SetRadioRow`.
pub fn set_radio_row(ui: &mut Ui, title: &str, selected: bool, summary: Option<&str>) -> Response {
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
                },
            );
        }),
        true,
    )
}

/// A paragraph in a settings group with room under it. Ports `SetNote`.
pub fn set_note(ui: &mut Ui, text: &str, extra: impl FnOnce(&mut Ui)) {
    let colors = scheme(ui);
    let width = ui.available_width();
    dynamic_surface(
        ui,
        width,
        CornerRadii::same(20.0),
        colors.surface_container,
        Elevation::Level0,
        |ui| {
            ui.add_space(16.0);
            text_max_lines(
                ui,
                TextStyle::BodyMedium,
                text,
                colors.on_surface_variant,
                usize::MAX,
            );
            extra(ui);
            ui.add_space(16.0);
        },
    );
}

/// The small status line under a note's progress. Ports `SetNoteStatus`.
pub fn set_note_status(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    text_max_lines(
        ui,
        TextStyle::BodySmall,
        text,
        scheme(ui).on_surface_variant,
        usize::MAX,
    );
}

/// Settings' own row: a 40 icon circle, a content column and a trailing control.
/// Ports `ExpressiveSettings.kt` · `SetIconRow`.
pub fn set_icon_row(
    ui: &mut Ui,
    icon: SetIcon<'_>,
    opts: SetIconOpts,
    trailing: Option<impl FnOnce(&mut Ui)>,
    content: impl FnOnce(&mut Ui),
) -> Response {
    let colors = scheme(ui);
    let width = ui.available_width();
    let sense = if opts.clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_response(Vec2::new(width, 64.0), sense);
    let rect = response.rect;
    if opts.clickable {
        cell_layer(
            ui,
            &response,
            rect,
            CornerRadii::same(20.0),
            colors.on_surface,
        );
    }
    let circle = Rect::from_min_size(
        egui::pos2(rect.min.x + 16.0, rect.min.y + 12.0),
        Vec2::splat(40.0),
    );
    ui.painter()
        .circle_filled(circle.center(), 20.0, colors.secondary_container);
    match icon {
        SetIcon::Symbol(glyph) => {
            ui.put(
                Rect::from_center_size(circle.center(), Vec2::splat(20.0)),
                egui::Label::new(symbol_job(
                    glyph,
                    20.0,
                    false,
                    colors.on_secondary_container,
                ))
                .selectable(false),
            );
        }
        SetIcon::Custom(add) => {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(circle));
            add(&mut child);
        }
    }
    let y = if opts.center {
        rect.center().y - 20.0
    } else {
        rect.min.y + 12.0
    };
    let trailing_width = 52.0;
    let text_width = (rect.max.x - 16.0 - trailing_width - 16.0 - circle.max.x).max(0.0);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        egui::pos2(circle.max.x + 16.0, y),
        Vec2::new(text_width, 40.0),
    )));
    content(&mut child);
    if let Some(trailing) = trailing {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            egui::pos2(rect.max.x - 16.0 - trailing_width, rect.min.y + 16.0),
            Vec2::new(trailing_width, 32.0),
        )));
        trailing(&mut child);
    }
    response
}

/// The large title at the top of a page under Settings. Ports `LargeTitle`.
pub fn large_title(ui: &mut Ui, text: &str, bottom: f32) {
    let color = scheme(ui).on_surface;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        text_max_lines(ui, TextStyle::RootTitle, text, color, usize::MAX);
        ui.add_space(16.0);
    });
    ui.add_space(bottom);
}

/// A detail bar whose title appears once the list has scrolled past 44. Ports `LargeTitlePage`.
pub fn large_title_page(
    ui: &mut Ui,
    title: &str,
    scroll_offset: f32,
    back: bool,
    content: impl FnOnce(&mut Ui),
) -> BarResponse {
    let colors = scheme(ui);
    let collapsed = scroll_offset > 44.0;
    let bar = ui.allocate_response(Vec2::new(ui.available_width(), DETAIL_BAR), Sense::hover());
    if collapsed {
        ui.painter()
            .rect_filled(bar.rect, 0.0, colors.surface_container);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar.rect));
    let back_response = if back {
        let glyph = Rect::from_center_size(
            egui::pos2(bar.rect.min.x + 28.0, bar.rect.center().y),
            Vec2::splat(24.0),
        );
        let response = child.interact(glyph, bar.id.with("attic_kit::back"), Sense::click());
        child.put(
            glyph,
            egui::Label::new(symbol_job(
                Symbol::ArrowBack,
                24.0,
                false,
                colors.on_surface,
            ))
            .selectable(false),
        );
        response
    } else {
        child.allocate_response(Vec2::ZERO, Sense::hover())
    };
    if collapsed {
        let text_x = bar.rect.min.x + if back { 60.0 } else { 16.0 };
        child.put(
            Rect::from_min_size(
                egui::pos2(text_x, bar.rect.center().y - 14.0),
                Vec2::new((bar.rect.max.x - text_x - 16.0).max(0.0), 28.0),
            ),
            egui::Label::new(crate::foundation::text::text_job(
                TextStyle::BarTitle,
                title,
                colors.on_surface,
                (bar.rect.max.x - text_x - 16.0).max(0.0),
                1,
                egui::Align::LEFT,
            ))
            .selectable(false),
        );
    }
    content(ui);
    BarResponse {
        back: back_response,
        collapsed,
    }
}

/// The kit's switch: a 52 × 32 track with a tick or cross in its thumb. Ports `ExpressiveSwitch`.
pub fn switch(ui: &mut Ui, checked: bool, opts: SwitchOpts) -> Response {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let visual = Vec2::new(52.0, 32.0);
    let outer = if opts.dense {
        visual
    } else {
        Vec2::new(visual.x, visual.y.max(48.0))
    };
    let response = ui.allocate_response(
        outer,
        if opts.enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let id = response.id;
    let rect = Rect::from_center_size(response.rect.center(), visual);
    let first = ctx
        .data(|data| data.get_temp::<bool>(id.with("attic_kit::switch_seen")))
        .unwrap_or(false);
    if !first {
        let target = if checked { 36.0 } else { 16.0 };
        crate::foundation::motion::set_spring(&ctx, id.with("attic_kit::thumb"), target);
        ctx.data_mut(|data| {
            data.insert_temp(id.with("attic_kit::switch_seen"), true);
        });
    }
    let track = rounded_rect_outline(rect, CornerRadii::same(16.0));
    paint_filled(ui.painter(), &track, colors.surface_container_highest);
    let on_alpha = animate_alpha(
        &ctx,
        id.with("attic_kit::switch_track"),
        checked && opts.enabled,
    );
    paint_filled(ui.painter(), &track, with_alpha(colors.primary, on_alpha));
    if !checked {
        crate::shapes::stroke_shape(
            ui.painter(),
            &track,
            egui::epaint::PathStroke::new(
                2.0,
                with_alpha(colors.outline, if opts.enabled { 1.0 } else { 0.38 }),
            ),
        );
    }
    let x = spring(
        &ctx,
        id.with("attic_kit::thumb"),
        if checked { 36.0 } else { 16.0 },
        FAST_SPATIAL,
    );
    let thumb = egui::pos2(rect.min.x + x, rect.center().y);
    let layer_color = if checked {
        colors.primary
    } else {
        colors.on_surface
    };
    let circle = Rect::from_center_size(thumb, Vec2::splat(40.0));
    if opts.enabled {
        state_layer(
            ui,
            &response,
            LayerShape::Outline(crate::shapes::pill_outline(circle)),
            layer_color,
        );
    }
    ui.painter().circle_filled(
        thumb,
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
    let tint = if checked {
        colors.primary
    } else {
        colors.surface_container_highest
    };
    ui.put(
        Rect::from_center_size(thumb, Vec2::splat(16.0)),
        egui::Label::new(symbol_job(glyph, 16.0, false, tint)).selectable(false),
    );
    if opts.enabled {
        focus_ring_if_focused(ui, &response, rect, CornerRadii::same(16.0), false);
    }
    response
}

/// The kit's radio button: a 20 point ring with a dot that grows when selected.
/// Ports `ExpressiveRadio`.
pub fn radio(ui: &mut Ui, selected: bool, opts: RadioOpts) -> Response {
    let ctx = ui.ctx().clone();
    let colors = scheme(ui);
    let visual = Vec2::splat(24.0);
    let outer = if opts.dense {
        visual
    } else {
        visual.max(Vec2::splat(48.0))
    };
    let response = ui.allocate_response(
        outer,
        if opts.enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let id = response.id;
    let rect = Rect::from_center_size(response.rect.center(), visual);
    let center = rect.center();
    let tint = if opts.enabled {
        if selected {
            colors.primary
        } else {
            colors.on_surface_variant
        }
    } else {
        colors.on_surface.gamma_multiply(0.38)
    };
    let ring = crate::shapes::pill_outline(Rect::from_center_size(center, Vec2::splat(18.0)));
    crate::shapes::stroke_shape(
        ui.painter(),
        &ring,
        egui::epaint::PathStroke::new(2.0, tint),
    );
    let dot = spring(
        &ctx,
        id.with("attic_kit::dot"),
        if selected { 5.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    if dot > 0.1 {
        ui.painter().circle_filled(center, dot, tint);
    }
    if opts.enabled {
        state_layer(
            ui,
            &response,
            LayerShape::Outline(crate::shapes::pill_outline(Rect::from_center_size(
                center,
                Vec2::splat(40.0),
            ))),
            if selected {
                colors.primary
            } else {
                colors.on_surface
            },
        );
        focus_ring_if_focused(ui, &response, rect, CornerRadii::same(12.0), false);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        crate::set_app_scheme(&ctx, &crate::Scheme::app(false));
        ctx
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
                },
            );
            assert_eq!(on.rect.size(), Vec2::new(52.0, 32.0));
            let selected = radio(ui, true, RadioOpts::default());
            assert_eq!(selected.rect.size(), Vec2::splat(48.0));
            let dense = radio(
                ui,
                false,
                RadioOpts {
                    enabled: true,
                    dense: true,
                },
            );
            assert_eq!(dense.rect.size(), Vec2::splat(24.0));
        })
        .drop_without_applying_deltas();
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
}
