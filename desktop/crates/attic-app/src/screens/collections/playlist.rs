//! The user playlist page, including its reorder mode.

use attic_core::strings;
use egui::{Align, Pos2, Rect, Ui, UiBuilder, Vec2};

use crate::{
    model::collections::{CollectionState, PlaylistModel},
    screens::Covers,
};

use super::{Control, Frame, header};

/// Visual state the shell owns for a playlist screen: the reorder list's scroll offset.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaylistViewState {
    /// Scroll offset while reordering, kept across frames.
    pub reorder_scroll: f32,
}

/// What the Playlist page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaylistIntent {
    /// Leave the screen.
    Back,
    /// Play or pause this playlist.
    Play,
    /// Play this playlist shuffled from its first song.
    Shuffle,
    /// Add every song to another playlist.
    AddToPlaylist,
    /// Toggle smart shuffle from the options menu.
    ToggleSmartShuffle,
    /// Open the Add songs dialog.
    AddSongs,
    /// Open the rename dialog.
    Rename,
    /// Open the delete confirmation.
    Delete,
    /// Enter reorder mode.
    Reorder,
    /// Leave reorder mode.
    DoneReordering,
    /// Move the song at `from` to `to` in the playlist's saved order.
    Move { from: usize, to: usize },
    /// Play from `index` in the playlist's order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
}

fn control(control: Control) -> Option<PlaylistIntent> {
    match control {
        Control::Play => Some(PlaylistIntent::Play),
        Control::Shuffle => Some(PlaylistIntent::Shuffle),
        Control::Add => Some(PlaylistIntent::AddToPlaylist),
        Control::Radio => None,
    }
}

fn menu_id() -> egui::Id {
    egui::Id::NULL.with("collections::playlist::menu")
}

/// Draw the Playlist page. `back` is false beside the Library's list.
pub fn playlist(
    ui: &mut Ui,
    model: &PlaylistModel,
    covers: &dyn Covers,
    view: &mut PlaylistViewState,
    back: bool,
) -> Vec<PlaylistIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone(ui, state, back)
            .into_iter()
            .map(|_| PlaylistIntent::Back)
            .collect();
    }
    if matches!(model.state, CollectionState::Loading) {
        return out;
    }
    if model.view.reordering {
        return reorder(ui, model, covers, view);
    }
    let frame = Frame::new(ui.available_width(), back);
    let bar_menu = frame.two_panes;
    let card_menu = !frame.two_panes;
    let geo = header::geometry(ui, &frame, &model.header, &model.controls, false, card_menu);
    let mut menu_anchor: Option<Rect> = None;
    if frame.two_panes {
        let (response, _, pressed_back) = header::start(
            ui,
            &frame,
            &geo,
            &model.header,
            &model.controls,
            covers,
            None,
            None,
            back,
            |ui| {
                if !bar_menu {
                    return Vec::<PlaylistIntent>::new();
                }
                let opened = attic_kit::icon_button(
                    ui,
                    attic_kit::Symbol::MoreVert,
                    model.options_cd,
                    attic_kit::IconButtonOpts::default(),
                );
                if opened.clicked() {
                    attic_kit::open_menu(
                        ui.ctx(),
                        menu_id(),
                        attic_kit::MenuAnchor::Under(opened.rect, Align::Max),
                    );
                }
                menu_anchor = Some(opened.rect);
                Vec::<PlaylistIntent>::new()
            },
        );
        if pressed_back {
            out.push(PlaylistIntent::Back);
        }
        header::controls_intents(&mut out, &response, control);
    } else {
        let response = header::row_card(
            ui,
            &frame,
            &model.header,
            &model.controls,
            covers,
            None,
            card_menu.then_some(model.options_cd),
        );
        header::controls_intents(&mut out, &response, control);
        if let Some(button) = &response.menu {
            if button.clicked() {
                attic_kit::open_menu(
                    ui.ctx(),
                    menu_id(),
                    attic_kit::MenuAnchor::Under(button.rect, Align::Max),
                );
            }
            menu_anchor = Some(button.rect);
        }
        ui.add_space(4.0);
    }
    draw_menu(ui, model, menu_anchor, &mut out);

    out.extend(super::list_scroll(
        ui,
        &frame,
        ui.make_persistent_id("collections::playlist"),
        |ui| {
            let mut out = Vec::new();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                if attic_kit::button(
                    ui,
                    model.add_songs_cd,
                    attic_kit::ButtonOpts {
                        variant: if model.empty.is_some() {
                            attic_kit::ButtonVariant::Filled
                        } else {
                            attic_kit::ButtonVariant::Tonal
                        },
                        size: attic_kit::ButtonSize::Small,
                        leading: Some(attic_kit::Symbol::Add),
                        leading_filled: false,
                        ..attic_kit::ButtonOpts::default()
                    },
                )
                .clicked()
                {
                    out.push(PlaylistIntent::AddSongs);
                }
                if attic_kit::button(
                    ui,
                    model.reorder_cd,
                    attic_kit::ButtonOpts {
                        variant: attic_kit::ButtonVariant::Outlined,
                        size: attic_kit::ButtonSize::Small,
                        leading: Some(attic_kit::Symbol::SwapVert),
                        leading_filled: false,
                        enabled: model.can_reorder,
                        ..attic_kit::ButtonOpts::default()
                    },
                )
                .clicked()
                {
                    out.push(PlaylistIntent::Reorder);
                }
            });
            ui.add_space(12.0);
            if let Some(empty) = &model.empty {
                header::empty(ui, empty.title, empty.body);
            } else {
                out.extend(rows(
                    ui,
                    &frame,
                    &model.songs,
                    covers,
                    &model.controls.keys,
                    &model.controls.context_name,
                ));
            }
            out
        },
    ));
    out
}

