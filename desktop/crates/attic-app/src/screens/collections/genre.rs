//! The Genre page.

use egui::{Pos2, Ui};

use crate::{
    model::collections::{CollectionSong, CollectionState, GenreModel},
    route::Route,
    screens::Covers,
};

use super::{Control, Frame, header};

/// What the Genre page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum GenreIntent {
    /// Leave the screen.
    Back,
    /// Play or pause this genre.
    Play,
    /// Play this genre shuffled from its first song.
    Shuffle,
    /// Add every song of the genre to a playlist.
    AddToPlaylist,
    /// Start radio from this genre.
    Radio,
    /// Play from `index` in the genre's library order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
    /// Open one of the genre's albums.
    OpenAlbum(Route),
}

fn control(control: Control) -> Option<GenreIntent> {
    match control {
        Control::Play => Some(GenreIntent::Play),
        Control::Shuffle => Some(GenreIntent::Shuffle),
        Control::Add => Some(GenreIntent::AddToPlaylist),
        Control::Radio => Some(GenreIntent::Radio),
    }
}

/// Draw the Genre page. `back` is false beside the Library's list.
pub fn genre(ui: &mut Ui, model: &GenreModel, covers: &dyn Covers, back: bool) -> Vec<GenreIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone::gone_with(ui, state, back, attic_kit::Symbol::QueueMusic)
            .into_iter()
            .map(|_| GenreIntent::Back)
            .collect();
    }
    if matches!(model.state, CollectionState::Loading) {
        if back {
            let mut bar_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()));
            if header::bar(&mut bar_ui, true, |_| {}).back {
                out.push(GenreIntent::Back);
            }
        }
        attic_kit::loading_state(ui, ui.make_persistent_id("collections::genre::loading"));
        return out;
    }
    let frame = Frame::new(ui.available_width(), back);
    let radio = model.radio.as_ref();
    let geo = header::geometry(
        ui,
        &frame,
        &model.header,
        &model.controls,
        radio.is_some(),
        false,
    );
    if frame.two_panes {
        let (response, bar_out, pressed_back) = header::start(
            ui,
            &frame,
            &geo,
            &model.header,
            &model.controls,
            covers,
            radio,
            None,
            back,
            |ui| {
                if attic_kit::icon_button(
                    ui,
                    attic_kit::Symbol::PlaylistAdd,
                    &model.add_to_playlist_cd,
                    attic_kit::IconButtonOpts::default(),
                )
                .clicked()
                {
                    vec![GenreIntent::AddToPlaylist]
                } else {
                    Vec::new()
                }
            },
        );
        if pressed_back {
            out.push(GenreIntent::Back);
        }
        out.extend(bar_out);
        header::controls_intents(&mut out, &response, control);
    } else {
        let response = header::row_card(
            ui,
            &frame,
            &model.header,
            &model.controls,
            covers,
            radio,
            None,
        );
        header::controls_intents(&mut out, &response, control);
        ui.add_space(4.0);
    }

    out.extend(super::list_scroll(
        ui,
        &frame,
        ui.make_persistent_id("collections::genre"),
        |ui| {
            let mut out = Vec::new();
            if !model.albums.is_empty() {
                attic_kit::section_header(ui, model.albums_header, None, None::<fn(&mut Ui)>);
                attic_kit::tile_grid(ui, &model.albums, frame.tile_columns, |ui, album| {
                    let texture = album
                        .cover
                        .as_ref()
                        .and_then(|key| covers.texture(key, ui.available_width()));
                    if attic_kit::tile(
                        ui,
                        &album.title,
                        Some(&album.subtitle),
                        attic_kit::TileOpts::default(),
                        |ui, width| {
                            attic_kit::cover(
                                ui,
                                texture,
                                Some(width),
                                attic_kit::CoverShape::BySize,
                            );
                        },
                    )
                    .clicked()
                    {
                        out.push(GenreIntent::OpenAlbum(album.destination.clone()));
                    }
                });
                attic_kit::section_header(ui, model.songs_header, None, None::<fn(&mut Ui)>);
            }
            out.extend(rows(
                ui,
                &frame,
                &model.songs,
                covers,
                &model.controls.keys,
                &model.controls.context_name,
            ));
            out
        },
    ));
    out
}

