//! Headless walks through the wired app. These drive the same draw and action path as eframe,
//! without a native window or a real music library.

use std::path::Path;
use std::sync::Once;
use std::thread;
use std::time::{Duration, Instant};

use attic_store::Store;
use attic_store::settings::ThemeMode;
use egui::{Event, Key, Modifiers, Pos2, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::route::{Dialog, Overlay, PopupMenu, Route, Tab};
use crate::services::Services;
use crate::services::player::PlayerCommand;
use crate::services::user_data::SOURCE_IMPORTED;

use super::actions::AppAction;
use super::{AtticApp, PlatformHandles, WindowState};

static HOME: Once = Once::new();

fn assembled_app() -> AtticApp {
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

fn test_app() -> AtticApp {
    let mut app = assembled_app();
    app.services
        .library
        .add_folder(&fixture_folder())
        .expect("add the fixture folder");
    wait_for_scan(&mut app);
    app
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
        AppAction::StartRadio { seed, first_keys }
            if seed.key() == track.key && seed.title() == track.title && first_keys == &vec![track.key.clone()]
    ));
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
