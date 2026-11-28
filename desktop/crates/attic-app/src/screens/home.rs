//! Home (desktop/DESIGN.md, Screens).

use std::path::PathBuf;

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonVariant, CoverShape, EmptyPicture as KitEmptyPicture, IconButtonOpts,
    LayerShape, RowLead, ScrollOpts, SegOpts, SongRowOpts, Symbol, TextStyle, TileOpts,
    icon_button, root_app_bar, scrolled_fraction, shortcut,
};
use egui::{Align, Id, Layout, Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::model::home::{
    CollectionKind, CollectionTile, HomeFilter, HomeModel, HomeTrack, Shortcut, SongShelf,
};
use crate::model::shell::{
    EmptyAction, EmptyActionKind, EmptyLibrary, EmptyPicture, FolderProblem, ScanProgress,
};
use crate::screens::Covers;
use crate::services::library::CoverKey;

/// What Home reports; the shell turns one of these into an app action after the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// Play `keys` from `index`, reporting `context` as the play context.
    Play {
        keys: Vec<String>,
        index: usize,
        context: String,
    },
    /// Open an album, artist or folder playlist page.
    OpenAlbum {
        key: String,
    },
    OpenArtist {
        key: String,
    },
    OpenPlaylist {
        key: String,
    },
    /// Reveal or retry a problem folder on disk.
    OpenFolder {
        path: PathBuf,
    },
    OpenFavourites,
    OpenMood {
        name: String,
    },
    OpenGenre {
        name: String,
    },
    OpenRecap,
    /// Start radio from a song, reporting its context name.
    StartMix {
        key: String,
        context: String,
    },
    DismissMoodPrompt,
    OpenInterests,
    /// Open the song menu at `at` for the track identified by `key` and `title`.
    ShowMenu {
        key: String,
        title: String,
        at: Pos2,
    },
    SetFilter(HomeFilter),
    OpenSettings,
    AddFolder,
    Rescan,
    Retry {
        folder: Option<PathBuf>,
    },
    OpenLibrarySettings,
    OpenPrivacySettings,
    DismissFolderProblem {
        key: String,
    },
}

/// Draw Home's page, below the root bar the shell draws. Scroll offset and carousel position live
/// in the kit's egui state, so this screen needs no view-state argument.
pub fn show(ui: &mut Ui, model: &HomeModel, covers: &dyn Covers) -> Vec<Intent> {
    let mut intents = Vec::new();

    let scroll_id = Id::NULL.with("home/scrolled");
    let scrolled = if model.scan.is_some() || model.empty.is_some() {
        0.0
    } else {
        ui.ctx()
            .data(|data| data.get_temp::<f32>(scroll_id))
            .unwrap_or(0.0)
    };
    let settings_tip = format!("{} {}", strings::SETTINGS, shortcut(","));
    let mut settings = false;
    root_app_bar(ui, strings::APP_NAME, scrolled, |ui| {
        settings |= icon_button(
            ui,
            Symbol::Settings,
            &settings_tip,
            IconButtonOpts::default(),
        )
        .clicked();
    });
    if settings {
        intents.push(Intent::OpenSettings);
    }

    if let Some(scan) = &model.scan {
        scan_block(ui, scan);
        return intents;
    }
    if let Some(empty) = &model.empty {
        empty_page(ui, empty, &mut intents);
        return intents;
    }

    let page_width = ui.available_width();
    let bottom = if model.current_key.is_some() {
        attic_kit::space::PLAYER_BAR
    } else {
        0.0
    };
    let output = attic_kit::scroll_area(
        ui,
        Id::NULL.with("home/page"),
        ScrollOpts {
            bottom_inset: bottom,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            filter(ui, model, &mut intents);
            if model.filter == HomeFilter::All {
                all_sections(ui, model, covers, page_width, &mut intents);
            } else {
                filter_grid(ui, model, covers, &mut intents);
            }
            ui.add_space(attic_kit::space::DOCK_CLEARANCE + bottom);
        },
    );
    ui.ctx()
        .data_mut(|data| data.insert_temp(scroll_id, scrolled_fraction(output.offset)));
    intents
}

// ---------------------------------------------------------------------------
// Page sections
// ---------------------------------------------------------------------------

fn all_sections(
    ui: &mut Ui,
    model: &HomeModel,
    covers: &dyn Covers,
    page_width: f32,
    intents: &mut Vec<Intent>,
) {
    if let Some(problem) = &model.folder_problem
        && folder_problem_visible(ui.ctx(), problem)
    {
        folder_problem_card(ui, problem, intents);
        ui.add_space(attic_kit::space::SHELF_GAP);
    }

    if !model.shortcuts.is_empty() {
        carousel(ui, model, covers, page_width, intents);
    }
    recap_and_mixes(ui, model, covers, page_width, intents);

    if !model.taste_mixes.is_empty() {
        section(
            ui,
            strings::HOME_MIXES,
            Some(strings::HOME_MIXES_OVERLINE),
            |ui| {
                let mut local = Vec::new();
                attic_kit::shelf(
                    ui,
                    Id::NULL.with("home/mixes"),
                    attic_kit::scheme(ui).surface,
                    |ui| {
                        for mix in &model.taste_mixes {
                            let keys: Vec<String> =
                                mix.tracks.iter().map(|t| t.key.clone()).collect();
                            let context = mix.name.clone();
                            let response = attic_kit::tile(
                                ui,
                                &mix.name,
                                Some(&mix.song_count),
                                TileOpts {
                                    width: Some(148.0),
                                    title_lines: 2,
                                    ..TileOpts::default()
                                },
                                |ui, side| mosaic(ui, &mix.mosaic, side, covers),
                            );
                            if response.clicked() {
                                local.push(Intent::Play {
                                    keys: keys.clone(),
                                    index: 0,
                                    context: context.clone(),
                                });
                            }
                        }
                    },
                );
                intents.extend(local);
            },
        );
    }

    if !model.moods.is_empty() {
        section(
            ui,
            strings::HOME_MOODS,
            Some(strings::HOME_MOODS_OVERLINE),
            |ui| {
                if model.ask_for_moods {
                    let picks = crate::screens::moods::mood_picks_card(ui);
                    if picks.choose {
                        intents.push(Intent::OpenInterests);
                    }
                    if picks.dismiss {
                        intents.push(Intent::DismissMoodPrompt);
                    }
                    ui.add_space(attic_kit::space::SHELF_GAP);
                }
                let mut local = Vec::new();
                attic_kit::shelf(
                    ui,
                    Id::NULL.with("home/moods"),
                    attic_kit::scheme(ui).surface,
                    |ui| {
                        for tile in &model.moods {
                            let art: Vec<_> = tile
                                .mosaic
                                .iter()
                                .filter_map(|key| covers.texture(key, 56.0))
                                .collect();
                            let response = crate::screens::moods::mood_tile(
                                ui,
                                tile.name,
                                tile.description,
                                tile.tracks.len(),
                                &art,
                                covers.seed(&tile.cover),
                            );
                            if response.clicked() {
                                local.push(Intent::OpenMood {
                                    name: tile.name.to_owned(),
                                });
                            }
                        }
                    },
                );
                intents.extend(local);
            },
        );
    }

    song_shelf(
        ui,
        Id::NULL.with("home/recent"),
        &model.recent_tracks,
        covers,
        intents,
    );
    song_shelf(
        ui,
        Id::NULL.with("home/repeat"),
        &model.on_repeat,
        covers,
        intents,
    );
    song_shelf(
        ui,
        Id::NULL.with("home/not_lately"),
        &model.not_lately,
        covers,
        intents,
    );
    song_shelf(
        ui,
        Id::NULL.with("home/newly_added"),
        &model.newly_added,
        covers,
        intents,
    );

    if !model.start_listening.tracks.is_empty() {
        section(
            ui,
            model.start_listening.title,
            model.start_listening.overline,
            |ui| {
                start_listening(ui, &model.start_listening, covers, intents);
            },
        );
    }

    if !model.folders.is_empty() {
        collection_shelf(
            ui,
            Id::NULL.with("home/folders"),
            strings::HOME_YOUR_FOLDERS,
            None,
            &model.folders,
            covers,
            intents,
        );
    }
    if !model.biggest_albums.is_empty() {
        collection_shelf(
            ui,
            Id::NULL.with("home/albums"),
            strings::HOME_ALBUMS,
            None,
            &model.biggest_albums,
            covers,
            intents,
        );
    }
    if let Some(spotlight) = &model.spotlight {
        spotlight_block(ui, spotlight, covers, intents);
    }
    if !model.biggest_artists.is_empty() {
        collection_shelf(
            ui,
            Id::NULL.with("home/artists"),
            strings::HOME_TOP_ARTISTS,
            None,
            &model.biggest_artists,
            covers,
            intents,
        );
    }
}