fn draw_menu(
    ui: &mut Ui,
    model: &PlaylistModel,
    anchor: Option<Rect>,
    out: &mut Vec<PlaylistIntent>,
) {
    let Some(anchor) = anchor else {
        return;
    };
    let smart = !model.songs.is_empty();
    let checked = model.controls.smart_shuffle;
    attic_kit::menu(
        ui,
        menu_id(),
        attic_kit::MenuAnchor::Under(anchor, Align::Max),
        |menu| {
            if smart
                && menu.item(attic_kit::MenuItem {
                    symbol: Some(attic_kit::Symbol::ShuffleOn),
                    label: strings::COLLECTION_SMART_SHUFFLE,
                    danger: false,
                    checked,
                    shortcut: None,
                    enabled: true,
                })
            {
                out.push(PlaylistIntent::ToggleSmartShuffle);
            }
            if menu.item(attic_kit::MenuItem {
                symbol: Some(attic_kit::Symbol::Edit),
                label: strings::PLAYLIST_RENAME,
                danger: false,
                checked: None,
                shortcut: None,
                enabled: true,
            }) {
                out.push(PlaylistIntent::Rename);
            }
            if menu.item(attic_kit::MenuItem {
                symbol: Some(attic_kit::Symbol::Delete),
                label: strings::PLAYLIST_DELETE,
                danger: true,
                checked: None,
                shortcut: None,
                enabled: true,
            }) {
                out.push(PlaylistIntent::Delete);
            }
        },
    );
}

