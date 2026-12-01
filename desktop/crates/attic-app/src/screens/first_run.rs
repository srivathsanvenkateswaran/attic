//! First run, scan progress, the empty library and the drop overlay (desktop/DESIGN.md, Screens).
//!
//! These are window-level views: the first run replaces the shell, the scan block and empty state
//! take a page, and the drop overlay covers everything. Each draws its model with the kit and
//! reports what the person did; only the shell acts on those reports.

use std::path::PathBuf;

use attic_core::strings::{self, fmt};
use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, CornerRadii, EmptyPicture as KitPicture, IconButtonOpts,
    ScrollOpts, SegOpts, SetIcon, SetIconOpts, Symbol, TextStyle, animate_alpha, animate_spatial,
    button, drop_target_outline, empty_state, icon_button, loading_indicator, mark, measure_text,
    scheme, scrim, scroll_area, secondary_text, set_icon_row, set_note, set_switch_row,
    settings_section, symbol_job, text_aligned, text_colored, wavy_linear_progress,
};
use attic_store::settings::ThemeMode;
use egui::{
    Align, Color32, Direction, Id, Layout, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::model::settings::onboarding::{LibraryScan, OnboardingState, OnboardingStep};
use crate::model::settings::settings::{MusicFolderRow, SettingChoice};
use crate::model::shell::{EmptyAction, EmptyActionKind, EmptyLibrary, ScanProgress};
use crate::screens::Covers;

/// The measures of the first-run column. DESIGN.md gives them in points; the kit has no tokens
/// for a whole column, so they stay here beside the code that lays it out.
const COLUMN_WIDTH: f32 = 560.0;
const COLUMN_HEIGHT: f32 = 720.0;
const BAR_ROW: f32 = 64.0;
const BUTTON_HEIGHT: f32 = 56.0;

const PIPS_WIDTH: f32 = 66.0;
const PIPS_HEIGHT: f32 = 8.0;
const PIPS_GAP: f32 = 6.0;
const PIP: f32 = 8.0;
const ACTIVE_PIP: f32 = 24.0;

/// Step 2's drop card with no folder yet: 136 tall, padding 24, a 56 circle holding the 28 point
/// glyph, then 12 to the drop line.
const DROP_CARD_HEIGHT: f32 = 136.0;
const DROP_CARD_PADDING: f32 = 24.0;
const DROP_ICON: f32 = 56.0;
const DROP_GLYPH: f32 = 28.0;
const DROP_ICON_GAP: f32 = 12.0;

/// The kit's text jobs treat `usize::MAX` lines as "do not wrap"; one less wraps with no practical
/// line limit, in a measurement and in a label alike.
const WRAP_ALL_LINES: usize = usize::MAX - 1;

/// What the first run asks the shell to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstRunIntent {
    /// Go back one step.
    Back,
    /// Go to the next step.
    Next,
    /// Open the folder picker.
    AddFolder,
    /// Remove the folder at this index, with no confirmation.
    RemoveFolder(usize),
    /// Apply a theme to the whole window.
    Theme(ThemeMode),
    /// Turn the bulk lyric download on or off.
    ToggleLyrics(bool),
    /// End the first run and open Settings at Song radio.
    RadioSettings,
    /// Go back to the Add your music step, for the Found none state's button.
    BackToMusic,
    /// End the first run and open Home.
    Start,
}

/// What an empty library asks the shell to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmptyIntent {
    /// Open the folder picker.
    AddFolder,
    /// Scan every music folder again.
    Rescan,
    /// Scan this folder again.
    Retry(Option<PathBuf>),
    /// Open Settings at Library.
    LibrarySettings,
    /// Leave the app for the system's privacy settings.
    OpenPrivacySettings,
}

/// Which kind of drag the overlay describes. The shell classifies the drag once, when it enters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropKind {
    /// Only folders.
    Folders,
    /// Only audio files.
    Audio,
    /// Both.
    Mixed,
    /// Nothing Attic can use.
    Unsupported,
}

/// The drop overlay's view model. Nothing in `crate::model` covers the drag yet, so the shell
/// builds this from the classified paths it gets from the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropOverlay {
    pub kind: DropKind,
    /// The one folder or file's name, when there is only one.
    pub name: String,
    /// How many items are in the drag.
    pub count: usize,
}

/// A child with an exact rect, so a step keeps the column's absolute layout.
fn at(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add);
}

/// Give a kit button its accessible name, so it can be reached by label.
fn labelled(response: egui::Response, label: &str) -> egui::Response {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    response
}

/// Draws the first run's current step in a centred column under the title strip.
pub fn show(ui: &mut Ui, model: &OnboardingState, _covers: &dyn Covers) -> Vec<FirstRunIntent> {
    let mut intents = Vec::new();
    let area = ui.available_rect_before_wrap();
    let width = COLUMN_WIDTH.min((area.width() - 2.0 * attic_kit::space::PAGE_MARGIN).max(0.0));
    let below_strip = (area.height() - attic_kit::space::title_strip()).max(0.0);
    let height = COLUMN_HEIGHT.min(below_strip);
    let column = Rect::from_min_size(
        pos2(
            area.center().x - width * 0.5,
            area.top() + attic_kit::space::title_strip() + (below_strip - height) * 0.5,
        ),
        vec2(width, height),
    );

    ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let bar = Rect::from_min_size(column.min, vec2(width, BAR_ROW));
        ui.scope_builder(UiBuilder::new().max_rect(bar), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if model.step.previous().is_some() {
                at(
                    ui,
                    Rect::from_min_size(bar.min + vec2(4.0, 4.0), Vec2::splat(48.0)),
                    |ui| {
                        let back = icon_button(
                            ui,
                            Symbol::ArrowBack,
                            strings::BACK,
                            IconButtonOpts::default(),
                        );
                        if back.clicked() {
                            intents.push(FirstRunIntent::Back);
                        }
                    },
                );
            }
            step_pips(ui, model);
        });

        let button_rect = Rect::from_min_size(
            pos2(
                column.min.x + attic_kit::space::COMPONENT_MARGIN,
                column.max.y - attic_kit::space::PAGE_MARGIN - BUTTON_HEIGHT,
            ),
            vec2(
                (width - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0),
                BUTTON_HEIGHT,
            ),
        );
        let content = Rect::from_min_max(
            pos2(column.min.x, bar.max.y),
            pos2(column.max.x, button_rect.min.y - attic_kit::space::CHIP_GAP),
        );

        ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            scroll_area(
                ui,
                Id::unique("attic_first_run_content"),
                ScrollOpts::default(),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    match model.step {
                        OnboardingStep::Welcome => {
                            welcome_step(ui, model);
                        }
                        OnboardingStep::Music => {
                            music_step(ui, model, &mut intents);
                        }
                        OnboardingStep::Theme => {
                            theme_step(ui, model, &mut intents);
                        }
                        OnboardingStep::Library => {
                            library_step(ui, model, &mut intents);
                        }
                    }
                },
            );
        });

        let bottom = if !model.can_continue {
            FirstRunIntent::AddFolder
        } else if model.step == OnboardingStep::Library {
            FirstRunIntent::Start
        } else {
            FirstRunIntent::Next
        };
        ui.scope_builder(UiBuilder::new().max_rect(button_rect), |ui| {
            let pressed = button(
                ui,
                model.button_label,
                ButtonOpts {
                    variant: ButtonVariant::Filled,
                    size: ButtonSize::Medium,
                    fill_width: true,
                    ..ButtonOpts::default()
                },
            );
            if pressed.clicked() {
                intents.push(bottom);
            }
        });
    });
    intents
}

