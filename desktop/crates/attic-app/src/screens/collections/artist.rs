//! The Artist page.

use attic_core::strings;
use egui::{Pos2, Ui};

use crate::{
    model::collections::{ArtistModel, CollectionSong, CollectionState},
    route::Route,
    screens::Covers,
};

use super::{Control, Frame, header};

/// What the Artist page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum ArtistIntent {
    /// Leave the screen.
    Back,
    /// Play or pause this artist.
    Play,
    /// Play this artist shuffled from the top song.
    Shuffle,
    /// Add every song to a playlist.
    AddToPlaylist,
    /// Play from `index` in Top songs, then All songs order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
    /// Open one of the artist's albums.
    OpenAlbum(Route),
}

fn control(control: Control) -> Option<ArtistIntent> {
    match control {
        Control::Play => Some(ArtistIntent::Play),
        Control::Shuffle => Some(ArtistIntent::Shuffle),
        Control::Add => Some(ArtistIntent::AddToPlaylist),
        Control::Radio => None,
    }
}

/// Draw the Artist page. `back` is false when it sits beside the Library's list.
pub fn artist(
    ui: &mut Ui,
    model: &ArtistModel,
    covers: &dyn Covers,
    back: bool,
) -> Vec<ArtistIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone(ui, state, back)
            .into_iter()
            .map(|_| ArtistIntent::Back)
            .collect();
    }
    if matches!(model.state, CollectionState::Loading) {
        return out;
    }
    let frame = Frame::new(ui.available_width(), back);
    let geo = header::geometry(ui, &frame, &model.header, &model.controls, false, false);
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
            |_| Vec::<ArtistIntent>::new(),
        );
        if pressed_back {
            out.push(ArtistIntent::Back);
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
            None,
        );
        header::controls_intents(&mut out, &response, control);
        ui.add_space(4.0);
    }

    let top_count = model.top_count.min(model.songs.len());
    let rest = &model.songs[top_count..];
    let keys = &model.controls.keys;
    let context = &model.controls.context_name;
    out.extend(super::list_scroll(
        ui,
        &frame,
        ui.make_persistent_id("collections::artist"),
        |ui| {
            let mut out = Vec::new();
            if top_count > 0 {
                if frame.two_panes && frame.gap() < 12.0 {
                    attic_kit::trim_top(ui, 16.0, |ui| {
                        attic_kit::section_header(
                            ui,
                            strings::ARTIST_TOP_SONGS,
                            None,
                            None::<fn(&mut Ui)>,
                        );
                    });
                } else {
                    attic_kit::section_header(
                        ui,
                        strings::ARTIST_TOP_SONGS,
                        None,
                        None::<fn(&mut Ui)>,
                    );
                }
                out.extend(rows(
                    ui,
                    &frame,
                    &model.songs[..top_count],
                    0,
                    covers,
                    keys,
                    context,
                ));
            }
            if !model.albums.is_empty() {
                attic_kit::section_header(ui, strings::ARTIST_ALBUMS, None, None::<fn(&mut Ui)>);
                attic_kit::tile_grid(ui, &model.albums, frame.tile_columns, |ui, album| {
                    let texture = album
                        .cover
                        .as_ref()
                        .and_then(|key| covers.texture(key, ui.available_width()));
                    let opened = attic_kit::tile(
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
                    .clicked();
                    if opened {
                        out.push(ArtistIntent::OpenAlbum(album.destination.clone()));
                    }
                });
                ui.add_space(space_between_sections());
            }
            if !rest.is_empty() {
                attic_kit::section_header(ui, strings::ARTIST_ALL_SONGS, None, None::<fn(&mut Ui)>);
                out.extend(rows(ui, &frame, rest, top_count, covers, keys, context));
            }
            out
        },
    ));
    out
}

fn space_between_sections() -> f32 {
    attic_kit::shapes::GROUP_SPACING
}

fn rows(
    ui: &mut Ui,
    frame: &Frame,
    songs: &[CollectionSong],
    offset: usize,
    covers: &dyn Covers,
    keys: &[String],
    context: &str,
) -> Vec<ArtistIntent> {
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
                out.push(ArtistIntent::PlayRow {
                    keys: keys.to_vec(),
                    index: offset + index,
                    context: context.to_string(),
                });
            } else if row.secondary_clicked() || more.clicked() {
                out.push(ArtistIntent::RowMenu {
                    key: song.key.clone(),
                    anchor,
                });
            }
        },
    );
    out
}