fn filter(ui: &mut Ui, model: &HomeModel, intents: &mut Vec<Intent>) {
    let labels = [
        strings::HOME_FILTER_ALL,
        strings::HOME_FILTER_ALBUMS,
        strings::HOME_FILTER_ARTISTS,
        strings::HOME_FILTER_FOLDERS,
    ];
    let order = [
        HomeFilter::All,
        HomeFilter::Albums,
        HomeFilter::Artists,
        HomeFilter::Folders,
    ];
    let selected = order
        .iter()
        .position(|item| *item == model.filter)
        .unwrap_or(0);
    // The group carries the phone's 16 margin itself; the page adds 8 to reach 24.
    inset(
        ui,
        attic_kit::space::COMPONENT_MARGIN,
        attic_kit::space::COMPONENT_MARGIN,
        |ui| {
            if let Some(index) = attic_kit::connected_button_group(
                ui,
                &labels,
                selected,
                SegOpts {
                    max_width: Some(480.0),
                    ..SegOpts::default()
                },
            ) && let Some(next) = order.get(index)
            {
                intents.push(Intent::SetFilter(*next));
            }
        },
    );
}

/// The places carousel. `hero_carousel` paints its masks in ui-local coordinates, which would draw
/// them over the top bar once the page starts below it; this draws the same slots at absolute
/// positions with the kit's arrangement, covers, caption and state layer instead.
fn carousel(
    ui: &mut Ui,
    model: &HomeModel,
    covers: &dyn Covers,
    page_width: f32,
    intents: &mut Vec<Intent>,
) {
    let places: Vec<&Shortcut> = model
        .shortcuts
        .iter()
        .filter(|shortcut| !matches!(shortcut, Shortcut::Liked))
        .collect();
    let height = if ui.clip_rect().height() >= 840.0 {
        280.0
    } else {
        200.0
    };
    let preferred = if height > 200.0 { 360.0 } else { 260.0 };
    let pill_height = if places.is_empty() {
        height
    } else {
        height + 48.0
    };
    inset(ui, attic_kit::space::PAGE_MARGIN, 0.0, |ui| {
        ui.add_space(attic_kit::space::SHELF_GAP);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                vec2(64.0, pill_height),
                Layout::top_down(Align::LEFT),
                |ui| {
                    let response = attic_kit::favourites_pill(
                        ui,
                        &model.favourite_count,
                        model.favourite_unit,
                        strings::FAVOURITES,
                        pill_height,
                    );
                    if response.clicked() {
                        intents.push(Intent::OpenFavourites);
                    }
                },
            );
            if places.is_empty() {
                return;
            }
            let width =
                (page_width - attic_kit::space::PAGE_MARGIN - 64.0 - attic_kit::space::CHIP_GAP)
                    .max(1.0);
            let (large, n_l, medium, n_m, small, n_s) =
                attic_kit::hero_arrangement(width, preferred, places.len());
            let mut slots = Vec::with_capacity(places.len());
            for _ in 0..n_l.min(places.len()) {
                slots.push(large);
            }
            for _ in 0..n_m.min(places.len() - slots.len()) {
                slots.push(medium);
            }
            for _ in 0..n_s.min(places.len() - slots.len()) {
                slots.push(small);
            }
            while slots.len() < places.len() {
                slots.push(large);
            }
            let mut current;
            let scroller_rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
            let mut scroller = ui.new_child(
                UiBuilder::new()
                    .max_rect(scroller_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            {
                let ui = &mut scroller;
                use egui::containers::scroll_area::{
                    DragScroll, ScrollBarVisibility, ScrollSource,
                };
                let output = egui::ScrollArea::horizontal()
                    .id_salt(Id::NULL.with("home/carousel"))
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .auto_shrink([false, true])
                    .scroll_source(ScrollSource {
                        scroll_bar: false,
                        drag: DragScroll::Always,
                        mouse_wheel: true,
                    })
                    .show(ui, |ui| {
                        ui.scope_builder(
                            UiBuilder::new().layout(Layout::left_to_right(Align::LEFT)),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = attic_kit::space::CHIP_GAP;
                                for (index, slot) in slots.iter().enumerate() {
                                    let (rect, response) = ui.allocate_exact_size(
                                        vec2(*slot, height),
                                        Sense::click_and_drag(),
                                    );
                                    carousel_slot(
                                        ui,
                                        rect,
                                        &response,
                                        places[index],
                                        covers,
                                        large,
                                    );
                                    if response.clicked() {
                                        match &places[index] {
                                            Shortcut::Album(tile) => {
                                                intents.push(Intent::OpenAlbum {
                                                    key: tile.key.clone(),
                                                })
                                            }
                                            Shortcut::Folder(tile) => {
                                                intents.push(Intent::OpenPlaylist {
                                                    key: tile.key.clone(),
                                                })
                                            }
                                            Shortcut::Liked => {}
                                        }
                                    }
                                }
                            },
                        );
                    });
                let offset = output.state.clamped_offset().x.max(0.0);
                current = (offset / (large + attic_kit::space::CHIP_GAP))
                    .round()
                    .max(0.0) as usize;
                current = current.min(places.len() - 1);
            }
            ui.advance_cursor_after_rect(scroller_rect);
            // The caption sits under the covers, not after them in the horizontal row.
            let caption_rect = Rect::from_min_size(
                pos2(scroller_rect.min.x + 4.0, scroller_rect.max.y + 10.0),
                vec2(preferred, 38.0),
            );
            place_widget(ui, caption_rect, |ui| match &places[current] {
                Shortcut::Album(tile) => {
                    attic_kit::hero_caption(ui, &tile.title, &tile.subtitle);
                }
                Shortcut::Folder(tile) => {
                    attic_kit::hero_caption(ui, &tile.title, &tile.subtitle);
                }
                Shortcut::Liked => {}
            });
        });
    });
}

