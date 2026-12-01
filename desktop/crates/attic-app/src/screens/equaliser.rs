//! The Equaliser dialog and Settings page (desktop/DESIGN.md, Screens › Equaliser).

use attic_audio::eq::{EqScope, EqTarget};
use attic_core::strings::{self, fmt};
use egui::{
    Align, Color32, CornerRadius, Id, Layout, Mesh, Painter, Pos2, Rect, Response, Sense, Shape,
    Ui, UiBuilder, Vec2, epaint::PathStroke, pos2, vec2,
};

use attic_kit::{
    ButtonOpts, ButtonVariant, CellOpts, ChipOpts, CornerRadii, DialogHead, DialogOpts, FieldOpts,
    IconButtonOpts, Menu, MenuAnchor, MenuItem, RowLead, SongRowOpts, SwitchOpts, TextStyle,
    button, collection_row, dialog, dialog_text_field, filter_chip, group_cell, icon_button,
    large_title, large_title_page, menu, open_context_menu, open_menu, scheme, scroll_area,
    set_note, set_switch_row, settings_section, song_row, switch, text_job,
};

use crate::model::settings::equaliser::{
    EqOwnRow, EqPresetChip, EqPresetDialog, EqRemoval, EqualiserBands, EqualiserEditorState,
    EqualiserPageState, EqualiserSheetState,
};
use crate::screens::Covers;
use crate::services::library::CoverKey;

/// What the user did in the Equaliser dialog or page.
#[derive(Debug, Clone, PartialEq)]
pub enum EqualiserIntent {
    /// The switch was pressed.
    SetOn(bool),
    /// A band moved to a whole gain in dB.
    SetBand { index: usize, db: f32 },
    /// A band was set back to 0 dB.
    ResetBand { index: usize },
    /// A preset chip was picked: a built-in id, `user:<id>`, or `custom`.
    ChoosePreset { key: String },
    /// "Save as preset" was pressed; the shell opens the name dialog.
    SaveAsPreset,
    /// The name dialog's Save button was pressed.
    SavePreset { name: String },
    /// Rename was picked on one of the person's presets.
    RenamePresetOpen { id: i64, name: String },
    /// The rename dialog's confirm button was pressed.
    RenamePreset { id: i64, name: String },
    /// Delete was picked on one of the person's presets.
    DeletePresetOpen { id: i64, name: String },
    /// The delete dialog's confirm button was pressed.
    DeletePreset { id: i64 },
    /// The name dialog was dismissed.
    CancelPresetDialog,
    /// The curve was saved for a scope: song, album, or the default.
    SetScope(EqScope),
    /// A song's or album's own setting was removed from the page.
    RemoveOwn(EqTarget),
    /// Close the dialog, or leave the page.
    Close,
}

/// Visual state the shell owns between frames: which band is held, the response cache and the
/// name being typed in a preset dialog. No app data lives here.
#[derive(Debug, Clone)]
pub struct EqualiserViewState {
    /// The band graph's canvas in the last frame.
    pub graph: Rect,
    /// The band under keyboard focus, if any.
    pub focused: Option<usize>,
    /// The band being dragged.
    pub drag: Option<BandDrag>,
    /// The chips drawn in the last frame, by key, for hit testing.
    pub chips: Vec<(String, Rect)>,
    /// The name in the open preset dialog.
    pub preset_name: String,
    /// Which preset dialog `preset_name` belongs to.
    pub preset_dialog_key: Option<String>,
    /// The page's scroll offset, for the collapsing title.
    pub page_scroll: f32,
    /// The response curve's last gains, geometry and plotted points.
    curve_cache: Option<([f32; EqualiserBands::COUNT], Rect, Vec<Pos2>)>,
}

/// Where a drag started and the value it currently holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandDrag {
    pub band: usize,
    start_y: f32,
    start_db: f32,
    value: f32,
}

impl Default for EqualiserViewState {
    fn default() -> Self {
        Self {
            graph: Rect::from_min_size(Pos2::ZERO, Vec2::ZERO),
            focused: None,
            drag: None,
            chips: Vec::new(),
            preset_name: String::new(),
            preset_dialog_key: None,
            page_scroll: 0.0,
            curve_cache: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Shared painting helpers. Colours come from the scheme, text from the kit.

fn paint_line(
    ui: &Ui,
    style: TextStyle,
    text: &str,
    color: Color32,
    left: f32,
    center_y: f32,
    max_width: f32,
) {
    let galley = ui
        .painter()
        .layout_job(text_job(style, text, color, max_width, 1, Align::LEFT));
    let y = center_y - galley.rect.height() * 0.5 - galley.rect.min.y;
    ui.painter().galley(pos2(left, y), galley, Color32::WHITE);
}

fn centered(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let inner = width.min(attic_kit::space::READABLE);
    let inset = ((width - inner) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(inset);
        ui.vertical(|ui| {
            ui.set_width(inner);
            add(ui);
        });
    });
}

/// Draw `add` in an exact rect without moving the parent's cursor.
fn at(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    add(&mut child);
}

fn fixed_cell(
    ui: &mut Ui,
    rect: Rect,
    index: usize,
    count: usize,
    color: Option<Color32>,
    add: impl FnOnce(&mut Ui),
) {
    at(ui, rect, |ui| {
        group_cell(ui, index, count, CellOpts { margin: 0.0, color }, add);
    });
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| (f32::from(a) * (1.0 - t) + f32::from(b) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        255,
    )
}

// ---------------------------------------------------------------------------
// The band graph: a private component drawn with kit tokens and colours.

mod graph {
    use super::*;

    /// "31", "62" … "16k", under the ten bands.
    const LABELS: [&str; EqualiserBands::COUNT] = [
        "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
    ];
    const LEFT: f32 = 30.0;
    const TOP: f32 = 20.0;
    const END: f32 = 10.0;
    const PLOT_H: f32 = 192.0;
    const PER_DB: f32 = 8.0;
    const RESPONSE_LIMIT: f32 = 14.5;
    const RESPONSE_POINTS: usize = 96;
    /// One arrow-key press, from DESIGN.md's Equaliser keyboard rules.
    pub(super) const KEY_STEP_DB: f32 = 1.0;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) struct Geo {
        pub rect: Rect,
        pub plot_w: f32,
        pub column: f32,
        pub zero: f32,
    }

    pub(super) fn geometry(rect: Rect) -> Geo {
        let plot_w = (rect.width() - LEFT - END).max(0.0);
        Geo {
            rect,
            plot_w,
            column: plot_w / EqualiserBands::COUNT as f32,
            zero: rect.min.y + TOP + PLOT_H * 0.5,
        }
    }

    pub(super) fn centre_x(g: Geo, band: usize) -> f32 {
        g.rect.min.x + LEFT + g.column * (band as f32 + 0.5)
    }

    /// The band whose column holds `x`, clamped to the ten bands.
    pub(super) fn band_at(g: Geo, x: f32) -> usize {
        let raw = ((x - g.rect.min.x - LEFT) / g.column).floor();
        if !raw.is_finite() {
            return 0;
        }
        (raw as isize).clamp(0, EqualiserBands::COUNT as isize - 1) as usize
    }

    pub(super) fn y_of_db(g: Geo, db: f32) -> f32 {
        g.zero - db.clamp(-RESPONSE_LIMIT, RESPONSE_LIMIT) * PER_DB
    }

    /// A band resting between two whole decibels stays put until the drag passes half a decibel;
    /// after that it lands on whole decibels inside the range.
    pub(super) fn snapped(from: f32, delta_db: f32) -> f32 {
        if delta_db.abs() < 0.5 {
            return from;
        }
        (from + delta_db)
            .round()
            .clamp(EqualiserBands::MIN_DB, EqualiserBands::MAX_DB)
    }

    pub(super) fn response_points(g: Geo, gains: &[f32; EqualiserBands::COUNT]) -> Vec<Pos2> {
        let response = EqualiserBands::response(gains, RESPONSE_POINTS)
            .unwrap_or_else(|| vec![0.0; RESPONSE_POINTS]);
        response
            .iter()
            .enumerate()
            .map(|(i, &db)| {
                pos2(
                    g.rect.min.x + LEFT + g.plot_w * i as f32 / (RESPONSE_POINTS - 1) as f32,
                    y_of_db(g, db),
                )
            })
            .collect()
    }

    /// Join each point to the midpoint of the next with a quadratic, flattened into four lines.
    pub(super) fn smoothed(points: &[Pos2]) -> Vec<Pos2> {
        if points.len() < 3 {
            return points.to_vec();
        }
        let mut out = vec![points[0]];
        for i in 1..points.len() - 1 {
            let p = points[i];
            let mid = pos2(
                (points[i].x + points[i + 1].x) * 0.5,
                (points[i].y + points[i + 1].y) * 0.5,
            );
            for step in 1..=4 {
                let t = step as f32 / 4.0;
                let u = 1.0 - t;
                out.push(pos2(
                    u * u * p.x + 2.0 * u * t * p.x + t * t * mid.x,
                    u * u * p.y + 2.0 * u * t * p.y + t * t * mid.y,
                ));
            }
        }
        if let Some(last) = points.last() {
            out.push(*last);
        }
        out
    }

    /// A strip of two vertices per sample: one on the curve, one on the 0 dB line.
    pub(super) fn area_mesh(points: &[Pos2], zero_y: f32, color: Color32) -> Mesh {
        let mut mesh = Mesh::default();
        for point in points {
            mesh.colored_vertex(*point, color);
            mesh.colored_vertex(pos2(point.x, zero_y), color);
        }
        for i in 0..points.len().saturating_sub(1) {
            let a = (i * 2) as u32;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 2, a + 1, a + 3);
        }
        mesh
    }

