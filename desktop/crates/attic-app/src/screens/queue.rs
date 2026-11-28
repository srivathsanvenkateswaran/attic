//! Queue overlay and Now Playing's Up next panel (desktop/DESIGN.md › Screens › Queue).
//!
//! The screen reads a `QueueModel`, draws with the kit and returns what the user did. The shell
//! applies the actions after the frame. `QueueViewState` holds only which menu is open and whether
//! this is the full-window overlay or an end-half panel.

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonVariant, CellOpts, EmptyPicture, IconButtonOpts, MenuItem, RowLead,
    SongRowOpts, Symbol, TextStyle, button, context_menu, empty_state, group_cell, icon_button,
    list_label, reorderable_items, row_drag_handle, row_more_button, row_remove_button,
    row_smart_pick_mark, scheme, shortcut, song_row, symbol, text, text_colored, text_width,
};
use egui::{Align, Layout, Pos2, Rect, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::{
    model::{
        now_playing::ContextKind,
        queue::{QueueModel, UpNextRow},
    },
    screens::Covers,
};

/// A trailing icon's box in a song row.
const ICON_SLOT: f32 = 48.0;
/// The radio mark's glyph, drawn without an icon box.
const RADIO_MARK: f32 = 20.0;

/// Push the trailing controls to the row's end without changing their order.
fn align_trailing(ui: &mut Ui, width: f32) {
    ui.add_space((ui.available_width() - width).max(0.0));
}

/// Where the list is drawn: the overlay's centred column or Now Playing's end half.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QueueLayout {
    /// The full-window overlay, with the title strip and the bar.
    #[default]
    FullWindow,
    /// The end half of Now Playing; it has no bar or close button.
    SidePane,
}

#[derive(Clone, Copy, Debug)]
struct OpenMenu {
    row: usize,
    at: Pos2,
}

/// Visual state the shell owns for this screen.
#[derive(Clone, Debug, Default)]
pub struct QueueViewState {
    /// Full-window overlay or Now Playing's end half.
    pub layout: QueueLayout,
    menu: Option<OpenMenu>,
}

/// What a person did in the queue. Indices in `Play`, `Remove` and `PlayNext` are queue indices;
/// `Move`'s `to` is the queue index of the row it was dropped on.
#[derive(Clone, Debug, PartialEq)]
pub enum QueueIntent {
    /// Jump to a song and play it.
    Play { queue_index: usize },
    /// Move a queue entry onto another entry's position.
    Move { from: usize, to: usize },
    /// Remove one entry without a confirmation.
    Remove { queue_index: usize },
    /// Drop everything after the song playing.
    Clear,
    /// Put the row directly after the song playing.
    PlayNext { queue_index: usize },
    /// Close the overlay.
    Close,
    /// Let the shell show the song's full menu.
    More { key: String, at: Pos2 },
}

