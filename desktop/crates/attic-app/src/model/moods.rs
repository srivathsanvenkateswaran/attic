//! Port of ui/model/MoodModels.kt (mood pages, Moods and interests). The mood tiles are also what
//! Home and Search read for their Moods shelves.

use std::collections::HashSet;

use attic_core::backup::Interests;
use attic_core::genres::Genre;
use attic_core::language_labels;
use attic_core::{Library, Track, strings};
use attic_radio::mood_mixes::{self, Mix, Mood};

use crate::services::home::Feed;
use crate::services::library::CoverKey;
use crate::services::player::PlayerState;

/// The first song's cover, used as a tile's or page's colour seed.
pub fn first_cover(tracks: &[Track]) -> Option<CoverKey> {
    tracks
        .first()
        .map(|track| CoverKey::Track(track.key.clone()))
}

/// Covers from different albums, so a mosaic doesn't repeat one picture.
pub fn mosaic_covers(tracks: &[Track]) -> Vec<CoverKey> {
    let mut albums = HashSet::new();
    tracks
        .iter()
        .filter_map(|track| {
            let album = track.album_key.clone().unwrap_or_else(|| track.key.clone());
            albums
                .insert(album)
                .then(|| CoverKey::Track(track.key.clone()))
        })
        .collect()
}

/// The mood's name, from `mood_chill` … `mood_romantic`.
pub fn mood_name(mood: Mood) -> String {
    let name = match mood {
        Mood::Chill => strings::MOOD_CHILL,
        Mood::Happy => strings::MOOD_HAPPY,
        Mood::Energetic => strings::MOOD_ENERGETIC,
        Mood::Focus => strings::MOOD_FOCUS,
        Mood::Party => strings::MOOD_PARTY,
        Mood::Melancholy => strings::MOOD_MELANCHOLY,
        Mood::Romantic => strings::MOOD_ROMANTIC,
    };
    name.to_string()
}

/// The mood's one-line description, such as "Slow and easy".
pub fn mood_description(mood: Mood) -> String {
    let body = match mood {
        Mood::Chill => strings::MOOD_CHILL_BODY,
        Mood::Happy => strings::MOOD_HAPPY_BODY,
        Mood::Energetic => strings::MOOD_ENERGETIC_BODY,
        Mood::Focus => strings::MOOD_FOCUS_BODY,
        Mood::Party => strings::MOOD_PARTY_BODY,
        Mood::Melancholy => strings::MOOD_MELANCHOLY_BODY,
        Mood::Romantic => strings::MOOD_ROMANTIC_BODY,
    };
    body.to_string()
}

/// "Chill mood mix", the name the mix plays under.
pub fn mood_context_name(name: &str) -> String {
    strings::fmt(strings::MOOD_CONTEXT, &[&name])
}

/// "Radio · Chill", the name Mood radio plays under.
pub fn mood_radio_context_name(name: &str) -> String {
    strings::fmt(strings::CONTEXT_RADIO, &[&name])
}

/// One mood's mix as Home, Search and the Mood page show it: songs no longer in the library left
/// out. `context_name` is what it plays under. `cover` is the colour seed for its page.
#[derive(Clone, Debug, PartialEq)]
pub struct MoodTile {
    pub mood: Mood,
    pub name: String,
    pub description: String,
    pub tracks: Vec<Track>,
    pub cover: Option<CoverKey>,
    pub mosaic_ids: Vec<CoverKey>,
    pub context_name: String,
}

/// Every mood with a mix today, as tiles; a mix whose songs have mostly left the library is dropped.
pub fn mood_tiles(mixes: &[Mix], library: &Library) -> Vec<MoodTile> {
    mixes
        .iter()
        .filter_map(|mix| {
            let tracks: Vec<Track> = mix
                .keys
                .iter()
                .filter_map(|key| {
                    library
                        .track_by_key
                        .get(key)
                        .and_then(|&index| library.tracks.get(index))
                        .cloned()
                })
                .collect();
            if tracks.len() < mood_mixes::MIN_SONGS {
                return None;
            }
            let name = mood_name(mix.mood);
            Some(MoodTile {
                mood: mix.mood,
                description: mood_description(mix.mood),
                cover: first_cover(&tracks),
                name: name.clone(),
                mosaic_ids: mosaic_covers(&tracks),
                context_name: mood_context_name(&name),
                tracks,
            })
        })
        .collect()
}

