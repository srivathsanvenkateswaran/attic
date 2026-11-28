//! The Recap detail page. It draws [`RecapModel`] with attic-kit and returns what the user did.

use attic_kit::foundation::spacing::readable_inset;
use attic_kit::shapes::{COOKIE, CornerRadii, rounded_rect_outline};
use attic_kit::{
    AppBarSurface, ButtonOpts, EmptyPicture, HorizontalScrollOpts, PlayLabels, PlaySize,
    RecapStyle, RowLead, ScrollOpts, SegOpts, SongRowOpts, Symbol, TextStyle,
    connected_button_group, detail_app_bar, empty_state, horizontal_scroll_area, loading_indicator,
    measure_text, play_button_with_labels, row_count, scheme, scroll_area, section_header,
    song_row, space, text_job,
};
use attic_radio::recap::RecapPeriod;
use egui::{Align, Color32, Pos2, Rect, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};

use super::cards::{draw_card, draw_dial, fit_text};
use crate::model::recap::{RecapLoadState, RecapModel, RecapStatLabels, build_card};
use crate::screens::Covers as ScreenCovers;

/// What a person did on the Recap page.
#[derive(Debug, Clone, PartialEq)]
pub enum RecapIntent {
    /// The detail bar's back button.
    Back,
    /// A different period was picked.
    ChangePeriod(RecapPeriod),
    /// Open the story at this card.
    OpenStory(usize),
    /// Play or pause the period's top songs.
    PlayTopSongs,
    /// Play the top songs from this row.
    PlayTopSong(usize),
    /// Show the track menu at this point.
    SongMenu { key: String, at: Pos2 },
    /// Open this artist.
    OpenArtist(String),
}

/// Group digits as Android's integer formatter does in English.
fn grouped(value: i64) -> String {
    let digits = value.to_string();
    let (negative, rest) = digits
        .strip_prefix('-')
        .map_or((false, digits.as_str()), |rest| (true, rest));
    let mut out = String::with_capacity(rest.len() + rest.len() / 3 + usize::from(negative));
    if negative {
        out.push('-');
    }
    for (at, ch) in rest.chars().enumerate() {
        if at > 0 && (rest.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Mix two roles from the scheme, as Android's sRGB `lerp` does.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t.clamp(0.0, 1.0))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        255,
    )
}

/// Text at an exact rect, through the kit's job and font.
///
/// The galley is painted at the rect's start edge. `ui.put` would centre the label in a
/// centred-and-justified child layout and advance the page's cursor.
fn put(
    ui: &mut Ui,
    rect: Rect,
    style: TextStyle,
    text: &str,
    color: egui::Color32,
    lines: usize,
    center: bool,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let job = text_job(style, text, color, rect.width(), lines, Align::LEFT);
    let galley = ui.painter().layout_job(job);
    let y = if center {
        rect.center().y - galley.rect.height() * 0.5
    } else {
        rect.min.y
    };
    ui.painter().galley(pos2(rect.min.x, y), galley, color);
}

/// Text centred in its rect, for figures in stat cells.
fn put_centered(
    ui: &mut Ui,
    rect: Rect,
    style: TextStyle,
    text: &str,
    color: egui::Color32,
    lines: usize,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let job = text_job(style, text, color, rect.width(), lines, Align::LEFT);
    let galley = ui.painter().layout_job(job);
    let at = pos2(
        rect.center().x - galley.rect.width() * 0.5,
        rect.center().y - galley.rect.height() * 0.5,
    );
    ui.painter().galley(at, galley, color);
}

/// The column's left edge and width in a content area.
pub(crate) fn column(width: f32) -> (f32, f32) {
    let inset = readable_inset(width);
    (inset, (width - 2.0 * inset).max(0.0))
}

/// Draws a card block on the column, inset by the same 16 points the kit's headers and rows use.
fn inset_block(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.add_space(space::COMPONENT_MARGIN);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_width((width - 2.0 * space::COMPONENT_MARGIN).max(0.0));
            add(ui);
        });
    });
}

