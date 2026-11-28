//! One mapping from each screen's intents to the app actions or router calls behind them.
//!
//! Screens return plain values. [`apply`] runs after the frame, when the app's services and state
//! can be changed freely, so nothing is dropped and no screen reaches into a service itself.

use std::path::PathBuf;

use attic_audio::eq::{EqBands, EqCurve, EqTarget, preset_by_id};
use attic_kit::MenuAnchor;
use attic_radio::mood_mixes::Mood;

use crate::model::library::LibraryFilter;
use crate::model::recap::build_recap_page;
use crate::model::settings::equaliser::EqPresetDialog;
use crate::model::sheets::{MenuReplacement, ShareAction};
use crate::route::{Dialog, Overlay, PopupMenu, Route, Tab};
use crate::screens::dialogs::{
    AddSongsIntent, AddToPlaylistIntent, BackupIntent, DeletePlaylistIntent, LanguageIntent,
    PlaylistNameIntent, ShareIntent, SleepTimerIntent,
};
use crate::screens::equaliser::EqualiserIntent;
use crate::screens::first_run::{EmptyIntent, FirstRunIntent};
use crate::screens::lyrics::LyricsIntent;
use crate::screens::moods::{InterestsIntent, MoodIntent};
use crate::screens::queue::QueueIntent;
use crate::screens::settings::page::SettingsIntent;
use crate::screens::song_menu::SongMenuIntent;
use crate::services::player::RadioSeed;

use super::AtticApp;
use super::actions::{AppAction, PRIVACY_SETTINGS_URL};
use super::state::SongMenuContext;

/// What a frame asked for. Each variant holds one screen's intents, so the mapping stays beside the
/// screen that produced it.
pub(crate) enum UiEvent {
    Shell(Vec<crate::shell::frame::ShellIntent>),
    Home(Vec<crate::screens::home::Intent>),
    Search(Vec<crate::screens::search::SearchIntent>),
    Library(Vec<crate::screens::library::LibraryIntent>),
    Album(Vec<crate::screens::collections::AlbumIntent>),
    Artist(Vec<crate::screens::collections::ArtistIntent>),
    Playlist(Vec<crate::screens::collections::PlaylistIntent>),
    Folder(Vec<crate::screens::collections::FolderIntent>),
    Liked(Vec<crate::screens::collections::LikedIntent>),
    Genre(Vec<crate::screens::collections::GenreIntent>),
    NowPlaying(Vec<crate::screens::now_playing::Intent>),
    Queue(Vec<QueueIntent>),
    Lyrics(Vec<LyricsIntent>),
    Mood(Vec<MoodIntent>),
    Interests(Vec<InterestsIntent>),
    FirstRun(Vec<FirstRunIntent>),
    Empty(Vec<EmptyIntent>),
    SongMenu(Vec<SongMenuIntent>),
    PlaylistPicker(Vec<AddToPlaylistIntent>),
    PlaylistName(Vec<PlaylistNameIntent>),
    DeleteFolder(Vec<DeletePlaylistIntent>),
    AddSongs(Vec<AddSongsIntent>),
    Language(Vec<LanguageIntent>),
    Share(Vec<ShareIntent>),
    SleepTimer(Vec<SleepTimerIntent>),
    Backup(Vec<BackupIntent>),
    Equaliser(Vec<EqualiserIntent>, bool),
    Settings(Vec<SettingsIntent>),
    Licence(Vec<crate::screens::settings::licences::LicenceIntent>),
    Recap(Vec<crate::screens::recap::RecapIntent>),
    Story(Vec<crate::screens::recap::StoryIntent>),
    /// The search field owns the keyboard, so Space and Escape stay with it.
    TextFieldFocus(bool),
}

/// Run every intent a frame produced.
pub(crate) fn apply(app: &mut AtticApp, events: Vec<UiEvent>) {
    for event in events {
        match event {
            UiEvent::Shell(list) => shell(app, list),
            UiEvent::Home(list) => home(app, list),
            UiEvent::Search(list) => search(app, list),
            UiEvent::Library(list) => library(app, list),
            UiEvent::Album(list) => album(app, list),
            UiEvent::Artist(list) => artist(app, list),
            UiEvent::Playlist(list) => playlist(app, list),
            UiEvent::Folder(list) => folder(app, list),
            UiEvent::Liked(list) => liked(app, list),
            UiEvent::Genre(list) => genre(app, list),
            UiEvent::NowPlaying(list) => now_playing(app, list),
            UiEvent::Queue(list) => queue(app, list),
            UiEvent::Lyrics(list) => lyrics(app, list),
            UiEvent::Mood(list) => mood(app, list),
            UiEvent::Interests(list) => interests(app, list),
            UiEvent::FirstRun(list) => first_run(app, list),
            UiEvent::Empty(list) => empty(app, list),
            UiEvent::SongMenu(list) => song_menu(app, list),
            UiEvent::PlaylistPicker(list) => playlist_picker(app, list),
            UiEvent::PlaylistName(list) => playlist_name(app, list),
            UiEvent::DeleteFolder(list) => delete_folder(app, list),
            UiEvent::AddSongs(list) => add_songs(app, list),
            UiEvent::Language(list) => language(app, list),
            UiEvent::Share(list) => share(app, list),
            UiEvent::SleepTimer(list) => sleep_timer(app, list),
            UiEvent::Backup(list) => backup(app, list),
            UiEvent::Equaliser(list, page) => equaliser(app, list, page),
            UiEvent::Settings(list) => settings(app, list),
            UiEvent::Licence(list) => licence(app, list),
            UiEvent::Recap(list) => recap(app, list),
            UiEvent::Story(list) => story(app, list),
            UiEvent::TextFieldFocus(focused) => {
                act(app, AppAction::TextFieldFocus(focused));
            }
        }
    }
}

fn act(app: &mut AtticApp, action: AppAction) {
    app.actions.push(action);
}

fn play(app: &mut AtticApp, keys: Vec<String>, index: usize, context: Option<String>) {
    if !keys.is_empty() {
        act(
            app,
            AppAction::Play {
                keys,
                start_index: index,
                context,
            },
        );
    }
}

fn play_shuffled(app: &mut AtticApp, keys: Vec<String>, context: Option<String>) {
    if !keys.is_empty() {
        act(app, AppAction::PlayShuffled { keys, context });
    }
}

/// A collection's Play button plays it from the start, unless it is already playing.
fn toggle_collection(app: &mut AtticApp, keys: Vec<String>, context: String) {
    let state = app.services.player.state();
    let in_collection = state
        .current_key
        .as_deref()
        .is_some_and(|key| keys.iter().any(|other| other == key));
    if in_collection && state.playing {
        act(app, AppAction::TogglePlayPause);
    } else {
        play(app, keys, 0, Some(context));
    }
}

fn start_radio(app: &mut AtticApp, seed: RadioSeed) {
    act(app, AppAction::StartRadio { seed });
}

/// Android's `playMood`: tell radio which mix is starting so autoplay carries on in that mood.
fn start_mood_mix(app: &mut AtticApp, keys: &[String], context: &str) {
    if keys.is_empty() {
        return;
    }
    for mood in Mood::ALL {
        let name = crate::model::moods::mood_name(mood);
        if context == crate::model::moods::mood_context_name(&name) {
            app.services
                .radio
                .playing_mood_mix(context.to_owned(), mood, keys.to_vec());
            return;
        }
    }
}

