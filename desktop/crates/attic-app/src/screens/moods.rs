//! The Mood page and Moods and interests (desktop/DESIGN.md, Screens).

use egui::{Color32, Id, Pos2, Rect, Response, TextureId, Ui, UiBuilder, Vec2, vec2};

use attic_core::strings;
use attic_kit::Symbol;
use attic_kit::foundation::spacing::columns;
use attic_kit::{
    AppBarSurface, ButtonOpts, ButtonSize, ButtonVariant, ChipOpts, CoverShape, EmptyPicture,
    IconButtonOpts, IconButtonVariant, RowLead, ScrollOpts, SongRowOpts, TextStyle, ToggleOpts,
    button, detail_app_bar, empty_state, filter_chip, from_art, icon_button, large_title_page,
    list_group, loading_indicator, measure_text, mosaic, row_more_button, scheme, scroll_area,
    secondary_text, shapes, song_row, space, text_colored, text_max_lines, toggle_button,
};

use crate::model::moods::{InterestChoice, InterestsModel, MoodModel, MoodTile};
use crate::screens::Covers;
use crate::services::library::CoverKey;

// The collection frame's measures, from DESIGN.md's two-pane table and shared layout. Component
// local numbers live here because the kit has no collection-frame component yet.
const CARD_LEAD: f32 = 24.0;
const CARD_END_PAD: f32 = 16.0;
const CARD_PAD: f32 = 16.0;
const CARD_TOP: f32 = 8.0;
const CARD_BOTTOM: f32 = 8.0;
const TEXT_GAP: f32 = 16.0;
const META_GAP: f32 = 6.0;
const BUTTON_GAP: f32 = 8.0;
const LIST_LEAD: f32 = 8.0;
const LIST_END_PAD: f32 = 24.0;
const BUTTON_ROW: f32 = 56.0;
const MIN_COVER: f32 = 120.0;
const PLAY_ALONE_BELOW: f32 = 260.0;
const CHOICE_SIDE: f32 = 16.0;
const CHOICE_TOP: f32 = 28.0;
const CHOICE_BOTTOM: f32 = 12.0;
const FOOTER_H: f32 = 80.0;

/// What the Mood page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum MoodIntent {
    /// Play or pause today's mix.
    Play,
    /// Play the mix shuffled.
    Shuffle,
    /// Start mood radio from this mix.
    MoodRadio,
    /// Play the mix from one of its songs.
    PlaySong {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu, at the pointer when there is one.
    SongMenu {
        key: String,
        title: String,
        at: Option<Pos2>,
    },
    /// Leave the page.
    Back,
}

/// What Moods and interests reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum InterestsIntent {
    ToggleMood(String),
    ToggleGenre(String),
    ToggleLanguage(String),
    Save,
    /// Escape: leave without saving, as the back button does.
    Cancel,
    Back,
}

/// Purely visual state for Moods and interests, owned by the shell.
#[derive(Clone, Copy, Debug, Default)]
pub struct InterestsViewState {
    /// The list's scroll offset, for the bar's collapsed title.
    pub scroll_offset: f32,
}

#[derive(Default)]
struct MoodRects {
    play: Option<Rect>,
    shuffle: Option<Rect>,
    radio: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ChoiceKind {
    Mood,
    Genre,
    Language,
}

#[derive(Default)]
struct InterestsRects {
    chips: Vec<(ChoiceKind, String, Rect)>,
    save: Option<Rect>,
}

fn cover_textures(covers: &dyn Covers, keys: &[CoverKey], side: f32) -> Vec<TextureId> {
    keys.iter()
        .filter_map(|key| covers.texture(key, side))
        .take(4)
        .collect()
}

fn draw_in_rect(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add);
}

fn mood_card_geometry(ui: &Ui, model: &MoodModel) -> (f32, f32, f32, f32, bool) {
    let pane = ui.available_width();
    let start = if pane >= 1000.0 { 360.0 } else { 320.0 };
    let card_w = (start - CARD_LEAD - CARD_END_PAD).max(0.0);
    let inside = (card_w - 2.0 * CARD_PAD).max(0.0);
    let note_h = measure_text(ui, TextStyle::BodyMedium, &model.note, inside, 2).y;
    let meta_h = measure_text(ui, TextStyle::BodyMedium, &model.meta_line, inside, 2).y;
    let title_h = measure_text(ui, TextStyle::CollectionTitle, &model.name, inside, 2).y;
    let text_h = title_h + META_GAP + meta_h + META_GAP + note_h;
    let alone = inside < PLAY_ALONE_BELOW;
    let buttons_h = if alone {
        BUTTON_ROW + BUTTON_GAP + BUTTON_ROW
    } else {
        BUTTON_ROW
    };
    let rest = text_h + buttons_h + 2.0 * TEXT_GAP + 2.0 * CARD_PAD;
    let budget =
        ui.available_height() - CARD_TOP - CARD_BOTTOM - space::DOCK_CLEARANCE - space::PLAYER_BAR;
    let cover = (budget - rest).clamp(MIN_COVER, inside);
    (card_w, inside, cover, rest, alone)
}

