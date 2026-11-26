//! A write and a read for every table, including nulls, blobs, booleans and generated ids.

use std::path::Path;

use attic_core::records::{
    EqPreset, EqSetting, History, ListenRow, ListeningEvent, LocalLyricsCheck, Lyrics, Playlist,
    PlaylistTrack, SavedQueue, SongAnalysis, SongLanguage, SongLoudness, SongMoods, SongStyles,
    SongTransitions,
};
use attic_store::open;

fn store() -> attic_store::Store {
    open(Path::new(":memory:")).unwrap()
}

fn lyrics(key: &str, found: bool) -> Lyrics {
    Lyrics {
        track_key: key.to_string(),
        synced: Some("[00:01.00]hello".to_string()),
        plain: Some("hello".to_string()),
        instrumental: false,
        found,
        fetched_at: 42,
        source: "lrclib".to_string(),
    }
}

fn event(id: i64, key: &str, started: i64) -> ListeningEvent {
    ListeningEvent {
        id,
        track_key: key.to_string(),
        started_at: started,
        listened_ms: 120_000,
        duration_ms: 180_000,
        outcome: "completed".to_string(),
        context_name: Some("mix".to_string()),
        radio_cross: true,
    }
}

fn transitions(key: &str, version: i32) -> SongTransitions {
    SongTransitions {
        track_key: key.to_string(),
        version,
        decoded_ms: Some(240_000),
        audio_start_ms: Some(120),
        audio_end_ms: Some(239_000),
        outro_start_ms: Some(220_000),
        intro_bpm: Some(128.5),
        intro_beat_ms: Some(500),
        intro_beat_confidence: Some(0.75),
        outro_bpm: Some(127.25),
        outro_beat_ms: Some(238_500),
        outro_beat_confidence: Some(0.5),
        energy: Some(0.25),
        key: Some(23),
        key_confidence: Some(0.9),
        intro_energy: Some(vec![1, 2, 3]),
        outro_energy: Some(vec![4, 5]),
        measured_at: 99,
    }
}

#[test]
fn liked_round_trip() {
    let store = store();
    let liked = attic_core::records::Liked {
        track_key: "Music/a.mp3".to_string(),
        liked_at: 12,
    };
    store.like(&liked).unwrap();
    assert_eq!(
        Some(liked.clone()),
        store.all_liked().unwrap().first().cloned()
    );
    store.unlike("Music/a.mp3").unwrap();
    assert!(store.all_liked().unwrap().is_empty());
}

#[test]
fn playlists_round_trip_and_ids() {
    let store = store();
    let first = Playlist {
        id: 0,
        name: "Road".to_string(),
        created_at: 20,
    };
    assert_eq!(1, store.insert_playlist(&first).unwrap());
    let restored = Playlist {
        id: 40,
        name: "Restored".to_string(),
        created_at: 10,
    };
    assert_eq!(40, store.insert_playlist(&restored).unwrap());
    assert_eq!(
        vec![restored, Playlist { id: 1, ..first }],
        store.all_playlists().unwrap()
    );
    store.rename_playlist(1, "Night").unwrap();
    store.delete_playlist(40).unwrap();
    assert_eq!(
        vec![Playlist {
            id: 1,
            name: "Night".to_string(),
            created_at: 20,
        }],
        store.playlists().unwrap()
    );
}

#[test]
fn playlist_tracks_round_trip() {
    let store = store();
    assert_eq!(
        1,
        store
            .insert_playlist(&Playlist {
                id: 0,
                name: "P".into(),
                created_at: 1
            })
            .unwrap()
    );
    let track = PlaylistTrack {
        playlist_id: 1,
        track_key: "Music/a.mp3".to_string(),
        position: 0,
    };
    store.insert_playlist_track(&track).unwrap();
    assert_eq!(
        -1,
        store
            .insert_playlist_track(&PlaylistTrack {
                position: 5,
                ..track.clone()
            })
            .unwrap()
    );
    assert_eq!(0, store.max_position(1).unwrap());
    store.remove_playlist_track(1, "Music/a.mp3").unwrap();
    assert_eq!(-1, store.max_position(1).unwrap());
    store
        .insert_playlist_tracks(std::slice::from_ref(&track))
        .unwrap();
    assert_eq!(vec!["Music/a.mp3"], store.playlist_keys(1).unwrap());
    assert_eq!(vec![track], store.all_playlist_tracks().unwrap());
    store.clear_playlist(1).unwrap();
    assert!(store.playlist_tracks().unwrap().is_empty());
}