/// Draw the reorder mode: a contextual bar on the cover's scheme and one column of draggable rows.
fn reorder(
    ui: &mut Ui,
    model: &PlaylistModel,
    covers: &dyn Covers,
    view: &mut PlaylistViewState,
) -> Vec<PlaylistIntent> {
    let mut out = Vec::new();
    let colors = attic_kit::scheme(ui);
    let pane = ui.available_width();
    let rect = ui.available_rect_before_wrap();
    let mut draw = |ui: &mut Ui| {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(pane, attic_kit::space::DETAIL_BAR)),
            0.0,
            colors.surface_container,
        );
        let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            rect.min,
            Pos2::new(rect.max.x, rect.min.y + attic_kit::space::DETAIL_BAR),
        )));
        bar_ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(8.0);
            if attic_kit::icon_button(
                ui,
                attic_kit::Symbol::Close,
                strings::CLOSE,
                attic_kit::IconButtonOpts::default(),
            )
            .clicked()
            {
                out.push(PlaylistIntent::DoneReordering);
            }
            attic_kit::text_aligned(
                ui,
                attic_kit::TextStyle::BarTitle,
                model.reorder_title,
                colors.on_surface,
                Align::LEFT,
                1,
            );
            if attic_kit::icon_button(
                ui,
                attic_kit::Symbol::Check,
                model.reorder_done_cd,
                attic_kit::IconButtonOpts {
                    variant: attic_kit::IconButtonVariant::Filled,
                    width: attic_kit::IconButtonWidth::Wide,
                    ..attic_kit::IconButtonOpts::default()
                },
            )
            .clicked()
            {
                out.push(PlaylistIntent::DoneReordering);
            }
        });
        ui.allocate_space(Vec2::new(0.0, attic_kit::space::DETAIL_BAR));
    };
    let seed = model
        .header
        .cover_seed
        .as_ref()
        .and_then(|key| covers.seed(key));
    match seed {
        Some(seed) => attic_kit::from_art(ui, seed, draw),
        None => draw(ui),
    }

    let width = (pane - 2.0 * attic_kit::space::PAGE_MARGIN).min(attic_kit::space::READABLE);
    let left = rect.min.x + (pane - width) * 0.5;
    let list = Rect::from_min_max(
        Pos2::new(left, rect.min.y + attic_kit::space::DETAIL_BAR),
        Pos2::new(left + width, rect.max.y),
    );
    let mut list_ui = ui.new_child(UiBuilder::new().max_rect(list));
    attic_kit::list_label(&mut list_ui, &model.reorder_label);
    let scroll_top = list_ui.cursor().top();
    let mut inner = list_ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
        Pos2::new(list.min.x, scroll_top),
        list.max,
    )));
    let id = ui.make_persistent_id("collections::playlist::reorder");
    attic_kit::scroll_area(&mut inner, id, attic_kit::ScrollOpts::default(), |ui| {
        let drag = attic_kit::reorderable_items(
            ui,
            id,
            &model.songs,
            attic_kit::SONG_ROW_HEIGHT,
            |ui, _index, song, lifted| {
                let mut menu = ui.allocate_response(Vec2::ZERO, egui::Sense::hover());
                let row = attic_kit::song_row(
                    ui,
                    &song.title,
                    &song.artist,
                    super::row_lead(song, covers),
                    attic_kit::SongRowOpts {
                        lifted,
                        ..super::row_opts(song)
                    },
                    |ui| {
                        menu = attic_kit::row_drag_handle(ui, &song.title);
                    },
                );
                let anchor = row.menu_at.unwrap_or_else(|| menu.rect.left_top());
                if row.secondary_clicked() {
                    out.push(PlaylistIntent::RowMenu {
                        key: song.key.clone(),
                        anchor,
                    });
                }
            },
        );
        view.reorder_scroll = drag.offset;
        if drag.autoscroll.abs() > 0.0 {
            ui.scroll_with_delta(Vec2::new(0.0, drag.autoscroll));
        }
        if drag.moved
            && let (Some(from), Some(to)) = (drag.from, drag.to)
        {
            out.push(PlaylistIntent::Move { from, to });
        }
    });
    list_ui.advance_cursor_after_rect(list);
    out
}

/// The playlist's songs in one scrolling group, without a section of its own.
fn rows(
    ui: &mut Ui,
    frame: &Frame,
    songs: &[crate::model::collections::CollectionSong],
    covers: &dyn Covers,
    keys: &[String],
    context: &str,
) -> Vec<PlaylistIntent> {
    let mut out = Vec::new();
    attic_kit::column_group_items(
        ui,
        songs,
        frame.row_columns,
        attic_kit::SONG_ROW_HEIGHT,
        |ui, index, song| {
            let mut more = ui.allocate_response(Vec2::ZERO, egui::Sense::hover());
            let row = attic_kit::song_row(
                ui,
                &song.title,
                &song.artist,
                super::row_lead(song, covers),
                super::row_opts(song),
                |ui| {
                    more = attic_kit::row_more_button(ui, &song.title);
                },
            );
            let anchor = row.menu_at.unwrap_or_else(|| more.rect.left_top());
            if row.clicked() {
                out.push(PlaylistIntent::PlayRow {
                    keys: keys.to_vec(),
                    index,
                    context: context.to_string(),
                });
            } else if row.secondary_clicked() || more.clicked() {
                out.push(PlaylistIntent::RowMenu {
                    key: song.key.clone(),
                    anchor,
                });
            }
        },
    );
    out
}

#[cfg(test)]
mod tests {
    use attic_core::Library;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::screens::{
        collections::test_support::{
            self, back_center, bar_action_center, header_geometry, no_covers, playlist_model,
            right_click, seen, sink,
        },
        shots,
    };

    const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

    #[test]
    fn playlist_reports_controls_rows_and_tools() {
        let lib: Library = test_support::library();
        let model = playlist_model(&lib);
        let geo = header_geometry(
            SIZE,
            true,
            model.header.clone(),
            model.controls.clone(),
            false,
            false,
        );
        let mut view = PlaylistViewState::default();
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| {
            playlist(ui, &draw, &no_covers(), &mut view, true)
        });
        harness.run();
        assert!(seen(&harness).is_empty());

