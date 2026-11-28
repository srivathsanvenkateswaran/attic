//! The Favourites page.

use attic_core::strings;
use egui::{Align, Pos2, Ui};

use crate::{
    model::collections::{CollectionState, LikedModel},
    screens::Covers,
};

use super::{Control, Frame, header};

/// What the Favourites page reports to the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum LikedIntent {
    /// Leave the screen.
    Back,
    /// Play or pause Favourites.
    Play,
    /// Play Favourites shuffled from the newest like.
    Shuffle,
    /// Add every liked song to a playlist.
    AddToPlaylist,
    /// Play from `index` in the liked order.
    PlayRow {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open a song's menu at `anchor`.
    RowMenu { key: String, anchor: Pos2 },
    /// Toggle smart shuffle from the options menu.
    ToggleSmartShuffle,
}

fn control(control: Control) -> Option<LikedIntent> {
    match control {
        Control::Play => Some(LikedIntent::Play),
        Control::Shuffle => Some(LikedIntent::Shuffle),
        Control::Add => Some(LikedIntent::AddToPlaylist),
        Control::Radio => None,
    }
}

fn menu_id() -> egui::Id {
    egui::Id::NULL.with("collections::liked::menu")
}

/// Draw the Favourites page. `back` is false beside the Library's list.
pub fn favourites(
    ui: &mut Ui,
    model: &LikedModel,
    covers: &dyn Covers,
    back: bool,
) -> Vec<LikedIntent> {
    let mut out = Vec::new();
    if let CollectionState::Gone(state) = &model.state {
        return super::gone(ui, state, back)
            .into_iter()
            .map(|_| LikedIntent::Back)
            .collect();
    }
    if matches!(model.state, CollectionState::Loading) {
        return out;
    }
    let frame = Frame::new(ui.available_width(), back);
    let show_menu = model.menu_available && (frame.two_panes || back);
    let geo = header::geometry(
        ui,
        &frame,
        &model.header,
        &model.controls,
        false,
        show_menu && frame.two_panes,
    );
    let mut menu_anchor: Option<egui::Rect> = None;
    if frame.two_panes {
        let (response, bar_out, pressed_back) = header::start(
            ui,
            &frame,
            &geo,
            &model.header,
            &model.controls,
            covers,
            None,
            show_menu.then_some(model.options_cd),
            back,
            |ui| {
                if !show_menu {
                    return Vec::<LikedIntent>::new();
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
                        attic_kit::MenuAnchor::Under(opened.rect, egui::Align::Max),
                    );
                }
                menu_anchor = Some(opened.rect);
                Vec::<LikedIntent>::new()
            },
        );
        if pressed_back {
            out.push(LikedIntent::Back);
        }
        let _: Vec<LikedIntent> = bar_out;
        header::controls_intents(&mut out, &response, control);
    } else {
        let response = header::row_card(
            ui,
            &frame,
            &model.header,
            &model.controls,
            covers,
            None,
            show_menu.then_some(model.options_cd),
        );
        header::controls_intents(&mut out, &response, control);
        if show_menu && let Some(button) = &response.menu {
            if button.clicked() {
                attic_kit::open_menu(
                    ui.ctx(),
                    menu_id(),
                    attic_kit::MenuAnchor::Under(button.rect, egui::Align::Max),
                );
            }
            menu_anchor = Some(button.rect);
        }
        ui.add_space(4.0);
    }
    draw_menu(ui, &model.controls, menu_anchor, &mut out);

    if let Some(empty) = &model.empty {
        super::list_scroll(
            ui,
            &frame,
            ui.make_persistent_id("collections::liked::empty"),
            |ui| {
                header::empty(ui, empty.title, empty.body);
                Vec::<LikedIntent>::new()
            },
        );
        return out;
    }
    out.extend(super::song_list(
        ui,
        &frame,
        ui.make_persistent_id("collections::liked"),
        &model.songs,
        covers,
        None,
        |index, song, row, more| {
            let anchor = row.menu_at.unwrap_or_else(|| more.rect.left_top());
            if row.clicked() {
                Some(LikedIntent::PlayRow {
                    keys: model.controls.keys.clone(),
                    index,
                    context: model.controls.context_name.clone(),
                })
            } else if row.secondary_clicked() || more.clicked() {
                Some(LikedIntent::RowMenu {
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

fn draw_menu(
    ui: &mut Ui,
    controls: &crate::model::collections::PlayControls,
    anchor: Option<egui::Rect>,
    out: &mut Vec<LikedIntent>,
) {
    let Some(anchor) = anchor else {
        return;
    };
    let checked = controls.smart_shuffle;
    attic_kit::menu(
        ui,
        menu_id(),
        attic_kit::MenuAnchor::Under(anchor, Align::Max),
        |menu| {
            if menu.item(attic_kit::MenuItem {
                symbol: Some(attic_kit::Symbol::ShuffleOn),
                label: strings::COLLECTION_SMART_SHUFFLE,
                danger: false,
                checked,
                shortcut: None,
                enabled: true,
            }) {
                out.push(LikedIntent::ToggleSmartShuffle);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use attic_core::Library;

    use super::*;
    use crate::screens::{
        collections::test_support::{
            self, back_center, bar_action_center, header_geometry, liked_model, no_covers,
            right_click, row_centers, seen, sink,
        },
        shots,
    };

    const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

    #[test]
    fn favourites_reports_controls_rows_and_smart_shuffle() {
        let lib: Library = test_support::library();
        let model = liked_model(&lib);
        let geo = header_geometry(
            SIZE,
            true,
            model.header.clone(),
            model.controls.clone(),
            false,
            true,
        );
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| favourites(ui, &draw, &no_covers(), true));
        harness.run();
        assert!(seen(&harness).is_empty());

        for (at, expected) in [
            (geo.play.center(), LikedIntent::Play),
            (geo.shuffle.center(), LikedIntent::Shuffle),
            (geo.add.center(), LikedIntent::AddToPlaylist),
            (back_center(), LikedIntent::Back),
        ] {
            test_support::click(&mut harness, at);
            assert!(seen(&harness).contains(&expected), "no {expected:?}");
        }

        let rows = row_centers(model.songs.len(), true);
        test_support::click(&mut harness, rows[0]);
        assert!(seen(&harness).contains(&LikedIntent::PlayRow {
            keys: model.controls.keys.clone(),
            index: 0,
            context: model.controls.context_name.clone(),
        }));
        right_click(&mut harness, rows[1]);
        assert!(
            seen(&harness)
                .iter()
                .any(|intent| matches!(intent, LikedIntent::RowMenu { .. }))
        );

        test_support::click(&mut harness, bar_action_center());
        assert!(attic_kit::is_menu_open(&harness.ctx, menu_id()));
        test_support::press(&mut harness, egui::Key::Enter);
        assert!(seen(&harness).contains(&LikedIntent::ToggleSmartShuffle));
    }

    #[test]
    fn favourites_reports_the_empty_state() {
        let lib: Library = test_support::library();
        let mut model = liked_model(&lib);
        model.songs.clear();
        model.controls.keys.clear();
        model.controls.enabled = false;
        model.menu_available = false;
        model.empty = Some(crate::model::collections::EmptyState {
            title: attic_core::strings::FAVOURITES_EMPTY_TITLE,
            body: attic_core::strings::DESKTOP_FAVOURITES_EMPTY_BODY,
        });
        let draw = model.clone();
        let mut harness = sink(SIZE, move |ui| favourites(ui, &draw, &no_covers(), true));
        harness.run();
        assert!(seen(&harness).is_empty());
    }

    #[test]
    fn favourites_screenshots() {
        let lib: Library = test_support::library();
        let model = liked_model(&lib);
        match shots::shoot("favourites", 1280.0, 800.0, false, |ui| {
            let _ = favourites(ui, &model, &no_covers(), true);
        }) {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for favourites screenshots here: {message}"),
        }
    }
}
