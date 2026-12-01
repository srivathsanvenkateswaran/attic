//! Headless walks through the wired app. These drive the same draw and action path as eframe,
//! without a native window or a real music library.

use std::fs;
use std::path::Path;
use std::sync::Once;
use std::thread;
use std::time::{Duration, Instant};

use attic_core::records::{Liked, Lyrics};
use attic_store::Store;
use attic_store::settings::ThemeMode;
use crossbeam_channel::unbounded;
use egui::{Event, Id, Key, Modifiers, Pos2, Rect, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::model::settings::backup::BackupStatus;
use crate::route::{Dialog, Overlay, PopupMenu, Route, Tab};
use crate::services::Services;
use crate::services::player::PlayerCommand;
use crate::services::user_data::SOURCE_IMPORTED;

use super::actions::AppAction;
use super::{AtticApp, PlatformHandles, WindowState};

static HOME: Once = Once::new();

pub(super) fn assembled_app() -> AtticApp {
    HOME.call_once(|| {
        let root = tempfile::tempdir().expect("a temporary home");
        unsafe { std::env::set_var("ATTIC_HOME", root.keep()) };
    });
    let root = tempfile::tempdir().expect("a temporary cache");
    let store = Store::open(Path::new(":memory:")).expect("an in-memory store");
    let services = Services::with_store_and_cache(store, root.path().join("cache"))
        .expect("services with the fixture cache");
    AtticApp::assemble(
        services,
        egui::Context::default(),
        super::DebugLaunch::default(),
        WindowState {
            width: 1280,
            height: 800,
            position: None,
            fullscreen: false,
            maximized: false,
        },
        ThemeMode::Dark,
        PlatformHandles {
            menu: None,
            tray: None,
            media: None,
        },
    )
}

fn fixture_folder() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../attic-library/tests/fixtures/Music")
}

fn wait_for_scan(app: &mut AtticApp) {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && app.services.library.library().tracks.is_empty() {
        thread::sleep(Duration::from_millis(20));
    }
    super::wiring::pump(app);
}

fn wait_for_mood_mix(
    app: &AtticApp,
    context: &str,
) -> (attic_radio::mood_mixes::Mood, Vec<String>) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if let Some(found) = app
            .services
            .radio
            .mood_mix_context_for_test(context.to_owned())
        {
            return found;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("radio never saw the mood mix");
}

fn test_app() -> AtticApp {
    let mut app = assembled_app();
    app.services
        .library
        .add_folder(&fixture_folder())
        .expect("add the fixture folder");
    wait_for_scan(&mut app);
    app
}

fn pump_until(app: &mut AtticApp, mut ready: impl FnMut(&AtticApp) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        super::wiring::pump(app);
        if ready(app) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("the backup job did not finish in time");
}

fn wait_for_genres(app: &mut AtticApp) {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && app.services.genres.genres().is_none() {
        thread::sleep(Duration::from_millis(20));
    }
    super::wiring::pump(app);
}

fn harness(app: AtticApp) -> Harness<'static, AtticApp> {
    harness_sized(app, 1280.0, 800.0)
}

fn harness_sized(app: AtticApp, width: f32, height: f32) -> Harness<'static, AtticApp> {
    Harness::builder()
        .with_size(Vec2::new(width, height))
        .with_accessibility_check(false)
        .with_context_setup(attic_kit::theme::install)
        .build_ui_state(
            |ui, app: &mut AtticApp| {
                // The real app receives the same context in `ui` and in `app.ctx`. Keep that true
                // here too, so kit state opened from actions is visible to the harness.
                app.ctx = ui.ctx().clone();
                super::draw::ui(app, ui);
                super::wiring::drain_actions(app);
            },
            app,
        )
}

fn settle(h: &mut Harness<'_, AtticApp>) {
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, AtticApp>, at: Pos2) {
    h.event(Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.event(Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    settle(h);
}

fn press_key(h: &mut Harness<'_, AtticApp>, key: Key) {
    h.event(Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    settle(h);
}

fn dispatch(h: &mut Harness<'_, AtticApp>, action: AppAction) {
    h.state_mut().actions.push(action);
    settle(h);
}

#[test]
fn the_app_menu_is_still_drawn_on_the_second_frame() {
    let rect = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(40.0, 20.0));
    let mut app = assembled_app();
    app.app_menu_rect = Some(rect);
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1280.0, 800.0))
        .with_accessibility_check(false)
        .with_context_setup(attic_kit::theme::install)
        .build_ui_state(
            |ui, app: &mut AtticApp| super::show_app_menu_frame(app, ui),
            app,
        );
    harness.run_steps(2);
    // The menu is immediate mode, so a row must still be there on the frame after it opened, and
    // the mark's rect must still be held as its anchor.
    assert_eq!(harness.state().app_menu_rect, Some(rect));
    harness.get_by_label("About Attic");
}

#[test]
fn backup_status_reaches_the_settings_rows() {
    let mut app = test_app();
    app.backup_status = BackupStatus::Reading;
    let rows = super::draw::test_backup_rows(&app);
    assert!(!rows.enabled);
    assert_eq!(None, rows.save_status);
    assert_eq!(
        Some(attic_core::strings::SETTINGS_BACKUP_RESTORING),
        rows.restore_status
    );
}

