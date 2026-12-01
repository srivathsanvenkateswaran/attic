//! Headless frame tests for the three views: no panics, the expected intents from clicks, and
//! screenshots for design review. The screenshots need a GPU; without one the test says so.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::{Event, PointerButton, Pos2, RawInput, Rect, vec2};

use attic_core::backup::Interests;
use attic_core::models::{Library, Track};
use attic_kit::Scheme;
use attic_store::settings::{ThemeMode, TransitionMode};

use crate::model::settings::about;
use crate::model::settings::backup::BackupStatus;
use crate::model::settings::equaliser::EqualiserSettingsRow;
use crate::model::settings::licences;
use crate::model::settings::settings::{self as settings_model, SettingsInput, SettingsValues};
use crate::screens::NoCovers;
use crate::screens::shots::shoot;
use crate::services::analysis::{AnalysisSnapshot, AnalysisState};
use crate::services::library::{FolderState, ScanStatus};
use crate::services::lyrics::BulkStatus;

use super::{about as about_screen, licences as licence_screen, page};

/// Where rows landed on the last drawn frame, so click tests can aim at them.
pub(crate) mod probes {
    use std::cell::RefCell;

    use egui::Rect;

    thread_local! {
        static RECTS: RefCell<Vec<(&'static str, Rect)>> = const { RefCell::new(Vec::new()) };
    }

    pub fn clear() {
        RECTS.with(|rects| rects.borrow_mut().clear());
    }

    pub fn record(name: &'static str, rect: Rect) {
        RECTS.with(|rects| rects.borrow_mut().push((name, rect)));
    }

    pub fn rect(name: &'static str) -> Option<Rect> {
        RECTS.with(|rects| {
            rects
                .borrow()
                .iter()
                .rev()
                .find(|(label, _)| *label == name)
                .map(|(_, rect)| *rect)
        })
    }
}

fn ctx(dark: bool) -> egui::Context {
    let ctx = egui::Context::default();
    attic_kit::install(&ctx);
    attic_kit::set_app_scheme(&ctx, &Scheme::app(dark));
    ctx
}

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 1600.0))),
        events,
        ..RawInput::default()
    }
}