fn carousel_slot(
    ui: &mut Ui,
    rect: Rect,
    response: &Response,
    shortcut: &Shortcut,
    covers: &dyn Covers,
    large: f32,
) {
    let scheme = attic_kit::scheme(ui);
    let radius =
        attic_kit::shapes::cover_radius(rect.width().min(rect.height())).min(rect.width() * 0.5);
    let radii = attic_kit::CornerRadii::same(radius);
    let outline = attic_kit::shapes::rounded_rect_outline(rect, radii);
    attic_kit::shapes::paint_filled(ui.painter(), &outline, scheme.surface_container_highest);

    let side = large.max(rect.height()).max(1.0);
    let picture = Rect::from_center_size(rect.center(), vec2(side, side));
    let uv_for = |part: Rect| {
        Rect::from_min_max(
            pos2(
                (part.min.x - picture.min.x) / side,
                (part.min.y - picture.min.y) / side,
            ),
            pos2(
                (part.max.x - picture.min.x) / side,
                (part.max.y - picture.min.y) / side,
            ),
        )
    };
    let paint = |ui: &mut Ui, texture: egui::TextureId, part: Rect, part_radii| {
        let shape = attic_kit::shapes::rounded_rect_outline(part, part_radii);
        let mut mesh =
            attic_kit::shapes::textured_mesh(&shape, picture, uv_for(part), egui::Color32::WHITE);
        mesh.texture_id = texture;
        ui.painter().add(mesh);
    };
    let mut no_art = || {
        let glyph = side * 0.46;
        place_widget(
            ui,
            Rect::from_center_size(picture.center(), vec2(glyph, glyph)),
            |ui| {
                attic_kit::symbol(
                    ui,
                    Symbol::MusicNote,
                    glyph,
                    false,
                    scheme.on_surface_variant,
                );
            },
        );
    };
    match shortcut {
        Shortcut::Album(tile) => match covers.texture(&tile.cover, side) {
            Some(texture) => paint(ui, texture, rect, radii),
            None => no_art(),
        },
        Shortcut::Folder(tile) => {
            let textures: Vec<_> = tile
                .mosaic
                .iter()
                .filter_map(|key| covers.texture(key, side))
                .collect();
            if textures.len() < 4 {
                match textures.first() {
                    Some(texture) => paint(ui, *texture, rect, radii),
                    None => no_art(),
                }
            } else {
                let mid = picture.center();
                let quarters = [
                    Rect::from_min_max(picture.min, mid),
                    Rect::from_min_max(pos2(mid.x, picture.min.y), pos2(picture.max.x, mid.y)),
                    Rect::from_min_max(pos2(picture.min.x, mid.y), pos2(mid.x, picture.max.y)),
                    Rect::from_min_max(mid, picture.max),
                ];
                for (index, quarter) in quarters.into_iter().enumerate() {
                    let part = rect.intersect(quarter);
                    if part.width() <= 0.0 || part.height() <= 0.0 {
                        continue;
                    }
                    let outer = attic_kit::CornerRadii {
                        nw: if part.min.x <= rect.min.x + 0.01 && part.min.y <= rect.min.y + 0.01 {
                            radius
                        } else {
                            0.0
                        },
                        ne: if part.max.x >= rect.max.x - 0.01 && part.min.y <= rect.min.y + 0.01 {
                            radius
                        } else {
                            0.0
                        },
                        sw: if part.min.x <= rect.min.x + 0.01 && part.max.y >= rect.max.y - 0.01 {
                            radius
                        } else {
                            0.0
                        },
                        se: if part.max.x >= rect.max.x - 0.01 && part.max.y >= rect.max.y - 0.01 {
                            radius
                        } else {
                            0.0
                        },
                    };
                    paint(ui, textures[index], part, outer);
                }
            }
        }
        Shortcut::Liked => {}
    }
    attic_kit::state_layer(
        ui,
        response,
        LayerShape::Outline(outline),
        scheme.on_surface,
    );
    attic_kit::focus_ring_if_focused(ui, response, rect, radii, true);
    let name = match shortcut {
        Shortcut::Album(tile) | Shortcut::Folder(tile) => tile.title.as_str(),
        Shortcut::Liked => strings::FAVOURITES,
    };
    attic_kit::tooltip(response, name, None);
}

fn recap_and_mixes(
    ui: &mut Ui,
    model: &HomeModel,
    covers: &dyn Covers,
    page_width: f32,
    intents: &mut Vec<Intent>,
) {
    let recap_art = |ui: &mut Ui, side: f32| {
        mosaic(
            ui,
            model
                .wrapped
                .as_ref()
                .map(|w| w.mosaic.as_slice())
                .unwrap_or_default(),
            side,
            covers,
        );
    };
    let open_recap = |intents: &mut Vec<Intent>| intents.push(Intent::OpenRecap);
    let mixes = |ui: &mut Ui, intents: &mut Vec<Intent>| {
        // The header carries the phone's 16 margin. Give it that room, then take the margin
        // back for the pills: both land on the column's own edge, as the frame draws them.
        inset(
            ui,
            -attic_kit::space::COMPONENT_MARGIN,
            -attic_kit::space::COMPONENT_MARGIN,
            |ui| {
                attic_kit::section_header(
                    ui,
                    strings::HOME_INSTANT_MIXES,
                    None,
                    None::<fn(&mut Ui)>,
                );
            },
        );
        let mut local = Vec::new();
        inset(
            ui,
            attic_kit::space::COMPONENT_MARGIN,
            attic_kit::space::COMPONENT_MARGIN,
            |ui| {
                attic_kit::instant_mixes(ui, &model.speed_dial, 3, |ui, mix| {
                    let response = attic_kit::instant_mix_pill(
                        ui,
                        &mix.title,
                        covers.texture(&mix.cover, 40.0),
                        mix.now,
                        true,
                    );
                    if response.clicked() {
                        local.push(Intent::StartMix {
                            key: mix.key.clone(),
                            context: mix.context_name.clone(),
                        });
                    }
                    if response.secondary_clicked() {
                        local.push(Intent::ShowMenu {
                            key: mix.key.clone(),
                            title: mix.title.clone(),
                            at: menu_at(ui, &response),
                        });
                    }
                });
            },
        );
        intents.extend(local);
    };

    match (&model.wrapped, model.speed_dial.is_empty()) {
        (None, true) => {}
        (Some(wrapped), true) => {
            inset(ui, 8.0, 8.0, |ui| {
                let response = attic_kit::recap_card(ui, &wrapped.title, &wrapped.body, recap_art);
                if response.clicked() {
                    open_recap(intents);
                }
            });
        }
        (None, false) => {
            inset(
                ui,
                attic_kit::space::PAGE_MARGIN,
                attic_kit::space::PAGE_MARGIN,
                |ui| mixes(ui, intents),
            );
        }
        (Some(wrapped), false) => {
            let width = page_width;
            if width >= 1000.0 {
                let card = 480.0f32.min((((width - 48.0) * 0.4) / 8.0).round() * 8.0);
                let title_h = attic_kit::measure_text(
                    ui,
                    TextStyle::TitleLargeEmphasized,
                    strings::HOME_INSTANT_MIXES,
                    f32::INFINITY,
                    1,
                )
                .y;
                let rows = attic_kit::instant_mix_rows(model.speed_dial.len());
                let row_h = 28.0
                    + title_h
                    + 12.0
                    + rows as f32 * 56.0
                    + rows.saturating_sub(1) as f32 * attic_kit::space::CHIP_GAP;
                inset(ui, 0.0, 0.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.allocate_ui_with_layout(
                            vec2(card + 32.0, row_h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                let response = attic_kit::recap_card_with_height(
                                    ui,
                                    &wrapped.title,
                                    &wrapped.body,
                                    recap_art,
                                    row_h - attic_kit::space::COMPONENT_MARGIN,
                                );
                                if response.clicked() {
                                    open_recap(intents);
                                }
                            },
                        );
                        // The horizontal layout adds 8 of its own between the two boxes.
                        ui.add_space(16.0);
                        let mixes_width = (width - 48.0 - card - 40.0).max(1.0);
                        ui.allocate_ui_with_layout(
                            vec2(mixes_width, row_h),
                            Layout::top_down(Align::LEFT),
                            |ui| mixes(ui, intents),
                        );
                    });
                });
            } else {
                inset(ui, 8.0, 8.0, |ui| {
                    let response =
                        attic_kit::recap_card(ui, &wrapped.title, &wrapped.body, recap_art);
                    if response.clicked() {
                        open_recap(intents);
                    }
                });
                inset(
                    ui,
                    attic_kit::space::PAGE_MARGIN,
                    attic_kit::space::PAGE_MARGIN,
                    |ui| mixes(ui, intents),
                );
            }
        }
    }
}