/// Draw the queue. Never calls a service.
pub fn show(
    ui: &mut Ui,
    model: &QueueModel,
    covers: &dyn Covers,
    state: &mut QueueViewState,
) -> Vec<QueueIntent> {
    let mut intents = Vec::new();
    let mut removals = Vec::new();
    let mut menu_request = None;

    let column_width = if state.layout == QueueLayout::FullWindow {
        ui.available_width().min(attic_kit::space::READABLE)
    } else {
        ui.available_width()
    };
    let column_rect = Rect::from_min_size(
        pos2(
            ui.cursor().min.x + ((ui.available_width() - column_width) * 0.5).max(0.0),
            ui.cursor().min.y,
        ),
        vec2(column_width, ui.available_height()),
    );
    let mut column = ui.new_child(
        UiBuilder::new()
            .max_rect(column_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    column.spacing_mut().item_spacing = Vec2::ZERO;

    if state.layout == QueueLayout::FullWindow {
        column.add_space(attic_kit::space::TITLE_STRIP);
        bar(&mut column, model, &mut intents);
    }

    if let Some(current) = &model.current {
        list_label(&mut column, strings::QUEUE_NOW_PLAYING);
        group_cell(&mut column, 0, 1, CellOpts::default(), |cell| {
            let art = covers.texture(&current.track.cover, 48.0);
            let opts = SongRowOpts {
                current: true,
                playing: model.is_playing,
                clickable: false,
                has_menu: false,
                ..SongRowOpts::default()
            };
            song_row(
                cell,
                &current.track.title,
                &current.track.artist,
                RowLead::Cover(art),
                opts,
                |trailing| {
                    // The kit packs trailing controls next to the text; the frame puts them at
                    // the row's end. Every icon slot is one 48 point box.
                    let slots = 1 + usize::from(current.smart_pick);
                    align_trailing(trailing, slots as f32 * ICON_SLOT);
                    if current.smart_pick {
                        row_smart_pick_mark(trailing);
                    }
                    let more = row_more_button(trailing, &current.track.title);
                    if more.clicked() {
                        intents.push(QueueIntent::More {
                            key: current.track.key.clone(),
                            at: more.rect.left_bottom(),
                        });
                    }
                },
            );
        });
    }

    if model.up_next.is_empty() {
        if model.current.is_some() {
            column.add_space(attic_kit::space::GROUP_SPACING);
        }
        empty_state(
            &mut column,
            strings::QUEUE_NOTHING_UP_NEXT,
            None,
            EmptyPicture::Clover(Symbol::QueueMusic),
            None::<fn(&mut Ui)>,
        );
    } else {
        heading(&mut column, model, &mut intents);
        let id = column.scope_id().with("queue_rows");
        let drag = reorderable_items(
            &mut column,
            id,
            &model.up_next,
            attic_kit::SONG_ROW_HEIGHT,
            |ui, index, row, lifted| {
                let art = covers.texture(&row.track.cover, 48.0);
                let response = song_row(
                    ui,
                    &row.track.title,
                    &row.track.artist,
                    RowLead::Cover(art),
                    SongRowOpts {
                        lifted,
                        has_menu: true,
                        ..SongRowOpts::default()
                    },
                    |trailing| {
                        let slots = 2
                            + usize::from(row.smart_pick)
                            + usize::from(row.from_radio && !row.smart_pick);
                        align_trailing(
                            trailing,
                            slots as f32 * ICON_SLOT
                                - if row.from_radio && !row.smart_pick {
                                    ICON_SLOT - RADIO_MARK
                                } else {
                                    0.0
                                },
                        );
                        if row.smart_pick {
                            row_smart_pick_mark(trailing);
                        }
                        radio_mark(trailing, row);
                        if row_remove_button(trailing, &row.track.title).clicked() {
                            removals.push(row.queue_index);
                        }
                        row_drag_handle(trailing, &row.track.title);
                    },
                );
                if response.clicked() && !lifted {
                    response.response.request_focus();
                    intents.push(QueueIntent::Play {
                        queue_index: row.queue_index,
                    });
                }
                if response.secondary_clicked() {
                    let at = response
                        .menu_at
                        .unwrap_or_else(|| response.rect.left_bottom());
                    menu_request = Some(OpenMenu { row: index, at });
                }
                if response.has_focus() && !lifted {
                    let delete = ui.input(|input| {
                        input.key_pressed(egui::Key::Delete)
                            || input.key_pressed(egui::Key::Backspace)
                    });
                    if delete {
                        removals.push(row.queue_index);
                    }
                    let alt = ui.input(|input| {
                        input.modifiers.alt
                            && !input.modifiers.ctrl
                            && !input.modifiers.command
                            && !input.modifiers.mac_cmd
                    });
                    if alt {
                        if ui.input(|input| input.key_pressed(egui::Key::ArrowUp)) && index > 0 {
                            intents.push(move_intent(&model.up_next, index, index - 1));
                        }
                        if ui.input(|input| input.key_pressed(egui::Key::ArrowDown))
                            && index + 1 < model.up_next.len()
                        {
                            intents.push(move_intent(&model.up_next, index, index + 1));
                        }
                    }
                }
            },
        );
        if drag.moved
            && let (Some(from), Some(to)) = (
                drag.from.and_then(|index| model.up_next.get(index)),
                drag.to.and_then(|index| model.up_next.get(index)),
            )
        {
            intents.push(QueueIntent::Move {
                from: from.queue_index,
                to: to.queue_index,
            });
        }
        column.add_space(40.0);
    }

    ui.advance_cursor_after_rect(column_rect);

    for index in removals {
        intents.push(QueueIntent::Remove { queue_index: index });
    }
    if let Some(request) = menu_request {
        state.menu = Some(request);
    }
    if let Some(menu) = state.menu {
        draw_menu(ui, menu, model, state, &mut intents);
    }
    intents
}

/// The overlay's bar: close, the title and the context under it.
fn bar(ui: &mut Ui, model: &QueueModel, intents: &mut Vec<QueueIntent>) {
    let colors = scheme(ui);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        let description = format!("{} {}", strings::QUEUE_CLOSE_CD, shortcut("Escape"));
        if icon_button(
            ui,
            Symbol::KeyboardArrowDown,
            &description,
            IconButtonOpts::default(),
        )
        .clicked()
        {
            intents.push(QueueIntent::Close);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            text(ui, TextStyle::TitleLargeEmphasized, strings::QUEUE_TITLE);
            let context_row =
                Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 20.0));
            let mut context = ui.new_child(
                UiBuilder::new()
                    .max_rect(context_row)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            context.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if let Some(glyph) = context_symbol(model.context.kind) {
                symbol(&mut context, glyph, 16.0, false, colors.primary);
            }
            text_colored(
                &mut context,
                TextStyle::LabelMedium,
                model.context.label.clone(),
                colors.on_surface_variant,
            );
            ui.advance_cursor_after_rect(context_row);
        });
    });
}

