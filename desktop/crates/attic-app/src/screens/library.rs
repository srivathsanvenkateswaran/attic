//! Library (desktop/DESIGN.md, Screens): the filters, the list-and-detail panes and Songs.
//!
//! A pure view. It draws `LibraryModel` with the kit and returns what the person did. The shell
//! owns `LibraryViewState`, the little visual state the pinned bar needs between frames.

use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, COLLECTION_ROW_HEIGHT, ChipOpts, CollectionRowOpts,
    CornerRadii, CoverShape, MenuAnchor, MenuItem, SONG_ROW_HEIGHT, SongRowOpts, Symbol, TextStyle,
    TileOpts, ToggleOpts, artist_cover, button, chip_row, collection_row, column_group_items,
    cover, extended_fab, favourites_art, filter_chip, icon_button, list_label, menu, mosaic,
    open_menu, root_app_bar, row_columns, row_more_button, scheme, scroll_area, scrolled_fraction,
    secondary_text, shapes, song_row, space, split_button, text_width, tile, tile_columns,
    tile_grid, tile_height, toggle_button,
};
use egui::{Align, Id, Layout, Pos2, Rect, Role, Ui, UiBuilder, WidgetInfo, pos2, vec2};

use crate::{
    model::library::{LibraryArt, LibraryFilter, LibraryItem, LibraryKind, LibraryModel, SongSort},
    route::{Route, Tab},
    screens::Covers,
    services::library::CoverKey,
};

/// What a Library interaction asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum LibraryIntent {
    /// Select a destination tab. The bar's search button asks for Search.
    Tab(Tab),
    /// Push Settings.
    OpenSettings,
    /// Toggle a filter chip; `None` clears the filter.
    Filter(Option<LibraryFilter>),
    /// Step Title, Artist, Recently added, Title.
    CycleSort,
    /// Choose a sort from the split button's menu.
    SetSort(SongSort),
    /// Switch between the list and the grid.
    ToggleGrid,
    /// Open an item in the detail pane.
    Select(String),
    /// Open a collection as its own screen.
    Open(Route),
    /// Play the songs in `keys` from `index`, under `context`.
    Play {
        /// Every key in the page's play order.
        keys: Vec<String>,
        /// Where the tapped song sits in that order.
        index: usize,
        /// The queue's context name.
        context: &'static str,
    },
    /// Play every song shuffled, under `context`.
    ShuffleAll {
        /// Every key on the page, before shuffling.
        keys: Vec<String>,
        /// The queue's context name.
        context: &'static str,
    },
    /// Open the new-playlist name dialog.
    NewPlaylist,
    /// Open a song's menu at the pointer, or at the row's end edge from the keyboard.
    RowMenu {
        /// The song's library key.
        key: String,
        /// Where the menu opens.
        anchor: Pos2,
    },
}

/// Visual state the shell keeps for the Library. The pinned bar and the sort menu read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LibraryViewState {
    /// The visible list's scroll, from 0 to 1 over the first 48 points.
    pub scrolled: f32,
}

// Component-local measures from DESIGN.md's Library section, where the kit has no component. Sizes
// with a token use the token instead.
/// The width reserved for the new-playlist button at a pane's end edge.
const FAB_SLOT: f32 = 240.0;
/// How much a shown new-playlist button adds under a list: its 56 point height, the 12 point gap
/// above the pane's edge, and four points so the last row clears it at full scroll.
const FAB_CLEARANCE: f32 = 72.0;
/// The fixed halves of the kit's split button; only its label is measured here.
const SORT_SPLIT_FIXED: f32 = 16.0 + 20.0 + 8.0 + 12.0 + shapes::GROUP_GAP + 42.0;
/// The open tile's bed, from DESIGN.md's Library grid.
const TILE_BED_PAD: f32 = 6.0;
const TILE_BED_RADIUS: f32 = 24.0;

fn sort_menu_id() -> Id {
    Id::NULL.with("attic_library_sort_menu")
}

/// Draw the Library into the content area. `detail` draws the open collection beside the list;
/// it is left alone when the list takes the whole pane.
pub fn show(
    ui: &mut Ui,
    model: &LibraryModel,
    covers: &dyn Covers,
    view_state: &mut LibraryViewState,
    detail: impl FnOnce(&mut Ui),
) -> Vec<LibraryIntent> {
    let width = ui.available_width();
    let height = ui.available_height();
    let songs = model.view.filter == Some(LibraryFilter::Songs);
    let two_panes = width >= 1000.0
        && width > height
        && !songs
        && !model.sections_empty
        && model.selected_id.is_some();

    if two_panes {
        let outer = ui.available_rect_before_wrap();
        let list_rect = Rect::from_min_max(
            outer.min,
            pos2(
                outer.min.x + space::LIST_PANE.min(outer.width()),
                outer.max.y,
            ),
        );
        let detail_rect = Rect::from_min_max(pos2(list_rect.max.x, outer.min.y), outer.max);
        let mut list_ui = ui.new_child(UiBuilder::new().max_rect(list_rect));
        let intents = draw_pane(
            &mut list_ui,
            model,
            covers,
            view_state,
            list_rect.width(),
            true,
        );
        let mut detail_ui = ui.new_child(UiBuilder::new().max_rect(detail_rect));
        detail(&mut detail_ui);
        ui.advance_cursor_after_rect(outer);
        intents
    } else {
        draw_pane(ui, model, covers, view_state, width, false)
    }
}