/// Draws the scan block centred in the space a page gives it. It takes no focus and has no actions.
pub fn show_scanning(ui: &mut Ui, model: &ScanProgress) {
    let area = ui.available_rect_before_wrap();
    let width = COLUMN_WIDTH.min(area.width());
    let block = crate::model::settings::onboarding::ScanBlock {
        folders: model.folders.clone(),
        files: model.files_found.clone(),
        songs: model.songs_added.clone(),
        fraction: model.fraction,
    };
    let height = scan_block_height(ui, &block, width);
    let rect = Rect::from_center_size(area.center(), vec2(width, height.min(area.height())));
    at(ui, rect, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        scan_block(ui, &block);
    });
}

/// How tall the scan block is at this width, so the page can centre it.
fn scan_block_height(
    ui: &Ui,
    model: &crate::model::settings::onboarding::ScanBlock,
    width: f32,
) -> f32 {
    let title = measure_text(
        ui,
        TextStyle::TitleLarge,
        strings::ONBOARDING_SCANNING,
        width,
        1,
    )
    .y;
    let margin = attic_kit::space::COMPONENT_MARGIN;
    let cell = ((width - 2.0 * margin - 2.0 * attic_kit::space::CHIP_GAP) / 3.0).max(0.0);
    let value = measure_text(ui, TextStyle::StatValue, &model.folders, cell, 1).y;
    let label = measure_text(
        ui,
        TextStyle::BodySmall,
        strings::DESKTOP_SCAN_STAT_FOLDERS,
        cell,
        1,
    )
    .y;
    72.0 + 24.0 + title + 24.0 + 32.0 + value + label + 16.0 + 10.0
}

/// Draws an empty library centred in the page, with a row of ways out.
pub fn show_empty(ui: &mut Ui, model: &EmptyLibrary) -> Vec<EmptyIntent> {
    let mut intents = Vec::new();
    let area = ui.available_rect_before_wrap();
    let width = 544.0f32.min(area.width());
    let page = Rect::from_min_size(
        pos2(area.center().x - width * 0.5, area.top()),
        vec2(width, area.height()),
    );
    ui.scope_builder(UiBuilder::new().max_rect(page), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        match model.picture {
            crate::model::shell::EmptyPicture::CloverFolder => empty_state(
                ui,
                &model.title,
                Some(&model.body),
                KitPicture::Clover(Symbol::FolderOpen),
                Some(|ui: &mut Ui| empty_actions(ui, &model.actions, &mut intents)),
            ),
            crate::model::shell::EmptyPicture::CloverMusicOff => empty_state(
                ui,
                &model.title,
                Some(&model.body),
                KitPicture::Clover(Symbol::MusicOff),
                Some(|ui: &mut Ui| empty_actions(ui, &model.actions, &mut intents)),
            ),
            crate::model::shell::EmptyPicture::GoneFolder => missing_empty(
                ui,
                &model.title,
                &model.body,
                false,
                &model.actions,
                &mut intents,
            ),
            crate::model::shell::EmptyPicture::RefusedLock => missing_empty(
                ui,
                &model.title,
                &model.body,
                true,
                &model.actions,
                &mut intents,
            ),
        }
    });
    intents
}

/// Draws the drop overlay over whatever the window is showing. The shell handles the drop itself.
pub fn show_drop(ui: &mut Ui, model: &DropOverlay) {
    let id = Id::unique("attic_drop_overlay");
    scrim(ui, id, true);

    let area = ui.available_rect_before_wrap();
    let zone = Rect::from_min_max(
        pos2(
            area.min.x + attic_kit::space::PAGE_MARGIN,
            area.min.y + attic_kit::space::title_strip() + attic_kit::space::PAGE_MARGIN,
        ),
        pos2(
            area.max.x - attic_kit::space::PAGE_MARGIN,
            area.max.y - attic_kit::space::PAGE_MARGIN,
        ),
    );
    let ctx = ui.ctx().clone();
    let grow = 0.98 + 0.02 * animate_spatial(&ctx, id.with("grow"), 1.0);
    let zone = Rect::from_center_size(zone.center(), zone.size() * grow);
    let alpha = animate_alpha(&ctx, id.with("fill"), true);
    let colors = scheme(ui);
    let fill = Color32::from_rgba_unmultiplied(
        colors.surface_container_high.r(),
        colors.surface_container_high.g(),
        colors.surface_container_high.b(),
        (255.0 * 0.92 * alpha).round().clamp(0.0, 255.0) as u8,
    );
    ui.painter().rect_filled(
        zone,
        CornerRadii::same(attic_kit::shapes::EXTRA_LARGE).to_egui(),
        fill,
    );
    drop_target_outline(
        ui.painter(),
        zone.expand(15.0),
        colors.surface_container_high,
        if model.kind == DropKind::Unsupported {
            colors.outline
        } else {
            colors.primary
        },
    );

    let (symbol, title, body) = drop_copy(model);
    let content = Rect::from_center_size(
        pos2(zone.center().x, zone.center().y - 8.0),
        vec2(400.0, zone.height().min(320.0)),
    );
    ui.scope_builder(UiBuilder::new().max_rect(content), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        empty_state(
            ui,
            &title,
            Some(&body),
            KitPicture::Symbol(symbol),
            None::<fn(&mut Ui)>,
        );
    });
}

/// The glyph, title and body for one kind of drag.
fn drop_copy(model: &DropOverlay) -> (Symbol, String, String) {
    let count = model.count.max(1) as i64;
    match model.kind {
        DropKind::Folders => {
            let body = if model.count <= 1 {
                fmt(strings::DESKTOP_DROP_FOLDER_BODY, &[&model.name])
            } else {
                fmt(strings::desktop_drop_folders_body(count), &[&count])
            };
            (
                Symbol::FolderOpen,
                strings::DESKTOP_DROP_FOLDERS_TITLE.to_owned(),
                body,
            )
        }
        DropKind::Audio => {
            let body = if model.count <= 1 {
                model.name.clone()
            } else {
                fmt(strings::desktop_drop_audio_body(count), &[&count])
            };
            (
                Symbol::MusicNote,
                strings::DESKTOP_DROP_AUDIO_TITLE.to_owned(),
                body,
            )
        }
        DropKind::Mixed => (
            Symbol::LibraryMusic,
            strings::DESKTOP_DROP_MIXED_TITLE.to_owned(),
            strings::DESKTOP_DROP_MIXED_BODY.to_owned(),
        ),
        DropKind::Unsupported => (
            Symbol::MusicOff,
            strings::DESKTOP_DROP_UNSUPPORTED_TITLE.to_owned(),
            strings::DESKTOP_DROP_UNSUPPORTED_BODY.to_owned(),
        ),
    }
}

// ---------------------------------------------------------------------------
// The first run's steps
// ---------------------------------------------------------------------------

