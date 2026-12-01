//! Android's AppSettings defaults and keys, the TransitionSetting cases, and desktop settings.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use attic_store::settings::{
    CROSSFADE_CHOICES, DEFAULT_CROSSFADE_SECONDS, Interests, ThemeMode, TransitionMode,
    TransitionSetting, WindowSize,
};
use attic_store::{Change, Store, open};

fn store() -> Store {
    open(Path::new(":memory:")).unwrap()
}

fn raw_rows(path: &Path) -> BTreeMap<String, String> {
    let conn = rusqlite::Connection::open(path).unwrap();
    let mut statement = conn.prepare("SELECT key, value FROM settings").unwrap();
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    rows.collect::<rusqlite::Result<BTreeMap<_, _>>>().unwrap()
}

#[test]
fn new_install_defaults_match_app_settings_kt() {
    let store = store();
    assert_eq!(None, store.onboarding_done().unwrap());
    assert!(!store.had_values_at_start());
    assert_eq!(ThemeMode::Dark, store.theme_mode().unwrap());
    assert!(store.autoplay().unwrap());
    assert!(store.volume_levelling().unwrap());
    assert_eq!(TransitionMode::Off, store.transition_mode().unwrap());
    assert_eq!(
        DEFAULT_CROSSFADE_SECONDS,
        store.crossfade_seconds().unwrap()
    );
    assert_eq!(
        TransitionSetting::new_install(),
        store.transition_setting().unwrap()
    );
    assert!(!store.equaliser_on().unwrap());
    assert_eq!("", store.equaliser_default().unwrap());
    assert_eq!(Interests::default(), store.interests().unwrap());
    assert!(store.interests().unwrap().is_unset());
    assert!(!store.mood_prompt_dismissed().unwrap());
    assert!(store.music_folders().unwrap().is_empty());
    assert_eq!(None, store.window_size().unwrap());
    assert_eq!(1.0, store.volume().unwrap());
}

#[test]
fn transition_setting_cases_match_the_kotlin_test() {
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Off,
            seconds: 6
        },
        TransitionSetting::read(None, 0)
    );
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Crossfade,
            seconds: 8
        },
        TransitionSetting::read(None, 8)
    );
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Smart,
            seconds: 4
        },
        TransitionSetting::read(Some("Smart"), 4)
    );
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Off,
            seconds: 10
        },
        TransitionSetting::read(Some("Off"), 10)
    );
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Crossfade,
            seconds: 6
        },
        TransitionSetting::read(Some("Blend"), 7)
    );
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Off,
            seconds: 6
        },
        TransitionSetting::read(Some("Gone"), 0)
    );
    for choice in CROSSFADE_CHOICES {
        assert_eq!(choice, TransitionSetting::read(None, choice).seconds);
    }
}