fn draw_pane(
    ui: &mut Ui,
    model: &LibraryModel,
    covers: &dyn Covers,
    view_state: &mut LibraryViewState,
    pane: f32,
    with_detail: bool,
) -> Vec<LibraryIntent> {
    let mut intents = Vec::new();
    let scrolled = view_state.scrolled;

    root_app_bar(ui, model.title, scrolled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if icon_button(ui, Symbol::Search, model.search_cd, Default::default()).clicked() {
                intents.push(LibraryIntent::Tab(Tab::Search));
            }
            let grid_on = model.view.grid && model.grid_enabled;
            let opts = ToggleOpts {
                enabled: model.grid_enabled,
                ..ToggleOpts::default()
            };
            if toggle_button(ui, Symbol::GridView, grid_on, model.grid_cd, opts).clicked() {
                intents.push(LibraryIntent::ToggleGrid);
            }
            if icon_button(ui, Symbol::Settings, model.settings_cd, Default::default()).clicked() {
                intents.push(LibraryIntent::OpenSettings);
            }
        });
    });

    let band = ui.available_rect_before_wrap();
    let band_t = attic_kit::animate_effects(
        ui.ctx(),
        Id::NULL.with("attic_library_chip_band"),
        if scrolled > 0.5 { 1.0 } else { 0.0 },
    );
    if band_t > 0.0 {
        let container = scheme(ui).surface_container;
        let container = egui::Color32::from_rgba_unmultiplied(
            container.r(),
            container.g(),
            container.b(),
            (container.a() as f32 * band_t).round() as u8,
        );
        ui.painter().rect_filled(
            Rect::from_min_max(
                band.min,
                pos2(
                    band.max.x,
                    band.min.y + attic_kit::foundation::state::LAYOUT_BOX + space::GROUP_SPACING,
                ),
            ),
            0.0,
            container,
        );
    }
    inset_chips(ui, |ui| {
        for chip in &model.chips {
            if filter_chip(ui, chip.label, chip.selected, ChipOpts::default()).clicked() {
                intents.push(LibraryIntent::Filter(
                    (!chip.selected).then_some(chip.filter),
                ));
            }
        }
    });
    ui.add_space(space::GROUP_SPACING);

    if model.view.filter == Some(LibraryFilter::Songs) {
        draw_songs(ui, model, covers, view_state, pane, &mut intents);
    } else if model.view.grid {
        draw_grid(
            ui,
            model,
            covers,
            view_state,
            pane,
            with_detail,
            &mut intents,
        );
    } else {
        draw_sections(
            ui,
            model,
            covers,
            view_state,
            pane,
            with_detail,
            &mut intents,
        );
    }
    intents
}