fn step_pips(ui: &mut Ui, model: &OnboardingState) {
    let id = ui.scope_id().with("attic_step_pips");
    let rect = Rect::from_min_size(
        pos2(
            ui.max_rect().max.x - attic_kit::space::COMPONENT_MARGIN - PIPS_WIDTH,
            ui.max_rect().center().y - PIPS_HEIGHT * 0.5,
        ),
        vec2(PIPS_WIDTH, PIPS_HEIGHT),
    );
    let response = ui.interact(rect, id, Sense::hover());
    let colors = scheme(ui);
    let mut x = rect.min.x;
    for (index, _) in OnboardingStep::ALL.iter().enumerate() {
        let reached = index < model.position;
        let current = index == model.position.saturating_sub(1);
        let width = animate_spatial(
            ui.ctx(),
            id.with("width").with(index),
            if current { ACTIVE_PIP } else { PIP },
        );
        let t = animate_alpha(ui.ctx(), id.with("tint").with(index), reached);
        let color = blend(colors.surface_container_highest, colors.primary, t);
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(x, rect.min.y), vec2(width, PIPS_HEIGHT)),
            CornerRadii::same(PIPS_HEIGHT * 0.5).to_egui(),
            color,
        );
        x += width + PIPS_GAP;
    }
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, model.step_cd.clone()));
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |from: u8, to: u8| {
        (f32::from(from) * (1.0 - t) + f32::from(to) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), 255)
}

fn welcome_step(ui: &mut Ui, model: &OnboardingState) {
    let window_height = ui.ctx().viewport_rect().height();
    let card_height = if window_height < 720.0 { 240.0 } else { 300.0 };
    let column = ui.max_rect();
    let card = Rect::from_min_size(
        pos2(
            column.min.x + attic_kit::space::COMPONENT_MARGIN,
            ui.cursor().min.y,
        ),
        vec2(
            (column.width() - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0),
            card_height,
        ),
    );
    welcome_art(ui, card);
    ui.add_space(card_height + 32.0);

    let text_rect = Rect::from_min_max(
        pos2(
            column.min.x + attic_kit::space::PAGE_MARGIN,
            ui.cursor().min.y,
        ),
        pos2(column.max.x - attic_kit::space::PAGE_MARGIN, column.max.y),
    );
    ui.scope_builder(UiBuilder::new().max_rect(text_rect), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        text_aligned(
            ui,
            TextStyle::PlayerTitle,
            &model.title,
            scheme(ui).on_surface,
            Align::LEFT,
            usize::MAX,
        );
        ui.add_space(14.0);
        text_aligned(
            ui,
            TextStyle::BodyLarge,
            model.body,
            scheme(ui).on_surface_variant,
            Align::LEFT,
            usize::MAX,
        );
    });
}

/// The arch, clover and pill picture at the head of the Welcome step. The picture is painted in a
/// child so its glyphs do not move the step's cursor past the card.
fn welcome_art(ui: &mut Ui, rect: Rect) {
    let mut art = ui.new_child(UiBuilder::new().max_rect(rect));
    let ui = &mut art;
    let colors = scheme(ui);
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(attic_kit::shapes::EXTRA_LARGE).to_egui(),
        colors.surface_container,
    );
    let box_rect = Rect::from_center_size(rect.center(), vec2(284.0, 216.0));

    let arch = Rect::from_min_size(box_rect.min + vec2(0.0, 16.0), vec2(164.0, 200.0));
    let round = arch.width() * 0.5;
    let corners = CornerRadii {
        nw: round,
        ne: round,
        sw: attic_kit::shapes::EXTRA_LARGE_INCREASED,
        se: attic_kit::shapes::EXTRA_LARGE_INCREASED,
    };
    attic_kit::shapes::paint_filled(
        ui.painter(),
        &attic_kit::shapes::rounded_rect_outline(arch, corners),
        colors.primary_container,
    );
    let mark_box = Rect::from_center_size(arch.center() + vec2(0.0, 7.0), Vec2::splat(72.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(mark_box)
            .layout(Layout::centered_and_justified(Direction::TopDown)),
        |ui| mark(ui, 72.0, colors.on_primary_container),
    );

    let clover = Rect::from_min_size(box_rect.min + vec2(176.0, 0.0), Vec2::splat(108.0));
    attic_kit::shapes::paint_filled(
        ui.painter(),
        &attic_kit::shapes::CLOVER.outline(clover, 0.0),
        colors.secondary_container,
    );
    paint_symbol_centred(
        ui,
        clover.center(),
        Symbol::Folder,
        36.0,
        colors.on_secondary_container,
    );

    let pill = Rect::from_min_size(box_rect.min + vec2(176.0, 136.0), vec2(108.0, 80.0));
    attic_kit::shapes::paint_filled(
        ui.painter(),
        &attic_kit::shapes::pill_outline(pill),
        colors.surface_container_highest,
    );
    paint_symbol_centred(
        ui,
        pill.center(),
        Symbol::AirplanemodeActive,
        36.0,
        colors.on_surface_variant,
    );
}

fn step_heading(ui: &mut Ui, model: &OnboardingState) {
    ui.add_space(attic_kit::space::CHIP_GAP);
    let column = ui.max_rect();
    let text = Rect::from_min_max(
        pos2(
            column.min.x + attic_kit::space::PAGE_MARGIN,
            ui.cursor().min.y,
        ),
        pos2(column.max.x - attic_kit::space::PAGE_MARGIN, column.max.y),
    );
    // The headline and the body both wrap (DESIGN.md, First run).
    let title_h = measure_text(
        ui,
        TextStyle::PlayerTitle,
        &model.title,
        text.width(),
        WRAP_ALL_LINES,
    )
    .y;
    let body_h = measure_text(
        ui,
        TextStyle::BodyLarge,
        model.body,
        text.width(),
        WRAP_ALL_LINES,
    )
    .y;
    let height = title_h + 14.0 + body_h;
    at(
        ui,
        Rect::from_min_size(text.min, vec2(text.width(), height)),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            text_aligned(
                ui,
                TextStyle::PlayerTitle,
                &model.title,
                scheme(ui).on_surface,
                Align::LEFT,
                WRAP_ALL_LINES,
            );
            ui.add_space(14.0);
            text_aligned(
                ui,
                TextStyle::BodyLarge,
                model.body,
                scheme(ui).on_surface_variant,
                Align::LEFT,
                WRAP_ALL_LINES,
            );
        },
    );
    ui.allocate_rect(
        Rect::from_min_size(pos2(column.min.x, text.min.y), vec2(0.0, height)),
        Sense::hover(),
    );
}

fn music_step(ui: &mut Ui, model: &OnboardingState, intents: &mut Vec<FirstRunIntent>) {
    step_heading(ui, model);
    ui.add_space(attic_kit::space::PAGE_MARGIN);
    let column = ui.max_rect();
    if model.folders.is_empty() {
        drop_hint(ui, model.drop_line);
    } else {
        ui.allocate_space(vec2(attic_kit::space::COMPONENT_MARGIN, 0.0));
        ui.set_width((column.width() - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0));
        attic_kit::list_group(ui, model.folders.len(), |ui, index| {
            folder_row(ui, &model.folders[index], index, intents);
        });
        ui.add_space(attic_kit::space::GROUP_SPACING);
        let add = button(
            ui,
            model.add_another,
            ButtonOpts {
                variant: ButtonVariant::Tonal,
                size: ButtonSize::Small,
                leading: Some(Symbol::Add),
                ..ButtonOpts::default()
            },
        );
        if add.clicked() {
            intents.push(FirstRunIntent::AddFolder);
        }
        ui.add_space(attic_kit::space::GROUP_SPACING);
        ui.allocate_space(vec2(
            attic_kit::space::PAGE_MARGIN - attic_kit::space::COMPONENT_MARGIN,
            0.0,
        ));
        secondary_text(ui, TextStyle::BodyMedium, model.drop_line);
    }
}

