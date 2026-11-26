//! The ordered, limited and grouped queries, checked against hand-worked results.

use std::path::Path;

use attic_core::records::{
    EqPreset, EqSetting, ListeningEvent, LocalLyricsCheck, Lyrics, Playlist, PlaylistTrack,
    SongAnalysis, SongLanguage, SongLoudness, SongMoods, SongStyles, SongTransitions,
};
use attic_store::open;

fn store() -> attic_store::Store {
    open(Path::new(":memory:")).unwrap()
}

fn analysis(key: &str, model_version: i32, norm: Option<f32>) -> SongAnalysis {
    SongAnalysis {
        track_key: key.to_string(),
        model_version,
        embedding: Some(vec![1, 2, 3]),
        chroma: Some(vec![9]),
        analyzed_at: 1,
        embedding_norm: norm,
    }
}

fn event(
    key: &str,
    started: i64,
    listened: i64,
    outcome: &str,
    radio_cross: bool,
) -> ListeningEvent {
    ListeningEvent {
        id: 0,
        track_key: key.to_string(),
        started_at: started,
        listened_ms: listened,
        duration_ms: 180_000,
        outcome: outcome.to_string(),
        context_name: None,
        radio_cross,
    }
}

fn loudness(key: &str, version: i32, integrated: Option<f64>) -> SongLoudness {
    SongLoudness {
        track_key: key.to_string(),
        version,
        integrated_lufs: integrated,
        sample_peak: Some(0.9),
        measured_at: 1,
    }
}

fn transitions(key: &str, version: i32, decoded: Option<i64>) -> SongTransitions {
    SongTransitions {
        track_key: key.to_string(),
        version,
        decoded_ms: decoded,
        audio_start_ms: None,
        audio_end_ms: None,
        outro_start_ms: None,
        intro_bpm: Some(120.0),
        intro_beat_ms: None,
        intro_beat_confidence: Some(0.5),
        outro_bpm: None,
        outro_beat_ms: None,
        outro_beat_confidence: None,
        energy: Some(0.75),
        key: Some(5),
        key_confidence: Some(0.5),
        intro_energy: None,
        outro_energy: None,
        measured_at: 1,
    }
}

#[test]
fn likes_and_history_are_ordered_and_limited() {
    let store = store();
    for (key, at) in [("a", 10), ("b", 30), ("c", 20)] {
        store
            .like(&attic_core::records::Liked {
                track_key: key.into(),
                liked_at: at,
            })
            .unwrap();
    }
    assert_eq!(vec!["b", "c", "a"], store.liked_keys().unwrap());
    assert_eq!(
        vec!["a", "c", "b"],
        store
            .all_liked()
            .unwrap()
            .into_iter()
            .map(|l| l.track_key)
            .collect::<Vec<_>>()
    );

    store.record_play("a", 100).unwrap();
    store.record_play("c", 300).unwrap();
    store.record_play("b", 200).unwrap();
    store.record_play("a", 400).unwrap();
    assert_eq!(
        vec!["a", "c", "b"],
        store
            .history()
            .unwrap()
            .into_iter()
            .map(|h| h.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(vec!["a", "c"], store.recent_keys(2).unwrap());
    assert_eq!(
        vec![
            ("a".to_string(), 2),
            ("b".to_string(), 1),
            ("c".to_string(), 1)
        ],
        {
            let mut counts = store
                .play_counts()
                .unwrap()
                .into_iter()
                .map(|p| (p.track_key, p.play_count))
                .collect::<Vec<_>>();
            counts.sort();
            counts
        }
    );
}

#[test]
fn history_stops_at_two_hundred_songs() {
    let store = store();
    for i in 0..205 {
        store.record_play(&format!("k{i:03}"), i).unwrap();
    }
    let history = store.history().unwrap();
    assert_eq!(200, history.len());
    assert_eq!("k204", history[0].track_key);
    assert_eq!("k005", history[199].track_key);
}

#[test]
fn playlists_reorder_keeps_unshown_songs_after_the_shown_ones() {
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
                track_key: "b".into(),
                position: 0,
            },
            PlaylistTrack {
                playlist_id: 1,
                track_key: "a".into(),
                position: 1,
            },
            PlaylistTrack {
                playlist_id: 1,
                track_key: "d".into(),
                position: 2,
            },
            PlaylistTrack {
                playlist_id: 1,
                track_key: "c".into(),
                position: 3,
            },
        ])
        .unwrap();
    assert_eq!(vec!["b", "a", "d", "c"], store.playlist_keys(1).unwrap());
    assert_eq!(
        vec![0, 1, 2, 3],
        store
            .playlist_tracks()
            .unwrap()
            .into_iter()
            .map(|t| t.position)
            .collect::<Vec<_>>()
    );

    store
        .reorder_playlist(1, &["a".into(), "c".into(), "c".into(), "x".into()])
        .unwrap();
    assert_eq!(
        vec!["a", "c", "x", "b", "d"],
        store.playlist_keys(1).unwrap()
    );
    assert_eq!(4, store.max_position(1).unwrap());

    store.reorder_playlist(1, &[]).unwrap();
    assert_eq!(
        vec!["a", "c", "x", "b", "d"],
        store.playlist_keys(1).unwrap()
    );
}