#[test]
fn transition_setters_keep_the_other_value_and_notify() {
    let store = store();
    let rx = store.subscribe();
    store.set_transition_mode(TransitionMode::Smart).unwrap();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    assert_eq!(TransitionMode::Smart, store.transition_mode().unwrap());
    assert_eq!(6, store.crossfade_seconds().unwrap());

    store.set_crossfade_seconds(8).unwrap();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    assert_eq!(TransitionMode::Smart, store.transition_mode().unwrap());
    assert_eq!(8, store.crossfade_seconds().unwrap());

    // An unoffered length is still written, exactly as Kotlin does. A fresh transition read
    // applies the offered-length check and reports six seconds.
    store.set_crossfade_seconds(7).unwrap();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    assert_eq!(7, store.crossfade_seconds().unwrap());
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Smart,
            seconds: 6
        },
        store.transition_setting().unwrap()
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn settings_round_trip() {
    let store = store();
    let rx = store.subscribe();
    store.set_onboarding_done(true).unwrap();
    assert_eq!(Some(true), store.onboarding_done().unwrap());
    store.onboarding_done().unwrap();
    store.had_values_at_start();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_theme_mode(ThemeMode::System).unwrap();
    assert_eq!(ThemeMode::System, store.theme_mode().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_autoplay(false).unwrap();
    assert!(!store.autoplay().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_volume_levelling(false).unwrap();
    assert!(!store.volume_levelling().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_equaliser_on(true).unwrap();
    assert!(store.equaliser_on().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_equaliser_default("0,1.5,3").unwrap();
    assert_eq!("0,1.5,3", store.equaliser_default().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.dismiss_mood_prompt().unwrap();
    assert!(store.mood_prompt_dismissed().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    let interests = Interests {
        moods: vec!["calm".into(), "focus".into()],
        genres: vec!["jazz".into()],
        languages: vec!["ta".into(), "en".into()],
        updated_at: 123,
    };
    store.set_interests(&interests).unwrap();
    assert_eq!(interests, store.interests().unwrap());
    assert!(!store.interests().unwrap().is_empty());
    assert!(!store.interests().unwrap().is_unset());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    assert!(rx.try_recv().is_err());
}

#[test]
fn unchanged_equaliser_values_are_not_written() {
    let store = store();
    let rx = store.subscribe();
    store.set_equaliser_on(false).unwrap();
    assert!(rx.try_recv().is_err());
    store.set_equaliser_default("").unwrap();
    assert!(rx.try_recv().is_err());

    store.set_equaliser_on(true).unwrap();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    store.set_equaliser_on(true).unwrap();
    assert!(rx.try_recv().is_err());
    store.set_equaliser_default("flat").unwrap();
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    store.set_equaliser_default("flat").unwrap();
    assert!(rx.try_recv().is_err());
}

#[test]
fn desktop_settings_round_trip() {
    let store = store();
    let rx = store.subscribe();
    let folders = vec![
        PathBuf::from("/Users/me/Music"),
        PathBuf::from("/Volumes/Music"),
    ];
    store.set_music_folders(&folders).unwrap();
    assert_eq!(folders, store.music_folders().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    let size = WindowSize {
        width: 1280,
        height: 800,
    };
    store.set_window_size(size).unwrap();
    assert_eq!(Some(size), store.window_size().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());

    store.set_volume(0.25).unwrap();
    assert_eq!(0.25, store.volume().unwrap());
    assert_eq!(Some(Change::Settings), rx.try_recv().ok());
    store.set_volume(2.0).unwrap();
    assert_eq!(1.0, store.volume().unwrap());
    store.set_volume(-1.0).unwrap();
    assert_eq!(0.0, store.volume().unwrap());
    store.set_volume(f64::NAN).unwrap();
    assert_eq!(1.0, store.volume().unwrap());
}

#[test]
fn music_folders_simplify_windows_paths_on_load() {
    let store = store();
    store
        .set_music_folders(&[
            PathBuf::from(r"\\?\D:\Music"),
            PathBuf::from(r"\\?\UNC\server\share\Offline"),
            PathBuf::from("/Users/me/Music"),
        ])
        .unwrap();
    assert_eq!(
        store.music_folders().unwrap(),
        vec![
            PathBuf::from(r"D:\Music"),
            PathBuf::from(r"\\server\share\Offline"),
            PathBuf::from("/Users/me/Music"),
        ]
    );
}

#[test]
fn settings_use_the_android_key_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("attic.db");
    let store = open(&path).unwrap();
    store.set_onboarding_done(true).unwrap();
    store.set_theme_mode(ThemeMode::Light).unwrap();
    store.set_autoplay(false).unwrap();
    store.set_volume_levelling(false).unwrap();
    store.set_transition_mode(TransitionMode::Smart).unwrap();
    store.set_crossfade_seconds(8).unwrap();
    store.set_equaliser_on(true).unwrap();
    store.set_equaliser_default("0,1,2").unwrap();
    store
        .set_interests(&Interests {
            moods: vec!["calm".into(), "focus".into()],
            genres: vec!["jazz".into()],
            languages: vec!["ta".into(), "en".into()],
            updated_at: 123,
        })
        .unwrap();
    store.dismiss_mood_prompt().unwrap();
    store
        .set_music_folders(&[PathBuf::from("/Users/me/Music")])
        .unwrap();
    store
        .set_window_size(WindowSize {
            width: 1280,
            height: 800,
        })
        .unwrap();
    store.set_volume(0.5).unwrap();
    drop(store);

    let rows = raw_rows(&path);
    let expected = BTreeMap::from([
        ("autoplay".to_string(), "false".to_string()),
        ("crossfade_seconds".to_string(), "8".to_string()),
        ("equaliser_default".to_string(), "0,1,2".to_string()),
        ("equaliser_on".to_string(), "true".to_string()),
        ("interest_genres".to_string(), "jazz".to_string()),
        ("interest_languages".to_string(), "ta\u{001F}en".to_string()),
        (
            "interest_moods".to_string(),
            "calm\u{001F}focus".to_string(),
        ),
        ("interests_updated_at".to_string(), "123".to_string()),
        ("mood_prompt_dismissed".to_string(), "true".to_string()),
        (
            "music_folders".to_string(),
            "[\"/Users/me/Music\"]".to_string(),
        ),
        ("onboarding_done".to_string(), "true".to_string()),
        ("theme".to_string(), "Light".to_string()),
        ("transitions".to_string(), "Smart".to_string()),
        ("volume".to_string(), "0.5".to_string()),
        ("volume_levelling".to_string(), "false".to_string()),
        (
            "window_size".to_string(),
            "{\"width\":1280,\"height\":800}".to_string(),
        ),
    ]);
    assert_eq!(expected, rows);
    assert!(!rows.contains_key("ui_style"));
}

#[test]
fn saved_values_that_no_longer_parse_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("attic.db");
    open(&path).unwrap();
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO settings (key, value) VALUES \
             ('theme', 'Classic'), ('transitions', 'Blend'), ('crossfade_seconds', '99'), \
             ('autoplay', 'maybe'), ('volume_levelling', 'maybe'), ('equaliser_on', 'maybe'), \
             ('onboarding_done', 'perhaps'), ('interests_updated_at', 'wrong'), \
             ('interest_moods', 'a\u{001F}\u{001F}b'), ('volume', '9')",
        )
        .unwrap();
    }
    let store = open(&path).unwrap();
    assert_eq!(ThemeMode::Dark, store.theme_mode().unwrap());
    assert_eq!(
        TransitionSetting {
            mode: TransitionMode::Crossfade,
            seconds: 6
        },
        store.transition_setting().unwrap()
    );
    assert!(store.autoplay().unwrap());
    assert!(store.volume_levelling().unwrap());
    assert!(!store.equaliser_on().unwrap());
    assert_eq!(None, store.onboarding_done().unwrap());
    assert_eq!(
        vec!["a".to_string(), "b".to_string()],
        store.interests().unwrap().moods
    );
    assert_eq!(1.0, store.volume().unwrap());
}

#[test]
fn had_values_at_start_only_counts_values_other_than_onboarding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("attic.db");
    {
        let store = open(&path).unwrap();
        assert!(!store.had_values_at_start());
        store.set_onboarding_done(true).unwrap();
    }
    let store = open(&path).unwrap();
    assert!(!store.had_values_at_start());
    store.set_theme_mode(ThemeMode::Light).unwrap();
    drop(store);
    assert!(open(&path).unwrap().had_values_at_start());
}