fn rows(
    ui: &mut Ui,
    frame: &Frame,
    songs: &[CollectionSong],
    covers: &dyn Covers,
    keys: &[String],
    context: &str,
) -> Vec<GenreIntent> {
    let mut out = Vec::new();
    attic_kit::column_group_items(
        ui,
        songs,
        frame.row_columns,
        attic_kit::SONG_ROW_HEIGHT,
        |ui, index, song| {
            let mut more = ui.allocate_response(egui::Vec2::ZERO, egui::Sense::hover());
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
                out.push(GenreIntent::PlayRow {
                    keys: keys.to_vec(),
                    index,
                    context: context.to_string(),
                });
            } else if row.secondary_clicked() || more.clicked() {
                out.push(GenreIntent::RowMenu {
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
    use attic_core::{Library, strings};
    use egui::Pos2;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::{
        model::collections::{GoneKind, GoneState},
        screens::{
            collections::test_support::{
                self, album_tile, back_center, bar_action_center, genre_model, header_geometry,
                no_covers, right_click, seen, sink,
            },
            shots,
        },
    };

    const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

    fn model(lib: &Library) -> GenreModel {
        let mut model = genre_model(lib);
        model.albums = vec![album_tile(lib)];
        model
    }

    #[test]
    fn genre_reports_controls_radio_rows_and_an_album() {
        let lib: Library = test_support::library();
        let model = model(&lib);
        let radio = model.radio.as_ref();
        let geo = header_geometry(
            SIZE,
            true,
            model.header.clone(),
            model.controls.clone(),
            radio.is_some(),
            false,
        );
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| genre(ui, &draw, &no_covers(), true));
        harness.run();
        assert!(seen(&harness).is_empty());

        for (at, expected) in [
            (geo.play.center(), GenreIntent::Play),
            (geo.shuffle.center(), GenreIntent::Shuffle),
            (geo.radio.expect("radio").center(), GenreIntent::Radio),
            (bar_action_center(), GenreIntent::AddToPlaylist),
            (back_center(), GenreIntent::Back),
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
        assert!(seen(&harness).contains(&GenreIntent::PlayRow {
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
                .any(|intent| matches!(intent, GenreIntent::RowMenu { .. }))
        );

        test_support::click(&mut harness, Pos2::new(430.0, 260.0));
        assert!(
            seen(&harness)
                .iter()
                .any(|intent| matches!(intent, GenreIntent::OpenAlbum(_)))
        );
    }

    #[test]
    fn genre_loading_and_gone_states_draw() {
        let lib: Library = test_support::library();
        let mut model = model(&lib);
        model.state = CollectionState::Loading;
        let loading = model.clone();
        let mut harness = sink(SIZE, move |ui| genre(ui, &loading, &no_covers(), true));
        harness.run();
        assert!(seen(&harness).is_empty());

        model.state = CollectionState::Gone(GoneState {
            kind: GoneKind::Playlist,
            title: strings::COLLECTION_GENRE_GONE,
            body: strings::DESKTOP_COLLECTION_GONE_BODY,
            back: strings::BACK,
        });
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| genre(ui, &draw, &no_covers(), true));
        harness.run();
        test_support::click(&mut harness, Pos2::new(36.0, 32.0));
        assert!(seen(&harness).contains(&GenreIntent::Back));
    }

    #[test]
    fn genre_screenshots() {
        let lib: Library = test_support::library();
        let model = model(&lib);
        match shots::shoot("genre", 1280.0, 800.0, false, |ui| {
            let _ = genre(ui, &model, &no_covers(), true);
        }) {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for genre screenshots here: {message}"),
        }
    }
}