/// Draw the Recap page into the content area.
pub fn show(ui: &mut Ui, model: &RecapModel, covers: &dyn ScreenCovers) -> Vec<RecapIntent> {
    let mut intents = Vec::new();
    let full = ui.available_rect_before_wrap();
    if full.width() <= 0.0 {
        return intents;
    }
    let (inset, width) = column(full.width());
    let scroll = scroll_area(
        ui,
        ui.scope_id().with("attic_recap_page"),
        ScrollOpts::default(),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add_space(inset);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.set_width(width);
                    content(ui, model, covers, &mut intents);
                });
            });
        },
    );

    // The bar is drawn last so it sits over the scrolling list.
    let bar_rect = Rect::from_min_size(full.min, vec2(full.width(), space::DETAIL_BAR));
    let mut bar = ui.new_child(UiBuilder::new().max_rect(bar_rect));
    bar.spacing_mut().item_spacing = Vec2::ZERO;
    let scrolled = scroll.offset > 48.0;
    let bar_response = detail_app_bar(
        &mut bar,
        if scrolled { &model.title } else { "" },
        if scrolled {
            AppBarSurface::Scrolled
        } else {
            AppBarSurface::Plain
        },
        true,
        |_| {},
    );
    if bar_response.back {
        intents.push(RecapIntent::Back);
    }
    intents
}

fn content(
    ui: &mut Ui,
    model: &RecapModel,
    covers: &dyn ScreenCovers,
    intents: &mut Vec<RecapIntent>,
) {
    let width = ui.available_width().max(0.0);
    ui.add_space(space::DETAIL_BAR);

    let title = ui.allocate_exact_size(vec2(width, 44.0), Sense::hover()).0;
    put(
        ui,
        Rect::from_min_size(
            pos2(title.min.x + 16.0, title.min.y),
            vec2(width - 32.0, title.height()),
        ),
        TextStyle::RootTitle,
        &model.title,
        scheme(ui).on_surface,
        1,
        true,
    );
    ui.add_space(10.0);

    let labels: Vec<&str> = model
        .periods
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    let selected = model
        .periods
        .iter()
        .position(|option| option.selected)
        .unwrap_or(0);
    if let Some(index) = connected_button_group(
        ui,
        &labels,
        selected,
        SegOpts {
            label_width: 86,
            selected_weight: 1.3,
            ..Default::default()
        },
    ) && let Some(option) = model.periods.get(index)
    {
        intents.push(RecapIntent::ChangePeriod(option.period));
    }

    match model.state {
        RecapLoadState::Loading => {
            ui.add_space(12.0);
            let box_ = ui.allocate_exact_size(vec2(width, 300.0), Sense::hover()).0;
            let loader = Rect::from_center_size(box_.center(), vec2(48.0, 48.0));
            ui.scope_builder(UiBuilder::new().max_rect(loader), |ui| {
                loading_indicator(ui, false, 48.0);
            });
        }
        RecapLoadState::Empty => {
            empty_state(
                ui,
                &model.empty_title,
                Some(&model.empty_body),
                EmptyPicture::Symbol(Symbol::CalendarMonth),
                None::<fn(&mut Ui)>,
            );
        }
        RecapLoadState::Loaded => loaded(ui, model, covers, intents, width),
    }
    ui.add_space(space::DOCK_CLEARANCE);
}