#[test]
fn history_round_trip() {
    let store = store();
    store.record_play("Music/a.mp3", 10).unwrap();
    store.record_play("Music/a.mp3", 20).unwrap();
    assert_eq!(
        vec![History {
            track_key: "Music/a.mp3".to_string(),
            last_played_at: 20,
            play_count: 2,
        }],
        store.all_history().unwrap()
    );
    store
        .save_history(&[History {
            track_key: "Music/a.mp3".to_string(),
            last_played_at: 30,
            play_count: 7,
        }])
        .unwrap();
    assert_eq!(7, store.play_counts().unwrap()[0].play_count);
}

#[test]
fn saved_queue_round_trip() {
    let store = store();
    let queue = SavedQueue {
        queue_keys: "a\nb\nc".to_string(),
        index: 2,
        position_ms: 45_000,
        repeat_mode: 1,
        shuffle: true,
        base_keys: Some("a\nb".to_string()),
        context_name: Some("Radio".to_string()),
        radio_seed: Some("a".to_string()),
    };
    store.save_queue(&queue).unwrap();
    assert_eq!(Some(queue), store.saved_queue().unwrap());
}

#[test]
fn lyrics_round_trip() {
    let store = store();
    let found = lyrics("Music/a.mp3", true);
    store.save_lyrics(&found).unwrap();
    assert_eq!(
        Some(found.clone()),
        store.lyrics_now("Music/a.mp3").unwrap()
    );
    assert_eq!(vec![found], store.all_found_lyrics().unwrap());
    store.delete_lyrics("Music/a.mp3").unwrap();
    assert_eq!(None, store.lyrics("Music/a.mp3").unwrap());
}

#[test]
fn local_lyrics_checks_round_trip() {
    let store = store();
    let check = LocalLyricsCheck {
        track_key: "Music/a.mp3".to_string(),
        audio_modified_sec: 100,
        sidecar_modified_sec: None,
    };
    store.save_local_lyrics_check(&check).unwrap();
    assert_eq!(
        Some(check.clone()),
        store.local_lyrics_check("Music/a.mp3").unwrap()
    );
    let with_sidecar = LocalLyricsCheck {
        sidecar_modified_sec: Some(101),
        ..check
    };
    store.save_local_lyrics_check(&with_sidecar).unwrap();
    assert_eq!(vec![with_sidecar], store.local_lyrics_checks().unwrap());
}

#[test]
fn listening_events_round_trip() {
    let store = store();
    let first = event(0, "Music/a.mp3", 10);
    store.insert_event(&first).unwrap();
    assert_eq!(1, store.all_events().unwrap()[0].id);
    store
        .insert_events(&[event(77, "Music/b.mp3", 20), event(0, "Music/c.mp3", 30)])
        .unwrap();
    let all = store.all_events().unwrap();
    assert_eq!(
        vec![1, 77, 78],
        all.iter().map(|e| e.id).collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["Music/a.mp3", "Music/b.mp3", "Music/c.mp3"],
        all.iter().map(|e| e.track_key.as_str()).collect::<Vec<_>>()
    );
    assert!(all.iter().all(|event| event.radio_cross));
    assert_eq!(Some("mix".to_string()), all[0].context_name);
    assert_eq!(
        vec![ListenRow {
            track_key: "Music/a.mp3".into(),
            started_at: 10,
            listened_ms: 120_000,
            outcome: "completed".into(),
            context_name: Some("mix".into()),
        }],
        store
            .listens()
            .unwrap()
            .into_iter()
            .filter(|row| row.track_key == "Music/a.mp3")
            .collect::<Vec<_>>()
    );
}