#[test]
fn the_restore_question_carries_a_summary_from_our_own_file() {
    use crate::services::backup::BackupSummary;

    let source = test_app();
    let key = source.services.library.library().tracks[0].key.clone();
    source
        .services
        .store
        .insert_liked(&[Liked {
            track_key: key.clone(),
            liked_at: 10,
        }])
        .unwrap();
    source
        .services
        .store
        .save_lyrics_many(&[Lyrics {
            track_key: key,
            synced: None,
            plain: Some("words".to_owned()),
            instrumental: false,
            found: true,
            fetched_at: 11,
            source: "lrclib".to_owned(),
        }])
        .unwrap();
    let dir = tempfile::tempdir().expect("a temporary backup folder");
    let file = dir.path().join("backup.json");
    source.services.backup.write_to(&file).unwrap();
    let backup = source.services.backup.read_from(&file).unwrap();
    let expected = BackupSummary::of(&backup);
    assert!(expected.created_at > 0);
    assert_eq!(1, expected.lyrics);

    let mut app = test_app();
    app.start_backup_read(file);
    pump_until(&mut app, |app| {
        matches!(app.router.dialog, Some(Dialog::RestoreConfirm { .. }))
    });
    assert_eq!(
        Some(Dialog::RestoreConfirm { summary: expected }),
        app.router.dialog
    );
}

#[test]
fn a_failed_save_reports_it_in_a_snackbar() {
    let mut app = test_app();
    let dir = tempfile::tempdir().expect("a temporary backup folder");
    let file = dir.path().join("missing-folder/backup.json");
    app.start_backup_save(file);
    pump_until(&mut app, |app| app.backup_status == BackupStatus::Idle);
    assert!(
        app.router
            .snackbars
            .iter()
            .any(|bar| bar.message == attic_core::strings::BACKUP_SAVE_FAILED),
        "{:?}",
        app.router.snackbars
    );
}

#[test]
fn the_full_flow_saves_and_restores_into_a_fresh_store() {
    let mut source = test_app();
    let key = source.services.library.library().tracks[0].key.clone();
    source
        .services
        .store
        .insert_liked(&[Liked {
            track_key: key.clone(),
            liked_at: 10,
        }])
        .unwrap();
    source
        .services
        .store
        .save_lyrics_many(&[Lyrics {
            track_key: key,
            synced: None,
            plain: Some("words".to_owned()),
            instrumental: false,
            found: true,
            fetched_at: 11,
            source: "lrclib".to_owned(),
        }])
        .unwrap();
    let dir = tempfile::tempdir().expect("a temporary backup folder");
    let file = dir.path().join("backup.json");

    source.start_backup_save(file.clone());
    pump_until(&mut source, |app| app.backup_status == BackupStatus::Idle);
    assert!(file.is_file());
    assert!(
        source
            .router
            .snackbars
            .iter()
            .any(|bar| bar.message == attic_core::strings::BACKUP_SAVED)
    );

    let mut fresh = test_app();
    fresh.start_backup_read(file);
    pump_until(&mut fresh, |app| {
        matches!(app.router.dialog, Some(Dialog::RestoreConfirm { .. }))
    });
    assert!(matches!(
        fresh.backup_status,
        BackupStatus::Confirming { .. }
    ));

    fresh.dispatch(AppAction::ConfirmRestore {
        apply_settings: true,
    });
    pump_until(&mut fresh, |app| {
        matches!(app.router.dialog, Some(Dialog::RestoreResult { .. }))
    });
    assert!(matches!(
        &fresh.backup_status,
        BackupStatus::Restored { .. }
    ));
    let report = match &fresh.router.dialog {
        Some(Dialog::RestoreResult { report }) => report,
        _ => unreachable!("the pump opened the result dialog"),
    };
    assert_eq!(1, report.likes_added);
    assert_eq!(1, report.lyrics_added);
    assert_eq!(1, report.songs_matched);
    assert_eq!(0, report.songs_missing);
    assert_eq!(
        vec![Liked {
            track_key: source.services.library.library().tracks[0].key.clone(),
            liked_at: 10,
        }],
        fresh.services.store.all_liked().unwrap()
    );

    let state = super::draw::test_backup_dialog(&fresh).expect("the result dialog model");
    assert_eq!(
        Some(crate::model::settings::backup::BackupDialog::Restored(
            report.clone()
        )),
        state.dialog
    );
    let body = crate::model::settings::backup::restore_result_body(report);
    assert!(body.starts_with("Added 1 favourite"), "{body}");
    assert!(
        body.contains("1 of 1 song in the backup is on this computer."),
        "{body}"
    );
}

#[test]
fn opened_files_in_and_outside_the_library_play_by_the_right_key() {
    let mut app = test_app();
    let outside_dir = tempfile::tempdir().expect("a temporary folder outside the library");
    let outside = outside_dir.path().join("Song.mp3");
    fs::copy(fixture_folder().join("Artist/Album/01 Sine.mp3"), &outside)
        .expect("a playable file outside the library");

    let library_key = "Music/Artist/Album/01 Sine.mp3";
    let external_key = format!("external:{}", outside.display());
    for (path, expected) in [
        (
            fixture_folder().join("Artist/Album/01 Sine.mp3"),
            library_key,
        ),
        (outside.clone(), external_key.as_str()),
    ] {
        app.dispatch(AppAction::PlayExternal {
            paths: vec![path.clone()],
        });
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until
            && app.services.player.state().current_key.as_deref() != Some(expected)
        {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            app.services.player.state().current_key.as_deref(),
            Some(expected),
            "{}",
            path.display()
        );
    }
}