fn loaded(
    ui: &mut Ui,
    model: &RecapModel,
    covers: &dyn ScreenCovers,
    intents: &mut Vec<RecapIntent>,
    width: f32,
) {
    let Some(data) = &model.data else { return };
    inset_block(ui, width, |ui| hero(ui, model, covers, intents, width));
    inset_block(ui, width, |ui| stats(ui, data, &model.stats, width));
    cards(ui, model, covers, intents, width);
    if !model.top_songs.is_empty() {
        let playing = model.top_songs_playing;
        let labels = PlayLabels {
            play: attic_core::strings::PLAY,
            pause: attic_core::strings::PAUSE,
        };
        section_header(
            ui,
            &model.top_songs_label,
            None,
            Some(|ui: &mut Ui| {
                if play_button_with_labels(ui, playing, PlaySize::Large, false, None, true, &labels)
                    .clicked()
                {
                    intents.push(RecapIntent::PlayTopSongs);
                }
            }),
        );
        let rows = model.top_songs.len();
        attic_kit::list_group(ui, rows, |ui, index| {
            let row = &model.top_songs[index];
            let art = covers.texture(&row.cover, 48.0);
            let response = song_row(
                ui,
                &row.title,
                &row.artist,
                RowLead::RankedCover(index as u32 + 1, art),
                SongRowOpts {
                    current: row.current,
                    playing: row.current && model.playing,
                    has_menu: true,
                    ..Default::default()
                },
                |ui| {
                    row_count(ui, &row.plays_label);
                },
            );
            if response.clicked() {
                intents.push(RecapIntent::PlayTopSong(index));
            }
            if response.secondary_clicked()
                && let Some(at) = response.menu_at
            {
                intents.push(RecapIntent::SongMenu {
                    key: row.key.clone(),
                    at,
                });
            }
        });
    }
    if !model.top_artists.is_empty() {
        section_header(ui, &model.top_artists_label, None, None::<fn(&mut Ui)>);
        attic_kit::list_group(ui, model.top_artists.len(), |ui, index| {
            let row = &model.top_artists[index];
            let art = row.cover.as_ref().and_then(|key| covers.texture(key, 48.0));
            let response = song_row(
                ui,
                &row.name,
                "",
                RowLead::RankedArtist(index as u32 + 1, art),
                SongRowOpts::default(),
                |ui| {
                    row_count(ui, &row.minutes_label);
                },
            );
            if response.clicked() {
                intents.push(RecapIntent::OpenArtist(row.key.clone()));
            }
        });
    }
    if !model.languages.is_empty() {
        section_header(ui, &model.languages_label, None, None::<fn(&mut Ui)>);
        inset_block(ui, width, |ui| languages(ui, model, width));
    }
    section_header(ui, &model.when_you_listen_label, None, None::<fn(&mut Ui)>);
    inset_block(ui, width, |ui| when(ui, model, width));
    if let Some(footnote) = &data.footnote {
        ui.add_space(20.0);
        let side = 2.0 * space::COMPONENT_MARGIN;
        let rect = ui
            .allocate_exact_size(vec2(width - 2.0 * side, 20.0), Sense::hover())
            .0;
        put_centered(
            ui,
            Rect::from_min_size(rect.min + vec2(side, 0.0), rect.size()),
            TextStyle::BodySmall,
            footnote,
            scheme(ui).on_surface_variant,
            2,
        );
        ui.add_space(12.0);
    }
}