/// Android's `isThisContext`: smart shuffle carries the song playing on when this collection is
/// already the one playing, including a pick radio added to it.
pub(super) fn smart_shuffle_keep_current(app: &AtticApp, keys: &[String], context: &str) -> bool {
    let player = app.services.player.state();
    player.context_name.as_deref() == Some(context)
        && player.current_key.as_deref().is_some_and(|key| {
            keys.iter().any(|candidate| candidate == key)
                || player.smart_picks.iter().any(|pick| pick == key)
        })
}

fn song_seed(app: &AtticApp, key: &str, context: Option<&str>) -> RadioSeed {
    let library = app.services.library.library();
    // Home reports a song's radio context as `Radio · <title>`. The radio service builds the same
    // string from the seed's name, so passing the reported name here keeps the two in step.
    let prefix = attic_core::strings::CONTEXT_RADIO
        .strip_suffix("%1$s")
        .unwrap_or("Radio · ");
    let name = context
        .map(|name| name.strip_prefix(prefix).unwrap_or(name).to_owned())
        .or_else(|| library.track(key).map(|track| track.title.clone()))
        .unwrap_or_else(|| key.to_owned());
    RadioSeed::Song {
        key: key.to_owned(),
        name,
    }
}

/// The song's language as the menu shows it, including any guess from the library.
fn language_for_key(app: &AtticApp, key: &str) -> Option<String> {
    let track = app.services.library.library().track(key)?.clone();
    super::draw::resolved_language(app, &track, key)
}

fn open_menu_at(
    app: &mut AtticApp,
    key: String,
    at: MenuAnchor,
    playlist_id: Option<i64>,
    from_queue: bool,
    from_now_playing: bool,
    replacement: MenuReplacement,
) {
    app.views.song_menu.anchor = at;
    app.views.song_menu_context = SongMenuContext {
        key,
        playlist_id,
        from_queue,
        from_now_playing,
    };
    match replacement {
        MenuReplacement::Menu => attic_kit::open_menu(
            &app.ctx,
            crate::screens::song_menu::menu_id(),
            app.views.song_menu.anchor,
        ),
        MenuReplacement::PlaylistPicker => {
            open_playlist_picker(app, vec![app.views.song_menu_context.key.clone()])
        }
        MenuReplacement::LanguagePicker => {
            let key = app.views.song_menu_context.key.clone();
            let current = language_for_key(app, &key);
            app.router.open_dialog(Dialog::Language { key, current });
        }
        MenuReplacement::SleepTimer => app.router.open_dialog(Dialog::SleepTimer),
        MenuReplacement::Equaliser => app.router.open_dialog(Dialog::Equaliser),
    }
    app.router.menu = Some(PopupMenu::Track {
        key: app.views.song_menu_context.key.clone(),
    });
}

fn open_playlist_picker(app: &mut AtticApp, keys: Vec<String>) {
    app.views.pending_playlist_keys = keys.clone();
    app.router.open_dialog(Dialog::PlaylistPicker { keys });
}

fn pending_snackbar(app: &mut AtticApp, message: impl Into<String>, action: AppAction) {
    app.router
        .snackbar_with_action(message, attic_core::strings::UNDO);
    app.pending_snackbar_action = Some(action);
}

fn toggle_eq_target(app: &AtticApp, dialog: bool) -> EqTarget {
    let key = app.services.player.state().current_key.unwrap_or_default();
    if !dialog {
        return EqTarget::Default;
    }
    let library = app.services.library.library();
    let album = library
        .track(&key)
        .and_then(|track| track.album_key.clone());
    let eq = app.services.equaliser.state();
    if eq.songs.contains_key(&key) {
        EqTarget::Song(key)
    } else if album
        .as_deref()
        .is_some_and(|album| eq.albums.contains_key(album))
    {
        EqTarget::Album(album.unwrap_or_default())
    } else {
        EqTarget::Default
    }
}

fn shell(app: &mut AtticApp, events: Vec<crate::shell::frame::ShellIntent>) {
    use crate::shell::frame::ShellIntent;
    for intent in events {
        match intent {
            ShellIntent::SelectTab { index } => {
                if let Some(tab) = Tab::ALL.get(index) {
                    act(app, AppAction::SelectTab(*tab));
                }
            }
            ShellIntent::Back => act(app, AppAction::Back),
            ShellIntent::OpenSettings => act(app, AppAction::Navigate(Route::Settings)),
            ShellIntent::OpenNowPlaying => act(app, AppAction::ToggleOverlay(Overlay::NowPlaying)),
            ShellIntent::OpenQueue => act(app, AppAction::ToggleOverlay(Overlay::Queue)),
            ShellIntent::OpenLyrics => act(app, AppAction::ToggleOverlay(Overlay::Lyrics)),
            ShellIntent::PlayPause => act(app, AppAction::TogglePlayPause),
            ShellIntent::Next => act(app, AppAction::Next),
            ShellIntent::Previous => act(app, AppAction::Previous),
            ShellIntent::Seek(position) => act(
                app,
                AppAction::SeekTo {
                    position_ms: position,
                },
            ),
            ShellIntent::Like => {
                if let Some(key) = app.services.player.state().current_key {
                    act(app, AppAction::ToggleLike { key });
                }
            }
            ShellIntent::Volume(level) => act(app, AppAction::SetVolume { volume: level }),
            ShellIntent::ToggleMute => act(app, AppAction::ToggleMute),
            // The frame reads Escape for dialogs and overlays; the key layer keeps it for menus
            // and pages so one press closes only the topmost layer.
            // The frame does not know a menu is open; the key layer closes that first.
            ShellIntent::CloseOverlay => {
                if app.router.menu.is_none() {
                    act(app, AppAction::CloseTopmost);
                }
            }
            ShellIntent::DismissDialog => {
                if app.router.menu.is_none() {
                    act(app, AppAction::CloseDialog);
                }
            }
            ShellIntent::SnackbarAction => {
                if let Some(action) = app.pending_snackbar_action.take() {
                    app.dispatch(action);
                }
            }
            ShellIntent::AnalysisPause => act(app, AppAction::AnalysisPause),
            ShellIntent::AnalysisResume => act(app, AppAction::AnalysisResume),
            ShellIntent::AnalyseOnBattery => act(app, AppAction::AnalysisNowOnBattery),
            ShellIntent::OpenAppMenu { rect } => app.app_menu_rect = Some(rect),
        }
    }
}