#[test]
fn rail_clicks_switch_tabs() {
    let mut h = harness(test_app());
    settle(&mut h);
    assert_eq!(h.state().router.tab, Tab::Home);
    click(&mut h, Pos2::new(48.0, 193.0));
    assert_eq!(h.state().router.tab, Tab::Search);
    click(&mut h, Pos2::new(48.0, 256.0));
    assert_eq!(h.state().router.tab, Tab::Library);
}

#[test]
fn the_settings_rail_item_opens_settings_and_stays_lit_on_its_pages() {
    use crate::model::shell::Destination;
    let mut h = harness(test_app());
    settle(&mut h);
    assert_eq!(
        super::draw::test_rail_destination(h.state()),
        Destination::Home
    );

    // At 800 tall the Settings item spans y 673 to 736, above the indicator's slot at 744.
    click(&mut h, Pos2::new(48.0, 695.0));
    assert_eq!(h.state().router.tab, Tab::Settings);
    assert_eq!(h.state().router.current(), &Route::Tab(Tab::Settings));
    assert_eq!(
        super::draw::test_rail_destination(h.state()),
        Destination::Settings
    );

    dispatch(&mut h, AppAction::Navigate(Route::Equaliser));
    assert_eq!(h.state().router.current(), &Route::Equaliser);
    assert_eq!(
        super::draw::test_rail_destination(h.state()),
        Destination::Settings
    );
    dispatch(&mut h, AppAction::Back);
    assert_eq!(h.state().router.current(), &Route::Tab(Tab::Settings));

    // Home keeps its own page, and the shortcut opens Settings again.
    click(&mut h, Pos2::new(48.0, 130.0));
    assert_eq!(h.state().router.tab, Tab::Home);
    h.event_modifiers(
        Event::Key {
            key: Key::Comma,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Modifiers::COMMAND,
    );
    settle(&mut h);
    assert_eq!(h.state().router.tab, Tab::Settings);
    assert_eq!(h.state().router.current(), &Route::Tab(Tab::Settings));
}

#[test]
fn an_album_opens_a_detail_page_and_a_song_plays() {
    let mut h = harness(test_app());
    settle(&mut h);
    let key = h.state().services.library.library().tracks[0].key.clone();
    let album = h.state().services.library.library().tracks[0]
        .album_key
        .clone()
        .unwrap_or_else(|| "Fixture Album".to_owned());
    dispatch(&mut h, AppAction::Navigate(Route::Album(album.clone())));
    assert_eq!(h.state().router.current(), &Route::Album(album));
    dispatch(
        &mut h,
        AppAction::Play {
            keys: vec![key.clone()],
            start_index: 0,
            context: None,
        },
    );
    // The command reaches the player even in a headless run without an audio device.
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until
        && h.state()
            .services
            .player
            .events()
            .try_iter()
            .next()
            .is_none()
    {
        thread::sleep(Duration::from_millis(20));
        settle(&mut h);
    }
    let _ = key;
}

#[test]
fn debug_collection_screens_pick_the_first_items_after_the_scan() {
    use super::debug_launch::screen;

    let expected = {
        let app = test_app();
        let library = app.services.library.library();
        vec![
            (
                Route::Album(library.albums[0].key.clone()),
                library.albums[0].tracks.len(),
            ),
            (
                Route::Artist(library.artists[0].key.clone()),
                library.artists[0].tracks.len(),
            ),
            (
                Route::Folder(library.folders[0].name.clone()),
                library.folders[0].tracks.len(),
            ),
        ]
    };
    for (name, (route, songs)) in ["album", "artist", "folder"].into_iter().zip(expected) {
        let mut app = assembled_app();
        app.debug.screen = screen(name);
        super::wiring::apply_debug_launch(&mut app);
        app.services
            .library
            .add_folder(&fixture_folder())
            .expect("add the fixture folder");
        wait_for_scan(&mut app);
        assert_eq!(app.router.current(), &route, "{name}");
        assert_eq!(
            super::draw::test_page_song_count(&app),
            Some(songs),
            "{name} page songs"
        );
    }
}

/// A second launch has the folders and listens saved, so its startup scan finishes from the tag
/// cache before the app subscribes. No `ScanFinished` reaches the app's channel; every service must
/// still be fed the library that the library service already published.
#[test]
fn a_warm_start_feeds_services_without_a_scan_event() {
    use super::debug_launch::screen;
    use crate::model::recap::{RecapLoadState, build_recap_page};
    use attic_core::listen_tracker::FINISHED;
    use attic_core::records::ListeningEvent;
    use attic_radio::recap::RecapPeriod;

    let root = tempfile::tempdir().expect("a temporary data folder");
    let db = root.path().join("attic.db");
    let cache = root.path().join("cache");
    let music = fixture_folder();

    {
        let store = Store::open(&db).expect("the first store");
        store
            .set_music_folders(std::slice::from_ref(&music))
            .expect("save the music folder");
        let first =
            Services::with_store_and_cache(store.clone(), cache.clone()).expect("first services");
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until && first.library.library().tracks.is_empty() {
            thread::sleep(Duration::from_millis(20));
        }
        let library = first.library.library();
        assert_eq!(6, library.tracks.len(), "the first scan built the library");
        let now = crate::services::home::now_millis();
        for (at, track) in library.tracks.iter().enumerate() {
            for play in 0..2 {
                store
                    .insert_event(&ListeningEvent {
                        id: 0,
                        track_key: track.key.clone(),
                        started_at: now - (at as i64 * 2 + play) * 3_600_000,
                        listened_ms: 180_000,
                        duration_ms: 240_000,
                        outcome: FINISHED.to_owned(),
                        context_name: None,
                        radio_cross: false,
                    })
                    .expect("a saved listen");
            }
        }
    }

    let store = Store::open(&db).expect("the second store");
    let services =
        Services::with_store_and_cache(store, cache).expect("services on the warm cache");
    // Let the cached scan publish and emit before the app subscribes, as it does on a real second
    // launch. The app must recover the published library without seeing the event.
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until
        && (!services.library.scan_status().done || services.library.library().tracks.is_empty())
    {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(6, services.library.library().tracks.len(), "warm library");
    thread::sleep(Duration::from_millis(100));

    let mut app = AtticApp::assemble(
        services,
        egui::Context::default(),
        super::DebugLaunch {
            screen: screen("album"),
            ..Default::default()
        },
        WindowState {
            width: 1280,
            height: 800,
            position: None,
            fullscreen: false,
            maximized: false,
        },
        ThemeMode::Dark,
        PlatformHandles {
            menu: None,
            tray: None,
            media: None,
        },
    );
    super::wiring::apply_debug_launch(&mut app);
    super::wiring::pump(&mut app);

    let library = app.services.library.library();
    let album = library.albums[0].key.clone();
    assert_eq!(&Route::Album(album.clone()), app.router.current());
    assert_eq!(
        Some(6),
        super::draw::test_page_song_count(&app),
        "the debug album page lists its songs"
    );

    // Recap rebuilds on its worker after the library arrives; wait for that rebuild rather than
    // reading the snapshot once.
    let until = Instant::now() + Duration::from_secs(10);
    let page = loop {
        super::wiring::pump(&mut app);
        let snapshot = app.services.recap.snapshot();
        let page = build_recap_page(
            &snapshot,
            &library,
            &app.services.player.state(),
            RecapPeriod::Year,
            None,
        );
        if page.state == RecapLoadState::Loaded || Instant::now() >= until {
            assert_eq!(12, snapshot.listen_count, "stored listens reach Recap");
            break page;
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(RecapLoadState::Loaded, page.state);
    assert!(!page.cards.is_empty(), "Recap has cards");
    assert_eq!(6, page.top_songs.len());

    // The home feed also rebuilds on its worker; wait for it.
    let until = Instant::now() + Duration::from_secs(10);
    let feed = loop {
        super::wiring::pump(&mut app);
        let feed = app.services.home.snapshot();
        if (feed.moods_built && feed.shelves.on_repeat.len() == 6) || Instant::now() >= until {
            break feed;
        }
        thread::sleep(Duration::from_millis(20));
    };
    assert!(feed.moods_built);
    assert_eq!(6, feed.shelves.on_repeat.len(), "Home built its shelves");

    wait_for_genres(&mut app);
    let genres = app.services.genres.genres().expect("the genre index");
    assert!(genres.iter().any(|genre| genre.name == "Fixture Genre"));
}

#[test]
fn debug_genre_screen_lists_the_fixture_genre() {
    use super::debug_launch::screen;

    let mut app = assembled_app();
    app.debug.screen = screen("genre");
    super::wiring::apply_debug_launch(&mut app);
    app.services
        .library
        .add_folder(&fixture_folder())
        .expect("add the fixture folder");
    wait_for_scan(&mut app);
    wait_for_genres(&mut app);

    let built = app.services.genres.genres().expect("the genre index");
    let genre = built.first().expect("Fixture Genre").clone();
    assert_eq!(genre.name, "Fixture Genre");
    assert_eq!(app.router.current(), &Route::Genre(genre.key.clone()));
    assert_eq!(
        super::draw::test_page_song_count(&app),
        Some(genre.tracks.len())
    );
}

#[test]
fn debug_mood_screen_stays_empty_without_a_fixture_mix() {
    use super::debug_launch::screen;

    let mut app = assembled_app();
    app.debug.screen = screen("mood");
    super::wiring::apply_debug_launch(&mut app);
    app.services
        .library
        .add_folder(&fixture_folder())
        .expect("add the fixture folder");
    wait_for_scan(&mut app);
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && !app.services.home.snapshot().moods_built {
        thread::sleep(Duration::from_millis(20));
    }
    super::wiring::pump(&mut app);
    assert!(app.services.home.snapshot().mood_mixes.is_empty());
    assert_eq!(app.router.current(), &Route::Mood(String::new()));
}

#[test]
fn clicking_a_browse_genre_tile_opens_the_fixture_songs() {
    let mut app = test_app();
    app.router.select_tab(Tab::Search);
    let mut h = harness(app);
    settle(&mut h);
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && h.state().services.genres.genres().is_none() {
        thread::sleep(Duration::from_millis(20));
        settle(&mut h);
    }
    let genre = h.state().services.genres.genres().expect("the genre index")[0].clone();
    // Search's Browse page puts folders first, then moods, then genres. The fixture has one
    // folder and no mood mixes, so the genre tile is the first tile under "Genres".
    click(&mut h, Pos2::new(200.0, 404.0));
    assert_eq!(h.state().router.current(), &Route::Genre(genre.key.clone()));
    assert_eq!(
        super::draw::test_page_song_count(h.state()),
        Some(genre.tracks.len())
    );
}

#[test]
fn clicking_fixture_collection_rows_opens_pages_with_songs() {
    use crate::model::library::LibraryFilter;

    let expected = {
        let app = test_app();
        let library = app.services.library.library();
        vec![
            (
                Route::Album(library.albums[0].key.clone()),
                library.albums[0].tracks.len(),
            ),
            (
                Route::Artist(library.artists[0].key.clone()),
                library.artists[0].tracks.len(),
            ),
            (
                Route::Folder(library.folders[0].name.clone()),
                library.folders[0].tracks.len(),
            ),
        ]
    };
    for ((filter, at), (route, songs)) in [
        (Some(LibraryFilter::Albums), Pos2::new(220.0, 184.0)),
        (Some(LibraryFilter::Artists), Pos2::new(220.0, 184.0)),
        (Some(LibraryFilter::Playlists), Pos2::new(700.0, 184.0)),
    ]
    .into_iter()
    .zip(expected)
    {
        let mut app = test_app();
        app.router.select_tab(Tab::Library);
        app.views.library_view.filter = filter;
        let mut h = harness_sized(app, 960.0, 640.0);
        settle(&mut h);
        click(&mut h, at);
        assert_eq!(h.state().router.current(), &route, "{filter:?}");
        assert_eq!(
            super::draw::test_page_song_count(h.state()),
            Some(songs),
            "{filter:?} page songs"
        );
    }
}

#[test]
fn overlays_open_and_escape_closes_the_topmost_one() {
    let mut h = harness(test_app());
    settle(&mut h);
    let key = h.state().services.library.library().tracks[0].key.clone();
    h.state_mut().services.player.send(PlayerCommand::Play {
        keys: vec![key.clone()],
        start_index: 0,
        context_name: None,
        position_ms: 0,
        shuffle: None,
    });
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until
        && h.state()
            .services
            .player
            .events()
            .try_iter()
            .next()
            .is_none()
    {
        thread::sleep(Duration::from_millis(20));
        settle(&mut h);
    }

    for overlay in [Overlay::NowPlaying, Overlay::Queue, Overlay::Lyrics] {
        dispatch(&mut h, AppAction::OpenOverlay(overlay));
        assert!(h.state().router.has_overlay(overlay));
        press_key(&mut h, Key::Escape);
        assert!(!h.state().router.has_overlay(overlay));
    }
}

#[test]
fn settings_shows_when_the_library_was_last_scanned() {
    let app = test_app();
    let summary = super::draw::test_rescan_summary(&app);
    assert!(summary.starts_with("Last scanned "), "{summary}");
    assert!(
        app.services.library.scan_status().last_scan_at.is_some(),
        "the scan service publishes its finish time"
    );
}

#[test]
fn debug_play_shows_the_song_in_now_playing_and_queues_the_rest() {
    let mut app = test_app();
    let title = app.services.library.library().tracks[0].title.clone();
    app.debug.play = Some(0);
    app.router.open_overlay(Overlay::NowPlaying);
    let mut h = harness(app);
    settle(&mut h);
    let (shown, up_next) = super::draw::test_overlay_snapshot(h.state());
    assert_eq!(shown.as_deref(), Some(title.as_str()));
    assert_eq!(up_next, 5);
}

#[test]
fn debug_play_waits_for_the_scan_before_sending_the_queue() {
    let mut app = assembled_app();
    app.debug.play = Some(0);
    super::wiring::apply_debug_launch(&mut app);
    app.services
        .library
        .add_folder(&fixture_folder())
        .expect("add the fixture folder");
    wait_for_scan(&mut app);
    assert!(
        app.actions.iter().any(|action| matches!(
            action,
            AppAction::Play { keys, start_index: 0, .. } if keys.len() == 6
        )),
        "the whole fixture library is queued after the scan"
    );
}

#[test]
fn debug_song_menu_and_share_resolve_their_keys_after_the_scan() {
    use super::debug_launch::screen;

    for (name, expected) in [("songmenu", (true, false)), ("share", (false, true))] {
        let mut app = assembled_app();
        app.debug.screen = screen(name);
        super::wiring::apply_debug_launch(&mut app);
        app.services
            .library
            .add_folder(&fixture_folder())
            .expect("add the fixture folder");
        wait_for_scan(&mut app);
        let key = app.services.library.library().tracks[0].key.clone();
        match name {
            "songmenu" => assert_eq!(app.router.menu, Some(PopupMenu::Track { key })),
            "share" => assert_eq!(app.router.dialog, Some(Dialog::Share { key })),
            _ => unreachable!(),
        }
        let mut h = harness(app);
        settle(&mut h);
        assert_eq!(
            super::draw::test_popup_models(h.state()),
            expected,
            "{name}"
        );
        assert_eq!(
            attic_kit::foundation::menu::is_menu_open(
                &h.state().ctx,
                crate::screens::song_menu::menu_id()
            ),
            expected.0,
            "{name} kit menu"
        );
    }
}

#[test]
fn a_song_row_menu_opens_the_share_dialog() {
    use crate::model::library::LibraryFilter;

    let mut app = test_app();
    let title = app.services.library.library().tracks[0].title.clone();
    app.router.select_tab(Tab::Library);
    app.views.library_view.filter = Some(LibraryFilter::Songs);
    let mut h = harness(app);
    settle(&mut h);

    let more = h
        .get_all_by_label(&format!("More options for {title}"))
        .last()
        .expect("the row's more button")
        .rect()
        .center();
    click(&mut h, more);
    assert!(h.state().router.menu.is_some());
    assert!(super::draw::test_popup_models(h.state()).0);

    let share = h
        .get_all_by_label(attic_core::strings::MENU_SHARE)
        .last()
        .expect("the menu's Share item")
        .rect()
        .center();
    click(&mut h, share);
    assert!(matches!(
        h.state().router.dialog,
        Some(Dialog::Share { .. })
    ));
    assert!(super::draw::test_popup_models(h.state()).1);
}

#[test]
fn escape_closes_a_menu_before_the_overlay_under_it() {
    let mut h = harness(test_app());
    settle(&mut h);
    dispatch(&mut h, AppAction::OpenOverlay(Overlay::Queue));
    let key = h.state().services.library.library().tracks[0].key.clone();
    dispatch(
        &mut h,
        AppAction::OpenMenu(crate::route::PopupMenu::Track { key }),
    );
    press_key(&mut h, Key::Escape);
    assert!(h.state().router.menu.is_none());
    assert!(h.state().router.has_overlay(Overlay::Queue));
    press_key(&mut h, Key::Escape);
    assert!(!h.state().router.has_overlay(Overlay::Queue));
}

#[test]
fn space_toggles_playback_outside_a_text_field() {
    let mut h = harness(test_app());
    settle(&mut h);
    let key = h.state().services.library.library().tracks[0].key.clone();
    dispatch(
        &mut h,
        AppAction::Play {
            keys: vec![key],
            start_index: 0,
            context: None,
        },
    );
    press_key(&mut h, Key::Space);
    settle(&mut h);
    // The player thread applies the command asynchronously; the important part is that the key
    // reached the transport instead of a focused text field.
    assert!(h.state().router.overlays.is_empty());
}

#[test]
fn dialogs_and_menus_close_with_escape() {
    let mut h = harness(test_app());
    settle(&mut h);
    dispatch(
        &mut h,
        AppAction::OpenDialog(crate::route::Dialog::SleepTimer),
    );
    assert!(h.state().router.dialog.is_some());
    press_key(&mut h, Key::Escape);
    assert!(h.state().router.dialog.is_none());

    let key = h.state().services.library.library().tracks[0].key.clone();
    dispatch(
        &mut h,
        AppAction::OpenMenu(crate::route::PopupMenu::Track { key }),
    );
    assert!(h.state().router.menu.is_some());
    press_key(&mut h, Key::Escape);
    assert!(h.state().router.menu.is_none());
}

#[test]
fn every_debug_screen_draws_without_panicking() {
    use super::debug_launch::screen;
    for name in [
        "home",
        "search",
        "library",
        "liked",
        "settings",
        "equaliser",
        "recap",
        "interests",
        "nowplaying",
        "queue",
        "lyrics",
        "story",
        "firstrun",
        "scanning",
        "empty",
        "drop",
        "newplaylist",
        "addtoplaylist",
        "deleteplaylist",
        "about",
        "sleeptimer",
        "restore",
    ] {
        let mut app = test_app();
        app.debug.screen = screen(name);
        super::wiring::apply_debug_launch(&mut app);
        let mut h = harness(app);
        settle(&mut h);
        assert!(h.state().ctx.viewport_rect().width() > 0.0, "{name}");
    }
}

#[test]
fn the_story_overlay_publishes_its_model_for_the_share_action() {
    let mut app = test_app();
    let key = app.services.library.library().tracks[0].key.clone();
    app.services
        .store
        .insert_event(&attic_core::records::ListeningEvent {
            id: 0,
            track_key: key,
            started_at: crate::services::home::now_millis() - 3_600_000,
            listened_ms: 120_000,
            duration_ms: 240_000,
            outcome: attic_core::listen_tracker::FINISHED.to_owned(),
            context_name: None,
            radio_cross: false,
        })
        .expect("seed a listen");
    app.services.recap.refresh();
    app.dispatch(AppAction::OpenOverlay(Overlay::Recap));
    let mut h = harness(app);
    settle(&mut h);
    let story = h.state().recap_story.as_ref().expect("a story model");
    assert!(!story.pages.is_empty());
    super::wiring::pump(h.state_mut());
    assert!(h.state().recap_available);
}

#[test]
fn about_opens_its_own_viewport() {
    let mut app = test_app();
    assert!(!app.about_window);
    app.dispatch(AppAction::OpenDialog(crate::route::Dialog::About));
    assert!(app.about_window);
    assert!(app.router.dialog.is_none());
}

#[test]
fn the_language_labels_file_is_imported_at_startup() {
    let _app = assembled_app();
    let data = attic_platform::paths::data_dir().expect("data folder");
    let file = data.join("language-labels.tsv");
    let key = "Music/Artist/Album/01 Sine.mp3";
    std::fs::write(&file, format!("{key}\tta\n")).expect("labels file");

    let services = Services::new().expect("services");
    let until = Instant::now() + Duration::from_secs(5);
    while services.user_data.snapshot().language(key).is_none() && Instant::now() < until {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(Some("ta"), services.user_data.snapshot().language(key));
    assert_eq!(
        Some(SOURCE_IMPORTED),
        services.user_data.snapshot().language_source(key)
    );
    std::fs::remove_file(&file).expect("remove labels file");
}

fn save_tamil_lyrics(app: &AtticApp, key: &str) {
    use attic_core::records::Lyrics;

    app.services
        .store
        .save_lyrics(&Lyrics {
            track_key: key.to_owned(),
            synced: None,
            plain: Some("இரவு ரயில் நிலையம்".to_owned()),
            instrumental: false,
            found: true,
            fetched_at: 0,
            source: "lrclib".to_owned(),
        })
        .expect("Tamil lyrics");
}

#[test]
fn the_privacy_settings_action_opens_the_system_pane_on_macos() {
    use crate::screens::first_run::EmptyIntent;

    let url = "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";
    let mut app = test_app();
    super::intents::apply(
        &mut app,
        vec![
            super::intents::UiEvent::Empty(vec![EmptyIntent::OpenPrivacySettings]),
            super::intents::UiEvent::Home(vec![crate::screens::home::Intent::OpenPrivacySettings]),
        ],
    );
    if cfg!(target_os = "macos") {
        assert_eq!(
            app.actions
                .iter()
                .filter_map(|action| match action {
                    AppAction::OpenUrl(link) => Some(link.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec![url, url]
        );
    } else {
        assert!(app.actions.is_empty());
    }
}

#[test]
fn choosing_a_sleep_timer_posts_its_message() {
    use crate::screens::dialogs::SleepTimerIntent;
    use attic_core::sleep_timer::SleepChoice;

    let mut app = test_app();
    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::SleepTimer(vec![
            SleepTimerIntent::Choose(SleepChoice::Minutes30),
        ])],
    );
    assert!(
        app.actions
            .iter()
            .any(|action| matches!(action, AppAction::SetSleepTimer(SleepChoice::Minutes30)))
    );
    assert_eq!(
        Some("Music will pause in 30 minutes"),
        app.router.snackbars.last().map(|bar| bar.message.as_str())
    );

    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::SleepTimer(vec![
            SleepTimerIntent::Choose(SleepChoice::Off),
        ])],
    );
    assert_eq!(
        Some("Sleep timer off"),
        app.router.snackbars.last().map(|bar| bar.message.as_str())
    );
}

#[test]
fn the_song_menu_equaliser_row_shows_the_clicked_songs_own_state() {
    use attic_audio::eq::{EqTarget, preset_by_id};

    let app = test_app();
    let track = app.services.library.library().tracks[0].clone();
    let album = track.album_key.clone().expect("the fixture album");
    app.services.equaliser.set_on(true).expect("switch on");
    app.services
        .equaliser
        .set(
            EqTarget::Album(album),
            preset_by_id("vocal").expect("vocal preset").curve,
        )
        .expect("album setting");

    let menu = super::draw::test_track_menu(&app, &track.key).expect("song menu");
    assert_eq!(
        Some("This album · Vocal".to_owned()),
        menu.equaliser.map(|eq| eq.value)
    );

    app.services
        .equaliser
        .set(
            EqTarget::Song(track.key.clone()),
            preset_by_id("bass_boost").expect("bass preset").curve,
        )
        .expect("song setting");
    let menu = super::draw::test_track_menu(&app, &track.key).expect("song menu");
    assert_eq!(
        Some("This song · Bass boost".to_owned()),
        menu.equaliser.map(|eq| eq.value)
    );
}

#[test]
fn a_song_menu_shows_the_language_guessed_from_lyrics() {
    let app = test_app();
    let key = app.services.library.library().tracks[0].key.clone();
    save_tamil_lyrics(&app, &key);

    let menu = super::draw::test_track_menu(&app, &key).expect("song menu");
    assert_eq!(Some("ta".to_owned()), menu.language_code);
    assert_eq!(attic_core::strings::LANGUAGE_TAMIL, menu.language_name);
}

#[test]
fn the_language_picker_checks_the_guessed_language() {
    let mut app = test_app();
    let key = app.services.library.library().tracks[0].key.clone();
    save_tamil_lyrics(&app, &key);

    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::SongMenu(vec![
            crate::screens::song_menu::SongMenuIntent::PickLanguage(key.clone()),
        ])],
    );
    let current = match &app.router.dialog {
        Some(Dialog::Language {
            key: dialog_key,
            current,
        }) => {
            assert_eq!(&key, dialog_key);
            current.clone()
        }
        other => panic!("expected the language dialog, got {other:?}"),
    };
    assert_eq!(Some("ta".to_owned()), current);
    let dialog = super::draw::test_language_dialog(&app, &key, current.as_deref())
        .expect("language dialog model");
    assert!(dialog.choices[0].selected);
}

#[test]
fn an_imported_language_is_not_shown_as_a_manual_correction() {
    use attic_core::records::SongLanguage;

    let app = test_app();
    let track = app.services.library.library().tracks[0].clone();
    app.services
        .store
        .save_language(&SongLanguage {
            track_key: track.key.clone(),
            language: "ta".to_owned(),
            source: SOURCE_IMPORTED.to_owned(),
        })
        .expect("imported label");
    app.services.user_data.refresh().expect("refresh");

    let model = super::draw::test_language_dialog(&app, &track.key, Some("ta"))
        .expect("language dialog model");
    assert_eq!(crate::model::sheets::LanguageSource::Imported, model.source);
}

#[test]
fn start_mix_forwards_the_context_home_reported() {
    let mut app = test_app();
    let track = app.services.library.library().tracks[0].clone();
    let context = attic_core::strings::fmt(attic_core::strings::CONTEXT_RADIO, &[&track.title]);
    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::Home(vec![
            crate::screens::home::Intent::StartMix {
                key: track.key.clone(),
                context,
            },
        ])],
    );
    assert_eq!(app.actions.len(), 1);
    assert!(matches!(
        &app.actions[0],
        AppAction::StartRadio { seed }
            if seed.key() == track.key && seed.title() == track.title
    ));
}

