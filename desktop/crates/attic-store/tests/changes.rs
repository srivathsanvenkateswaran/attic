//! Notifications after commit, cascade deletes and use from several threads.

use std::path::{Path, PathBuf};

use attic_core::records::{
    EqPreset, EqSetting, History, ListeningEvent, LocalLyricsCheck, Lyrics, Playlist,
    PlaylistTrack, SavedQueue, SongAnalysis, SongLanguage, SongLoudness, SongMoods, SongStyles,
    SongTransitions,
};
use attic_store::{Change, open};

fn store() -> attic_store::Store {
    open(Path::new(":memory:")).unwrap()
}

macro_rules! changed {
    ($store:expr, $rx:expr, $expected:expr, $call:expr) => {{
        let result: attic_store::Result<_> = $call;
        result.unwrap();
        assert_eq!(Some($expected), $rx.try_recv().ok());
        assert!($rx.try_recv().is_err(), "a write sent more than one change");
    }};
}

fn lyrics(key: &str) -> Lyrics {
    Lyrics {
        track_key: key.into(),
        synced: None,
        plain: None,
        instrumental: false,
        found: true,
        fetched_at: 1,
        source: "lrclib".into(),
    }
}

fn event() -> ListeningEvent {
    ListeningEvent {
        id: 0,
        track_key: "a".into(),
        started_at: 1,
        listened_ms: 100,
        duration_ms: 200,
        outcome: "completed".into(),
        context_name: None,
        radio_cross: false,
    }
}

fn analysis() -> SongAnalysis {
    SongAnalysis {
        track_key: "a".into(),
        model_version: 1,
        embedding: Some(vec![1]),
        chroma: None,
        analyzed_at: 1,
        embedding_norm: Some(1.0),
    }
}

fn loudness() -> SongLoudness {
    SongLoudness {
        track_key: "a".into(),
        version: 1,
        integrated_lufs: Some(-9.0),
        sample_peak: None,
        measured_at: 1,
    }
}

fn transitions() -> SongTransitions {
    SongTransitions {
        track_key: "a".into(),
        version: 1,
        decoded_ms: Some(100),
        audio_start_ms: None,
        audio_end_ms: None,
        outro_start_ms: None,
        intro_bpm: None,
        intro_beat_ms: None,
        intro_beat_confidence: None,
        outro_bpm: None,
        outro_beat_ms: None,
        outro_beat_confidence: None,
        energy: None,
        key: None,
        key_confidence: None,
        intro_energy: None,
        outro_energy: None,
        measured_at: 1,
    }
}

fn eq_setting(scope: &str) -> EqSetting {
    EqSetting {
        scope: scope.into(),
        key: "a".into(),
        gains: "0".into(),
        saved_at: 1,
    }
}

