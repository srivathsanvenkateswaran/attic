//! The window frame every screen sits in (desktop/DESIGN.md › Window and App structure).
//!
//! `show` is a pure view: it reads a [`ShellModel`], draws with `attic-kit`, and returns the
//! intents the app should run after the frame. It never calls a service.
//!
//! Layers are drawn in DESIGN.md's order. The shell (title strip, rail, content and player bar)
//! lives in the central panel; the overlay, snackbar, dialog and menu each get their own `Area`
//! above it. Later areas take input first, so a click reaches the topmost layer.
//!
//! The content slot draws its own top bar. `root_app_bar` and `detail_app_bar` belong to the
//! screens: they carry each page's scroll fraction and actions, and the page scrolls under them.
//! The frame only supplies the rect, with its bottom edge 80 above the window's when the bar shows.

use attic_core::strings;
use attic_kit::foundation::icon::{MARK_HEIGHT, MARK_WIDTH};
use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, PlayerBar as KitPlayerBar, PlayerBarLabels,
    SnackbarPlacement, Symbol, TextStyle,
};
use egui::{Area, Context, Id, Order, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::model::shell::{AnalysisCard, AnalysisGlyph, AnalysisIndicator, ShellModel};
use crate::screens::Covers;
use crate::services::library::CoverKey;

/// An action asked for by the frame. The app maps each to an `AppAction` and runs it after the
/// frame; the frame itself changes no app state.
#[derive(Clone, Debug, PartialEq)]
pub enum ShellIntent {
    /// A rail item was used; `index` is its position in `ShellModel::rail`.
    SelectTab { index: usize },
    /// Back was asked for with ⌘[ and there is a detail screen to leave.
    Back,
    /// ⌘, was pressed.
    OpenSettings,
    /// Now Playing was asked for by its shortcut or the bar's start group.
    OpenNowPlaying,
    /// The queue overlay was asked for.
    OpenQueue,
    /// The lyrics overlay was asked for.
    OpenLyrics,
    /// Flip playback between playing and paused.
    PlayPause,
    /// Skip to the next song.
    Next,
    /// Restart the song or skip to the one before.
    Previous,
    /// Seek to this position in milliseconds.
    Seek(i64),
    /// Add the current song to Favourites, or remove it.
    Like,
    /// Set the volume, 0 to 1.
    Volume(f32),
    /// Mute or unmute this session.
    ToggleMute,
    /// Close the full-window overlay.
    CloseOverlay,
    /// A dialog's scrim or Escape dismissed it.
    DismissDialog,
    /// The snackbar's action button was used.
    SnackbarAction,
    /// Pause analysis for this session.
    AnalysisPause,
    /// Resume analysis.
    AnalysisResume,
    /// Start analysis even without mains power.
    AnalyseOnBattery,
    /// The mark was clicked on Windows or Linux; the app opens its menu at this rect.
    OpenAppMenu { rect: Rect },
}

/// The one message the frame shows, drawn with `attic_kit::snackbar_at`.
#[derive(Clone, Copy, Debug)]
pub struct ShellSnackbar<'a> {
    pub text: &'a str,
    pub action: Option<&'a str>,
}

/// The parts the app supplies for one frame.
///
/// Every drawing slot is a boxed `FnOnce` so it can borrow a screen's model without cloning it.
/// Use [`ShellSlots::empty`] and replace the slots the app has content for:
///
/// ```ignore
/// let slots = ShellSlots {
///     page: Box::new(|ui| home::show(ui, &model, &covers)),
///     ..ShellSlots::empty()
/// };
/// ```
///
/// `page` is drawn in the content area with the player bar's 80 points taken off its bottom edge;
/// it draws its own top bar. `overlay` is drawn over the whole window, above the rail and bar.
/// `overlay_scrim` is true for Recap's story, whose ground is a scrim; other overlays paint their
/// own cover-scheme ground. `dialog` is drawn over a scrim, `menu` over that, and `snackbar` is
/// drawn above the overlays but below the dialog. `dialog_open` and `overlay_open` let the frame
/// give Escape and shortcuts to the topmost layer; `model.covered` implies an overlay on its own.
pub struct ShellSlots<'a> {
    pub page: Box<dyn FnOnce(&mut Ui) + 'a>,
    pub overlay: Box<dyn FnOnce(&mut Ui) + 'a>,
    pub dialog: Box<dyn FnOnce(&mut Ui) + 'a>,
    pub menu: Box<dyn FnOnce(&mut Ui) + 'a>,
    pub snackbar: Option<ShellSnackbar<'a>>,
    pub overlay_scrim: bool,
    pub overlay_open: bool,
    pub dialog_open: bool,
}

impl<'a> ShellSlots<'a> {
    /// Slots with nothing in them; fill in the ones the app has content for.
    #[cfg(test)]
    pub fn empty() -> Self {
        Self {
            page: Box::new(|_| {}),
            overlay: Box::new(|_| {}),
            dialog: Box::new(|_| {}),
            menu: Box::new(|_| {}),
            snackbar: None,
            overlay_scrim: false,
            overlay_open: false,
            dialog_open: false,
        }
    }
}