/// "6 songs, 26 min", "14 songs, 1 hr 13 min", as on the mood and genre pages.
fn songs_and_duration(tracks: &[Track]) -> String {
    let count = tracks.len();
    let songs = strings::fmt(strings::song_count(count as i64), &[&count]);
    let minutes = tracks
        .iter()
        .map(|track| track.duration_ms)
        .sum::<i64>()
        .div_euclid(60_000);
    let length = if minutes >= 60 {
        strings::fmt(
            strings::DURATION_HOURS_MINUTES,
            &[&(minutes / 60), &(minutes % 60)],
        )
    } else {
        strings::fmt(strings::DURATION_MINUTES, &[&minutes])
    };
    strings::fmt(strings::SONGS_AND_DURATION, &[&songs, &length])
}

/// The row under the mood page's header. Moods never offer smart shuffle.
#[derive(Clone, Debug, PartialEq)]
pub struct MoodControlsState {
    pub context_name: String,
    pub enabled: bool,
    /// Shuffle is on and this mix is what's playing.
    pub shuffle_on: bool,
    /// This mix is what's playing, and it is playing.
    pub is_playing: bool,
}

/// The copy under a mood with no mix today.
#[derive(Clone, Debug, PartialEq)]
pub struct MoodGone {
    pub title: String,
    pub body: String,
}

/// The Mood page's state. `tile` is `None` while mixes are built or when this mood has none today.
#[derive(Clone, Debug, PartialEq)]
pub struct MoodModel {
    pub mood: Option<Mood>,
    pub name: String,
    pub description: String,
    pub tile: Option<MoodTile>,
    pub loading: bool,
    pub controls: MoodControlsState,
    pub current_key: Option<String>,
    pub is_playing: bool,
    /// The mix's songs in play order, for Play, Shuffle and Mood radio.
    pub mix_keys: Vec<String>,
    /// "Mood mix · 25 songs, 1 hr 38 min".
    pub meta_line: String,
    pub note: String,
    pub mix_context_name: String,
    pub radio_context_name: String,
    pub gone: Option<MoodGone>,
}

/// Builds one mood's page from the feed, library and player snapshots.
pub fn build(library: &Library, feed: &Feed, player: &PlayerState, mood_id: &str) -> MoodModel {
    let mood = Mood::from_id(mood_id);
    let tile = mood.and_then(|mood| {
        let mixes: Vec<Mix> = feed
            .mood_mixes
            .iter()
            .filter(|mix| mix.mood == mood)
            .cloned()
            .collect();
        mood_tiles(&mixes, library).into_iter().next()
    });
    let name = mood.map(mood_name).unwrap_or_default();
    let description = mood.map(mood_description).unwrap_or_default();
    let context_name = tile
        .as_ref()
        .map(|tile| tile.context_name.clone())
        .unwrap_or_default();
    let keys: Vec<String> = tile
        .as_ref()
        .map(|tile| tile.tracks.iter().map(|track| track.key.clone()).collect())
        .unwrap_or_default();
    let current = player.current_key.as_deref();
    let is_this_context = !context_name.is_empty()
        && player.context_name.as_deref() == Some(context_name.as_str())
        && (current.is_some_and(|key| keys.iter().any(|candidate| candidate == key))
            || current.is_some_and(|key| player.smart_picks.iter().any(|pick| pick == key)));
    let controls = MoodControlsState {
        context_name: context_name.clone(),
        enabled: !keys.is_empty(),
        shuffle_on: player.shuffle && is_this_context,
        is_playing: is_this_context && player.playing,
    };
    let loading = !feed.moods_built;
    let gone = if tile.is_none() && !loading {
        Some(MoodGone {
            title: strings::MOOD_GONE.to_string(),
            body: strings::DESKTOP_MOOD_GONE_BODY.to_string(),
        })
    } else {
        None
    };
    let meta_line = tile
        .as_ref()
        .map(|tile| strings::fmt(strings::MOOD_KIND, &[&songs_and_duration(&tile.tracks)]))
        .unwrap_or_default();
    MoodModel {
        mood,
        name: name.clone(),
        description,
        tile,
        loading,
        controls,
        current_key: player.current_key.clone(),
        is_playing: player.playing,
        mix_keys: keys,
        meta_line,
        note: strings::MOOD_NOTE.to_string(),
        mix_context_name: context_name,
        radio_context_name: mood_radio_context_name(&name),
        gone,
    }
}

/// One chip: what it stores, what it says, and whether it is picked.
#[derive(Clone, Debug, PartialEq)]
pub struct InterestChoice {
    pub id: String,
    pub label: String,
    pub selected: bool,
}