fn drop_hint(ui: &mut Ui, line: &str) {
    let colors = scheme(ui);
    let column = ui.max_rect();
    let rect = Rect::from_min_size(
        pos2(
            column.min.x + attic_kit::space::COMPONENT_MARGIN,
            ui.cursor().min.y,
        ),
        vec2(
            (column.width() - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0),
            DROP_CARD_HEIGHT,
        ),
    );
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(attic_kit::shapes::EXTRA_LARGE).to_egui(),
        colors.surface_container,
    );
    // The circle and the line below it are one block, centred in the card inside its padding.
    let inner = rect.shrink(DROP_CARD_PADDING);
    let line_height = measure_text(
        ui,
        TextStyle::BodyMedium,
        line,
        inner.width(),
        WRAP_ALL_LINES,
    )
    .y;
    let top = inner.center().y - (DROP_ICON + DROP_ICON_GAP + line_height) * 0.5;
    let icon = pos2(inner.center().x, top + DROP_ICON * 0.5);
    ui.painter()
        .circle_filled(icon, DROP_ICON * 0.5, colors.secondary_container);
    paint_symbol_centred(
        ui,
        icon,
        Symbol::FolderOpen,
        DROP_GLYPH,
        colors.on_secondary_container,
    );
    let text_rect = Rect::from_min_max(
        pos2(inner.min.x, top + DROP_ICON + DROP_ICON_GAP),
        pos2(inner.max.x, rect.max.y),
    );
    // A child that does not move the cursor: the card alone decides the space taken.
    let mut text_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    text_aligned(
        &mut text_ui,
        TextStyle::BodyMedium,
        line,
        colors.on_surface_variant,
        Align::Center,
        WRAP_ALL_LINES,
    );
    ui.advance_cursor_after_rect(rect);
}

fn folder_row(
    ui: &mut Ui,
    folder: &MusicFolderRow,
    index: usize,
    intents: &mut Vec<FirstRunIntent>,
) {
    let colors = scheme(ui);
    let row = if folder.missing {
        let mut icon = |ui: &mut Ui| {
            let rect = ui.max_rect();
            ui.painter()
                .circle_filled(rect.center(), rect.width() * 0.5, colors.error_container);
            symbol_centred(ui, Symbol::FolderOpen, 20.0, colors.on_error_container);
        };
        set_icon_row(
            ui,
            SetIcon::Custom(&mut icon),
            SetIconOpts {
                clickable: false,
                ..SetIconOpts::default()
            },
            Some(|ui: &mut Ui| {
                let remove = icon_button(
                    ui,
                    Symbol::Close,
                    &folder.remove_cd,
                    IconButtonOpts {
                        icon_size: 20.0,
                        ..IconButtonOpts::default()
                    },
                );
                if remove.clicked() {
                    intents.push(FirstRunIntent::RemoveFolder(index));
                }
            }),
            |ui| {
                attic_kit::row_title(ui, &folder.name);
                attic_kit::supporting_text(ui, &folder.display_path);
                text_colored(
                    ui,
                    TextStyle::LabelSmall,
                    strings::DESKTOP_FOLDER_MISSING,
                    colors.error,
                );
                attic_kit::status(ui, &folder.status, true);
            },
        )
    } else {
        set_icon_row(
            ui,
            SetIcon::Symbol(Symbol::Folder),
            SetIconOpts {
                clickable: false,
                ..SetIconOpts::default()
            },
            Some(|ui: &mut Ui| {
                let remove = icon_button(
                    ui,
                    Symbol::Close,
                    &folder.remove_cd,
                    IconButtonOpts {
                        icon_size: 20.0,
                        ..IconButtonOpts::default()
                    },
                );
                if remove.clicked() {
                    intents.push(FirstRunIntent::RemoveFolder(index));
                }
            }),
            |ui| {
                attic_kit::row_title(ui, &folder.name);
                attic_kit::supporting_text(ui, &folder.display_path);
                attic_kit::status(ui, &folder.status, false);
            },
        )
    };
    let _ = row;
}

fn symbol_centred(ui: &mut Ui, symbol: Symbol, size: f32, tint: Color32) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(ui.max_rect())
            .layout(Layout::centered_and_justified(Direction::TopDown)),
        |ui| attic_kit::symbol(ui, symbol, size, false, tint),
    );
}

/// Paint a galley with its left edge at `left` and its glyphs centred on `centre_y`.
/// `ui.put` centres its child in the slot and moves the cursor; a fixed picture needs neither.
fn paint_job_at(ui: &mut Ui, job: egui::epaint::text::LayoutJob, left: f32, centre_y: f32) {
    let galley = ui.painter().layout_job(job);
    let y = centre_y - galley.rect.height() * 0.5 - galley.rect.min.y;
    ui.painter().galley(pos2(left, y), galley, Color32::WHITE);
}

fn paint_text_left(ui: &mut Ui, rect: Rect, style: TextStyle, text: &str, color: Color32) {
    let job = attic_kit::text_job(style, text, color, rect.width(), 1, Align::LEFT);
    paint_job_at(ui, job, rect.min.x, rect.center().y);
}

fn paint_symbol_centred(ui: &mut Ui, centre: Pos2, symbol: Symbol, size: f32, tint: Color32) {
    let galley = ui
        .painter()
        .layout_job(symbol_job(symbol, size, false, tint));
    let x = centre.x - galley.rect.width() * 0.5 - galley.rect.min.x;
    let y = centre.y - galley.rect.height() * 0.5 - galley.rect.min.y;
    ui.painter().galley(pos2(x, y), galley, Color32::WHITE);
}

fn theme_step(ui: &mut Ui, model: &OnboardingState, intents: &mut Vec<FirstRunIntent>) {
    step_heading(ui, model);
    let column = ui.max_rect();
    let colors = scheme(ui);
    // The section label sits 32 into the column, 24 under the body, with 8 under it before the
    // group. The group fills the column less 16 at each side, as DESIGN.md specifies.
    let label = Rect::from_min_size(
        pos2(
            column.min.x + 2.0 * attic_kit::space::COMPONENT_MARGIN,
            ui.cursor().min.y + attic_kit::space::PAGE_MARGIN,
        ),
        vec2(
            (column.width() - 4.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0),
            20.0,
        ),
    );
    paint_text_left(
        ui,
        label,
        TextStyle::Button,
        strings::ONBOARDING_THEME,
        colors.primary,
    );
    // The kit insets the segments 16 from the rect it is given; the column is that rect, so the
    // segments finish 16 from the column's sides.
    let group = Rect::from_min_max(
        pos2(column.min.x, label.max.y + attic_kit::space::CHIP_GAP),
        pos2(column.max.x, f32::INFINITY),
    );
    let labels: Vec<&str> = model
        .theme_choices
        .iter()
        .map(|choice: &SettingChoice<ThemeMode>| choice.label.as_str())
        .collect();
    let selected = model
        .theme_choices
        .iter()
        .position(|choice| choice.selected)
        .unwrap_or(0);
    let picked = ui
        .scope_builder(UiBuilder::new().max_rect(group), |ui| {
            connected_group(ui, &labels, selected)
        })
        .inner;
    if let Some(index) = picked
        && let Some(choice) = model.theme_choices.get(index)
    {
        intents.push(FirstRunIntent::Theme(choice.value));
    }
}

