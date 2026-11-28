//! Builds the visible models from service snapshots, draws the frame and collects each screen's
//! intents. Only what is on screen this frame is built. No service is called from a screen.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use attic_audio::eq::EqualiserState;
use attic_core::backup::Interests;
use attic_core::models::Library;
use egui::{Id, Order, Rect, Ui, UiBuilder, Vec2};

use crate::model::collections::{
    AlbumModel, ArtistModel, FolderModel, GenreModel, LikedModel, PlaylistModel, PlaylistView,
};
use crate::model::home::HomeModel;
use crate::model::library::LibraryModel;
use crate::model::recap::RecapModel;
use crate::model::search::SearchModel;
use crate::model::settings::backup::{BackupDialog, BackupStatus, BackupUiState};
use crate::model::settings::equaliser::{EqualiserPageState, EqualiserSheetState};
use crate::model::settings::licences::{self, LicenceState, OpenSourceNotice};
use crate::model::settings::settings::SettingsState;
use crate::model::sheets::{
    AddSongsModel, LanguagePickerModel, PlaylistNameModel, ShareModel, TrackMenuInput,
    TrackMenuModel,
};
use crate::model::shell::{
    Destination, Overlays, ShellInputs, ShellModel, WindowState as AppWindowState,
};
use crate::route::{Dialog, PopupMenu, Route, Tab};
use crate::screens::{Covers, dialogs};
use crate::services::analysis::AnalysisSnapshot;
use crate::services::equaliser::UserPreset;
use crate::services::home::Feed;
use crate::services::library::{FolderState, ScanStatus};
use crate::services::lyrics::{BulkStatus, LyricsSnapshot};
use crate::services::player::PlayerState;
use crate::services::user_data::UserDataSnapshot;
use crate::shell::frame::{ShellSlots, ShellSnackbar};

use super::AtticApp;
use super::intents::{UiEvent, apply};
use super::keys::{KeyLayer, handle_input};
use super::state::UiState;

/// Everything the visible models read, copied once per frame.
struct Snapshots {
    library: Arc<Library>,
    user: Arc<UserDataSnapshot>,
    player: PlayerState,
    feed: Arc<Feed>,
    lyrics: LyricsSnapshot,
    analysis: AnalysisSnapshot,
    recap: Arc<crate::services::recap::RecapSnapshot>,
    genres: Option<Arc<Vec<attic_core::genres::Genre>>>,
    equaliser: EqualiserState,
    presets: Vec<UserPreset>,
    home: Option<PathBuf>,
    recent: Vec<String>,
    radio_seed: Option<String>,
    interests: Interests,
    folders: Vec<FolderState>,
    scan: ScanStatus,
    saved_lyrics: HashSet<String>,
    bulk_lyrics: BulkStatus,
    backup: BackupStatus,
    settings: crate::model::settings::settings::SettingsValues,
    mood_prompt_dismissed: bool,
}

impl Snapshots {
    fn new(app: &AtticApp) -> Self {
        let store = &app.services.store;
        let library = app.services.library.library();
        let mut player = app.services.player.state();
        // A screenshot run can ask for a song even where this machine has no audio device, so the
        // overlays have the whole queue to draw. Real playback still comes from the player service;
        // filling the snapshot also covers a stale player state after a song has finished.
        if let Some(index) = app.debug.play
            && let Some(track) = library
                .tracks
                .get(index.min(library.tracks.len().saturating_sub(1)))
        {
            let start = index.min(library.tracks.len() - 1);
            let same = player.current_key.as_deref() == Some(track.key.as_str());
            player.keys = library.tracks[start..]
                .iter()
                .map(|track| track.key.clone())
                .collect();
            player.current_index = Some(0);
            player.current_key = Some(track.key.clone());
            player.duration_ms = track.duration_ms;
            if !same {
                player.position_ms = 0;
            }
        }
        // The worker publishes its seed; asking it here would block a frame while it analyses a
        // song on the spot.
        let radio = app.services.radio.snapshot();
        let radio_seed = radio
            .seed
            .as_ref()
            .filter(|(context, _)| Some(context.as_str()) == player.context_name.as_deref())
            .map(|(_, key)| key.clone());
        Self {
            library,
            user: app.services.user_data.snapshot(),
            player,
            feed: app.services.home.snapshot(),
            lyrics: app.services.lyrics.snapshot(),
            analysis: app.services.analysis.snapshot(),
            recap: app.services.recap.snapshot(),
            genres: app.services.genres.genres(),
            equaliser: app.services.equaliser.state(),
            presets: app.services.equaliser.user_presets(),
            home: std::env::var_os("HOME").map(PathBuf::from),
            recent: app.services.user_data.recent_keys().unwrap_or_default(),
            radio_seed,
            interests: store.interests().unwrap_or_default(),
            folders: app.services.library.folders(),
            scan: app.services.library.scan_status(),
            saved_lyrics: store
                .lyrics_found_keys()
                .unwrap_or_default()
                .into_iter()
                .collect(),
            bulk_lyrics: app.services.lyrics.bulk_status(),
            backup: app.backup_status.clone(),
            settings: crate::model::settings::settings::SettingsValues {
                theme_mode: app.theme,
                autoplay: store.autoplay().unwrap_or(true),
                volume_levelling: store.volume_levelling().unwrap_or(true),
                transitions: store.transition_mode().unwrap_or_default(),
                crossfade_seconds: store.crossfade_seconds().unwrap_or(6),
            },
            mood_prompt_dismissed: store.mood_prompt_dismissed().unwrap_or(false),
        }
    }
}

