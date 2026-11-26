//! Port of data/Genres.kt (GenreIndex). Builds the Genres list from tags and model styles. Pure,
//! so it can run off the UI thread and in tests.

use std::{cmp::Reverse, collections::HashMap, sync::LazyLock};

use regex::Regex;

use crate::{Album, Library, Track, title_cleaner};

/** A genre you can browse: songs whose genre tag names it or, for songs without a tag, whose
 * analysed styles mostly fall under it. */
#[derive(Debug, Clone, PartialEq)]
pub struct Genre {
    /// [`title_cleaner::normalize`] of the name, so "Hip-Hop" and "Hip Hop" are one genre.
    pub key: String,
    pub name: String,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
}

/** One style the model scored, by its index in [`StyleLabels`]. */
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleScore {
    pub label: usize,
    pub score: f32,
}

/** The label list that maps a style index to its Discogs genre. Implemented by the analysis crate. */
pub trait StyleLabels {
    /// "Pop" for "Pop---Bollywood"; `None` for an index outside the list.
    fn genre(&self, index: usize) -> Option<&str>;
}

/** A genre with fewer songs than this is left out, so a stray tag doesn't become a page. */
pub const MIN_SONGS: usize = 5;

/** A second genre counts when its styles add up to at least this share of the first one's. */
pub const SECOND_GENRE_SHARE: f32 = 0.6;

/** Below this, the model's best guess is too weak to file the song anywhere. */
pub const MIN_TOP_SCORE: f32 = 0.05;

/** An album joins a genre when at least two of its songs, and at least half of them, are in it. */
const ALBUM_MIN_SONGS: usize = 2;

/** Discogs' genre for speech and sound effects, which says nothing useful about a music file. */
const NON_MUSIC: &str = "Non-Music";

static TAG_SEPARATORS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\s)*[;\x00](?-u:\s)*").expect("valid genre separator pattern")
});

/** The genres a tag names. Several are separated by ";" (or ID3's null), never by "/":
 * "Funk / Soul" is one. */
pub fn tag_genres(tag: Option<&str>) -> Vec<String> {
    let Some(tag) = tag else {
        return Vec::new();
    };
    let mut result: Vec<String> = Vec::new();
    for part in TAG_SEPARATORS.split(tag) {
        let Some(genre) = title_cleaner::genre(Some(part)) else {
            continue;
        };
        let key = title_cleaner::normalize(&genre);
        if !result
            .iter()
            .any(|name| title_cleaner::normalize(name) == key)
        {
            result.push(genre);
        }
    }
    result
}

/**
 * The Discogs genres a song's top styles fall under. Each genre gets the sum of its styles' scores;
 * the strongest always counts, and another counts at [`SECOND_GENRE_SHARE`] of it or more. A film song
 * whose styles are Hindustani, Bollywood and Soundtrack lands in "Folk, World, & Country" and "Pop".
 */
pub fn model_genres(styles: &[StyleScore], labels: &impl StyleLabels) -> Vec<String> {
    if styles
        .iter()
        .map(|style| style.score)
        .fold(0.0f32, f32::max)
        < MIN_TOP_SCORE
    {
        return Vec::new();
    }
    let mut totals: Vec<(String, f32)> = Vec::new();
    for style in styles {
        let Some(genre) = labels.genre(style.label) else {
            continue;
        };
        if genre == NON_MUSIC {
            continue;
        }
        match totals.iter_mut().find(|(name, _)| name == genre) {
            Some((_, total)) => *total += style.score,
            None => totals.push((genre.to_string(), style.score)),
        }
    }
    let best = totals
        .iter()
        .map(|(_, total)| *total)
        .fold(0.0f32, f32::max);
    totals.retain(|(_, total)| *total >= best * SECOND_GENRE_SHARE);
    totals.sort_by(|a, b| b.1.total_cmp(&a.1));
    totals.into_iter().map(|(name, _)| name).collect()
}