fn hero(
    ui: &mut Ui,
    model: &RecapModel,
    covers: &dyn ScreenCovers,
    intents: &mut Vec<RecapIntent>,
    width: f32,
) {
    let inner = width - 32.0;
    let headline_style = TextStyle::HeadlineLargeEmphasized;
    let headline_h = measure_text(ui, headline_style, &model.headline, inner - 48.0, 2).y;
    let body_h = measure_text(
        ui,
        TextStyle::BodyMedium,
        &model.banner_body,
        inner - 48.0 - 134.0,
        2,
    )
    .y;
    let row_h = (body_h + 20.0 + 56.0).max(127.0);
    let height = 24.0 + headline_h + 12.0 + row_h + 24.0;
    let (rect, response) = ui.allocate_exact_size(vec2(inner, height), Sense::click());
    let colors = scheme(ui);
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(28.0).to_egui(),
        colors.primary_container,
    );
    put(
        ui,
        Rect::from_min_size(
            pos2(rect.min.x + 24.0, rect.min.y + 24.0),
            vec2(inner - 48.0, headline_h),
        ),
        headline_style,
        &model.headline,
        colors.on_primary_container,
        2,
        false,
    );
    let row_y = rect.min.y + 24.0 + headline_h + 12.0;
    put(
        ui,
        Rect::from_min_size(
            pos2(rect.min.x + 24.0, row_y),
            vec2(inner - 48.0 - 134.0, body_h),
        ),
        TextStyle::BodyMedium,
        &model.banner_body,
        colors.on_primary_container,
        2,
        false,
    );
    let button_rect = Rect::from_min_size(
        pos2(rect.min.x + 24.0, row_y + body_h + 20.0),
        vec2(150.0, 56.0),
    );
    let mut button_ui = ui.new_child(UiBuilder::new().max_rect(button_rect));
    button_ui.spacing_mut().item_spacing = Vec2::ZERO;
    if attic_kit::button(
        &mut button_ui,
        &model.play_label,
        ButtonOpts {
            size: attic_kit::ButtonSize::Medium,
            leading: Some(Symbol::PlayArrow),
            ..Default::default()
        },
    )
    .clicked()
    {
        intents.push(RecapIntent::OpenStory(0));
    }
    deck(ui, pos2(rect.max.x - 24.0 - 133.6, row_y), model, covers);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, model.play_label.clone()));
    if response.clicked() {
        intents.push(RecapIntent::OpenStory(0));
    }
}

/// The first three cards as a fanned stack, drawn back to front.
fn deck(ui: &mut Ui, at: Pos2, model: &RecapModel, covers: &dyn ScreenCovers) {
    let Some(data) = &model.data else { return };
    let order = [1_usize, 2, 0];
    let (w, h) = (61.2, 108.8);
    let ring = scheme(ui).primary_container;
    for i in (0..order.len()).rev() {
        let Some(&index) = order.get(i) else { continue };
        let Some(&card) = model.cards.get(index) else {
            continue;
        };
        let origin = pos2(at.x + i as f32 * 33.2, at.y + 16.0 - i as f32 * 8.0);
        let outer = Rect::from_min_size(origin, vec2(w + 6.0, h + 6.0));
        ui.painter().rect_filled(
            outer,
            CornerRadii::same(28.0 * w / 360.0 + 3.0).to_egui(),
            ring,
        );
        let inner = Rect::from_min_size(origin + vec2(3.0, 3.0), vec2(w, h));
        let card_data = build_card(card, data);
        // `draw_card` narrows the clip rect of the ui it is given. Give each card its own child
        // ui so the deck cannot clip the stats and the rest of the page, and don't let the card's
        // own cursor advance the page's cursor.
        let mut card_ui = ui.new_child(UiBuilder::new().max_rect(inner));
        card_ui.spacing_mut().item_spacing = Vec2::ZERO;
        draw_card(
            &mut card_ui,
            &card_data,
            covers,
            inner,
            CornerRadii::same(28.0 * w / 360.0),
            None,
        );
    }
}

/// One stat cell: figure over label, in its own shape.
struct StatCell<'a> {
    width: f32,
    fill: Color32,
    corners: CornerRadii,
    value: String,
    label: &'a str,
    value_style: TextStyle,
    label_style: TextStyle,
    ink: Color32,
    label_ink: Color32,
    side: f32,
}

fn stat_cell(ui: &mut Ui, cell: StatCell<'_>) {
    let rect = ui
        .allocate_exact_size(vec2(cell.width, 114.0), Sense::hover())
        .0;
    let outline = rounded_rect_outline(rect, cell.corners);
    attic_kit::shapes::paint_filled(ui.painter(), &outline, cell.fill);
    let text_w = rect.width() - 2.0 * cell.side;
    let label_h = measure_text(ui, cell.label_style, cell.label, text_w, 1).y;
    put_centered(
        ui,
        Rect::from_min_size(
            pos2(rect.min.x + cell.side, rect.center().y - 38.0),
            vec2(text_w, 40.0),
        ),
        cell.value_style,
        &cell.value,
        cell.ink,
        1,
    );
    put_centered(
        ui,
        Rect::from_min_size(
            pos2(rect.min.x + cell.side, rect.center().y + 12.0),
            vec2(text_w, label_h),
        ),
        cell.label_style,
        cell.label,
        cell.label_ink,
        1,
    );
}