fn pointer(at: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(at),
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn galley_rows(shapes: &[egui::epaint::ClippedShape], text: &str) -> usize {
    fn visit(shapes: &[egui::epaint::Shape], text: &str, found: &mut Vec<usize>) {
        for shape in shapes {
            match shape {
                egui::epaint::Shape::Vec(nested) => visit(nested, text, found),
                egui::epaint::Shape::Text(candidate) if candidate.galley.job.text == text => {
                    found.push(candidate.galley.rows.len());
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    for clipped in shapes {
        visit(std::slice::from_ref(&clipped.shape), text, &mut found);
    }
    found
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no painted text for {text}"))
}

fn track(index: usize) -> Track {
    let name = format!("song-{index}");
    Track {
        key: format!("Music/{name}.mp3|{name}"),
        media_id: index as i64,
        title: name.clone(),
        artist: "Artist".to_owned(),
        artist_keys: Vec::new(),
        album: None,
        album_key: None,
        folder: None,
        track_number: None,
        duration_ms: 180_000,
        year: None,
        date_added_sec: 0,
        genre: None,
        composer: None,
        path: PathBuf::from(format!("/Users/me/Music/{name}.mp3")),
    }
}

fn settings_model() -> settings_model::SettingsState {
    let values = SettingsValues {
        theme_mode: ThemeMode::System,
        autoplay: true,
        volume_levelling: true,
        transitions: TransitionMode::Crossfade,
        crossfade_seconds: 6,
    };
    let folders = [
        FolderState {
            path: PathBuf::from("/Users/me/Music"),
            volume: String::new(),
            missing: false,
            denied: false,
            songs: 1204,
        },
        FolderState {
            path: PathBuf::from("/Volumes/Gone/Late Night"),
            volume: String::new(),
            missing: true,
            denied: false,
            songs: 0,
        },
    ];
    let scan = ScanStatus {
        running: false,
        files_seen: 1204,
        fraction: Some(1.0),
        ..ScanStatus::default()
    };
    let tracks: Vec<Track> = (0..69).map(track).collect();
    let saved: HashSet<String> = tracks
        .iter()
        .take(51)
        .map(|song| song.key.clone())
        .collect();
    let library = Library::new(tracks, Vec::new(), Vec::new(), Vec::new());
    let bulk = BulkStatus::default();
    let analysis = AnalysisSnapshot {
        state: AnalysisState::Running,
        done: 412,
        total: 1280,
        current: None,
        pause_reason: None,
    };
    let equaliser = EqualiserSettingsRow {
        on: true,
        preset_name: "Vocal".to_owned(),
        own_songs: 4,
        own_albums: 2,
    };
    let interests = Interests {
        moods: vec!["chill".to_owned(), "focus".to_owned()],
        genres: vec!["rock".to_owned(), "jazz".to_owned(), "pop".to_owned()],
        languages: vec!["ta".to_owned(), "en".to_owned()],
        updated_at: 1,
    };
    let backup = BackupStatus::Idle;
    let last_scan_at = jiff::civil::date(2026, 11, 26)
        .at(9, 41, 0, 0)
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .unwrap()
        .timestamp()
        .as_millisecond();
    settings_model::build(&SettingsInput {
        values: &values,
        folders: &folders,
        scan: &scan,
        library: &library,
        saved_lyrics: &saved,
        bulk_lyrics: &bulk,
        analysis: &analysis,
        equaliser: &equaliser,
        interests: &interests,
        backup: &backup,
        last_scan_at: Some(last_scan_at),
        home: Some(Path::new("/Users/me")),
    })
}

fn click_settings(name: &'static str) -> Vec<page::SettingsIntent> {
    let ctx = ctx(false);
    probes::clear();
    ctx.run_ui(input(Vec::new()), |ui| {
        ui.set_width(1280.0);
        let model = settings_model();
        let mut view = page::SettingsViewState::default();
        let _ = page::show(ui, &model, &NoCovers, &mut view);
    })
    .drop_without_applying_deltas();
    let rect = probes::rect(name).unwrap_or_else(|| panic!("no rect recorded for {name}"));
    let intents = RefCell::new(Vec::new());
    ctx.run_ui(
        input(pointer(Pos2::new(rect.center().x, rect.min.y + 32.0))),
        |ui| {
            ui.set_width(1280.0);
            let model = settings_model();
            let mut view = page::SettingsViewState::default();
            *intents.borrow_mut() = page::show(ui, &model, &NoCovers, &mut view);
        },
    )
    .drop_without_applying_deltas();
    intents.into_inner()
}

fn click_licence() -> Vec<licence_screen::LicenceIntent> {
    let ctx = ctx(false);
    let notices = licences::build();
    probes::clear();
    ctx.run_ui(input(Vec::new()), |ui| {
        ui.set_width(1280.0);
        let mut view = licence_screen::LicencesViewState::default();
        let _ = licence_screen::show(ui, &notices, &NoCovers, &mut view);
    })
    .drop_without_applying_deltas();
    let rect = probes::rect("licence-0").expect("first licence row");
    let intents = RefCell::new(Vec::new());
    ctx.run_ui(
        input(pointer(Pos2::new(rect.center().x, rect.min.y + 32.0))),
        |ui| {
            ui.set_width(1280.0);
            let mut view = licence_screen::LicencesViewState::default();
            *intents.borrow_mut() = licence_screen::show(ui, &notices, &NoCovers, &mut view);
        },
    )
    .drop_without_applying_deltas();
    intents.into_inner()
}

#[test]
fn the_settings_page_draws_from_its_model() {
    for dark in [false, true] {
        let ctx = ctx(dark);
        ctx.run_ui(input(Vec::new()), |ui| {
            ui.set_width(1280.0);
            let model = settings_model();
            let mut view = page::SettingsViewState::default();
            let intents = page::show(ui, &model, &NoCovers, &mut view);
            assert!(intents.is_empty());
            assert!(view.scroll_offset >= 0.0);
        })
        .drop_without_applying_deltas();
    }
}

#[test]
fn a_theme_segment_returns_the_theme_choice() {
    let intents = click_settings("theme-cell");
    assert!(
        intents.contains(&page::SettingsIntent::SetTheme(ThemeMode::Dark)),
        "{intents:?}"
    );
}

#[test]
fn a_switch_row_returns_the_new_value() {
    let intents = click_settings("volume-levelling");
    assert!(
        intents.contains(&page::SettingsIntent::SetVolumeLevelling(false)),
        "{intents:?}"
    );
}

#[test]
fn add_folder_returns_its_intent() {
    let intents = click_settings("add-folder");
    assert!(
        intents.contains(&page::SettingsIntent::AddFolder),
        "{intents:?}"
    );
}

#[test]
fn a_licence_row_opens_that_notice() {
    let intents = click_licence();
    assert!(
        intents.contains(&licence_screen::LicenceIntent::Open("attic".to_owned())),
        "{intents:?}"
    );
}

#[test]
fn the_about_row_wraps_its_description() {
    let ctx = ctx(false);
    let model = settings_model();
    let body = model.about.body.clone();
    let tall = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 4000.0))),
        ..RawInput::default()
    };
    let output = ctx.run_ui(tall, |ui| {
        ui.set_width(600.0);
        let mut view = page::SettingsViewState::default();
        let _ = page::show(ui, &model, &NoCovers, &mut view);
    });
    let shapes = output.shapes.clone();
    output.drop_without_applying_deltas();
    assert!(
        galley_rows(&shapes, &body) > 1,
        "the About description is cut to one line"
    );
}

#[test]
fn the_last_settings_row_has_room_under_it_when_scrolled_to_the_end() {
    let ctx = ctx(false);
    let window = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
        ..RawInput::default()
    };
    let model = settings_model();
    let mut view = page::SettingsViewState::default();
    // The scroll area clamps a too-large offset to the end of its content on the next frame.
    attic_kit::scroll_to(&ctx, page::scroll_id(), 1.0e6);
    for _ in 0..3 {
        probes::clear();
        ctx.run_ui(window.clone(), |ui| {
            let _ = page::show(ui, &model, &NoCovers, &mut view);
        })
        .drop_without_applying_deltas();
    }
    let last = probes::rect("licences").expect("the licences row");
    let gap = 800.0 - last.max.y;
    assert!(
        (gap - attic_kit::space::DOCK_CLEARANCE).abs() <= 0.5,
        "{gap} points between the last row and the window's bottom edge"
    );
}

