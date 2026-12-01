//! Search: Browse tiles and query results (desktop/DESIGN.md, Screens).

use attic_core::strings;
use attic_kit::{
    CollectionRowOpts, CoverShape, EmptyPicture, IconButtonOpts, RowLead, ScrollOpts, SearchLead,
    SongRowOpts, Symbol, TileOpts,
};

use super::Covers;
use crate::model::search::{BrowseTile, ResultRow, SearchModel};
use crate::route::Route;
use crate::services::library::CoverKey;

/// The kit gives the search field no exported height token.
const FIELD_HEIGHT: f32 = 56.0;
/// The album shelf's tile width, from the Search frame in DESIGN.md.
const ALBUM_TILE_WIDTH: f32 = 120.0;
/// A collection row's lead slot, which the kit sizes but does not export.
const COLLECTION_LEAD: f32 = 56.0;
/// A song row's cover.
const ROW_COVER: f32 = 48.0;

/// Visual state the shell owns: the text being typed and the page's scroll offset.
#[derive(Clone, Debug, Default)]
pub struct SearchViewState {
    pub query: String,
    pub scroll: f32,
    /// Focus last frame: egui drops the field's focus on the Enter frame, before the kit reads it.
    pub field_focused: bool,
}

/// What the user did on Search. The shell turns each into an app action.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchIntent {
    /// The field's text changed to this value.
    QueryChanged(String),
    /// Enter was pressed in the field.
    Submitted,
    /// The clear button or Escape emptied the field.
    Cleared,
    /// Play the matching songs from this one.
    PlaySong {
        key: String,
        index: usize,
        context: String,
    },
    /// Open a song's menu at the pointer, or at the row's start edge.
    SongMenu {
        key: String,
        index: usize,
        title: String,
        at: Option<egui::Pos2>,
    },
    OpenAlbum(String),
    OpenArtist(String),
    OpenFolder(String),
    OpenPlaylist(i64),
    OpenGenre(String),
    OpenMood(String),
    /// A collection row with a route Search does not otherwise name.
    OpenRoute(Route),
    OpenSettings,
}

/// Turn a tile's or result row's route into the intent the shell can follow.
fn open(route: &Route) -> SearchIntent {
    match route {
        Route::Album(key) => SearchIntent::OpenAlbum(key.clone()),
        Route::Artist(key) => SearchIntent::OpenArtist(key.clone()),
        Route::Folder(name) => SearchIntent::OpenFolder(name.clone()),
        Route::Playlist(id) => SearchIntent::OpenPlaylist(*id),
        Route::Genre(key) => SearchIntent::OpenGenre(key.clone()),
        Route::Mood(id) => SearchIntent::OpenMood(id.clone()),
        other => SearchIntent::OpenRoute(other.clone()),
    }
}

