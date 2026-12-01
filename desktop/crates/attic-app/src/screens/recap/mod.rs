//! Recap, Recap story and Recap cards (desktop/DESIGN.md, Screens).
//!
//! The page and the story are pure views: each takes a model and a `Covers` and returns its own
//! intent enum. The cards are drawn by one function into a 9:16 rect, so the story, the thumbnails,
//! the deck and the share image all use the same drawing.

mod cards;
mod page;
mod story;

// The shell will call these once it wires the Recap screens; keeping them at the module root
// gives it one path to import from.
#[allow(unused_imports)]
pub use cards::{card_painter, card_seed, draw_card, draw_dial};
#[allow(unused_imports)]
pub use page::{RecapIntent, show};
#[allow(unused_imports)]
pub use story::{StoryIntent, StoryViewState, show_story};

/// Models with invented content, for the frame and screenshot tests in this module.
#[cfg(test)]
pub(crate) mod test_data {
    use attic_core::models::{Album, Artist, Library, Track};
    use attic_radio::recap::{
        DayTotal, LanguageShare, RankedArtist, RankedSong, Recap, RecapPeriod, RepeatDay,
    };
    use jiff::civil::date;

    use crate::model::recap::{RecapCard, StoryModel, build_card, build_recap_page};
    use crate::services::home::epoch_day_of;
    use crate::services::player::PlayerState;
    use crate::services::recap::RecapSnapshot;

    fn track(key: &str, title: &str, artist: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 1,
            title: title.to_owned(),
            artist: artist.to_owned(),
            artist_keys: vec![format!("{artist}-key")],
            album: Some("Quiet Hours".to_owned()),
            album_key: Some("quiet-hours".to_owned()),
            folder: None,
            track_number: None,
            duration_ms: 204_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: std::path::PathBuf::from(key),
        }
    }

    fn library() -> Library {
        let songs = vec![
            track("lantern", "Lantern Room", "Mira Okafor"),
            track("paper", "Paper Boats", "Ivo Lane"),
            track("harbour", "Slow Harbour", "Ivo Lane"),
            track("afterimage", "Afterimage", "June Vale"),
            track("ferry", "Night Ferry", "June Vale"),
            track("bright", "Bright Water", "Mira Okafor"),
        ];
        let artists = ["Mira Okafor", "Ivo Lane", "June Vale"]
            .into_iter()
            .map(|name| Artist {
                key: format!("{name}-key"),
                name: name.to_owned(),
                tracks: songs.clone(),
                albums: Vec::new(),
            })
            .collect();
        Library::new(
            songs.clone(),
            vec![Album {
                key: "quiet-hours".to_owned(),
                name: "Quiet Hours".to_owned(),
                artist: "Mira Okafor".to_owned(),
                artist_key: Some("Mira Okafor-key".to_owned()),
                tracks: songs,
                year: None,
            }],
            artists,
            Vec::new(),
        )
    }

    fn recap() -> Recap {
        let mut hours = [0; 24];
        for hour in [9, 10, 11, 20, 21, 22] {
            hours[hour] = 1_800_000;
        }
        hours[21] += 1_800_000;
        Recap {
            listened_ms: 1_106_400_000,
            plays: 21,
            song_count: 6,
            artist_count: 3,
            top_songs: (1..=6)
                .map(|n| RankedSong {
                    key: [
                        "lantern",
                        "paper",
                        "harbour",
                        "afterimage",
                        "ferry",
                        "bright",
                    ][n - 1]
                        .to_owned(),
                    plays: 30 - n as i32,
                    listened_ms: n as i64 * 60_000,
                })
                .collect(),
            top_artists: ["Mira Okafor-key", "Ivo Lane-key", "June Vale-key"]
                .into_iter()
                .enumerate()
                .map(|(n, key)| RankedArtist {
                    key: key.to_owned(),
                    plays: 10 - n as i32,
                    listened_ms: [90_i64, 60, 30][n] * 60_000,
                })
                .collect(),
            languages: vec![
                LanguageShare {
                    language: "en".to_owned(),
                    listened_ms: 600_000,
                    share: 0.45,
                },
                LanguageShare {
                    language: "ta".to_owned(),
                    listened_ms: 300_000,
                    share: 0.33,
                },
                LanguageShare {
                    language: "hi".to_owned(),
                    listened_ms: 200_000,
                    share: 0.22,
                },
            ],
            hours,
            days_listened: 12,
            longest_streak: 4,
            biggest_day: Some(DayTotal {
                date: date(2026, 11, 14),
                listened_ms: 3_600_000,
            }),
            on_repeat: Some(RepeatDay {
                key: "paper".to_owned(),
                date: date(2026, 11, 14),
                plays: 3,
            }),
            discoveries: 2,
            radio_share: 0.1,
            first_listen: None,
            logged_since: Some(
                jiff::civil::date(2026, 1, 3)
                    .at(0, 0, 0, 0)
                    .in_tz("UTC")
                    .unwrap()
                    .timestamp()
                    .as_millisecond(),
            ),
        }
    }

    fn snapshot() -> RecapSnapshot {
        let day = epoch_day_of(2026, 11, 26);
        RecapSnapshot {
            recaps: [
                RecapPeriod::Week,
                RecapPeriod::Month,
                RecapPeriod::Year,
                RecapPeriod::AllTime,
            ]
            .into_iter()
            .map(|period| (period, recap()))
            .collect(),
            listen_count: 21,
            day,
        }
    }

    /// A loaded page, with a card for every story page.
    pub fn page() -> crate::model::recap::RecapModel {
        build_recap_page(
            &snapshot(),
            &library(),
            &PlayerState::default(),
            RecapPeriod::Year,
            None,
        )
    }

    /// A story that advances in 100 ms instead of 7 seconds, for timer tests.
    pub fn story() -> StoryModel {
        let page = page();
        let data = page.data.as_ref().expect("loaded recap");
        let mut story = crate::model::recap::build_story(data, &page.cards, 0, 1_700_000_000);
        story.card_ms = 100;
        story
    }

    /// All ten cards, for the card-alone screenshots.
    #[allow(dead_code)]
    pub fn cards() -> Vec<crate::model::recap::RecapCardData> {
        let page = page();
        let data = page.data.as_ref().expect("loaded recap");
        [
            RecapCard::Intro,
            RecapCard::Minutes,
            RecapCard::TopSong,
            RecapCard::TopSongs,
            RecapCard::TopArtist,
            RecapCard::TopArtists,
            RecapCard::Languages,
            RecapCard::Clock,
            RecapCard::Highlights,
            RecapCard::Summary,
        ]
        .into_iter()
        .map(|card| build_card(card, data))
        .collect()
    }
}

