//! The Album page.

use egui::{Pos2, Ui};

use crate::{
    model::collections::{AlbumModel, CollectionState},
    screens::Covers,
};

use super::{Control, Frame, header};

/// What the Album page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum AlbumIntent {
    /// Leave the screen.
    Back,
    /// Play or pause this album.
    Play,
    /// Play this album shuffled from its start.
    Shuffle,
    /// Add every song to a playlist.
    AddToPlaylist,
    /// Play from `index` in this album's order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
    /// Open the album's artist.
    OpenArtist(String),
}

fn control(control: Control) -> Option<AlbumIntent> {
    match control {
        Control::Play => Some(AlbumIntent::Play),
        Control::Shuffle => Some(AlbumIntent::Shuffle),
        Control::Add => Some(AlbumIntent::AddToPlaylist),
        Control::Radio => None,
    }
}

/// Draw the Album page. `back` is false when it sits beside the Library's list.
pub fn album(ui: &mut Ui, model: &AlbumModel, covers: &dyn Covers, back: bool) -> Vec<AlbumIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone(ui, state, back)
            .into_iter()
            .map(|_| AlbumIntent::Back)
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
            |_| Vec::<AlbumIntent>::new(),
        );
        if pressed_back {
            out.push(AlbumIntent::Back);
        }
        header::controls_intents(&mut out, &response, control);
        if let Some(byline) = &response.byline
            && byline.clicked()
            && let Some(key) = model
                .header
                .byline
                .as_ref()
                .and_then(|byline| byline.open_artist_key.as_ref())
        {
            out.push(AlbumIntent::OpenArtist(key.clone()));
        }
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
        if let Some(byline) = &response.byline
            && byline.clicked()
            && let Some(key) = model
                .header
                .byline
                .as_ref()
                .and_then(|byline| byline.open_artist_key.as_ref())
        {
            out.push(AlbumIntent::OpenArtist(key.clone()));
        }
        ui.add_space(4.0);
    }

    out.extend(super::song_list(
        ui,
        &frame,
        ui.make_persistent_id("collections::album"),
        &model.songs,
        covers,
        Some(&model.footer),
        |index, song, row, more| {
            let anchor = row.menu_at.unwrap_or_else(|| more.rect.left_top());
            if row.clicked() {
                Some(AlbumIntent::PlayRow {
                    keys: model.controls.keys.clone(),
                    index,
                    context: model.controls.context_name.clone(),
                })
            } else if row.secondary_clicked() || more.clicked() {
                Some(AlbumIntent::RowMenu {
                    key: song.key.clone(),
                    anchor,
                })
            } else {
                None
            }
        },
    ));
    out
}

#[cfg(test)]
mod tests {
    use attic_core::Library;

    use super::*;
    use crate::screens::{
        collections::test_support::{
            self, album_model, back_center, header_geometry, no_covers, right_click, row_centers,
            seen, sink,
        },
        shots,
    };

    const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

    fn draw(model: AlbumModel) -> impl FnMut(&mut Ui) -> Vec<AlbumIntent> + 'static {
        move |ui| album(ui, &model, &no_covers(), true)
    }

    #[test]
    fn album_reports_back_controls_byline_and_rows() {
        let lib: Library = test_support::library();
        let model = album_model(&lib);
        let geo = header_geometry(
            SIZE,
            true,
            model.header.clone(),
            model.controls.clone(),
            false,
            false,
        );
        let mut harness = sink(SIZE, draw(model.clone()));
        harness.run();
        assert!(seen(&harness).is_empty());

        for (at, expected) in [
            (geo.play.center(), AlbumIntent::Play),
            (geo.shuffle.center(), AlbumIntent::Shuffle),
            (geo.add.center(), AlbumIntent::AddToPlaylist),
            (back_center(), AlbumIntent::Back),
        ] {
            test_support::click(&mut harness, at);
            assert!(
                seen(&harness).contains(&expected),
                "no {expected:?} at {at:?}"
            );
        }

        let artist_key = model
            .header
            .byline
            .as_ref()
            .and_then(|byline| byline.open_artist_key.clone())
            .expect("the invented album's artist link");
        test_support::click(&mut harness, geo.byline.expect("byline").center());
        assert!(seen(&harness).contains(&AlbumIntent::OpenArtist(artist_key)));

        let rows = row_centers(model.songs.len(), true);
        test_support::click(&mut harness, rows[0]);
        assert!(seen(&harness).contains(&AlbumIntent::PlayRow {
            keys: model.controls.keys.clone(),
            index: 0,
            context: model.controls.context_name.clone(),
        }));
        right_click(&mut harness, rows[1]);
        assert!(
            seen(&harness)
                .iter()
                .any(|intent| matches!(intent, AlbumIntent::RowMenu { .. })),
            "intents: {:?}",
            seen(&harness)
        );
    }

    #[test]
    fn album_drawn_beside_the_library_has_no_back() {
        let lib: Library = test_support::library();
        let model = album_model(&lib);
        let mut harness = sink(SIZE, move |ui| album(ui, &model, &no_covers(), false));
        harness.run();
        assert!(seen(&harness).is_empty());
    }

    #[test]
    fn album_screenshots() {
        let lib: Library = test_support::library();
        let model = album_model(&lib);
        for (width, height, dark, name) in [
            (1280.0, 800.0, false, "album"),
            (1280.0, 800.0, true, "album"),
            (960.0, 640.0, false, "album-960"),
        ] {
            match shots::shoot(name, width, height, dark, |ui| {
                let _ = album(ui, &model, &no_covers(), true);
            }) {
                Ok(path) => assert!(path.exists(), "{path:?}"),
                Err(message) => eprintln!("no GPU for album screenshots here: {message}"),
            }
        }
    }
}
