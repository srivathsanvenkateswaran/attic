//! The folder playlist page: a playlist that cannot be edited.

use egui::{Pos2, Ui};

use crate::{
    model::collections::{CollectionState, FolderModel},
    screens::Covers,
};

use super::{Control, Frame, header};

/// What the Folder playlist page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum FolderIntent {
    /// Leave the screen.
    Back,
    /// Play or pause this folder.
    Play,
    /// Play this folder shuffled from its first song.
    Shuffle,
    /// Add every song to a playlist.
    AddToPlaylist,
    /// Play from `index` in the folder's order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
}

fn control(control: Control) -> Option<FolderIntent> {
    match control {
        Control::Play => Some(FolderIntent::Play),
        Control::Shuffle => Some(FolderIntent::Shuffle),
        Control::Add => Some(FolderIntent::AddToPlaylist),
        Control::Radio => None,
    }
}

/// Draw the Folder playlist page. `back` is false beside the Library's list.
pub fn folder(
    ui: &mut Ui,
    model: &FolderModel,
    covers: &dyn Covers,
    back: bool,
) -> Vec<FolderIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone(ui, state, back)
            .into_iter()
            .map(|_| FolderIntent::Back)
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
            |_| Vec::<FolderIntent>::new(),
        );
        if pressed_back {
            out.push(FolderIntent::Back);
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
    out.extend(super::song_list(
        ui,
        &frame,
        ui.make_persistent_id("collections::folder"),
        &model.songs,
        covers,
        None,
        |index, song, row, more| {
            let anchor = row.menu_at.unwrap_or_else(|| more.rect.left_top());
            if row.clicked() {
                Some(FolderIntent::PlayRow {
                    keys: model.controls.keys.clone(),
                    index,
                    context: model.controls.context_name.clone(),
                })
            } else if row.secondary_clicked() || more.clicked() {
                Some(FolderIntent::RowMenu {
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
            self, back_center, folder_model, header_geometry, no_covers, right_click, row_centers,
            seen, sink,
        },
        shots,
    };

    const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

    #[test]
    fn folder_reports_controls_and_rows() {
        let lib: Library = test_support::library();
        let model = folder_model(&lib);
        let geo = header_geometry(
            SIZE,
            true,
            model.header.clone(),
            model.controls.clone(),
            false,
            false,
        );
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| folder(ui, &draw, &no_covers(), true));
        harness.run();
        assert!(seen(&harness).is_empty());

        for (at, expected) in [
            (geo.play.center(), FolderIntent::Play),
            (geo.shuffle.center(), FolderIntent::Shuffle),
            (geo.add.center(), FolderIntent::AddToPlaylist),
            (back_center(), FolderIntent::Back),
        ] {
            test_support::click(&mut harness, at);
            assert!(seen(&harness).contains(&expected), "no {expected:?}");
        }

        let rows = row_centers(model.songs.len(), true);
        test_support::click(&mut harness, rows[0]);
        assert!(seen(&harness).contains(&FolderIntent::PlayRow {
            keys: model.controls.keys.clone(),
            index: 0,
            context: model.controls.context_name.clone(),
        }));
        right_click(&mut harness, rows[1]);
        assert!(
            seen(&harness)
                .iter()
                .any(|intent| matches!(intent, FolderIntent::RowMenu { .. }))
        );
    }

    #[test]
    fn folder_screenshots() {
        let lib: Library = test_support::library();
        let model = folder_model(&lib);
        match shots::shoot("folder-playlist", 1280.0, 800.0, false, |ui| {
            let _ = folder(ui, &model, &no_covers(), true);
        }) {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for folder screenshots here: {message}"),
        }
    }
}