#[test]
fn every_write_reports_its_table_once() {
    let store = store();
    let rx = store.subscribe();
    let playlist = Playlist {
        id: 0,
        name: "P".into(),
        created_at: 1,
    };
    let track = PlaylistTrack {
        playlist_id: 1,
        track_key: "a".into(),
        position: 0,
    };
    let language = SongLanguage {
        track_key: "a".into(),
        language: "en".into(),
        source: "manual".into(),
    };

    changed!(store, rx, Change::Lyrics, store.save_lyrics(&lyrics("a")));
    changed!(
        store,
        rx,
        Change::Lyrics,
        store.save_lyrics_many(&[lyrics("b")])
    );
    changed!(store, rx, Change::Lyrics, store.delete_lyrics("b"));
    changed!(
        store,
        rx,
        Change::Lyrics,
        store.save_local_lyrics_check(&LocalLyricsCheck {
            track_key: "a".into(),
            audio_modified_sec: 1,
            sidecar_modified_sec: None,
        })
    );

    changed!(
        store,
        rx,
        Change::Liked,
        store.like(&attic_core::records::Liked {
            track_key: "a".into(),
            liked_at: 1
        })
    );
    changed!(store, rx, Change::Liked, store.unlike("a"));
    changed!(store, rx, Change::Liked, store.insert_liked(&[]));

    changed!(
        store,
        rx,
        Change::Playlists,
        store.insert_playlist(&playlist)
    );
    changed!(store, rx, Change::Playlists, store.rename_playlist(1, "Q"));
    changed!(
        store,
        rx,
        Change::Playlists,
        store.insert_playlist_track(&track)
    );
    changed!(
        store,
        rx,
        Change::Playlists,
        store.insert_playlist_tracks(&[PlaylistTrack {
            track_key: "b".into(),
            ..track.clone()
        }])
    );
    changed!(
        store,
        rx,
        Change::Playlists,
        store.insert_playlist_tracks_if_absent(&[PlaylistTrack {
            track_key: "b".into(),
            ..track.clone()
        }])
    );
    store.playlist_keys(1).unwrap();
    assert!(rx.try_recv().is_err(), "reads must not notify");
    changed!(
        store,
        rx,
        Change::Playlists,
        store.reorder_playlist(1, &["b".into(), "a".into()])
    );
    changed!(
        store,
        rx,
        Change::Playlists,
        store.remove_playlist_track(1, "b")
    );
    changed!(store, rx, Change::Playlists, store.clear_playlist(1));
    changed!(store, rx, Change::Playlists, store.delete_playlist(1));

    changed!(store, rx, Change::History, store.record_play("a", 1));
    changed!(
        store,
        rx,
        Change::History,
        store.save_history(&[History {
            track_key: "a".into(),
            last_played_at: 1,
            play_count: 1
        }])
    );
    changed!(
        store,
        rx,
        Change::SavedQueue,
        store.save_queue(&SavedQueue {
            queue_keys: "a".into(),
            index: 0,
            position_ms: 0,
            repeat_mode: 0,
            shuffle: false,
            base_keys: None,
            context_name: None,
            radio_seed: None,
        })
    );

    changed!(
        store,
        rx,
        Change::ListeningEvents,
        store.insert_event(&event())
    );
    changed!(
        store,
        rx,
        Change::ListeningEvents,
        store.insert_events(&[event()])
    );

    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_analysis(&analysis())
    );
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_styles(&SongStyles {
            track_key: "a".into(),
            model_version: 1,
            top: vec![1]
        })
    );
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_song_analysis(Some(&analysis()), None, None, None)
    );
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_measured(&loudness(), &transitions())
    );
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_transitions(&transitions())
    );
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_loudness(&loudness())
    );
    changed!(store, rx, Change::Analysis, store.mark_norm_unknown("a"));
    changed!(
        store,
        rx,
        Change::Analysis,
        store.save_moods(&[SongMoods {
            track_key: "a".into(),
            version: 1,
            exact: true,
            scores: vec![1]
        }])
    );
    changed!(store, rx, Change::Analysis, store.delete_moods("a"));
    changed!(store, rx, Change::Analysis, store.forget_transitions("a"));

    changed!(store, rx, Change::Languages, store.save_language(&language));
    changed!(
        store,
        rx,
        Change::Languages,
        store.save_languages(&[language])
    );

    changed!(
        store,
        rx,
        Change::Equaliser,
        store.save_eq_setting(&eq_setting("song"))
    );
    changed!(
        store,
        rx,
        Change::Equaliser,
        store.insert_eq_settings_if_absent(&[eq_setting("album")])
    );
    changed!(
        store,
        rx,
        Change::Equaliser,
        store.delete_eq_setting("album", "a")
    );
    changed!(
        store,
        rx,
        Change::Equaliser,
        store.insert_eq_preset(&EqPreset {
            id: 0,
            name: "P".into(),
            gains: "0".into(),
            created_at: 1
        })
    );
    changed!(store, rx, Change::Equaliser, store.insert_eq_presets(&[]));
    changed!(store, rx, Change::Equaliser, store.rename_eq_preset(1, "Q"));
    changed!(store, rx, Change::Equaliser, store.delete_eq_preset(1));

    changed!(
        store,
        rx,
        Change::Settings,
        store.set_theme_mode(attic_store::settings::ThemeMode::Light)
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn reads_do_not_notify() {
    let store = store();
    let rx = store.subscribe();
    store.save_analysis(&analysis()).unwrap();
    assert_eq!(Some(Change::Analysis), rx.try_recv().ok());
    assert_eq!(vec!["a"], store.analyzed_keys(1).unwrap());
    assert!(store.lyrics("a").unwrap().is_none());
    assert!(store.playlists().unwrap().is_empty());
    assert!(store.history().unwrap().is_empty());
    assert!(store.all_events().unwrap().is_empty());
    assert!(store.eq_settings().unwrap().is_empty());
    assert!(store.has_user_data().unwrap());
    assert!(rx.try_recv().is_err());
}

#[test]
fn deleting_a_playlist_cascades_to_its_tracks() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    attic_store::schema::create(&conn).unwrap();
    assert!(attic_store::schema::foreign_keys_enabled(&conn).unwrap());

    let store = store();
    store
        .insert_playlist(&Playlist {
            id: 0,
            name: "P".into(),
            created_at: 1,
        })
        .unwrap();
    store
        .insert_playlist_tracks(&[
            PlaylistTrack {
                playlist_id: 1,
                track_key: "a".into(),
                position: 0,
            },
            PlaylistTrack {
                playlist_id: 1,
                track_key: "b".into(),
                position: 1,
            },
        ])
        .unwrap();
    assert_eq!(2, store.all_playlist_tracks().unwrap().len());
    store.delete_playlist(1).unwrap();
    assert!(store.playlists().unwrap().is_empty());
    assert!(store.all_playlist_tracks().unwrap().is_empty());
}

