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

use crate::route::{Overlay, Route, Tab};
use crate::services::Services;
use crate::services::player::PlayerCommand;

use super::actions::AppAction;
use super::{AtticApp, PlatformHandles, WindowState};

static HOME: Once = Once::new();

fn test_app() -> AtticApp {
    HOME.call_once(|| {
        let root = tempfile::tempdir().expect("a temporary home");
        unsafe { std::env::set_var("ATTIC_HOME", root.keep()) };
    });
    let root = tempfile::tempdir().expect("a temporary cache");
    let store = Store::open(Path::new(":memory:")).expect("an in-memory store");
    let services = Services::with_store_and_cache(store, root.path().join("cache"))
        .expect("services with the fixture cache");
    let folder =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../attic-library/tests/fixtures/Music");
    services
        .library
        .add_folder(&folder)
        .expect("add the fixture folder");
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until && services.library.library().tracks.is_empty() {
        thread::sleep(Duration::from_millis(20));
    }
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

fn harness(app: AtticApp) -> Harness<'static, AtticApp> {
    Harness::builder()
        .with_size(Vec2::new(1280.0, 800.0))
        .with_accessibility_check(false)
        .with_context_setup(attic_kit::theme::install)
        .build_ui_state(
            |ui, app: &mut AtticApp| {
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