fn mood_controls(
    ui: &mut Ui,
    model: &MoodModel,
    inside: f32,
    alone: bool,
    intents: &mut Vec<MoodIntent>,
    rects: &mut MoodRects,
) {
    let name = &model.name;
    let enabled = model.controls.enabled;
    let label = if model.controls.is_playing {
        strings::PAUSE
    } else {
        strings::PLAY
    };
    let glyph = if model.controls.is_playing {
        Symbol::Pause
    } else {
        Symbol::PlayArrow
    };
    let others = if alone {
        0.0
    } else {
        2.0 * BUTTON_ROW + 2.0 * BUTTON_GAP
    };
    let play_w = (inside - others).max(0.0);
    let cursor = ui.cursor().min;
    let play_rect = Rect::from_min_size(cursor, vec2(play_w, BUTTON_ROW));
    rects.play = Some(play_rect);
    draw_in_rect(ui, play_rect, |ui| {
        if button(
            ui,
            label,
            ButtonOpts {
                variant: ButtonVariant::Filled,
                size: ButtonSize::Medium,
                leading: Some(glyph),
                squared: model.controls.is_playing,
                enabled,
                fill_width: true,
                ..ButtonOpts::default()
            },
        )
        .clicked()
        {
            intents.push(MoodIntent::Play);
        }
    });

    let row_y = if alone {
        cursor.y + BUTTON_ROW + BUTTON_GAP
    } else {
        cursor.y
    };
    let shuffle_x = if alone {
        cursor.x
    } else {
        cursor.x + play_w + BUTTON_GAP
    };
    let shuffle_rect = Rect::from_min_size(Pos2::new(shuffle_x, row_y), Vec2::splat(BUTTON_ROW));
    rects.shuffle = Some(shuffle_rect);
    draw_in_rect(ui, shuffle_rect, |ui| {
        let description = strings::fmt(strings::COLLECTION_SHUFFLE_CD, &[name]);
        if toggle_button(
            ui,
            Symbol::Shuffle,
            model.controls.shuffle_on,
            &description,
            ToggleOpts {
                medium: true,
                tonal_when_off: true,
                enabled,
                ..ToggleOpts::default()
            },
        )
        .clicked()
        {
            intents.push(MoodIntent::Shuffle);
        }
    });

    let radio_rect = Rect::from_min_size(
        Pos2::new(shuffle_rect.max.x + BUTTON_GAP, row_y),
        Vec2::splat(BUTTON_ROW),
    );
    rects.radio = Some(radio_rect);
    draw_in_rect(ui, radio_rect, |ui| {
        if icon_button(
            ui,
            Symbol::Sensors,
            strings::MOOD_RADIO,
            IconButtonOpts {
                variant: IconButtonVariant::Tonal,
                medium: true,
                enabled,
                ..IconButtonOpts::default()
            },
        )
        .clicked()
        {
            intents.push(MoodIntent::MoodRadio);
        }
    });
    let bottom = row_y + BUTTON_ROW;
    ui.advance_cursor_after_rect(Rect::from_min_max(
        cursor,
        Pos2::new(cursor.x + inside, bottom),
    ));
}

struct CardLayout {
    cover: f32,
    inside: f32,
    alone: bool,
    rect: Rect,
}