/// The stat row's cell widths, from DESIGN.md's two thirds and one third of the row.
fn stat_widths(inner: f32) -> (f32, f32) {
    let rest = (inner - space::CHIP_GAP).max(0.0);
    (rest * 2.0 / 3.0, rest / 3.0)
}

/// The second row's three equal cells. Its two gaps come out of the column, so the row ends at the
/// column's right edge instead of one gap past it.
fn third_stat_width(inner: f32) -> f32 {
    (inner - 2.0 * space::CHIP_GAP) / 3.0
}

fn stats(ui: &mut Ui, data: &crate::model::recap::RecapData, labels: &RecapStatLabels, width: f32) {
    let colors = scheme(ui);
    let inner = width - 32.0;
    ui.add_space(8.0);
    let gap = space::CHIP_GAP;
    let (wide, narrow) = stat_widths(inner);
    let third = third_stat_width(inner);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        // The wide cell keeps the card's 57-point figure, aligned to its start.
        let minutes_rect = ui.allocate_exact_size(vec2(wide, 114.0), Sense::hover()).0;
        let outline = rounded_rect_outline(minutes_rect, CornerRadii::same(28.0));
        attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.secondary_container);
        let x = minutes_rect.min.x + 24.0;
        fit_text(
            ui,
            Rect::from_min_size(
                pos2(x, minutes_rect.center().y - 42.0),
                vec2(wide - 48.0, 60.0),
            ),
            RecapStyle::PageMinutesStat.type_style(),
            &grouped(data.minutes()),
            colors.on_surface,
            false,
        );
        put(
            ui,
            Rect::from_min_size(
                pos2(x, minutes_rect.center().y + 20.0),
                vec2(wide - 48.0, 24.0),
            ),
            TextStyle::BodyMedium,
            &labels.minutes,
            colors.on_secondary_container,
            1,
            false,
        );
        stat_cell(
            ui,
            StatCell {
                width: narrow,
                fill: colors.surface_container_high,
                corners: CornerRadii::same(57.0),
                value: grouped(i64::from(data.recap.plays)),
                label: &labels.plays,
                value_style: TextStyle::StatValue,
                label_style: TextStyle::LabelMedium,
                ink: colors.on_surface,
                label_ink: colors.on_surface_variant,
                side: 10.0,
            },
        );
    });
    ui.add_space(gap);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, 0.0);
        stat_cell(
            ui,
            StatCell {
                width: third,
                fill: colors.surface_container,
                corners: CornerRadii::same(57.0),
                value: grouped(data.recap.song_count as i64),
                label: &labels.songs,
                value_style: TextStyle::StatValue,
                label_style: TextStyle::LabelMedium,
                ink: colors.on_surface,
                label_ink: colors.on_surface_variant,
                side: 10.0,
            },
        );
        let rect = ui.allocate_exact_size(vec2(third, 114.0), Sense::hover()).0;
        let outline = COOKIE.outline(rect, 0.0);
        attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.primary_container);
        put_centered(
            ui,
            Rect::from_min_size(
                pos2(rect.min.x + 10.0, rect.center().y - 30.0),
                vec2(narrow - 20.0, 36.0),
            ),
            TextStyle::StatValue,
            &grouped(data.recap.artist_count as i64),
            colors.on_primary_container,
            1,
        );
        put_centered(
            ui,
            Rect::from_min_size(
                pos2(rect.min.x + 10.0, rect.center().y + 12.0),
                vec2(narrow - 20.0, 16.0),
            ),
            TextStyle::LabelMedium,
            &labels.artists,
            colors.on_primary_container,
            1,
        );
        stat_cell(
            ui,
            StatCell {
                width: third,
                fill: colors.surface_container,
                corners: CornerRadii {
                    nw: 57.0,
                    ne: 57.0,
                    sw: 20.0,
                    se: 20.0,
                },
                value: grouped(data.recap.days_listened as i64),
                label: &labels.days,
                value_style: TextStyle::StatValue,
                label_style: TextStyle::LabelMedium,
                ink: colors.on_surface,
                label_ink: colors.on_surface_variant,
                side: 10.0,
            },
        );
    });
    ui.add_space(gap);
    let rect = ui.allocate_exact_size(vec2(inner, 72.0), Sense::hover()).0;
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(36.0).to_egui(),
        colors.surface_container_high,
    );
    let label_w = measure_text(
        ui,
        TextStyle::BodyMedium,
        &labels.longest_streak,
        inner - 56.0,
        1,
    )
    .x;
    put(
        ui,
        Rect::from_min_size(
            pos2(rect.min.x + 28.0, rect.center().y - 18.0),
            vec2((inner - 56.0 - label_w - 16.0).max(0.0), 36.0),
        ),
        TextStyle::StatValue,
        &attic_core::strings::fmt(
            attic_core::strings::recap_days(i64::from(data.recap.longest_streak)),
            &[&grouped(i64::from(data.recap.longest_streak))],
        ),
        colors.on_surface,
        1,
        true,
    );
    put(
        ui,
        Rect::from_min_size(
            pos2(rect.max.x - 28.0 - label_w, rect.center().y - 10.0),
            vec2(label_w, 20.0),
        ),
        TextStyle::BodyMedium,
        &labels.longest_streak,
        colors.on_surface_variant,
        1,
        false,
    );
}