    fn cap(painter: &Painter, at: Pos2, radius: f32, color: Color32) {
        painter.circle_filled(at, radius, color);
    }

    fn bar(painter: &Painter, g: Geo, band: usize, gain: f32, grown: f32, color: Color32) {
        let half = 7.0 + 2.0 * grown;
        let len = gain.abs() * PER_DB;
        let x = centre_x(g, band);
        if len >= 3.0 {
            let top = if gain > 0.0 { g.zero - len } else { g.zero };
            let rect = Rect::from_min_size(pos2(x - half, top), vec2(2.0 * half, len));
            let radius = half.min(len * 0.5);
            painter.rect_filled(rect, CornerRadius::same(radius.round() as u8), color);
            if len > half {
                let square = Rect::from_min_size(
                    pos2(x - half, if gain > 0.0 { g.zero - half } else { g.zero }),
                    vec2(2.0 * half, half),
                );
                painter.rect_filled(square, CornerRadius::same(2), color);
            }
        } else {
            let rect = Rect::from_min_size(
                pos2(x - half - 1.0, g.zero - gain * PER_DB - 3.0),
                vec2(2.0 * (half + 1.0), 6.0),
            );
            painter.rect_filled(rect, CornerRadius::same(3), color);
        }
    }

    /// What one pointer or key press asked the model to change.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(super) enum Change {
        Set { band: usize, db: f32 },
        Reset { band: usize },
    }

    pub(super) fn show(
        ui: &mut Ui,
        rect: Rect,
        gains: &[f32; EqualiserBands::COUNT],
        on: bool,
        keys: bool,
        view: &mut super::EqualiserViewState,
    ) -> Option<Change> {
        view.graph = rect;
        let g = geometry(rect);
        let id = ui.scope_id().with("eq_band_graph");
        let response = ui
            .interact(rect, id, Sense::click_and_drag())
            .accessible_name("Equaliser bands");
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let hover = pointer
            .filter(|pos| rect.contains(*pos))
            .map(|pos| band_at(g, pos.x));

        let mut change = None;
        if response.clicked() || response.drag_started() {
            response.request_focus();
            // A kit dialog returns focus to its confirm button every frame, even when it has no
            // button. Keep the band in view state so the arrow keys still belong to the graph.
            view.focused = Some(hover.unwrap_or_else(|| view.focused.unwrap_or(0)));
        }
        if response.drag_started() {
            // The drag starts where the pointer went down, not where it is after the 4 pt slop.
            let origin = ui
                .input(|input| input.pointer.press_origin())
                .unwrap_or_else(|| response.interact_pointer_pos().unwrap_or(rect.center()));
            let band = band_at(g, origin.x);
            view.drag = Some(super::BandDrag {
                band,
                start_y: origin.y,
                start_db: gains[band],
                value: gains[band],
            });
            view.focused = Some(band);
        }
        if let Some(drag) = view.drag.as_mut() {
            if response.dragged() {
                let y = ui
                    .input(|input| input.pointer.interact_pos())
                    .map(|pos| pos.y)
                    .unwrap_or(drag.start_y);
                let next = snapped(drag.start_db, -(y - drag.start_y) / PER_DB);
                if (next - drag.value).abs() > f32::EPSILON {
                    drag.value = next;
                    change = Some(Change::Set {
                        band: drag.band,
                        db: next,
                    });
                }
            }
            if response.drag_stopped() {
                view.drag = None;
            }
        }
        if response.double_clicked() {
            let band = hover.unwrap_or_else(|| view.focused.unwrap_or(0));
            change = Some(Change::Reset { band });
        }

        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        if scroll != 0.0 && pointer.is_some_and(|at| rect.contains(at)) {
            let band = hover.unwrap_or_else(|| view.focused.unwrap_or(0));
            let steps = if scroll.abs() >= 40.0 {
                -scroll.signum()
            } else {
                (-scroll / 16.0).round()
            };
            let next = snapped(gains[band], steps * KEY_STEP_DB);
            if (next - gains[band]).abs() > f32::EPSILON {
                change = Some(Change::Set { band, db: next });
            }
        }

        if keys && view.focused.is_some() {
            let (left, right, up, down, reset) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::ArrowLeft),
                    input.key_pressed(egui::Key::ArrowRight),
                    input.key_pressed(egui::Key::ArrowUp),
                    input.key_pressed(egui::Key::ArrowDown),
                    input.key_pressed(egui::Key::Num0)
                        || input.key_pressed(egui::Key::Delete)
                        || input.key_pressed(egui::Key::Backspace),
                )
            });
            let band = view.focused.get_or_insert(0);
            let count = EqualiserBands::COUNT;
            if left {
                *band = (*band + count - 1) % count;
            }
            if right {
                *band = (*band + 1) % count;
            }
            if up {
                change = Some(Change::Set {
                    band: *band,
                    db: snapped(gains[*band], KEY_STEP_DB),
                });
            }
            if down {
                change = Some(Change::Set {
                    band: *band,
                    db: snapped(gains[*band], -KEY_STEP_DB),
                });
            }
            if reset {
                change = Some(Change::Reset { band: *band });
            }
        }

        draw(ui, &response, g, gains, on, keys, view, hover);
        change
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        ui: &mut Ui,
        response: &Response,
        g: Geo,
        gains: &[f32; EqualiserBands::COUNT],
        on: bool,
        keys: bool,
        view: &mut super::EqualiserViewState,
        hover: Option<usize>,
    ) {
        let colors = scheme(ui);
        let painter = ui.painter();
        let strength = attic_kit::animate_effects(
            ui.ctx(),
            response.id.with("live"),
            if on { 1.0 } else { 0.0 },
        );
        let strength = strength.clamp(0.0, 1.0);

        for band in 0..EqualiserBands::COUNT {
            let x = centre_x(g, band);
            painter.add(Shape::line(
                vec![
                    pos2(x, g.rect.min.y + TOP),
                    pos2(x, g.rect.min.y + TOP + PLOT_H),
                ],
                PathStroke::new(2.0, colors.outline_variant),
            ));
            cap(
                painter,
                pos2(x, g.rect.min.y + TOP),
                1.0,
                colors.outline_variant,
            );
            cap(
                painter,
                pos2(x, g.rect.min.y + TOP + PLOT_H),
                1.0,
                colors.outline_variant,
            );
        }
        painter.add(Shape::line(
            vec![
                pos2(g.rect.min.x + LEFT, g.zero),
                pos2(g.rect.max.x - END, g.zero),
            ],
            PathStroke::new(1.0, colors.outline),
        ));

        let cache_key = (*gains, g.rect);
        let points = match view.curve_cache.as_ref() {
            Some((key, rect, points)) if *key == cache_key.0 && *rect == cache_key.1 => {
                points.clone()
            }
            _ => {
                let points = response_points(g, gains);
                view.curve_cache = Some((*gains, g.rect, points.clone()));
                points
            }
        };
        if strength > 0.0 {
            let fill = colors.primary.gamma_multiply(0.16 * strength);
            painter.add(area_mesh(&points, g.zero, fill));
            let curve = smoothed(&points);
            painter.add(Shape::line(
                curve,
                PathStroke::new(2.0, colors.primary.gamma_multiply(0.8 * strength)),
            ));
        }

        let bar_color = mix(colors.outline, colors.primary, strength);
        let held = view
            .drag
            .map(|drag| drag.band)
            .or_else(|| view.focused.filter(|_| keys))
            .or(hover);
        let press =
            attic_kit::animate_alpha(ui.ctx(), response.id.with("press"), view.drag.is_some());
        for (band, &gain) in gains.iter().enumerate() {
            let grown = if held == Some(band) { 2.0 * press } else { 0.0 };
            bar(painter, g, band, gain, grown, bar_color);
        }

        if let Some(band) = view.focused.filter(|_| keys) {
            let column = Rect::from_min_size(
                pos2(centre_x(g, band) - g.column * 0.5, g.rect.min.y + TOP),
                vec2(g.column, PLOT_H),
            );
            attic_kit::focus_ring(painter, column, CornerRadii::same(8.0), colors.primary);
        }

        let label_alpha = 0.6 + 0.4 * strength;
        let label_color = colors.on_surface_variant.gamma_multiply(label_alpha);
        for (i, text) in [EqualiserBands::MAX_DB, 0.0, EqualiserBands::MIN_DB]
            .map(EqualiserBands::format_db)
            .iter()
            .enumerate()
        {
            let y = g.rect.min.y + TOP + PLOT_H * i as f32 * 0.5;
            let width = attic_kit::text_width(ui, TextStyle::LabelSmall, text);
            paint_line(
                ui,
                TextStyle::LabelSmall,
                text,
                label_color,
                g.rect.min.x + LEFT - 6.0 - width,
                y,
                width,
            );
        }
        let labels_top = g.rect.min.y + TOP + PLOT_H + 8.0;
        for (band, text) in LABELS.iter().enumerate() {
            let width = attic_kit::text_width(ui, TextStyle::LabelSmall, text);
            paint_line(
                ui,
                TextStyle::LabelSmall,
                text,
                label_color,
                centre_x(g, band) - width * 0.5,
                labels_top + 8.0,
                g.column,
            );
        }

        if let Some(band) = held {
            let gain = gains[band];
            let bubble = fmt(strings::EQUALISER_DB, &[&EqualiserBands::format_db(gain)]);
            let text_width = attic_kit::text_width(ui, TextStyle::LabelMediumEmphasized, &bubble);
            let width = text_width.max(58.0) + 20.0;
            let x = (centre_x(g, band) - width * 0.5)
                .clamp(g.rect.min.x + 4.0, g.rect.max.x - 4.0 - width);
            let y = g.zero - gain.max(0.0) * PER_DB - 8.0 - 26.0;
            let rect = Rect::from_min_size(pos2(x, y), vec2(width, 26.0));
            let alpha = if view.drag.is_some() {
                press
            } else {
                attic_kit::animate_alpha(ui.ctx(), response.id.with("hover"), true)
            };
            painter.rect_filled(
                rect,
                CornerRadius::same(13),
                colors.inverse_surface.gamma_multiply(alpha),
            );
            paint_line(
                ui,
                TextStyle::LabelMediumEmphasized,
                &bubble,
                colors.inverse_on_surface.gamma_multiply(alpha),
                rect.center().x - text_width * 0.5,
                rect.center().y,
                text_width,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The pieces both surfaces share.

fn title_row(ui: &mut Ui, rect: Rect, on: bool, intents: &mut Vec<EqualiserIntent>) {
    let title_rect = Rect::from_min_size(rect.min, vec2(rect.width() - 104.0, rect.height()));
    let title = ui.interact(title_rect, ui.scope_id().with("eq_title"), Sense::click());
    paint_line(
        ui,
        TextStyle::HeadlineSmallEmphasized,
        strings::EQUALISER,
        scheme(ui).on_surface,
        rect.min.x,
        rect.center().y,
        title_rect.width(),
    );
    if title.clicked() {
        intents.push(EqualiserIntent::SetOn(!on));
    }
    let close_x = rect.max.x - 48.0;
    let switch_x = close_x - 8.0 - 48.0;
    let y = rect.center().y - 24.0;
    at(
        ui,
        Rect::from_min_size(pos2(switch_x, y), vec2(48.0, 48.0)),
        |ui| {
            if switch(ui, on, SwitchOpts::new()).clicked() {
                intents.push(EqualiserIntent::SetOn(!on));
            }
        },
    );
    at(
        ui,
        Rect::from_min_size(pos2(close_x, y), vec2(48.0, 48.0)),
        |ui| {
            if icon_button(
                ui,
                attic_kit::Symbol::Close,
                strings::CLOSE,
                IconButtonOpts::default(),
            )
            .clicked()
            {
                intents.push(EqualiserIntent::Close);
            }
        },
    );
}

fn scope_cell(ui: &mut Ui, scope: EqScope, title: &str, detail: &str) {
    let colors = scheme(ui);
    let rect = ui.max_rect();
    let (glyph, filled) = match scope {
        EqScope::Default => (attic_kit::Symbol::LibraryMusic, false),
        EqScope::Album => (attic_kit::Symbol::Album, true),
        EqScope::Song => (attic_kit::Symbol::MusicNote, true),
    };
    let own = scope != EqScope::Default;
    let lead = Rect::from_min_size(
        pos2(rect.min.x + 16.0, rect.center().y - 20.0),
        Vec2::splat(40.0),
    );
    let radius = if own { 12.0 } else { 20.0 };
    ui.painter().rect_filled(
        lead,
        CornerRadius::same(radius as u8),
        if own {
            colors.primary
        } else {
            colors.secondary_container
        },
    );
    let mut circle = ui.new_child(
        UiBuilder::new()
            .max_rect(lead)
            .layout(Layout::centered_and_justified(egui::Direction::TopDown)),
    );
    attic_kit::symbol(
        &mut circle,
        glyph,
        24.0,
        filled,
        if own {
            colors.on_primary
        } else {
            colors.on_secondary_container
        },
    );
    let text_x = lead.max.x + 16.0;
    let title_color = if own {
        colors.on_primary_container
    } else {
        colors.on_surface
    };
    let detail_color = if own {
        colors.on_primary_container
    } else {
        colors.on_surface_variant
    };
    paint_line(
        ui,
        TextStyle::TitleLargeEmphasized,
        title,
        title_color,
        text_x,
        rect.min.y + 27.0,
        rect.max.x - text_x - 16.0,
    );
    paint_line(
        ui,
        TextStyle::BodyMedium,
        detail,
        detail_color,
        text_x,
        rect.min.y + 49.0,
        rect.max.x - text_x - 16.0,
    );
}

fn scope_text(scope: EqScope, song: &str, album: Option<&str>) -> (&'static str, String) {
    match scope {
        EqScope::Default => (
            strings::EQUALISER_SCOPE_DEFAULT,
            strings::EQUALISER_SCOPE_DEFAULT_BODY.to_owned(),
        ),
        EqScope::Album => (
            strings::EQUALISER_SCOPE_ALBUM,
            album.unwrap_or("").to_owned(),
        ),
        EqScope::Song => (strings::EQUALISER_SCOPE_SONG, song.to_owned()),
    }
}

fn menu_id(key: &str) -> Id {
    Id::NULL.with("eq_preset_menu").with(key)
}

fn preset_menu(
    ui: &mut Ui,
    chip: &EqPresetChip,
    anchor: MenuAnchor,
    intents: &mut Vec<EqualiserIntent>,
) {
    let id = menu_id(&chip.key);
    let name = chip.name.clone();
    let user_id = chip.user_id.unwrap_or_default();
    menu(ui, id, anchor, |menu: &mut Menu<'_>| {
        let mut rename = MenuItem::new(strings::RENAME);
        rename.symbol = Some(attic_kit::Symbol::Edit);
        if menu.item(rename) {
            intents.push(EqualiserIntent::RenamePresetOpen {
                id: user_id,
                name: name.clone(),
            });
        }
        let mut delete = MenuItem::new(strings::EQUALISER_DELETE_PRESET);
        delete.symbol = Some(attic_kit::Symbol::Delete);
        delete.danger = true;
        if menu.item(delete) {
            intents.push(EqualiserIntent::DeletePresetOpen {
                id: user_id,
                name: name.clone(),
            });
        }
    });
}

fn preset_chips(
    ui: &mut Ui,
    rect: Rect,
    editor: &EqualiserEditorState,
    on: bool,
    view: &mut EqualiserViewState,
    intents: &mut Vec<EqualiserIntent>,
) {
    let colors = scheme(ui);
    let (container, content) = if on {
        (colors.primary, colors.on_primary)
    } else {
        (colors.secondary_container, colors.on_secondary_container)
    };
    view.chips.clear();
    let mut hits: Vec<(EqPresetChip, Rect, bool, bool)> = Vec::new();
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing = vec2(attic_kit::space::CHIP_GAP, 0.0);
    child.set_width((rect.width() - 24.0).max(0.0));
    child.add_space(12.0);
    egui::ScrollArea::horizontal()
        .id_salt("eq_preset_chips")
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.x = attic_kit::space::CHIP_GAP;
            if editor.selected.is_none() {
                let response = filter_chip(
                    ui,
                    strings::EQUALISER_PRESET_CUSTOM,
                    true,
                    ChipOpts {
                        selected_container: Some(container),
                        selected_content: Some(content),
                        ..ChipOpts::default()
                    },
                );
                view.chips.push(("custom".to_owned(), response.rect));
                if response.clicked() && !on {
                    intents.push(EqualiserIntent::ChoosePreset {
                        key: "custom".to_owned(),
                    });
                }
                let save_opts = ButtonOpts {
                    variant: ButtonVariant::Text,
                    leading: Some(attic_kit::Symbol::Add),
                    leading_filled: false,
                    ..ButtonOpts::default()
                };
                if button(ui, strings::EQUALISER_SAVE_PRESET, save_opts).clicked() {
                    intents.push(EqualiserIntent::SaveAsPreset);
                }
            }
            for chip in &editor.presets {
                let selected = editor
                    .selected
                    .as_ref()
                    .is_some_and(|own| own.key == chip.key);
                let trailing = chip.is_user().then_some(attic_kit::Symbol::MoreVert);
                let response = filter_chip(
                    ui,
                    &chip.name,
                    selected,
                    ChipOpts {
                        selected_container: Some(container),
                        selected_content: Some(content),
                        trailing,
                        ..ChipOpts::default()
                    },
                );
                view.chips.push((chip.key.clone(), response.rect));
                if response.clicked() && (!selected || !on) {
                    intents.push(EqualiserIntent::ChoosePreset {
                        key: chip.key.clone(),
                    });
                }
                if chip.is_user() {
                    hits.push((
                        chip.clone(),
                        response.rect,
                        selected,
                        response.secondary_clicked(),
                    ));
                }
            }
        });
    child.add_space(12.0);

    for (chip, rect, selected, secondary) in hits {
        if secondary {
            let at = ui.input(|input| input.pointer.interact_pos().unwrap_or(rect.center()));
            open_context_menu(ui.ctx(), menu_id(&chip.key), at);
            continue;
        }
        if selected {
            let more = Rect::from_min_size(
                pos2(rect.max.x - 26.0, rect.center().y - 12.0),
                vec2(26.0, 24.0),
            );
            if ui
                .interact(more, menu_id(&chip.key).with("more"), Sense::click())
                .clicked()
            {
                open_menu(
                    ui.ctx(),
                    menu_id(&chip.key),
                    MenuAnchor::Under(rect, Align::RIGHT),
                );
            }
        }
        preset_menu(ui, &chip, MenuAnchor::AtPointer(rect.center()), intents);
    }
}