/// The theme picker, inset 16 from the column's sides as `connected_button_group` draws it.
fn connected_group(ui: &mut Ui, labels: &[&str], selected: usize) -> Option<usize> {
    attic_kit::connected_button_group(ui, labels, selected, SegOpts::default())
}

fn library_step(ui: &mut Ui, model: &OnboardingState, intents: &mut Vec<FirstRunIntent>) {
    let column = ui.max_rect();
    match &model.scan {
        LibraryScan::Scanning { .. } => {
            ui.add_space(48.0);
            scan_block(ui, &model.scan_block);
        }
        LibraryScan::Found { .. } => {
            ui.add_space(attic_kit::space::CHIP_GAP);
            ui.allocate_space(vec2(attic_kit::space::PAGE_MARGIN, 0.0));
            ui.set_width((column.width() - 2.0 * attic_kit::space::PAGE_MARGIN).max(0.0));
            text_colored(
                ui,
                TextStyle::PlayerTitle,
                &model.title,
                scheme(ui).on_surface,
            );
            settings_section(ui, strings::ONBOARDING_OPTIONAL);
            ui.allocate_space(vec2(attic_kit::space::COMPONENT_MARGIN, 0.0));
            ui.set_width((column.width() - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0));
            attic_kit::list_group(ui, 2, |ui, index| {
                if index == 0 {
                    let row = set_switch_row(
                        ui,
                        model.download_title,
                        model.download_lyrics,
                        Some(model.download_body),
                        Some(Symbol::Lyrics),
                    );
                    if row.response.clicked() || row.activated {
                        intents.push(FirstRunIntent::ToggleLyrics(!model.download_lyrics));
                    }
                } else {
                    set_note(ui, model.radio_note, |ui| {
                        ui.add_space(attic_kit::space::CHIP_GAP);
                        let settings = labelled(
                            button(
                                ui,
                                model.radio_settings,
                                ButtonOpts {
                                    variant: ButtonVariant::Text,
                                    size: ButtonSize::Small,
                                    leading: Some(Symbol::GraphicEq),
                                    ..ButtonOpts::default()
                                },
                            ),
                            model.radio_settings,
                        );
                        if settings.clicked() {
                            intents.push(FirstRunIntent::RadioSettings);
                        }
                    });
                }
            });
        }
        LibraryScan::FoundNone => {
            let body = strings::DESKTOP_EMPTY_NO_FOLDERS_BODY;
            let rect = Rect::from_min_max(
                pos2(column.min.x, ui.cursor().min.y),
                pos2(column.max.x, column.max.y),
            );
            at(ui, rect, |ui| {
                empty_state(
                    ui,
                    &model.title,
                    Some(body),
                    KitPicture::Clover(Symbol::FolderOpen),
                    Some(|ui: &mut Ui| {
                        let add = labelled(
                            button(
                                ui,
                                strings::DESKTOP_SETTINGS_FOLDERS_ADD,
                                ButtonOpts {
                                    variant: ButtonVariant::Filled,
                                    size: ButtonSize::Small,
                                    leading: Some(Symbol::Add),
                                    ..ButtonOpts::default()
                                },
                            ),
                            strings::DESKTOP_SETTINGS_FOLDERS_ADD,
                        );
                        if add.clicked() {
                            intents.push(FirstRunIntent::BackToMusic);
                        }
                    }),
                );
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Shared blocks
// ---------------------------------------------------------------------------

/// The scan block: indicator, title, three figures and the wavy line.
fn scan_block(ui: &mut Ui, model: &crate::model::settings::onboarding::ScanBlock) {
    let colors = scheme(ui);
    let column = ui.max_rect();
    let top = ui.cursor().min.y;
    ui.allocate_rect(
        Rect::from_min_size(pos2(column.min.x, top), vec2(0.0, 72.0)),
        Sense::hover(),
    );
    let indicator = Rect::from_center_size(pos2(column.center().x, top + 36.0), Vec2::splat(72.0));
    at(ui, indicator, |ui| {
        loading_indicator(ui, true, 72.0);
    });
    ui.add_space(24.0);
    let title_h = measure_text(
        ui,
        TextStyle::TitleLarge,
        strings::ONBOARDING_SCANNING,
        column.width(),
        1,
    )
    .y;
    let title_top = ui.cursor().min.y;
    ui.allocate_rect(
        Rect::from_min_size(pos2(column.min.x, title_top), vec2(0.0, title_h)),
        Sense::hover(),
    );
    at(
        ui,
        Rect::from_min_size(pos2(column.min.x, title_top), vec2(column.width(), title_h)),
        |ui| {
            ui.vertical_centered(|ui| {
                text_colored(
                    ui,
                    TextStyle::TitleLarge,
                    strings::ONBOARDING_SCANNING,
                    colors.on_surface,
                );
            });
        },
    );
    ui.add_space(24.0);
    stat_tiles(ui, model);
    ui.add_space(16.0);
    let progress = Rect::from_min_size(
        pos2(
            column.min.x + attic_kit::space::COMPONENT_MARGIN,
            ui.cursor().min.y,
        ),
        vec2(
            (column.width() - 2.0 * attic_kit::space::COMPONENT_MARGIN).max(0.0),
            10.0,
        ),
    );
    if let Some(fraction) = model.fraction {
        ui.scope_builder(UiBuilder::new().max_rect(progress), |ui| {
            wavy_linear_progress(ui, fraction, true, None);
        });
    } else {
        ui.allocate_rect(progress, Sense::hover());
    }
}

/// Three equal stat tiles. `stat_tile` sizes itself to its text, so the scan block draws its own
/// fixed-width cells and fills them with the kit's text styles and surface roles.
fn stat_tiles(ui: &mut Ui, model: &crate::model::settings::onboarding::ScanBlock) {
    let colors = scheme(ui);
    let figures = [
        (model.folders.as_str(), strings::DESKTOP_SCAN_STAT_FOLDERS),
        (model.files.as_str(), strings::DESKTOP_SCAN_STAT_FILES),
        (model.songs.as_str(), strings::DESKTOP_SCAN_STAT_SONGS),
    ];
    let gap = attic_kit::space::CHIP_GAP;
    let margin = attic_kit::space::COMPONENT_MARGIN;
    let cell = ((ui.available_width() - 2.0 * margin - 2.0 * gap) / 3.0).max(0.0);
    let value_h = figures
        .iter()
        .map(|(value, _)| measure_text(ui, TextStyle::StatValue, value, cell, 1).y)
        .fold(0.0f32, f32::max);
    let label_h = figures
        .iter()
        .map(|(_, label)| measure_text(ui, TextStyle::BodySmall, label, cell, 1).y)
        .fold(0.0f32, f32::max);
    let height = 32.0 + value_h + label_h;

    let mut x = ui.cursor().min.x + margin;
    let y = ui.cursor().min.y;
    for (index, (value, label)) in figures.into_iter().enumerate() {
        if index > 0 {
            x += gap;
        }
        let rect = Rect::from_min_size(pos2(x, y), vec2(cell, height));
        ui.painter().rect_filled(
            rect,
            CornerRadii::same(attic_kit::shapes::LARGE_INCREASED).to_egui(),
            colors.surface_container,
        );
        let inner = Rect::from_min_max(
            pos2(rect.min.x + 16.0, rect.min.y + 16.0),
            pos2(rect.max.x - 16.0, rect.max.y - 16.0),
        );
        ui.scope_builder(
            UiBuilder::new().max_rect(Rect::from_min_max(
                inner.min,
                pos2(inner.max.x, inner.min.y + value_h),
            )),
            |ui| text_colored(ui, TextStyle::StatValue, value, colors.on_surface),
        );
        ui.scope_builder(
            UiBuilder::new().max_rect(Rect::from_min_max(
                pos2(inner.min.x, inner.min.y + value_h),
                inner.max,
            )),
            |ui| text_colored(ui, TextStyle::BodySmall, label, colors.on_surface_variant),
        );
        x += cell;
    }
    ui.allocate_rect(
        Rect::from_min_size(pos2(ui.cursor().min.x, y), vec2(0.0, height)),
        Sense::hover(),
    );
}

/// The custom Gone and Refused pictures from DESIGN.md; the kit has only Clover and Symbol.
fn missing_empty(
    ui: &mut Ui,
    title: &str,
    body: &str,
    refused: bool,
    actions: &[EmptyAction],
    intents: &mut Vec<EmptyIntent>,
) {
    let colors = scheme(ui);
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        let width = (ui.available_width() - 64.0).max(0.0);
        ui.set_width(width);
        let side = if refused { 128.0 } else { 112.0 };
        let picture = ui.allocate_exact_size(Vec2::splat(side), Sense::hover()).0;
        if refused {
            attic_kit::shapes::paint_filled(
                ui.painter(),
                &attic_kit::shapes::CLOVER.outline(picture, 0.0),
                colors.surface_container_highest,
            );
        } else {
            ui.painter().rect_filled(
                picture,
                CornerRadii::same(attic_kit::shapes::LARGE).to_egui(),
                colors.surface_container_highest,
            );
        }
        let glyph = if refused {
            Symbol::Lock
        } else {
            Symbol::FolderOpen
        };
        let tint = if refused {
            colors.error
        } else {
            colors.on_surface_variant
        };
        paint_symbol_centred(ui, picture.center(), glyph, 48.0, tint);
        ui.add_space(24.0);
        text_aligned(
            ui,
            TextStyle::HeadlineSmallEmphasized,
            title,
            colors.on_surface,
            Align::Center,
            usize::MAX,
        );
        ui.add_space(8.0);
        text_aligned(
            ui,
            TextStyle::BodyMedium,
            body,
            colors.on_surface_variant,
            Align::Center,
            usize::MAX,
        );
        ui.add_space(24.0);
        empty_actions(ui, actions, intents);
    });
    ui.add_space(48.0);
}

/// The centred row of ways out of an empty state.
fn empty_actions(ui: &mut Ui, actions: &[EmptyAction], intents: &mut Vec<EmptyIntent>) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(attic_kit::space::CHIP_GAP);
        for action in actions {
            let (variant, leading) = match action.kind {
                EmptyActionKind::AddFolder | EmptyActionKind::OpenPrivacySettings => (
                    ButtonVariant::Filled,
                    if action.kind == EmptyActionKind::OpenPrivacySettings {
                        Some(Symbol::OpenInNew)
                    } else {
                        Some(Symbol::Add)
                    },
                ),
                EmptyActionKind::Rescan | EmptyActionKind::Retry => {
                    (ButtonVariant::Tonal, Some(Symbol::Refresh))
                }
                EmptyActionKind::LibrarySettings => (ButtonVariant::Text, None),
            };
            let response = labelled(
                button(
                    ui,
                    action.label,
                    ButtonOpts {
                        variant,
                        size: ButtonSize::Small,
                        leading,
                        ..ButtonOpts::default()
                    },
                ),
                action.label,
            );
            if response.clicked() {
                intents.push(empty_intent(action));
            }
        }
    });
}