/// One page's built model. The frame draws exactly one.
enum Page {
    Scanning(crate::model::shell::ScanProgress),
    Empty(crate::model::shell::EmptyLibrary),
    Home(HomeModel),
    Search(SearchModel),
    Library(LibraryModel),
    Album(AlbumModel),
    Artist(ArtistModel),
    Playlist(PlaylistModel),
    Folder(FolderModel),
    Liked(LikedModel),
    Genre(GenreModel),
    Mood(crate::model::moods::MoodModel),
    Interests(crate::model::moods::InterestsModel),
    Settings(SettingsState),
    Licences(Vec<OpenSourceNotice>),
    Licence(LicenceState),
    Equaliser(EqualiserPageState),
    Recap(RecapModel),
}

/// A collection drawn in Library's detail pane, or on its own screen.
enum Collection {
    Album(AlbumModel),
    Artist(ArtistModel),
    Playlist(PlaylistModel),
    Folder(FolderModel),
    Liked(LikedModel),
    Genre(GenreModel),
}

fn destination(route: &Route, _tab: Tab) -> Destination {
    match route {
        Route::Tab(Tab::Home) => Destination::Home,
        Route::Tab(Tab::Search) => Destination::Search,
        Route::Tab(Tab::Library) => Destination::Library,
        Route::Album(key) => Destination::Album(key.clone()),
        Route::Artist(key) => Destination::Artist(key.clone()),
        Route::Folder(key) => Destination::Folder(key.clone()),
        Route::Playlist(id) => Destination::Playlist(*id),
        Route::Genre(key) => Destination::Genre(key.clone()),
        Route::Mood(key) => Destination::Mood(key.clone()),
        Route::Interests => Destination::MoodsAndInterests,
        Route::Liked => Destination::Liked,
        Route::Settings | Route::Equaliser => Destination::Settings,
        Route::Wrapped => Destination::Recap,
        Route::Licences | Route::Licence(_) => Destination::Settings,
    }
}

fn build_page(route: &Route, tab: Tab, snaps: &Snapshots, views: &UiState) -> Page {
    let library = &*snaps.library;
    let player = &snaps.player;
    match route {
        Route::Tab(Tab::Home) | Route::Tab(Tab::Search) | Route::Tab(Tab::Library) => match tab {
            Tab::Home => Page::Home(crate::model::home::build_home(
                &crate::model::home::HomeInputs {
                    library,
                    feed: &snaps.feed,
                    user_data: &snaps.user,
                    player,
                    recap: &snaps.recap,
                    interests: &snaps.interests,
                    mood_prompt_dismissed: snaps.mood_prompt_dismissed,
                    filter: views.home_filter,
                    radio_seed_key: snaps.radio_seed.as_deref(),
                    now_ms: crate::services::home::now_millis(),
                    folders: &snaps.folders,
                    scan: &snaps.scan,
                },
            )),
            Tab::Search => Page::Search(crate::model::search::build(
                library,
                &snaps.feed,
                snaps.genres.as_deref().map(|genres| &genres[..]),
                player,
                &views.search.query,
            )),
            Tab::Library => Page::Library(crate::model::library::build(
                library,
                &snaps.user,
                player,
                &snaps.recent,
                &views.library_view,
                views.library_selection.as_deref(),
            )),
        },
        Route::Album(key) => {
            Page::Album(crate::model::collections::build_album(library, player, key))
        }
        Route::Artist(key) => Page::Artist(crate::model::collections::build_artist(
            library,
            &snaps.recent,
            player,
            key,
        )),
        Route::Folder(name) => Page::Folder(crate::model::collections::build_folder(
            library, player, name,
        )),
        Route::Playlist(id) => Page::Playlist(crate::model::collections::build_playlist(
            library,
            &snaps.user,
            player,
            views
                .playlist_views
                .get(id)
                .unwrap_or(&PlaylistView::default()),
            *id,
        )),
        Route::Liked => Page::Liked(crate::model::collections::build_liked(
            library,
            &snaps.user,
            player,
            views.liked_overflow,
        )),
        Route::Genre(key) => Page::Genre(crate::model::collections::build_genre(
            snaps.genres.as_deref().map(|genres| &genres[..]),
            player,
            key,
        )),
        Route::Mood(id) => Page::Mood(crate::model::moods::build(library, &snaps.feed, player, id)),
        Route::Interests => Page::Interests(crate::model::moods::build_interests(
            &snaps.interests,
            &views.interests_draft,
            snaps.genres.as_deref().map(|genres| &genres[..]),
            None,
        )),
        Route::Settings => Page::Settings(build_settings(snaps, views)),
        Route::Licences => Page::Licences(licences::build()),
        Route::Licence(id) => {
            let notices = licences::build();
            let notice = notices.iter().find(|notice| notice.id == *id).cloned();
            let paragraphs = notice
                .as_ref()
                .and_then(|notice| licences::load_notice(notice).ok());
            Page::Licence(licences::build_detail(id, paragraphs))
        }
        Route::Equaliser => Page::Equaliser(crate::model::settings::equaliser::build_page(
            &crate::model::settings::equaliser::PageInput {
                state: &snaps.equaliser,
                user_presets: &snaps.presets,
                library,
                dialog: views.eq_page_dialog.clone(),
            },
        )),
        Route::Wrapped => Page::Recap(build_recap(snaps, views)),
    }
}