fn editor_cell(
    ui: &mut Ui,
    editor: &EqualiserEditorState,
    on: bool,
    song: &str,
    view: &mut EqualiserViewState,
    intents: &mut Vec<EqualiserIntent>,
) {
    let cell = ui.max_rect();
    let chips = Rect::from_min_size(pos2(cell.min.x, cell.min.y + 4.0), vec2(cell.width(), 48.0));
    preset_chips(ui, chips, editor, on, view, intents);
    let graph_rect = Rect::from_min_size(
        pos2(cell.min.x, chips.max.y - 8.0),
        vec2(cell.width(), 236.0),
    );
    let keys = editor.dialog.is_none();
    if let Some(change) = graph::show(ui, graph_rect, editor.curve.gains(), on, keys, view) {
        match change {
            graph::Change::Set { band, db } => {
                intents.push(EqualiserIntent::SetBand { index: band, db })
            }
            graph::Change::Reset { band } => {
                intents.push(EqualiserIntent::ResetBand { index: band })
            }
        }
    }
    let _ = song;
}

fn actions_block(
    ui: &mut Ui,
    rect: Rect,
    model: &EqualiserSheetState,
    intents: &mut Vec<EqualiserIntent>,
) {
    let colors = scheme(ui);
    let (actions, caption): (Vec<(&str, ButtonOpts, EqualiserIntent)>, String) = match model.scope {
        EqScope::Default => {
            let mut actions = vec![(
                strings::EQUALISER_SAVE_SONG,
                ButtonOpts {
                    variant: ButtonVariant::Filled,
                    fill_width: true,
                    ..ButtonOpts::default()
                },
                EqualiserIntent::SetScope(EqScope::Song),
            )];
            if model.can_save_for_album {
                actions.push((
                    strings::EQUALISER_SAVE_ALBUM,
                    ButtonOpts {
                        variant: ButtonVariant::Tonal,
                        fill_width: true,
                        ..ButtonOpts::default()
                    },
                    EqualiserIntent::SetScope(EqScope::Album),
                ));
            }
            (actions, strings::EQUALISER_SAVED_NOTE.to_owned())
        }
        EqScope::Album => (
            vec![
                (
                    strings::EQUALISER_SAVE_SONG,
                    ButtonOpts {
                        variant: ButtonVariant::Filled,
                        fill_width: true,
                        ..ButtonOpts::default()
                    },
                    EqualiserIntent::SetScope(EqScope::Song),
                ),
                (
                    strings::EQUALISER_USE_DEFAULT,
                    ButtonOpts {
                        variant: ButtonVariant::Outlined,
                        fill_width: true,
                        ..ButtonOpts::default()
                    },
                    EqualiserIntent::SetScope(EqScope::Default),
                ),
            ],
            strings::EQUALISER_REMOVES_ALBUM.to_owned(),
        ),
        EqScope::Song => {
            let own_to_album = model.removal == Some(EqRemoval::SongToAlbum);
            (
                vec![(
                    if own_to_album {
                        strings::EQUALISER_USE_ALBUM
                    } else {
                        strings::EQUALISER_USE_DEFAULT
                    },
                    ButtonOpts {
                        variant: ButtonVariant::Outlined,
                        fill_width: true,
                        ..ButtonOpts::default()
                    },
                    EqualiserIntent::SetScope(if own_to_album {
                        EqScope::Album
                    } else {
                        EqScope::Default
                    }),
                )],
                strings::EQUALISER_REMOVES_SONG.to_owned(),
            )
        }
    };
    let gap = 8.0;
    let width = (rect.width() - gap * (actions.len() as f32 - 1.0)) / actions.len() as f32;
    for (i, (label, opts, intent)) in actions.iter().enumerate() {
        let button_rect = Rect::from_min_size(
            pos2(rect.min.x + i as f32 * (width + gap), rect.min.y + 16.0),
            vec2(width, 40.0),
        );
        at(ui, button_rect, |ui| {
            if button(ui, label, *opts).clicked() {
                intents.push(intent.clone());
            }
        });
    }
    paint_line(
        ui,
        TextStyle::BodySmall,
        &caption,
        colors.on_surface_variant,
        rect.min.x,
        rect.min.y + 66.0 + 8.0,
        rect.width(),
    );
}