fn home(app: &mut AtticApp, events: Vec<crate::screens::home::Intent>) {
    use crate::screens::home::Intent;
    for intent in events {
        match intent {
            Intent::Play {
                keys,
                index,
                context,
            } => {
                start_mood_mix(app, &keys, &context);
                play(app, keys, index, Some(context));
            }
            Intent::OpenAlbum { key } => act(app, AppAction::Navigate(Route::Album(key))),
            Intent::OpenArtist { key } => act(app, AppAction::Navigate(Route::Artist(key))),
            Intent::OpenPlaylist { key } => act(app, AppAction::Navigate(Route::Folder(key))),
            Intent::OpenFolder { path } => {
                act(app, AppAction::RevealInFolder(path));
            }
            Intent::OpenFavourites => act(app, AppAction::Navigate(Route::Liked)),
            Intent::OpenMood { name } => act(app, AppAction::Navigate(Route::Mood(name))),
            Intent::OpenGenre { name } => act(app, AppAction::Navigate(Route::Genre(name))),
            Intent::OpenRecap => act(app, AppAction::OpenOverlay(Overlay::Recap)),
            Intent::OpenSettings => act(app, AppAction::Navigate(Route::Settings)),
            Intent::StartMix { key, context } => {
                start_radio(app, song_seed(app, &key, Some(&context)));
            }
            Intent::DismissMoodPrompt => {
                if let Err(error) = app.services.store.dismiss_mood_prompt() {
                    log::warn!("cannot dismiss the mood prompt: {error}");
                }
            }
            Intent::OpenInterests => act(app, AppAction::Navigate(Route::Interests)),
            Intent::ShowMenu { key, title: _, at } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(at),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            Intent::SetFilter(filter) => app.views.home_filter = filter,
            Intent::AddFolder => act(app, AppAction::AddMusicFolder),
            Intent::Rescan => act(app, AppAction::RescanLibrary),
            Intent::Retry { folder } => {
                if let Some(path) = folder {
                    match app.services.library.add_folder(&path) {
                        Ok(()) => act(app, AppAction::RescanLibrary),
                        Err(error) => log::warn!("cannot add the folder again: {error}"),
                    }
                } else {
                    act(app, AppAction::RescanLibrary);
                }
            }
            Intent::OpenLibrarySettings => {
                app.views.settings.scroll_to = None;
                act(app, AppAction::Navigate(Route::Settings));
            }
            Intent::OpenPrivacySettings => {
                // The pane only exists on macOS; other systems get the generic explanation and no link.
                if cfg!(target_os = "macos") {
                    act(app, AppAction::OpenUrl(PRIVACY_SETTINGS_URL.to_owned()));
                }
            }
            Intent::DismissFolderProblem { key } => {
                app.ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::NULL.with("home/dismissed_folder_problem"), key);
                });
            }
        }
    }
}

fn search(app: &mut AtticApp, events: Vec<crate::screens::search::SearchIntent>) {
    use crate::screens::search::SearchIntent;
    for intent in events {
        match intent {
            SearchIntent::QueryChanged(query) => app.views.search.query = query,
            SearchIntent::Submitted => {}
            SearchIntent::Cleared => app.views.search.query.clear(),
            SearchIntent::PlaySong {
                key,
                index,
                context,
            } => {
                play(app, vec![key], index, Some(context));
            }
            SearchIntent::SongMenu {
                key,
                index: _,
                title: _,
                at,
            } => {
                let anchor = at.map_or_else(
                    || MenuAnchor::AtPointer(egui::Pos2::ZERO),
                    MenuAnchor::AtPointer,
                );
                open_menu_at(app, key, anchor, None, false, false, MenuReplacement::Menu);
            }
            SearchIntent::OpenAlbum(key) => act(app, AppAction::Navigate(Route::Album(key))),
            SearchIntent::OpenArtist(key) => act(app, AppAction::Navigate(Route::Artist(key))),
            SearchIntent::OpenFolder(key) => act(app, AppAction::Navigate(Route::Folder(key))),
            SearchIntent::OpenPlaylist(id) => act(app, AppAction::Navigate(Route::Playlist(id))),
            SearchIntent::OpenGenre(key) => act(app, AppAction::Navigate(Route::Genre(key))),
            SearchIntent::OpenMood(key) => act(app, AppAction::Navigate(Route::Mood(key))),
            SearchIntent::OpenRoute(route) => act(app, AppAction::Navigate(route)),
            SearchIntent::OpenSettings => act(app, AppAction::Navigate(Route::Settings)),
        }
    }
}

fn library(app: &mut AtticApp, events: Vec<crate::screens::library::LibraryIntent>) {
    use crate::screens::library::LibraryIntent;
    for intent in events {
        match intent {
            LibraryIntent::Tab(tab) => act(app, AppAction::SelectTab(tab)),
            LibraryIntent::OpenSettings => act(app, AppAction::Navigate(Route::Settings)),
            LibraryIntent::Filter(filter) => {
                app.views.library_view.filter = filter;
                app.views.library_selection = None;
                if filter == Some(LibraryFilter::Songs) {
                    app.views.library_view.grid = false;
                }
            }
            LibraryIntent::CycleSort => {
                app.views.library_view.sort = app.views.library_view.sort.next();
            }
            LibraryIntent::SetSort(sort) => app.views.library_view.sort = sort,
            LibraryIntent::ToggleGrid => app.views.library_view.grid = !app.views.library_view.grid,
            LibraryIntent::Select(id) => app.views.library_selection = Some(id),
            LibraryIntent::Open(route) => act(app, AppAction::Navigate(route)),
            LibraryIntent::Play {
                keys,
                index,
                context,
            } => {
                play(app, keys, index, Some(context.to_owned()));
            }
            LibraryIntent::ShuffleAll { keys, context } => {
                play_shuffled(app, keys, Some(context.to_owned()));
            }
            LibraryIntent::NewPlaylist => {
                app.views.pending_playlist_keys.clear();
                app.views.dialog.name.clear();
                app.router.open_dialog(Dialog::NewPlaylist);
            }
            LibraryIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
        }
    }
}

fn album(app: &mut AtticApp, events: Vec<crate::screens::collections::AlbumIntent>) {
    use crate::screens::collections::AlbumIntent;
    for intent in events {
        match intent {
            AlbumIntent::Back => act(app, AppAction::Back),
            AlbumIntent::Play | AlbumIntent::Shuffle => {
                let model = crate::model::collections::build_album(
                    &app.services.library.library(),
                    &app.services.player.state(),
                    &route_key(app, "album"),
                );
                let keys = keys_of(&model.songs);
                let context = model.header.title.clone();
                if matches!(intent, AlbumIntent::Shuffle) {
                    play_shuffled(app, keys, Some(context));
                } else {
                    toggle_collection(app, keys, context);
                }
            }
            AlbumIntent::AddToPlaylist => {
                let model = crate::model::collections::build_album(
                    &app.services.library.library(),
                    &app.services.player.state(),
                    &route_key(app, "album"),
                );
                open_playlist_picker(app, keys_of(&model.songs));
            }
            AlbumIntent::PlayRow {
                keys,
                index,
                context,
            } => {
                play(app, keys, index, Some(context));
            }
            AlbumIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            AlbumIntent::OpenArtist(key) => act(app, AppAction::Navigate(Route::Artist(key))),
        }
    }
}

fn artist(app: &mut AtticApp, events: Vec<crate::screens::collections::ArtistIntent>) {
    use crate::screens::collections::ArtistIntent;
    for intent in events {
        match intent {
            ArtistIntent::Back => act(app, AppAction::Back),
            ArtistIntent::Play | ArtistIntent::Shuffle => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_artist(
                    &library,
                    &recent_keys(app),
                    &app.services.player.state(),
                    &route_key(app, "artist"),
                );
                let keys = keys_of(&model.songs);
                let context = model.header.title.clone();
                if matches!(intent, ArtistIntent::Shuffle) {
                    play_shuffled(app, keys, Some(context));
                } else {
                    toggle_collection(app, keys, context);
                }
            }
            ArtistIntent::AddToPlaylist => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_artist(
                    &library,
                    &recent_keys(app),
                    &app.services.player.state(),
                    &route_key(app, "artist"),
                );
                open_playlist_picker(app, keys_of(&model.songs));
            }
            ArtistIntent::PlayRow {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            ArtistIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            ArtistIntent::OpenAlbum(route) => act(app, AppAction::Navigate(route)),
        }
    }
}