fn song_shelf(
    ui: &mut Ui,
    id: Id,
    shelf: &SongShelf,
    covers: &dyn Covers,
    intents: &mut Vec<Intent>,
) {
    if shelf.tracks.is_empty() {
        return;
    }
    section(ui, shelf.title, shelf.overline, |ui| {
        let mut local = Vec::new();
        let keys: Vec<String> = shelf.tracks.iter().map(|track| track.key.clone()).collect();
        let context = shelf.context_name.to_owned();
        attic_kit::shelf_with_tile_width(ui, id, attic_kit::scheme(ui).surface, 112.0, |ui| {
            for (index, track) in shelf.tracks.iter().enumerate() {
                let response = song_tile(ui, track, covers);
                if response.clicked() {
                    local.push(Intent::Play {
                        keys: keys.clone(),
                        index,
                        context: context.clone(),
                    });
                }
                if response.secondary_clicked() {
                    local.push(Intent::ShowMenu {
                        key: track.key.clone(),
                        title: track.title.clone(),
                        at: menu_at(ui, &response),
                    });
                }
            }
        });
        intents.extend(local);
    });
}

fn song_tile(ui: &mut Ui, track: &HomeTrack, covers: &dyn Covers) -> Response {
    attic_kit::tile(
        ui,
        &track.title,
        Some(&track.artist),
        TileOpts {
            width: Some(112.0),
            now: track.playing,
            playing: track.playing,
            has_menu: true,
            ..TileOpts::default()
        },
        |ui, side| {
            attic_kit::cover(
                ui,
                covers.texture(&track.cover, side),
                Some(side),
                CoverShape::BySize,
            );
        },
    )
}

fn start_listening(ui: &mut Ui, shelf: &SongShelf, covers: &dyn Covers, intents: &mut Vec<Intent>) {
    inset(ui, 8.0, 8.0, |ui| {
        let mut local = Vec::new();
        attic_kit::column_group_items(ui, &shelf.tracks, 2, 64.0, |ui, index, track| {
            let response = attic_kit::song_row(
                ui,
                &track.title,
                &track.artist,
                RowLead::Cover(covers.texture(&track.cover, 48.0)),
                SongRowOpts {
                    current: track.playing,
                    playing: track.playing,
                    has_menu: true,
                    ..SongRowOpts::default()
                },
                |ui| {
                    let more = attic_kit::row_more_button(ui, &track.title);
                    if more.clicked() {
                        local.push(Intent::ShowMenu {
                            key: track.key.clone(),
                            title: track.title.clone(),
                            at: more.rect.center(),
                        });
                    }
                },
            );
            if response.clicked() {
                let keys: Vec<String> = shelf.tracks.iter().map(|t| t.key.clone()).collect();
                local.push(Intent::Play {
                    keys,
                    index,
                    context: shelf.context_name.to_owned(),
                });
            }
            if response.secondary_clicked() {
                local.push(Intent::ShowMenu {
                    key: track.key.clone(),
                    title: track.title.clone(),
                    at: response
                        .menu_at
                        .unwrap_or_else(|| menu_at(ui, &response.response)),
                });
            }
        });
        intents.extend(local);
    });
}

fn collection_shelf(
    ui: &mut Ui,
    id: Id,
    title: &str,
    overline: Option<&str>,
    tiles: &[CollectionTile],
    covers: &dyn Covers,
    intents: &mut Vec<Intent>,
) {
    section(ui, title, overline, |ui| {
        let mut local = Vec::new();
        let artist = tiles
            .first()
            .is_some_and(|tile| tile.kind == CollectionKind::Artist);
        let width = if artist { 112.0 } else { 148.0 };
        attic_kit::shelf_with_tile_width(ui, id, attic_kit::scheme(ui).surface, width, |ui| {
            for tile in tiles {
                let response = attic_kit::tile(
                    ui,
                    &tile.name,
                    if artist { None } else { Some(&tile.subtitle) },
                    TileOpts {
                        width: Some(width),
                        artist,
                        ..TileOpts::default()
                    },
                    |ui, side| collection_art(ui, tile, side, covers, artist),
                );
                if response.clicked() {
                    local.push(match tile.kind {
                        CollectionKind::Album => Intent::OpenAlbum {
                            key: tile.key.clone(),
                        },
                        CollectionKind::Artist => Intent::OpenArtist {
                            key: tile.key.clone(),
                        },
                        CollectionKind::Folder => Intent::OpenPlaylist {
                            key: tile.key.clone(),
                        },
                    });
                }
            }
        });
        intents.extend(local);
    });
}

fn spotlight_block(
    ui: &mut Ui,
    spot: &crate::model::home::Spotlight,
    covers: &dyn Covers,
    intents: &mut Vec<Intent>,
) {
    let available = ui.available_width();
    let width = (available - 16.0).min(752.0);
    inset(ui, 8.0, (available - 8.0 - width).max(0.0), |ui| {
        let mut local = Vec::new();
        let head = attic_kit::spotlight(
            ui,
            spot.overline,
            &spot.artist_name,
            covers.texture(&spot.cover, 56.0),
            |ui| {
                let ground = attic_kit::scheme(ui).surface_container;
                attic_kit::shelf_with_tile_width(
                    ui,
                    Id::NULL.with("home/spotlight"),
                    ground,
                    120.0,
                    |ui| {
                        for album in &spot.albums {
                            let response = attic_kit::tile(
                                ui,
                                &album.name,
                                Some(&album.subtitle),
                                TileOpts {
                                    width: Some(120.0),
                                    title_lines: 2,
                                    ..TileOpts::default()
                                },
                                |ui, side| collection_art(ui, album, side, covers, false),
                            );
                            if response.clicked() {
                                local.push(Intent::OpenAlbum {
                                    key: album.key.clone(),
                                });
                            }
                        }
                    },
                );
            },
        );
        if head.clicked() {
            local.push(Intent::OpenArtist {
                key: spot.artist_key.clone(),
            });
        }
        intents.extend(local);
    });
}

fn filter_grid(ui: &mut Ui, model: &HomeModel, covers: &dyn Covers, intents: &mut Vec<Intent>) {
    let tiles: Vec<&CollectionTile> = match model.filter {
        HomeFilter::Albums => model.biggest_albums.iter().collect(),
        HomeFilter::Artists => model.biggest_artists.iter().collect(),
        HomeFilter::Folders => model.folders.iter().collect(),
        HomeFilter::All => Vec::new(),
    };
    inset(
        ui,
        attic_kit::space::PAGE_MARGIN,
        attic_kit::space::PAGE_MARGIN,
        |ui| {
            ui.add_space(attic_kit::space::COMPONENT_MARGIN);
            let columns = attic_kit::foundation::spacing::columns(
                ui.available_width(),
                attic_kit::space::TILE_MIN,
                attic_kit::space::SHELF_GAP,
            );
            let mut local = Vec::new();
            attic_kit::tile_grid(ui, &tiles, columns, |ui, tile| {
                let artist = tile.kind == CollectionKind::Artist;
                let response = attic_kit::tile(
                    ui,
                    &tile.name,
                    if artist { None } else { Some(&tile.subtitle) },
                    TileOpts {
                        width: None,
                        artist,
                        ..TileOpts::default()
                    },
                    |ui, side| collection_art(ui, tile, side, covers, artist),
                );
                if response.clicked() {
                    local.push(match tile.kind {
                        CollectionKind::Album => Intent::OpenAlbum {
                            key: tile.key.clone(),
                        },
                        CollectionKind::Artist => Intent::OpenArtist {
                            key: tile.key.clone(),
                        },
                        CollectionKind::Folder => Intent::OpenPlaylist {
                            key: tile.key.clone(),
                        },
                    });
                }
            });
            intents.extend(local);
        },
    );
}

// ---------------------------------------------------------------------------
// Private components and state screens
// ---------------------------------------------------------------------------

fn section(ui: &mut Ui, title: &str, overline: Option<&str>, add: impl FnOnce(&mut Ui)) {
    // The header carries the phone's 16 margin itself; its 8 plus the page's 8 reach 24. The
    // body has no such padding and starts at the page margin.
    inset(
        ui,
        attic_kit::space::COMPONENT_MARGIN,
        attic_kit::space::COMPONENT_MARGIN,
        |ui| attic_kit::section_header(ui, title, overline, None::<fn(&mut Ui)>),
    );
    inset(
        ui,
        attic_kit::space::PAGE_MARGIN,
        attic_kit::space::PAGE_MARGIN,
        add,
    );
}