fn preset_name_dialog(
    ui: &mut Ui,
    dialog_state: &EqPresetDialog,
    editor: &EqualiserEditorState,
    view: &mut EqualiserViewState,
    intents: &mut Vec<EqualiserIntent>,
) {
    let key = match dialog_state {
        EqPresetDialog::Save => "save".to_owned(),
        EqPresetDialog::Rename { id, .. } => format!("rename:{id}"),
        EqPresetDialog::Delete { id, .. } => format!("delete:{id}"),
    };
    if view.preset_dialog_key.as_deref() != Some(key.as_str()) {
        view.preset_dialog_key = Some(key.clone());
        view.preset_name = match dialog_state {
            EqPresetDialog::Rename { name, .. } => name.clone(),
            _ => String::new(),
        };
    }
    let (title, confirm, destructive, has_field, body) = match dialog_state {
        EqPresetDialog::Save => (
            strings::EQUALISER_SAVE_PRESET.to_owned(),
            strings::SAVE,
            false,
            true,
            None,
        ),
        EqPresetDialog::Rename { .. } => (
            strings::EQUALISER_RENAME_PRESET_TITLE.to_owned(),
            strings::RENAME,
            false,
            true,
            None,
        ),
        EqPresetDialog::Delete { name, .. } => (
            fmt(strings::EQUALISER_DELETE_PRESET_TITLE, &[name]),
            strings::EQUALISER_DELETE_PRESET,
            true,
            false,
            Some(strings::EQUALISER_DELETE_PRESET_BODY),
        ),
    };
    // The rename dialog keeps its own name; every other dialog checks all presets.
    let except_id = match dialog_state {
        EqPresetDialog::Rename { id, .. } => Some(*id),
        _ => None,
    };
    let taken = editor.name_taken(&view.preset_name, except_id);
    let error = if taken {
        Some(strings::EQUALISER_PRESET_NAME_TAKEN)
    } else {
        None
    };
    let response = dialog(
        ui,
        Id::NULL.with("eq_preset_dialog").with(&key),
        DialogOpts {
            width: 400.0,
            body,
            confirm,
            dismiss: Some(strings::CANCEL),
            destructive,
            content_height: has_field.then_some(64.0),
        },
        DialogHead::Title(&title),
        |ui| {
            if has_field {
                dialog_text_field(
                    ui,
                    &mut view.preset_name,
                    strings::EQUALISER_PRESET_NAME_LABEL,
                    FieldOpts {
                        error,
                        caret_at_end: matches!(dialog_state, EqPresetDialog::Rename { .. }),
                        ..FieldOpts::default()
                    },
                );
            }
        },
        |_| {},
    );
    if response.dismissed {
        intents.push(EqualiserIntent::CancelPresetDialog);
        return;
    }
    if !response.confirmed {
        return;
    }
    match dialog_state {
        EqPresetDialog::Save => {
            let name = view.preset_name.trim();
            if !name.is_empty() && !editor.name_taken(name, None) {
                intents.push(EqualiserIntent::SavePreset {
                    name: name.to_owned(),
                });
            }
        }
        EqPresetDialog::Rename { id, .. } => {
            let name = view.preset_name.trim();
            if !name.is_empty() && !editor.name_taken(name, Some(*id)) {
                intents.push(EqualiserIntent::RenamePreset {
                    id: *id,
                    name: name.to_owned(),
                });
            }
        }
        EqPresetDialog::Delete { id, .. } => {
            intents.push(EqualiserIntent::DeletePreset { id: *id })
        }
    }
}