fn cards(
    ui: &mut Ui,
    model: &RecapModel,
    covers: &dyn ScreenCovers,
    intents: &mut Vec<RecapIntent>,
    width: f32,
) {
    let Some(data) = &model.data else { return };
    ui.add_space(8.0);
    section_header(ui, &model.share_a_card_label, None, None::<fn(&mut Ui)>);
    let thumb_w = 118.0;
    let thumb_h = thumb_w * 640.0 / 360.0;
    let row_w = (width - 32.0).max(0.0);
    let total = model.cards.len() as f32 * (thumb_w + 8.0) + 32.0;
    let id = ui.scope_id().with("attic_recap_thumbs");
    inset_block(ui, width, |ui| {
        horizontal_scroll_area(
            ui,
            id,
            vec2(row_w, thumb_h + 8.0),
            HorizontalScrollOpts {
                content_width: total.max(row_w),
                key_step: thumb_w + 8.0,
            },
            |ui| {
                ui.add_space(16.0);
                for (index, &card) in model.cards.iter().enumerate() {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(thumb_w, thumb_h), Sense::click());
                    response.widget_info(|| {
                        WidgetInfo::labeled(
                            Role::Button,
                            true,
                            format!("{} {}", model.share_a_card_label, index + 1),
                        )
                    });
                    let card_data = build_card(card, data);
                    // `draw_card` clips the ui it is given; keep that clipping in a child so the
                    // other thumbnails keep the scroller's own clip rect.
                    let mut card_ui = ui.new_child(UiBuilder::new().max_rect(rect));
                    card_ui.spacing_mut().item_spacing = Vec2::ZERO;
                    draw_card(
                        &mut card_ui,
                        &card_data,
                        covers,
                        rect,
                        CornerRadii::same(28.0 * thumb_w / 360.0),
                        None,
                    );
                    if response.clicked() {
                        intents.push(RecapIntent::OpenStory(index));
                    }
                    ui.add_space(8.0);
                }
            },
        );
    });
    ui.add_space(8.0);
}