/// "Up next, N songs" with Clear at the end of the same 48-tall row.
fn heading(ui: &mut Ui, model: &QueueModel, intents: &mut Vec<QueueIntent>) {
    const HEIGHT: f32 = 48.0;
    let full = ui.available_rect_before_wrap();
    let clear_width = text_width(ui, TextStyle::Button, strings::QUEUE_CLEAR) + 24.0;
    let clear_rect = Rect::from_min_size(
        pos2(
            full.max.x - clear_width.max(58.0) - 20.0,
            full.min.y + (HEIGHT - 40.0) * 0.5,
        ),
        vec2(clear_width.max(58.0), 40.0),
    );
    let mut clear_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(clear_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    clear_ui.spacing_mut().item_spacing = Vec2::ZERO;
    let clear = button(
        &mut clear_ui,
        strings::QUEUE_CLEAR,
        ButtonOpts {
            variant: ButtonVariant::Text,
            ..ButtonOpts::default()
        },
    );

    let label_rect = Rect::from_min_max(full.min, pos2(clear_rect.min.x, full.min.y + HEIGHT));
    let mut label_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(label_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    label_ui.spacing_mut().item_spacing = Vec2::ZERO;
    list_label(&mut label_ui, &model.up_next_label);

    ui.advance_cursor_after_rect(Rect::from_min_size(full.min, vec2(full.width(), HEIGHT)));
    if clear.clicked() {
        intents.push(QueueIntent::Clear);
    }
}

fn context_symbol(kind: ContextKind) -> Option<Symbol> {
    match kind {
        ContextKind::Radio => Some(Symbol::Sensors),
        ContextKind::Favourites => Some(Symbol::Favorite),
        ContextKind::Album => Some(Symbol::Album),
        ContextKind::Artist => Some(Symbol::Person),
        ContextKind::Folder => Some(Symbol::Folder),
        ContextKind::Playlist => Some(Symbol::PlaylistPlay),
        ContextKind::Other => None,
    }
}

/// Radio's mark on rows it added. Smart picks use the kit's own mark.
fn radio_mark(ui: &mut Ui, row: &UpNextRow) {
    if !row.from_radio || row.smart_pick {
        return;
    }
    let response = symbol(ui, Symbol::Autoplay, 20.0, false, scheme(ui).primary);
    attic_kit::tooltip(&response, strings::SETTINGS_SONG_RADIO, None);
}

fn move_intent(rows: &[UpNextRow], from: usize, to: usize) -> QueueIntent {
    let from_index = rows.get(from).map(|row| row.queue_index).unwrap_or(from);
    let to_index = rows.get(to).map(|row| row.queue_index).unwrap_or(to);
    QueueIntent::Move {
        from: from_index,
        to: to_index,
    }
}

/// The row's replacement for Android's swipe-to-remove, plus "Play next".
fn draw_menu(
    ui: &mut Ui,
    open: OpenMenu,
    model: &QueueModel,
    state: &mut QueueViewState,
    intents: &mut Vec<QueueIntent>,
) {
    enum Pick {
        Remove,
        PlayNext,
    }
    let mut picked = None;
    let id = ui.scope_id().with("queue_row_menu").with(open.row);
    let response = context_menu(ui, id, open.at, |menu| {
        if menu.item(MenuItem {
            symbol: Some(Symbol::Close),
            label: strings::DESKTOP_QUEUE_REMOVE,
            danger: true,
            ..MenuItem::new("")
        }) {
            picked = Some(Pick::Remove);
        }
        if menu.item(MenuItem {
            symbol: Some(Symbol::PlayArrow),
            label: strings::MENU_PLAY_NEXT,
            ..MenuItem::new("")
        }) {
            picked = Some(Pick::PlayNext);
        }
    });
    if let (Some(pick), Some(row)) = (picked, model.up_next.get(open.row)) {
        match pick {
            Pick::Remove => intents.push(QueueIntent::Remove {
                queue_index: row.queue_index,
            }),
            Pick::PlayNext => intents.push(QueueIntent::PlayNext {
                queue_index: row.queue_index,
            }),
        }
        state.menu = None;
    } else if response.closed {
        state.menu = None;
    }
}

#[cfg(test)]
mod tests {
    use attic_core::strings;
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::{
        model::{
            now_playing::{ContextInfo, TrackView},
            queue::{QueueCurrent, RadioSection},
        },
        screens::{NoCovers, shots::shoot},
        services::library::CoverKey,
    };

    struct Rig {
        intents: Vec<QueueIntent>,
        view: QueueViewState,
    }

    fn track(title: &str) -> TrackView {
        let key = title.to_lowercase().replace(' ', "_");
        TrackView {
            key: key.clone(),
            title: title.to_owned(),
            artist: "Harbour Lights".to_owned(),
            album: Some("Night Bus".to_owned()),
            album_key: Some("night_bus".to_owned()),
            folder: Some("Indie".to_owned()),
            artist_keys: vec!["harbour".to_owned()],
            cover: CoverKey::Track(key.clone()),
            seed: CoverKey::Track(key),
            external: false,
        }
    }

    fn model() -> QueueModel {
        let rows = ["Porch Light", "Night Bus", "Last Train"]
            .into_iter()
            .enumerate()
            .map(|(index, title)| UpNextRow {
                id: format!("row-{index}"),
                track: track(title),
                queue_index: index + 1,
                occurrence: 1,
                smart_pick: index == 1,
                from_radio: false,
            })
            .collect();
        QueueModel {
            current: Some(QueueCurrent {
                track: track("Opening Tune"),
                smart_pick: false,
            }),
            is_playing: true,
            context: ContextInfo {
                name: Some("Night Bus".to_owned()),
                label: "Night Bus".to_owned(),
                kind: ContextKind::Album,
            },
            up_next: rows,
            up_next_label: strings::fmt(strings::queue_up_next(3), &[&3]),
            can_clear: true,
            clear_stops_radio: false,
            position_ms: 0,
            duration_ms: 0,
            elapsed: "0:00".to_owned(),
            length: "0:00".to_owned(),
            radio: RadioSection {
                on: false,
                name: None,
                up_next_from_radio: false,
            },
            smart_shuffle_on: true,
            added_to_queue_message: strings::MESSAGE_ADDED_TO_QUEUE,
        }
    }

    fn new_harness(model: &QueueModel, layout: QueueLayout, size: (f32, f32)) -> Harness<'_, Rig> {
        let model = model.clone();
        Harness::builder()
            .with_size(vec2(size.0, size.1))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui_state(
                move |ui, rig: &mut Rig| {
                    rig.intents
                        .extend(show(ui, &model, &NoCovers, &mut rig.view));
                },
                Rig {
                    intents: Vec::new(),
                    view: QueueViewState {
                        layout,
                        ..QueueViewState::default()
                    },
                },
            )
    }

    fn settle(harness: &mut Harness<'_, Rig>) {
        harness.run_steps(10);
    }

    fn click_at(harness: &Harness<'_, Rig>, at: Pos2) {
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
    fn draws_the_queue_without_panicking() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        assert!(harness.state().intents.is_empty());

        let mut harness = new_harness(&model, QueueLayout::SidePane, (440.0, 708.0));
        settle(&mut harness);
        assert!(harness.state().intents.is_empty());
    }

    #[test]
    fn the_first_row_sits_just_below_the_up_next_heading() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        let first_row = harness
            .get_all_by_label("Porch Light")
            .last()
            .expect("row")
            .rect();
        assert!(
            (254.0..=262.0).contains(&first_row.min.y),
            "first up-next row title at {:?}, expected just under the 48-point heading",
            first_row
        );
    }

    #[test]
    fn clicking_a_row_plays_it() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        harness
            .get_all_by_label("Last Train")
            .last()
            .expect("row")
            .click();
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&QueueIntent::Play { queue_index: 3 })
        );
    }

    #[test]
    fn delete_on_the_focused_row_removes_it() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        harness
            .get_all_by_label("Last Train")
            .last()
            .expect("row")
            .click();
        settle(&mut harness);
        harness.key_press(egui::Key::Delete);
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&QueueIntent::Remove { queue_index: 3 })
        );
    }

    #[test]
    fn clear_and_close_return_their_intents() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        click_at(&harness, pos2(945.0, 226.0));
        settle(&mut harness);
        click_at(&harness, pos2(304.0, 60.0));
        settle(&mut harness);
        let intents = &harness.state().intents;
        assert!(intents.contains(&QueueIntent::Clear));
        assert!(intents.contains(&QueueIntent::Close));
    }

    #[test]
    fn dragging_a_row_reports_a_move() {
        let model = model();
        let mut harness = new_harness(&model, QueueLayout::FullWindow, (1280.0, 800.0));
        settle(&mut harness);
        let from = harness
            .get_all_by_label("Porch Light")
            .last()
            .expect("row")
            .rect()
            .center();
        let to = harness
            .get_all_by_label("Last Train")
            .last()
            .expect("row")
            .rect()
            .center();
        harness.drag_at(from);
        settle(&mut harness);
        harness.hover_at(to);
        settle(&mut harness);
        harness.drop_at(to);
        settle(&mut harness);
        assert!(
            harness
                .state()
                .intents
                .contains(&QueueIntent::Move { from: 1, to: 3 }),
            "intents: {:?}",
            harness.state().intents
        );
    }

    fn shoot_queue(name: &str, width: f32, height: f32, dark: bool, layout: QueueLayout) {
        let model = model();
        let mut view = QueueViewState {
            layout,
            ..QueueViewState::default()
        };
        let result = shoot(name, width, height, dark, |ui| {
            attic_kit::from_art(ui, attic_kit::scheme(ui).primary, |ui| {
                show(ui, &model, &NoCovers, &mut view);
            });
        });
        match result {
            Ok(path) => eprintln!("queue shot: {}", path.display()),
            Err(message) => eprintln!("no GPU for queue screenshots here: {message}"),
        }
    }

    #[test]
    fn screenshots() {
        shoot_queue(
            "queue-overlay",
            1280.0,
            800.0,
            false,
            QueueLayout::FullWindow,
        );
        shoot_queue(
            "queue-overlay",
            1280.0,
            800.0,
            true,
            QueueLayout::FullWindow,
        );
        shoot_queue(
            "queue-overlay-960",
            960.0,
            640.0,
            false,
            QueueLayout::FullWindow,
        );
        shoot_queue("queue-pane", 440.0, 708.0, false, QueueLayout::SidePane);
    }
}
