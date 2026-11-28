//! Album, Artist, Playlist, Folder playlist, Favourites and Genre pages.
//!
//! Every page is a pure view over its model: it draws with `attic-kit`, asks [`Covers`] for art and
//! returns its own intent enum. [`header`] holds the card and control row the six pages share;
//! [`gone`] holds the missing-collection state.

mod album;
mod artist;
mod favourites;
mod folder;
mod genre;
mod gone;
mod header;
mod playlist;

#[allow(unused_imports)]
pub use album::{AlbumIntent, album};
#[allow(unused_imports)]
pub use artist::{ArtistIntent, artist};
#[allow(unused_imports)]
pub use favourites::{LikedIntent, favourites};
#[allow(unused_imports)]
pub use folder::{FolderIntent, folder};
#[allow(unused_imports)]
pub use genre::{GenreIntent, genre};
#[allow(unused_imports)]
pub use gone::{GoneIntent, gone};
#[allow(unused_imports)]
pub use playlist::{PlaylistIntent, PlaylistViewState, playlist};

use attic_kit::{space, spacing};
use egui::{Rect, Vec2};

use crate::model::collections::{CollectionSong, SongLead};
use crate::screens::Covers;

/// One of the buttons in a collection's header card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Play,
    Shuffle,
    Add,
    Radio,
}

/// The frame a collection is drawn in, calculated once from the pane it is given.
pub(crate) struct Frame {
    pub pane: f32,
    /// True when the collection owns the screen and has a back button.
    pub back: bool,
    pub two_panes: bool,
    /// Width of the header card's pane.
    pub start: f32,
    /// Space between the pane's start and its card: 24 own, 8 beside the Library's list.
    pub lead: f32,
    pub card_width: f32,
    /// The group cells' region in the end pane, or the whole content in one column.
    pub cells: Rect,
    pub row_columns: usize,
    pub tile_columns: usize,
}

impl Frame {
    /// Lay a collection out for a pane of `pane` points. `back` is false beside the Library's list.
    pub fn new(pane: f32, back: bool) -> Self {
        let two_panes = pane >= 760.0;
        let start = if pane >= 1000.0 { 360.0 } else { 320.0 };
        let lead = if back { 24.0 } else { 8.0 };
        let (cells_start, cells_end) = if two_panes {
            (start + 8.0, pane - 24.0)
        } else {
            (24.0, pane - 24.0)
        };
        let cells_width = (cells_end - cells_start).max(0.0);
        Self {
            pane,
            back,
            two_panes,
            start,
            lead,
            card_width: if two_panes {
                (start - lead - 16.0).max(0.0)
            } else {
                cells_width
            },
            cells: Rect::from_min_max(egui::pos2(cells_start, 0.0), egui::pos2(cells_end, 0.0)),
            row_columns: spacing::columns(cells_width, space::ROW_MIN, space::SHELF_GAP),
            tile_columns: spacing::columns(cells_width, space::TILE_MIN, space::SHELF_GAP),
        }
    }

    /// The gap above a collection's first row, inside the scrolling end pane.
    pub fn gap(&self) -> f32 {
        if !self.two_panes {
            12.0
        } else if self.back {
            8.0
        } else {
            0.0
        }
    }
}

/// The lead of a model's song, with the cover art the screen can find.
pub(crate) fn row_lead(song: &CollectionSong, covers: &dyn Covers) -> attic_kit::RowLead {
    let art = |key: &crate::services::library::CoverKey| {
        covers.texture(key, attic_kit::shapes::GROUP_GAP.max(48.0))
    };
    match &song.lead {
        SongLead::Number(number) => attic_kit::RowLead::Number(*number),
        SongLead::RankedCover(rank) => {
            attic_kit::RowLead::RankedCover(*rank as u32, song.cover.as_ref().and_then(art))
        }
        SongLead::Cover => attic_kit::RowLead::Cover(song.cover.as_ref().and_then(art)),
    }
}

/// How a collection draws one of its song rows.
pub(crate) fn row_opts(song: &CollectionSong) -> attic_kit::SongRowOpts {
    attic_kit::SongRowOpts {
        current: song.current,
        playing: song.playing,
        has_menu: true,
        ..attic_kit::SongRowOpts::default()
    }
}