fn build_collection(route: &Route, snaps: &Snapshots, views: &UiState) -> Option<Collection> {
    let library = &*snaps.library;
    let player = &snaps.player;
    Some(match route {
        Route::Album(key) => {
            Collection::Album(crate::model::collections::build_album(library, player, key))
        }
        Route::Artist(key) => Collection::Artist(crate::model::collections::build_artist(
            library,
            &snaps.recent,
            player,
            key,
        )),
        Route::Folder(name) => Collection::Folder(crate::model::collections::build_folder(
            library, player, name,
        )),
        Route::Playlist(id) => Collection::Playlist(crate::model::collections::build_playlist(
            library,
            &snaps.user,
            player,
            views
                .playlist_views
                .get(id)
                .unwrap_or(&PlaylistView::default()),
            *id,
        )),
        Route::Liked => Collection::Liked(crate::model::collections::build_liked(
            library,
            &snaps.user,
            player,
            views.liked_overflow,
        )),
        Route::Genre(key) => Collection::Genre(crate::model::collections::build_genre(
            snaps.genres.as_deref().map(|genres| &genres[..]),
            player,
            key,
        )),
        _ => return None,
    })
}

fn build_settings(snaps: &Snapshots, _views: &UiState) -> SettingsState {
    let eq_row = crate::model::settings::equaliser::build_settings_row(
        &crate::model::settings::equaliser::SettingsRowInput {
            state: &snaps.equaliser,
            user_presets: &snaps.presets,
            library: &snaps.library,
        },
    );
    crate::model::settings::settings::build(&crate::model::settings::settings::SettingsInput {
        values: &snaps.settings,
        folders: &snaps.folders,
        scan: &snaps.scan,
        library: &snaps.library,
        saved_lyrics: &snaps.saved_lyrics,
        bulk_lyrics: &snaps.bulk_lyrics,
        analysis: &snaps.analysis,
        equaliser: &eq_row,
        interests: &snaps.interests,
        backup: &snaps.backup,
        last_scan_at: snaps.scan.last_scan_at,
        home: snaps.home.as_deref(),
    })
}

fn build_recap(snaps: &Snapshots, views: &UiState) -> RecapModel {
    crate::model::recap::build_recap_page(
        &snaps.recap,
        &snaps.library,
        &snaps.player,
        views.recap_period,
        None,
    )
}

/// The overlays that are actually open, topmost last.
struct OverlaysBuilt {
    now: Option<crate::model::now_playing::NowPlayingModel>,
    queue: Option<crate::model::queue::QueueModel>,
    lyrics: Option<crate::model::lyrics::LyricsModel>,
    story: Option<crate::model::recap::StoryModel>,
}

fn build_overlays(
    router: &crate::route::Router,
    snaps: &Snapshots,
    views: &UiState,
    layout: Vec2,
) -> OverlaysBuilt {
    let now =
        router.has_overlay(crate::route::Overlay::NowPlaying) && snaps.player.current_key.is_some();
    let queue = router.has_overlay(crate::route::Overlay::Queue);
    let lyrics =
        router.has_overlay(crate::route::Overlay::Lyrics) && snaps.player.current_key.is_some();
    let story = router.has_overlay(crate::route::Overlay::Recap);
    let mut model = OverlaysBuilt {
        now: now.then(|| {
            crate::model::now_playing::build(
                &snaps.player,
                &snaps.library,
                &snaps.user,
                &snaps.lyrics,
                crate::model::now_playing::WindowLayout {
                    width: layout.x,
                    height: layout.y,
                },
                views.now_playing_panel,
            )
        }),
        queue: (queue || (now && !lyrics))
            .then(|| crate::model::queue::build(&snaps.player, &snaps.library, &snaps.user)),
        lyrics: lyrics
            .then(|| crate::model::lyrics::build(&snaps.player, &snaps.library, &snaps.lyrics)),
        story: None,
    };
    if story {
        let recap = build_recap(snaps, views);
        if let Some(data) = &recap.data {
            model.story = Some(crate::model::recap::build_story(
                data,
                &recap.cards,
                views.story_index,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_secs() as i64),
            ));
        }
    }
    model
}

enum DialogModel {
    PlaylistPicker(crate::model::sheets::PlaylistPickerModel),
    PlaylistName(PlaylistNameModel),
    DeletePlaylist(crate::model::sheets::DeletePlaylistModel),
    RemoveFolder(String),
    AddSongs(AddSongsModel),
    Language(LanguagePickerModel),
    Share(ShareModel),
    SleepTimer(crate::model::settings::sleep_timer::SleepTimerState),
    Equaliser(EqualiserSheetState),
    Backup(BackupUiState),
}