/// Draw Search from its model and return what the user did.
pub fn show(
    ui: &mut egui::Ui,
    model: &SearchModel,
    covers: &dyn Covers,
    state: &mut SearchViewState,
) -> Vec<SearchIntent> {
    let mut intents = Vec::new();

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        let mut settings = false;
        let settings_tip = format!("{} {}", strings::SETTINGS, attic_kit::shortcut(","));
        attic_kit::root_app_bar(
            ui,
            strings::SEARCH_TITLE,
            attic_kit::scrolled_fraction(state.scroll),
            |ui| {
                settings |= attic_kit::icon_button(
                    ui,
                    Symbol::Settings,
                    &settings_tip,
                    IconButtonOpts::default(),
                )
                .clicked();
            },
        );
        if settings {
            intents.push(SearchIntent::OpenSettings);
        }

        let field_width =
            (ui.available_width() - attic_kit::space::PAGE_MARGIN).min(attic_kit::space::READABLE);
        let (slot, _) = ui.allocate_exact_size(
            egui::vec2(field_width + attic_kit::space::PAGE_MARGIN, FIELD_HEIGHT),
            egui::Sense::hover(),
        );
        let field_rect = egui::Rect::from_min_size(
            slot.min + egui::vec2(attic_kit::space::PAGE_MARGIN, 0.0),
            egui::vec2(field_width, FIELD_HEIGHT),
        );
        let field_was_focused = state.field_focused;
        let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field_rect));
        let search = attic_kit::search_field(
            &mut field_ui,
            &mut state.query,
            strings::SEARCH_PLACEHOLDER,
            SearchLead::Glyph,
        );
        if search.cleared {
            intents.push(SearchIntent::Cleared);
        } else if search.changed {
            intents.push(SearchIntent::QueryChanged(state.query.clone()));
        }
        let enter = field_was_focused && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if search.submitted || enter {
            intents.push(SearchIntent::Submitted);
        }
        state.field_focused = search.response.has_focus();
        let _ = search
            .response
            .clone()
            .accessible_name(strings::SEARCH_PLACEHOLDER);

        let browsing = state.query.trim().is_empty();
        if !browsing {
            ui.add_space(attic_kit::space::GROUP_SPACING);
        }

        let player_bar = if model.current_key.is_some() {
            attic_kit::space::PLAYER_BAR
        } else {
            0.0
        };
        let scroll = attic_kit::scroll_area(
            ui,
            egui::Id::NULL.with("attic.search.page"),
            ScrollOpts {
                bottom_inset: player_bar,
            },
            |ui| {
                let outer = ui.available_rect_before_wrap();
                let inset = attic_kit::space::COMPONENT_MARGIN / 2.0;
                let page_rect = egui::Rect::from_min_max(
                    egui::pos2(outer.min.x + inset, outer.min.y),
                    egui::pos2(outer.max.x - inset, outer.max.y),
                );
                let mut page = ui.new_child(egui::UiBuilder::new().max_rect(page_rect));
                if browsing {
                    browse(&mut page, model, covers, &mut intents);
                } else if let Some(no_results) = &model.no_results {
                    attic_kit::empty_state(
                        &mut page,
                        &no_results.title,
                        Some(&no_results.body),
                        EmptyPicture::Symbol(Symbol::SearchOff),
                        None::<fn(&mut egui::Ui)>,
                    );
                } else if let Some(found) = &model.results {
                    draw_results(&mut page, model, found, covers, &mut intents);
                }
                page.add_space(attic_kit::space::DOCK_CLEARANCE + player_bar);
                ui.advance_cursor_after_rect(egui::Rect::from_min_max(
                    outer.min,
                    egui::pos2(outer.max.x, page.min_rect().max.y),
                ));
            },
        );
        state.scroll = scroll.offset;
    });

    intents
}

/// Browse's folder, mood, genre and album tiles.
fn browse(
    ui: &mut egui::Ui,
    model: &SearchModel,
    covers: &dyn Covers,
    intents: &mut Vec<SearchIntent>,
) {
    attic_kit::section_header(ui, strings::SEARCH_BROWSE, None, None::<fn(&mut egui::Ui)>);

    // The browse page sits 8 inside the content area; the components add the other 16.
    let inset = attic_kit::space::COMPONENT_MARGIN;
    let folders: Vec<&BrowseTile> = model
        .tiles
        .iter()
        .filter(|tile| matches!(tile.destination, Route::Folder(_)))
        .collect();
    tile_rows(ui, &folders, covers, intents);

    if !model.moods.is_empty() {
        attic_kit::list_label_at(ui, strings::SEARCH_MOODS, inset);
        let moods = model.moods.iter().collect::<Vec<_>>();
        tile_rows(ui, &moods, covers, intents);
    }
    if !model.genres.is_empty() {
        attic_kit::list_label_at(ui, strings::SEARCH_GENRES, inset);
        let genres = model.genres.iter().collect::<Vec<_>>();
        tile_rows(ui, &genres, covers, intents);
    }

    let albums: Vec<&BrowseTile> = model
        .tiles
        .iter()
        .filter(|tile| !matches!(tile.destination, Route::Folder(_)))
        .collect();
    if !albums.is_empty() {
        attic_kit::list_label_at(ui, strings::HOME_ALBUMS, inset);
        album_shelf(ui, &albums, covers, intents);
    }
}