/// A page column, inset from the content area on one or both sides.
fn inset<R>(ui: &mut Ui, left: f32, right: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let outer = ui.available_rect_before_wrap();
    let right = right.min((outer.width() - left).max(0.0));
    let rect = Rect::from_min_max(
        pos2(outer.min.x + left, outer.min.y),
        pos2(outer.max.x - right, outer.max.y),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
        add,
    )
    .inner
}

/// Draw a widget at an exact rect without moving the caller's cursor.
fn place_widget(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.place(rect, |ui: &mut Ui| {
        add(&mut *ui);
        ui.allocate_response(Vec2::ZERO, Sense::hover())
    });
}

fn menu_at(ui: &Ui, response: &Response) -> Pos2 {
    ui.input(|input| {
        input
            .pointer
            .interact_pos()
            .unwrap_or_else(|| response.rect.center())
    })
}

fn collection_art(
    ui: &mut Ui,
    tile: &CollectionTile,
    side: f32,
    covers: &dyn Covers,
    artist: bool,
) {
    if artist {
        attic_kit::artist_cover(ui, covers.texture(&tile.cover, side), Some(side));
    } else if tile.kind == CollectionKind::Folder || tile.mosaic.len() >= 4 {
        mosaic(ui, &tile.mosaic, side, covers);
    } else {
        attic_kit::cover(
            ui,
            covers.texture(&tile.cover, side),
            Some(side),
            CoverShape::BySize,
        );
    }
}

fn mosaic(ui: &mut Ui, keys: &[CoverKey], side: f32, covers: &dyn Covers) {
    let textures: Vec<_> = keys
        .iter()
        .filter_map(|key| covers.texture(key, side))
        .collect();
    attic_kit::mosaic(ui, &textures, Some(side), CoverShape::BySize);
}

/// The missing-folder card above the carousel. The kit has no card for this.
fn folder_problem_card(ui: &mut Ui, problem: &FolderProblem, intents: &mut Vec<Intent>) {
    let width = attic_kit::space::READABLE.min(ui.available_width() - 48.0);
    inset(
        ui,
        attic_kit::space::PAGE_MARGIN,
        attic_kit::space::PAGE_MARGIN,
        |ui| {
            let title_w = (width - 40.0 - 48.0).max(1.0);
            let title_h =
                attic_kit::measure_text(ui, TextStyle::TitleLarge, &problem.title, title_w, 2).y;
            let body_h = attic_kit::measure_text(
                ui,
                TextStyle::BodyLarge,
                &problem.body,
                title_w,
                usize::MAX,
            )
            .y;
            let height = 20.0 + title_h + 4.0 + body_h + 16.0 + 40.0 + 16.0;
            let response = ui.allocate_response(vec2(width, height), Sense::hover());
            let rect = response.rect;
            let scheme = attic_kit::scheme(ui);
            attic_kit::shapes::paint_filled(
                ui.painter(),
                &attic_kit::shapes::rounded_rect_outline(
                    rect,
                    attic_kit::CornerRadii::same(attic_kit::shapes::EXTRA_LARGE),
                ),
                scheme.surface_container_high,
            );
            place_widget(
                ui,
                Rect::from_min_size(
                    pos2(rect.min.x + 20.0, rect.min.y + 20.0),
                    vec2(title_w, title_h),
                ),
                |ui| {
                    attic_kit::text_colored(
                        ui,
                        TextStyle::TitleLarge,
                        problem.title.clone(),
                        scheme.on_surface,
                    );
                },
            );
            place_widget(
                ui,
                Rect::from_min_size(
                    pos2(rect.min.x + 20.0, rect.min.y + 20.0 + title_h + 4.0),
                    vec2(title_w, body_h),
                ),
                |ui| {
                    attic_kit::text_colored(
                        ui,
                        TextStyle::BodyLarge,
                        problem.body.clone(),
                        scheme.on_surface_variant,
                    );
                },
            );
            place_widget(
                ui,
                Rect::from_min_size(
                    pos2(rect.min.x + 20.0, rect.max.y - 16.0 - 40.0),
                    vec2(title_w, 40.0),
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        for (index, action) in problem.actions.iter().enumerate() {
                            if index > 0 {
                                ui.add_space(attic_kit::space::CHIP_GAP);
                            }
                            let opts = if index == 0 {
                                ButtonOpts::default()
                            } else {
                                ButtonOpts {
                                    variant: ButtonVariant::Text,
                                    ..ButtonOpts::default()
                                }
                            };
                            if attic_kit::button(ui, action.label, opts).clicked() {
                                intents.push(action_intent(action));
                            }
                        }
                    });
                },
            );
            place_widget(
                ui,
                Rect::from_min_size(
                    pos2(rect.max.x - 8.0 - 48.0, rect.min.y + 8.0),
                    vec2(48.0, 48.0),
                ),
                |ui| {
                    if attic_kit::icon_button(
                        ui,
                        Symbol::Close,
                        strings::CLOSE,
                        IconButtonOpts::default(),
                    )
                    .clicked()
                    {
                        let id = Id::NULL.with("home/dismissed_folder_problem");
                        ui.ctx().data_mut(|data| {
                            data.insert_temp(id, problem.key.clone());
                        });
                        intents.push(Intent::DismissFolderProblem {
                            key: problem.key.clone(),
                        });
                    }
                },
            );
        },
    );
}

fn folder_problem_visible(ctx: &egui::Context, problem: &FolderProblem) -> bool {
    let id = Id::NULL.with("home/dismissed_folder_problem");
    ctx.data(|data| data.get_temp::<String>(id))
        .is_none_or(|dismissed| dismissed != problem.key)
}

fn action_intent(action: &EmptyAction) -> Intent {
    match action.kind {
        EmptyActionKind::AddFolder => Intent::AddFolder,
        EmptyActionKind::Rescan => Intent::Rescan,
        EmptyActionKind::Retry => Intent::Retry {
            folder: action.folder.clone(),
        },
        EmptyActionKind::LibrarySettings => Intent::OpenLibrarySettings,
        EmptyActionKind::OpenPrivacySettings => Intent::OpenPrivacySettings,
    }
}

fn empty_page(ui: &mut Ui, empty: &EmptyLibrary, intents: &mut Vec<Intent>) {
    let area = ui.available_rect_before_wrap();
    let width = 544.0f32.min(area.width());
    let rect = Rect::from_min_size(
        pos2(area.center().x - width * 0.5, area.min.y + 64.0),
        vec2(width, (area.height() - 64.0).max(0.0)),
    );
    let picture = match empty.picture {
        EmptyPicture::CloverFolder => KitEmptyPicture::Clover(Symbol::FolderOpen),
        EmptyPicture::CloverMusicOff => KitEmptyPicture::Clover(Symbol::MusicOff),
        EmptyPicture::GoneFolder => KitEmptyPicture::Symbol(Symbol::FolderOpen),
        EmptyPicture::RefusedLock => KitEmptyPicture::Symbol(Symbol::Lock),
    };
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
        |ui| {
            attic_kit::empty_state(
                ui,
                &empty.title,
                Some(&empty.body),
                picture,
                Some(|ui: &mut Ui| {
                    ui.horizontal_centered(|ui| {
                        for (index, action) in empty.actions.iter().enumerate() {
                            if index > 0 {
                                ui.add_space(attic_kit::space::CHIP_GAP);
                            }
                            let opts = if index == 0 {
                                ButtonOpts::default()
                            } else {
                                ButtonOpts {
                                    variant: ButtonVariant::Text,
                                    ..ButtonOpts::default()
                                }
                            };
                            if attic_kit::button(ui, action.label, opts).clicked() {
                                intents.push(action_intent(action));
                            }
                        }
                    });
                }),
            );
        },
    );
}