#[test]
fn every_page_has_a_screenshot() {
    let model = settings_model();
    let notices = licences::build();
    let one = licences::build_detail(
        "attic",
        Some(vec![
            "GNU GENERAL PUBLIC LICENSE".to_owned(),
            "Version 3, 29 June 2007".to_owned(),
            "Copyright (C) 2007 Free Software Foundation, Inc.".to_owned(),
            "Everyone is permitted to copy and distribute verbatim copies of this license document, but changing it is not allowed.".to_owned(),
        ]),
    );
    let about = about::build("1.3.0");

    for dark in [false, true] {
        let mut top = page::SettingsViewState::default();
        let result = shoot("settings", 1280.0, 800.0, dark, |ui| {
            let _ = page::show(ui, &model, &NoCovers, &mut top);
        });
        report(result);

        let mut playback = page::SettingsViewState::default();
        playback.scroll_to = Some(page::SettingsAnchor::Playback);
        let result = shoot("settings-playback", 1280.0, 800.0, dark, |ui| {
            let _ = page::show(ui, &model, &NoCovers, &mut playback);
        });
        report(result);
    }

    let mut list = licence_screen::LicencesViewState::default();
    report(shoot("open-source-licences", 1280.0, 800.0, false, |ui| {
        let _ = licence_screen::show(ui, &notices, &NoCovers, &mut list);
    }));
    let mut detail = licence_screen::LicencesViewState::default();
    report(shoot("one-licence", 1280.0, 800.0, false, |ui| {
        let _ = licence_screen::show_detail(ui, &one, &NoCovers, &mut detail);
    }));

    for dark in [false, true] {
        let result = shoot("about-window", 360.0, 420.0, dark, |ui| {
            attic_kit::title_strip(ui);
            let _ = about_screen::show(ui, &about, &NoCovers);
        });
        report(result);
    }
}

fn report(result: Result<PathBuf, String>) {
    match result {
        Ok(path) => println!("screenshot: {}", path.display()),
        Err(message) => eprintln!("no GPU for screenshots here: {message}"),
    }
}