#[test]
fn song_analysis_round_trip() {
    let store = store();
    let analysis = SongAnalysis {
        track_key: "Music/a.mp3".to_string(),
        model_version: 3,
        embedding: Some(
            [1.0_f32.to_bits(), 2.0_f32.to_bits()]
                .iter()
                .flat_map(|b| b.to_le_bytes())
                .collect(),
        ),
        chroma: Some(vec![9, 8, 7]),
        analyzed_at: 500,
        embedding_norm: Some(1.25),
    };
    store.save_analysis(&analysis).unwrap();
    assert_eq!(vec!["Music/a.mp3"], store.analyzed_keys_now(3).unwrap());
    assert_eq!(
        vec![analysis.track_key.clone()],
        store
            .embeddings(3)
            .unwrap()
            .into_iter()
            .map(|r| r.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        Some(analysis.chroma.clone().unwrap()),
        store.chroma("Music/a.mp3").unwrap()
    );
    store.mark_norm_unknown("Music/a.mp3").unwrap();
    store
        .save_analysis(&SongAnalysis {
            embedding_norm: None,
            ..analysis.clone()
        })
        .unwrap();
    store.mark_norm_unknown("Music/a.mp3").unwrap();
    assert_eq!(
        Some(0.0),
        store
            .mood_inputs(3, 1, 10)
            .unwrap()
            .first()
            .and_then(|row| row.embedding_norm)
    );
}

#[test]
fn song_styles_round_trip() {
    let store = store();
    let styles = SongStyles {
        track_key: "Music/a.mp3".to_string(),
        model_version: 2,
        top: vec![0, 1, 255],
    };
    store.save_styles(&styles).unwrap();
    assert!(store.has_styles("Music/a.mp3", 2).unwrap());
    assert!(!store.has_styles("Music/a.mp3", 3).unwrap());
    assert_eq!(styles.top, store.styles_now(2).unwrap()[0].top);
}

#[test]
fn song_loudness_round_trip() {
    let store = store();
    let loudness = SongLoudness {
        track_key: "Music/a.mp3".to_string(),
        version: 4,
        integrated_lufs: Some(-9.5),
        sample_peak: Some(0.98),
        measured_at: 700,
    };
    store.save_loudness(&loudness).unwrap();
    assert_eq!(vec![loudness.clone()], store.loudness(4).unwrap());
    assert_eq!(vec!["Music/a.mp3"], store.measured_keys_now(4).unwrap());
    let silent = SongLoudness {
        track_key: "Music/silent.mp3".into(),
        integrated_lufs: None,
        sample_peak: None,
        ..loudness
    };
    store.save_loudness(&silent).unwrap();
    assert_eq!(1, store.loudness(4).unwrap().len());
    assert_eq!(2, store.measured_keys(4).unwrap().len());
}

#[test]
fn song_moods_round_trip() {
    let store = store();
    let moods = SongMoods {
        track_key: "Music/a.mp3".to_string(),
        version: 5,
        exact: true,
        scores: vec![1, 2, 3, 4],
    };
    store.save_moods(std::slice::from_ref(&moods)).unwrap();
    assert_eq!(1, store.mood_count(5).unwrap());
    assert_eq!(
        vec!["Music/a.mp3"],
        store
            .moods(5)
            .unwrap()
            .into_iter()
            .map(|row| row.track_key)
            .collect::<Vec<_>>()
    );
    store.delete_moods("Music/a.mp3").unwrap();
    assert_eq!(0, store.mood_count(5).unwrap());
}

#[test]
fn song_language_round_trip() {
    let store = store();
    let language = SongLanguage {
        track_key: "Music/a.mp3".to_string(),
        language: "ta".to_string(),
        source: "manual".to_string(),
    };
    store.save_language(&language).unwrap();
    assert_eq!(
        Some("ta".to_string()),
        store.stored_language("Music/a.mp3").unwrap()
    );
    let second = SongLanguage {
        track_key: "Music/b.mp3".into(),
        language: "en".into(),
        source: "import".into(),
    };
    store
        .save_languages(&[language.clone(), second.clone()])
        .unwrap();
    assert_eq!(vec![language, second], store.stored_languages().unwrap());
}

#[test]
fn song_transitions_round_trip() {
    let store = store();
    let measured = transitions("Music/a.mp3", 6);
    store.save_transitions(&measured).unwrap();
    assert_eq!(vec!["Music/a.mp3"], store.transitioned_keys_now(6).unwrap());
    assert_eq!(vec![measured.clone()], store.transitions(6).unwrap());
    let traits = store.flow_traits(6).unwrap();
    assert_eq!(1, traits.len());
    assert_eq!(Some(128.5), traits[0].intro_bpm);
    assert_eq!(Some(23), traits[0].key);
    assert_eq!(Some(0.25), traits[0].energy);
    store.forget_transitions("Music/a.mp3").unwrap();
    assert!(store.transitions(6).unwrap().is_empty());
    assert!(store.flow_traits(6).unwrap().is_empty());
}

#[test]
fn equaliser_round_trip() {
    let store = store();
    let setting = EqSetting {
        scope: "song".to_string(),
        key: "Music/a.mp3".to_string(),
        gains: "0,1,2".to_string(),
        saved_at: 10,
    };
    store.save_eq_setting(&setting).unwrap();
    store
        .save_eq_setting(&EqSetting {
            scope: "album".into(),
            key: "Music/a.mp3".into(),
            ..setting.clone()
        })
        .unwrap();
    assert_eq!(2, store.eq_settings().unwrap().len());
    store.delete_eq_setting("song", "Music/a.mp3").unwrap();
    assert_eq!(
        vec!["album".to_string()],
        store
            .eq_settings()
            .unwrap()
            .into_iter()
            .map(|s| s.scope)
            .collect::<Vec<_>>()
    );

    let preset = EqPreset {
        id: 0,
        name: "Car".to_string(),
        gains: "3,3,0".to_string(),
        created_at: 11,
    };
    assert_eq!(1, store.insert_eq_preset(&preset).unwrap());
    store.rename_eq_preset(1, "Home").unwrap();
    assert_eq!("Home", store.eq_presets().unwrap()[0].name);
    store.delete_eq_preset(1).unwrap();
    assert!(store.eq_presets().unwrap().is_empty());
}

#[test]
fn bulk_restore_writes_round_trip() {
    let store = store();
    let liked = attic_core::records::Liked {
        track_key: "a".into(),
        liked_at: 1,
    };
    store.insert_liked(std::slice::from_ref(&liked)).unwrap();
    store.insert_liked(std::slice::from_ref(&liked)).unwrap();
    assert_eq!(1, store.all_liked().unwrap().len());

    let playlist = Playlist {
        id: 9,
        name: "Restored".into(),
        created_at: 2,
    };
    store.insert_playlist(&playlist).unwrap();
    let track = PlaylistTrack {
        playlist_id: 9,
        track_key: "a".into(),
        position: 0,
    };
    store
        .insert_playlist_tracks_if_absent(std::slice::from_ref(&track))
        .unwrap();
    store
        .insert_playlist_tracks_if_absent(std::slice::from_ref(&track))
        .unwrap();
    assert_eq!(vec![track], store.all_playlist_tracks().unwrap());

    store
        .save_history(&[History {
            track_key: "a".into(),
            last_played_at: 3,
            play_count: 4,
        }])
        .unwrap();
    store.insert_events(&[event(12, "a", 4)]).unwrap();
    store.save_lyrics_many(&[lyrics("a", true)]).unwrap();
    store
        .save_languages(&[SongLanguage {
            track_key: "a".into(),
            language: "en".into(),
            source: "import".into(),
        }])
        .unwrap();
    store
        .insert_eq_settings_if_absent(&[EqSetting {
            scope: "song".into(),
            key: "a".into(),
            gains: "0".into(),
            saved_at: 5,
        }])
        .unwrap();
    store
        .insert_eq_settings_if_absent(&[EqSetting {
            scope: "song".into(),
            key: "a".into(),
            gains: "9".into(),
            saved_at: 6,
        }])
        .unwrap();
    store
        .insert_eq_presets(&[EqPreset {
            id: 15,
            name: "Car".into(),
            gains: "1".into(),
            created_at: 7,
        }])
        .unwrap();
    store
        .save_queue(&SavedQueue {
            queue_keys: "a".into(),
            index: 0,
            position_ms: 0,
            repeat_mode: 0,
            shuffle: false,
            base_keys: None,
            context_name: None,
            radio_seed: None,
        })
        .unwrap();

    assert_eq!(1, store.eq_settings().unwrap().len());
    assert_eq!("0", store.eq_settings().unwrap()[0].gains);
    assert_eq!(
        vec![15],
        store
            .eq_presets()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![("a".to_string(), 4)],
        store
            .event_starts()
            .unwrap()
            .into_iter()
            .map(|e| (e.track_key, e.started_at))
            .collect::<Vec<_>>()
    );
    assert_eq!(vec!["a"], store.lyrics_found_keys().unwrap());
    assert_eq!(vec!["a"], store.lyrics_checked_keys().unwrap());
    assert!(store.has_user_data().unwrap());
}