fn draw_mood_card(
    ui: &mut Ui,
    model: &MoodModel,
    tile: &MoodTile,
    layout: &CardLayout,
    covers: &dyn Covers,
    intents: &mut Vec<MoodIntent>,
    rects: &mut MoodRects,
) {
    let CardLayout {
        cover,
        inside,
        alone,
        rect,
    } = *layout;
    let art = cover_textures(covers, &tile.mosaic_ids, cover);
    let seed = tile.cover.as_ref().and_then(|key| covers.seed(key));
    let mut paint = |ui: &mut Ui| {
        let colors = scheme(ui);
        let background = ui.painter().add(egui::Shape::Noop);
        let inside_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + CARD_PAD, rect.min.y + CARD_PAD),
            Pos2::new(rect.max.x - CARD_PAD, rect.max.y - CARD_PAD),
        );
        let mut body = ui.new_child(UiBuilder::new().max_rect(inside_rect));
        body.add_space(cover);
        draw_in_rect(
            &mut body,
            Rect::from_min_size(inside_rect.min, Vec2::splat(cover)),
            |ui| {
                mosaic(ui, &art, Some(cover), CoverShape::BySize);
            },
        );
        body.add_space(TEXT_GAP);
        body.horizontal(|ui| {
            attic_kit::narrowing_text(
                ui,
                &model.name,
                TextStyle::CollectionTitle,
                colors.on_surface,
                inside,
                2,
                &[],
            );
        });
        body.add_space(META_GAP);
        body.vertical(|ui| {
            ui.set_width(inside);
            secondary_text(ui, TextStyle::BodyMedium, &model.meta_line);
        });
        body.add_space(META_GAP);
        body.vertical(|ui| {
            ui.set_width(inside);
            text_max_lines(
                ui,
                TextStyle::BodyMedium,
                &model.note,
                colors.on_surface_variant,
                2,
            );
        });
        body.add_space(TEXT_GAP);
        mood_controls(&mut body, model, inside, alone, intents, rects);
        let bottom = (body.cursor().min.y + CARD_PAD).clamp(rect.min.y, rect.max.y);
        let actual = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, bottom));
        ui.painter().set(
            background,
            egui::epaint::RectShape::filled(
                actual,
                shapes::CornerRadii::same(shapes::EXTRA_EXTRA_LARGE).to_egui(),
                colors.surface_container,
            ),
        );
    };
    match seed {
        Some(seed) => from_art(ui, seed, paint),
        None => paint(ui),
    }
}

fn draw_gone(
    ui: &mut Ui,
    rect: Rect,
    gone: &crate::model::moods::MoodGone,
    intents: &mut Vec<MoodIntent>,
) {
    draw_in_rect(ui, rect, |ui| {
        ui.add_space(space::GROUP_SPACING * 10.0);
        empty_state(
            ui,
            &gone.title,
            Some(&gone.body),
            EmptyPicture::Symbol(Symbol::QueueMusic),
            Some(|ui: &mut Ui| {
                if button(
                    ui,
                    strings::BACK,
                    ButtonOpts {
                        variant: ButtonVariant::Tonal,
                        size: ButtonSize::Small,
                        leading: Some(Symbol::ArrowBack),
                        ..ButtonOpts::default()
                    },
                )
                .clicked()
                {
                    intents.push(MoodIntent::Back);
                }
            }),
        );
    });
}

