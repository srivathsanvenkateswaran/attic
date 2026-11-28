//! The song menu (desktop/DESIGN.md, Screens).

use attic_core::strings;
use attic_kit::{
    Elevation, LayerShape, MenuAnchor, Symbol, TextStyle, close_menu, elevation_shadows,
    is_menu_open, menu_position, open_context_menu, open_menu, paint_text, scheme, state_layer,
    symbol_job, text_job, text_width,
};
use egui::{Align2, Area, Order, Painter, Pos2, Rect, Role, Sense, Ui, Vec2};

use crate::model::sheets::TrackMenuModel;
use crate::screens::Covers;

/// The menu's egui id. One menu is open at a time, so the id does not name a song.
pub fn menu_id() -> egui::Id {
    egui::Id::NULL.with("attic::song_menu")
}

/// Where the shell asked the menu to appear. Only placement, owned by the shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SongMenuViewState {
    /// The point of a right click, or the overflow button's rect.
    pub anchor: MenuAnchor,
}

impl Default for SongMenuViewState {
    fn default() -> Self {
        Self {
            anchor: MenuAnchor::AtPointer(Pos2::ZERO),
        }
    }
}

impl SongMenuViewState {
    /// Record a right-click request and open the menu at `at`.
    pub fn open_at(&mut self, ui: &mut Ui, at: Pos2) {
        self.anchor = MenuAnchor::AtPointer(at);
        open_context_menu(ui.ctx(), menu_id(), at);
    }

    /// Record an overflow request and open the menu under the button.
    pub fn open_under(&mut self, ui: &mut Ui, button: Rect) {
        self.anchor = MenuAnchor::Under(button, egui::Align::Max);
        open_menu(ui.ctx(), menu_id(), self.anchor);
    }
}

/// What the song menu did. Every item carries the song's key so the shell needs no other state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SongMenuIntent {
    /// Open the sleep timer dialog.
    SleepTimer,
    /// Open the equaliser dialog.
    Equaliser,
    /// Put the song after the current one.
    PlayNext(String),
    /// Add the song at the end of the queue.
    AddToQueue(String),
    /// Start radio from the song.
    StartRadio(String),
    /// Toggle the song's favourite flag.
    ToggleLike(String),
    /// Open the playlist picker for the song.
    AddToPlaylist(String),
    /// Open the song language picker.
    PickLanguage(String),
    /// Remove the song from the playlist it was opened in.
    RemoveFromPlaylist {
        /// The song.
        key: String,
        /// The playlist holding it.
        playlist_id: i64,
    },
    /// Remove the row from the queue.
    RemoveFromQueue(String),
    /// Push the song's album.
    GoToAlbum {
        /// The song.
        key: String,
        /// The album to push.
        album_key: String,
    },
    /// Push the song's artist.
    GoToArtist {
        /// The song.
        key: String,
        /// The artist to push.
        artist_key: String,
    },
    /// Open the share dialog for the song.
    Share(String),
}

struct Row<'a> {
    symbol: Symbol,
    label: &'a str,
    value: Option<&'a str>,
    /// Draw the glyph filled in `primary`, without ticking the row.
    active: bool,
    /// A rule above this row.
    divider: bool,
    intent: SongMenuIntent,
}

const ITEM_HEIGHT: f32 = 40.0;
const DIVIDER_HEIGHT: f32 = 17.0;
const MENU_PADDING: f32 = 8.0;
const RADIUS: f32 = 16.0;

fn row_width(ui: &Ui, row: &Row<'_>) -> f32 {
    let label = text_width(ui, TextStyle::LabelLarge, row.label);
    let value = row.value.map_or(0.0, |text| {
        24.0 + text_width(ui, TextStyle::LabelMedium, text)
    });
    12.0 + 24.0 + 12.0 + label + value + 24.0
}

fn paint_surface(painter: &Painter, rect: Rect, colors: attic_kit::Scheme) {
    let radius = egui::CornerRadius::same(RADIUS as u8);
    for shadow in elevation_shadows(Elevation::Level2) {
        painter.add(shadow.as_shape(rect, radius));
    }
    painter.rect_filled(rect, radius, colors.surface_container);
}