/// Draw the chip band in a child shifted to the page margin. The kit's row carries 16 points at
/// each end, so 8 more lines its first chip up with the title and the list rows at 24.
fn inset_chips(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let outer = ui.available_rect_before_wrap();
    let inner = Rect::from_min_max(
        pos2(outer.min.x + shapes::SMALL, outer.min.y),
        pos2(outer.max.x - shapes::SMALL, outer.max.y),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
    chip_row(&mut child, add);
    let used = (child.cursor().min.y - outer.min.y).max(0.0);
    ui.add_space(used);
}

/// Draw `add` in a child shifted to the page margin, then carry only its used height back to the
/// caller. The kit's column groups carry 16 points at each end, so 8 more reaches the page's 24;
/// beside the detail pane the group's 16 is already the gap to that pane.
fn inset_rows(ui: &mut Ui, with_detail: bool, add: impl FnOnce(&mut Ui)) {
    let outer = ui.available_rect_before_wrap();
    let mut inner = outer;
    inner.min.x += shapes::SMALL;
    if !with_detail {
        inner.max.x -= shapes::SMALL;
    }
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
    add(&mut child);
    let used = (child.cursor().min.y - outer.min.y).max(0.0);
    ui.add_space(used);
}

/// Draw `add` in a child inset by the page margin on both sides, then carry its used height back.
/// The grid's cells and the Songs shuffle button use it.
fn inset_page(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let outer = ui.available_rect_before_wrap();
    let inner = Rect::from_min_max(
        pos2(outer.min.x + space::PAGE_MARGIN, outer.min.y),
        pos2(outer.max.x - space::PAGE_MARGIN, outer.max.y),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
    add(&mut child);
    let used = (child.cursor().min.y - outer.min.y).max(0.0);
    ui.add_space(used);
}

fn bottom_clearance(model: &LibraryModel) -> f32 {
    let dock = if model.current_key.is_some() {
        space::DOCK_CLEARANCE + space::PLAYER_BAR
    } else {
        space::DOCK_CLEARANCE
    };
    dock + if model.show_new_playlist {
        FAB_CLEARANCE
    } else {
        0.0
    }
}

fn draw_songs(
    ui: &mut Ui,
    model: &LibraryModel,
    covers: &dyn Covers,
    view_state: &mut LibraryViewState,
    pane: f32,
    intents: &mut Vec<LibraryIntent>,
) {
    ui.add_space(shapes::EXTRA_SMALL);
    // A full-width button takes all the width it is given, so it gets a child inset at both
    // ends; trailing space after it would push the page wider than the window.
    inset_page(ui, |ui| {
        let opts = ButtonOpts {
            variant: ButtonVariant::Filled,
            size: ButtonSize::Medium,
            leading: Some(Symbol::Shuffle),
            fill_width: true,
            ..ButtonOpts::default()
        };
        if button(ui, model.shuffle_all_cd, opts).clicked() {
            intents.push(LibraryIntent::ShuffleAll {
                keys: model.play_keys.clone(),
                context: model.context_name,
            });
        }
    });
    ui.add_space(space::GROUP_SPACING);

    let sort_width = SORT_SPLIT_FIXED + text_width(ui, TextStyle::Button, model.sort_label);
    let count_width = text_width(ui, TextStyle::Button, &model.songs_count);
    ui.horizontal(|ui| {
        // The gap before the sort button is measured here, so no item spacing is added to it.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(space::PAGE_MARGIN + space::COMPONENT_MARGIN);
        secondary_text(ui, TextStyle::Button, &model.songs_count);
        let used = space::PAGE_MARGIN + space::COMPONENT_MARGIN + count_width;
        ui.add_space((pane - space::PAGE_MARGIN - sort_width - used).max(0.0));
        let split = split_button(ui, model.sort_label, model.sort_menu_cd, Some(Symbol::Sort));
        let anchor = MenuAnchor::Under(split.action.rect.union(split.menu.rect), Align::Max);
        if split.action.clicked() {
            intents.push(LibraryIntent::CycleSort);
        }
        if split.menu.clicked() {
            open_menu(ui.ctx(), sort_menu_id(), anchor);
        }
        menu(ui, sort_menu_id(), anchor, |items| {
            for option in &model.sort_options {
                let item = MenuItem {
                    symbol: option.selected.then_some(Symbol::Check),
                    label: option.label,
                    checked: Some(option.selected),
                    ..MenuItem::new("")
                };
                if items.item(item) {
                    intents.push(LibraryIntent::SetSort(option.sort));
                }
            }
        });
    });
    ui.add_space(space::CHIP_GAP);

    let output = scroll_area(
        ui,
        Id::NULL.with("attic_library_songs"),
        Default::default(),
        |ui| {
            inset_rows(ui, false, |ui| {
                column_group_items(
                    ui,
                    &model.songs,
                    row_columns(pane),
                    SONG_ROW_HEIGHT,
                    |ui, _, song| {
                        let art = song
                            .cover
                            .as_ref()
                            .and_then(|key| covers.texture(key, 48.0));
                        let trailing = |ui: &mut Ui| {
                            let more = row_more_button(ui, &song.title);
                            if more.clicked() {
                                intents.push(LibraryIntent::RowMenu {
                                    key: song.key.clone(),
                                    anchor: more.rect.left_bottom(),
                                });
                            }
                        };
                        let row = song_row(
                            ui,
                            &song.title,
                            &song.artist,
                            attic_kit::RowLead::Cover(art),
                            SongRowOpts {
                                current: song.current,
                                playing: song.playing,
                                has_menu: true,
                                ..SongRowOpts::default()
                            },
                            trailing,
                        );
                        if row.clicked() {
                            intents.push(LibraryIntent::Play {
                                keys: model.play_keys.clone(),
                                index: song.index,
                                context: model.context_name,
                            });
                        }
                        if row.secondary_clicked() {
                            let anchor =
                                row.menu_at.unwrap_or(pos2(row.rect.min.x, row.rect.max.y));
                            intents.push(LibraryIntent::RowMenu {
                                key: song.key.clone(),
                                anchor,
                            });
                        }
                    },
                );
            });
            ui.add_space(bottom_clearance(model));
        },
    );
    view_state.scrolled = scrolled_fraction(output.offset);
}

fn draw_sections(
    ui: &mut Ui,
    model: &LibraryModel,
    covers: &dyn Covers,
    view_state: &mut LibraryViewState,
    pane: f32,
    with_detail: bool,
    intents: &mut Vec<LibraryIntent>,
) {
    let output = scroll_area(
        ui,
        Id::NULL.with("attic_library_list"),
        Default::default(),
        |ui| {
            let columns = if with_detail { 1 } else { row_columns(pane) };
            for (index, section) in model.sections.iter().enumerate() {
                if let Some(label) = section.label {
                    list_label(ui, label);
                } else if index > 0 {
                    ui.add_space(space::GROUP_SPACING);
                }
                inset_rows(ui, with_detail, |ui| {
                    column_group_items(
                        ui,
                        &section.items,
                        columns,
                        COLLECTION_ROW_HEIGHT,
                        |ui, _, item| {
                            let selected = model.selected_id.as_deref() == Some(item.id.as_str());
                            let row = collection_row(
                                ui,
                                &item.title,
                                &item.subtitle,
                                CollectionRowOpts {
                                    selected,
                                    ..CollectionRowOpts::default()
                                },
                                |ui| draw_item_art(ui, item, covers, Some(56.0)),
                                None::<fn(&mut Ui)>,
                            );
                            row.widget_info(|| {
                                WidgetInfo::labeled(Role::Button, true, item.title.clone())
                            });
                            if row.clicked() {
                                if with_detail {
                                    intents.push(LibraryIntent::Select(item.id.clone()));
                                } else {
                                    intents.push(LibraryIntent::Open(item.destination.clone()));
                                }
                            }
                        },
                    );
                });
            }
            ui.add_space(bottom_clearance(model));
        },
    );
    view_state.scrolled = scrolled_fraction(output.offset);
    draw_new_playlist_button(ui, model, view_state, with_detail, intents);
}

fn draw_grid(
    ui: &mut Ui,
    model: &LibraryModel,
    covers: &dyn Covers,
    view_state: &mut LibraryViewState,
    pane: f32,
    with_detail: bool,
    intents: &mut Vec<LibraryIntent>,
) {
    let output = scroll_area(
        ui,
        Id::NULL.with("attic_library_grid"),
        Default::default(),
        |ui| {
            inset_page(ui, |ui| {
                for section in &model.sections {
                    if let Some(label) = section.label {
                        ui.add_space(shapes::EXTRA_SMALL);
                        secondary_text(ui, TextStyle::Button, label);
                        ui.add_space(space::GRID_ROW_GAP);
                    }
                    tile_grid(ui, &section.items, tile_columns(pane), |ui, item| {
                        let selected = model.selected_id.as_deref() == Some(item.id.as_str());
                        if selected {
                            let cell = ui.available_width();
                            let bed = Rect::from_min_size(
                                ui.cursor().min,
                                vec2(cell, tile_height(cell, 1, true)),
                            )
                            .expand2(vec2(TILE_BED_PAD, TILE_BED_PAD));
                            ui.painter().rect_filled(
                                bed,
                                CornerRadii::same(TILE_BED_RADIUS).to_egui(),
                                scheme(ui).secondary_container,
                            );
                        }
                        let artist = item.kind == LibraryKind::Artist;
                        let opts = TileOpts {
                            width: None,
                            artist,
                            ..TileOpts::default()
                        };
                        let tile = tile(ui, &item.title, Some(&item.subtitle), opts, |ui, _| {
                            draw_item_art(ui, item, covers, None)
                        });
                        if tile.clicked() {
                            if with_detail {
                                intents.push(LibraryIntent::Select(item.id.clone()));
                            } else {
                                intents.push(LibraryIntent::Open(item.destination.clone()));
                            }
                        }
                    });
                    ui.add_space(space::GROUP_SPACING);
                }
            });
            ui.add_space(bottom_clearance(model));
        },
    );
    view_state.scrolled = scrolled_fraction(output.offset);
    draw_new_playlist_button(ui, model, view_state, with_detail, intents);
}

fn draw_new_playlist_button(
    ui: &mut Ui,
    model: &LibraryModel,
    view_state: &LibraryViewState,
    with_detail: bool,
    intents: &mut Vec<LibraryIntent>,
) {
    if !model.show_new_playlist {
        return;
    }
    let outer = ui.available_rect_before_wrap();
    let bar = if model.current_key.is_some() {
        space::PLAYER_BAR
    } else {
        0.0
    };
    let bottom = outer.max.y - bar - space::GROUP_SPACING;
    // The button's end lines up with the rows' end: the page margin, or 16 beside the detail pane.
    let end = outer.max.x
        - if with_detail {
            space::COMPONENT_MARGIN
        } else {
            space::PAGE_MARGIN
        };
    let rect = Rect::from_min_max(
        pos2(end - FAB_SLOT, bottom - shapes::EXTRA_EXTRA_LARGE * 2.0),
        pos2(end, bottom),
    );
    let mut fab_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Max)),
    );
    let fab = extended_fab(
        &mut fab_ui,
        model.new_playlist_title,
        Symbol::Add,
        view_state.scrolled < 0.5,
    );
    fab.widget_info(|| {
        WidgetInfo::labeled(Role::Button, true, model.new_playlist_title.to_owned())
    });
    if fab.clicked() {
        intents.push(LibraryIntent::NewPlaylist);
    }
    ui.advance_cursor_after_rect(outer);
}