fn draw_mood(
    ui: &mut Ui,
    model: &MoodModel,
    covers: &dyn Covers,
    intents: &mut Vec<MoodIntent>,
) -> MoodRects {
    let mut rects = MoodRects::default();
    let pane = ui.available_width();
    let height = ui.available_height();
    let origin = ui.cursor().min;
    let start = if pane >= 1000.0 { 360.0 } else { 320.0 };
    let list_x = origin.x + start + LIST_LEAD;
    let list_w = (origin.x + pane - LIST_END_PAD - list_x).max(0.0);
    let bar_rect = Rect::from_min_max(
        Pos2::new(list_x, origin.y),
        Pos2::new(list_x + list_w, origin.y + space::DETAIL_BAR),
    );
    draw_in_rect(ui, bar_rect, |ui| {
        if detail_app_bar(ui, "", AppBarSurface::Plain, true, |_| {}).back {
            intents.push(MoodIntent::Back);
        }
    });

    let content_rect = Rect::from_min_max(
        Pos2::new(list_x, bar_rect.max.y),
        Pos2::new(list_x + list_w, origin.y + height),
    );
    if model.loading {
        draw_in_rect(ui, content_rect, |ui| {
            ui.centered_and_justified(|ui| {
                loading_indicator(ui, false, 48.0);
            });
        });
        return rects;
    }
    if let Some(gone) = &model.gone {
        draw_gone(ui, content_rect, gone, intents);
        return rects;
    }
    let Some(tile) = &model.tile else {
        return rects;
    };

    let (card_w, inside, cover, _, alone) = mood_card_geometry(ui, model);
    let card_rect = Rect::from_min_size(
        Pos2::new(origin.x + CARD_LEAD, origin.y + CARD_TOP),
        vec2(card_w, (height - CARD_TOP - CARD_BOTTOM).max(0.0)),
    );
    let layout = CardLayout {
        cover,
        inside,
        alone,
        rect: card_rect,
    };
    draw_mood_card(ui, model, tile, &layout, covers, intents, &mut rects);

    draw_in_rect(ui, content_rect, |ui| {
        ui.add_space(BUTTON_GAP);
        let count = tile.tracks.len();
        let cols = columns(list_w, space::ROW_MIN, space::SHELF_GAP);
        let col_w = if cols > 1 {
            (list_w - (cols as f32 - 1.0) * space::SHELF_GAP) / cols as f32
        } else {
            list_w
        };
        let per_col = count.div_ceil(cols).max(1);
        scroll_area(
            ui,
            Id::NULL.with("attic::mood_songs"),
            ScrollOpts {
                bottom_inset: space::PLAYER_BAR,
            },
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = space::SHELF_GAP;
                    for column in 0..cols {
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            let first = column * per_col;
                            let last = (first + per_col).min(count);
                            if first >= last {
                                return;
                            }
                            list_group(ui, last - first, |ui, row| {
                                let index = first + row;
                                let track = &tile.tracks[index];
                                let current =
                                    model.current_key.as_deref() == Some(track.key.as_str());
                                let response = song_row(
                                    ui,
                                    &track.title,
                                    &track.artist,
                                    RowLead::Cover(
                                        covers.texture(&CoverKey::Track(track.key.clone()), 48.0),
                                    ),
                                    SongRowOpts {
                                        current,
                                        playing: current && model.is_playing,
                                        has_menu: true,
                                        ..SongRowOpts::default()
                                    },
                                    |ui| {
                                        row_more_button(ui, &track.title);
                                    },
                                );
                                if response.clicked() {
                                    intents.push(MoodIntent::PlaySong {
                                        keys: model.mix_keys.clone(),
                                        index,
                                        context: model.mix_context_name.clone(),
                                    });
                                } else if response.secondary_clicked() {
                                    intents.push(MoodIntent::SongMenu {
                                        key: track.key.clone(),
                                        title: track.title.clone(),
                                        at: response.menu_at,
                                    });
                                }
                            });
                        });
                    }
                });
            },
        );
    });
    rects
}

/// Draw the Mood page from its model and return what the user did.
pub fn show(ui: &mut Ui, model: &MoodModel, covers: &dyn Covers) -> Vec<MoodIntent> {
    let mut intents = Vec::new();
    draw_mood(ui, model, covers, &mut intents);
    intents
}

/// A mood tile for Home's Moods shelf: 200 × 108, with the mosaic at its end.
pub fn mood_tile(
    ui: &mut Ui,
    name: &str,
    description: &str,
    songs: usize,
    art: &[TextureId],
    seed: Option<Color32>,
) -> Response {
    const W: f32 = 200.0;
    const H: f32 = 108.0;
    const MOSAIC: f32 = 56.0;
    let (rect, response) = ui.allocate_exact_size(vec2(W, H), egui::Sense::click());
    let paint = |ui: &mut Ui| {
        let colors = scheme(ui);
        ui.painter().rect_filled(
            rect,
            shapes::CornerRadii::same(shapes::LARGE_INCREASED).to_egui(),
            colors.secondary_container,
        );
        let inside = Rect::from_min_max(
            Pos2::new(rect.min.x + shapes::LARGE_INCREASED, rect.min.y + 12.0),
            Pos2::new(rect.max.x - 12.0, rect.max.y - 12.0),
        );
        let text_w = inside.width() - MOSAIC - 8.0;
        let mut left = ui.new_child(UiBuilder::new().max_rect(inside));
        left.vertical(|ui| {
            ui.set_width(text_w);
            attic_kit::narrowing_text(
                ui,
                name,
                TextStyle::TitleMediumEmphasized,
                colors.on_secondary_container,
                text_w,
                1,
                &[],
            );
            let count = strings::fmt(strings::song_count(songs as i64), &[&songs]);
            text_colored(
                ui,
                TextStyle::LabelMedium,
                count,
                colors.on_secondary_container,
            );
            ui.add_space(8.0);
            text_colored(
                ui,
                TextStyle::BodySmall,
                description,
                colors.on_secondary_container,
            );
        });
        let mosaic_rect = Rect::from_min_size(
            Pos2::new(inside.max.x - MOSAIC, rect.min.y + 12.0),
            Vec2::splat(MOSAIC),
        );
        draw_in_rect(ui, mosaic_rect, |ui| {
            mosaic(ui, art, Some(MOSAIC), CoverShape::BySize);
        });
    };
    match seed {
        Some(seed) => from_art(ui, seed, paint),
        None => paint(ui),
    }
    response
}