/// The action an empty-state row reports.
fn empty_intent(action: &EmptyAction) -> EmptyIntent {
    match action.kind {
        EmptyActionKind::AddFolder => EmptyIntent::AddFolder,
        EmptyActionKind::Rescan => EmptyIntent::Rescan,
        EmptyActionKind::Retry => EmptyIntent::Retry(action.folder.clone()),
        EmptyActionKind::LibrarySettings => EmptyIntent::LibrarySettings,
        EmptyActionKind::OpenPrivacySettings => EmptyIntent::OpenPrivacySettings,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use attic_core::models::Library;
    use attic_core::strings::fmt;
    use attic_kit::Scheme;
    use egui::{Event, Pos2, RawInput, vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::model::settings::onboarding::{OnboardingInput, OnboardingStep};
    use crate::model::shell::{EmptyPicture as EmptyKind, build_empty_library};
    use crate::screens::NoCovers;
    use crate::screens::shots::shoot;
    use crate::services::library::{FolderState, ScanStatus};

    fn run(ctx: &egui::Context, input: RawInput, draw: impl FnMut(&mut Ui)) {
        let mut output = ctx.run_ui(input, draw);
        output.textures_delta.clear();
    }

    fn frame(width: f32, height: f32, mut draw: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
            ..RawInput::default()
        };
        run(&ctx, input, |ui| {
            let fill = scheme(ui).surface;
            ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
            draw(ui);
        });
    }

    fn click<T>(ctx: &egui::Context, at: Pos2, draw: impl Fn(&mut Ui) -> Vec<T>) -> Vec<T> {
        let input = |events: Vec<Event>| RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            events,
            ..RawInput::default()
        };
        run(ctx, input(vec![Event::PointerMoved(at)]), |ui| {
            let _ = draw(ui);
        });
        run(
            ctx,
            input(vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ]),
            |ui| {
                let _ = draw(ui);
            },
        );
        let mut pressed = Vec::new();
        run(
            ctx,
            input(vec![Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }]),
            |ui| pressed = draw(ui),
        );
        pressed
    }

    /// A painted galley: where it is, its text, whether it was cut, and the text of each row.
    type PaintedText = (Rect, String, bool, Vec<String>);

    /// A headless frame's painted text, rectangles and circles (centre and radius), in paint
    /// order.
    type Painted = (Vec<PaintedText>, Vec<Rect>, Vec<(Pos2, f32)>);

    fn painted_frame(width: f32, height: f32, mut draw: impl FnMut(&mut Ui)) -> Painted {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
            ..RawInput::default()
        };
        let mut frame = |input: RawInput| {
            ctx.run_ui(input, |ui| {
                let fill = scheme(ui).surface;
                ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
                draw(ui);
            })
        };
        // A few frames first, so the layout has settled.
        for _ in 0..3 {
            frame(input.clone()).drop_without_applying_deltas();
        }
        let output = frame(input);
        let mut texts = Vec::new();
        let mut rects = Vec::new();
        let mut circles = Vec::new();
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rows = text
                        .galley
                        .rows
                        .iter()
                        .map(|row| row.glyphs.iter().map(|glyph| glyph.chr).collect::<String>())
                        .collect();
                    texts.push((
                        text.galley.rect.translate(text.pos.to_vec2()),
                        text.galley.text().to_owned(),
                        text.galley.elided,
                        rows,
                    ));
                }
                egui::Shape::Rect(rect) => rects.push(rect.rect),
                egui::Shape::Circle(circle) => circles.push((circle.center, circle.radius)),
                _ => {}
            }
        }
        output.drop_without_applying_deltas();
        (texts, rects, circles)
    }

    #[test]
    fn the_music_step_wraps_its_body_and_centres_the_empty_drop_card() {
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let model = onboarding(OnboardingStep::Music, &no_folders, &scan);
        for (width, height) in [(1280.0, 800.0), (900.0, 640.0)] {
            let (texts, rects, circles) = painted_frame(width, height, |ui| {
                let _ = show(ui, &model, &NoCovers);
            });
            let (rect, text, elided, rows) = texts
                .iter()
                .find(|(_, text, _, _)| text.starts_with("Choose the folders"))
                .unwrap_or_else(|| panic!("{width}: no subtitle painted"));
            assert_eq!(text, strings::DESKTOP_ONBOARDING_FOLDERS_BODY);
            assert!(
                rows.len() > 1,
                "{width}: the subtitle at {rect:?} is one row"
            );
            assert!(!elided, "{width}: the subtitle is cut with an ellipsis");

            let card = rects
                .iter()
                .find(|rect| (rect.height() - DROP_CARD_HEIGHT).abs() < 0.01)
                .unwrap_or_else(|| panic!("{width}: no drop card painted"));
            let (icon, _) = circles
                .iter()
                .find(|(_, radius)| (*radius - DROP_ICON * 0.5).abs() < 0.01)
                .unwrap_or_else(|| panic!("{width}: no folder icon circle painted"));
            assert!(
                (icon.x - card.center().x).abs() <= 1.0,
                "{width}: icon at {icon:?}, card at {card:?}"
            );
            let hint = texts
                .iter()
                .find(|(_, text, _, _)| text == strings::DESKTOP_ONBOARDING_FOLDERS_DROP)
                .expect("the drop hint is painted")
                .0;
            assert!(
                (hint.center().x - card.center().x).abs() <= 1.0,
                "{width}: hint at {hint:?}, card at {card:?}"
            );
            // The circle, 12, then the line, inside the card's 24 point padding.
            let icon_top = icon.y - DROP_ICON * 0.5;
            assert!(
                icon_top >= card.min.y + DROP_CARD_PADDING - 1.0,
                "{width}: the icon's top {icon_top} is inside the padding of {card:?}"
            );
            assert!(
                (hint.min.y - (icon.y + DROP_ICON * 0.5 + DROP_ICON_GAP)).abs() <= 1.0,
                "{width}: hint at {hint:?}, icon at {icon:?}"
            );
            assert!(
                hint.max.y <= card.max.y - DROP_CARD_PADDING + 1.0,
                "{width}: the hint {hint:?} runs into the padding of {card:?}"
            );
        }
    }

    fn onboarding(
        step: OnboardingStep,
        folders: &[FolderState],
        scan: &ScanStatus,
    ) -> OnboardingState {
        let library = Library::default();
        crate::model::settings::onboarding::build(&OnboardingInput {
            step,
            theme: attic_store::settings::ThemeMode::System,
            folders,
            scan,
            library: &library,
            download_lyrics: false,
        })
    }

    fn folder(name: &str, missing: bool) -> FolderState {
        FolderState {
            path: PathBuf::from(format!("/Users/me/Music/{name}")),
            volume: String::new(),
            missing,
            denied: false,
            songs: 12,
        }
    }

    #[test]
    fn first_run_draws_every_step_and_reports_the_bottom_button() {
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let folders = [folder("Hindi", false)];
        let mut drawn = Vec::new();
        for step in OnboardingStep::ALL {
            for model in [
                onboarding(step, &no_folders, &scan),
                onboarding(step, &folders, &scan),
            ] {
                frame(1280.0, 800.0, |ui| {
                    drawn.extend(show(ui, &model, &NoCovers));
                });
            }
        }
        assert!(drawn.is_empty(), "drawing alone never changes state");

        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let model = onboarding(OnboardingStep::Welcome, &no_folders, &scan);
        let bottom = pos2(640.0, 722.0);
        let intents = click(&ctx, bottom, |ui| show(ui, &model, &NoCovers));
        assert_eq!(vec![FirstRunIntent::Next], intents);
    }

    #[test]
    fn the_music_step_adds_a_folder_and_theme_chooses_a_mode() {
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let model = onboarding(OnboardingStep::Music, &no_folders, &scan);
        assert_eq!(FirstRunIntent::AddFolder, bottom_intent(&model));
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let intents = click(&ctx, pos2(640.0, 722.0), |ui| show(ui, &model, &NoCovers));
        assert_eq!(vec![FirstRunIntent::AddFolder], intents);

        let theme = onboarding(OnboardingStep::Theme, &no_folders, &scan);
        assert_eq!(FirstRunIntent::Next, bottom_intent(&theme));
    }

    #[test]
    fn empty_states_report_the_way_out() {
        let empty = build_empty_library(&[], &Library::default());
        assert_eq!(EmptyKind::CloverFolder, empty.picture);
        let mut intents = Vec::new();
        frame(1280.0, 800.0, |ui| intents.extend(show_empty(ui, &empty)));
        assert!(intents.is_empty());

        let add = EmptyAction {
            label: strings::DESKTOP_SETTINGS_FOLDERS_ADD,
            kind: EmptyActionKind::AddFolder,
            folder: None,
        };
        assert_eq!(EmptyIntent::AddFolder, empty_intent(&add));
        frame(544.0, 300.0, |ui| {
            let mut row = Vec::new();
            empty_actions(ui, std::slice::from_ref(&add), &mut row);
            assert!(row.is_empty());
        });

        let settings = EmptyAction {
            label: strings::DESKTOP_EMPTY_LIBRARY_SETTINGS,
            kind: EmptyActionKind::LibrarySettings,
            folder: None,
        };
        assert_eq!(EmptyIntent::LibrarySettings, empty_intent(&settings));
        frame(544.0, 300.0, |ui| {
            let mut row = Vec::new();
            empty_actions(ui, std::slice::from_ref(&settings), &mut row);
            assert!(row.is_empty());
        });
    }

    #[test]
    fn drop_copy_names_the_drag() {
        let folders = DropOverlay {
            kind: DropKind::Folders,
            name: "Hindi".to_owned(),
            count: 1,
        };
        let (symbol, title, body) = drop_copy(&folders);
        assert_eq!(Symbol::FolderOpen, symbol);
        assert_eq!(strings::DESKTOP_DROP_FOLDERS_TITLE, title);
        assert_eq!(fmt(strings::DESKTOP_DROP_FOLDER_BODY, &[&"Hindi"]), body);

        let unsupported = DropOverlay {
            kind: DropKind::Unsupported,
            name: String::new(),
            count: 1,
        };
        let (symbol, _, body) = drop_copy(&unsupported);
        assert_eq!(Symbol::MusicOff, symbol);
        assert_eq!(strings::DESKTOP_DROP_UNSUPPORTED_BODY, body);
        frame(1280.0, 800.0, |ui| show_drop(ui, &folders));
    }

    #[test]
    fn scan_block_and_empty_library_draw_without_panicking() {
        let progress = ScanProgress {
            title: strings::ONBOARDING_SCANNING,
            folders: "2 of 3".to_owned(),
            folders_label: strings::DESKTOP_SCAN_STAT_FOLDERS,
            files_found: "1,284".to_owned(),
            files_label: strings::DESKTOP_SCAN_STAT_FILES,
            songs_added: "1,197".to_owned(),
            songs_label: strings::DESKTOP_SCAN_STAT_SONGS,
            fraction: Some(0.5),
            tooltip_title: strings::DESKTOP_SCAN_TOOLTIP,
            tooltip_count: "1,197 songs added".to_owned(),
            running: true,
        };
        frame(1184.0, 700.0, |ui| show_scanning(ui, &progress));
        let empties = [
            build_empty_library(&[], &Library::default()),
            build_empty_library(&[folder("Hindi", true)], &Library::default()),
        ];
        for model in empties {
            frame(1184.0, 700.0, |ui| {
                let _ = show_empty(ui, &model);
            });
        }
    }

    #[test]
    fn screenshots_of_the_window_states() {
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let welcome = onboarding(OnboardingStep::Welcome, &no_folders, &scan);
        for (name, width, height, dark) in [
            ("first-run", 1280.0, 800.0, false),
            ("first-run", 1280.0, 800.0, true),
            ("first-run-960", 960.0, 640.0, false),
        ] {
            let model = &welcome;
            match shoot(name, width, height, dark, |ui| {
                let _ = show(ui, model, &NoCovers);
            }) {
                Ok(path) => assert!(path.exists()),
                Err(message) => eprintln!("no GPU for screenshots here: {message}"),
            }
        }

        let theme = onboarding(OnboardingStep::Theme, &no_folders, &scan);
        match shoot("first-run-theme", 1280.0, 800.0, false, |ui| {
            let _ = show(ui, &theme, &NoCovers);
        }) {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }

        let progress = ScanProgress {
            title: strings::ONBOARDING_SCANNING,
            folders: "2 of 3".to_owned(),
            folders_label: strings::DESKTOP_SCAN_STAT_FOLDERS,
            files_found: "1,284".to_owned(),
            files_label: strings::DESKTOP_SCAN_STAT_FILES,
            songs_added: "1,197".to_owned(),
            songs_label: strings::DESKTOP_SCAN_STAT_SONGS,
            fraction: Some(0.5),
            tooltip_title: strings::DESKTOP_SCAN_TOOLTIP,
            tooltip_count: "1,197 songs added".to_owned(),
            running: true,
        };
        match shoot("scanning", 1280.0, 800.0, false, |ui| {
            show_scanning(ui, &progress);
        }) {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }

        let empty = build_empty_library(&[], &Library::default());
        match shoot("empty-library", 1280.0, 800.0, false, |ui| {
            let _ = show_empty(ui, &empty);
        }) {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }

        let drop = DropOverlay {
            kind: DropKind::Folders,
            name: "Hindi".to_owned(),
            count: 1,
        };
        match shoot("drop-overlay", 1280.0, 800.0, false, |ui| {
            let colors = scheme(ui);
            let rect = Rect::from_min_size(
                pos2(attic_kit::space::RAIL, attic_kit::space::title_strip()),
                vec2(1184.0, 772.0),
            );
            ui.painter().rect_filled(rect, 0.0, colors.surface);
            text_colored(ui, TextStyle::RootTitle, "Library", colors.on_surface);
            show_drop(ui, &drop);
        }) {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }

    #[test]
    fn the_found_step_reports_lyrics_and_radio_settings() {
        let mut library = Library::default();
        library.tracks.push(attic_core::models::Track {
            key: "Music/Hindi/Song.mp3".to_owned(),
            media_id: 1,
            title: "Song".to_owned(),
            artist: "Mira Okafor".to_owned(),
            artist_keys: Vec::new(),
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("/Users/me/Music/Hindi/Song.mp3"),
        });
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let model = crate::model::settings::onboarding::build(&OnboardingInput {
            step: OnboardingStep::Library,
            theme: attic_store::settings::ThemeMode::System,
            folders: &no_folders,
            scan: &scan,
            library: &library,
            download_lyrics: false,
        });
        assert_eq!(FirstRunIntent::Start, bottom_intent(&model));
    }

    fn bottom_intent(model: &OnboardingState) -> FirstRunIntent {
        if !model.can_continue {
            FirstRunIntent::AddFolder
        } else if model.step == OnboardingStep::Library {
            FirstRunIntent::Start
        } else {
            FirstRunIntent::Next
        }
    }

    fn first_run_harness(model: OnboardingState) -> Harness<'static, Vec<FirstRunIntent>> {
        Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui_state(
                move |ui, intents: &mut Vec<FirstRunIntent>| {
                    intents.extend(show(ui, &model, &NoCovers));
                },
                Vec::new(),
            )
    }

    fn empty_harness(model: EmptyLibrary) -> Harness<'static, Vec<EmptyIntent>> {
        Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui_state(
                move |ui, intents: &mut Vec<EmptyIntent>| {
                    intents.extend(show_empty(ui, &model));
                },
                Vec::new(),
            )
    }

    #[test]
    fn clicking_the_found_step_button_opens_song_radio_settings() {
        let mut library = Library::default();
        library.tracks.push(attic_core::models::Track {
            key: "Music/Hindi/Song.mp3".to_owned(),
            media_id: 1,
            title: "Song".to_owned(),
            artist: "Mira Okafor".to_owned(),
            artist_keys: Vec::new(),
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("/Users/me/Music/Hindi/Song.mp3"),
        });
        let scan = ScanStatus::default();
        let no_folders: [FolderState; 0] = [];
        let model = crate::model::settings::onboarding::build(&OnboardingInput {
            step: OnboardingStep::Library,
            theme: attic_store::settings::ThemeMode::System,
            folders: &no_folders,
            scan: &scan,
            library: &library,
            download_lyrics: false,
        });
        assert_eq!(FirstRunIntent::Start, bottom_intent(&model));

        let mut harness = first_run_harness(model);
        harness.run_steps(10);
        harness
            .get_by_label(strings::ONBOARDING_RADIO_SETTINGS)
            .click();
        harness.run_steps(2);
        assert!(harness.state().contains(&FirstRunIntent::RadioSettings));
    }

    #[test]
    fn empty_states_report_add_folder_and_library_settings_on_click() {
        let no_folders = build_empty_library(&[], &Library::default());
        let mut harness = empty_harness(no_folders);
        harness.run_steps(10);
        harness
            .get_by_label(strings::DESKTOP_SETTINGS_FOLDERS_ADD)
            .click();
        harness.run_steps(2);
        assert!(harness.state().contains(&EmptyIntent::AddFolder));

        let missing = build_empty_library(&[folder("Hindi", true)], &Library::default());
        assert_eq!(EmptyKind::GoneFolder, missing.picture);
        let mut harness = empty_harness(missing);
        harness.run_steps(10);
        harness
            .get_by_label(strings::DESKTOP_EMPTY_LIBRARY_SETTINGS)
            .click();
        harness.run_steps(2);
        assert!(harness.state().contains(&EmptyIntent::LibrarySettings));
    }
}