fn root_id() -> Id {
    Id::NULL.with("attic_shell::frame")
}

/// Where the open analysis pop-over records its surface and button rects for the tests; the
/// kit's button has no AccessKit node to find it by.
#[cfg(test)]
fn analysis_layout_id() -> Id {
    root_id().with("analysis_popover").with("layout")
}

/// Draw the frame. `covers` supplies the player bar's art and cover seed.
pub fn show(
    ui: &mut Ui,
    model: &ShellModel,
    covers: &dyn Covers,
    slots: ShellSlots<'_>,
) -> Vec<ShellIntent> {
    let ctx = ui.ctx().clone();
    let mut intents = Vec::new();
    // Read before the kit layers run: a menu closes itself on Esc, but the layer under it must not
    // see that same key press.
    let kit_overlay_open = attic_kit::foundation::menu::any_open(&ctx);
    let window = ctx.viewport_rect();
    let strip = attic_kit::space::title_strip();
    let bar_height = if model.player_bar.visible {
        attic_kit::space::PLAYER_BAR
    } else {
        0.0
    };
    let overlay_open = slots.overlay_open || model.covered;
    let dialog_open = slots.dialog_open;
    let analysis_id = root_id().with("analysis_popover");
    let content = Rect::from_min_max(
        pos2(window.min.x + attic_kit::space::RAIL, window.min.y + strip),
        window.max,
    );
    let page = Rect::from_min_max(content.min, pos2(content.max.x, content.max.y - bar_height));

    egui::CentralPanel::default().show(ui, |ui| {
        let ground = attic_kit::scheme(ui).surface;
        ui.painter().rect_filled(ui.max_rect(), 0.0, ground);

        let rail_rect =
            Rect::from_min_size(window.min, vec2(attic_kit::space::RAIL, window.height()));
        ui.scope_builder(
            UiBuilder::new()
                .scope_id(root_id().with("rail"))
                .max_rect(rail_rect),
            |ui| {
                draw_rail(ui, model, &analysis_id, &mut intents);
            },
        );

        ui.scope_builder(
            UiBuilder::new()
                .scope_id(root_id().with("page"))
                .max_rect(page),
            |ui| (slots.page)(ui),
        );

        if model.player_bar.visible {
            let bar = Rect::from_min_max(
                pos2(content.min.x, window.max.y - attic_kit::space::PLAYER_BAR),
                window.max,
            );
            ui.scope_builder(
                UiBuilder::new()
                    .scope_id(root_id().with("player_bar"))
                    .max_rect(bar),
                |ui| {
                    ui.set_clip_rect(bar);
                    draw_player_bar(ui, bar, model, covers, &mut intents);
                },
            );
        }

        if strip > 0.0 {
            ui.scope_builder(
                UiBuilder::new()
                    .scope_id(root_id().with("title_strip"))
                    .max_rect(Rect::from_min_max(
                        window.min,
                        pos2(window.max.x, window.min.y + strip),
                    )),
                |ui| {
                    attic_kit::title_strip(ui);
                },
            );
        }
    });

    draw_analysis_popover(ui, model, &analysis_id, &mut intents);

    if overlay_open {
        Area::new(root_id().with("overlay"))
            .order(Order::Middle)
            .interactable(true)
            .fixed_pos(window.min)
            .default_size(window.size())
            .show(&ctx, |ui| {
                attic_kit::title_strip(ui);
                let under = ui.available_rect_before_wrap();
                let scrim_clicked = if slots.overlay_scrim {
                    attic_kit::scrim(ui, root_id().with("overlay_scrim"), true).clicked()
                } else {
                    ui.interact(under, root_id().with("overlay_ground"), Sense::click())
                        .clicked()
                };
                if scrim_clicked {
                    intents.push(ShellIntent::CloseOverlay);
                }
                (slots.overlay)(ui);
            });
    }

    if let Some(snack) = slots.snackbar {
        let placement = if overlay_open {
            SnackbarPlacement::Overlay
        } else {
            SnackbarPlacement::Content {
                player_bar: bar_height > 0.0,
            }
        };
        let action_id = Id::NULL.with("attic_kit::snackbar").with("action");
        let host = if overlay_open { window } else { content };
        let response = ui.scope_builder(
            UiBuilder::new()
                .scope_id(root_id().with("snackbar_host"))
                .max_rect(host),
            |ui| attic_kit::snackbar_at(ui, snack.text, snack.action, placement),
        );
        if response
            .inner
            .is_some_and(|response| response.clicked() && response.id == action_id)
        {
            intents.push(ShellIntent::SnackbarAction);
        }
    }

    if dialog_open {
        Area::new(root_id().with("dialog_scrim"))
            .order(Order::Foreground)
            .interactable(true)
            .fixed_pos(window.min)
            .default_size(window.size())
            .show(&ctx, |ui| {
                if attic_kit::scrim(ui, root_id().with("dialog_scrim_click"), true).clicked() {
                    intents.push(ShellIntent::DismissDialog);
                }
            });
        Area::new(root_id().with("dialog"))
            .order(Order::Foreground)
            .interactable(true)
            .fixed_pos(window.min)
            .default_size(window.size())
            .show(&ctx, |ui| (slots.dialog)(ui));
    }

    Area::new(root_id().with("menu"))
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(window.min)
        .default_size(window.size())
        .show(&ctx, |ui| (slots.menu)(ui));

    keyboard(
        &ctx,
        model,
        overlay_open,
        dialog_open,
        kit_overlay_open,
        &mut intents,
    );
    intents
}

