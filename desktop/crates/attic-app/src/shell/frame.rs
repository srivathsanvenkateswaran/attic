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

use crate::model::shell::{AnalysisGlyph, AnalysisIndicator, ShellModel};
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

fn title_strip_height() -> f32 {
    if cfg!(target_os = "macos") {
        attic_kit::space::TITLE_STRIP
    } else {
        0.0
    }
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
    let window = ctx.viewport_rect();
    let strip = title_strip_height();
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
                |ui| draw_player_bar(ui, model, covers, &mut intents),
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

    draw_analysis_popover(&ctx, model, &analysis_id, &mut intents);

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

    keyboard(&ctx, model, overlay_open, dialog_open, &mut intents);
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
    let selected = model
        .rail
        .iter()
        .position(|item| item.destination == model.destination)
        .unwrap_or(0);

    if let Some(index) = attic_kit::navigation_rail(ui, &items, selected, |ui| {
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
    let text = match card.tooltip_detail.as_deref() {
        Some(detail) => format!("{}\n{}", card.tooltip, detail),
        None => card.tooltip.clone(),
    };
    attic_kit::tooltip(&response, &text, None);
}

/// The pop-over is 320 wide and hugs its content. All four cards carry the privacy paragraph and
/// three carry a button; 240 leaves room for a wrapped paragraph at 288 wide.
const ANALYSIS_POPOVER_H: f32 = 240.0;

fn draw_analysis_popover(
    ctx: &Context,
    model: &ShellModel,
    id: &Id,
    intents: &mut Vec<ShellIntent>,
) {
    if !attic_kit::is_popover_open(ctx, *id) {
        return;
    }
    let (AnalysisIndicator::Running(card)
    | AnalysisIndicator::Paused(card)
    | AnalysisIndicator::Waiting(card)
    | AnalysisIndicator::Done(card)) = &model.analysis
    else {
        attic_kit::close_popover(ctx);
        return;
    };
    let window = ctx.viewport_rect();
    let height = ANALYSIS_POPOVER_H;
    let size = vec2(320.0, height);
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
        attic_kit::close_popover(ctx);
        return;
    }
    let state = model.analysis.clone();
    Area::new(id.with("area"))
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(rect.min)
        .default_size(size)
        .show(ctx, |ui| {
            let colors = attic_kit::scheme(ui);
            let corners = egui::CornerRadius::same(16);
            attic_kit::paint_elevation(ui.painter(), rect, corners, attic_kit::Elevation::Level2);
            ui.painter()
                .rect_filled(rect, corners, colors.surface_container);
            ui.add_space(16.0);
            ui.allocate_ui(vec2(288.0, height - 32.0), |ui| {
                ui.set_clip_rect(rect.shrink(16.0));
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
                if let Some(label) = card.button {
                    ui.add_space(16.0);
                    let opts = ButtonOpts {
                        variant: ButtonVariant::Tonal,
                        size: ButtonSize::Small,
                        ..ButtonOpts::default()
                    };
                    if attic_kit::button(ui, label, opts).clicked() {
                        match state {
                            AnalysisIndicator::Running(_) => {
                                intents.push(ShellIntent::AnalysisPause);
                            }
                            AnalysisIndicator::Paused(_) => {
                                intents.push(ShellIntent::AnalysisResume);
                            }
                            AnalysisIndicator::Waiting(_) => {
                                intents.push(ShellIntent::AnalyseOnBattery);
                            }
                            AnalysisIndicator::Done(_) | AnalysisIndicator::Hidden => {}
                        }
                    }
                }
            });
        });
}

fn draw_player_bar(
    ui: &mut Ui,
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
        attic_kit::player_bar(ui, ui.available_width(), track, &labels)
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
    intents: &mut Vec<ShellIntent>,
) {
    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    if escape {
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
        if m.command_only() && !focused {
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