/// Paint one menu row, with its state layer, glyph, label and trailing value.
fn paint_row(ui: &mut Ui, rect: Rect, id: egui::Id, row: &Row<'_>, highlighted: bool) -> bool {
    let colors = scheme(ui);
    let response = ui.interact(rect, id, Sense::click());
    if highlighted || response.hovered() {
        let fill = if highlighted {
            colors.on_surface.gamma_multiply(0.10)
        } else {
            colors.on_surface.gamma_multiply(0.08)
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(4), fill);
    }
    state_layer(
        ui,
        &response,
        LayerShape::Rect(rect, attic_kit::CornerRadii::same(4.0)),
        colors.on_surface,
    );
    let mut x = rect.min.x + 12.0;
    paint_text(
        ui,
        Rect::from_center_size(Pos2::new(x + 12.0, rect.center().y), Vec2::splat(24.0)),
        symbol_job(
            row.symbol,
            24.0,
            row.active,
            if row.active {
                colors.primary
            } else {
                colors.on_surface_variant
            },
        ),
        Align2::CENTER_CENTER,
        None,
    );
    x += 24.0 + 12.0;
    let value_width = row
        .value
        .map_or(0.0, |text| text_width(ui, TextStyle::LabelMedium, text));
    let label_width = (rect.width() - (x - rect.min.x) - 24.0 - value_width).max(0.0);
    paint_text(
        ui,
        Rect::from_min_size(
            Pos2::new(x, rect.center().y - 10.0),
            Vec2::new(label_width, 20.0),
        ),
        text_job(
            TextStyle::LabelLarge,
            row.label,
            colors.on_surface,
            label_width,
            1,
            egui::Align::LEFT,
        ),
        Align2::LEFT_CENTER,
        Some((&response, Role::Button)),
    );
    if let Some(value) = row.value {
        paint_text(
            ui,
            Rect::from_min_size(
                Pos2::new(rect.max.x - 12.0 - value_width, rect.center().y - 10.0),
                Vec2::new(value_width, 20.0),
            ),
            text_job(
                TextStyle::LabelMedium,
                value,
                colors.on_surface_variant,
                value_width,
                1,
                egui::Align::LEFT,
            ),
            Align2::LEFT_CENTER,
            None,
        );
    }
    response.clicked()
}

fn highlight_id() -> egui::Id {
    menu_id().with("attic::song_menu::highlight")
}

/// The kit's `menu` is higher-ranked over `Menu<'_>`, so it cannot take labels borrowed from a
/// model. This draws the same surface with kit primitives and tokens, using the kit's open state
/// and placement rules so a shell that opens `menu_id()` still works.
fn draw_menu(ui: &mut Ui, anchor: MenuAnchor, rows: &[Row<'_>], intents: &mut Vec<SongMenuIntent>) {
    let id = menu_id();
    let ctx = ui.ctx();
    if !is_menu_open(ctx, id) {
        return;
    }
    let colors = scheme(ui);
    let window = ctx.viewport_rect();
    let inner = rows
        .iter()
        .map(|row| row_width(ui, row))
        .fold(196.0_f32, f32::max)
        .min(320.0);
    let height = MENU_PADDING * 2.0
        + rows.len() as f32 * ITEM_HEIGHT
        + rows.iter().filter(|row| row.divider).count() as f32 * DIVIDER_HEIGHT;
    let size = Vec2::new(
        inner + MENU_PADDING * 2.0,
        height.min(window.height() - 16.0),
    );
    let pos = menu_position(anchor, size, window);
    let rect = Rect::from_min_size(pos, size);

    let input = ctx.input(|input| {
        let letter = input.events.iter().find_map(|event| match event {
            egui::Event::Text(text) => text.chars().next().filter(|ch| ch.is_ascii_alphanumeric()),
            _ => None,
        });
        (
            input.key_pressed(egui::Key::ArrowDown),
            input.key_pressed(egui::Key::ArrowUp),
            input.key_pressed(egui::Key::Home),
            input.key_pressed(egui::Key::End),
            input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space),
            input.key_pressed(egui::Key::Escape),
            letter,
            input
                .pointer
                .primary_clicked()
                .then(|| input.pointer.interact_pos()),
        )
    });
    let (down, up, home, end, enter, escape, letter, click) = input;
    let mut highlight = ctx
        .data(|data| data.get_temp::<usize>(highlight_id()).unwrap_or(0))
        .min(rows.len().saturating_sub(1));
    if down && !rows.is_empty() {
        highlight = (highlight + 1) % rows.len();
    } else if up && !rows.is_empty() {
        highlight = (highlight + rows.len() - 1) % rows.len();
    } else if home {
        highlight = 0;
    } else if end {
        highlight = rows.len().saturating_sub(1);
    } else if let Some(index) = letter.and_then(|ch| {
        rows.iter().position(|row| {
            row.label
                .to_ascii_lowercase()
                .starts_with(ch.to_ascii_lowercase())
        })
    }) {
        highlight = index;
    }
    let mut picked = None;
    if escape || click.is_some_and(|at| at.is_some_and(|at| !rect.contains(at))) {
        close_menu(ctx);
        return;
    }
    if enter && !rows.is_empty() {
        picked = Some(highlight);
    }
    ctx.data_mut(|data| data.insert_temp(highlight_id(), highlight));

    let area_id = id.with("attic::song_menu::area");
    let mut clicked = None;
    Area::new(area_id)
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            let painter = ui.painter().clone();
            paint_surface(&painter, rect, colors);
            let mut y = pos.y + MENU_PADDING;
            let inner_width = size.x - MENU_PADDING * 2.0;
            for (index, row) in rows.iter().enumerate() {
                if row.divider {
                    painter.line_segment(
                        [
                            Pos2::new(rect.min.x + MENU_PADDING, y + 8.0),
                            Pos2::new(rect.max.x - MENU_PADDING, y + 8.0),
                        ],
                        egui::Stroke::new(1.0, colors.outline_variant),
                    );
                    y += DIVIDER_HEIGHT;
                }
                let row_rect = Rect::from_min_size(
                    Pos2::new(rect.min.x + MENU_PADDING, y),
                    Vec2::new(inner_width, ITEM_HEIGHT),
                );
                let hit = if picked == Some(index) {
                    true
                } else {
                    paint_row(
                        ui,
                        row_rect,
                        id.with(("row", index)),
                        row,
                        highlight == index,
                    )
                };
                if hit {
                    clicked = Some(index);
                }
                y += ITEM_HEIGHT;
            }
        });
    if let Some(index) = clicked.or(picked) {
        close_menu(ctx);
        intents.push(rows[index].intent.clone());
    }
}