/// Rows of browse tiles, eight apart, in cells at least 180 wide.
fn tile_rows(
    ui: &mut egui::Ui,
    tiles: &[&BrowseTile],
    covers: &dyn Covers,
    intents: &mut Vec<SearchIntent>,
) {
    if tiles.is_empty() {
        return;
    }
    let margin = attic_kit::space::COMPONENT_MARGIN;
    let gap = attic_kit::space::CHIP_GAP;
    let leading = margin / 2.0;
    let available = (ui.available_width() - leading - margin).max(0.0);
    let count = attic_kit::spacing::columns(available, attic_kit::space::BROWSE_MIN, gap);
    let cell = ((available - gap * (count - 1) as f32) / count as f32).max(0.0);

    for (index, row) in tiles.chunks(count).enumerate() {
        if index > 0 {
            ui.add_space(gap);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
            ui.add_space(leading);
            for tile in row {
                ui.allocate_ui_with_layout(
                    egui::vec2(cell, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let seed = tile.cover.as_ref().and_then(|key| covers.seed(key));
                        let response = attic_kit::browse_tile(
                            ui,
                            &tile.title,
                            Some(&tile.subtitle),
                            seed,
                            |ui, size| {
                                let arts: Vec<_> = tile
                                    .mosaic_ids
                                    .iter()
                                    .filter_map(|key| covers.texture(key, size))
                                    .collect();
                                attic_kit::mosaic(ui, &arts, Some(size), CoverShape::BySize);
                            },
                        );
                        if response.clicked() {
                            intents.push(open(&tile.destination));
                        }
                    },
                );
            }
        });
    }
}

/// Browse's horizontal shelf of the biggest albums.
fn album_shelf(
    ui: &mut egui::Ui,
    albums: &[&BrowseTile],
    covers: &dyn Covers,
    intents: &mut Vec<SearchIntent>,
) {
    let ground = attic_kit::scheme(ui).surface;
    attic_kit::shelf_with_tile_width(
        ui,
        egui::Id::NULL.with("attic.search.albums"),
        ground,
        ALBUM_TILE_WIDTH,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(attic_kit::space::SHELF_GAP, 0.0);
                for album in albums {
                    let response = attic_kit::tile(
                        ui,
                        &album.title,
                        album.artist.as_deref(),
                        TileOpts {
                            width: Some(ALBUM_TILE_WIDTH),
                            title_lines: 1,
                            ..TileOpts::default()
                        },
                        |ui, size| {
                            let art = album
                                .cover
                                .as_ref()
                                .and_then(|key| covers.texture(key, size));
                            attic_kit::cover(ui, art, None, CoverShape::BySize);
                        },
                    );
                    if response.clicked() {
                        intents.push(open(&album.destination));
                    }
                }
            });
        },
    );
}

/// What a query opens first, then the songs it plays.
fn draw_results(
    ui: &mut egui::Ui,
    model: &SearchModel,
    found: &crate::model::search::SearchResults,
    covers: &dyn Covers,
    intents: &mut Vec<SearchIntent>,
) {
    let columns = attic_kit::row_columns(ui.available_width());
    attic_kit::column_group_items(
        ui,
        &found.rows,
        columns,
        attic_kit::COLLECTION_ROW_HEIGHT,
        |ui, _, row| collection_row(ui, row, covers, intents),
    );

    if found.tracks.is_empty() {
        return;
    }
    attic_kit::list_label(ui, strings::LIBRARY_FILTER_SONGS);
    attic_kit::column_group_items(
        ui,
        &found.tracks,
        columns,
        attic_kit::SONG_ROW_HEIGHT,
        |ui, index, track| {
            let key = &track.key;
            let cover = covers.texture(&CoverKey::Track(key.clone()), ROW_COVER);
            let current = model.current_key.as_deref() == Some(key.as_str());
            let response = attic_kit::song_row(
                ui,
                &track.title,
                &track.artist,
                RowLead::Cover(cover),
                SongRowOpts {
                    current,
                    playing: current && model.is_playing,
                    has_menu: true,
                    ..SongRowOpts::default()
                },
                |ui| {
                    if attic_kit::row_more_button(ui, &track.title).clicked() {
                        intents.push(SearchIntent::SongMenu {
                            key: key.clone(),
                            index,
                            title: track.title.clone(),
                            at: None,
                        });
                    }
                },
            );
            if response.secondary_clicked() {
                intents.push(SearchIntent::SongMenu {
                    key: key.clone(),
                    index,
                    title: track.title.clone(),
                    at: response.menu_at,
                });
            }
            if response.clicked() {
                intents.push(SearchIntent::PlaySong {
                    key: key.clone(),
                    index,
                    context: model.context_name.clone(),
                });
            }
        },
    );
}