#[test]
fn playlist_reads_group_and_order_by_playlist_then_position() {
    let store = store();
    for created in [20, 10, 30] {
        store
            .insert_playlist(&Playlist {
                id: 0,
                name: format!("P{created}"),
                created_at: created,
            })
            .unwrap();
    }
    // Ids 1, 2, 3 for createdAt 20, 10, 30.
    assert_eq!(
        vec![3, 1, 2],
        store
            .playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![2, 1, 3],
        store
            .all_playlists()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    );
    store
        .insert_playlist_tracks(&[
            PlaylistTrack {
                playlist_id: 1,
                track_key: "a".into(),
                position: 2,
            },
            PlaylistTrack {
                playlist_id: 2,
                track_key: "b".into(),
                position: 0,
            },
            PlaylistTrack {
                playlist_id: 1,
                track_key: "c".into(),
                position: 0,
            },
        ])
        .unwrap();
    assert_eq!(
        vec![
            (1, "c".to_string(), 0),
            (1, "a".to_string(), 2),
            (2, "b".to_string(), 0)
        ],
        store
            .playlist_tracks()
            .unwrap()
            .into_iter()
            .map(|t| (t.playlist_id, t.track_key, t.position))
            .collect::<Vec<_>>()
    );
}

#[test]
fn listening_aggregates_and_time_filters() {
    let store = store();
    for e in [
        event("a", 10, 100, "completed", true),
        event("a", 20, 0, "skipped", false),
        event("a", 30, 100, "completed", false),
        event("b", 40, 100, "skipped", true),
    ] {
        store.insert_event(&e).unwrap();
    }
    let mut counts = store
        .outcome_counts()
        .unwrap()
        .into_iter()
        .map(|c| (c.track_key, c.outcome, c.total))
        .collect::<Vec<_>>();
    counts.sort();
    assert_eq!(
        vec![
            ("a".into(), "completed".to_string(), 2),
            ("a".into(), "skipped".to_string(), 1),
            ("b".into(), "skipped".to_string(), 1)
        ],
        counts
    );
    let mut crossed = store
        .cross_counts()
        .unwrap()
        .into_iter()
        .map(|c| (c.outcome, c.total))
        .collect::<Vec<_>>();
    crossed.sort();
    assert_eq!(
        vec![("completed".to_string(), 1), ("skipped".to_string(), 1)],
        crossed
    );

    assert_eq!(
        vec![10, 30, 40],
        store
            .listens()
            .unwrap()
            .into_iter()
            .map(|l| l.started_at)
            .collect::<Vec<_>>()
    );
    assert_eq!(3, store.listen_count().unwrap());
    assert_eq!(
        vec![
            ("a".to_string(), 30, "completed".to_string()),
            ("b".to_string(), 40, "skipped".to_string())
        ],
        store
            .listens_since(25)
            .unwrap()
            .into_iter()
            .map(|l| (l.track_key, l.started_at, l.outcome))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec![10, 20, 30, 40],
        store
            .all_events()
            .unwrap()
            .into_iter()
            .map(|e| e.started_at)
            .collect::<Vec<_>>()
    );
}

#[test]
fn lyrics_queries_separate_found_from_checked() {
    let store = store();
    for (key, found) in [("b", false), ("a", true), ("c", true)] {
        store
            .save_lyrics(&Lyrics {
                track_key: key.into(),
                synced: None,
                plain: Some(format!("text {key}")),
                instrumental: key == "b",
                found,
                fetched_at: 1,
                source: "lrclib".into(),
            })
            .unwrap();
    }
    let mut found = store.lyrics_found_keys().unwrap();
    found.sort();
    assert_eq!(vec!["a", "c"], found);
    let mut checked = store.lyrics_checked_keys().unwrap();
    checked.sort();
    assert_eq!(vec!["a", "b", "c"], checked);
    let mut texts = store
        .lyrics_texts()
        .unwrap()
        .into_iter()
        .map(|t| (t.track_key, t.instrumental))
        .collect::<Vec<_>>();
    texts.sort();
    assert_eq!(
        vec![("a".to_string(), false), ("c".to_string(), false)],
        texts
    );
    assert_eq!(2, store.all_found_lyrics().unwrap().len());
    store
        .save_local_lyrics_check(&LocalLyricsCheck {
            track_key: "a".into(),
            audio_modified_sec: 3,
            sidecar_modified_sec: Some(4),
        })
        .unwrap();
    assert_eq!(
        Some(4),
        store
            .local_lyrics_check("a")
            .unwrap()
            .unwrap()
            .sidecar_modified_sec
    );
}