fn languages(ui: &mut Ui, model: &RecapModel, width: f32) {
    let colors = scheme(ui);
    let rect = ui
        .allocate_exact_size(
            vec2(
                width - 32.0,
                32.0 + 12.0 + model.languages.len() as f32 * 36.0 + 40.0,
            ),
            Sense::hover(),
        )
        .0;
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(28.0).to_egui(),
        colors.surface_container,
    );
    let tones = [1.0_f32, 0.7, 0.48, 0.32, 0.2];
    let bar = Rect::from_min_size(
        pos2(rect.min.x + 20.0, rect.min.y + 20.0),
        vec2(rect.width() - 40.0, 32.0),
    );
    let weights: Vec<f32> = model
        .languages
        .iter()
        .map(|row| row.share.max(0.01))
        .collect();
    let sum: f32 = weights.iter().sum();
    let gap = 2.0;
    let available = (bar.width() - gap * (weights.len().saturating_sub(1)) as f32).max(0.0);
    let mut x = bar.min.x;
    for (index, weight) in weights.iter().enumerate() {
        let w = available * weight / sum.max(0.0001);
        let segment = Rect::from_min_size(pos2(x, bar.min.y), vec2(w, bar.height()));
        x += w + gap;
        let outer = if index == 0 { 16.0 } else { 4.0 };
        let inner = if index + 1 == weights.len() {
            16.0
        } else {
            4.0
        };
        ui.painter().rect_filled(
            segment,
            CornerRadii {
                nw: outer,
                ne: inner,
                sw: outer,
                se: inner,
            }
            .to_egui(),
            mix(
                colors.surface_container,
                colors.primary,
                tones.get(index).copied().unwrap_or(0.14),
            ),
        );
    }
    let mut y = bar.max.y + 12.0;
    for (index, row) in model.languages.iter().enumerate() {
        let square = Rect::from_min_size(pos2(rect.min.x + 20.0, y), vec2(14.0, 14.0));
        ui.painter().rect_filled(
            square,
            egui::CornerRadius::same(5),
            mix(
                colors.surface_container,
                colors.primary,
                tones.get(index).copied().unwrap_or(0.14),
            ),
        );
        put(
            ui,
            Rect::from_min_size(
                pos2(square.max.x + 12.0, y - 2.0),
                vec2(rect.width() - 100.0, 36.0),
            ),
            TextStyle::BodyLarge,
            &row.name,
            colors.on_surface,
            1,
            true,
        );
        put(
            ui,
            Rect::from_min_size(pos2(rect.max.x - 20.0 - 60.0, y - 2.0), vec2(60.0, 36.0)),
            TextStyle::LabelLarge,
            &row.percent_label,
            colors.on_surface_variant,
            1,
            true,
        );
        y += 36.0;
    }
}