fn playlist(app: &mut AtticApp, events: Vec<crate::screens::collections::PlaylistIntent>) {
    use crate::screens::collections::PlaylistIntent;
    for intent in events {
        match intent {
            PlaylistIntent::Back => act(app, AppAction::Back),
            PlaylistIntent::Play | PlaylistIntent::Shuffle => {
                let model = playlist_model(app);
                let keys = keys_of(&model.songs);
                let context = model.header.title.clone();
                if matches!(intent, PlaylistIntent::Shuffle) {
                    play_shuffled(app, keys, Some(context));
                } else {
                    toggle_collection(app, keys, context);
                }
            }
            PlaylistIntent::AddToPlaylist => {
                open_playlist_picker(app, keys_of(&playlist_model(app).songs));
            }
            PlaylistIntent::ToggleSmartShuffle => {
                let model = playlist_model(app);
                if app.services.player.state().smart_shuffle_on {
                    act(app, AppAction::StopSmartShuffle);
                } else {
                    let keys = keys_of(&model.songs);
                    let context = model.header.title.clone();
                    let keep_current = smart_shuffle_keep_current(app, &keys, &context);
                    act(
                        app,
                        AppAction::SmartShuffle {
                            base_keys: keys,
                            context_name: context,
                            keep_current,
                        },
                    );
                }
            }
            PlaylistIntent::AddSongs => {
                if let Some(id) = app.router.current().clone().playlist_id() {
                    app.views.dialog.query.clear();
                    app.router.open_dialog(Dialog::AddSongs { id });
                }
            }
            PlaylistIntent::Rename => {
                if let Some(id) = app.router.current().clone().playlist_id() {
                    let name = app
                        .services
                        .user_data
                        .snapshot()
                        .playlist(id)
                        .map_or_else(String::new, |playlist| playlist.name.clone());
                    app.views.dialog.name = name.clone();
                    app.router.open_dialog(Dialog::RenamePlaylist { id, name });
                }
            }
            PlaylistIntent::Delete => {
                if let Some(id) = app.router.current().clone().playlist_id() {
                    let name = app
                        .services
                        .user_data
                        .snapshot()
                        .playlist(id)
                        .map_or_else(String::new, |playlist| playlist.name.clone());
                    app.router.open_dialog(Dialog::DeletePlaylist { id, name });
                }
            }
            PlaylistIntent::Reorder => {
                if let Some(id) = app.router.current().clone().playlist_id() {
                    app.views.playlist_views.entry(id).or_default().reordering = true;
                }
            }
            PlaylistIntent::DoneReordering => {
                if let Some(id) = app.router.current().clone().playlist_id()
                    && let Some(view) = app.views.playlist_views.get_mut(&id)
                {
                    view.reordering = false;
                }
            }
            PlaylistIntent::Move { from, to } => {
                if let Some(id) = app.router.current().clone().playlist_id() {
                    let mut keys = app.services.user_data.playlist_keys(id).unwrap_or_default();
                    if from < keys.len() && to < keys.len() {
                        let moved = keys.remove(from);
                        keys.insert(to, moved);
                        act(app, AppAction::ReorderPlaylist { id, keys });
                    }
                }
            }
            PlaylistIntent::PlayRow {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            PlaylistIntent::RowMenu { key, anchor } => {
                let id = app.router.current().clone().playlist_id();
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    id,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
        }
    }
}

fn folder(app: &mut AtticApp, events: Vec<crate::screens::collections::FolderIntent>) {
    use crate::screens::collections::FolderIntent;
    for intent in events {
        match intent {
            FolderIntent::Back => act(app, AppAction::Back),
            FolderIntent::Play | FolderIntent::Shuffle => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_folder(
                    &library,
                    &app.services.player.state(),
                    &route_key(app, "folder"),
                );
                let keys = keys_of(&model.songs);
                let context = model.header.title.clone();
                if matches!(intent, FolderIntent::Shuffle) {
                    play_shuffled(app, keys, Some(context));
                } else {
                    toggle_collection(app, keys, context);
                }
            }
            FolderIntent::AddToPlaylist => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_folder(
                    &library,
                    &app.services.player.state(),
                    &route_key(app, "folder"),
                );
                open_playlist_picker(app, keys_of(&model.songs));
            }
            FolderIntent::PlayRow {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            FolderIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
        }
    }
}

fn liked(app: &mut AtticApp, events: Vec<crate::screens::collections::LikedIntent>) {
    use crate::screens::collections::LikedIntent;
    for intent in events {
        match intent {
            LikedIntent::Back => act(app, AppAction::Back),
            LikedIntent::Play | LikedIntent::Shuffle => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_liked(
                    &library,
                    &app.services.user_data.snapshot(),
                    &app.services.player.state(),
                    app.views.liked_overflow,
                );
                let keys = keys_of(&model.songs);
                let context = model.header.title.clone();
                if matches!(intent, LikedIntent::Shuffle) {
                    play_shuffled(app, keys, Some(context));
                } else {
                    toggle_collection(app, keys, context);
                }
            }
            LikedIntent::AddToPlaylist => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_liked(
                    &library,
                    &app.services.user_data.snapshot(),
                    &app.services.player.state(),
                    false,
                );
                open_playlist_picker(app, keys_of(&model.songs));
            }
            LikedIntent::PlayRow {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            LikedIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            LikedIntent::ToggleSmartShuffle => {
                let library = app.services.library.library();
                let model = crate::model::collections::build_liked(
                    &library,
                    &app.services.user_data.snapshot(),
                    &app.services.player.state(),
                    false,
                );
                if app.services.player.state().smart_shuffle_on {
                    act(app, AppAction::StopSmartShuffle);
                } else {
                    let keys = keys_of(&model.songs);
                    let context = model.header.title.clone();
                    let keep_current = smart_shuffle_keep_current(app, &keys, &context);
                    act(
                        app,
                        AppAction::SmartShuffle {
                            base_keys: keys,
                            context_name: context,
                            keep_current,
                        },
                    );
                }
            }
        }
    }
}