/// What the Moods card's two buttons did.
#[derive(Clone, Debug)]
pub struct MoodPicksResponse {
    /// The card's own response.
    pub response: Response,
    /// "Choose" was pressed: open Moods and interests.
    pub choose: bool,
    /// "Not now" was pressed: hide the card for good.
    pub dismiss: bool,
}

/// The Moods shelf's prompt card, at most 720 wide, asking for picks.
pub fn mood_picks_card(ui: &mut Ui) -> MoodPicksResponse {
    let colors = scheme(ui);
    let width = ui.available_width().min(space::READABLE);
    let text_w = (width - 40.0).max(0.0);
    let title_h = measure_text(
        ui,
        TextStyle::TitleLarge,
        strings::HOME_MOODS_PROMPT_TITLE,
        text_w,
        1,
    )
    .y;
    let body_h = measure_text(
        ui,
        TextStyle::BodyLarge,
        strings::HOME_MOODS_PROMPT_BODY,
        text_w,
        2,
    )
    .y;
    let height = 20.0 + title_h + 4.0 + body_h + 16.0 + 40.0 + 16.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        shapes::CornerRadii::same(shapes::EXTRA_LARGE).to_egui(),
        colors.surface_container_high,
    );
    let mut choose = false;
    let mut dismiss = false;
    let mut body = ui.new_child(UiBuilder::new().max_rect(rect.shrink(20.0)));
    body.vertical(|ui| {
        text_colored(
            ui,
            TextStyle::TitleLarge,
            strings::HOME_MOODS_PROMPT_TITLE,
            colors.on_surface,
        );
        ui.add_space(4.0);
        text_max_lines(
            ui,
            TextStyle::BodyLarge,
            strings::HOME_MOODS_PROMPT_BODY,
            colors.on_surface_variant,
            2,
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::CHIP_GAP;
            choose = button(ui, strings::HOME_MOODS_PROMPT_CHOOSE, ButtonOpts::default()).clicked();
            dismiss = button(
                ui,
                strings::HOME_MOODS_PROMPT_DISMISS,
                ButtonOpts {
                    variant: ButtonVariant::Text,
                    ..ButtonOpts::default()
                },
            )
            .clicked();
        });
    });
    MoodPicksResponse {
        response,
        choose,
        dismiss,
    }
}

fn choice_group(
    ui: &mut Ui,
    label: &str,
    choices: &[InterestChoice],
    kind: ChoiceKind,
    empty: Option<&str>,
    intents: &mut Vec<InterestsIntent>,
    rects: &mut InterestsRects,
) {
    ui.add_space(CHOICE_TOP);
    ui.horizontal(|ui| {
        ui.add_space(32.0);
        text_colored(ui, TextStyle::ButtonMedium, label, scheme(ui).primary);
    });
    ui.add_space(CHOICE_BOTTOM);
    if choices.is_empty() {
        if let Some(empty) = empty {
            ui.horizontal(|ui| {
                ui.add_space(CHOICE_SIDE * 2.0);
                secondary_text(ui, TextStyle::BodyMedium, empty);
            });
        }
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(space::CHIP_GAP, 0.0);
        ui.add_space(CHOICE_SIDE);
        for choice in choices {
            let response = filter_chip(ui, &choice.label, choice.selected, ChipOpts::default());
            rects.chips.push((kind, choice.id.clone(), response.rect));
            let intent = match kind {
                ChoiceKind::Mood => InterestsIntent::ToggleMood(choice.id.clone()),
                ChoiceKind::Genre => InterestsIntent::ToggleGenre(choice.id.clone()),
                ChoiceKind::Language => InterestsIntent::ToggleLanguage(choice.id.clone()),
            };
            if response.clicked() {
                intents.push(intent);
            }
        }
    });
}