fn when(ui: &mut Ui, model: &RecapModel, width: f32) {
    let Some(data) = &model.data else { return };
    let colors = scheme(ui);
    let dial_side = 172.0;
    let rect = ui
        .allocate_exact_size(vec2(width - 32.0, dial_side + 24.0), Sense::hover())
        .0;
    ui.painter().rect_filled(
        rect,
        CornerRadii::same(28.0).to_egui(),
        colors.surface_container,
    );
    let dial = Rect::from_min_size(
        pos2(rect.min.x + 8.0, rect.center().y - dial_side * 0.5),
        vec2(dial_side, dial_side),
    );
    draw_dial(
        ui,
        dial,
        &colors,
        &data.recap.hours,
        data.busiest_hour,
        17.0,
        20.0,
    );
    let text_x = dial.max.x + 16.0;
    let text_w = rect.max.x - 20.0 - text_x;
    put(
        ui,
        Rect::from_min_size(pos2(text_x, rect.center().y - 36.0), vec2(text_w, 28.0)),
        TextStyle::HeadlineSmallEmphasized,
        &data.listener_title,
        colors.on_surface,
        1,
        true,
    );
    put(
        ui,
        Rect::from_min_size(pos2(text_x, rect.center().y - 2.0), vec2(text_w, 40.0)),
        TextStyle::BodyMedium,
        &data.clock_line,
        colors.on_surface_variant,
        2,
        false,
    );
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use attic_radio::recap::RecapPeriod;

    use super::*;
    use crate::screens::NoCovers;
    use crate::screens::recap::test_data;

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

    fn click_at(context: &egui::Context, at: Pos2) -> Vec<RecapIntent> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let model = test_data::page();
        // The first pass sizes the scroll area; clicks land from the second pass on.
        frame(context, Vec::new(), vec2(1280.0, 800.0), |ui| {
            let _ = show(ui, &model, &NoCovers);
        });
        for events in [
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let seen = seen.clone();
            let model = model.clone();
            frame(context, events, vec2(1280.0, 800.0), move |ui| {
                *seen.lock().unwrap() = show(ui, &model, &NoCovers);
            });
        }
        seen.lock().unwrap().clone()
    }

    #[test]
    fn draws_the_loaded_page_without_panicking() {
        let context = ctx();
        let model = test_data::page();
        for size in [vec2(1280.0, 800.0), vec2(960.0, 640.0)] {
            let seen = Arc::new(Mutex::new(Vec::new()));
            let slot = seen.clone();
            let model = model.clone();
            frame(&context, Vec::new(), size, move |ui| {
                *slot.lock().unwrap() = show(ui, &model, &NoCovers);
            });
            assert!(seen.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn card_blocks_start_on_the_same_edge_as_headers() {
        let context = ctx();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_width(752.0);
                let column_x = ui.cursor().min.x;
                inset_block(ui, 752.0, |ui| {
                    let rect = ui
                        .allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover())
                        .0;
                    assert_eq!(rect.min.x, column_x + space::COMPONENT_MARGIN);
                    assert_eq!(rect.width(), 752.0 - 2.0 * space::COMPONENT_MARGIN);
                });
                // The next header starts at the same column edge, not the inset block's edge.
                assert_eq!(ui.cursor().min.x, column_x);
            });
        });
    }

    #[test]
    fn the_first_stat_row_fits_one_line() {
        let context = ctx();
        let model = test_data::page();
        let data = model.data.as_ref().expect("loaded recap");
        let labels = model.stats.clone();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), |ui| {
            for width in [752.0_f32, 720.0] {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.set_width(width);
                    let before = ui.cursor().min.y;
                    stats(ui, data, &labels, width);
                    // 8 above, three rows of 114, 114 and 72, 8 between them.
                    let used = ui.cursor().min.y - before;
                    assert!((used - 324.0).abs() < 0.01, "stats used {used} at {width}");
                });
            }
        });
    }

    #[test]
    fn the_second_stat_row_ends_at_the_column_edge() {
        for width in [752.0_f32, 720.0] {
            let inner = width - 32.0;
            let row = 3.0 * third_stat_width(inner) + 2.0 * space::CHIP_GAP;
            assert!((row - inner).abs() < 0.001, "row used {row} at {width}");
        }
    }

    #[test]
    fn changing_period_and_opening_the_story_report_intents() {
        let context = ctx();
        let periods = click_at(&context, pos2(500.0, 140.0));
        assert!(
            periods.contains(&RecapIntent::ChangePeriod(RecapPeriod::Month)),
            "intents: {periods:?}"
        );
        let story = click_at(&context, pos2(500.0, 220.0));
        assert!(
            story.contains(&RecapIntent::OpenStory(0)),
            "intents: {story:?}"
        );
    }

    #[test]
    fn loading_and_empty_pages_draw_without_panicking() {
        let context = ctx();
        let mut model = test_data::page();
        model.state = RecapLoadState::Loading;
        model.data = None;
        let loading = model.clone();
        frame(&context, Vec::new(), vec2(1280.0, 800.0), move |ui| {
            assert!(show(ui, &loading, &NoCovers).is_empty());
        });

        let mut model = test_data::page();
        model.state = RecapLoadState::Empty;
        frame(&context, Vec::new(), vec2(960.0, 640.0), move |ui| {
            assert!(show(ui, &model, &NoCovers).is_empty());
        });
    }
}