fn draw_rail(ui: &mut Ui, model: &ShellModel, analysis_id: &Id, intents: &mut Vec<ShellIntent>) {
    let items: Vec<attic_kit::NavItem> = model
        .rail
        .iter()
        .map(|item| attic_kit::NavItem {
            label: item.label,
            symbol: Symbol::named(item.symbol).unwrap_or(Symbol::MusicNote),
        })
        .collect();
    let foot_items = model.rail.iter().filter(|item| item.foot).count();
    let selected = rail_selection(model);

    if let Some(index) = attic_kit::navigation_rail(ui, &items, foot_items, selected, |ui| {
        draw_analysis_indicator(ui, &model.analysis, analysis_id);
    }) {
        intents.push(ShellIntent::SelectTab { index });
    }

    // The kit draws the mark but gives it no click response. On macOS a click does nothing; on
    // Windows and Linux it opens the app menu at the mark.
    if cfg!(not(target_os = "macos")) {
        let mark_w = 32.0 * MARK_WIDTH / MARK_HEIGHT;
        let rect = Rect::from_min_size(
            pos2(
                ui.max_rect().min.x + (attic_kit::space::RAIL - mark_w) * 0.5,
                ui.max_rect().min.y + 48.0,
            ),
            vec2(mark_w, 32.0),
        );
        let response = ui.interact(rect.expand(8.0), root_id().with("mark"), Sense::click());
        if response.clicked() {
            intents.push(ShellIntent::OpenAppMenu { rect });
        }
    }
}

/// The rail item lit for the model's destination. The app passes the selected tab's destination,
/// so a page pushed under a tab keeps that tab's item lit.
fn rail_selection(model: &ShellModel) -> usize {
    model
        .rail
        .iter()
        .position(|item| item.destination == model.destination)
        .unwrap_or(0)
}

fn draw_analysis_indicator(ui: &mut Ui, indicator: &AnalysisIndicator, popover_id: &Id) {
    let (AnalysisIndicator::Running(card)
    | AnalysisIndicator::Paused(card)
    | AnalysisIndicator::Waiting(card)
    | AnalysisIndicator::Done(card)) = indicator
    else {
        return;
    };
    let rect = ui.max_rect();
    let response = ui.interact(rect.expand(4.0), root_id().with("analysis"), Sense::click());
    if response.clicked() {
        if attic_kit::is_popover_open(ui.ctx(), *popover_id) {
            attic_kit::close_popover(ui.ctx());
        } else {
            attic_kit::open_popover(ui.ctx(), *popover_id, rect);
        }
    }
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        attic_kit::circular_progress(ui, Some(card.fraction), false);
    });
    let glyph = match card.glyph {
        AnalysisGlyph::GraphicEq => Symbol::GraphicEq,
        AnalysisGlyph::Pause => Symbol::Pause,
        AnalysisGlyph::Check => Symbol::Check,
    };
    let colors = attic_kit::scheme(ui);
    let glyph_rect = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
    ui.scope_builder(UiBuilder::new().max_rect(glyph_rect), |ui| {
        attic_kit::symbol(ui, glyph, 20.0, false, colors.on_surface_variant);
    });
    // The pop-over says all the tooltip does, and the tooltip would cover its button.
    if attic_kit::is_popover_open(ui.ctx(), *popover_id) {
        return;
    }
    let text = match card.tooltip_detail.as_deref() {
        Some(detail) => format!("{}\n{}", card.tooltip, detail),
        None => card.tooltip.clone(),
    };
    attic_kit::tooltip(&response, &text, None);
}

const ANALYSIS_POPOVER_W: f32 = 320.0;
const ANALYSIS_CONTENT_W: f32 = 288.0;
const ANALYSIS_PADDING: f32 = 16.0;

/// The content height, before the pop-over's padding. The rows are laid out once, invisibly, by
/// the same code that draws them, so the surface always ends under the last row.
fn analysis_content_height(ui: &mut Ui, card: &AnalysisCard, state: &AnalysisIndicator) -> f32 {
    let mut measure = ui.new_child(
        UiBuilder::new()
            .id_salt("attic_shell::analysis_sizing")
            .max_rect(Rect::from_min_size(
                Pos2::ZERO,
                vec2(ANALYSIS_CONTENT_W, f32::INFINITY),
            ))
            .invisible()
            .sizing_pass(),
    );
    draw_analysis_content(&mut measure, card, state, &mut Vec::new());
    measure.min_rect().height()
}