#[test]
fn analysis_joins_and_completion() {
    let store = store();
    for key in ["a", "b", "c", "d", "e"] {
        let norm = if key == "b" || key == "d" {
            None
        } else {
            Some(1.0)
        };
        let value = analysis(key, 2, norm);
        let value = if key == "d" {
            SongAnalysis {
                embedding: None,
                chroma: None,
                ..value
            }
        } else {
            value
        };
        store.save_analysis(&value).unwrap();
    }
    store.save_analysis(&analysis("z", 1, Some(1.0))).unwrap();
    for key in ["a", "b"] {
        store
            .save_styles(&SongStyles {
                track_key: key.into(),
                model_version: 2,
                top: vec![1],
            })
            .unwrap();
    }
    store
        .save_styles(&SongStyles {
            track_key: "e".into(),
            model_version: 1,
            top: vec![1],
        })
        .unwrap();
    store
        .save_moods(&[SongMoods {
            track_key: "a".into(),
            version: 3,
            exact: true,
            scores: vec![1],
        }])
        .unwrap();

    assert_eq!(
        vec!["a", "b", "c", "d", "e"],
        store.analyzed_keys_now(2).unwrap()
    );
    assert_eq!(
        vec!["a", "b", "c", "e"],
        store
            .embeddings(2)
            .unwrap()
            .into_iter()
            .map(|r| r.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(vec!["a", "d"], store.finished_keys_now(2).unwrap());
    assert!(store.has_styles("a", 2).unwrap());
    assert!(!store.has_styles("e", 2).unwrap());

    // Missing moods, a stale version and approximate scores with a known length all need scoring.
    let inputs = || {
        let mut rows = store
            .mood_inputs(2, 3, 10)
            .unwrap()
            .into_iter()
            .map(|r| r.track_key)
            .collect::<Vec<_>>();
        rows.sort();
        rows
    };
    assert_eq!(vec!["b", "c", "e"], inputs());
    store
        .save_moods(&[
            SongMoods {
                track_key: "b".into(),
                version: 2,
                exact: true,
                scores: vec![1],
            },
            SongMoods {
                track_key: "c".into(),
                version: 3,
                exact: false,
                scores: vec![1],
            },
            SongMoods {
                track_key: "e".into(),
                version: 3,
                exact: true,
                scores: vec![1],
            },
        ])
        .unwrap();
    assert_eq!(vec!["b", "c"], inputs());
    assert_eq!(
        vec!["b"],
        store
            .mood_inputs(2, 3, 1)
            .unwrap()
            .into_iter()
            .map(|r| r.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(3, store.mood_count(3).unwrap());

    let mut for_keys = store
        .embeddings_for(2, &["e".into(), "a".into(), "missing".into(), "b".into()])
        .unwrap()
        .into_iter()
        .map(|r| r.track_key)
        .collect::<Vec<_>>();
    for_keys.sort();
    assert_eq!(vec!["a", "b", "e"], for_keys);
    assert!(store.embeddings_for(2, &[]).unwrap().is_empty());
    assert_eq!(Some(vec![9]), store.chroma("a").unwrap());

    for key in ["a", "b", "d", "e"] {
        store
            .save_loudness(&loudness(
                key,
                4,
                if key == "d" { None } else { Some(-9.0) },
            ))
            .unwrap();
        store
            .save_transitions(&transitions(
                key,
                5,
                if key == "d" { None } else { Some(1000) },
            ))
            .unwrap();
    }
    assert_eq!(vec!["a", "d"], store.complete_keys(2, 4, 5).unwrap());
    assert_eq!(vec!["a", "b", "d", "e"], store.measured_keys(4).unwrap());
    assert_eq!(
        vec!["a", "b", "e"],
        store
            .loudness(4)
            .unwrap()
            .into_iter()
            .map(|l| l.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["a", "b", "e"],
        store
            .transitions(5)
            .unwrap()
            .into_iter()
            .map(|t| t.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["a", "b", "e"],
        store
            .flow_traits(5)
            .unwrap()
            .into_iter()
            .map(|t| t.track_key)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["a", "b", "d", "e"],
        store.transitioned_keys_now(5).unwrap()
    );
}

#[test]
fn saving_a_decode_together_leaves_missing_parts_alone() {
    let store = store();
    let first = analysis("a", 2, Some(1.0));
    let styles = SongStyles {
        track_key: "a".into(),
        model_version: 2,
        top: vec![1],
    };
    let loud = loudness("a", 4, Some(-9.0));
    let trans = transitions("a", 5, Some(1000));
    store
        .save_song_analysis(Some(&first), Some(&styles), Some(&loud), Some(&trans))
        .unwrap();
    store
        .save_moods(&[SongMoods {
            track_key: "a".into(),
            version: 3,
            exact: true,
            scores: vec![1],
        }])
        .unwrap();
    assert_eq!(1, store.mood_count(3).unwrap());

    let new_analysis = analysis("a", 2, Some(2.0));
    store
        .save_song_analysis(Some(&new_analysis), None, None, None)
        .unwrap();
    assert_eq!(0, store.mood_count(3).unwrap());
    assert!(store.has_styles("a", 2).unwrap());
    assert_eq!(1, store.loudness(4).unwrap().len());
    assert_eq!(1, store.transitions(5).unwrap().len());

    store
        .save_measured(
            &loudness("a", 4, Some(-8.0)),
            &transitions("a", 5, Some(2000)),
        )
        .unwrap();
    assert_eq!(Some(-8.0), store.loudness(4).unwrap()[0].integrated_lufs);
    assert_eq!(Some(2000), store.transitions(5).unwrap()[0].decoded_ms);
}

#[test]
fn equaliser_ordering_and_has_user_data() {
    let store = store();
    assert!(!store.has_user_data().unwrap());
    store
        .save_eq_setting(&EqSetting {
            scope: "song".into(),
            key: "b".into(),
            gains: "0".into(),
            saved_at: 1,
        })
        .unwrap();
    store
        .save_eq_setting(&EqSetting {
            scope: "album".into(),
            key: "x".into(),
            gains: "0".into(),
            saved_at: 2,
        })
        .unwrap();
    store
        .save_eq_setting(&EqSetting {
            scope: "song".into(),
            key: "a".into(),
            gains: "0".into(),
            saved_at: 3,
        })
        .unwrap();
    assert_eq!(
        vec!["album", "song", "song"],
        store
            .all_eq_settings()
            .unwrap()
            .into_iter()
            .map(|s| s.scope)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["x", "a", "b"],
        store
            .all_eq_settings()
            .unwrap()
            .into_iter()
            .map(|s| s.key)
            .collect::<Vec<_>>()
    );
    assert_eq!(3, store.eq_settings().unwrap().len());

    store
        .insert_eq_preset(&EqPreset {
            id: 0,
            name: "A".into(),
            gains: "0".into(),
            created_at: 5,
        })
        .unwrap();
    store
        .insert_eq_preset(&EqPreset {
            id: 2,
            name: "B".into(),
            gains: "0".into(),
            created_at: 5,
        })
        .unwrap();
    store
        .insert_eq_preset(&EqPreset {
            id: 0,
            name: "C".into(),
            gains: "0".into(),
            created_at: 3,
        })
        .unwrap();
    assert_eq!(
        vec!["C", "A", "B"],
        store
            .eq_presets()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        vec!["C", "A", "B"],
        store
            .all_eq_presets()
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect::<Vec<_>>()
    );
    assert!(store.has_user_data().unwrap());
}

#[test]
fn language_queries() {
    let store = store();
    store
        .save_languages(&[
            SongLanguage {
                track_key: "b".into(),
                language: "en".into(),
                source: "import".into(),
            },
            SongLanguage {
                track_key: "a".into(),
                language: "ta".into(),
                source: "manual".into(),
            },
        ])
        .unwrap();
    assert_eq!(Some("ta".into()), store.stored_language("a").unwrap());
    assert_eq!(None, store.stored_language("z").unwrap());
    assert_eq!(2, store.stored_languages().unwrap().len());
}

#[test]
fn observed_and_immediate_queries_return_the_same_rows() {
    let store = store();
    store
        .save_lyrics(&Lyrics {
            track_key: "a".into(),
            synced: None,
            plain: None,
            instrumental: false,
            found: true,
            fetched_at: 1,
            source: "lrclib".into(),
        })
        .unwrap();
    store.save_analysis(&analysis("a", 2, Some(1.0))).unwrap();
    store
        .save_styles(&SongStyles {
            track_key: "a".into(),
            model_version: 2,
            top: vec![1],
        })
        .unwrap();
    store.save_loudness(&loudness("a", 4, Some(-9.0))).unwrap();
    assert_eq!(store.lyrics("a").unwrap(), store.lyrics_now("a").unwrap());
    assert_eq!(
        store.analyzed_keys(2).unwrap(),
        store.analyzed_keys_now(2).unwrap()
    );
    assert_eq!(store.styles(2).unwrap(), store.styles_now(2).unwrap());
    assert_eq!(
        store.finished_keys(2).unwrap(),
        store.finished_keys_now(2).unwrap()
    );
    assert_eq!(
        store.measured_keys(4).unwrap(),
        store.measured_keys_now(4).unwrap()
    );
    assert_eq!(store.history().unwrap(), store.history().unwrap());
}