fn build_dialog(
    dialog: &Dialog,
    snaps: &Snapshots,
    views: &UiState,
    now_elapsed_ms: i64,
) -> Option<DialogModel> {
    let library = &*snaps.library;
    let player = &snaps.player;
    Some(match dialog {
        Dialog::NewPlaylist => {
            DialogModel::PlaylistName(crate::model::sheets::build_playlist_name(
                if views.pending_playlist_keys.is_empty() {
                    crate::model::sheets::PlaylistNameKind::New
                } else {
                    crate::model::sheets::PlaylistNameKind::NewInPicker
                },
                "",
                &views.dialog.name,
            ))
        }
        Dialog::RenamePlaylist { id: _, name } => {
            DialogModel::PlaylistName(crate::model::sheets::build_playlist_name(
                crate::model::sheets::PlaylistNameKind::Rename,
                name,
                &views.dialog.name,
            ))
        }
        Dialog::DeletePlaylist { name, .. } => {
            DialogModel::DeletePlaylist(crate::model::sheets::build_delete_playlist(name))
        }
        Dialog::RemoveFolder { path } => DialogModel::RemoveFolder(
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
        ),
        Dialog::AddToPlaylist { keys } | Dialog::PlaylistPicker { keys } => {
            DialogModel::PlaylistPicker(crate::model::sheets::build_playlist_picker(
                library,
                &snaps.user,
                keys,
                !views.pending_playlist_keys.is_empty(),
            ))
        }
        Dialog::AddSongs { id } => DialogModel::AddSongs(crate::model::sheets::build_add_songs(
            library,
            &snaps.user,
            *id,
            &views.dialog.query,
        )),
        Dialog::SleepTimer => DialogModel::SleepTimer(crate::model::settings::sleep_timer::build(
            &player.sleep,
            now_elapsed_ms,
        )),
        Dialog::Equaliser => {
            let key = player.current_key.as_deref()?;
            let track = library.track(key)?;
            let eq_state = &snaps.equaliser;
            let editor = crate::model::settings::equaliser::build_editor(
                &crate::model::settings::equaliser::EditorInput {
                    on: eq_state.on,
                    curve: eq_state
                        .resolve(Some(key), track.album_key.as_deref())
                        .curve,
                    user_presets: &snaps.presets,
                    dialog: views.eq_dialog.clone(),
                },
            );
            DialogModel::Equaliser(crate::model::settings::equaliser::build_sheet(
                &crate::model::settings::equaliser::SheetInput {
                    editor,
                    track,
                    library,
                    state: eq_state,
                },
            ))
        }
        // About is its own viewport, opened by its action; it has no in-shell dialog.
        Dialog::About => return None,
        Dialog::RestoreConfirm { summary } => DialogModel::Backup(BackupUiState {
            saving: false,
            restoring: false,
            confirm: Some(*summary),
            restored: None,
            problem: None,
            dialog: Some(BackupDialog::Confirm(*summary)),
        }),
        Dialog::BackupProgress => DialogModel::Backup(snaps.backup.ui()),
        Dialog::RestoreResult { report } => DialogModel::Backup(BackupUiState {
            saving: false,
            restoring: false,
            confirm: None,
            restored: Some(report.clone()),
            problem: None,
            dialog: Some(BackupDialog::Restored(report.clone())),
        }),
        Dialog::RestoreProblem(problem) => DialogModel::Backup(BackupUiState {
            saving: false,
            restoring: false,
            confirm: None,
            restored: None,
            problem: Some(*problem),
            dialog: Some(BackupDialog::Failed(*problem)),
        }),
        Dialog::Language { key, current } => {
            DialogModel::Language(crate::model::sheets::build_language_picker(
                current.as_deref(),
                library.track(key).map(|track| track.title.as_str()),
                crate::model::sheets::LanguageSource::of(snaps.user.language_source(key)),
            ))
        }
        Dialog::Share { key } => {
            let track = library.track(key)?;
            DialogModel::Share(crate::model::sheets::build_song_share(track))
        }
    })
}

/// The language a song resolves to, including the folder, album and lyrics guesses. The picker and
/// the song menu both use this, so an unlabelled song shows the same code in both places.
pub(crate) fn resolved_language(
    app: &AtticApp,
    track: &attic_core::models::Track,
    key: &str,
) -> Option<String> {
    let lyrics = app.services.store.lyrics(key).unwrap_or(None);
    let text = lyrics
        .as_ref()
        .and_then(|row| row.plain.as_deref().or(row.synced.as_deref()));
    app.services.user_data.resolved_language(
        track.folder.as_deref(),
        track.album.as_deref(),
        key,
        text,
        lyrics.as_ref().is_some_and(|row| row.instrumental),
    )
}

fn build_track_menu(app: &AtticApp, snaps: &Snapshots, key: &str) -> Option<TrackMenuModel> {
    let library = &*snaps.library;
    let track = library.track(key)?;
    let context = &app.views.song_menu_context;
    let language = resolved_language(app, track, key);
    let equaliser = crate::model::settings::equaliser::build_menu_state(
        &crate::model::settings::equaliser::MenuInput {
            state: &snaps.equaliser,
            user_presets: &snaps.presets,
            track,
            library,
        },
    );
    Some(crate::model::sheets::build_track_menu(
        track,
        library,
        &snaps.user,
        &snaps.player,
        &TrackMenuInput {
            playlist_id: context.playlist_id,
            from_queue: context.from_queue,
            from_now_playing: context.from_now_playing,
            language: language.as_deref(),
            equaliser: Some(equaliser),
            replacement: Default::default(),
            now_elapsed_ms: app.elapsed_ms(),
        },
    ))
}