/// Send the header's control clicks through one constructor, so pages share the same order.
pub(crate) fn push_controls<T>(
    out: &mut Vec<T>,
    responses: &header::HeaderResponse,
    make: impl Fn(Control) -> Option<T>,
) {
    let mut push = |control| {
        if let Some(intent) = make(control) {
            out.push(intent);
        }
    };
    if responses.play.clicked() {
        push(Control::Play);
    }
    if responses.shuffle.clicked() {
        push(Control::Shuffle);
    }
    if responses.add.clicked() {
        push(Control::Add);
    }
    if responses
        .radio
        .as_ref()
        .is_some_and(egui::Response::clicked)
    {
        push(Control::Radio);
    }
}

/// Open a page's menu on the frame after its button was clicked.
///
/// The kit's `menu` treats a click outside itself as dismissive. Opening during the click frame
/// would let that same click close the menu at once, so the request is held until the next frame.
#[derive(Clone, Default)]
struct PendingMenu(Option<(egui::Id, egui::Rect)>);

pub(crate) fn open_menu_later(ui: &mut egui::Ui, id: egui::Id, anchor: egui::Rect) {
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            egui::Id::NULL.with("collections::pending_menu"),
            PendingMenu(Some((id, anchor))),
        );
    });
    ui.ctx().request_repaint();
}

/// Take a pending menu request and open it. Returns true on the frame it was opened.
pub(crate) fn take_menu_request(ctx: &egui::Context) -> bool {
    let pending: PendingMenu = ctx
        .data_mut(|data| data.remove_temp(egui::Id::NULL.with("collections::pending_menu")))
        .unwrap_or_default();
    match pending.0 {
        Some((id, anchor)) => {
            attic_kit::open_menu(
                ctx,
                id,
                attic_kit::MenuAnchor::Under(anchor, egui::Align::Max),
            );
            true
        }
        None => false,
    }
}

/// Put a collection's end pane into one scrolling column with the kit's overlay bar.
pub(crate) fn list_scroll<T>(
    ui: &mut egui::Ui,
    frame: &Frame,
    id: egui::Id,
    add: impl FnOnce(&mut egui::Ui) -> Vec<T>,
) -> Vec<T> {
    // In two panes the list starts under the detail bar, level with the card, not below it: the
    // card occupies the start pane and can be taller than the bar. In one column it follows the
    // card, with the kind's gap already added by the page.
    let top = if frame.two_panes {
        ui.min_rect().top() + if frame.back { space::DETAIL_BAR } else { 0.0 } + frame.gap()
    } else {
        ui.cursor().top()
    };
    let bottom = ui.max_rect().bottom();
    let left = ui.min_rect().left();
    let region = egui::Rect::from_min_max(
        egui::pos2(left + frame.cells.min.x, top),
        egui::pos2(left + frame.cells.max.x, bottom),
    );
    let mut pane = ui.new_child(egui::UiBuilder::new().max_rect(region));
    let mut out = Vec::new();
    attic_kit::bleed(&mut pane, 16.0, 16.0, |ui| {
        attic_kit::scroll_area(ui, id, attic_kit::ScrollOpts::default(), |ui| {
            out.extend(add(ui));
            ui.add_space(space::DOCK_CLEARANCE);
        });
    });
    ui.advance_cursor_after_rect(region);
    out
}

/// Draw a collection's song list in its columns, with an optional line under the last row.
///
/// The caller turns a row click or menu request into its own intent. The scroll area and its overlay
/// bar come from the kit; the group cells come from the kit's column layout.
pub(crate) fn song_list<T>(
    ui: &mut egui::Ui,
    frame: &Frame,
    id: egui::Id,
    songs: &[CollectionSong],
    covers: &dyn Covers,
    footer: Option<&str>,
    mut on_row: impl FnMut(usize, &CollectionSong, attic_kit::RowResponse, egui::Response) -> Option<T>,
) -> Vec<T> {
    list_scroll(ui, frame, id, |ui| {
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
                    row_lead(song, covers),
                    row_opts(song),
                    |ui| {
                        more = attic_kit::row_more_button(ui, &song.title);
                    },
                );
                if let Some(intent) = on_row(index, song, row, more) {
                    out.push(intent);
                }
            },
        );
        if let Some(footer) = footer {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                // One inset lines up with the group cells, the other indents the summary from them.
                ui.add_space(2.0 * attic_kit::space::COMPONENT_MARGIN);
                attic_kit::text_colored(
                    ui,
                    attic_kit::TextStyle::LabelLarge,
                    footer,
                    attic_kit::scheme(ui).on_surface_variant,
                );
            });
        }
        out
    })
}