fn draw_interests(
    ui: &mut Ui,
    model: &InterestsModel,
    state: &mut InterestsViewState,
    intents: &mut Vec<InterestsIntent>,
    rects: &mut InterestsRects,
) {
    let width = ui.available_width();
    let column = width.min(space::READABLE);
    let inset = ((width - column) * 0.5).max(0.0);
    let bar = large_title_page(
        ui,
        strings::INTERESTS_TITLE,
        state.scroll_offset,
        true,
        |ui| {
            let viewport = (ui.available_height() - FOOTER_H).max(0.0);
            let area = Rect::from_min_size(ui.cursor().min, vec2(width, viewport));
            ui.allocate_space(vec2(width, viewport));
            let mut scroller = ui.new_child(UiBuilder::new().max_rect(area));
            let output = scroll_area(
                &mut scroller,
                Id::NULL.with("attic::interests_list"),
                ScrollOpts {
                    bottom_inset: space::PLAYER_BAR,
                },
                |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(inset);
                        ui.vertical(|ui| {
                            ui.set_width(column);
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add_space(CHOICE_SIDE);
                                attic_kit::text(
                                    ui,
                                    TextStyle::DisplaySmallEmphasized,
                                    strings::INTERESTS_TITLE,
                                );
                            });
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.add_space(CHOICE_SIDE);
                                ui.vertical(|ui| {
                                    ui.set_width(column - 2.0 * CHOICE_SIDE);
                                    text_max_lines(
                                        ui,
                                        TextStyle::BodyLarge,
                                        &model.intro,
                                        scheme(ui).on_surface_variant,
                                        2,
                                    );
                                });
                            });
                            choice_group(
                                ui,
                                strings::INTERESTS_MOODS,
                                &model.moods,
                                ChoiceKind::Mood,
                                None,
                                intents,
                                rects,
                            );
                            choice_group(
                                ui,
                                strings::INTERESTS_GENRES,
                                &model.genres,
                                ChoiceKind::Genre,
                                Some(&model.genres_empty),
                                intents,
                                rects,
                            );
                            choice_group(
                                ui,
                                strings::INTERESTS_LANGUAGES,
                                &model.languages,
                                ChoiceKind::Language,
                                None,
                                intents,
                                rects,
                            );
                            ui.add_space(space::DOCK_CLEARANCE);
                        });
                    });
                },
            );
            state.scroll_offset = output.offset;

            ui.add_space(BUTTON_GAP);
            ui.horizontal(|ui| {
                ui.add_space(inset + CHOICE_SIDE);
                let save_rect = Rect::from_min_size(
                    ui.cursor().min,
                    vec2(column - 2.0 * CHOICE_SIDE, FOOTER_H - 2.0 * BUTTON_GAP),
                );
                rects.save = Some(save_rect);
                draw_in_rect(ui, save_rect, |ui| {
                    if button(
                        ui,
                        strings::INTERESTS_SAVE,
                        ButtonOpts {
                            variant: ButtonVariant::Filled,
                            size: ButtonSize::Medium,
                            fill_width: true,
                            ..ButtonOpts::default()
                        },
                    )
                    .clicked()
                    {
                        intents.push(InterestsIntent::Save);
                    }
                });
            });
            ui.add_space(CHOICE_SIDE);
        },
    );
    if bar.back {
        intents.push(InterestsIntent::Back);
    }
    ui.input(|input| {
        if input.key_pressed(egui::Key::Escape) {
            intents.push(InterestsIntent::Cancel);
        }
        if input.key_pressed(egui::Key::Enter) && (input.modifiers.command || input.modifiers.ctrl)
        {
            intents.push(InterestsIntent::Save);
        }
    });
}

/// Draw Moods and interests from its model and return what the user did.
pub fn show_interests(
    ui: &mut Ui,
    model: &InterestsModel,
    state: &mut InterestsViewState,
) -> Vec<InterestsIntent> {
    let mut intents = Vec::new();
    let mut rects = InterestsRects::default();
    draw_interests(ui, model, state, &mut intents, &mut rects);
    intents
}