fn genre(app: &mut AtticApp, events: Vec<crate::screens::collections::GenreIntent>) {
    use crate::screens::collections::GenreIntent;
    for intent in events {
        match intent {
            GenreIntent::Back => act(app, AppAction::Back),
            GenreIntent::Play | GenreIntent::Shuffle | GenreIntent::Radio => {
                let model = crate::model::collections::build_genre(
                    app.services
                        .genres
                        .genres()
                        .as_deref()
                        .map(|genres| &genres[..]),
                    &app.services.player.state(),
                    &route_key(app, "genre"),
                );
                let keys = keys_of(&model.songs);
                if matches!(intent, GenreIntent::Radio) {
                    let name = model.header.title.clone();
                    start_radio(
                        app,
                        RadioSeed::Genre {
                            key: route_key(app, "genre"),
                            name,
                            keys,
                        },
                    );
                } else if matches!(intent, GenreIntent::Shuffle) {
                    play_shuffled(app, keys, Some(model.header.title.clone()));
                } else {
                    toggle_collection(app, keys, model.header.title.clone());
                }
            }
            GenreIntent::AddToPlaylist => {
                let model = crate::model::collections::build_genre(
                    app.services
                        .genres
                        .genres()
                        .as_deref()
                        .map(|genres| &genres[..]),
                    &app.services.player.state(),
                    &route_key(app, "genre"),
                );
                open_playlist_picker(app, keys_of(&model.songs));
            }
            GenreIntent::PlayRow {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            GenreIntent::RowMenu { key, anchor } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(anchor),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            GenreIntent::OpenAlbum(route) => act(app, AppAction::Navigate(route)),
        }
    }
}

fn now_playing(app: &mut AtticApp, events: Vec<crate::screens::now_playing::Intent>) {
    use crate::screens::now_playing::Intent;
    for intent in events {
        match intent {
            Intent::Close => act(app, AppAction::CloseOverlay(Overlay::NowPlaying)),
            Intent::TogglePlayPause => act(app, AppAction::TogglePlayPause),
            Intent::Next => act(app, AppAction::Next),
            Intent::Previous => act(app, AppAction::Previous),
            Intent::SeekTo(position) => act(
                app,
                AppAction::SeekTo {
                    position_ms: position,
                },
            ),
            Intent::ToggleShuffle => act(app, AppAction::ToggleShuffle),
            Intent::CycleRepeat => act(app, AppAction::CycleRepeat),
            Intent::ToggleLike => {
                if let Some(key) = app.services.player.state().current_key {
                    act(app, AppAction::ToggleLike { key });
                }
            }
            Intent::OpenQueue => {
                app.views.now_playing_panel = crate::model::now_playing::NowPlayingPanel::UpNext;
                app.router.open_overlay(Overlay::Queue);
            }
            Intent::OpenLyrics => {
                app.views.now_playing_panel = crate::model::now_playing::NowPlayingPanel::Lyrics;
                app.router.open_overlay(Overlay::Lyrics);
            }
            Intent::OpenLyricsFullScreen => act(app, AppAction::OpenOverlay(Overlay::Lyrics)),
            Intent::OpenEqualiser => app.router.open_dialog(Dialog::Equaliser),
            Intent::OpenSleepTimer => app.router.open_dialog(Dialog::SleepTimer),
            Intent::OpenMenu(anchor) => {
                let key = app.services.player.state().current_key.unwrap_or_default();
                open_menu_at(app, key, anchor, None, false, true, MenuReplacement::Menu);
            }
            Intent::GoToAlbum(key) => act(app, AppAction::Navigate(Route::Album(key))),
            Intent::GoToArtist(key) => act(app, AppAction::Navigate(Route::Artist(key))),
            Intent::SetVolume(level) => act(app, AppAction::SetVolume { volume: level }),
            Intent::ToggleMute => act(app, AppAction::ToggleMute),
            Intent::SkipTo(index) => act(app, AppAction::JumpTo { index }),
        }
    }
}

fn queue(app: &mut AtticApp, events: Vec<QueueIntent>) {
    for intent in events {
        match intent {
            QueueIntent::Play { queue_index } => act(app, AppAction::JumpTo { index: queue_index }),
            QueueIntent::Move { from, to } => act(app, AppAction::Move { from, to }),
            QueueIntent::Remove { queue_index } => {
                act(app, AppAction::RemoveAt { index: queue_index })
            }
            QueueIntent::Clear => act(app, AppAction::ClearUpNext),
            QueueIntent::PlayNext { queue_index } => {
                act(app, AppAction::MoveToPlayNext { index: queue_index });
            }
            QueueIntent::Close => act(app, AppAction::CloseOverlay(Overlay::Queue)),
            QueueIntent::More { key, at } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(at),
                    None,
                    true,
                    false,
                    MenuReplacement::Menu,
                );
            }
        }
    }
}

fn lyrics(app: &mut AtticApp, events: Vec<LyricsIntent>) {
    for intent in events {
        match intent {
            LyricsIntent::Seek(position) => act(
                app,
                AppAction::SeekTo {
                    position_ms: position,
                },
            ),
            LyricsIntent::Download => act(app, AppAction::DownloadLyrics),
            LyricsIntent::PlayPause => act(app, AppAction::TogglePlayPause),
            LyricsIntent::Next => act(app, AppAction::Next),
            LyricsIntent::Previous => act(app, AppAction::Previous),
            LyricsIntent::Close => act(app, AppAction::CloseOverlay(Overlay::Lyrics)),
            LyricsIntent::OpenFullWindow => act(app, AppAction::OpenOverlay(Overlay::Lyrics)),
        }
    }
}

fn mood(app: &mut AtticApp, events: Vec<MoodIntent>) {
    for intent in events {
        match intent {
            MoodIntent::Play | MoodIntent::Shuffle | MoodIntent::MoodRadio => {
                let library = app.services.library.library();
                let model = crate::model::moods::build(
                    &library,
                    &app.services.home.snapshot(),
                    &app.services.player.state(),
                    &route_key(app, "mood"),
                );
                let keys = model.mix_keys.clone();
                if matches!(intent, MoodIntent::MoodRadio) {
                    let name = model.name.clone();
                    start_radio(
                        app,
                        RadioSeed::Mood {
                            key: route_key(app, "mood"),
                            name,
                            keys,
                        },
                    );
                } else {
                    if let Some(mood) = model.mood
                        && !keys.is_empty()
                    {
                        app.services.radio.playing_mood_mix(
                            model.mix_context_name.clone(),
                            mood,
                            keys.clone(),
                        );
                    }
                    if matches!(intent, MoodIntent::Shuffle) {
                        play_shuffled(app, keys, Some(model.mix_context_name.clone()));
                    } else {
                        toggle_collection(app, keys, model.mix_context_name.clone());
                    }
                }
            }
            MoodIntent::PlaySong {
                keys,
                index,
                context,
            } => play(app, keys, index, Some(context)),
            MoodIntent::SongMenu { key, title: _, at } => {
                let anchor = at.map_or_else(
                    || MenuAnchor::AtPointer(egui::Pos2::ZERO),
                    MenuAnchor::AtPointer,
                );
                open_menu_at(app, key, anchor, None, false, false, MenuReplacement::Menu);
            }
            MoodIntent::Back => act(app, AppAction::Back),
        }
    }
}

fn interests(app: &mut AtticApp, events: Vec<InterestsIntent>) {
    for intent in events {
        match intent {
            InterestsIntent::ToggleMood(id) => {
                toggle_pick(&mut app.views.interests_draft.moods, id)
            }
            InterestsIntent::ToggleGenre(id) => {
                toggle_pick(&mut app.views.interests_draft.genres, id)
            }
            InterestsIntent::ToggleLanguage(id) => {
                toggle_pick(&mut app.views.interests_draft.languages, id)
            }
            InterestsIntent::Save => {
                let draft = app.views.interests_draft.clone();
                act(app, AppAction::SaveInterests(draft));
                act(app, AppAction::Back);
            }
            InterestsIntent::Cancel | InterestsIntent::Back => act(app, AppAction::Back),
        }
    }
}

fn toggle_pick(list: &mut Vec<String>, id: String) {
    if let Some(index) = list.iter().position(|item| item == &id) {
        list.remove(index);
    } else {
        list.push(id);
    }
}