/// A song's genres: its tag's when it has one, otherwise the model's.
pub fn song_genres(
    track: &Track,
    styles: Option<&[StyleScore]>,
    labels: &impl StyleLabels,
) -> Vec<String> {
    let tagged = tag_genres(track.genre.as_deref());
    if tagged.is_empty() {
        styles
            .map(|styles| model_genres(styles, labels))
            .unwrap_or_default()
    } else {
        tagged
    }
}

/**
 * Every genre with [`MIN_SONGS`] or more songs, biggest first. A genre's name is the spelling most of
 * its songs use. Songs keep the library's order; albums go by how many of their songs are in it.
 */
pub fn build(
    library: &Library,
    styles: &HashMap<String, Vec<StyleScore>>,
    labels: &impl StyleLabels,
) -> Vec<Genre> {
    struct Member {
        key: String,
        tracks: Vec<Track>,
        spellings: HashMap<String, usize>,
    }

    let mut members: Vec<Member> = Vec::new();
    for track in &library.tracks {
        for name in song_genres(track, styles.get(&track.key).map(Vec::as_slice), labels) {
            let key = title_cleaner::normalize(&name);
            if key.is_empty() {
                continue;
            }
            match members.iter_mut().find(|member| member.key == key) {
                Some(member) => {
                    member.tracks.push(track.clone());
                    *member.spellings.entry(name).or_default() += 1;
                }
                None => {
                    let mut spellings = HashMap::new();
                    spellings.insert(name, 1);
                    members.push(Member {
                        key,
                        tracks: vec![track.clone()],
                        spellings,
                    });
                }
            }
        }
    }

    let mut genres: Vec<Genre> = members
        .into_iter()
        .filter(|member| member.tracks.len() >= MIN_SONGS)
        .map(|member| {
            let name = member
                .spellings
                .into_iter()
                .min_by(|(a_name, a_count), (b_name, b_count)| {
                    b_count.cmp(a_count).then_with(|| a_name.cmp(b_name))
                })
                .map(|(name, _)| name)
                .unwrap_or_default();
            Genre {
                key: member.key,
                name,
                albums: albums_of(&member.tracks, library),
                tracks: member.tracks,
            }
        })
        .collect();
    genres.sort_by(|a, b| {
        b.tracks
            .len()
            .cmp(&a.tracks.len())
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    genres
}

fn albums_of(tracks: &[Track], library: &Library) -> Vec<Album> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for key in tracks.iter().filter_map(|track| track.album_key.as_deref()) {
        *counts.entry(key).or_default() += 1;
    }
    let mut found: Vec<(Album, usize)> = counts
        .into_iter()
        .filter_map(|(key, count)| {
            let album = library.album(key)?;
            if count >= ALBUM_MIN_SONGS && count * 2 >= album.tracks.len() {
                Some((album.clone(), count))
            } else {
                None
            }
        })
        .collect();
    found.sort_by(|a, b| {
        Reverse(a.1)
            .cmp(&Reverse(b.1))
            .then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()))
    });
    found.into_iter().map(|(album, _)| album).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Album, Track};
    use std::path::PathBuf;

    const LABELS: &[&str] = &[
        "Pop---Bollywood",
        "Folk, World, & Country---Hindustani",
        "Folk, World, & Country---Indian Classical",
        "Stage & Screen---Soundtrack",
        "Hip Hop---Trap",
        "Hip Hop---Cloud Rap",
        "Rock---Emo",
        "Non-Music---Poetry",
        "Electronic---Breakcore",
        "Pop---Ballad",
        "Electronic---House",
    ];

    struct TestLabels;

    impl StyleLabels for TestLabels {
        fn genre(&self, index: usize) -> Option<&str> {
            LABELS.get(index)?.split_once("---").map(|(genre, _)| genre)
        }
    }

    fn style(label: &str, score: f32) -> StyleScore {
        let index = LABELS
            .iter()
            .position(|candidate| *candidate == label)
            .expect("known test label");
        StyleScore {
            label: index,
            score,
        }
    }

    fn track(key: &str, genre: Option<&str>, album: Option<&str>) -> Track {
        Track {
            key: key.to_string(),
            media_id: 1,
            title: key.to_string(),
            artist: "A".to_string(),
            artist_keys: vec!["a".to_string()],
            album: album.map(str::to_string),
            album_key: album.map(str::to_string),
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: genre.map(str::to_string),
            composer: None,
            path: PathBuf::new(),
        }
    }

    fn library(tracks: Vec<Track>) -> Library {
        let mut by_album: HashMap<String, Vec<Track>> = HashMap::new();
        for track in &tracks {
            if let Some(key) = &track.album_key {
                by_album.entry(key.clone()).or_default().push(track.clone());
            }
        }
        let albums = by_album
            .into_iter()
            .map(|(key, songs)| Album {
                key: key.clone(),
                name: key,
                artist: "A".to_string(),
                artist_key: Some("a".to_string()),
                tracks: songs,
                year: None,
            })
            .collect();
        Library::new(tracks, albums, Vec::new(), Vec::new())
    }

    #[test]
    fn tag_splits_on_semicolons_and_nulls_but_not_slashes() {
        assert_eq!(tag_genres(Some("Rock; Pop")), vec!["Rock", "Pop"]);
        assert_eq!(tag_genres(Some("Rock\0Pop")), vec!["Rock", "Pop"]);
        assert_eq!(tag_genres(Some("Funk / Soul")), vec!["Funk / Soul"]);
    }

    #[test]
    fn tag_drops_youtube_categories_blanks_and_repeats() {
        assert!(tag_genres(Some("Music")).is_empty());
        assert_eq!(
            tag_genres(Some("Hip-Hop; ; hip hop; People & Blogs")),
            vec!["Hip-Hop"]
        );
        assert!(tag_genres(None).is_empty());
    }

    #[test]
    fn model_genre_is_where_the_styles_add_up_most() {
        let styles = vec![
            style("Pop---Bollywood", 0.40),
            style("Folk, World, & Country---Hindustani", 0.30),
            style("Folk, World, & Country---Indian Classical", 0.25),
        ];
        assert_eq!(
            model_genres(&styles, &TestLabels)[0],
            "Folk, World, & Country"
        );
    }

    #[test]
    fn second_genre_counts_at_sixty_percent_of_the_first() {
        let close = vec![
            style("Folk, World, & Country---Hindustani", 0.57),
            style("Pop---Bollywood", 0.53),
            style("Stage & Screen---Soundtrack", 0.20),
        ];
        assert_eq!(
            model_genres(&close, &TestLabels),
            vec!["Folk, World, & Country", "Pop"]
        );
        let far = vec![
            style("Hip Hop---Trap", 0.41),
            style("Hip Hop---Cloud Rap", 0.30),
            style("Rock---Emo", 0.06),
        ];
        assert_eq!(model_genres(&far, &TestLabels), vec!["Hip Hop"]);
    }

    #[test]
    fn non_music_is_never_a_genre() {
        let styles = vec![
            style("Non-Music---Poetry", 0.21),
            style("Electronic---Breakcore", 0.07),
        ];
        assert_eq!(model_genres(&styles, &TestLabels), vec!["Electronic"]);
    }

    #[test]
    fn a_weak_guess_files_the_song_nowhere() {
        assert!(model_genres(&[style("Pop---Ballad", 0.04)], &TestLabels).is_empty());
        assert!(model_genres(&[], &TestLabels).is_empty());
    }

    #[test]
    fn the_tag_wins_over_the_model() {
        let styles = vec![style("Electronic---House", 0.5)];
        assert_eq!(
            song_genres(
                &track("a", Some("Bollywood"), None),
                Some(&styles),
                &TestLabels
            ),
            vec!["Bollywood"]
        );
        assert_eq!(
            song_genres(&track("b", None, None), Some(&styles), &TestLabels),
            vec!["Electronic"]
        );
        assert_eq!(
            song_genres(&track("c", Some("Music"), None), Some(&styles), &TestLabels),
            vec!["Electronic"]
        );
        assert!(song_genres(&track("d", None, None), None, &TestLabels).is_empty());
    }

    #[test]
    fn tag_and_model_songs_meet_under_one_name() {
        let tagged: Vec<Track> = (1..=3)
            .map(|i| track(&format!("t{i}"), Some("Hip-Hop"), None))
            .collect();
        let analysed: Vec<Track> = (1..=2)
            .map(|i| track(&format!("m{i}"), None, None))
            .collect();
        let styles: HashMap<String, Vec<StyleScore>> = analysed
            .iter()
            .map(|track| (track.key.clone(), vec![style("Hip Hop---Trap", 0.4)]))
            .collect();
        let genres = build(
            &library([tagged.clone(), analysed.clone()].concat()),
            &styles,
            &TestLabels,
        );
        assert_eq!(genres.len(), 1);
        assert_eq!(genres[0].key, "hiphop");
        assert_eq!(genres[0].name, "Hip-Hop");
        assert_eq!(
            genres[0]
                .tracks
                .iter()
                .map(|track| track.key.as_str())
                .collect::<Vec<_>>(),
            [tagged, analysed]
                .concat()
                .iter()
                .map(|track| track.key.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn genres_under_five_songs_are_left_out() {
        let rock: Vec<Track> = (1..=5)
            .map(|i| track(&format!("r{i}"), Some("Rock"), None))
            .collect();
        let jazz: Vec<Track> = (1..=4)
            .map(|i| track(&format!("j{i}"), Some("Jazz"), None))
            .collect();
        assert_eq!(
            build(
                &library([rock, jazz].concat()),
                &HashMap::new(),
                &TestLabels
            )
            .iter()
            .map(|genre| genre.name.as_str())
            .collect::<Vec<_>>(),
            vec!["Rock"]
        );
    }

    #[test]
    fn biggest_genre_first() {
        let rock: Vec<Track> = (1..=5)
            .map(|i| track(&format!("r{i}"), Some("Rock"), None))
            .collect();
        let pop: Vec<Track> = (1..=7)
            .map(|i| track(&format!("p{i}"), Some("Pop"), None))
            .collect();
        assert_eq!(
            build(&library([rock, pop].concat()), &HashMap::new(), &TestLabels)
                .iter()
                .map(|genre| genre.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Pop", "Rock"]
        );
    }

    #[test]
    fn an_album_joins_with_two_songs_and_at_least_half_of_them() {
        let tracks = vec![
            track("m1", Some("Rock"), Some("Mostly")),
            track("m2", Some("Rock"), Some("Mostly")),
            track("m3", Some("Jazz"), Some("Mostly")),
            track("o1", Some("Rock"), Some("Once")),
            track("o2", Some("Jazz"), Some("Once")),
            track("f1", Some("Rock"), Some("Few")),
            track("f2", Some("Rock"), Some("Few")),
        ]
        .into_iter()
        .chain((3..=6).map(|i| track(&format!("f{i}"), Some("Jazz"), Some("Few"))))
        .collect();
        let genres = build(&library(tracks), &HashMap::new(), &TestLabels);
        let rock = genres.iter().find(|genre| genre.name == "Rock").unwrap();
        assert_eq!(
            vec!["Mostly"],
            rock.albums
                .iter()
                .map(|album| album.key.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_out_of_range_style_index_is_ignored_instead_of_panicking() {
        let styles = vec![
            StyleScore {
                label: 999,
                score: 0.9,
            },
            style("Hip Hop---Trap", 0.4),
        ];
        assert_eq!(model_genres(&styles, &TestLabels), vec!["Hip Hop"]);
    }
}