// ---------------------------------------------------------------------------
// The two screens.

/// Draws the 720-wide equaliser dialog for the song that is playing.
pub fn show_dialog(
    ui: &mut Ui,
    model: &EqualiserSheetState,
    _covers: &dyn Covers,
    view: &mut EqualiserViewState,
) -> Vec<EqualiserIntent> {
    let mut intents = Vec::new();
    let has_actions =
        model.can_save_for_song || model.can_save_for_album || model.removal.is_some();
    let content_h = if model.editor.on {
        if has_actions { 500.0 } else { 418.0 }
    } else if has_actions {
        526.0
    } else {
        444.0
    };
    dialog(
        ui,
        Id::NULL.with("eq_dialog"),
        DialogOpts {
            width: 720.0,
            body: None,
            confirm: "",
            dismiss: None,
            destructive: false,
            content_height: Some(content_h),
        },
        DialogHead::None,
        |ui| {
            let surface = ui.max_rect();
            let x = surface.min.x + 24.0;
            let width = (surface.width() - 48.0).max(0.0);
            let y = surface.min.y;
            at(
                ui,
                Rect::from_min_size(pos2(x, y), vec2(width, 40.0)),
                |ui| {
                    let rect = ui.max_rect();
                    title_row(ui, rect, model.editor.on, &mut intents);
                },
            );
            let mut y = y + 40.0;
            if model.editor.on {
                y += 12.0;
            } else {
                at(
                    ui,
                    Rect::from_min_size(pos2(x, y + 2.0), vec2(width, 20.0)),
                    |ui| {
                        attic_kit::secondary_text(
                            ui,
                            TextStyle::BodyMedium,
                            strings::EQUALISER_OFF_NOTE,
                        );
                    },
                );
                y += 38.0;
            }
            let (scope_title, scope_detail) =
                scope_text(model.scope, &model.song_title, model.album_name.as_deref());
            let scope_color =
                (model.scope != EqScope::Default).then(|| scheme(ui).primary_container);
            fixed_cell(
                ui,
                Rect::from_min_size(pos2(x, y), vec2(width, 72.0)),
                0,
                2,
                scope_color,
                |ui| scope_cell(ui, model.scope, scope_title, &scope_detail),
            );
            y += 72.0;
            fixed_cell(
                ui,
                Rect::from_min_size(pos2(x, y), vec2(width, 292.0)),
                1,
                2,
                None,
                |ui| {
                    editor_cell(
                        ui,
                        &model.editor,
                        model.editor.on,
                        &model.song_title,
                        view,
                        &mut intents,
                    )
                },
            );
            y += 292.0;
            if has_actions {
                at(
                    ui,
                    Rect::from_min_size(pos2(x, y), vec2(width, 82.0)),
                    |ui| {
                        let rect = ui.max_rect();
                        actions_block(ui, rect, model, &mut intents);
                    },
                );
            }
        },
        |_| {},
    );
    if let Some(dialog_state) = &model.editor.dialog {
        preset_name_dialog(ui, dialog_state, &model.editor, view, &mut intents);
    }
    intents
}