/// The Moods and interests page's state. `changed` says the drafts differ from what is saved.
#[derive(Clone, Debug, PartialEq)]
pub struct InterestsModel {
    pub moods: Vec<InterestChoice>,
    /// The library's genres, biggest first, up to [`MAX_GENRES`], then any picked genre below that.
    pub genres: Vec<InterestChoice>,
    pub languages: Vec<InterestChoice>,
    pub changed: bool,
    pub intro: String,
    /// Shown instead of chips when the library has no genres.
    pub genres_empty: String,
}

/// How many genres the page offers before adding picked ones from further down the list.
pub const MAX_GENRES: usize = 24;

/// Builds the Moods and interests page. `draft` holds the unsaved picks; `present_languages` is
/// `None` until the library's languages have been worked out.
pub fn build_interests(
    saved: &Interests,
    draft: &Interests,
    genres: Option<&[Genre]>,
    present_languages: Option<&HashSet<String>>,
) -> InterestsModel {
    let moods = Mood::ALL
        .into_iter()
        .map(|mood| InterestChoice {
            id: mood.id().to_string(),
            label: mood_name(mood),
            selected: draft.moods.iter().any(|id| id == mood.id()),
        })
        .collect();
    let all_genres = genres.unwrap_or_default();
    // A picked genre stays offered even if it has slipped out of the top.
    let genre_choices: Vec<InterestChoice> = all_genres
        .iter()
        .enumerate()
        .filter_map(|(index, genre)| {
            if index < MAX_GENRES || draft.genres.iter().any(|key| key == &genre.key) {
                Some(InterestChoice {
                    id: genre.key.clone(),
                    label: genre.name.clone(),
                    selected: draft.genres.iter().any(|key| key == &genre.key),
                })
            } else {
                None
            }
        })
        .collect();
    let languages = language_labels::CHOICES
        .iter()
        .filter(|(code, _)| {
            present_languages.is_none_or(|present| {
                present.is_empty()
                    || present.contains(*code)
                    || draft.languages.iter().any(|picked| picked == code)
            })
        })
        .map(|(code, name)| InterestChoice {
            id: (*code).to_string(),
            label: if *code == language_labels::NO_VOCALS {
                strings::LANGUAGE_NO_VOCALS.to_string()
            } else {
                (*name).to_string()
            },
            selected: draft.languages.iter().any(|picked| picked == code),
        })
        .collect();
    InterestsModel {
        moods,
        genres: genre_choices,
        languages,
        changed: draft.moods != saved.moods
            || draft.genres != saved.genres
            || draft.languages != saved.languages
            || saved.updated_at == 0,
        intro: strings::DESKTOP_INTERESTS_INTRO.to_string(),
        genres_empty: strings::INTERESTS_GENRES_EMPTY.to_string(),
    }
}