fn scan_block(ui: &mut Ui, scan: &ScanProgress) {
    let area = ui.available_rect_before_wrap();
    let width = 560.0f32.min(area.width());
    let height = 264.0f32.min(area.height());
    let rect = Rect::from_center_size(area.center(), vec2(width, height));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center)),
        |ui| {
            attic_kit::loading_indicator(ui, true, 72.0);
            ui.add_space(24.0);
            attic_kit::text_colored(
                ui,
                TextStyle::TitleLarge,
                scan.title,
                attic_kit::scheme(ui).on_surface,
            );
            ui.add_space(24.0);
            let cell = ((width - 32.0 - 2.0 * attic_kit::space::CHIP_GAP) / 3.0).max(1.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                for (index, (value, label)) in [
                    (&scan.folders, scan.folders_label),
                    (&scan.files_found, scan.files_label),
                    (&scan.songs_added, scan.songs_label),
                ]
                .into_iter()
                .enumerate()
                {
                    if index > 0 {
                        ui.add_space(attic_kit::space::CHIP_GAP);
                    }
                    ui.allocate_ui_with_layout(
                        vec2(cell, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| attic_kit::stat_tile(ui, value, label, false),
                    );
                }
            });
            ui.add_space(16.0);
            match scan.fraction {
                Some(fraction) => {
                    attic_kit::wavy_linear_progress(ui, fraction, true, None);
                }
                None => {
                    ui.add_space(10.0);
                }
            }
        },
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::home::MoodTile;
    use crate::model::shell::{
        EmptyAction, EmptyActionKind, EmptyPicture, FolderProblem, ScanProgress,
    };
    use crate::screens::shots::shoot;
    use crate::services::library::CoverKey;
    use attic_radio::mood_mixes::Mood;
    use egui_kittest::{Harness, kittest::Queryable};

    fn key(name: &str) -> CoverKey {
        CoverKey::Track(name.to_owned())
    }

    fn make_tracks(
        names: &[(&str, &str)],
        context: &str,
        playing: Option<usize>,
    ) -> Vec<HomeTrack> {
        names
            .iter()
            .enumerate()
            .map(|(index, (title, artist))| HomeTrack {
                key: format!("{}-{}", title.to_lowercase().replace(' ', "-"), artist),
                title: (*title).to_owned(),
                artist: (*artist).to_owned(),
                cover: key(title),
                playing: playing == Some(index),
                context_name: context.to_owned(),
            })
            .collect()
    }

    fn shelf(title: &'static str, tracks: Vec<HomeTrack>) -> SongShelf {
        SongShelf {
            title,
            overline: None,
            context_name: title,
            tracks,
        }
    }

    fn full_model() -> HomeModel {
        let tracks = make_tracks(
            &[
                ("Paper Lanterns", "Mira Okafor"),
                ("Glasshouse", "Mira Okafor"),
                ("Blue Hour", "Kavya Raman"),
                ("Slow Tide", "Kavya Raman"),
                ("Amber Sky", "Dara Osei"),
                ("Kettle On", "Dara Osei"),
                ("Platform Six", "Inez Vale"),
                ("Drift Mode", "Inez Vale"),
                ("Room Tone", "Noor Hadid"),
                ("Porch Light", "Noor Hadid"),
                ("Low Water", "Mira Okafor"),
                ("Nightjar", "Kavya Raman"),
            ],
            strings::HOME_RECENTLY_PLAYED,
            Some(0),
        );
        let tile = |name: &str, subtitle: &str, cover: CoverKey| CollectionTile {
            kind: CollectionKind::Album,
            key: name.to_owned(),
            name: name.to_owned(),
            subtitle: subtitle.to_owned(),
            cover,
            mosaic: Vec::new(),
        };
        HomeModel {
            filter: HomeFilter::All,
            is_empty: false,
            shortcuts: vec![
                Shortcut::Liked,
                Shortcut::Album(crate::model::home::ShortcutTile {
                    key: "paper-lanterns".to_owned(),
                    title: "Paper Lanterns".to_owned(),
                    subtitle: "Mira Okafor, 2025".to_owned(),
                    cover: key("Paper Lanterns"),
                    mosaic: Vec::new(),
                }),
                Shortcut::Folder(crate::model::home::ShortcutTile {
                    key: "Hindi Hits".to_owned(),
                    title: "Hindi Hits".to_owned(),
                    subtitle: "24 songs".to_owned(),
                    cover: key("Amber Sky"),
                    mosaic: vec![
                        key("Amber Sky"),
                        key("Kettle On"),
                        key("Room Tone"),
                        key("Porch Light"),
                    ],
                }),
                Shortcut::Album(crate::model::home::ShortcutTile {
                    key: "blue-hour".to_owned(),
                    title: "Blue Hour".to_owned(),
                    subtitle: "Kavya Raman, 2024".to_owned(),
                    cover: key("Blue Hour"),
                    mosaic: Vec::new(),
                }),
                Shortcut::Album(crate::model::home::ShortcutTile {
                    key: "glasshouse".to_owned(),
                    title: "Glasshouse".to_owned(),
                    subtitle: "Mira Okafor, 2024".to_owned(),
                    cover: key("Glasshouse"),
                    mosaic: Vec::new(),
                }),
                Shortcut::Folder(crate::model::home::ShortcutTile {
                    key: "Evening Ragas".to_owned(),
                    title: "Evening Ragas".to_owned(),
                    subtitle: "18 songs".to_owned(),
                    cover: key("Amber Sky"),
                    mosaic: vec![
                        key("Amber Sky"),
                        key("Kettle On"),
                        key("Low Water"),
                        key("Nightjar"),
                    ],
                }),
            ],
            favourite_count: "42".to_owned(),
            favourite_unit: strings::home_favourites_unit(42),
            wrapped: Some(crate::model::home::RecapTeaser {
                title: "Your 2026 so far".to_owned(),
                body: "18,420 minutes. See your top songs and cards to share.".to_owned(),
                minutes: 18_420,
                year: 2026,
                year_ended: false,
                mosaic: vec![key("Paper Lanterns"), key("Blue Hour")],
            }),
            speed_dial: [
                "Porch Light",
                "Platform Six",
                "Patang",
                "Glasshouse",
                "Azulejo",
            ]
            .iter()
            .enumerate()
            .map(|(index, title)| crate::model::home::InstantMix {
                key: format!("mix-{index}"),
                title: (*title).to_owned(),
                cover: key(title),
                now: index == 1,
                context_name: format!("Radio · {title}"),
            })
            .collect(),
            taste_mixes: vec![crate::model::home::TasteMix {
                name: "Mix: Mira Okafor and more".to_owned(),
                tracks: tracks[..4].to_vec(),
                mosaic: tracks[..4]
                    .iter()
                    .map(|track| track.cover.clone())
                    .collect(),
                song_count: "25 songs".to_owned(),
            }],
            moods: vec![MoodTile {
                mood: Mood::Chill,
                name: strings::MOOD_CHILL,
                description: strings::MOOD_CHILL_BODY,
                tracks: tracks[..8].to_vec(),
                mosaic: tracks[..4]
                    .iter()
                    .map(|track| track.cover.clone())
                    .collect(),
                cover: key("Paper Lanterns"),
                song_count: "25 songs".to_owned(),
                context_name: "Chill mood mix".to_owned(),
            }],
            ask_for_moods: true,
            recent_tracks: shelf(strings::HOME_RECENTLY_PLAYED, tracks.clone()),
            on_repeat: shelf(
                strings::HOME_ON_REPEAT,
                tracks.iter().rev().take(5).cloned().collect(),
            ),
            not_lately: shelf(strings::HOME_NOT_LATELY, Vec::new()),
            newly_added: shelf(
                strings::HOME_NEWLY_ADDED,
                tracks.iter().skip(3).take(5).cloned().collect(),
            ),
            start_listening: SongShelf {
                overline: Some(strings::HOME_START_LISTENING_OVERLINE),
                ..shelf(strings::HOME_START_LISTENING, tracks[..4].to_vec())
            },
            folders: vec![CollectionTile {
                kind: CollectionKind::Folder,
                key: "Hindi Hits".to_owned(),
                name: "Hindi Hits".to_owned(),
                subtitle: "24 songs".to_owned(),
                cover: key("Amber Sky"),
                mosaic: tracks[..4]
                    .iter()
                    .map(|track| track.cover.clone())
                    .collect(),
            }],
            biggest_albums: vec![
                tile("Paper Lanterns", "Mira Okafor", key("Paper Lanterns")),
                tile("Blue Hour", "Kavya Raman", key("Blue Hour")),
                tile("Glasshouse", "Mira Okafor", key("Glasshouse")),
            ],
            biggest_artists: vec![CollectionTile {
                kind: CollectionKind::Artist,
                key: "mira".to_owned(),
                name: "Mira Okafor".to_owned(),
                subtitle: String::new(),
                cover: key("Paper Lanterns"),
                mosaic: Vec::new(),
            }],
            spotlight: Some(crate::model::home::Spotlight {
                overline: strings::HOME_MORE_FROM,
                artist_key: "mira".to_owned(),
                artist_name: "Mira Okafor".to_owned(),
                cover: key("Paper Lanterns"),
                albums: vec![
                    tile("Paper Lanterns", "2025", key("Paper Lanterns")),
                    tile("Glasshouse", "2024", key("Glasshouse")),
                ],
            }),
            current_key: Some(tracks[0].key.clone()),
            is_playing: true,
            radio_seed_key: Some("mix-1".to_owned()),
            folder_problem: None,
            scan: None,
            empty: None,
        }
    }

    fn empty_model() -> HomeModel {
        HomeModel {
            is_empty: true,
            shortcuts: Vec::new(),
            taste_mixes: Vec::new(),
            moods: Vec::new(),
            speed_dial: Vec::new(),
            wrapped: None,
            current_key: None,
            empty: Some(EmptyLibrary {
                picture: EmptyPicture::CloverFolder,
                title: strings::DESKTOP_EMPTY_NO_FOLDERS_TITLE.to_owned(),
                body: strings::DESKTOP_EMPTY_NO_FOLDERS_BODY.to_owned(),
                actions: vec![EmptyAction {
                    label: strings::DESKTOP_SETTINGS_FOLDERS_ADD,
                    kind: EmptyActionKind::AddFolder,
                    folder: None,
                }],
            }),
            ..full_model()
        }
    }

    fn scanning_model() -> HomeModel {
        HomeModel {
            shortcuts: Vec::new(),
            scan: Some(ScanProgress {
                title: strings::ONBOARDING_SCANNING,
                folders: "2 of 3".to_owned(),
                folders_label: strings::DESKTOP_SCAN_STAT_FOLDERS,
                files_found: "1,284".to_owned(),
                files_label: strings::DESKTOP_SCAN_STAT_FILES,
                songs_added: "1,197".to_owned(),
                songs_label: strings::DESKTOP_SCAN_STAT_SONGS,
                fraction: Some(0.66),
                tooltip_title: strings::DESKTOP_SCAN_TOOLTIP,
                tooltip_count: "1,197 songs added".to_owned(),
                running: true,
            }),
            ..full_model()
        }
    }

    fn problem_model() -> HomeModel {
        HomeModel {
            folder_problem: Some(FolderProblem {
                key: "/music/Hindi".to_owned(),
                title: "Can't find Hindi".to_owned(),
                body: strings::DESKTOP_EMPTY_FOLDER_MISSING_BODY.to_owned(),
                actions: vec![
                    EmptyAction {
                        label: strings::DESKTOP_TRY_AGAIN,
                        kind: EmptyActionKind::Retry,
                        folder: Some(PathBuf::from("/music/Hindi")),
                    },
                    EmptyAction {
                        label: strings::DESKTOP_EMPTY_LIBRARY_SETTINGS,
                        kind: EmptyActionKind::LibrarySettings,
                        folder: None,
                    },
                ],
            }),
            ..full_model()
        }
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        attic_kit::theme::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &attic_kit::Scheme::app(false));
        ctx
    }

    fn draw_in(ctx: &egui::Context, model: &HomeModel, size: Vec2) {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..egui::RawInput::default()
            },
            |ui| {
                let area =
                    Rect::from_min_max(pos2(attic_kit::space::RAIL, 0.0), pos2(size.x, size.y));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| {
                        show(ui, model, &crate::screens::NoCovers);
                    },
                );
            },
        )
        .drop_without_applying_deltas();
    }

    #[test]
    fn drawing_full_home_does_not_panic() {
        let ctx = context();
        draw_in(&ctx, &full_model(), vec2(1280.0, 800.0));
        let model = problem_model();
        draw_in(&ctx, &model, vec2(1280.0, 800.0));
        draw_in(
            &ctx,
            &HomeModel {
                filter: HomeFilter::Albums,
                ..full_model()
            },
            vec2(1280.0, 800.0),
        );
        draw_in(
            &ctx,
            &HomeModel {
                filter: HomeFilter::Artists,
                ..full_model()
            },
            vec2(1280.0, 800.0),
        );
        draw_in(
            &ctx,
            &HomeModel {
                filter: HomeFilter::Folders,
                ..full_model()
            },
            vec2(1280.0, 800.0),
        );
        draw_in(&ctx, &empty_model(), vec2(1280.0, 800.0));
        draw_in(&ctx, &scanning_model(), vec2(1280.0, 800.0));
        draw_in(&ctx, &full_model(), vec2(960.0, 640.0));
    }

    #[test]
    fn clicking_a_filter_segment_reports_the_filter_intent() {
        let ctx = context();
        let model = full_model();
        let point = pos2(320.0, 128.0);
        let inputs = [
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                events: vec![egui::Event::PointerMoved(point)],
                ..egui::RawInput::default()
            },
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                events: vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                events: vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
        ];
        let mut seen = Vec::new();
        for input in inputs {
            ctx.run_ui(input, |ui| {
                let area =
                    Rect::from_min_max(pos2(attic_kit::space::RAIL, 0.0), pos2(1280.0, 800.0));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| seen = show(ui, &model, &crate::screens::NoCovers),
                );
            })
            .drop_without_applying_deltas();
        }
        assert!(
            seen.iter()
                .any(|intent| matches!(intent, Intent::SetFilter(HomeFilter::Albums))),
            "expected the Albums filter intent, got {seen:?}"
        );
    }

    fn click_at(
        ctx: &egui::Context,
        model: &HomeModel,
        size: Vec2,
        point: Pos2,
        button: egui::PointerButton,
    ) -> Vec<Intent> {
        let mut seen = Vec::new();
        for events in [
            vec![egui::Event::PointerMoved(point)],
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        ] {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..egui::RawInput::default()
                },
                |ui| {
                    let area =
                        Rect::from_min_max(pos2(attic_kit::space::RAIL, 0.0), pos2(size.x, size.y));
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(area)
                            .layout(Layout::top_down(Align::LEFT)),
                        |ui| seen = show(ui, model, &crate::screens::NoCovers),
                    );
                },
            )
            .drop_without_applying_deltas();
        }
        seen
    }

    fn click_label(model: &HomeModel, size: Vec2, label: &str) -> Vec<Intent> {
        let mut harness = Harness::builder()
            .with_size(size)
            .with_accessibility_check(false)
            .with_context_setup(|ctx| {
                attic_kit::theme::install(ctx);
                attic_kit::set_app_scheme(ctx, &attic_kit::Scheme::app(false));
            })
            .build_ui_state(
                |ui, intents: &mut Vec<Intent>| {
                    intents.extend(show(ui, model, &crate::screens::NoCovers));
                },
                Vec::new(),
            );
        harness.run_steps(2);
        harness.get_by_label(label).click();
        harness.run_steps(2);
        harness.state().clone()
    }

    fn bare_sections() -> HomeModel {
        let mut model = full_model();
        model.shortcuts.clear();
        model.wrapped = None;
        model.speed_dial.clear();
        model.taste_mixes.clear();
        model.moods.clear();
        model.ask_for_moods = false;
        model.recent_tracks.tracks.clear();
        model.on_repeat.tracks.clear();
        model.not_lately.tracks.clear();
        model.newly_added.tracks.clear();
        model.start_listening.tracks.clear();
        model.folders.clear();
        model.biggest_albums.clear();
        model.biggest_artists.clear();
        model.spotlight = None;
        model.folder_problem = None;
        model
    }

    #[test]
    fn clicking_the_shortcuts_and_recap_card_reports_their_intents() {
        let model = full_model();
        let size = vec2(1280.0, 800.0);
        let primary = egui::PointerButton::Primary;
        assert_eq!(
            click_at(&context(), &model, size, pos2(130.0, 180.0), primary),
            vec![Intent::OpenFavourites]
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(200.0, 180.0), primary),
            vec![Intent::OpenAlbum {
                key: "paper-lanterns".to_owned()
            }]
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(550.0, 180.0), primary),
            vec![Intent::OpenPlaylist {
                key: "Hindi Hits".to_owned()
            }]
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(130.0, 450.0), primary),
            vec![Intent::OpenRecap]
        );
    }

    #[test]
    fn clicking_the_settings_gear_reports_the_settings_intent() {
        let model = full_model();
        let intents = click_at(
            &context(),
            &model,
            vec2(1280.0, 800.0),
            pos2(1248.0, 24.0),
            egui::PointerButton::Primary,
        );
        assert!(intents.contains(&Intent::OpenSettings), "got {intents:?}");
    }

    #[test]
    fn clicking_an_instant_mix_starts_radio_or_opens_its_menu() {
        let model = full_model();
        let size = vec2(1280.0, 800.0);
        let point = pos2(700.0, 485.0);
        assert_eq!(
            click_at(
                &context(),
                &model,
                size,
                point,
                egui::PointerButton::Primary
            ),
            vec![Intent::StartMix {
                key: "mix-0".to_owned(),
                context: "Radio · Porch Light".to_owned(),
            }]
        );
        let menu = click_at(
            &context(),
            &model,
            size,
            point,
            egui::PointerButton::Secondary,
        );
        assert!(
            menu.iter().any(|intent| matches!(
                intent,
                Intent::ShowMenu { key, title, at }
                    if key == "mix-0" && title == "Porch Light" && at.x.is_finite() && at.y.is_finite()
            )),
            "expected the mix menu intent, got {menu:?}"
        );
    }

    #[test]
    fn clicking_the_sections_and_mood_prompt_reports_their_intents() {
        let model = full_model();
        let size = vec2(1280.0, 2200.0);
        let primary = egui::PointerButton::Primary;
        let played = click_at(&context(), &model, size, pos2(130.0, 850.0), primary);
        assert!(
            played.iter().any(|intent| matches!(
                intent,
                Intent::Play { keys, index, context }
                    if keys.len() == 4 && *index == 0 && context == "Mix: Mira Okafor and more"
            )),
            "expected the mix to play from its first song, got {played:?}"
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(200.0, 1200.0), primary),
            vec![Intent::OpenInterests]
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(270.0, 1200.0), primary),
            vec![Intent::DismissMoodPrompt]
        );
        assert_eq!(
            click_at(&context(), &model, size, pos2(130.0, 1300.0), primary),
            vec![Intent::OpenMood {
                name: strings::MOOD_CHILL.to_owned()
            }]
        );
        let label = strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&"Paper Lanterns"]);
        let menu = click_label(&model, vec2(1280.0, 3200.0), &label);
        assert!(
            menu.iter().any(|intent| matches!(
                intent,
                Intent::ShowMenu { key, title, .. }
                    if key == "paper-lanterns-Mira Okafor" && title == "Paper Lanterns"
            )),
            "expected the song row's menu intent, got {menu:?}"
        );
        assert!(
            !menu
                .iter()
                .any(|intent| matches!(intent, Intent::Play { .. })),
            "the row must not play when its menu button is clicked: {menu:?}"
        );
    }

    #[test]
    fn clicking_a_song_tile_plays_its_shelf() {
        let mut model = bare_sections();
        model.recent_tracks = full_model().recent_tracks;
        let seen = click_at(
            &context(),
            &model,
            vec2(1280.0, 800.0),
            pos2(130.0, 260.0),
            egui::PointerButton::Primary,
        );
        assert!(
            seen.iter().any(|intent| matches!(
                intent,
                Intent::Play { context, index, .. }
                    if context == strings::HOME_RECENTLY_PLAYED && *index == 0
            )),
            "expected the shelf to play from its first song, got {seen:?}"
        );
    }

    #[test]
    fn clicking_an_artist_tile_opens_the_artist() {
        let mut model = bare_sections();
        model.biggest_artists = full_model().biggest_artists;
        assert_eq!(
            click_at(
                &context(),
                &model,
                vec2(1280.0, 800.0),
                pos2(170.0, 260.0),
                egui::PointerButton::Primary,
            ),
            vec![Intent::OpenArtist {
                key: "mira".to_owned()
            }]
        );
    }

    #[test]
    fn clicking_state_actions_reports_their_intents() {
        let size = vec2(1280.0, 800.0);
        let primary = egui::PointerButton::Primary;
        let problem = problem_model();
        assert!(
            click_at(&context(), &problem, size, pos2(160.0, 234.0), primary)
                .iter()
                .any(|intent| matches!(
                    intent,
                    Intent::Retry { folder }
                        if folder.as_deref() == Some(std::path::Path::new("/music/Hindi"))
                ))
        );
        assert!(
            click_at(&context(), &problem, size, pos2(270.0, 234.0), primary)
                .contains(&Intent::OpenLibrarySettings)
        );
        assert!(
            click_at(&context(), &problem, size, pos2(800.0, 150.0), primary)
                .iter()
                .any(|intent| matches!(
                    intent,
                    Intent::DismissFolderProblem { key } if key == "/music/Hindi"
                ))
        );
        let empty = empty_model();
        assert!(
            click_at(&context(), &empty, size, pos2(480.0, 422.0), primary)
                .contains(&Intent::AddFolder)
        );
    }

    #[test]
    fn screenshot_states() {
        let shots = [
            ("home-full-1280x800", full_model(), 1280.0, 800.0, false),
            ("home-full-1280x800", full_model(), 1280.0, 800.0, true),
            ("home-empty-1280x800", empty_model(), 1280.0, 800.0, false),
            ("home-empty-1280x800", empty_model(), 1280.0, 800.0, true),
            (
                "home-scanning-1280x800",
                scanning_model(),
                1280.0,
                800.0,
                false,
            ),
            (
                "home-scanning-1280x800",
                scanning_model(),
                1280.0,
                800.0,
                true,
            ),
            ("home-full-960x640", full_model(), 960.0, 640.0, false),
            ("home-empty-960x640", empty_model(), 960.0, 640.0, false),
            (
                "home-scanning-960x640",
                scanning_model(),
                960.0,
                640.0,
                false,
            ),
        ];
        for (name, model, width, height, dark) in shots {
            match shoot(name, width, height, dark, |ui| {
                let area =
                    Rect::from_min_max(pos2(attic_kit::space::RAIL, 0.0), pos2(width, height));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(area)
                        .layout(Layout::top_down(Align::LEFT)),
                    |ui| {
                        show(ui, &model, &crate::screens::NoCovers);
                    },
                );
            }) {
                Ok(path) => eprintln!("wrote {}", path.display()),
                Err(message) => eprintln!("no GPU for screenshots here: {message}"),
            }
        }
    }
}