/// Draws Settings › Playback › Equaliser: the default curve and the own settings.
pub fn show_page(
    ui: &mut Ui,
    model: &EqualiserPageState,
    covers: &dyn Covers,
    view: &mut EqualiserViewState,
) -> Vec<EqualiserIntent> {
    let mut intents = Vec::new();
    let offset = view.page_scroll;
    let bar = large_title_page(ui, strings::EQUALISER, offset, true, |ui| {
        let id = ui.scope_id().with("eq_page_scroll");
        let output = scroll_area(ui, id, attic_kit::ScrollOpts::default(), |ui| {
            centered(ui, |ui| {
                large_title(ui, strings::EQUALISER, 20.0);
                let row = set_switch_row(
                    ui,
                    strings::EQUALISER_USE,
                    model.editor.on,
                    (!model.editor.on).then_some(strings::EQUALISER_OFF_NOTE),
                    Some(attic_kit::Symbol::Equalizer),
                );
                if row.clicked() {
                    intents.push(EqualiserIntent::SetOn(!model.editor.on));
                }
                settings_section(ui, strings::EQUALISER_DEFAULT);
                let y = ui.cursor().min.y;
                let width = ui.available_width();
                let x = ui.max_rect().min.x;
                let (scope_title, scope_detail) = scope_text(EqScope::Default, "", None);
                fixed_cell(
                    ui,
                    Rect::from_min_size(pos2(x, y), vec2(width, 72.0)),
                    0,
                    2,
                    None,
                    |ui| scope_cell(ui, EqScope::Default, scope_title, &scope_detail),
                );
                fixed_cell(
                    ui,
                    Rect::from_min_size(pos2(x, y + 74.0), vec2(width, 292.0)),
                    1,
                    2,
                    None,
                    |ui| editor_cell(ui, &model.editor, model.editor.on, "", view, &mut intents),
                );
                ui.advance_cursor_after_rect(Rect::from_min_size(pos2(x, y), vec2(width, 366.0)));
                own_lists(ui, model, covers, &mut intents);
                ui.add_space(attic_kit::space::DOCK_CLEARANCE + attic_kit::space::PLAYER_BAR);
            });
        });
        view.page_scroll = output.offset;
    });
    // A page under Settings goes back to it, like the licences.
    if bar.back {
        intents.push(EqualiserIntent::Close);
    }
    if let Some(dialog_state) = &model.editor.dialog {
        preset_name_dialog(ui, dialog_state, &model.editor, view, &mut intents);
    }
    intents
}

fn own_lists(
    ui: &mut Ui,
    model: &EqualiserPageState,
    covers: &dyn Covers,
    intents: &mut Vec<EqualiserIntent>,
) {
    if model.albums.is_empty() && model.songs.is_empty() {
        settings_section(ui, strings::EQUALISER_OWN_NONE_TITLE);
        set_note(ui, strings::EQUALISER_OWN_NONE, |_| {});
        return;
    }
    if !model.albums.is_empty() {
        settings_section(ui, strings::EQUALISER_OWN_ALBUMS);
        own_group(ui, &model.albums, covers, intents, true);
    }
    if !model.songs.is_empty() {
        settings_section(ui, strings::EQUALISER_OWN_SONGS);
        own_group(ui, &model.songs, covers, intents, false);
    }
}