/// Draw one frame into eframe's root ui.
pub fn ui(app: &mut AtticApp, ui: &mut egui::Ui) {
    app.covers.pump();
    let ctx = ui.ctx().clone();
    if std::mem::take(&mut app.views.pending_debug_menu)
        && matches!(
            app.router.menu,
            Some(PopupMenu::Track { .. })
                | Some(PopupMenu::NowPlaying)
                | Some(PopupMenu::QueueRow { .. })
        )
    {
        let anchor = attic_kit::MenuAnchor::AtPointer(ctx.viewport_rect().center());
        app.views.song_menu.anchor = anchor;
        attic_kit::open_menu(&ctx, crate::screens::song_menu::menu_id(), anchor);
    }
    let snaps = Snapshots::new(app);
    let viewport = ctx.viewport_rect();

    let layer = if app.router.dialog.is_some() {
        KeyLayer::Dialog
    } else if app.router.menu.is_some() {
        KeyLayer::Menu
    } else if !app.router.overlays.is_empty() {
        KeyLayer::Overlay
    } else {
        KeyLayer::Page
    };
    handle_input(
        &ctx,
        &mut app.actions,
        &app.menu_seen,
        app.text_field_focused,
        snaps.player.current_key.as_deref(),
        app.router.focused_row,
        layer,
    );

    let events = RefCell::new(Vec::<UiEvent>::new());
    let events_ref = &events;
    let mut window = crate::model::shell::build_window(
        app.services.store.onboarding_done().ok().flatten(),
        !snaps.user.liked_keys.is_empty()
            || app
                .services
                .store
                .listens()
                .is_ok_and(|rows| !rows.is_empty())
            || !snaps.user.playlists.is_empty(),
        &snaps.folders,
        &snaps.library,
        &snaps.scan,
    );
    use super::debug_launch::WindowDebug;
    match app.views.debug_window {
        Some(WindowDebug::FirstRun) => window = AppWindowState::FirstRun,
        Some(WindowDebug::Scanning) => {
            window =
                AppWindowState::Scanning(crate::model::shell::build_scan_progress(&snaps.scan));
        }
        Some(WindowDebug::Empty) => {
            window = AppWindowState::EmptyLibrary(crate::model::shell::build_empty_library(
                &snaps.folders,
                &snaps.library,
            ));
        }
        Some(WindowDebug::Drop) | None => {}
    }

    if matches!(window, AppWindowState::FirstRun) {
        let model = crate::model::settings::onboarding::build(
            &crate::model::settings::onboarding::OnboardingInput {
                step: app.views.onboarding_step,
                theme: app.theme,
                folders: &snaps.folders,
                scan: &snaps.scan,
                library: &snaps.library,
                analysis: &snaps.analysis,
                download_lyrics: app.views.onboarding_download_lyrics,
            },
        );
        let covers = &app.covers;
        egui::Area::new(Id::NULL.with("attic::first_run"))
            .order(Order::Foreground)
            .interactable(true)
            .fixed_pos(viewport.min)
            .default_size(viewport.size())
            .show(&ctx, move |ui| {
                ui.painter()
                    .rect_filled(viewport, 0.0, attic_kit::scheme(ui).surface);
                let mut child = ui.new_child(UiBuilder::new().max_rect(viewport));
                child.add_space(attic_kit::space::title_strip());
                let intents = crate::screens::first_run::show(&mut child, &model, covers);
                events_ref.borrow_mut().push(UiEvent::FirstRun(intents));
            });
    } else {
        let shell = build_shell(app, &snaps, viewport.size());
        let route = app.router.current().clone();
        if app.take_search_focus() {
            app.views.search.field_focused = true;
        }
        let page = match &window {
            AppWindowState::Scanning(progress) => Page::Scanning(progress.clone()),
            AppWindowState::EmptyLibrary(empty) => Page::Empty(empty.clone()),
            _ => build_page(&route, app.router.tab, &snaps, &app.views),
        };
        let detail = match &page {
            Page::Library(model) => model
                .selected_destination
                .clone()
                .and_then(|route| build_collection(&route, &snaps, &app.views)),
            _ => None,
        };
        let overlays = build_overlays(&app.router, &snaps, &app.views, viewport.size());
        // The share action reads the story that is on screen, not a fresh Year recap.
        app.recap_story = overlays.story.clone();
        let overlay_scrim = overlays.story.is_some();
        let dialog = app
            .router
            .dialog
            .as_ref()
            .and_then(|dialog| build_dialog(dialog, &snaps, &app.views, app.elapsed_ms()));
        let menu_key = match &app.router.menu {
            Some(PopupMenu::Track { key }) => Some(key.clone()),
            Some(PopupMenu::NowPlaying) => snaps.player.current_key.clone(),
            Some(PopupMenu::QueueRow { index }) => snaps.player.keys.get(*index).cloned(),
            _ => None,
        };
        let menu_model = menu_key
            .as_deref()
            .and_then(|key| build_track_menu(app, &snaps, key));
        // Split the state so the frame's slots can borrow disjoint fields at once.
        let views = &mut app.views;
        let search_state = &mut views.search;
        let library_state = &mut views.library;
        let playlist_states = &mut views.playlist_states;
        let liked_overflow = &mut views.liked_overflow;
        let interests_state = &mut views.interests;
        let settings_state = &mut views.settings;
        let licences_state = &mut views.licences;
        let eq_page_state = &mut views.equaliser_page;

        let now_playing_state = &mut views.now_playing;
        let queue_overlay_state = &mut views.queue_overlay;
        let queue_side_state = &mut views.queue_side;
        let lyrics_overlay_state = &mut views.lyrics_overlay;
        let lyrics_side_state = &mut views.lyrics_side;
        let song_menu_state = &mut views.song_menu;
        let dialog_state = &mut views.dialog;
        let eq_dialog_state = &mut views.equaliser_dialog;
        let story_state = &mut views.story;
        let covers = &app.covers;

        let slots = ShellSlots {
            page: Box::new(move |ui: &mut Ui| match page {
                Page::Scanning(model) => {
                    crate::screens::first_run::show_scanning(ui, &model);
                }
                Page::Empty(model) => {
                    let intents = crate::screens::first_run::show_empty(ui, &model);
                    events_ref.borrow_mut().push(UiEvent::Empty(intents));
                }
                Page::Home(model) => {
                    let intents = crate::screens::home::show(ui, &model, covers);
                    events_ref.borrow_mut().push(UiEvent::Home(intents));
                }
                Page::Search(model) => {
                    let intents = crate::screens::search::show(ui, &model, covers, search_state);
                    events_ref.borrow_mut().push(UiEvent::Search(intents));
                    events_ref
                        .borrow_mut()
                        .push(UiEvent::TextFieldFocus(search_state.field_focused));
                }
                Page::Library(model) => {
                    let detail_model = detail;
                    let intents =
                        crate::screens::library::show(ui, &model, covers, library_state, |ui| {
                            if let Some(detail) = detail_model {
                                draw_collection(
                                    ui,
                                    detail,
                                    covers,
                                    playlist_states,
                                    liked_overflow,
                                    events_ref,
                                    false,
                                );
                            }
                        });
                    events_ref.borrow_mut().push(UiEvent::Library(intents));
                }
                Page::Album(model) => {
                    let intents = crate::screens::collections::album(ui, &model, covers, true);
                    events_ref.borrow_mut().push(UiEvent::Album(intents));
                }
                Page::Artist(model) => {
                    let intents = crate::screens::collections::artist(ui, &model, covers, true);
                    events_ref.borrow_mut().push(UiEvent::Artist(intents));
                }
                Page::Playlist(model) => {
                    let state = playlist_states
                        .entry(model.playlist_id.unwrap_or_default())
                        .or_default();
                    let intents =
                        crate::screens::collections::playlist(ui, &model, covers, state, true);
                    events_ref.borrow_mut().push(UiEvent::Playlist(intents));
                }
                Page::Folder(model) => {
                    let intents = crate::screens::collections::folder(ui, &model, covers, true);
                    events_ref.borrow_mut().push(UiEvent::Folder(intents));
                }
                Page::Liked(model) => {
                    let intents = crate::screens::collections::favourites(ui, &model, covers, true);
                    events_ref.borrow_mut().push(UiEvent::Liked(intents));
                }
                Page::Genre(model) => {
                    let intents = crate::screens::collections::genre(ui, &model, covers, true);
                    events_ref.borrow_mut().push(UiEvent::Genre(intents));
                }
                Page::Mood(model) => {
                    let intents = crate::screens::moods::show(ui, &model, covers);
                    events_ref.borrow_mut().push(UiEvent::Mood(intents));
                }
                Page::Interests(model) => {
                    let intents =
                        crate::screens::moods::show_interests(ui, &model, interests_state);
                    events_ref.borrow_mut().push(UiEvent::Interests(intents));
                }
                Page::Settings(model) => {
                    let intents =
                        crate::screens::settings::page::show(ui, &model, covers, settings_state);
                    events_ref.borrow_mut().push(UiEvent::Settings(intents));
                }
                Page::Licences(models) => {
                    let intents = crate::screens::settings::licences::show(
                        ui,
                        &models,
                        covers,
                        licences_state,
                    );
                    events_ref.borrow_mut().push(UiEvent::Licence(intents));
                }
                Page::Licence(model) => {
                    let intents = crate::screens::settings::licences::show_detail(
                        ui,
                        &model,
                        covers,
                        licences_state,
                    );
                    events_ref.borrow_mut().push(UiEvent::Licence(intents));
                }
                Page::Equaliser(model) => {
                    let intents =
                        crate::screens::equaliser::show_page(ui, &model, covers, eq_page_state);
                    events_ref
                        .borrow_mut()
                        .push(UiEvent::Equaliser(intents, true));
                }
                Page::Recap(model) => {
                    let intents = crate::screens::recap::show(ui, &model, covers);
                    events_ref.borrow_mut().push(UiEvent::Recap(intents));
                }
            }),
            overlay: Box::new(move |ui: &mut Ui| {
                if overlays.story.is_none() {
                    let ground = Rect::from_min_max(
                        egui::pos2(
                            viewport.min.x,
                            viewport.min.y + attic_kit::space::title_strip(),
                        ),
                        viewport.max,
                    );
                    ui.painter()
                        .rect_filled(ground, 0.0, attic_kit::scheme(ui).surface);
                }
                if let Some(model) = overlays.now {
                    let queue = overlays.queue;
                    let lyrics = overlays.lyrics;
                    let intents = crate::screens::now_playing::show(
                        ui,
                        &model,
                        covers,
                        now_playing_state,
                        |ui| {
                            if model.side_by_side {
                                if let Some(queue) = queue {
                                    let intents = crate::screens::queue::show(
                                        ui,
                                        &queue,
                                        covers,
                                        queue_side_state,
                                    );
                                    events_ref.borrow_mut().push(UiEvent::Queue(intents));
                                } else if let Some(lyrics) = lyrics {
                                    let intents = crate::screens::lyrics::show(
                                        ui,
                                        &lyrics,
                                        covers,
                                        lyrics_side_state,
                                    );
                                    events_ref.borrow_mut().push(UiEvent::Lyrics(intents));
                                }
                            }
                        },
                    );
                    events_ref.borrow_mut().push(UiEvent::NowPlaying(intents));
                } else if let Some(model) = overlays.queue {
                    let intents =
                        crate::screens::queue::show(ui, &model, covers, queue_overlay_state);
                    events_ref.borrow_mut().push(UiEvent::Queue(intents));
                } else if let Some(model) = overlays.lyrics {
                    let intents =
                        crate::screens::lyrics::show(ui, &model, covers, lyrics_overlay_state);
                    events_ref.borrow_mut().push(UiEvent::Lyrics(intents));
                }
                if let Some(model) = overlays.story.as_ref() {
                    let intents = crate::screens::recap::show_story(ui, model, covers, story_state);
                    events_ref.borrow_mut().push(UiEvent::Story(intents));
                }
            }),
            dialog: Box::new(move |ui: &mut Ui| {
                if let Some(model) = dialog {
                    let intents = draw_dialog(ui, model, covers, dialog_state, eq_dialog_state);
                    events_ref.borrow_mut().push(intents);
                }
            }),
            menu: Box::new(move |ui: &mut Ui| {
                if let Some(model) = menu_model {
                    let intents =
                        crate::screens::song_menu::show(ui, &model, covers, song_menu_state);
                    events_ref.borrow_mut().push(UiEvent::SongMenu(intents));
                }
            }),
            snackbar: app.router.snackbars.first().and_then(|snack| {
                if snack.expired(std::time::Instant::now()) {
                    None
                } else {
                    Some(ShellSnackbar {
                        text: &snack.message,
                        action: snack.action_label.as_deref(),
                    })
                }
            }),
            overlay_scrim,
            overlay_open: !app.router.overlays.is_empty(),
            dialog_open: app.router.dialog.is_some(),
        };

        let shell_intents = crate::shell::frame::show(ui, &shell, covers, slots);
        events_ref.borrow_mut().push(UiEvent::Shell(shell_intents));
    }

    if let Some(drop) = app.views.drop.as_ref() {
        egui::Area::new(Id::NULL.with("attic::drop"))
            .order(Order::Foreground)
            .interactable(false)
            .fixed_pos(viewport.min)
            .default_size(viewport.size())
            .show(&ctx, |ui| {
                let mut child = ui.new_child(UiBuilder::new().max_rect(viewport));
                crate::screens::first_run::show_drop(&mut child, drop);
            });
    }

    app.router.expire_snackbars(std::time::Instant::now());
    apply(app, events.into_inner());
}