/// Build a mood page model with invented songs, for tests and screenshots.
#[cfg(test)]
fn test_mood_model() -> MoodModel {
    use attic_core::Track;

    use crate::model::moods::{
        MoodControlsState, mood_context_name, mood_description, mood_name, mood_radio_context_name,
    };

    let tracks: Vec<Track> = (0..12)
        .map(|index| Track {
            key: format!("Music/Mixes/Song {index}.mp3"),
            media_id: index,
            title: format!("Daylight Radio {index}"),
            artist: "Nia Walker".to_string(),
            artist_keys: vec!["nia walker".to_string()],
            album: Some("Invented Album".to_string()),
            album_key: Some("invented album".to_string()),
            folder: Some("Music".to_string()),
            track_number: Some(index as i32 + 1),
            duration_ms: 210_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: Default::default(),
        })
        .collect();
    let name = mood_name(attic_radio::mood_mixes::Mood::Chill);
    let tile = MoodTile {
        mood: attic_radio::mood_mixes::Mood::Chill,
        name: name.clone(),
        description: mood_description(attic_radio::mood_mixes::Mood::Chill),
        cover: Some(CoverKey::Track(tracks[0].key.clone())),
        mosaic_ids: Vec::new(),
        context_name: mood_context_name(&name),
        tracks,
    };
    MoodModel {
        mood: Some(attic_radio::mood_mixes::Mood::Chill),
        name: name.clone(),
        description: tile.description.clone(),
        tile: Some(tile),
        loading: false,
        controls: MoodControlsState {
            context_name: mood_context_name(&name),
            enabled: true,
            shuffle_on: false,
            is_playing: false,
        },
        current_key: None,
        is_playing: false,
        mix_keys: Vec::new(),
        meta_line: "Mood mix · 12 songs, 42 min".to_string(),
        note: strings::MOOD_NOTE.to_string(),
        mix_context_name: mood_context_name(&name),
        radio_context_name: mood_radio_context_name(&name),
        gone: None,
    }
}