/// "Chill, Focus, Romantic · 3 genres · Tamil, English", or "Nothing picked yet".
pub fn interests_summary(interests: &Interests) -> String {
    if interests.is_empty() {
        return strings::SETTINGS_INTERESTS_NONE.to_string();
    }
    let mut parts = Vec::new();
    let mut moods: Vec<(usize, Mood)> = Mood::ALL
        .into_iter()
        .filter_map(|mood| {
            interests
                .moods
                .iter()
                .position(|id| id == mood.id())
                .map(|position| (position, mood))
        })
        .collect();
    moods.sort_by_key(|(position, _)| *position);
    if !moods.is_empty() {
        parts.push(
            moods
                .into_iter()
                .map(|(_, mood)| mood_name(mood))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if !interests.genres.is_empty() {
        let count = interests.genres.len();
        parts.push(strings::fmt(
            strings::settings_interests_genres(count as i64),
            &[&count],
        ));
    }
    if !interests.languages.is_empty() {
        parts.push(
            interests
                .languages
                .iter()
                .map(|code| language_labels::display_name(Some(code)))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::RawTrack;
    use attic_core::library_builder;

    use super::*;

    fn raw(id: i64, path: &str, file: &str, album: &str, duration_ms: i64) -> RawTrack {
        RawTrack {
            media_id: id,
            display_name: file.to_string(),
            relative_path: path.to_string(),
            title: Some(format!("Song {id}")),
            artist: Some("Artist".to_string()),
            album: Some(album.to_string()),
            cd_track_number: None,
            duration_ms,
            year: None,
            date_added_sec: 0,
            volume: RawTrack::PRIMARY_VOLUME.to_string(),
            album_artist: None,
            composer: None,
            genre: None,
            path: PathBuf::new(),
            modified_sec: 0,
            size_bytes: 0,
        }
    }

    fn library(rows: &[RawTrack]) -> Library {
        library_builder::build(rows, Some("Music"))
    }

    fn mix(mood: Mood, count: i64) -> Mix {
        Mix {
            mood,
            keys: (1..=count)
                .map(|i| format!("Music/Songs/{i}.mp3"))
                .collect(),
        }
    }

    #[test]
    fn mood_tiles_keep_songs_still_in_the_library_and_drop_short_mixes() {
        let rows: Vec<RawTrack> = (1..=9)
            .map(|i| {
                raw(
                    i,
                    "Music/Songs/",
                    &format!("{i}.mp3"),
                    &format!("Album {i}"),
                    120_000,
                )
            })
            .collect();
        let library = library(&rows);
        let mut short = mix(Mood::Happy, 9);
        short.keys.push("Music/Songs/gone.mp3".to_string());
        let tiles = mood_tiles(&[mix(Mood::Chill, 9), short], &library);

        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].mood, Mood::Chill);
        assert_eq!(tiles[0].name, "Chill");
        assert_eq!(tiles[0].description, "Slow and easy");
        assert_eq!(tiles[0].context_name, "Chill mood mix");
        assert_eq!(tiles[0].tracks.len(), 9);
        assert_eq!(
            tiles[0].cover,
            Some(CoverKey::Track("Music/Songs/1.mp3".to_string()))
        );
        assert_eq!(tiles[0].mosaic_ids.len(), 9);
        assert_eq!(tiles[1].mood, Mood::Happy);
        assert_eq!(tiles[1].tracks.len(), 9);
    }

    #[test]
    fn a_mix_below_eight_songs_is_dropped() {
        let rows: Vec<RawTrack> = (1..=7)
            .map(|i| raw(i, "Music/Songs/", &format!("{i}.mp3"), "Album", 120_000))
            .collect();
        let library = library(&rows);
        assert!(mood_tiles(&[mix(Mood::Chill, 7)], &library).is_empty());
    }

    #[test]
    fn mosaic_ids_come_from_different_albums() {
        let rows = vec![
            raw(1, "Music/Songs/", "1.mp3", "Album A", 120_000),
            raw(2, "Music/Songs/", "2.mp3", "Album A", 120_000),
            raw(3, "Music/Songs/", "3.mp3", "Album B", 120_000),
        ];
        let library = library(&rows);
        assert_eq!(
            mosaic_covers(&library.tracks),
            vec![
                CoverKey::Track("Music/Songs/1.mp3".to_string()),
                CoverKey::Track("Music/Songs/3.mp3".to_string()),
            ]
        );
    }

    #[test]
    fn mood_page_builds_the_mix_copy_and_playing_controls() {
        let rows: Vec<RawTrack> = (1..=8)
            .map(|i| raw(i, "Music/Songs/", &format!("{i}.mp3"), "Album", 300_000))
            .collect();
        let library = library(&rows);
        let feed = Feed {
            moods_built: true,
            mood_mixes: vec![mix(Mood::Chill, 8)],
            ..Feed::default()
        };
        let player = PlayerState {
            current_key: Some("Music/Songs/3.mp3".to_string()),
            context_name: Some("Chill mood mix".to_string()),
            playing: true,
            shuffle: true,
            ..PlayerState::default()
        };

        let model = build(&library, &feed, &player, "chill");
        let tile = model.tile.as_ref().expect("a mix today");

        assert_eq!(model.mood, Some(Mood::Chill));
        assert_eq!(model.name, "Chill");
        assert_eq!(model.description, "Slow and easy");
        assert!(!model.loading);
        assert_eq!(model.current_key, player.current_key);
        assert!(model.is_playing);
        assert_eq!(model.mix_keys.len(), 8);
        assert_eq!(model.mix_context_name, "Chill mood mix");
        assert_eq!(model.radio_context_name, "Radio · Chill");
        assert_eq!(model.meta_line, "Mood mix · 8 songs, 40 min");
        assert_eq!(
            model.note,
            "Picked from how your songs sound and what you play. New each day."
        );
        assert_eq!(
            tile.cover,
            Some(CoverKey::Track("Music/Songs/1.mp3".to_string()))
        );
        assert!(model.controls.enabled);
        assert!(model.controls.shuffle_on);
        assert!(model.controls.is_playing);
        assert_eq!(model.controls.context_name, "Chill mood mix");
        assert!(model.gone.is_none());
    }

    #[test]
    fn mood_page_loading_and_no_mix_states() {
        let library = library(&[]);
        let mut feed = Feed::default();
        let loading = build(&library, &feed, &PlayerState::default(), "focus");
        assert!(loading.loading);
        assert!(loading.tile.is_none());
        assert!(loading.gone.is_none());

        feed.moods_built = true;
        let gone = build(&library, &feed, &PlayerState::default(), "focus");
        assert!(!gone.loading);
        assert!(!gone.controls.enabled);
        assert_eq!(
            gone.gone.as_ref().map(|gone| gone.title.as_str()),
            Some("This mood has no mix today")
        );
        assert_eq!(
            gone.gone.as_ref().map(|gone| gone.body.as_str()),
            Some(
                "Not enough of your songs fit this mood today. Mixes are made again each day and as more songs are analysed."
            )
        );

        let unknown = build(&library, &feed, &PlayerState::default(), "made-up");
        assert_eq!(unknown.mood, None);
        assert!(unknown.name.is_empty());
        assert_eq!(unknown.mix_context_name, "");
    }

    fn genre(name: &str) -> Genre {
        Genre {
            key: attic_core::title_cleaner::normalize(name),
            name: name.to_string(),
            tracks: Vec::new(),
            albums: Vec::new(),
        }
    }

    #[test]
    fn interests_keep_picked_genres_and_languages_outside_the_library() {
        let genres: Vec<Genre> = (0..30).map(|i| genre(&format!("Genre {i}"))).collect();
        let picked_genre = genres[29].key.clone();
        let saved = Interests {
            moods: vec!["chill".to_string(), "focus".to_string()],
            genres: vec![picked_genre.clone()],
            languages: vec!["hi".to_string()],
            updated_at: 123,
        };
        let present = HashSet::from(["ta".to_string(), "en".to_string()]);
        let model = build_interests(&saved, &saved, Some(&genres), Some(&present));

        assert_eq!(model.moods.len(), 7);
        assert_eq!(model.moods[0].id, "chill");
        assert_eq!(model.moods[0].label, "Chill");
        assert!(model.moods[0].selected);
        assert_eq!(model.moods[3].id, "focus");
        assert!(model.moods[3].selected);
        assert!(!model.moods[1].selected);
        assert_eq!(model.genres.len(), 25);
        assert_eq!(model.genres[0].id, genres[0].key);
        assert_eq!(model.genres[24].id, picked_genre);
        assert!(model.genres[24].selected);
        assert_eq!(
            model
                .languages
                .iter()
                .map(|choice| choice.id.as_str())
                .collect::<Vec<_>>(),
            vec!["ta", "hi", "en"]
        );
        assert!(model.languages[1].selected);
        assert!(!model.changed);
    }

    #[test]
    fn interests_show_every_language_before_the_library_is_known() {
        let saved = Interests::default();
        let model = build_interests(&saved, &saved, None, None);
        assert_eq!(model.languages.len(), language_labels::CHOICES.len());
        assert_eq!(
            model.languages.last().map(|choice| choice.label.as_str()),
            Some("No vocals")
        );
        assert!(model.genres.is_empty());
        assert!(model.changed, "nothing saved yet");
        assert_eq!(
            model.intro,
            "The Moods shelf on Home follows what you pick here. It all stays on this computer."
        );
    }

    #[test]
    fn interest_changes_are_unsaved_until_the_drafts_match() {
        let saved = Interests {
            moods: vec!["chill".to_string()],
            genres: Vec::new(),
            languages: Vec::new(),
            updated_at: 123,
        };
        let mut draft = saved.clone();
        assert!(!build_interests(&saved, &draft, None, None).changed);
        draft.moods.push("focus".to_string());
        assert!(build_interests(&saved, &draft, None, None).changed);
    }

    #[test]
    fn interests_summary_names_picks_in_the_saved_order() {
        let none = Interests::default();
        assert_eq!(interests_summary(&none), "Nothing picked yet");

        let picks = Interests {
            moods: vec!["romantic".to_string(), "chill".to_string()],
            genres: vec!["indie".to_string(), "jazz".to_string(), "folk".to_string()],
            languages: vec!["ta".to_string(), "en".to_string()],
            updated_at: 123,
        };
        assert_eq!(
            interests_summary(&picks),
            "Romantic, Chill · 3 genres · Tamil, English"
        );
        let one_genre = Interests {
            genres: vec!["jazz".to_string()],
            ..picks
        };
        assert_eq!(
            interests_summary(&one_genre),
            "Romantic, Chill · 1 genre · Tamil, English"
        );
    }
}