#[test]
fn failed_writes_do_not_notify_or_change_rows() {
    let store = store();
    let rx = store.subscribe();
    let first = Playlist {
        id: 5,
        name: "First".into(),
        created_at: 1,
    };
    store.insert_playlist(&first).unwrap();
    assert_eq!(Some(Change::Playlists), rx.try_recv().ok());
    assert!(
        store
            .insert_playlist(&Playlist {
                name: "Duplicate".into(),
                ..first
            })
            .is_err()
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(
        vec![5],
        store
            .playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn every_subscriber_gets_the_change_and_dropped_receivers_are_pruned() {
    let store = store();
    let first = store.subscribe();
    let second = store.subscribe();
    let third = store.subscribe();
    drop(third);
    store
        .like(&attic_core::records::Liked {
            track_key: "a".into(),
            liked_at: 1,
        })
        .unwrap();
    assert_eq!(Ok(Change::Liked), first.try_recv());
    assert_eq!(Ok(Change::Liked), second.try_recv());
}

#[test]
fn clones_share_the_database_and_are_safe_from_threads() {
    let store = store();
    let rx = store.subscribe();
    let threads: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|key| {
            let store = store.clone();
            std::thread::spawn(move || {
                store
                    .like(&attic_core::records::Liked {
                        track_key: key.into(),
                        liked_at: 1,
                    })
                    .unwrap();
                store.liked_keys().unwrap();
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let mut keys = store.liked_keys().unwrap();
    keys.sort();
    assert_eq!(vec!["a", "b", "c", "d"], keys);
    assert_eq!(
        4,
        rx.try_iter()
            .filter(|change| *change == Change::Liked)
            .count()
    );
}

#[test]
fn stores_opened_from_a_file_survive_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("attic.db");
    {
        let store = open(&path).unwrap();
        store
            .like(&attic_core::records::Liked {
                track_key: "a".into(),
                liked_at: 1,
            })
            .unwrap();
        store
            .set_music_folders(&[dir.path().to_path_buf()])
            .unwrap();
    }
    let store = open(&path).unwrap();
    assert_eq!(vec!["a"], store.liked_keys().unwrap());
    assert_eq!(
        vec![dir.path().to_path_buf()],
        store.music_folders().unwrap()
    );
    assert!(store.had_values_at_start());
}