/// Draw the open song menu. Rows that do not apply to this song are left out, as DESIGN.md's
/// "Shown" column says, so a file outside the library shows only the rows that work on it.
pub fn show<'a>(
    ui: &mut Ui,
    model: &'a TrackMenuModel,
    _covers: &dyn Covers,
    state: &mut SongMenuViewState,
) -> Vec<SongMenuIntent> {
    let key = model.key.clone();
    let mut rows: Vec<Row<'a>> = Vec::new();
    if let Some(timer) = &model.sleep_timer {
        rows.push(Row {
            symbol: Symbol::Bedtime,
            label: &timer.label,
            value: timer.summary.as_deref(),
            active: timer.choice != attic_core::sleep_timer::SleepChoice::Off,
            divider: false,
            intent: SongMenuIntent::SleepTimer,
        });
    }
    if let Some(eq) = &model.equaliser {
        rows.push(Row {
            symbol: Symbol::Equalizer,
            label: &eq.label,
            value: Some(&eq.value),
            active: eq.on,
            divider: false,
            intent: SongMenuIntent::Equaliser,
        });
    }
    let quick = model.sleep_timer.is_some() || model.equaliser.is_some();
    let middle = model.can_play_next
        || model.can_add_to_queue
        || model.can_start_radio
        || model.can_toggle_like
        || model.can_pick_playlist
        || model.can_pick_language
        || model.can_remove_from_playlist
        || model.remove_from_queue;
    let navigation = model.can_go_to_album || model.can_go_to_artist || model.can_share;
    let mut rule = quick && (middle || navigation);
    let mut push = |row: Row<'a>| {
        let mut row = row;
        row.divider = rule;
        rule = false;
        rows.push(row);
    };
    if model.can_play_next {
        push(Row {
            symbol: Symbol::PlaylistPlay,
            label: strings::MENU_PLAY_NEXT,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::PlayNext(key.clone()),
        });
    }
    if model.can_add_to_queue {
        push(Row {
            symbol: Symbol::QueueMusic,
            label: strings::MENU_ADD_TO_QUEUE,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::AddToQueue(key.clone()),
        });
    }
    if model.can_start_radio {
        push(Row {
            symbol: Symbol::Sensors,
            label: strings::MENU_START_RADIO,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::StartRadio(key.clone()),
        });
    }
    let mut second_rule = middle;
    let mut push_after = |row: Row<'a>| {
        let mut row = row;
        row.divider = second_rule;
        second_rule = false;
        rows.push(row);
    };
    if model.can_toggle_like {
        push_after(Row {
            symbol: Symbol::Favorite,
            label: &model.like_label,
            value: None,
            active: model.liked,
            divider: false,
            intent: SongMenuIntent::ToggleLike(key.clone()),
        });
    }
    if model.can_pick_playlist {
        push_after(Row {
            symbol: Symbol::PlaylistAdd,
            label: strings::MENU_ADD_TO_PLAYLIST,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::AddToPlaylist(key.clone()),
        });
    }
    if model.can_pick_language {
        push_after(Row {
            symbol: Symbol::Language,
            label: &model.language_label,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::PickLanguage(key.clone()),
        });
    }
    if let Some(playlist_id) = model.playlist_id.filter(|_| model.can_remove_from_playlist) {
        push_after(Row {
            symbol: Symbol::DoNotDisturbOn,
            label: strings::MENU_REMOVE_FROM_PLAYLIST,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::RemoveFromPlaylist {
                key: key.clone(),
                playlist_id,
            },
        });
    }
    if model.remove_from_queue {
        push_after(Row {
            symbol: Symbol::DoNotDisturbOn,
            label: strings::DESKTOP_MENU_REMOVE_FROM_QUEUE,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::RemoveFromQueue(key.clone()),
        });
    }
    let mut third_rule = navigation;
    let mut push_navigation = |row: Row<'a>| {
        let mut row = row;
        row.divider = third_rule;
        third_rule = false;
        rows.push(row);
    };
    if let (Some(album_key), Some(name)) = (&model.album_key, &model.album_name)
        && model.can_go_to_album
    {
        push_navigation(Row {
            symbol: Symbol::Album,
            label: strings::MENU_GO_TO_ALBUM,
            value: Some(name),
            active: false,
            divider: false,
            intent: SongMenuIntent::GoToAlbum {
                key: key.clone(),
                album_key: album_key.clone(),
            },
        });
    }
    if let (Some(artist_key), Some(name)) = (&model.artist_key, &model.artist_name)
        && model.can_go_to_artist
    {
        push_navigation(Row {
            symbol: Symbol::Person,
            label: strings::MENU_GO_TO_ARTIST,
            value: Some(name),
            active: false,
            divider: false,
            intent: SongMenuIntent::GoToArtist {
                key: key.clone(),
                artist_key: artist_key.clone(),
            },
        });
    }
    if model.can_share {
        push_navigation(Row {
            symbol: Symbol::Share,
            label: strings::MENU_SHARE,
            value: None,
            active: false,
            divider: false,
            intent: SongMenuIntent::Share(key),
        });
    }

    let mut intents = Vec::new();
    draw_menu(ui, state.anchor, &rows, &mut intents);
    intents
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use attic_core::sleep_timer::SleepChoice;
    use attic_kit::{Scheme, set_app_scheme};
    use egui::{Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};

    use crate::model::sheets::{EqualiserMenuState, SleepTimerMenuState};
    use crate::screens::NoCovers;
    use crate::services::equaliser::EqPill;
    use crate::services::library::CoverKey;

    use super::*;

    fn ctx() -> egui::Context {
        let context = egui::Context::default();
        attic_kit::install(&context);
        set_app_scheme(&context, &Scheme::app(false));
        context
    }

    fn model() -> TrackMenuModel {
        TrackMenuModel {
            key: "one".to_owned(),
            cover: CoverKey::Track("one".to_owned()),
            title: "Iravu Rail".to_owned(),
            artist: "Anbulla".to_owned(),
            liked: true,
            like_label: strings::FAVOURITE_REMOVE.to_owned(),
            language_code: Some("ta".to_owned()),
            language_name: "Tamil".to_owned(),
            language_label: "Language: Tamil".to_owned(),
            in_playlist: true,
            playlist_id: Some(7),
            remove_from_queue: true,
            can_play_next: true,
            can_add_to_queue: true,
            can_start_radio: true,
            can_toggle_like: true,
            can_pick_playlist: true,
            can_pick_language: true,
            can_remove_from_playlist: true,
            can_go_to_album: true,
            can_go_to_artist: true,
            can_share: true,
            album_key: Some("album".to_owned()),
            album_name: Some("Paper Lanterns".to_owned()),
            artist_key: Some("artist".to_owned()),
            artist_name: Some("Anbulla".to_owned()),
            artist_cover: None,
            share_path: None,
            external: false,
            sleep_timer: Some(SleepTimerMenuState {
                choice: SleepChoice::Minutes15,
                remaining_ms: Some(12 * 60_000),
                label: strings::SLEEP_TIMER.to_owned(),
                summary: Some("12 min left".to_owned()),
            }),
            equaliser: Some(EqualiserMenuState {
                on: true,
                pill: EqPill::Song,
                label: strings::EQUALISER.to_owned(),
                value: "This song · Vocal".to_owned(),
            }),
            replacement: Default::default(),
        }
    }

    fn input(keys: &[Key]) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            events: keys
                .iter()
                .map(|&key| Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .collect(),
            ..RawInput::default()
        }
    }

    fn draw(
        context: &egui::Context,
        raw: RawInput,
        model: &TrackMenuModel,
        state: &mut SongMenuViewState,
    ) -> Vec<SongMenuIntent> {
        let got = Cell::new(Vec::new());
        let mut output = context.run_ui(raw, |ui| got.set(show(ui, model, &NoCovers, state)));
        output.textures_delta.clear();
        drop(output);
        got.take()
    }

    fn open(context: &egui::Context, state: &mut SongMenuViewState) {
        let mut output = context.run_ui(RawInput::default(), |ui| {
            state.open_at(ui, Pos2::new(300.0, 240.0))
        });
        output.textures_delta.clear();
        drop(output);
    }

    #[test]
    fn every_item_reports_its_intent() {
        let model = model();
        let expected = [
            SongMenuIntent::SleepTimer,
            SongMenuIntent::Equaliser,
            SongMenuIntent::PlayNext("one".to_owned()),
            SongMenuIntent::AddToQueue("one".to_owned()),
            SongMenuIntent::StartRadio("one".to_owned()),
            SongMenuIntent::ToggleLike("one".to_owned()),
            SongMenuIntent::AddToPlaylist("one".to_owned()),
            SongMenuIntent::PickLanguage("one".to_owned()),
            SongMenuIntent::RemoveFromPlaylist {
                key: "one".to_owned(),
                playlist_id: 7,
            },
            SongMenuIntent::RemoveFromQueue("one".to_owned()),
            SongMenuIntent::GoToAlbum {
                key: "one".to_owned(),
                album_key: "album".to_owned(),
            },
            SongMenuIntent::GoToArtist {
                key: "one".to_owned(),
                artist_key: "artist".to_owned(),
            },
            SongMenuIntent::Share("one".to_owned()),
        ];
        for (index, intent) in expected.iter().enumerate() {
            let context = ctx();
            let mut state = SongMenuViewState::default();
            open(&context, &mut state);
            for _ in 0..index {
                assert!(draw(&context, input(&[Key::ArrowDown]), &model, &mut state).is_empty());
            }
            assert_eq!(
                vec![intent.clone()],
                draw(&context, input(&[Key::Enter]), &model, &mut state)
            );
            assert!(!is_menu_open(&context, menu_id()));
        }
    }

    #[test]
    fn escape_closes_without_an_intent() {
        let context = ctx();
        let model = model();
        let mut state = SongMenuViewState::default();
        open(&context, &mut state);
        assert!(is_menu_open(&context, menu_id()));
        assert!(draw(&context, input(&[Key::Escape]), &model, &mut state).is_empty());
        assert!(!is_menu_open(&context, menu_id()));
    }

    #[test]
    fn an_external_file_offers_only_the_rows_that_work() {
        let context = ctx();
        let mut model = model();
        model.sleep_timer = None;
        model.equaliser = None;
        model.can_play_next = false;
        model.can_add_to_queue = false;
        model.can_start_radio = false;
        model.can_toggle_like = false;
        model.can_pick_playlist = false;
        model.can_pick_language = false;
        model.can_remove_from_playlist = false;
        model.can_share = false;
        model.can_go_to_album = false;
        model.can_go_to_artist = false;
        let mut state = SongMenuViewState::default();
        open(&context, &mut state);
        assert_eq!(
            vec![SongMenuIntent::RemoveFromQueue("one".to_owned())],
            draw(&context, input(&[Key::Enter]), &model, &mut state)
        );
    }

    #[test]
    fn shot_song_menu() {
        let model = model();
        let result = crate::screens::shots::shoot("song-menu", 1280.0, 800.0, false, |ui| {
            let mut state = SongMenuViewState::default();
            state.open_at(ui, Pos2::new(420.0, 260.0));
            let _ = show(ui, &model, &NoCovers, &mut state);
        });
        match result {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }
}