fn build_shell(app: &AtticApp, snaps: &Snapshots, _size: Vec2) -> ShellModel {
    let route = app.router.current();
    let overlays = Overlays {
        now_playing: app.router.has_overlay(crate::route::Overlay::NowPlaying),
        queue: app.router.has_overlay(crate::route::Overlay::Queue),
        lyrics: app.router.has_overlay(crate::route::Overlay::Lyrics),
    };
    crate::model::shell::build_shell(&ShellInputs {
        destination: destination(route, app.router.tab),
        player: &snaps.player,
        library: &snaps.library,
        user_data: &snaps.user,
        analysis: &snaps.analysis,
        scan: Some(&snaps.scan),
        overlays,
        volume: snaps.player.volume,
        muted: app.volume_before_mute.is_some(),
    })
}

fn draw_collection(
    ui: &mut Ui,
    model: Collection,
    covers: &dyn Covers,
    playlist_states: &mut HashMap<i64, crate::screens::collections::PlaylistViewState>,
    liked_overflow: &mut bool,
    events_ref: &RefCell<Vec<UiEvent>>,
    back: bool,
) {
    match model {
        Collection::Album(model) => {
            let intents = crate::screens::collections::album(ui, &model, covers, back);
            events_ref.borrow_mut().push(UiEvent::Album(intents));
        }
        Collection::Artist(model) => {
            let intents = crate::screens::collections::artist(ui, &model, covers, back);
            events_ref.borrow_mut().push(UiEvent::Artist(intents));
        }
        Collection::Playlist(model) => {
            let state = playlist_states
                .entry(model.playlist_id.unwrap_or_default())
                .or_default();
            let intents = crate::screens::collections::playlist(ui, &model, covers, state, back);
            events_ref.borrow_mut().push(UiEvent::Playlist(intents));
        }
        Collection::Folder(model) => {
            let intents = crate::screens::collections::folder(ui, &model, covers, back);
            events_ref.borrow_mut().push(UiEvent::Folder(intents));
        }
        Collection::Liked(model) => {
            let mut model = model;
            model.overflow_open = *liked_overflow;
            let intents = crate::screens::collections::favourites(ui, &model, covers, back);
            events_ref.borrow_mut().push(UiEvent::Liked(intents));
        }
        Collection::Genre(model) => {
            let intents = crate::screens::collections::genre(ui, &model, covers, back);
            events_ref.borrow_mut().push(UiEvent::Genre(intents));
        }
    }
}