/// The area a list of `count` songs takes in a scrolling pane, after its top gap.
pub(crate) fn songs_height(count: usize, columns: usize) -> f32 {
    if count == 0 || columns == 0 {
        return 0.0;
    }
    let lines = count.div_ceil(columns);
    lines as f32 * (attic_kit::SONG_ROW_HEIGHT + attic_kit::shapes::GROUP_GAP)
        - attic_kit::shapes::GROUP_GAP
}

/// Where a song's row sits in the frame's column layout, relative to the pane's origin.
pub(crate) fn song_rect(frame: &Frame, top: f32, index: usize, count: usize) -> Rect {
    let columns = frame.row_columns.max(1);
    let per_column = count.div_ceil(columns).max(1);
    let column = index / per_column;
    let line = index % per_column;
    let pitch = attic_kit::SONG_ROW_HEIGHT + attic_kit::shapes::GROUP_GAP;
    let gap = if columns > 1 {
        attic_kit::shapes::GROUP_SPACING
    } else {
        0.0
    };
    let cell_width = ((frame.cells.width() - gap * (columns - 1) as f32) / columns as f32).max(0.0);
    let x = frame.cells.min.x + column as f32 * (cell_width + gap);
    Rect::from_min_size(
        egui::pos2(x, top + line as f32 * pitch),
        Vec2::new(cell_width, attic_kit::SONG_ROW_HEIGHT),
    )
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::sync::{Arc, Mutex};

    use attic_core::{
        Album, Library, RawTrack, genres::Genre, library_builder, strings::CONTEXT_FAVOURITES,
    };
    use attic_kit::{Scheme, space};
    use egui::{Event, Key, PointerButton, Pos2, RawInput, Rect};

    use crate::{
        model::collections::{
            AlbumModel, ArtistModel, CollectionArt, CollectionByline, CollectionHeader,
            CollectionSong, FolderModel, GenreModel, GoneKind, GoneState, LikedModel, PlayControls,
            PlaylistModel, PlaylistView, RadioInfo, SongLead,
        },
        services::{
            library::CoverKey,
            player::RadioSeed,
            user_data::{UserDataSnapshot, UserPlaylist},
        },
    };

    /// Covers with no art, shared by the frame tests.
    pub fn no_covers() -> crate::screens::NoCovers {
        crate::screens::NoCovers
    }

    fn raw(id: i64, file: &str, title: &str, artist: &str, album: &str) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: format!("Music/{artist}/{album}/{file}"),
            title: Some(title.to_string()),
            artist: Some(artist.to_string()),
            album: Some(album.to_string()),
            cd_track_number: Some((id % 9 + 1).to_string()),
            duration_ms: 180_000,
            year: Some(2025),
            date_added_sec: id,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: Some(artist.to_string()),
            composer: None,
            genre: None,
            path: std::path::PathBuf::from(format!("/music/{file}")),
            modified_sec: 0,
            size_bytes: 0,
        }
    }

    /// A small invented library: one three-song album and one single.
    pub fn library() -> Library {
        let rows = vec![
            raw(
                1,
                "01 Lights.mp3",
                "Lights Over Water",
                "Mira Okafor",
                "Paper Lanterns",
            ),
            raw(
                2,
                "02 Porch.mp3",
                "Porch Light",
                "Mira Okafor",
                "Paper Lanterns",
            ),
            raw(
                3,
                "03 Moth.mp3",
                "Moth Letters",
                "Mira Okafor",
                "Paper Lanterns",
            ),
            raw(4, "01 Salt.mp3", "Salt in the Air", "Iravu Rail", "Salt"),
            raw(5, "01 Rain.mp3", "Rain on Glass", "Iravu Rail", "Salt"),
        ];
        library_builder::build(&rows, Some("Music"))
    }

    fn controls(name: &str, enabled: bool, smart: Option<bool>) -> PlayControls {
        PlayControls {
            context_name: name.to_string(),
            keys: Vec::new(),
            enabled,
            shuffle_on: false,
            is_playing: false,
            smart_shuffle: smart,
            smart_pick_count: 1,
            play_label: attic_core::strings::PLAY,
            pause_label: attic_core::strings::PAUSE,
            shuffle_cd: "Shuffle".to_string(),
            add_to_playlist_cd: "Add to a playlist".to_string(),
            smart_shuffle_label: attic_core::strings::COLLECTION_SMART_SHUFFLE,
        }
    }

    fn header(title: &str, art: CollectionArt, seed: Option<CoverKey>) -> CollectionHeader {
        CollectionHeader {
            title: title.to_string(),
            byline: None,
            meta: vec!["5 songs, 15 min".to_string()],
            summary: "5 songs, 15 min".to_string(),
            art,
            cover_seed: seed,
        }
    }

    fn songs(lib: &Library) -> Vec<CollectionSong> {
        lib.tracks
            .iter()
            .enumerate()
            .map(|(index, track)| CollectionSong {
                key: track.key.clone(),
                title: track.title.clone(),
                artist: track.artist.clone(),
                index,
                cover: Some(CoverKey::Track(track.key.clone())),
                lead: SongLead::Cover,
                current: false,
                playing: false,
                more_cd: format!("More options for {}", track.title),
            })
            .collect()
    }

    /// Model data for the frames, all invented.
    pub fn album_model(lib: &Library) -> AlbumModel {
        let mut head = header(
            "Paper Lanterns",
            CollectionArt::Cover(Some(CoverKey::Album("paper".into()))),
            Some(CoverKey::Album("paper".into())),
        );
        head.byline = Some(CollectionByline {
            name: "Mira Okafor".into(),
            cover: Some(CoverKey::Track(lib.tracks[0].key.clone())),
            open_artist_key: Some("artist:mira".into()),
        });
        head.meta = vec!["Album • 2025".into(), "5 songs, 15 min".into()];
        let mut rows = songs(lib);
        for (index, row) in rows.iter_mut().enumerate() {
            row.lead = SongLead::Number(index as u32 + 1);
        }
        AlbumModel {
            state: crate::model::collections::CollectionState::Ready,
            header: head,
            controls: controls("Paper Lanterns", true, None),
            songs: rows,
            current_key: None,
            is_playing: false,
            footer: "5 songs, 15 min".into(),
        }
    }

    pub fn artist_model(lib: &Library) -> ArtistModel {
        ArtistModel {
            state: crate::model::collections::CollectionState::Ready,
            header: header(
                "Mira Okafor",
                CollectionArt::Artist(Some(CoverKey::Track(lib.tracks[0].key.clone()))),
                Some(CoverKey::Track(lib.tracks[0].key.clone())),
            ),
            controls: controls("Mira Okafor", true, None),
            songs: songs(lib),
            top_count: 5,
            albums: Vec::new(),
            current_key: None,
            is_playing: false,
        }
    }

    pub fn playlist_model(lib: &Library) -> PlaylistModel {
        let keys: Vec<CoverKey> = lib
            .tracks
            .iter()
            .take(4)
            .map(|track| CoverKey::Track(track.key.clone()))
            .collect();
        PlaylistModel {
            state: crate::model::collections::CollectionState::Ready,
            header: header(
                "Long drive",
                CollectionArt::Mosaic(keys.clone()),
                keys.first().cloned(),
            ),
            controls: controls("Long drive", true, Some(false)),
            songs: songs(lib),
            view: PlaylistView::default(),
            playlist_id: Some(7),
            current_key: None,
            is_playing: false,
            empty: None,
            can_reorder: true,
            can_rename: true,
            can_delete: true,
            rename_title: "Rename playlist",
            delete_title: "Delete Long drive?".into(),
            name_label: "Name",
            add_songs_title: "Add songs",
            reorder_title: "Reorder songs",
            reorder_label: "Long drive, 5 songs".into(),
            reorder_done_cd: "Done reordering",
            add_songs_cd: "Add songs",
            reorder_cd: "Reorder songs",
            options_cd: "Playlist options",
        }
    }

    pub fn folder_model(lib: &Library) -> FolderModel {
        let keys: Vec<CoverKey> = lib
            .tracks
            .iter()
            .take(4)
            .map(|track| CoverKey::Track(track.key.clone()))
            .collect();
        FolderModel {
            state: crate::model::collections::CollectionState::Ready,
            header: header(
                "Tamil",
                CollectionArt::Mosaic(keys.clone()),
                keys.first().cloned(),
            ),
            controls: controls("Tamil", true, None),
            songs: songs(lib),
            current_key: None,
            is_playing: false,
        }
    }

    pub fn liked_model(lib: &Library) -> LikedModel {
        LikedModel {
            state: crate::model::collections::CollectionState::Ready,
            header: header("Favourites", CollectionArt::Favourites, None),
            controls: controls(CONTEXT_FAVOURITES, true, Some(false)),
            songs: songs(lib),
            current_key: None,
            is_playing: false,
            overflow_open: false,
            menu_available: true,
            options_cd: "Favourites options",
            empty: None,
        }
    }

    pub fn genre_model(lib: &Library) -> GenreModel {
        let keys: Vec<CoverKey> = lib
            .tracks
            .iter()
            .take(4)
            .map(|track| CoverKey::Track(track.key.clone()))
            .collect();
        GenreModel {
            state: crate::model::collections::CollectionState::Ready,
            header: header(
                "Pop",
                CollectionArt::Mosaic(keys.clone()),
                keys.first().cloned(),
            ),
            controls: controls("Pop", true, None),
            songs: songs(lib),
            albums: Vec::new(),
            radio: Some(RadioInfo {
                seed: RadioSeed::Genre {
                    key: "pop".into(),
                    name: "Pop".into(),
                },
                context_name: "Radio · Pop".into(),
                cd: "Start radio from Pop".into(),
                unanalysed_message: "Radio needs analysed songs",
            }),
            current_key: None,
            is_playing: false,
            add_to_playlist_cd: "Add Pop to a playlist".into(),
            albums_header: "Albums",
            songs_header: "Songs",
        }
    }

    pub fn gone_model() -> GoneState {
        GoneState {
            kind: GoneKind::Album,
            title: attic_core::strings::COLLECTION_ALBUM_GONE,
            body: attic_core::strings::DESKTOP_COLLECTION_GONE_BODY,
            back: attic_core::strings::BACK,
        }
    }

    /// A small library's album, for the album tile on Genre.
    pub fn album_tile(lib: &Library) -> crate::model::collections::AlbumTile {
        let album: &Album = &lib.albums[0];
        crate::model::collections::AlbumTile {
            key: album.key.clone(),
            title: album.name.clone(),
            subtitle: album.artist.clone(),
            cover: album
                .tracks
                .first()
                .map(|track| CoverKey::Track(track.key.clone())),
            destination: crate::route::Route::Album(album.key.clone()),
        }
    }

    /// A small library's genre.
    pub fn genre(lib: &Library) -> Genre {
        Genre {
            key: "pop".into(),
            name: "Pop".into(),
            tracks: lib.tracks.clone(),
            albums: lib.albums.clone(),
        }
    }

    /// A user playlist with the small library's tracks.
    pub fn user_playlist(lib: &Library) -> UserDataSnapshot {
        let mut data = UserDataSnapshot::default();
        data.playlists.push(UserPlaylist {
            id: 7,
            name: "Long drive".into(),
            track_keys: lib.tracks.iter().map(|track| track.key.clone()).collect(),
        });
        data
    }

    /// A harness that installs the kit and draws one screen in a content area of `size`.
    pub fn harness<T, F>(
        size: egui::Vec2,
        mut draw: F,
    ) -> egui_kittest::Harness<'static, Arc<Mutex<Vec<T>>>>
    where
        T: Send + 'static,
        F: FnMut(&mut egui::Ui) -> T + 'static,
    {
        let intents: Arc<Mutex<Vec<T>>> = Arc::new(Mutex::new(Vec::new()));
        egui_kittest::Harness::builder()
            .with_size(size)
            .with_max_steps(240)
            .with_context_setup(|ctx| {
                attic_kit::install(ctx);
                attic_kit::set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                move |ui, state| {
                    let fill = attic_kit::scheme(ui).surface;
                    ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
                    let found = draw(ui);
                    state.lock().expect("intent sink").push(found);
                },
                intents,
            )
    }

    /// Run a frame and return the intents it produced.
    pub fn intents<T: Send + Clone + 'static>(
        harness: &egui_kittest::Harness<'_, Arc<Mutex<Vec<T>>>>,
    ) -> Vec<T> {
        harness.state().lock().expect("intents").clone()
    }

    /// Click at a point, letting egui see a move, a press and a release in separate frames.
    pub fn click<S>(harness: &mut egui_kittest::Harness<'_, S>, at: Pos2) {
        harness.hover_at(at);
        harness.run();
        harness.drag_at(at);
        harness.run();
        harness.drop_at(at);
        harness.run();
    }

    /// Right click at a point.
    pub fn right_click<S>(harness: &mut egui_kittest::Harness<'_, S>, at: Pos2) {
        harness.hover_at(at);
        harness.run();
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
        harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }

    /// Drag a row from `from` to `to`, landing with a release.
    pub fn drag<S>(harness: &mut egui_kittest::Harness<'_, S>, from: Pos2, to: Pos2) {
        // Autoscroll can repaint forever while a drag is held, so step a bounded number of frames.
        harness.hover_at(from);
        harness.run_steps(2);
        harness.drag_at(from);
        harness.run_steps(2);
        harness.hover_at(Pos2::new(
            from.x + (to.x - from.x) * 0.25,
            from.y + (to.y - from.y) * 0.25,
        ));
        harness.run_steps(2);
        harness.hover_at(to);
        harness.run_steps(2);
        harness.drop_at(to);
        harness.run_steps(2);
    }

    /// Press a key and let the menu handle it.
    pub fn press<S>(harness: &mut egui_kittest::Harness<'_, S>, key: Key) {
        harness.key_press(key);
        harness.run();
    }

    /// A raw input with the given size, for geometry tests without a harness.
    pub fn input(size: egui::Vec2) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..RawInput::default()
        }
    }

    /// A harness that collects every intent a page returns, over any number of frames.
    pub fn sink<T, F>(
        size: egui::Vec2,
        mut draw: F,
    ) -> egui_kittest::Harness<'static, Arc<Mutex<Vec<T>>>>
    where
        T: Send + 'static,
        F: FnMut(&mut egui::Ui) -> Vec<T> + 'static,
    {
        let intents = Arc::new(Mutex::new(Vec::new()));
        egui_kittest::Harness::builder()
            .with_size(size)
            .with_max_steps(240)
            .with_context_setup(|ctx| {
                attic_kit::install(ctx);
                attic_kit::set_app_scheme(ctx, &Scheme::app(false));
            })
            .build_ui_state(
                move |ui, state| {
                    state.lock().expect("intent sink").extend(draw(ui));
                },
                intents,
            )
    }

    /// The intents collected so far by a [`sink`] harness.
    pub fn seen<T: Clone + Send + 'static>(
        harness: &egui_kittest::Harness<'_, Arc<Mutex<Vec<T>>>>,
    ) -> Vec<T> {
        harness.state().lock().expect("intents").clone()
    }

    /// Measure a header in a first frame, so a test can click the same rectangles a page drew.
    #[allow(clippy::too_many_arguments)]
    pub fn header_geometry(
        size: egui::Vec2,
        back: bool,
        header: CollectionHeader,
        controls: PlayControls,
        radio: bool,
        menu: bool,
    ) -> super::header::Geometry {
        let found = Arc::new(Mutex::new(None));
        let slot = found.clone();
        let mut harness = harness(size, move |ui| {
            let frame = super::Frame::new(ui.available_width(), back);
            let mut slot = slot.lock().expect("geometry slot");
            if slot.is_none() {
                *slot = Some(super::header::geometry(
                    ui, &frame, &header, &controls, radio, menu,
                ));
            }
        });
        harness.run();
        found.lock().expect("geometry").clone().expect("geometry")
    }

    /// Where a page's song rows sit in its columns, for a frame test's clicks.
    pub fn row_centers(count: usize, back: bool) -> Vec<Pos2> {
        let frame = super::Frame::new(1280.0, back);
        let top = if back && frame.two_panes {
            space::DETAIL_BAR
        } else {
            0.0
        } + frame.gap();
        (0..count)
            .map(|index| {
                let rect = super::song_rect(&frame, top, index, count);
                // The kit's trailing button sits after the text; click over the lead and title.
                Pos2::new(rect.min.x + 100.0, rect.center().y)
            })
            .collect()
    }

    /// Centre of the detail bar's Back button on an own screen.
    pub fn back_center() -> Pos2 {
        Pos2::new(super::Frame::new(1280.0, true).start + 20.0, 32.0)
    }

    /// Centre of the detail bar's trailing action button.
    pub fn bar_action_center() -> Pos2 {
        Pos2::new(1280.0 - 8.0 - 12.0 - 24.0, 32.0)
    }
}