/// Draw the pop-over's rows into a ui whose width is `ANALYSIS_CONTENT_W`.
/// Returns the button's rect, or `Rect::NOTHING` for the Done card.
fn draw_analysis_content(
    ui: &mut Ui,
    card: &AnalysisCard,
    state: &AnalysisIndicator,
    intents: &mut Vec<ShellIntent>,
) -> Rect {
    let colors = attic_kit::scheme(ui);
    attic_kit::text_aligned(
        ui,
        TextStyle::TitleMediumEmphasized,
        &card.title,
        colors.on_surface,
        egui::Align::LEFT,
        4,
    );
    if let Some(count) = card.count.as_deref() {
        ui.add_space(4.0);
        attic_kit::text_aligned(
            ui,
            TextStyle::BodyMedium,
            count,
            colors.on_surface_variant,
            egui::Align::LEFT,
            4,
        );
    }
    if let Some(note) = &card.note {
        attic_kit::text_aligned(
            ui,
            TextStyle::BodyMedium,
            note,
            colors.on_surface_variant,
            egui::Align::LEFT,
            4,
        );
    }
    ui.add_space(14.0);
    let running = matches!(state, AnalysisIndicator::Running(_));
    attic_kit::wavy_linear_progress(ui, card.fraction, running, None);
    ui.add_space(14.0);
    attic_kit::text_aligned(
        ui,
        TextStyle::BodySmall,
        card.body,
        colors.on_surface_variant,
        egui::Align::LEFT,
        6,
    );
    let Some(label) = card.button else {
        return Rect::NOTHING;
    };
    ui.add_space(16.0);
    let opts = ButtonOpts {
        variant: ButtonVariant::Tonal,
        size: ButtonSize::Small,
        ..ButtonOpts::default()
    };
    let button = attic_kit::button(ui, label, opts);
    if button.clicked() {
        match state {
            AnalysisIndicator::Running(_) => intents.push(ShellIntent::AnalysisPause),
            AnalysisIndicator::Paused(_) => intents.push(ShellIntent::AnalysisResume),
            AnalysisIndicator::Waiting(_) => intents.push(ShellIntent::AnalyseOnBattery),
            AnalysisIndicator::Done(_) | AnalysisIndicator::Hidden => {}
        }
    }
    button.rect
}

fn draw_analysis_popover(ui: &mut Ui, model: &ShellModel, id: &Id, intents: &mut Vec<ShellIntent>) {
    let ctx = ui.ctx().clone();
    if !attic_kit::is_popover_open(&ctx, *id) {
        return;
    }
    let (AnalysisIndicator::Running(card)
    | AnalysisIndicator::Paused(card)
    | AnalysisIndicator::Waiting(card)
    | AnalysisIndicator::Done(card)) = &model.analysis
    else {
        attic_kit::close_popover(&ctx);
        return;
    };
    let window = ctx.viewport_rect();
    let content_height = analysis_content_height(ui, card, &model.analysis);
    let height = (content_height + ANALYSIS_PADDING * 2.0).min(window.height() - 16.0);
    let size = vec2(ANALYSIS_POPOVER_W, height);
    let rail_foot_y = window.max.y - 16.0 - 40.0;
    let pos = pos2(
        window.min.x + 16.0,
        (rail_foot_y - 8.0 - size.y).max(window.min.y + 8.0),
    );
    let rect = Rect::from_min_size(pos, size);
    let input = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input
                .pointer
                .primary_pressed()
                .then(|| input.pointer.latest_pos().unwrap_or(Pos2::ZERO)),
        )
    });
    if input.0 || input.1.is_some_and(|point| !rect.contains(point)) {
        attic_kit::close_popover(&ctx);
        return;
    }
    let state = model.analysis.clone();
    Area::new(id.with("area"))
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(rect.min)
        .default_size(size)
        .show(&ctx, |ui| {
            let colors = attic_kit::scheme(ui);
            let corners = egui::CornerRadius::same(16);
            attic_kit::paint_elevation(ui.painter(), rect, corners, attic_kit::Elevation::Level2);
            ui.painter()
                .rect_filled(rect, corners, colors.surface_container);
            let content = Rect::from_min_size(
                rect.min + vec2(ANALYSIS_PADDING, ANALYSIS_PADDING),
                vec2(ANALYSIS_CONTENT_W, height - ANALYSIS_PADDING * 2.0),
            );
            let _button = ui
                .scope_builder(UiBuilder::new().max_rect(content), |ui| {
                    ui.set_clip_rect(rect);
                    draw_analysis_content(ui, card, &state, intents)
                })
                .inner;
            #[cfg(test)]
            ui.ctx()
                .data_mut(|data| data.insert_temp(analysis_layout_id(), (rect, _button)));
        });
}