/// Test-only view of the models a frame builds, so headless walks can assert what is on screen.
#[cfg(test)]
pub(crate) fn test_page_song_count(app: &AtticApp) -> Option<usize> {
    let snaps = Snapshots::new(app);
    match build_page(app.router.current(), app.router.tab, &snaps, &app.views) {
        Page::Album(model) => Some(model.songs.len()),
        Page::Artist(model) => Some(model.songs.len()),
        Page::Folder(model) => Some(model.songs.len()),
        Page::Genre(model) => Some(model.songs.len()),
        _ => None,
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_overlay_snapshot(app: &AtticApp) -> (Option<String>, usize) {
    let snaps = Snapshots::new(app);
    let overlays = build_overlays(
        &app.router,
        &snaps,
        &app.views,
        app.ctx.viewport_rect().size(),
    );
    let title = overlays
        .now
        .and_then(|model| model.track)
        .map(|track| track.title);
    let up_next = overlays.queue.map_or(0, |model| model.up_next.len());
    (title, up_next)
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_popup_models(app: &AtticApp) -> (bool, bool) {
    let snaps = Snapshots::new(app);
    let key = match &app.router.menu {
        Some(PopupMenu::Track { key }) => Some(key.clone()),
        Some(PopupMenu::NowPlaying) => snaps.player.current_key.clone(),
        Some(PopupMenu::QueueRow { index }) => snaps.player.keys.get(*index).cloned(),
        _ => None,
    };
    let menu = key
        .as_deref()
        .is_some_and(|key| build_track_menu(app, &snaps, key).is_some());
    let dialog =
        app.router.dialog.as_ref().is_some_and(|dialog| {
            build_dialog(dialog, &snaps, &app.views, app.elapsed_ms()).is_some()
        });
    (menu, dialog)
}

#[cfg(test)]
pub(crate) fn test_radio_seed(app: &AtticApp) -> Option<String> {
    Snapshots::new(app).radio_seed
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_track_menu(
    app: &AtticApp,
    key: &str,
) -> Option<crate::model::sheets::TrackMenuModel> {
    let snaps = Snapshots::new(app);
    build_track_menu(app, &snaps, key)
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_language_dialog(
    app: &AtticApp,
    key: &str,
    current: Option<&str>,
) -> Option<crate::model::sheets::LanguagePickerModel> {
    let snaps = Snapshots::new(app);
    let dialog = Dialog::Language {
        key: key.to_owned(),
        current: current.map(str::to_owned),
    };
    match build_dialog(&dialog, &snaps, &app.views, app.elapsed_ms())? {
        DialogModel::Language(model) => Some(model),
        _ => None,
    }
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_rescan_summary(app: &AtticApp) -> String {
    let snaps = Snapshots::new(app);
    build_settings(&snaps, &app.views).rescan.summary
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_backup_rows(app: &AtticApp) -> crate::model::settings::settings::BackupRows {
    let snaps = Snapshots::new(app);
    build_settings(&snaps, &app.views).backup
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn test_backup_dialog(app: &AtticApp) -> Option<BackupUiState> {
    let snaps = Snapshots::new(app);
    let dialog = build_dialog(
        app.router.dialog.as_ref()?,
        &snaps,
        &app.views,
        app.elapsed_ms(),
    )?;
    match dialog {
        DialogModel::Backup(state) => Some(state),
        _ => None,
    }
}

fn draw_dialog(
    ui: &mut Ui,
    model: DialogModel,
    covers: &dyn Covers,
    state: &mut crate::screens::dialogs::DialogViewState,
    eq_state: &mut crate::screens::equaliser::EqualiserViewState,
) -> UiEvent {
    match model {
        DialogModel::PlaylistPicker(model) => {
            UiEvent::PlaylistPicker(dialogs::add_to_playlist(ui, &model, covers))
        }
        DialogModel::PlaylistName(model) => {
            UiEvent::PlaylistName(dialogs::playlist_name(ui, &model, covers, state))
        }
        DialogModel::DeletePlaylist(model) => {
            UiEvent::DeleteFolder(dialogs::delete_playlist(ui, &model, covers))
        }
        DialogModel::RemoveFolder(name) => UiEvent::DeleteFolder(dialogs::remove_folder(ui, &name)),
        DialogModel::AddSongs(model) => {
            UiEvent::AddSongs(dialogs::add_songs(ui, &model, covers, state))
        }
        DialogModel::Language(model) => {
            UiEvent::Language(dialogs::song_language(ui, &model, covers))
        }
        DialogModel::Share(model) => UiEvent::Share(dialogs::share(ui, &model, covers)),
        DialogModel::SleepTimer(model) => {
            UiEvent::SleepTimer(dialogs::sleep_timer(ui, &model, covers))
        }
        DialogModel::Equaliser(model) => UiEvent::Equaliser(
            crate::screens::equaliser::show_dialog(ui, &model, covers, eq_state),
            false,
        ),
        DialogModel::Backup(model) => UiEvent::Backup(dialogs::backup(ui, &model, covers)),
    }
}