fn own_group(
    ui: &mut Ui,
    rows: &[EqOwnRow],
    covers: &dyn Covers,
    intents: &mut Vec<EqualiserIntent>,
    albums: bool,
) {
    let count = rows.len();
    for (index, row) in rows.iter().enumerate() {
        group_cell(ui, index, count, CellOpts::default(), |ui| {
            let mut remove = |ui: &mut Ui| {
                let description = fmt(strings::EQUALISER_OWN_REMOVE_CD, &[&row.title]);
                if icon_button(
                    ui,
                    attic_kit::Symbol::Close,
                    &description,
                    IconButtonOpts {
                        dense: true,
                        ..IconButtonOpts::default()
                    },
                )
                .clicked()
                {
                    intents.push(EqualiserIntent::RemoveOwn(row.target.clone()));
                }
            };
            let trailing = |ui: &mut Ui| {
                attic_kit::text_aligned(
                    ui,
                    TextStyle::Figures,
                    &row.preset,
                    scheme(ui).on_surface_variant,
                    Align::LEFT,
                    1,
                );
                ui.add_space(12.0);
                remove(ui);
            };
            let response = if albums {
                collection_row(
                    ui,
                    &row.title,
                    &row.subtitle,
                    attic_kit::CollectionRowOpts {
                        clickable: false,
                        ..attic_kit::CollectionRowOpts::default()
                    },
                    |ui| {
                        let art = covers.texture(&CoverKey::Album(row.key.clone()), 56.0);
                        attic_kit::cover(ui, art, Some(56.0), attic_kit::CoverShape::BySize);
                    },
                    Some(trailing),
                )
            } else {
                let art = covers.texture(&CoverKey::Track(row.key.clone()), 48.0);
                song_row(
                    ui,
                    &row.title,
                    &row.subtitle,
                    RowLead::Cover(art),
                    SongRowOpts {
                        clickable: false,
                        ..SongRowOpts::default()
                    },
                    trailing,
                )
            };
            let delete = ui.input(|input| {
                input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace)
            });
            if delete && response.response.has_focus() {
                intents.push(EqualiserIntent::RemoveOwn(row.target.clone()));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::settings::equaliser::{
        EditorInput, PageInput, SheetInput, build_editor, build_page, build_sheet,
    };
    use crate::screens::NoCovers;
    use crate::services::equaliser::UserPreset;
    use attic_audio::eq::{EqCurve, EqualiserState};
    use attic_core::models::{Album, Artist, FolderPlaylist, Library, Track};
    use std::path::PathBuf;

    fn track() -> Track {
        Track {
            key: "Music/Artist/Paper Lanterns/Paper Lanterns.mp3|Paper Lanterns".to_owned(),
            media_id: 1,
            title: "Paper Lanterns".to_owned(),
            artist: "Singer".to_owned(),
            artist_keys: vec!["singer".to_owned()],
            album: Some("Paper Lanterns".to_owned()),
            album_key: Some("paper-lanterns".to_owned()),
            folder: None,
            track_number: Some(1),
            duration_ms: 210_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("/Music/Paper Lanterns.mp3"),
        }
    }

    fn library() -> Library {
        let track = track();
        let album = Album {
            key: "paper-lanterns".to_owned(),
            name: "Paper Lanterns".to_owned(),
            artist: "Singer".to_owned(),
            artist_key: Some("singer".to_owned()),
            tracks: vec![track.clone()],
            year: None,
        };
        let artist = Artist {
            key: "singer".to_owned(),
            name: "Singer".to_owned(),
            tracks: vec![track.clone()],
            albums: vec![album.clone()],
        };
        Library::new(
            vec![track],
            vec![album],
            vec![artist],
            Vec::<FolderPlaylist>::new(),
        )
    }

    fn user_presets() -> Vec<UserPreset> {
        vec![UserPreset {
            id: 7,
            name: "My curve".to_owned(),
            curve: EqCurve::new([0.0, 1.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        }]
    }

    fn sheet(on: bool) -> EqualiserSheetState {
        let library = library();
        let track = &library.tracks[0];
        let state = EqualiserState::empty();
        let editor = build_editor(&EditorInput {
            on,
            curve: EqCurve::new([4.0, 2.0, 0.0, -2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]),
            user_presets: &user_presets(),
            dialog: None,
        });
        build_sheet(&SheetInput {
            editor,
            track,
            library: &library,
            state: &state,
        })
    }

    fn page() -> EqualiserPageState {
        let library = library();
        let state = EqualiserState::empty();
        build_page(&PageInput {
            state: &state,
            user_presets: &user_presets(),
            library: &library,
            dialog: None,
        })
    }

    #[test]
    fn snapped_holds_a_resting_band_then_lands_on_whole_decibels() {
        assert_eq!(2.5, graph::snapped(2.5, 0.4));
        assert_eq!(3.0, graph::snapped(2.5, 0.6));
        assert_eq!(-2.0, graph::snapped(0.0, -2.4));
        assert_eq!(EqualiserBands::MAX_DB, graph::snapped(0.0, 40.0));
        assert_eq!(EqualiserBands::MIN_DB, graph::snapped(0.0, -40.0));
    }

    #[test]
    fn the_band_under_any_x_is_clamped_to_ten_bands() {
        let g = graph::geometry(Rect::from_min_size(pos2(100.0, 50.0), vec2(672.0, 236.0)));
        assert_eq!(0, graph::band_at(g, 0.0));
        assert_eq!(0, graph::band_at(g, g.rect.min.x + 40.0));
        assert_eq!(9, graph::band_at(g, g.rect.max.x));
        assert!(graph::centre_x(g, 0) < graph::centre_x(g, 9));
        assert!((graph::y_of_db(g, 4.0) - (g.zero - 32.0)).abs() < 1e-5);
    }

    #[test]
    fn the_response_is_a_strip_with_two_vertices_per_sample() {
        let g = graph::geometry(Rect::from_min_size(pos2(0.0, 0.0), vec2(672.0, 236.0)));
        let points = graph::response_points(g, &[0.0; 10]);
        assert_eq!(96, points.len());
        let line = graph::smoothed(&points);
        assert!(line.len() > points.len());
        let mesh = graph::area_mesh(&line, g.zero, Color32::WHITE);
        assert_eq!(line.len() * 2, mesh.vertices.len());
        assert_eq!((line.len() - 1) * 6, mesh.indices.len());
    }

    #[derive(Default)]
    struct GraphState {
        view: EqualiserViewState,
        changes: Vec<graph::Change>,
    }

    #[test]
    fn the_graph_turns_a_vertical_drag_into_a_band_change() {
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(672.0, 236.0));
        let state = GraphState::default();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1000.0, 600.0))
            .with_max_steps(240)
            .with_context_setup(setup(attic_kit::Scheme::app(false)))
            .build_ui_state(
                move |ui, st: &mut GraphState| {
                    if let Some(change) =
                        graph::show(ui, rect, &[0.0; 10], true, true, &mut st.view)
                    {
                        st.changes.push(change);
                    }
                },
                state,
            );
        harness.run();
        let g = graph::geometry(rect);
        let at = pos2(graph::centre_x(g, 0), g.zero);
        harness.hover_at(at);
        harness.drag_at(at);
        harness.step();
        harness.hover_at(pos2(at.x, at.y - 48.0));
        harness.step();
        harness.drop_at(pos2(at.x, at.y - 48.0));
        harness.step();
        assert!(
            harness.state().changes.iter().any(|change| {
                matches!(change, graph::Change::Set { band, db } if *band == 0 && *db > 0.0)
            }),
            "{:?}",
            harness.state().changes
        );
    }

    #[test]
    fn dialog_draws_without_panicking_when_on() {
        let model = sheet(true);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(attic_kit::Scheme::app(false)))
            .build_ui_state(
                |ui, view: &mut EqualiserViewState| {
                    let _ = show_dialog(ui, &model, &NoCovers, view);
                },
                EqualiserViewState::default(),
            );
        harness.run();
        assert!(harness.state().graph.width() > 0.0);
    }

    #[test]
    fn dialog_draws_without_panicking_when_off_with_preset_dialog() {
        let mut model = sheet(false);
        model.editor.dialog = Some(EqPresetDialog::Save);
        let mut view = EqualiserViewState::default();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(960.0, 640.0))
            .with_max_steps(240)
            .with_accessibility_check(false)
            .with_context_setup(setup(attic_kit::Scheme::app(false)))
            .build_ui(|ui| {
                let _ = show_dialog(ui, &model, &NoCovers, &mut view);
            });
        harness.run();
    }

    #[derive(Default)]
    struct PageState {
        view: EqualiserViewState,
        intents: Vec<EqualiserIntent>,
    }

    #[test]
    fn the_page_back_arrow_closes_it() {
        use egui_kittest::kittest::Queryable;
        let model = page();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(attic_kit::Scheme::app(false)))
            .build_ui_state(
                |ui, st: &mut PageState| {
                    let drawn = show_page(ui, &model, &NoCovers, &mut st.view);
                    st.intents.extend(drawn);
                },
                PageState::default(),
            );
        harness.run();
        let at = harness.get_by_label("Back").rect().center();
        harness.hover_at(at);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.step();
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|intent| matches!(intent, EqualiserIntent::Close)),
            "{:?}",
            harness.state().intents
        );
    }

    #[test]
    fn page_draws_without_panicking() {
        let model = page();
        let mut view = EqualiserViewState::default();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(attic_kit::Scheme::app(false)))
            .build_ui(|ui| {
                let _ = show_page(ui, &model, &NoCovers, &mut view);
            });
        harness.run();
    }

    fn setup(scheme: attic_kit::Scheme) -> impl FnOnce(&egui::Context) {
        move |ctx| {
            attic_kit::theme::install(ctx);
            attic_kit::set_app_scheme(ctx, &scheme);
        }
    }

    #[derive(Default)]
    struct DragState {
        model: Option<EqualiserSheetState>,
        view: EqualiserViewState,
        intents: Vec<EqualiserIntent>,
    }

    #[test]
    fn dragging_a_band_emits_a_set_band_intent_inside_the_range() {
        let scheme = attic_kit::Scheme::app(false);
        let state = DragState {
            model: Some(sheet(true)),
            ..DragState::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(scheme))
            .build_ui_state(
                |ui, st: &mut DragState| {
                    if let Some(model) = st.model.as_ref() {
                        let drawn = show_dialog(ui, model, &NoCovers, &mut st.view);
                        st.intents.extend(drawn);
                    }
                },
                state,
            );
        harness.run();
        let g = graph::geometry(harness.state().view.graph);
        let band = 2;
        let x = graph::centre_x(g, band);
        let y = g.zero;
        harness.hover_at(pos2(x, y));
        harness.step();
        harness.drag_at(pos2(x, y));
        harness.step();
        harness.hover_at(pos2(x, y - 48.0));
        harness.step();
        harness.drop_at(pos2(x, y - 48.0));
        harness.step();
        let matches: Vec<_> = harness
            .state()
            .intents
            .iter()
            .filter(
                |intent| matches!(intent, EqualiserIntent::SetBand { index, .. } if *index == band),
            )
            .collect();
        assert!(
            !matches.is_empty(),
            "no SetBand from a drag: {:?}",
            harness.state().intents
        );
        for intent in matches {
            if let EqualiserIntent::SetBand { db, .. } = intent {
                assert!(
                    (EqualiserBands::MIN_DB..=EqualiserBands::MAX_DB).contains(db),
                    "db {db}"
                );
            }
        }
    }

    fn click_at(harness: &egui_kittest::Harness<'_, DragState>, at: Pos2) {
        harness.hover_at(at);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    #[test]
    fn clicking_a_preset_chip_emits_its_intent() {
        let scheme = attic_kit::Scheme::app(false);
        let state = DragState {
            model: Some(sheet(true)),
            ..DragState::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(scheme))
            .build_ui_state(
                |ui, st: &mut DragState| {
                    if let Some(model) = st.model.as_ref() {
                        let drawn = show_dialog(ui, model, &NoCovers, &mut st.view);
                        st.intents.extend(drawn);
                    }
                },
                state,
            );
        harness.run();
        let rect = harness
            .state()
            .view
            .chips
            .iter()
            .find(|(key, _)| key == "flat")
            .map(|(_, rect)| *rect)
            .expect("the built-in Flat chip");
        click_at(&harness, rect.center());
        harness.step();
        assert!(
            harness.state().intents.iter().any(|intent| {
                matches!(intent, EqualiserIntent::ChoosePreset { key } if key == "flat")
            }),
            "{:?}",
            harness.state().intents
        );
    }

    #[test]
    fn arrows_move_the_focused_band_by_one_decibel() {
        let scheme = attic_kit::Scheme::app(false);
        let state = DragState {
            model: Some(sheet(true)),
            ..DragState::default()
        };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_max_steps(240)
            .with_context_setup(setup(scheme))
            .build_ui_state(
                |ui, st: &mut DragState| {
                    if let Some(model) = st.model.as_ref() {
                        let drawn = show_dialog(ui, model, &NoCovers, &mut st.view);
                        st.intents.extend(drawn);
                    }
                },
                state,
            );
        harness.run();
        let g = graph::geometry(harness.state().view.graph);
        let at = pos2(graph::centre_x(g, 0), g.zero);
        click_at(&harness, at);
        harness.step();
        harness.key_press(egui::Key::ArrowUp);
        harness.step();
        let raised = harness.state().intents.iter().any(|intent| {
            matches!(intent, EqualiserIntent::SetBand { index, db } if *index == 0 && *db > 3.9)
        });
        assert!(
            raised,
            "arrow up did not raise the band: {:?}",
            harness.state().intents
        );
    }

    #[test]
    fn screenshots() {
        {
            let model = sheet(true);
            let mut view = EqualiserViewState::default();
            match crate::screens::shots::shoot("equaliser-dialog", 1280.0, 800.0, false, |ui| {
                let _ = show_dialog(ui, &model, &NoCovers, &mut view);
            }) {
                Ok(path) => println!("screenshot: {}", path.display()),
                Err(message) => println!("no GPU for screenshots here: {message}"),
            }
        }
        {
            let model = sheet(true);
            let mut view = EqualiserViewState::default();
            match crate::screens::shots::shoot("equaliser-dialog", 1280.0, 800.0, true, |ui| {
                let _ = show_dialog(ui, &model, &NoCovers, &mut view);
            }) {
                Ok(path) => println!("screenshot: {}", path.display()),
                Err(message) => println!("no GPU for screenshots here: {message}"),
            }
        }
        {
            let model = page();
            let mut view = EqualiserViewState::default();
            match crate::screens::shots::shoot("equaliser-page", 1280.0, 800.0, false, |ui| {
                let _ = show_page(ui, &model, &NoCovers, &mut view);
            }) {
                Ok(path) => println!("screenshot: {}", path.display()),
                Err(message) => println!("no GPU for screenshots here: {message}"),
            }
        }
        {
            let model = sheet(true);
            let mut view = EqualiserViewState::default();
            match crate::screens::shots::shoot(
                "equaliser-dialog-small",
                960.0,
                640.0,
                false,
                |ui| {
                    let _ = show_dialog(ui, &model, &NoCovers, &mut view);
                },
            ) {
                Ok(path) => println!("screenshot: {}", path.display()),
                Err(message) => println!("no GPU for screenshots here: {message}"),
            }
        }
    }
}