        for (at, expected) in [
            (geo.play.center(), PlaylistIntent::Play),
            (geo.shuffle.center(), PlaylistIntent::Shuffle),
            (geo.add.center(), PlaylistIntent::AddToPlaylist),
            (back_center(), PlaylistIntent::Back),
        ] {
            test_support::click(&mut harness, at);
            assert!(seen(&harness).contains(&expected), "no {expected:?}");
        }

        let first_row = harness
            .get_all_by_label(&model.songs[0].title)
            .last()
            .expect("first row")
            .rect()
            .center();
        test_support::click(&mut harness, first_row);
        assert!(seen(&harness).contains(&PlaylistIntent::PlayRow {
            keys: model.controls.keys.clone(),
            index: 0,
            context: model.controls.context_name.clone(),
        }));
        let second_row = harness
            .get_all_by_label(&model.songs[1].title)
            .last()
            .expect("second row")
            .rect()
            .center();
        right_click(&mut harness, second_row);
        assert!(
            seen(&harness)
                .iter()
                .any(|intent| matches!(intent, PlaylistIntent::RowMenu { .. }))
        );

        test_support::click(&mut harness, Pos2::new(455.0, 96.0));
        assert!(seen(&harness).contains(&PlaylistIntent::AddSongs));

        test_support::click(&mut harness, Pos2::new(570.0, 96.0));
        assert!(seen(&harness).contains(&PlaylistIntent::Reorder));
    }

    #[test]
    fn playlist_options_report_smart_shuffle_rename_and_delete() {
        let lib: Library = test_support::library();
        let model = playlist_model(&lib);
        let mut view = PlaylistViewState::default();
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| {
            playlist(ui, &draw, &no_covers(), &mut view, true)
        });
        harness.run();

        test_support::click(&mut harness, bar_action_center());
        assert!(attic_kit::is_menu_open(&harness.ctx, menu_id()));
        test_support::press(&mut harness, egui::Key::Enter);
        assert!(seen(&harness).contains(&PlaylistIntent::ToggleSmartShuffle));

        test_support::click(&mut harness, bar_action_center());
        test_support::press(&mut harness, egui::Key::ArrowDown);
        test_support::press(&mut harness, egui::Key::Enter);
        assert!(seen(&harness).contains(&PlaylistIntent::Rename));

        test_support::click(&mut harness, bar_action_center());
        test_support::press(&mut harness, egui::Key::ArrowDown);
        test_support::press(&mut harness, egui::Key::ArrowDown);
        test_support::press(&mut harness, egui::Key::Enter);
        assert!(seen(&harness).contains(&PlaylistIntent::Delete));
    }

    #[test]
    fn dragging_a_row_in_reorder_mode_reports_its_indices() {
        let lib: Library = test_support::library();
        let mut model = playlist_model(&lib);
        model.view.reordering = true;
        let titles: Vec<String> = model.songs.iter().map(|song| song.title.clone()).collect();
        let mut view = PlaylistViewState::default();
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| {
            playlist(ui, &draw, &no_covers(), &mut view, true)
        });
        harness.run();
        assert!(seen(&harness).is_empty());

        let from = harness
            .get_all_by_label(&titles[0])
            .last()
            .expect("first row")
            .rect()
            .center();
        let to = harness
            .get_all_by_label(&titles[1])
            .last()
            .expect("second row")
            .rect()
            .center();
        test_support::drag(&mut harness, from, to);
        assert!(
            seen(&harness).contains(&PlaylistIntent::Move { from: 0, to: 1 }),
            "intents: {:?}",
            seen(&harness)
        );
    }

    #[test]
    fn playlist_empty_state_draws() {
        let lib: Library = test_support::library();
        let mut model = playlist_model(&lib);
        model.songs.clear();
        model.controls.keys.clear();
        model.controls.enabled = false;
        model.empty = Some(crate::model::collections::EmptyState {
            title: attic_core::strings::PLAYLIST_EMPTY_TITLE,
            body: attic_core::strings::DESKTOP_PLAYLIST_EMPTY_BODY,
        });
        let mut view = PlaylistViewState::default();
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| {
            playlist(ui, &draw, &no_covers(), &mut view, true)
        });
        harness.run();
        assert!(seen(&harness).is_empty());
    }

    #[test]
    fn playlist_screenshots() {
        let lib: Library = test_support::library();
        let model = playlist_model(&lib);
        let mut view = PlaylistViewState::default();
        match shots::shoot("playlist", 1280.0, 800.0, false, |ui| {
            let _ = playlist(ui, &model, &no_covers(), &mut view, true);
        }) {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for playlist screenshots here: {message}"),
        }
    }
}