fn draw_player_bar(
    ui: &mut Ui,
    bar_rect: Rect,
    model: &ShellModel,
    covers: &dyn Covers,
    intents: &mut Vec<ShellIntent>,
) {
    let bar = &model.player_bar;
    let key = bar
        .current_key
        .as_ref()
        .map(|key| CoverKey::Track(key.clone()));
    let art = key.as_ref().and_then(|key| covers.texture(key, 56.0));
    let seek_label = strings::fmt(strings::NOW_PLAYING_SEEK_CD, &[&"{title}"]);
    let percent_label = strings::fmt(strings::DESKTOP_VOLUME_PERCENT, &[&"{percent}"]);
    let volume_label = strings::fmt(strings::DESKTOP_VOLUME_CD, &[&"{percent}"]);
    let labels = PlayerBarLabels {
        previous: strings::PREVIOUS,
        next: strings::NEXT,
        play: strings::PLAY,
        pause: strings::PAUSE,
        open: strings::DESKTOP_MENU_NOW_PLAYING,
        favourite_add: strings::FAVOURITE_ADD,
        favourite_remove: strings::FAVOURITE_REMOVE,
        queue: strings::NOW_PLAYING_OPEN_QUEUE_CD,
        lyrics: strings::LYRICS_OPEN,
        seek: &seek_label,
        volume: &volume_label,
        volume_muted: strings::DESKTOP_VOLUME_MUTED_CD,
        volume_percent: &percent_label,
        mute: strings::DESKTOP_MUTE,
        unmute: strings::DESKTOP_UNMUTE,
    };
    let make_bar = |ui: &mut Ui| {
        let track = KitPlayerBar {
            art,
            title: &bar.title,
            artist: &bar.artist,
            playing: bar.playing,
            position_ms: bar.position_ms,
            duration_ms: bar.duration_ms,
            liked: bar.liked,
            volume: model.volume.level,
            muted: model.volume.muted,
        };
        attic_kit::player_bar(ui, bar_rect.width(), track, &labels)
    };
    let response = match key.as_ref().and_then(|key| covers.seed(key)) {
        Some(seed) => attic_kit::from_art(ui, seed, make_bar),
        None => make_bar(ui),
    };

    if response.open {
        intents.push(ShellIntent::OpenNowPlaying);
    }
    if response.previous {
        intents.push(ShellIntent::Previous);
    }
    if response.play_pause {
        intents.push(ShellIntent::PlayPause);
    }
    if response.next {
        intents.push(ShellIntent::Next);
    }
    if let Some(fraction) = response.seek {
        intents.push(ShellIntent::Seek(
            (fraction * bar.duration_ms as f32).round() as i64,
        ));
    }
    if response.like {
        intents.push(ShellIntent::Like);
    }
    if response.queue {
        intents.push(ShellIntent::OpenQueue);
    }
    if response.lyrics {
        intents.push(ShellIntent::OpenLyrics);
    }
    if let Some(level) = response.volume {
        intents.push(ShellIntent::Volume(level));
    }
    if response.toggle_mute {
        intents.push(ShellIntent::ToggleMute);
    }
}

fn keyboard(
    ctx: &Context,
    model: &ShellModel,
    overlay_open: bool,
    dialog_open: bool,
    kit_overlay_open: bool,
    intents: &mut Vec<ShellIntent>,
) {
    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if escape && !kit_overlay_open {
        if dialog_open {
            intents.push(ShellIntent::DismissDialog);
        } else if overlay_open {
            intents.push(ShellIntent::CloseOverlay);
        }
    }
    if overlay_open || dialog_open {
        return;
    }
    let focused = ctx.memory(|memory| memory.focused().is_some());
    ctx.input(|input| {
        let m = input.modifiers;
        let down = |key| input.key_pressed(key);
        if m.command_only() {
            if down(egui::Key::ArrowRight) {
                intents.push(ShellIntent::Next);
            }
            if down(egui::Key::ArrowLeft) {
                intents.push(ShellIntent::Previous);
            }
            if down(egui::Key::ArrowUp) {
                intents.push(ShellIntent::Volume((model.volume.level + 0.05).min(1.0)));
            }
            if down(egui::Key::ArrowDown) {
                intents.push(ShellIntent::Volume((model.volume.level - 0.05).max(0.0)));
            }
            if down(egui::Key::Comma) {
                intents.push(ShellIntent::OpenSettings);
            }
            if down(egui::Key::OpenBracket) {
                intents.push(ShellIntent::Back);
            }
        }
        if m.command && m.shift && !m.alt {
            if down(egui::Key::ArrowRight) {
                intents.push(ShellIntent::Seek(model.player_bar.position_ms + 10_000));
            }
            if down(egui::Key::ArrowLeft) {
                intents.push(ShellIntent::Seek(model.player_bar.position_ms - 10_000));
            }
            if down(egui::Key::P) {
                intents.push(ShellIntent::OpenNowPlaying);
            }
            if down(egui::Key::U) {
                intents.push(ShellIntent::OpenQueue);
            }
            if down(egui::Key::L) {
                intents.push(ShellIntent::OpenLyrics);
            }
        }
        if m.command && m.alt && down(egui::Key::ArrowDown) {
            intents.push(ShellIntent::ToggleMute);
        }
        if !focused && m.is_none() && down(egui::Key::Space) {
            intents.push(ShellIntent::PlayPause);
        }
    });
}

#[cfg(test)]
mod tests {
    use attic_core::models::Library;
    use attic_core::{RawTrack, library_builder};
    use egui_kittest::Harness;

