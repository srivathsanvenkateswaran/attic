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