#[cfg(test)]
mod screenshots {
    use super::*;
    use crate::screens::recap::test_data;
    use crate::screens::{NoCovers, shots};
    use attic_kit::CornerRadii;
    use egui::{Rect, vec2};

    fn save(name: &str, result: Result<std::path::PathBuf, String>) {
        match result {
            Ok(path) => assert!(path.exists(), "{path:?}"),
            Err(message) => eprintln!("no GPU for {name} screenshot here: {message}"),
        }
    }

    #[test]
    fn recap_page() {
        let model = test_data::page();
        for (name, width, height, dark) in [
            ("recap-page", 1280.0, 800.0, false),
            ("recap-page", 1280.0, 800.0, true),
        ] {
            let frame_model = model.clone();
            save(
                name,
                shots::shoot(name, width, height, dark, move |ui| {
                    let _ = show(ui, &frame_model, &NoCovers);
                }),
            );
        }
    }

    #[test]
    fn recap_page_full_length() {
        let model = test_data::page();
        save(
            "recap-page-full",
            shots::shoot("recap-page-full", 1280.0, 2400.0, false, move |ui| {
                let _ = show(ui, &model, &NoCovers);
            }),
        );
    }

    #[test]
    fn recap_page_full_960() {
        let model = test_data::page();
        save(
            "recap-page-full-960",
            shots::shoot("recap-page-full-960", 960.0, 2400.0, false, move |ui| {
                let _ = show(ui, &model, &NoCovers);
            }),
        );
    }

    #[test]
    fn recap_story() {
        let model = test_data::story();
        for (name, width, height, dark) in [
            ("recap-story", 1280.0, 800.0, false),
            ("recap-story", 1280.0, 800.0, true),
            ("recap-story-960", 960.0, 640.0, false),
            ("recap-story-960", 960.0, 640.0, true),
        ] {
            let mut state = StoryViewState::default();
            let frame_model = model.clone();
            save(
                name,
                shots::shoot(name, width, height, dark, move |ui| {
                    let _ = show_story(ui, &frame_model, &NoCovers, &mut state);
                }),
            );
        }
    }

    #[test]
    fn recap_cards() {
        for card in test_data::cards() {
            let name = format!("recap-card-{}", card.card.file_name());
            let frame_card = card.clone();
            save(
                &name,
                shots::shoot(&name, 360.0, 640.0, false, move |ui| {
                    let rect = Rect::from_min_size(ui.min_rect().min, vec2(360.0, 640.0));
                    draw_card(
                        ui,
                        &frame_card,
                        &NoCovers,
                        rect,
                        CornerRadii::same(0.0),
                        None,
                    );
                }),
            );
        }
    }
}