fn first_run(app: &mut AtticApp, events: Vec<FirstRunIntent>) {
    use crate::model::settings::onboarding::OnboardingStep;
    for intent in events {
        match intent {
            FirstRunIntent::Back => {
                if let Some(step) = app.views.onboarding_step.previous() {
                    app.views.onboarding_step = step;
                }
            }
            FirstRunIntent::Next => {
                if let Some(step) = app.views.onboarding_step.next() {
                    app.views.onboarding_step = step;
                }
            }
            FirstRunIntent::AddFolder => act(app, AppAction::AddMusicFolder),
            FirstRunIntent::RemoveFolder(index) => {
                if let Some(folder) = app.services.library.folders().get(index) {
                    act(
                        app,
                        AppAction::RemoveMusicFolder {
                            path: folder.path.clone(),
                        },
                    );
                }
            }
            FirstRunIntent::Theme(mode) => act(app, AppAction::SetTheme(mode)),
            FirstRunIntent::ToggleLyrics(on) => app.views.onboarding_download_lyrics = on,
            FirstRunIntent::RadioSettings => {
                act(app, AppAction::FinishOnboarding);
                app.views.settings.scroll_to =
                    Some(crate::screens::settings::page::SettingsAnchor::Playback);
                act(app, AppAction::Navigate(Route::Settings));
            }
            FirstRunIntent::BackToMusic => app.views.onboarding_step = OnboardingStep::Music,
            FirstRunIntent::Start => {
                if app.views.onboarding_download_lyrics {
                    act(app, AppAction::DownloadAllLyrics);
                }
                act(app, AppAction::FinishOnboarding);
                act(app, AppAction::SelectTab(Tab::Home));
            }
        }
    }
}

fn empty(app: &mut AtticApp, events: Vec<EmptyIntent>) {
    for intent in events {
        match intent {
            EmptyIntent::AddFolder => act(app, AppAction::AddMusicFolder),
            EmptyIntent::Rescan => act(app, AppAction::RescanLibrary),
            EmptyIntent::Retry(folder) => {
                if let Some(path) = folder
                    && let Err(error) = app.services.library.add_folder(&path)
                {
                    log::warn!("cannot add the folder again: {error}");
                }
                act(app, AppAction::RescanLibrary);
            }
            EmptyIntent::LibrarySettings => act(app, AppAction::Navigate(Route::Settings)),
            EmptyIntent::OpenPrivacySettings => {
                if cfg!(target_os = "macos") {
                    act(app, AppAction::OpenUrl(PRIVACY_SETTINGS_URL.to_owned()));
                }
            }
        }
    }
}

fn song_menu(app: &mut AtticApp, events: Vec<SongMenuIntent>) {
    use crate::screens::song_menu::SongMenuIntent;
    let acted = !events.is_empty();
    for intent in events {
        match intent {
            SongMenuIntent::SleepTimer => app.router.open_dialog(Dialog::SleepTimer),
            SongMenuIntent::Equaliser => app.router.open_dialog(Dialog::Equaliser),
            SongMenuIntent::PlayNext(key) => act(app, AppAction::PlayNext { keys: vec![key] }),
            SongMenuIntent::AddToQueue(key) => act(app, AppAction::AddToQueue { keys: vec![key] }),
            SongMenuIntent::StartRadio(key) => {
                let seed = song_seed(app, &key, None);
                start_radio(app, seed);
            }
            SongMenuIntent::ToggleLike(key) => act(app, AppAction::ToggleLike { key }),
            SongMenuIntent::AddToPlaylist(key) => open_playlist_picker(app, vec![key]),
            SongMenuIntent::PickLanguage(key) => {
                let current = language_for_key(app, &key);
                app.router.open_dialog(Dialog::Language { key, current });
            }
            SongMenuIntent::RemoveFromPlaylist { key, playlist_id } => {
                act(
                    app,
                    AppAction::RemoveFromPlaylist {
                        id: playlist_id,
                        key: key.clone(),
                    },
                );
                pending_snackbar(
                    app,
                    attic_core::strings::DESKTOP_REMOVED_FROM_PLAYLIST,
                    AppAction::AddToPlaylist {
                        id: playlist_id,
                        keys: vec![key],
                    },
                );
            }
            SongMenuIntent::RemoveFromQueue(key) => {
                let keys = app.services.player.state().keys;
                if let Some(index) = keys.iter().position(|item| item == &key) {
                    act(app, AppAction::RemoveAt { index });
                }
            }
            SongMenuIntent::GoToAlbum { album_key, .. } => {
                act(app, AppAction::Navigate(Route::Album(album_key)));
            }
            SongMenuIntent::GoToArtist { artist_key, .. } => {
                act(app, AppAction::Navigate(Route::Artist(artist_key)));
            }
            SongMenuIntent::Share(key) => app.router.open_dialog(Dialog::Share { key }),
        }
    }
    if acted {
        act(app, AppAction::CloseMenu);
    }
}