    use crate::model::shell::{Destination, Overlays, ShellInputs, build_shell};
    use crate::screens::{NoCovers, shots::shoot};
    use crate::services::analysis::{AnalysisSnapshot, AnalysisState};
    use crate::services::library::ScanStatus;
    use crate::services::player::PlayerState;
    use crate::services::user_data::UserDataSnapshot;

    use super::*;

    struct Rig {
        intents: Vec<ShellIntent>,
        page_rect: Option<Rect>,
        slots: SlotFlags,
    }

    #[derive(Clone, Copy, Default)]
    struct SlotFlags {
        overlay_scrim: bool,
        overlay_open: bool,
        dialog_open: bool,
        snackbar: bool,
        overlay_content: bool,
        analysis_popover: bool,
        menu_open: bool,
    }

    fn raw(id: i64) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: format!("0{id} Song.mp3"),
            relative_path: "Music/Mira Okafor/Paper Lanterns/".to_owned(),
            title: Some(format!("Song {id}")),
            artist: Some("Mira Okafor".to_owned()),
            album: Some("Paper Lanterns".to_owned()),
            cd_track_number: Some(id.to_string()),
            duration_ms: 180_000,
            year: Some(2025),
            date_added_sec: 1_700_000_000,
            volume: RawTrack::PRIMARY_VOLUME.to_owned(),
            album_artist: None,
            composer: None,
            genre: None,
            path: std::path::PathBuf::from(format!("/music/0{id} Song.mp3")),
            modified_sec: 1_700_000_000,
            size_bytes: 1_000,
        }
    }

    fn library() -> Library {
        library_builder::build(&(1..=3).map(raw).collect::<Vec<_>>(), Some("Music"))
    }

    fn model() -> ShellModel {
        let library = library();
        let key = library.tracks[0].key.clone();
        let player = PlayerState {
            keys: vec![key.clone()],
            current_key: Some(key),
            current_index: Some(0),
            playing: true,
            position_ms: 65_400,
            duration_ms: 180_000,
            ..PlayerState::default()
        };
        let analysis = AnalysisSnapshot {
            state: AnalysisState::Running,
            done: 412,
            total: 1_280,
            current: None,
            pause_reason: None,
        };
        let scan = ScanStatus {
            running: true,
            ..ScanStatus::default()
        };
        build_shell(&ShellInputs {
            destination: Destination::Library,
            player: &player,
            library: &library,
            user_data: &UserDataSnapshot::default(),
            analysis: &analysis,
            scan: Some(&scan),
            overlays: Overlays::default(),
            volume: 0.64,
            muted: false,
        })
    }

    fn menu_id() -> Id {
        root_id().with("test_menu")
    }

    fn new_harness(model: ShellModel, flags: SlotFlags, size: (f32, f32)) -> Harness<'static, Rig> {
        let draw_model = model.clone();
        Harness::builder()
            .with_size(vec2(size.0, size.1))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui_state(
                move |ui, rig: &mut Rig| {
                    let slots = ShellSlots {
                        page: Box::new(|ui: &mut Ui| {
                            rig.page_rect = Some(ui.max_rect());
                            attic_kit::text(ui, attic_kit::TextStyle::BodyMedium, "Page");
                        }),
                        overlay: Box::new(|ui: &mut Ui| {
                            if rig.slots.overlay_content {
                                let fill = attic_kit::scheme(ui).surface;
                                ui.painter()
                                    .rect_filled(ui.ctx().viewport_rect(), 0.0, fill);
                                ui.add_space(attic_kit::space::title_strip() + 24.0);
                                attic_kit::text(ui, attic_kit::TextStyle::TitleLarge, "Overlay");
                            }
                        }),
                        dialog: Box::new(|ui: &mut Ui| {
                            attic_kit::text(ui, attic_kit::TextStyle::BodyMedium, "Dialog");
                        }),
                        menu: Box::new(|ui: &mut Ui| {
                            if rig.slots.menu_open {
                                use attic_kit::foundation::menu::{MenuAnchor, MenuItem};
                                attic_kit::menu(
                                    ui,
                                    menu_id(),
                                    MenuAnchor::AtPointer(pos2(400.0, 300.0)),
                                    |menu| {
                                        menu.item(MenuItem::new("Item"));
                                    },
                                );
                            }
                        }),
                        snackbar: rig.slots.snackbar.then_some(ShellSnackbar {
                            text: "Saved",
                            action: Some("Undo"),
                        }),
                        overlay_scrim: rig.slots.overlay_scrim,
                        overlay_open: rig.slots.overlay_open,
                        dialog_open: rig.slots.dialog_open,
                    };
                    let got = show(ui, &draw_model, &NoCovers, slots);
                    rig.intents.extend(got);
                },
                Rig {
                    intents: Vec::new(),
                    page_rect: None,
                    slots: flags,
                },
            )
    }

    fn settle(h: &mut Harness<'_, Rig>) {
        h.run_steps(20);
    }

    fn click_at(h: &Harness<'_, Rig>, at: Pos2) {
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    #[test]
    fn a_model_with_every_slot_draws_without_panicking() {
        let mut model = model();
        let mut harness = new_harness(
            model.clone(),
            SlotFlags {
                overlay_scrim: true,
                overlay_open: true,
                dialog_open: true,
                snackbar: true,
                overlay_content: true,
                analysis_popover: true,
                menu_open: false,
            },
            (1280.0, 800.0),
        );
        settle(&mut harness);
        model.analysis = crate::model::shell::AnalysisIndicator::Hidden;
        model.player_bar.visible = false;
        let mut harness = new_harness(model, SlotFlags::default(), (960.0, 640.0));
        settle(&mut harness);
        assert!(harness.state().page_rect.is_some());
    }

    #[test]
    fn rail_and_player_bar_clicks_become_intents() {
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(48.0, 130.0));
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&ShellIntent::SelectTab { index: 0 })
        );

        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(688.0, 752.0));
        settle(&mut harness);
        assert!(harness.state().intents.contains(&ShellIntent::PlayPause));

        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(744.0, 752.0));
        settle(&mut harness);
        assert!(harness.state().intents.contains(&ShellIntent::Next));
    }

    #[test]
    fn the_settings_item_sits_above_the_indicator_and_lights_on_settings() {
        // At 800 tall the indicator's slot starts at 744 and Settings ends 8 above it.
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(48.0, 695.0));
        settle(&mut harness);
        assert_eq!(
            harness.state().intents,
            vec![ShellIntent::SelectTab { index: 3 }]
        );

        let mut on_settings = model();
        assert_eq!(rail_selection(&on_settings), 2);
        on_settings.destination = Destination::Settings;
        assert_eq!(rail_selection(&on_settings), 3);
        assert_eq!(on_settings.rail[3].label, strings::SETTINGS);
    }

    #[test]
    fn the_volume_popover_slider_can_be_dragged() {
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(1240.0, 760.0));
        settle(&mut harness);
        assert!(harness.state().intents.is_empty());
        assert!(attic_kit::is_popover_open(
            &harness.ctx,
            root_id().with("player_bar").with("volume_popover")
        ));

        // The pop-over spans y 552..712 and its slider maps y 584 to about 79%.
        let from = pos2(1240.0, 600.0);
        let to = pos2(1240.0, 584.0);
        harness.hover_at(from);
        harness.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|intent| matches!(intent, ShellIntent::Volume(v) if *v > 0.78 && *v < 0.82)),
            "intents: {:?}",
            harness.state().intents
        );
    }

    #[test]
    fn an_overlay_scrim_click_closes_the_overlay() {
        let mut harness = new_harness(
            model(),
            SlotFlags {
                overlay_scrim: true,
                overlay_open: true,
                overlay_content: true,
                ..SlotFlags::default()
            },
            (1280.0, 800.0),
        );
        settle(&mut harness);
        click_at(&harness, pos2(640.0, 660.0));
        settle(&mut harness);
        assert!(harness.state().intents.contains(&ShellIntent::CloseOverlay));
    }

    #[test]
    fn the_content_rect_ends_above_the_player_bar() {
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        assert_eq!(harness.state().page_rect.unwrap().max.y, 720.0);

        let mut no_bar = model();
        no_bar.player_bar.visible = false;
        let mut harness = new_harness(no_bar, SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        assert_eq!(harness.state().page_rect.unwrap().max.y, 800.0);
    }

    #[test]
    fn the_analysis_indicator_opens_its_popover_and_pauses() {
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(48.0, 764.0));
        settle(&mut harness);
        assert!(attic_kit::is_popover_open(
            &harness.ctx,
            root_id().with("analysis_popover")
        ));
        click_at(&harness, pos2(60.0, 700.0));
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&ShellIntent::AnalysisPause)
        );
    }

    fn analysis_model(state: AnalysisState) -> ShellModel {
        let mut model = model();
        model.analysis = crate::model::shell::build_analysis(&AnalysisSnapshot {
            state,
            done: 562,
            total: 10_842,
            current: None,
            pause_reason: None,
        });
        model
    }

    /// The analysis indicator's centre: the rail's 40 point foot, 16 above the window's bottom.
    const INDICATOR: Pos2 = pos2(48.0, 764.0);

    #[test]
    fn the_analysis_popover_holds_its_button_in_every_state() {
        for state in [
            AnalysisState::Running,
            AnalysisState::Paused,
            AnalysisState::Waiting,
        ] {
            let model = analysis_model(state);
            let (AnalysisIndicator::Running(card)
            | AnalysisIndicator::Paused(card)
            | AnalysisIndicator::Waiting(card)) = &model.analysis
            else {
                panic!("{state:?} shows the indicator");
            };
            assert!(card.button.is_some(), "{state:?} has a button");
            let mut harness = new_harness(model.clone(), SlotFlags::default(), (1280.0, 800.0));
            settle(&mut harness);
            click_at(&harness, INDICATOR);
            settle(&mut harness);
            let (surface, button) = harness
                .ctx
                .data(|data| data.get_temp::<(Rect, Rect)>(analysis_layout_id()))
                .expect("the pop-over is open");
            assert!(
                surface.contains_rect(button),
                "{state:?}: the button {button:?} lies outside the pop-over {surface:?}"
            );
        }
    }

    #[test]
    fn the_analysis_tooltip_hides_while_the_popover_is_open() {
        let tip = egui::LayerId::new(
            Order::Tooltip,
            root_id().with("analysis").with("tooltip").with("area"),
        );
        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        harness.hover_at(INDICATOR);
        settle(&mut harness);
        assert!(
            harness.ctx.memory(|memory| memory.areas().is_visible(&tip)),
            "resting on the indicator shows its tooltip"
        );

        click_at(&harness, INDICATOR);
        settle(&mut harness);
        assert!(attic_kit::is_popover_open(
            &harness.ctx,
            root_id().with("analysis_popover")
        ));
        assert!(
            !harness.ctx.memory(|memory| memory.areas().is_visible(&tip)),
            "the tooltip covers the open pop-over"
        );
    }

    #[test]
    fn escape_and_shortcuts_push_intents_in_priority_order() {
        let mut harness = new_harness(
            model(),
            SlotFlags {
                dialog_open: true,
                ..SlotFlags::default()
            },
            (1280.0, 800.0),
        );
        settle(&mut harness);
        harness.event(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&ShellIntent::DismissDialog)
        );

        let mut harness = new_harness(model(), SlotFlags::default(), (1280.0, 800.0));
        settle(&mut harness);
        let command = egui::Modifiers {
            command: true,
            ..egui::Modifiers::NONE
        };
        harness.event_modifiers(
            egui::Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            command,
        );
        settle(&mut harness);
        assert!(harness.state().intents.contains(&ShellIntent::Next));
    }

    #[test]
    fn escape_closes_a_menu_without_closing_the_overlay_under_it() {
        let mut harness = new_harness(
            model(),
            SlotFlags {
                overlay_open: true,
                overlay_content: true,
                menu_open: true,
                ..SlotFlags::default()
            },
            (1280.0, 800.0),
        );
        settle(&mut harness);
        attic_kit::open_menu(
            &harness.ctx,
            menu_id(),
            attic_kit::foundation::menu::MenuAnchor::AtPointer(pos2(400.0, 300.0)),
        );
        settle(&mut harness);
        assert!(attic_kit::foundation::menu::is_menu_open(
            &harness.ctx,
            menu_id()
        ));
        harness.event(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        settle(&mut harness);
        assert!(!attic_kit::foundation::menu::is_menu_open(
            &harness.ctx,
            menu_id()
        ));
        assert!(
            !harness.state().intents.contains(&ShellIntent::CloseOverlay),
            "intents: {:?}",
            harness.state().intents
        );
    }

    fn shoot_frame(name: &str, width: f32, height: f32, dark: bool, flags: SlotFlags) {
        let model = model();
        let result = shoot(name, width, height, dark, |ui| {
            if flags.analysis_popover {
                attic_kit::open_popover(
                    ui.ctx(),
                    root_id().with("analysis_popover"),
                    Rect::from_min_size(pos2(28.0, height - 56.0), Vec2::splat(40.0)),
                );
            }
            let slots = ShellSlots {
                page: Box::new(|ui| {
                    attic_kit::text(ui, attic_kit::TextStyle::TitleLarge, "Home");
                    attic_kit::secondary_text(
                        ui,
                        attic_kit::TextStyle::BodyMedium,
                        "A page on the shell",
                    );
                }),
                overlay: Box::new(|ui| {
                    let fill = attic_kit::scheme(ui).surface;
                    ui.painter()
                        .rect_filled(ui.ctx().viewport_rect(), 0.0, fill);
                    ui.add_space(attic_kit::space::title_strip() + 24.0);
                    attic_kit::text(ui, attic_kit::TextStyle::TitleLarge, "Overlay");
                }),
                overlay_open: flags.overlay_open,
                ..ShellSlots::empty()
            };
            show(ui, &model, &NoCovers, slots);
        });
        match result {
            Ok(path) => eprintln!("frame shot: {}", path.display()),
            Err(message) => eprintln!("no GPU for frame screenshots here: {message}"),
        }
    }

    #[test]
    fn screenshots() {
        shoot_frame("frame-1280", 1280.0, 800.0, false, SlotFlags::default());
        shoot_frame("frame-1280", 1280.0, 800.0, true, SlotFlags::default());
        shoot_frame("frame-960", 960.0, 640.0, false, SlotFlags::default());
        shoot_frame("frame-1600", 1600.0, 1000.0, false, SlotFlags::default());
        shoot_frame(
            "frame-analysis",
            1280.0,
            800.0,
            false,
            SlotFlags {
                analysis_popover: true,
                ..SlotFlags::default()
            },
        );
        shoot_frame(
            "frame-overlay",
            1280.0,
            800.0,
            false,
            SlotFlags {
                overlay_open: true,
                overlay_content: true,
                ..SlotFlags::default()
            },
        );
    }
}