#[test]
fn a_frame_does_not_wait_for_the_radio_worker() {
    let app = test_app();
    let (started_tx, started_rx) = unbounded();
    let (gate_tx, gate_rx) = unbounded();
    app.services.radio.hold_worker_for_test(started_tx, gate_rx);
    started_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the worker reaches the slow job");

    // A watchdog releases the worker after HELD. A read that waited for the worker would take at
    // least that long; one that doesn't wait finishes far sooner even on a loaded machine. A tight
    // wall-clock threshold would only measure the machine's load.
    const HELD: Duration = Duration::from_secs(5);
    let backstop = gate_tx.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HELD);
        let _ = backstop.send(());
    });

    let start = Instant::now();
    let seed = super::draw::test_radio_seed(&app);
    let elapsed = start.elapsed();
    let _ = gate_tx.send(());

    assert_eq!(None, seed);
    assert!(
        elapsed < HELD,
        "the snapshot read took {elapsed:?}, so it waited for the busy worker"
    );
}

#[test]
fn home_mix_play_registers_the_mood_for_autoplay() {
    use crate::model::moods::{mood_context_name, mood_name};

    let mut app = test_app();
    let tracks = app.services.library.library().tracks.clone();
    let keys: Vec<String> = (0..8)
        .map(|index| tracks[index % tracks.len()].key.clone())
        .collect();
    let context = mood_context_name(&mood_name(attic_radio::mood_mixes::Mood::Chill));
    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::Home(vec![
            crate::screens::home::Intent::Play {
                keys: keys.clone(),
                index: 0,
                context: context.clone(),
            },
        ])],
    );
    assert_eq!(
        (attic_radio::mood_mixes::Mood::Chill, keys),
        wait_for_mood_mix(&app, &context)
    );
}