#[cfg(test)]
fn test_interests_model() -> InterestsModel {
    use attic_core::backup::Interests;
    use attic_core::genres::Genre;

    use crate::model::moods::build_interests;

    let saved = Interests {
        moods: vec!["chill".to_string()],
        genres: Vec::new(),
        languages: Vec::new(),
        updated_at: 123,
    };
    let genres = vec![
        Genre {
            key: "pop".to_string(),
            name: "Pop".to_string(),
            tracks: Vec::new(),
            albums: Vec::new(),
        },
        Genre {
            key: "jazz".to_string(),
            name: "Jazz".to_string(),
            tracks: Vec::new(),
            albums: Vec::new(),
        },
    ];
    build_interests(&saved, &saved, Some(&genres), None)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::screens::{NoCovers, shots};

    fn ctx() -> egui::Context {
        let context = egui::Context::default();
        attic_kit::theme::install(&context);
        context
    }

    fn frame(
        context: &egui::Context,
        events: Vec<egui::Event>,
        size: Vec2,
        add: impl FnOnce(&mut Ui),
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let mut add = Some(add);
        context
            .run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    if let Some(add) = add.take() {
                        add(ui);
                    }
                });
            })
            .drop_without_applying_deltas();
    }

    fn clicks(pos: Pos2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn release(pos: Pos2) -> Vec<egui::Event> {
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]
    }

    #[test]
    fn mood_page_draws_and_reports_play_and_mood_radio() {
        let context = ctx();
        let mut model = test_mood_model();
        let rects = Arc::new(Mutex::new(MoodRects::default()));
        let first = rects.clone();
        let probe_model = model.clone();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), move |ui| {
            let mut intents = Vec::new();
            *first.lock().unwrap() = draw_mood(ui, &probe_model, &NoCovers, &mut intents);
            assert!(intents.is_empty(), "the first frame is only laid out");
        });

        let play = rects.lock().unwrap().play.unwrap().center();
        let play_intents = Arc::new(Mutex::new(Vec::new()));
        for events in [clicks(play), release(play)] {
            let seen = play_intents.clone();
            let frame_model = model.clone();
            frame(&context, events, vec2(1280.0, 800.0), move |ui| {
                let mut intents = Vec::new();
                let _ = draw_mood(ui, &frame_model, &NoCovers, &mut intents);
                *seen.lock().unwrap() = intents;
            });
        }
        assert!(play_intents.lock().unwrap().contains(&MoodIntent::Play));

        let radio = rects.lock().unwrap().radio.unwrap().center();
        let radio_intents = Arc::new(Mutex::new(Vec::new()));
        for events in [clicks(radio), release(radio)] {
            let seen = radio_intents.clone();
            let frame_model = model.clone();
            frame(&context, events, vec2(1280.0, 800.0), move |ui| {
                let mut intents = Vec::new();
                let _ = draw_mood(ui, &frame_model, &NoCovers, &mut intents);
                *seen.lock().unwrap() = intents;
            });
        }
        assert!(
            radio_intents
                .lock()
                .unwrap()
                .contains(&MoodIntent::MoodRadio)
        );

        model.loading = true;
        let loading_model = model.clone();
        frame(&context, Vec::new(), vec2(960.0, 640.0), move |ui| {
            let _ = show(ui, &loading_model, &NoCovers);
        });
        model.loading = false;
        model.tile = None;
        model.gone = Some(crate::model::moods::MoodGone {
            title: strings::MOOD_GONE.to_string(),
            body: strings::DESKTOP_MOOD_GONE_BODY.to_string(),
        });
        let gone_model = model.clone();
        frame(&context, Vec::new(), vec2(960.0, 640.0), move |ui| {
            let _ = show(ui, &gone_model, &NoCovers);
        });
    }

    #[test]
    fn interests_toggle_a_chip_and_report_save() {
        let context = ctx();
        let model = test_interests_model();
        let rects = Arc::new(Mutex::new(InterestsRects::default()));
        let first = rects.clone();
        let probe_model = model.clone();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), move |ui| {
            let mut intents = Vec::new();
            let mut state = InterestsViewState::default();
            draw_interests(
                ui,
                &probe_model,
                &mut state,
                &mut intents,
                &mut first.lock().unwrap(),
            );
        });

        let (kind, id, chip) = rects
            .lock()
            .unwrap()
            .chips
            .first()
            .map(|(kind, id, rect)| (*kind, id.clone(), *rect))
            .expect("a mood chip");
        let toggled = Arc::new(Mutex::new(Vec::new()));
        for events in [clicks(chip.center()), release(chip.center())] {
            let seen = toggled.clone();
            let frame_model = model.clone();
            frame(&context, events, vec2(1280.0, 800.0), move |ui| {
                let mut intents = Vec::new();
                let mut state = InterestsViewState::default();
                draw_interests(
                    ui,
                    &frame_model,
                    &mut state,
                    &mut intents,
                    &mut InterestsRects::default(),
                );
                *seen.lock().unwrap() = intents;
            });
        }
        let seen = toggled.lock().unwrap();
        match kind {
            ChoiceKind::Mood => assert!(seen.contains(&InterestsIntent::ToggleMood(id))),
            ChoiceKind::Genre => assert!(seen.contains(&InterestsIntent::ToggleGenre(id))),
            ChoiceKind::Language => assert!(seen.contains(&InterestsIntent::ToggleLanguage(id))),
        }
        drop(seen);

        let save = rects.lock().unwrap().save.unwrap().center();
        let saved = Arc::new(Mutex::new(Vec::new()));
        for events in [clicks(save), release(save)] {
            let seen = saved.clone();
            let frame_model = model.clone();
            frame(&context, events, vec2(1280.0, 800.0), move |ui| {
                let mut intents = Vec::new();
                let mut state = InterestsViewState::default();
                draw_interests(
                    ui,
                    &frame_model,
                    &mut state,
                    &mut intents,
                    &mut InterestsRects::default(),
                );
                *seen.lock().unwrap() = intents;
            });
        }
        assert!(saved.lock().unwrap().contains(&InterestsIntent::Save));

        let escape = Arc::new(Mutex::new(Vec::new()));
        let seen = escape.clone();
        let escape_model = model.clone();
        frame(
            &context,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            vec2(1280.0, 800.0),
            move |ui| {
                let mut state = InterestsViewState::default();
                *seen.lock().unwrap() = show_interests(ui, &escape_model, &mut state);
            },
        );
        assert!(escape.lock().unwrap().contains(&InterestsIntent::Cancel));
    }

    #[test]
    fn shelf_components_draw_without_a_cover() {
        let context = ctx();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), |ui| {
            let response = mood_tile(ui, "Chill", "Slow and easy", 25, &[], None);
            assert!(response.rect.width() > 0.0 && response.rect.height() > 0.0);
            let card = mood_picks_card(ui);
            assert!(card.response.rect.width() > 0.0 && card.response.rect.height() > 0.0);
        });
    }

    #[test]
    fn screenshots_of_both_pages() {
        let mood = test_mood_model();
        let interests = test_interests_model();
        let shots_to_take = [
            (1280.0, 800.0, false, "mood", true),
            (1280.0, 800.0, true, "mood", true),
            (1280.0, 800.0, false, "moods-and-interests", false),
            (960.0, 640.0, false, "mood-960", true),
            (960.0, 640.0, false, "moods-and-interests-960", false),
        ];
        for (width, height, dark, name, mood_page) in shots_to_take {
            let result = shots::shoot(name, width, height, dark, |ui| {
                if mood_page {
                    let _ = show(ui, &mood, &NoCovers);
                } else {
                    let mut state = InterestsViewState::default();
                    let _ = show_interests(ui, &interests, &mut state);
                }
            });
            match result {
                Ok(path) => assert!(path.exists(), "{path:?}"),
                Err(message) => eprintln!("no GPU for screenshots here: {message}"),
            }
        }
    }
}