/// One matching collection: a cookie, a cover or a mosaic says which kind.
fn collection_row(
    ui: &mut egui::Ui,
    row: &ResultRow,
    covers: &dyn Covers,
    intents: &mut Vec<SearchIntent>,
) {
    let response = attic_kit::collection_row(
        ui,
        &row.title,
        &row.subtitle,
        CollectionRowOpts::default(),
        |ui| {
            let size = COLLECTION_LEAD;
            if row.cookie {
                let art = row.cover.as_ref().and_then(|key| covers.texture(key, size));
                attic_kit::artist_cover(ui, art, Some(size));
            } else if row.mosaic_ids.is_empty() {
                let art = row.cover.as_ref().and_then(|key| covers.texture(key, size));
                attic_kit::cover(ui, art, Some(size), CoverShape::BySize);
            } else {
                let arts: Vec<_> = row
                    .mosaic_ids
                    .iter()
                    .filter_map(|key| covers.texture(key, size))
                    .collect();
                attic_kit::mosaic(ui, &arts, Some(size), CoverShape::BySize);
            }
        },
        None::<fn(&mut egui::Ui)>,
    );
    if response.clicked() {
        intents.push(open(&row.destination));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::{RawTrack, Track, library_builder};
    use attic_kit::Scheme;
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Ui, Vec2};
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::model::search::{NoResults, SearchResults};
    use crate::screens::NoCovers;

    fn track(key: &str, title: &str, artist: &str) -> Track {
        let raw = RawTrack {
            media_id: key.parse().unwrap_or(1),
            display_name: format!("{key}.mp3"),
            relative_path: "Music/".to_string(),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some("Album".to_string()),
            cd_track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: None,
            composer: None,
            genre: None,
            path: PathBuf::new(),
            modified_sec: 0,
            size_bytes: 0,
        };
        library_builder::build(&[raw], Some("Music"))
            .tracks
            .into_iter()
            .next()
            .expect("one raw track builds one track")
    }

    fn tile(title: &str, key: &str, route: Route) -> BrowseTile {
        BrowseTile {
            title: title.to_string(),
            cover: Some(CoverKey::Track(key.to_string())),
            destination: route,
            song_count: 12,
            subtitle: "12 songs".to_string(),
            artist: Some("Mira Okafor".to_string()),
            mosaic_ids: vec![CoverKey::Track(key.to_string())],
        }
    }

    fn browse_model() -> SearchModel {
        SearchModel {
            query: String::new(),
            results: None,
            tiles: vec![
                tile("Bollywood", "1", Route::Folder("Bollywood".to_string())),
                tile("Tamil", "2", Route::Folder("Tamil".to_string())),
                tile("Hindi", "3", Route::Folder("Hindi".to_string())),
                tile("Español", "4", Route::Folder("Español".to_string())),
                tile("Late Night", "5", Route::Folder("Late Night".to_string())),
                tile("Paper Lanterns", "6", Route::Album("paper".to_string())),
                tile("Monsoon", "7", Route::Album("monsoon".to_string())),
                tile("Nightfall", "8", Route::Album("nightfall".to_string())),
            ],
            genres: vec![
                tile("Indie", "9", Route::Genre("indie".to_string())),
                tile("Film", "10", Route::Genre("film".to_string())),
                tile("Electronic", "11", Route::Genre("electronic".to_string())),
            ],
            moods: vec![
                tile("Chill", "12", Route::Mood("chill".to_string())),
                tile("Happy", "13", Route::Mood("happy".to_string())),
                tile("Focus", "14", Route::Mood("focus".to_string())),
            ],
            no_results: None,
            context_name: strings::CONTEXT_SEARCH_RESULTS.to_string(),
            current_key: None,
            is_playing: false,
        }
    }

    fn results_model() -> SearchModel {
        let song = track("10", "Kadai Kaatu", "Kavya Raman");
        let artist_row = ResultRow {
            title: "Kavya Raman".to_string(),
            subtitle: strings::SEARCH_RESULT_ARTIST.to_string(),
            cover: Some(CoverKey::Track("10".to_string())),
            mosaic_ids: Vec::new(),
            destination: Route::Artist("kavya".to_string()),
            cookie: true,
        };
        let band = "Tide & Tamarind".to_string();
        let album_row = ResultRow {
            title: "Kadalkarai Sessions".to_string(),
            subtitle: strings::fmt(strings::SEARCH_RESULT_ALBUM, &[&band]),
            cover: Some(CoverKey::Track("11".to_string())),
            mosaic_ids: Vec::new(),
            destination: Route::Album("kadalkarai".to_string()),
            cookie: false,
        };
        let playlist_row = ResultRow {
            title: "Evening Ragas".to_string(),
            subtitle: strings::SEARCH_RESULT_PLAYLIST.to_string(),
            cover: None,
            mosaic_ids: vec![
                CoverKey::Track("12".to_string()),
                CoverKey::Track("13".to_string()),
            ],
            destination: Route::Folder("Evening Ragas".to_string()),
            cookie: false,
        };
        let mut model = browse_model();
        model.query = "ka".to_string();
        model.results = Some(SearchResults {
            tracks: vec![
                song,
                track("11", "Baadal Ka Khat", "Ruhaan Sethi"),
                track("12", "Maarghazhi Kaalai", "Kavya Raman"),
            ],
            rows: vec![artist_row, album_row, playlist_row],
            ..SearchResults::default()
        });
        model
    }

    fn no_results_model() -> SearchModel {
        let mut model = browse_model();
        model.query = "lantrens".to_string();
        model.results = Some(SearchResults::default());
        model.no_results = Some(NoResults {
            title: "No results for “lantrens”".to_string(),
            body: strings::SEARCH_NO_RESULTS_BODY.to_string(),
        });
        model
    }

    fn all_routes_model() -> SearchModel {
        let routes = [
            ("Kavya Raman", Route::Artist("kavya".to_string())),
            ("Paper Lanterns", Route::Album("paper".to_string())),
            ("Evening Ragas", Route::Folder("Evening Ragas".to_string())),
            ("Chill", Route::Mood("chill".to_string())),
            ("Indie", Route::Genre("indie".to_string())),
            ("Weekend List", Route::Playlist(7)),
        ];
        let rows = routes
            .iter()
            .map(|(title, destination)| ResultRow {
                title: (*title).to_string(),
                subtitle: strings::SEARCH_RESULT_PLAYLIST.to_string(),
                cover: None,
                mosaic_ids: Vec::new(),
                destination: destination.clone(),
                cookie: false,
            })
            .collect();
        let mut model = browse_model();
        model.query = "ka".to_string();
        model.results = Some(SearchResults {
            rows,
            ..SearchResults::default()
        });
        model
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        ctx
    }

    /// Headless frame with the text galleys egui painted, one entry per text shape.
    fn painted_texts(
        ctx: &egui::Context,
        size: Vec2,
        mut draw: impl FnMut(&mut Ui),
    ) -> Vec<(Rect, String, bool, Vec<String>)> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
                |ui| draw(ui),
            );
        });
        let mut painted = Vec::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let rows = text
                    .galley
                    .rows
                    .iter()
                    .map(|row| row.glyphs.iter().map(|glyph| glyph.chr).collect::<String>())
                    .collect();
                painted.push((
                    text.galley.rect.translate(text.pos.to_vec2()),
                    text.galley.text().to_owned(),
                    text.galley.elided,
                    rows,
                ));
            }
        }
        output.drop_without_applying_deltas();
        painted
    }

    fn titles_model(titles: &[&str]) -> SearchModel {
        let mut model = browse_model();
        model.tiles = titles
            .iter()
            .enumerate()
            .map(|(index, title)| {
                tile(
                    title,
                    &(index as i64 + 100).to_string(),
                    Route::Folder((*title).to_string()),
                )
            })
            .collect();
        model
    }

    #[test]
    fn browse_titles_wrap_only_between_words() {
        let ctx = context();
        let titles = [
            "Saregama Carvaan",
            "Stage & Screen",
            "Folk, World, & Country",
            "Supercalifragilisticexpialidocious",
        ];
        let model = titles_model(&titles);
        // The content area beside the rail in a 1280 × 800 and a 900 × 640 window.
        for (width, height) in [(1184.0, 800.0), (804.0, 640.0)] {
            let painted = painted_texts(&ctx, Vec2::new(width, height), |ui| {
                show(ui, &model, &NoCovers, &mut SearchViewState::default());
            });
            let rows_of = |title: &str| {
                let (_, _, elided, rows) = painted
                    .iter()
                    .find(|(_, text, _, _)| text.replace('\n', " ") == title)
                    .unwrap_or_else(|| panic!("{width}: {title} is not painted"));
                let rows: Vec<String> = rows.iter().map(|row| row.trim().to_owned()).collect();
                (*elided, rows)
            };
            // At 1184 the tiles are 182.67 wide (DESIGN.md, Search) and both names need two lines.
            let two_lines = if width == 1184.0 {
                vec![
                    ("Saregama Carvaan", ["Saregama", "Carvaan"]),
                    ("Stage & Screen", ["Stage &", "Screen"]),
                ]
            } else {
                Vec::new()
            };
            for (title, expected) in two_lines {
                let (elided, rows) = rows_of(title);
                assert_eq!(rows, expected, "{width}: {title}");
                assert!(!elided, "{width}: {title} is cut");
            }
            // Every row but a cut last one is a run of whole words from the title.
            for title in titles {
                let (elided, rows) = rows_of(title);
                let words: Vec<&str> = title.split(' ').collect();
                let mut word = 0;
                for (index, row) in rows.iter().enumerate() {
                    if elided && index + 1 == rows.len() {
                        assert!(row.ends_with('…'), "{width}: {title} is cut without '…'");
                        break;
                    }
                    for part in row.split(' ') {
                        assert_eq!(
                            Some(&part),
                            words.get(word),
                            "{width}: {title} breaks inside a word, rows {rows:?}"
                        );
                        word += 1;
                    }
                }
            }
            let (elided, rows) = rows_of("Supercalifragilisticexpialidocious");
            assert!(
                elided,
                "{width}: the long word fits, so this checks nothing"
            );
            assert_eq!(rows.len(), 1, "{width}: one word is split over {rows:?}");
        }
    }

    fn input(events: Vec<Event>) -> egui::RawInput {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1184.0, 800.0))),
            ..Default::default()
        };
        input.events = events;
        input
    }

    fn frame(
        ctx: &egui::Context,
        model: &SearchModel,
        state: &mut SearchViewState,
        events: Vec<Event>,
    ) -> Vec<SearchIntent> {
        let mut intents = Vec::new();
        ctx.run_ui(input(events), |ui| {
            intents = show(ui, model, &NoCovers, state);
        })
        .drop_without_applying_deltas();
        intents
    }

    fn click_label(
        model: &SearchModel,
        state: &mut SearchViewState,
        size: Vec2,
        label: &str,
    ) -> Vec<SearchIntent> {
        let mut harness = Harness::builder()
            .with_size(size)
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::install)
            .build_ui_state(
                |ui, intents: &mut Vec<SearchIntent>| {
                    intents.extend(show(ui, model, &NoCovers, state));
                },
                Vec::new(),
            );
        harness.run_steps(2);
        harness.get_by_label(label).click();
        harness.run_steps(2);
        harness.state().clone()
    }

    fn click(at: Pos2) -> Vec<Event> {
        vec![
            Event::PointerMoved(at),
            Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    #[test]
    fn browse_draws_and_a_tile_opens_its_folder() {
        let ctx = context();
        let model = browse_model();
        let mut state = SearchViewState::default();
        assert!(frame(&ctx, &model, &mut state, Vec::new()).is_empty());

        // The section header is above the first tile row.
        let at = Pos2::new(100.0, 260.0);
        let intents = frame(&ctx, &model, &mut state, click(at));
        assert!(
            intents.contains(&SearchIntent::OpenFolder("Bollywood".to_string())),
            "clicking the folder tile opens it: {intents:?}"
        );
    }

    #[test]
    fn results_play_a_song_and_open_the_first_row() {
        let ctx = context();
        let model = results_model();
        let mut state = SearchViewState {
            query: "ka".to_string(),
            ..SearchViewState::default()
        };
        assert!(frame(&ctx, &model, &mut state, Vec::new()).is_empty());

        let artist = Pos2::new(209.0, 176.0);
        assert_eq!(
            frame(&ctx, &model, &mut state, click(artist)),
            vec![SearchIntent::OpenArtist("kavya".to_string())]
        );

        let song = Pos2::new(60.0, 290.0);
        let key = model.results.as_ref().expect("results").tracks[0]
            .key
            .clone();
        assert_eq!(
            frame(&ctx, &model, &mut state, click(song)),
            vec![SearchIntent::PlaySong {
                key,
                index: 0,
                context: strings::CONTEXT_SEARCH_RESULTS.to_string(),
            }]
        );
    }

    #[test]
    fn every_result_kind_reports_its_destination() {
        let ctx = context();
        let model = all_routes_model();
        let mut state = SearchViewState {
            query: "ka".to_string(),
            ..SearchViewState::default()
        };
        assert!(frame(&ctx, &model, &mut state, Vec::new()).is_empty());

        let cases = [
            (
                Pos2::new(200.0, 200.0),
                SearchIntent::OpenArtist("kavya".to_string()),
            ),
            (
                Pos2::new(200.0, 280.0),
                SearchIntent::OpenAlbum("paper".to_string()),
            ),
            (
                Pos2::new(580.0, 200.0),
                SearchIntent::OpenFolder("Evening Ragas".to_string()),
            ),
            (
                Pos2::new(580.0, 280.0),
                SearchIntent::OpenMood("chill".to_string()),
            ),
            (
                Pos2::new(960.0, 200.0),
                SearchIntent::OpenGenre("indie".to_string()),
            ),
            (Pos2::new(960.0, 280.0), SearchIntent::OpenPlaylist(7)),
        ];
        for (at, expected) in cases {
            assert_eq!(
                frame(&ctx, &model, &mut state, click(at)),
                vec![expected],
                "{at:?}"
            );
        }
    }

    #[test]
    fn a_song_rows_more_button_reports_the_song() {
        let ctx = context();
        let mut model = results_model();
        model.results.as_mut().expect("results").rows.clear();
        let mut state = SearchViewState {
            query: "ka".to_string(),
            ..SearchViewState::default()
        };
        assert!(frame(&ctx, &model, &mut state, Vec::new()).is_empty());

        let label = strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&"Kadai Kaatu"]);
        let intents = click_label(&model, &mut state, Vec2::new(1184.0, 800.0), &label);
        assert_eq!(
            intents,
            vec![SearchIntent::SongMenu {
                key: "Music/10.mp3".to_string(),
                index: 0,
                title: "Kadai Kaatu".to_string(),
                at: None,
            }]
        );
    }

    #[test]
    fn typing_in_the_field_reports_the_new_query() {
        let ctx = context();
        let model = results_model();
        let mut state = SearchViewState {
            query: "ka".to_string(),
            ..SearchViewState::default()
        };
        let command = Modifiers {
            command: true,
            ..Modifiers::NONE
        };
        frame(
            &ctx,
            &model,
            &mut state,
            vec![
                Event::ModifiersChanged(command),
                Event::Key {
                    key: Key::F,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: command,
                },
            ],
        );
        let intents = frame(&ctx, &model, &mut state, vec![Event::Text("b".to_string())]);
        assert!(
            intents.contains(&SearchIntent::QueryChanged(state.query.clone())),
            "{intents:?}"
        );
        assert!(!state.query.is_empty());
    }

    #[test]
    fn no_results_draws_without_an_intent() {
        let ctx = context();
        let model = no_results_model();
        let mut state = SearchViewState {
            query: "lantrens".to_string(),
            ..SearchViewState::default()
        };
        assert!(frame(&ctx, &model, &mut state, Vec::new()).is_empty());
        assert!(frame(&ctx, &model, &mut state, click(Pos2::new(600.0, 400.0))).is_empty());
    }

    #[test]
    fn enter_in_the_field_submits_and_escape_reports_a_clear() {
        let ctx = context();
        let model = results_model();
        let mut state = SearchViewState {
            query: "ka".to_string(),
            ..SearchViewState::default()
        };
        // ⌘F focuses the kit's field and selects its text.
        let command = Modifiers {
            command: true,
            ..Modifiers::NONE
        };
        frame(
            &ctx,
            &model,
            &mut state,
            vec![
                Event::ModifiersChanged(command),
                Event::Key {
                    key: Key::F,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: command,
                },
            ],
        );
        let enter = frame(
            &ctx,
            &model,
            &mut state,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(enter, vec![SearchIntent::Submitted]);

        frame(
            &ctx,
            &model,
            &mut state,
            vec![
                Event::ModifiersChanged(command),
                Event::Key {
                    key: Key::F,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: command,
                },
            ],
        );
        let escape = frame(
            &ctx,
            &model,
            &mut state,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(escape, vec![SearchIntent::Cleared]);
        assert!(state.query.is_empty());
    }

    fn shot(name: &str, width: f32, height: f32, dark: bool, model: &SearchModel, query: &str) {
        let result = crate::screens::shots::shoot(name, width, height, dark, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                attic_kit::title_strip(ui);
                let outer = ui.available_rect_before_wrap();
                let content = egui::Rect::from_min_max(
                    egui::pos2(outer.min.x + attic_kit::space::RAIL, outer.min.y),
                    outer.max,
                );
                let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content));
                let mut state = SearchViewState {
                    query: query.to_string(),
                    ..SearchViewState::default()
                };
                let _ = show(&mut content_ui, model, &NoCovers, &mut state);
                ui.advance_cursor_after_rect(egui::Rect::from_min_max(
                    outer.min,
                    egui::pos2(outer.max.x, content_ui.min_rect().max.y),
                ));
            });
        });
        match result {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }

    #[test]
    fn screenshots() {
        let browse = browse_model();
        let results = results_model();
        let none = no_results_model();
        for (name, model, query) in [
            ("search-browse", &browse, ""),
            ("search-results", &results, "ka"),
            ("search-no-results", &none, "lantrens"),
        ] {
            let wide = format!("{name}-1280x800");
            shot(&wide, 1280.0, 800.0, false, model, query);
            shot(&wide, 1280.0, 800.0, true, model, query);
            let narrow = format!("{name}-960x640");
            shot(&narrow, 960.0, 640.0, false, model, query);
        }
    }
}