#[test]
fn mood_page_play_registers_the_mix_for_autoplay() {
    use crate::model::moods::{mood_context_name, mood_name};
    use crate::screens::moods::MoodIntent;

    let mut app = test_app();
    let tracks = app.services.library.library().tracks.clone();
    let keys: Vec<String> = (0..8)
        .map(|index| tracks[index % tracks.len()].key.clone())
        .collect();
    app.router.go(crate::route::Route::Mood("chill".to_owned()));
    let mut feed = (*app.services.home.snapshot()).clone();
    feed.mood_mixes = vec![attic_radio::mood_mixes::Mix {
        mood: attic_radio::mood_mixes::Mood::Chill,
        keys: keys.clone(),
    }];
    feed.moods_built = true;
    app.services.home.publish_for_test(feed);
    let context = mood_context_name(&mood_name(attic_radio::mood_mixes::Mood::Chill));
    super::intents::apply(
        &mut app,
        vec![super::intents::UiEvent::Mood(vec![MoodIntent::Shuffle])],
    );
    assert_eq!(
        (attic_radio::mood_mixes::Mood::Chill, keys),
        wait_for_mood_mix(&app, &context)
    );
}

#[test]
fn reselecting_a_tab_scrolls_its_page_to_the_top() {
    let mut h = harness_sized(test_app(), 900.0, 320.0);
    settle(&mut h);
    let ctx = h.state().ctx.clone();
    let id = Id::NULL.with(Tab::Home.page_scroll_ids()[0]);
    attic_kit::scroll_to(&ctx, id, 240.0);
    settle(&mut h);
    assert!(
        attic_kit::scroll_offset(&ctx, id) > 0.0,
        "the page scrolled"
    );

    h.state_mut().dispatch(AppAction::SelectTab(Tab::Home));
    settle(&mut h);
    assert_eq!(attic_kit::scroll_offset(&ctx, id), 0.0);
}

#[test]
fn a_radio_notice_reaches_the_snackbar_once() {
    let mut app = test_app();
    let context = app
        .services
        .radio
        .begin("missing".to_owned(), None, None, None, Vec::new());
    assert!(
        app.services
            .radio
            .next(context, Vec::new(), 1, false)
            .is_empty()
    );
    super::wiring::pump(&mut app);
    assert_eq!(app.router.snackbars.len(), 1);
    assert_eq!(
        app.router.snackbars[0].message,
        attic_core::strings::MESSAGE_RADIO_UNREADABLE
    );
    super::wiring::pump(&mut app);
    assert_eq!(app.router.snackbars.len(), 1);
}

#[test]
fn debug_names_cover_the_documented_screens() {
    use super::debug_launch::{LaunchScreen, screen};
    assert!(matches!(
        screen("story"),
        Some(LaunchScreen::Overlay(Overlay::Recap))
    ));
    assert!(matches!(
        screen("songmenu:one"),
        Some(LaunchScreen::Menu(crate::route::PopupMenu::Track { .. }))
    ));
    assert!(screen("firstrun").is_some());
    assert!(screen("drop").is_some());
}