fn textures(covers: &dyn Covers, art: &LibraryArt, size: f32) -> Vec<egui::TextureId> {
    let keys: Vec<&CoverKey> = match art {
        LibraryArt::Mosaic(keys) => keys.iter().collect(),
        LibraryArt::Cover(key) | LibraryArt::Artist(key) => key.iter().collect(),
        LibraryArt::Favourites => Vec::new(),
    };
    keys.into_iter()
        .filter_map(|key| covers.texture(key, size))
        .collect()
}

fn draw_item_art(ui: &mut Ui, item: &LibraryItem, covers: &dyn Covers, size: Option<f32>) {
    let sample = size.unwrap_or(48.0);
    match &item.art {
        LibraryArt::Favourites => {
            favourites_art(ui, size, CoverShape::BySize);
        }
        LibraryArt::Mosaic(_) => {
            let arts = textures(covers, &item.art, sample);
            mosaic(ui, &arts, size, CoverShape::BySize);
        }
        LibraryArt::Cover(_) => {
            let art = textures(covers, &item.art, sample).into_iter().next();
            cover(ui, art, size, CoverShape::BySize);
        }
        LibraryArt::Artist(_) => {
            let art = textures(covers, &item.art, sample).into_iter().next();
            artist_cover(ui, art, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::time::Instant;

    use attic_core::{Library, RawTrack, library_builder, strings};
    use attic_kit::Scheme;
    use egui::{Event, PointerButton, RawInput};
    use egui_kittest::{Harness, kittest::Queryable};

    use crate::screens::NoCovers;
    use crate::services::player::PlayerState;
    use crate::services::user_data::{UserDataSnapshot, UserPlaylist};

    use super::*;

    #[derive(Default)]
    struct TestState {
        intents: Vec<LibraryIntent>,
        view: LibraryViewState,
    }

    fn raw(
        id: i64,
        folder: &str,
        file: &str,
        title: &str,
        artist: &str,
        album: &str,
        added: i64,
    ) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: format!("Music/{folder}/{file}"),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            cd_track_number: Some("1".into()),
            duration_ms: 180_000,
            year: Some(2025),
            date_added_sec: added,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: Some(artist.to_string()),
            composer: None,
            genre: None,
            path: PathBuf::from(format!("/music/{file}")),
            modified_sec: 0,
            size_bytes: 0,
        }
    }

    fn library(count: usize) -> Library {
        let rows: Vec<RawTrack> = (0..count)
            .map(|index| {
                let id = index as i64 + 1;
                raw(
                    id,
                    &format!("Artist {}", index % 6),
                    &format!("{index:03}.mp3"),
                    &format!("Song {index:03}"),
                    &format!("Artist {}", index % 6),
                    &format!("Album {}", index % 8),
                    index as i64,
                )
            })
            .collect();
        library_builder::build(&rows, Some("Music"))
    }

    fn model(lib: &Library, filter: Option<LibraryFilter>, grid: bool) -> LibraryModel {
        let mut data = UserDataSnapshot::default();
        data.liked_keys.push(lib.tracks[0].key.clone());
        data.liked.insert(lib.tracks[0].key.clone());
        data.playlists.push(UserPlaylist {
            id: 7,
            name: "Long drive".into(),
            track_keys: lib.tracks.iter().take(2).map(|t| t.key.clone()).collect(),
        });
        let view = crate::model::library::LibraryView {
            filter,
            grid,
            ..crate::model::library::LibraryView::default()
        };
        crate::model::library::build(lib, &data, &PlayerState::default(), &[], &view, None)
    }

    fn harness(lib_model: LibraryModel, width: f32, height: f32) -> Harness<'static, TestState> {
        Harness::builder()
            .with_size(vec2(width, height))
            .with_context_setup(|ctx| {
                attic_kit::theme::install(ctx);
                attic_kit::set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                move |ui, state| {
                    state.intents = show(ui, &lib_model, &NoCovers, &mut state.view, |_| {});
                },
                TestState::default(),
            )
    }

    fn click(h: &mut Harness<'_, TestState>, at: Pos2, secondary: bool) {
        let button = if secondary {
            PointerButton::Secondary
        } else {
            PointerButton::Primary
        };
        h.event(Event::PointerMoved(at));
        h.step();
        h.event(Event::PointerButton {
            pos: at,
            button,
            pressed: true,
            modifiers: Default::default(),
        });
        h.step();
        h.event(Event::PointerButton {
            pos: at,
            button,
            pressed: false,
            modifiers: Default::default(),
        });
        h.step();
    }

    fn intents<'a>(h: &'a Harness<'a, TestState>) -> &'a [LibraryIntent] {
        &h.state().intents
    }

    /// The content area beside the rail in a 1280 × 800 and a 900 × 640 window.
    const SIZES: [(f32, f32); 2] = [(1184.0, 800.0), (804.0, 640.0)];

    /// kittest draws the test's UI inside an 8 point outer margin.
    const KITTEST_MARGIN: f32 = 8.0;

    /// A harness whose UI is exactly `width` × `height`, as the Library is in a window that size.
    fn page_harness(page: &LibraryModel, width: f32, height: f32) -> Harness<'static, TestState> {
        let mut h = harness(
            page.clone(),
            width + 2.0 * KITTEST_MARGIN,
            height + 2.0 * KITTEST_MARGIN,
        );
        h.run_steps(3);
        h
    }

    /// A node's rect in the page's own coordinates.
    fn in_page(rect: Rect) -> Rect {
        rect.translate(-vec2(KITTEST_MARGIN, KITTEST_MARGIN))
    }

    /// The bounding boxes of every rectangle and path painted under the chip band, once the
    /// layout has settled over a few frames.
    fn painted_rects(page: &LibraryModel, width: f32, height: f32) -> Vec<Rect> {
        let ctx = egui::Context::default();
        attic_kit::theme::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
            ..RawInput::default()
        };
        let draw = |ui: &mut Ui| {
            let mut view = LibraryViewState::default();
            show(ui, page, &NoCovers, &mut view, |_| {});
        };
        for _ in 0..3 {
            ctx.run_ui(input.clone(), draw)
                .drop_without_applying_deltas();
        }
        let output = ctx.run_ui(input, draw);
        let mut rects = Vec::new();
        for clipped in &output.shapes {
            let rect = match &clipped.shape {
                egui::epaint::Shape::Rect(rect) => rect.rect,
                egui::epaint::Shape::Path(path) => Rect::from_points(&path.points),
                egui::epaint::Shape::Mesh(mesh) => mesh.calc_bounds(),
                _ => continue,
            };
            if rect.is_positive() && rect.min.y >= 140.0 {
                rects.push(rect);
            }
        }
        output.drop_without_applying_deltas();
        rects
    }

    #[test]
    fn the_songs_page_keeps_the_page_margin_at_both_ends() {
        let lib = library(60);
        let page = model(&lib, Some(LibraryFilter::Songs), false);
        for (width, height) in SIZES {
            let limit = width - space::PAGE_MARGIN;
            let rects = painted_rects(&page, width, height);
            let shuffle = rects
                .iter()
                .find(|rect| (rect.height() - 56.0).abs() < 0.01)
                .unwrap_or_else(|| panic!("{width}: no shuffle button painted"));
            assert!(
                (shuffle.min.x - space::PAGE_MARGIN).abs() <= 1.0
                    && (shuffle.max.x - limit).abs() <= 1.0,
                "{width}: the shuffle button spans {:?}, wanted {} to {limit}",
                shuffle.x_range(),
                space::PAGE_MARGIN
            );
            let h = page_harness(&page, width, height);
            // The sort split button's two halves are the only 40 point shapes on the page.
            let sort: Vec<&Rect> = rects
                .iter()
                .filter(|rect| (rect.height() - 40.0).abs() < 0.01)
                .collect();
            assert!(!sort.is_empty(), "{width}: no sort button painted");
            for half in sort {
                assert!(
                    half.max.x <= limit + 1.0,
                    "{width}: the sort button ends at {}",
                    half.max.x
                );
            }
            let more = strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&page.songs[0].title]);
            let more = more.trim_end_matches(&page.songs[0].title).to_owned();
            let buttons: Vec<Rect> = h
                .get_all_by_label_contains(&more)
                .map(|node| in_page(node.rect()))
                .collect();
            assert!(
                buttons.len() >= 3,
                "{width}: {} menu buttons",
                buttons.len()
            );
            for button in buttons {
                assert!(
                    button.max.x <= limit + 1.0,
                    "{width}: a menu button ends at {}, past {limit}",
                    button.max.x
                );
            }

            let cells: Vec<&Rect> = rects
                .iter()
                .filter(|rect| (rect.height() - SONG_ROW_HEIGHT).abs() < 0.01)
                .collect();
            let columns = row_columns(width);
            assert!(
                cells.len() >= columns,
                "{width}: {} song cells",
                cells.len()
            );
            let right = cells.iter().map(|cell| cell.max.x).fold(0.0, f32::max);
            assert!(
                right <= limit + 1.0,
                "{width}: a song cell ends at {right}, past {limit}"
            );
            assert!(
                cells
                    .iter()
                    .all(|cell| cell.min.x >= space::PAGE_MARGIN - 1.0),
                "{width}: a song cell starts inside the margin"
            );
        }
    }

    #[test]
    fn the_collection_tabs_and_the_list_pane_keep_their_end_margin() {
        let lib = library(12);
        for filter in [
            None,
            Some(LibraryFilter::Playlists),
            Some(LibraryFilter::Albums),
            Some(LibraryFilter::Artists),
        ] {
            for grid in [false, true] {
                for (width, height) in SIZES {
                    let page = model(&lib, filter, grid);
                    // From 1000 wide the open item's detail pane takes the space after the list
                    // pane, and the rows end 16 before it.
                    let beside_detail = width >= 1000.0 && page.selected_id.is_some();
                    let limit = if beside_detail {
                        space::LIST_PANE - space::COMPONENT_MARGIN
                    } else {
                        width - space::PAGE_MARGIN
                    };
                    let rects = painted_rects(&page, width, height);
                    // Rows are 72 tall; a tile's art is about square and at least 160 wide (an artist's
                    // cookie a little less).
                    let cells: Vec<&Rect> = rects
                        .iter()
                        .filter(|rect| {
                            (rect.height() - COLLECTION_ROW_HEIGHT).abs() < 0.01
                                || ((rect.width() - rect.height()).abs() < 4.0
                                    && rect.width() >= 150.0)
                        })
                        .collect();
                    let what = format!(
                        "{filter:?}, grid {grid}, {width}x{height}, detail {beside_detail}"
                    );
                    assert!(!cells.is_empty(), "{what}: no cells painted");
                    for cell in cells {
                        assert!(
                            cell.max.x <= limit + 1.0,
                            "{what}: a cell at {cell:?} ends past {limit}"
                        );
                    }
                    if page.show_new_playlist {
                        let h = page_harness(&page, width, height);
                        let fab = in_page(h.get_by_label(page.new_playlist_title).rect());
                        assert!(
                            (fab.max.x - limit).abs() <= 1.0,
                            "{what}: the New playlist button ends at {}, wanted {limit}",
                            fab.max.x
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_filter_and_layout_draws_without_panicking() {
        let lib = library(12);
        for filter in [
            None,
            Some(LibraryFilter::Playlists),
            Some(LibraryFilter::Albums),
            Some(LibraryFilter::Artists),
            Some(LibraryFilter::Songs),
        ] {
            for grid in [false, true] {
                for (width, height) in [(1280.0, 800.0), (1600.0, 1000.0), (960.0, 640.0)] {
                    let mut h = harness(model(&lib, filter, grid), width, height);
                    h.run_steps(3);
                }
            }
        }
    }

    #[test]
    fn chips_start_at_the_page_margin() {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let mut first = None;
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                ..RawInput::default()
            },
            |ui| {
                inset_chips(ui, |ui| {
                    first = Some(filter_chip(ui, "Playlists", false, ChipOpts::default()).rect);
                });
            },
        )
        .drop_without_applying_deltas();
        assert_eq!(space::PAGE_MARGIN, first.unwrap().min.x);
    }

    #[test]
    fn clicking_a_chip_changes_the_filter() {
        let lib = library(12);
        let mut h = harness(model(&lib, None, false), 1280.0, 800.0);
        h.run_steps(2);
        click(&mut h, pos2(154.0, 96.0), false);
        assert!(
            intents(&h)
                .iter()
                .any(|intent| intent == &LibraryIntent::Filter(Some(LibraryFilter::Albums)))
        );
    }

    #[test]
    fn clicking_the_bar_actions_reports_the_tab_and_settings() {
        let lib = library(12);
        let mut h = harness(model(&lib, None, false), 1280.0, 800.0);
        // At 1280 the list is the 400 point pane, so the bar's slots end at its edge.
        h.run_steps(2);
        click(&mut h, pos2(280.0, 36.0), false);
        assert!(intents(&h).contains(&LibraryIntent::Tab(Tab::Search)));
        h.run_steps(2);
        click(&mut h, pos2(376.0, 36.0), false);
        assert!(intents(&h).contains(&LibraryIntent::OpenSettings));
        h.run_steps(2);
        click(&mut h, pos2(328.0, 36.0), false);
        assert!(intents(&h).contains(&LibraryIntent::ToggleGrid));
    }

    #[test]
    fn the_grid_toggle_and_the_sort_button_report_their_intents() {
        let lib = library(12);
        let mut h = harness(
            model(&lib, Some(LibraryFilter::Albums), false),
            960.0,
            640.0,
        );
        h.run_steps(2);
        click(&mut h, pos2(880.0, 36.0), false);
        assert!(intents(&h).contains(&LibraryIntent::ToggleGrid));

        let lib = library(12);
        let mut h = harness(
            model(&lib, Some(LibraryFilter::Songs), false),
            1280.0,
            800.0,
        );
        h.run_steps(2);
        click(&mut h, pos2(1200.0, 280.0), false);
        assert!(intents(&h).contains(&LibraryIntent::CycleSort));

        // The sort menu opens on the click frame and is still open on the next one.
        click(&mut h, pos2(1236.0, 280.0), false);
        h.run_steps(1);
        assert!(attic_kit::is_menu_open(&h.ctx, sort_menu_id()));
        h.run_steps(1);
        let item = h
            .get_all_by_label(strings::LIBRARY_SORT_ARTIST)
            .last()
            .expect("the Artist sort item");
        let at = item.rect().center();
        click(&mut h, at, false);
        assert!(intents(&h).contains(&LibraryIntent::SetSort(SongSort::Artist)));
    }

    #[test]
    fn a_collection_row_selects_beside_the_list_and_opens_alone() {
        let lib = library(12);
        let mut wide = harness(
            model(&lib, Some(LibraryFilter::Albums), false),
            1280.0,
            800.0,
        );
        wide.run_steps(2);
        click(&mut wide, pos2(100.0, 156.0), false);
        assert!(
            intents(&wide)
                .iter()
                .any(|i| matches!(i, LibraryIntent::Select(_)))
        );

        let mut narrow = harness(
            model(&lib, Some(LibraryFilter::Albums), false),
            960.0,
            640.0,
        );
        narrow.run_steps(2);
        click(&mut narrow, pos2(100.0, 156.0), false);
        assert!(
            intents(&narrow)
                .iter()
                .any(|i| matches!(i, LibraryIntent::Open(_)))
        );
    }

    #[test]
    fn a_song_row_plays_and_its_right_click_opens_the_menu() {
        let lib = library(12);
        let mut h = harness(
            model(&lib, Some(LibraryFilter::Songs), false),
            1280.0,
            800.0,
        );
        h.run_steps(2);
        click(&mut h, pos2(100.0, 320.0), false);
        assert!(
            intents(&h)
                .iter()
                .any(|i| matches!(i, LibraryIntent::Play { index: 0, .. }))
        );
        h.run_steps(2);
        click(&mut h, pos2(100.0, 320.0), true);
        assert!(
            intents(&h)
                .iter()
                .any(|i| matches!(i, LibraryIntent::RowMenu { .. }))
        );
    }

    #[test]
    fn the_shuffle_button_and_the_new_playlist_button_report_their_intents() {
        let lib = library(12);
        let mut songs = harness(
            model(&lib, Some(LibraryFilter::Songs), false),
            1280.0,
            800.0,
        );
        songs.run_steps(2);
        click(&mut songs, pos2(640.0, 212.0), false);
        assert!(
            intents(&songs)
                .iter()
                .any(|i| matches!(i, LibraryIntent::ShuffleAll { .. }))
        );

        let mut lists = harness(model(&lib, None, false), 1280.0, 800.0);
        lists.run_steps(2);
        click(&mut lists, pos2(360.0, 750.0), false);
        assert!(intents(&lists).contains(&LibraryIntent::NewPlaylist));
    }

    #[test]
    fn the_new_playlist_button_never_covers_the_last_list_row() {
        let lib = library(100);
        let first = model(&lib, None, false).sections[0].items[0].id.clone();
        for (width, height, pointer) in [
            (960.0, 640.0, pos2(400.0, 400.0)),
            (1280.0, 800.0, pos2(200.0, 400.0)),
        ] {
            let two_panes = width >= 1000.0;
            let page = with_selection(&lib, None, &first);
            let last = page
                .sections
                .last()
                .expect("a last section")
                .items
                .last()
                .expect("a last row")
                .title
                .clone();
            let mut h = harness(page, width, height);
            h.run_steps(3);
            h.event(Event::PointerMoved(pointer));
            h.step();
            for _ in 0..40 {
                h.event(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -1000.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Default::default(),
                });
                h.run_steps(3);
            }
            let row = h
                .get_all_by_role_and_label(egui::Role::Button, &last)
                .last()
                .expect("the last row")
                .rect();
            let fab = h.get_by_label("New playlist").rect();
            assert!(
                h.state().view.scrolled > 0.9,
                "{width}x{height}: not at the end"
            );
            assert!(
                !row.intersects(fab),
                "{width}x{height}: the last row {row:?} is under the button {fab:?}"
            );
            click(&mut h, row.center(), false);
            let opened = intents(&h).iter().any(|intent| match intent {
                LibraryIntent::Select(_) => two_panes,
                LibraryIntent::Open(_) => !two_panes,
                _ => false,
            });
            assert!(
                opened,
                "{width}x{height}: row {row:?}, button {fab:?}, intents {:?}",
                intents(&h)
            );
        }
    }

    struct CountingCovers(Cell<usize>);

    impl Covers for CountingCovers {
        fn texture(&self, _key: &CoverKey, _size_pt: f32) -> Option<egui::TextureId> {
            self.0.set(self.0.get() + 1);
            None
        }
        fn seed(&self, _key: &CoverKey) -> Option<egui::Color32> {
            None
        }
    }

    #[test]
    fn three_thousand_songs_build_only_the_visible_rows() {
        let lib = library(3000);
        let page = model(&lib, Some(LibraryFilter::Songs), false);
        let covers = CountingCovers(Cell::new(0));
        let ctx = egui::Context::default();
        attic_kit::theme::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
            ..RawInput::default()
        };
        let mut samples = Vec::new();
        let mut most_covers = 0;
        for frame in 0..40 {
            covers.0.set(0);
            let start = Instant::now();
            ctx.run_ui(input.clone(), |ui| {
                let mut view = LibraryViewState::default();
                let _ = show(ui, &page, &covers, &mut view, |_| {});
            })
            .drop_without_applying_deltas();
            most_covers = most_covers.max(covers.0.get());
            if frame >= 5 {
                samples.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        samples.sort_by(f64::total_cmp);
        let median = samples[samples.len() / 2];
        eprintln!(
            "Library Songs, 3,000 songs: {median:.2} ms median frame, {most_covers} covers at most, debug test build"
        );
        assert!(
            most_covers < 200,
            "{most_covers} covers requested in one frame of 3,000 songs"
        );
    }

    fn shoot(name: &str, page: &LibraryModel, width: f32, height: f32, dark: bool) {
        let page = page.clone();
        match crate::screens::shots::shoot(name, width, height, dark, |ui| {
            let mut view = LibraryViewState::default();
            let title = page
                .sections
                .iter()
                .flat_map(|section| section.items.iter())
                .find(|item| page.selected_id.as_deref() == Some(item.id.as_str()))
                .map(|item| item.title.clone())
                .unwrap_or_default();
            show(ui, &page, &NoCovers, &mut view, |detail| {
                detail.add_space(space::title_strip() + shapes::SMALL);
                detail.horizontal(|ui| {
                    ui.add_space(space::PAGE_MARGIN);
                    attic_kit::text(
                        ui,
                        TextStyle::TitleLargeEmphasized,
                        format!("Collection: {title}"),
                    );
                });
            });
        }) {
            Ok(path) => eprintln!("{}", path.display()),
            Err(message) => eprintln!("no GPU for {name}: {message}"),
        }
    }

    fn with_selection(lib: &Library, filter: Option<LibraryFilter>, id: &str) -> LibraryModel {
        let mut data = UserDataSnapshot::default();
        data.liked_keys.push(lib.tracks[0].key.clone());
        data.liked.insert(lib.tracks[0].key.clone());
        let view = crate::model::library::LibraryView {
            filter,
            ..crate::model::library::LibraryView::default()
        };
        crate::model::library::build(lib, &data, &PlayerState::default(), &[], &view, Some(id))
    }

    #[test]
    fn screenshots_of_each_filter_and_size() {
        let lib = library(12);
        let plain = model(&lib, None, false);
        let albums = model(&lib, Some(LibraryFilter::Albums), false);
        let album_id = albums.sections[0].items[0].id.clone();
        shoot(
            "library-playlists-1280x800",
            &model(&lib, Some(LibraryFilter::Playlists), false),
            1280.0,
            800.0,
            false,
        );
        shoot("library-albums-1280x800", &albums, 1280.0, 800.0, false);
        shoot(
            "library-albums-grid-1280x800",
            &model(&lib, Some(LibraryFilter::Albums), true),
            1280.0,
            800.0,
            false,
        );
        shoot(
            "library-artists-1280x800",
            &model(&lib, Some(LibraryFilter::Artists), false),
            1280.0,
            800.0,
            false,
        );
        shoot(
            "library-songs-1280x800",
            &model(&lib, Some(LibraryFilter::Songs), false),
            1280.0,
            800.0,
            false,
        );
        shoot(
            "library-albums-1280x800",
            &model(&lib, Some(LibraryFilter::Albums), false),
            1280.0,
            800.0,
            true,
        );
        shoot(
            "library-songs-1280x800",
            &model(&lib, Some(LibraryFilter::Songs), false),
            1280.0,
            800.0,
            true,
        );
        shoot(
            "library-albums-detail-1600x1000",
            &with_selection(&lib, Some(LibraryFilter::Albums), &album_id),
            1600.0,
            1000.0,
            false,
        );
        shoot("library-list-960x640", &plain, 960.0, 640.0, false);
    }
}