fn playlist_picker(app: &mut AtticApp, events: Vec<AddToPlaylistIntent>) {
    for intent in events {
        match intent {
            AddToPlaylistIntent::AddTo(id) => {
                let keys = current_picker_keys(app);
                act(app, AppAction::AddToPlaylist { id, keys });
            }
            AddToPlaylistIntent::NewPlaylist => {
                let keys = current_picker_keys(app);
                app.views.pending_playlist_keys = keys;
                app.views.dialog.name.clear();
                app.router.open_dialog(Dialog::NewPlaylist);
            }
            AddToPlaylistIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
}

fn current_picker_keys(app: &AtticApp) -> Vec<String> {
    match app.router.dialog.as_ref() {
        Some(Dialog::PlaylistPicker { keys } | Dialog::AddToPlaylist { keys }) => keys.clone(),
        _ => app.views.pending_playlist_keys.clone(),
    }
}

fn playlist_name(app: &mut AtticApp, events: Vec<PlaylistNameIntent>) {
    for intent in events {
        match intent {
            PlaylistNameIntent::Confirm(name) => match app.router.dialog.clone() {
                Some(Dialog::RenamePlaylist { id, .. }) => {
                    act(app, AppAction::RenamePlaylist { id, name });
                    act(app, AppAction::CloseDialog);
                }
                _ => {
                    let keys = app.views.pending_playlist_keys.clone();
                    if keys.is_empty() {
                        act(app, AppAction::CreatePlaylist { name });
                    } else {
                        act(app, AppAction::CreatePlaylistWithSongs { name, keys });
                    }
                    app.views.pending_playlist_keys.clear();
                    act(app, AppAction::CloseDialog);
                }
            },
            PlaylistNameIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
}

fn delete_folder(app: &mut AtticApp, events: Vec<DeletePlaylistIntent>) {
    for intent in events {
        match intent {
            DeletePlaylistIntent::Confirm => match app.router.dialog.clone() {
                Some(Dialog::DeletePlaylist { id, .. }) => {
                    act(app, AppAction::DeletePlaylist { id });
                }
                Some(Dialog::RemoveFolder { path }) => {
                    act(app, AppAction::RemoveMusicFolder { path });
                }
                _ => act(app, AppAction::CloseDialog),
            },
            DeletePlaylistIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
}

fn add_songs(app: &mut AtticApp, events: Vec<AddSongsIntent>) {
    for intent in events {
        match intent {
            AddSongsIntent::Query(query) => app.views.dialog.query = query,
            AddSongsIntent::Toggle(key) => {
                if let Some(Dialog::AddSongs { id }) = app.router.dialog.as_ref() {
                    let id = *id;
                    let keys = app.services.user_data.playlist_keys(id).unwrap_or_default();
                    if keys.contains(&key) {
                        act(app, AppAction::RemoveFromPlaylist { id, key });
                    } else {
                        act(
                            app,
                            AppAction::AddToPlaylist {
                                id,
                                keys: vec![key],
                            },
                        );
                    }
                }
            }
            AddSongsIntent::Close => act(app, AppAction::CloseDialog),
        }
    }
}

fn language(app: &mut AtticApp, events: Vec<LanguageIntent>) {
    for intent in events {
        match intent {
            LanguageIntent::Choose(language) => {
                if let Some(Dialog::Language { key, .. }) = app.router.dialog.clone() {
                    act(app, AppAction::SetTrackLanguage { key, language });
                }
                act(app, AppAction::CloseDialog);
            }
            LanguageIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
}

fn share(app: &mut AtticApp, events: Vec<ShareIntent>) {
    let acted = !events.is_empty();
    for intent in events {
        match intent {
            ShareIntent::Action(action) => match action {
                ShareAction::Reveal => {
                    if let Some(Dialog::Share { key }) = app.router.dialog.clone()
                        && let Some(path) = file_of(app, &key)
                    {
                        act(app, AppAction::RevealInFolder(path));
                    }
                }
                ShareAction::CopyFile | ShareAction::SaveCopy => {
                    if let Some(Dialog::Share { key }) = app.router.dialog.clone()
                        && let Some(path) = file_of(app, &key)
                    {
                        act(
                            app,
                            if action == ShareAction::CopyFile {
                                AppAction::CopyFile(path)
                            } else {
                                AppAction::SaveFileCopy(path)
                            },
                        );
                    }
                }
                ShareAction::CopyImage => act(app, AppAction::CopyRecapImage),
                ShareAction::SaveImage => act(app, AppAction::SaveRecapImage),
            },
            ShareIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
    if acted {
        act(app, AppAction::CloseDialog);
    }
}

fn file_of(app: &AtticApp, key: &str) -> Option<PathBuf> {
    app.services
        .library
        .library()
        .track(key)
        .map(|track| track.path.clone())
}

fn sleep_timer(app: &mut AtticApp, events: Vec<SleepTimerIntent>) {
    for intent in events {
        match intent {
            SleepTimerIntent::Choose(choice) => {
                act(app, AppAction::SetSleepTimer(choice));
                app.router
                    .snackbar(crate::model::settings::sleep_timer::choice_message(choice));
                act(app, AppAction::CloseDialog);
            }
            SleepTimerIntent::Cancel => act(app, AppAction::CloseDialog),
        }
    }
}

fn backup(app: &mut AtticApp, events: Vec<BackupIntent>) {
    for intent in events {
        match intent {
            BackupIntent::Restore => act(
                app,
                AppAction::ConfirmRestore {
                    apply_settings: true,
                },
            ),
            BackupIntent::Dismiss => act(app, AppAction::DismissBackup),
        }
    }
}

fn equaliser(app: &mut AtticApp, events: Vec<EqualiserIntent>, page: bool) {
    for intent in events {
        match intent {
            EqualiserIntent::SetOn(on) => act(app, AppAction::SetEqualiserOn(on)),
            EqualiserIntent::SetBand { index, db } => {
                let target = toggle_eq_target(app, !page);
                let current = app
                    .services
                    .equaliser
                    .curve_of(&target)
                    .unwrap_or(app.services.equaliser.default_curve());
                let mut gains = *current.gains();
                if index < gains.len() {
                    gains[index] = db.clamp(EqBands::MIN_DB, EqBands::MAX_DB);
                    act(
                        app,
                        AppAction::SetEqualiserCurve {
                            target,
                            curve: EqCurve::new(gains),
                        },
                    );
                }
            }
            EqualiserIntent::ResetBand { index } => {
                let target = toggle_eq_target(app, !page);
                let current = app
                    .services
                    .equaliser
                    .curve_of(&target)
                    .unwrap_or(app.services.equaliser.default_curve());
                let mut gains = *current.gains();
                if index < gains.len() {
                    gains[index] = 0.0;
                    act(
                        app,
                        AppAction::SetEqualiserCurve {
                            target,
                            curve: EqCurve::new(gains),
                        },
                    );
                }
            }
            EqualiserIntent::ChoosePreset { key } => {
                let target = toggle_eq_target(app, !page);
                let curve = if let Some(id) = key.strip_prefix("user:") {
                    id.parse::<i64>().ok().and_then(|id| {
                        app.services
                            .equaliser
                            .user_presets()
                            .into_iter()
                            .find(|p| p.id == id)
                            .map(|p| p.curve)
                    })
                } else {
                    preset_by_id(&key).map(|preset| preset.curve)
                };
                if let Some(curve) = curve {
                    act(app, AppAction::SetEqualiserCurve { target, curve });
                }
            }
            EqualiserIntent::SaveAsPreset => {
                let dialog = Some(EqPresetDialog::Save);
                if page {
                    app.views.eq_page_dialog = dialog;
                } else {
                    app.views.eq_dialog = dialog;
                }
            }
            EqualiserIntent::SavePreset { name } => {
                let curve = app.services.equaliser.default_curve();
                act(app, AppAction::SaveEqualiserPreset { name, curve });
                if page {
                    app.views.eq_page_dialog = None;
                } else {
                    app.views.eq_dialog = None;
                }
            }
            EqualiserIntent::RenamePresetOpen { id, name } => {
                let dialog = Some(EqPresetDialog::Rename { id, name });
                if page {
                    app.views.eq_page_dialog = dialog;
                } else {
                    app.views.eq_dialog = dialog;
                }
            }
            EqualiserIntent::RenamePreset { id, name } => {
                act(app, AppAction::RenameEqualiserPreset { id, name });
                if page {
                    app.views.eq_page_dialog = None;
                } else {
                    app.views.eq_dialog = None;
                }
            }
            EqualiserIntent::DeletePresetOpen { id, name } => {
                let dialog = Some(EqPresetDialog::Delete { id, name });
                if page {
                    app.views.eq_page_dialog = dialog;
                } else {
                    app.views.eq_dialog = dialog;
                }
            }
            EqualiserIntent::DeletePreset { id } => {
                act(app, AppAction::DeleteEqualiserPreset { id });
                if page {
                    app.views.eq_page_dialog = None;
                } else {
                    app.views.eq_dialog = None;
                }
            }
            EqualiserIntent::CancelPresetDialog => {
                if page {
                    app.views.eq_page_dialog = None;
                } else {
                    app.views.eq_dialog = None;
                }
            }
            EqualiserIntent::SetScope(scope) => {
                let target = match scope {
                    attic_audio::eq::EqScope::Song => {
                        EqTarget::Song(app.services.player.state().current_key.unwrap_or_default())
                    }
                    attic_audio::eq::EqScope::Album => {
                        let key = app.services.player.state().current_key.unwrap_or_default();
                        let album = app
                            .services
                            .library
                            .library()
                            .track(&key)
                            .and_then(|track| track.album_key.clone());
                        EqTarget::Album(album.unwrap_or_default())
                    }
                    attic_audio::eq::EqScope::Default => EqTarget::Default,
                };
                let curve = app
                    .services
                    .equaliser
                    .curve_of(&target)
                    .unwrap_or(app.services.equaliser.default_curve());
                act(app, AppAction::SetEqualiserCurve { target, curve });
            }
            EqualiserIntent::RemoveOwn(target) => act(app, AppAction::ClearEqualiser { target }),
            EqualiserIntent::Close => {
                if page {
                    act(app, AppAction::Back);
                } else {
                    act(app, AppAction::CloseDialog);
                }
            }
        }
    }
}

fn settings(app: &mut AtticApp, events: Vec<SettingsIntent>) {
    for intent in events {
        match intent {
            SettingsIntent::Back => act(app, AppAction::Back),
            SettingsIntent::SetTheme(mode) => act(app, AppAction::SetTheme(mode)),
            SettingsIntent::AddFolder => act(app, AppAction::AddMusicFolder),
            SettingsIntent::RemoveFolder(index) => {
                if let Some(folder) = app.services.library.folders().get(index) {
                    let path = folder.path.clone();
                    app.router.open_dialog(Dialog::RemoveFolder { path });
                }
            }
            SettingsIntent::ShowFolderInFileManager(index) => {
                if let Some(folder) = app.services.library.folders().get(index) {
                    act(app, AppAction::RevealInFolder(folder.path.clone()));
                }
            }
            SettingsIntent::Rescan => act(app, AppAction::RescanLibrary),
            SettingsIntent::SetVolumeLevelling(on) => act(app, AppAction::SetLevelling(on)),
            SettingsIntent::SetTransitions(mode) => act(app, AppAction::SetTransitions(mode)),
            SettingsIntent::SetCrossfadeSeconds(seconds) => {
                act(app, AppAction::SetCrossfadeSeconds(seconds));
            }
            SettingsIntent::OpenEqualiser => act(app, AppAction::Navigate(Route::Equaliser)),
            SettingsIntent::OpenInterests => act(app, AppAction::Navigate(Route::Interests)),
            SettingsIntent::DownloadLyrics => act(app, AppAction::DownloadAllLyrics),
            SettingsIntent::CancelLyrics => act(app, AppAction::CancelDownloadAll),
            SettingsIntent::SetAutoplay(on) => act(app, AppAction::SetAutoplay(on)),
            SettingsIntent::Analysis(action) => match action {
                crate::model::settings::settings::AnalysisAction::Pause => {
                    act(app, AppAction::AnalysisPause)
                }
                crate::model::settings::settings::AnalysisAction::Resume => {
                    act(app, AppAction::AnalysisResume)
                }
                crate::model::settings::settings::AnalysisAction::AnalyseNow => {
                    act(app, AppAction::AnalysisNowOnBattery);
                }
            },
            SettingsIntent::BackUp => act(app, AppAction::BackUp),
            SettingsIntent::Restore => act(app, AppAction::Restore),
            SettingsIntent::OpenAbout => act(app, AppAction::OpenDialog(Dialog::About)),
            SettingsIntent::OpenLicences => act(app, AppAction::Navigate(Route::Licences)),
        }
    }
}

fn licence(app: &mut AtticApp, events: Vec<crate::screens::settings::licences::LicenceIntent>) {
    use crate::screens::settings::licences::LicenceIntent;
    for intent in events {
        match intent {
            LicenceIntent::Back => act(app, AppAction::Back),
            LicenceIntent::Open(id) => act(app, AppAction::Navigate(Route::Licence(id))),
        }
    }
}

fn recap(app: &mut AtticApp, events: Vec<crate::screens::recap::RecapIntent>) {
    for intent in events {
        match intent {
            crate::screens::recap::RecapIntent::Back => act(app, AppAction::Back),
            crate::screens::recap::RecapIntent::ChangePeriod(period) => {
                app.views.recap_period = period
            }
            crate::screens::recap::RecapIntent::OpenStory(index) => {
                app.views.story_index = index;
                app.views.story.reset();
                app.router.open_overlay(Overlay::Recap);
            }
            crate::screens::recap::RecapIntent::PlayTopSongs
            | crate::screens::recap::RecapIntent::PlayTopSong(_) => {
                let model = recap_page(app);
                let index = match intent {
                    crate::screens::recap::RecapIntent::PlayTopSong(index) => index,
                    _ => 0,
                };
                let keys: Vec<String> = model.top_songs.iter().map(|row| row.key.clone()).collect();
                play(app, keys, index, Some(model.top_songs_context.to_owned()));
            }
            crate::screens::recap::RecapIntent::SongMenu { key, at } => {
                open_menu_at(
                    app,
                    key,
                    MenuAnchor::AtPointer(at),
                    None,
                    false,
                    false,
                    MenuReplacement::Menu,
                );
            }
            crate::screens::recap::RecapIntent::OpenArtist(key) => {
                act(app, AppAction::Navigate(Route::Artist(key)))
            }
        }
    }
}

fn story(app: &mut AtticApp, events: Vec<crate::screens::recap::StoryIntent>) {
    for intent in events {
        match intent {
            crate::screens::recap::StoryIntent::Close => {
                act(app, AppAction::CloseOverlay(Overlay::Recap));
            }
            crate::screens::recap::StoryIntent::Next => {
                app.views.story_index += 1;
                app.views.story.reset();
            }
            crate::screens::recap::StoryIntent::Previous => {
                app.views.story_index = app.views.story_index.saturating_sub(1);
                app.views.story.reset();
            }
            crate::screens::recap::StoryIntent::Save => act(app, AppAction::SaveRecapImage),
            crate::screens::recap::StoryIntent::Copy => act(app, AppAction::CopyRecapImage),
        }
    }
}

// --- Model helpers: only used to recover a collection's keys when an intent omits them. ---

fn keys_of(songs: &[crate::model::collections::CollectionSong]) -> Vec<String> {
    songs.iter().map(|song| song.key.clone()).collect()
}

fn recent_keys(app: &AtticApp) -> Vec<String> {
    app.services.user_data.recent_keys().unwrap_or_default()
}

fn route_key(app: &AtticApp, prefix: &str) -> String {
    let matches = match (prefix, app.router.current()) {
        ("album", Route::Album(key))
        | ("artist", Route::Artist(key))
        | ("folder", Route::Folder(key))
        | ("genre", Route::Genre(key))
        | ("mood", Route::Mood(key)) => Some(key),
        _ => None,
    };
    matches.cloned().unwrap_or_default()
}

fn playlist_model(app: &AtticApp) -> crate::model::collections::PlaylistModel {
    let id = app
        .router
        .current()
        .clone()
        .playlist_id()
        .unwrap_or_default();
    let view = app
        .views
        .playlist_views
        .get(&id)
        .cloned()
        .unwrap_or_default();
    crate::model::collections::build_playlist(
        &app.services.library.library(),
        &app.services.user_data.snapshot(),
        &app.services.player.state(),
        &view,
        id,
    )
}

fn recap_page(app: &AtticApp) -> crate::model::recap::RecapModel {
    build_recap_page(
        &app.services.recap.snapshot(),
        &app.services.library.library(),
        &app.services.player.state(),
        app.views.recap_period,
        None,
    )
}

impl Route {
    fn playlist_id(&self) -> Option<i64> {
        match self {
            Route::Playlist(id) => Some(*id),
            _ => None,
        }
    }
}
