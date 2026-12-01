//! The Home grid: favourites first, then unplayed songs that sound like what you play.
//! Ported from `radio/SpeedDial.kt`. The same day gives the same grid, so it only changes overnight.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

/// One tile candidate. `vector` is null until the song has been analysed.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub key: String,
    pub vector: Option<Vec<f32>>,
    pub plays: i32,
    pub skips: i32,
    pub liked: bool,
    pub artist_key: Option<String>,
    pub album_key: Option<String>,
}

impl Song {
    pub const LIKE_WORTH: i32 = 3;

    /// Plays plus the worth of a like.
    pub fn score(&self) -> i32 {
        self.plays + if self.liked { Self::LIKE_WORTH } else { 0 }
    }
}

const MAX_FAVOURITES: usize = 4;
const MAX_PER_ARTIST: usize = 2;
const COPY_SIMILARITY: f32 = 0.985;
const VERSION_MIN_SIMILARITY: f32 = 0.80;
const DISCOVERY_POOL: usize = 40;

/// Picks up to `size` songs for a day. `is_same_song` decides whether two close-sounding songs are
/// versions of one another; pass a no-op predicate when that check isn't available.
pub fn pick<F>(songs: &[Song], day: i64, size: usize, is_same_song: F) -> Vec<Song>
where
    F: Fn(&Song, &Song) -> bool,
{
    let mut rng = StdRng::seed_from_u64(day as u64);
    pick_with_rng(songs, size, is_same_song, &mut rng)
}

/// The Kotlin default: a grid with no check for two songs being versions of one another.
pub fn pick_without_check(songs: &[Song], day: i64, size: usize) -> Vec<Song> {
    pick(songs, day, size, |_, _| false)
}

/// The same choices as `pick`, with the day's random generator supplied by the caller.
pub fn pick_with_rng<R, F>(songs: &[Song], size: usize, is_same_song: F, rng: &mut R) -> Vec<Song>
where
    R: Rng + ?Sized,
    F: Fn(&Song, &Song) -> bool,
{
    let usable: Vec<&Song> = songs
        .iter()
        .filter(|song| song.skips <= song.plays / 2 || song.skips == 0)
        .collect();
    let mut chosen: Vec<&Song> = Vec::with_capacity(size);

    let mut favourites: Vec<&Song> = usable
        .iter()
        .copied()
        .filter(|song| song.score() > 0)
        .collect();
    favourites.sort_by(|a, b| b.score().cmp(&a.score()).then_with(|| a.key.cmp(&b.key)));
    for song in favourites {
        if chosen.len() < MAX_FAVOURITES.min(size) && fits(song, &chosen, &is_same_song) {
            chosen.push(song);
        }
    }

    let taste = taste(&usable);
    let unplayed: Vec<&Song> = usable
        .iter()
        .copied()
        .filter(|song| !chosen.iter().any(|picked| picked.key == song.key) && song.score() == 0)
        .collect();
    let mut discoveries: Vec<&Song> = if let Some(taste) = taste {
        // Shuffling only the nearest songs keeps every pick relevant while still changing daily.
        let mut nearest: Vec<(f32, &Song)> = unplayed
            .iter()
            .filter_map(|song| {
                song.vector
                    .as_ref()
                    .map(|vector| (dot(vector, &taste), *song))
            })
            .collect();
        nearest.sort_by(|a, b| b.0.total_cmp(&a.0));
        let pool_size = unplayed.len().div_ceil(2).min(DISCOVERY_POOL);
        let mut pool: Vec<&Song> = nearest
            .into_iter()
            .take(pool_size)
            .map(|(_, song)| song)
            .collect();
        pool.shuffle(rng);
        pool
    } else {
        let mut pool = unplayed.clone();
        pool.shuffle(rng);
        pool
    };
    let mut leftovers: Vec<&Song> = usable
        .iter()
        .copied()
        .filter(|song| {
            !chosen.iter().any(|picked| picked.key == song.key)
                && !discoveries.iter().any(|pick| pick.key == song.key)
        })
        .collect();
    leftovers.shuffle(rng);
    discoveries.extend(leftovers);

    for song in discoveries {
        if chosen.len() >= size {
            break;
        }
        if fits(song, &chosen, &is_same_song) {
            chosen.push(song);
        }
    }
    chosen.into_iter().cloned().collect()
}

fn fits(song: &Song, chosen: &[&Song], is_same_song: &impl Fn(&Song, &Song) -> bool) -> bool {
    if let Some(album) = &song.album_key
        && chosen
            .iter()
            .any(|other| other.album_key.as_ref() == Some(album))
    {
        return false;
    }
    if let Some(artist) = &song.artist_key {
        let from_artist = chosen
            .iter()
            .filter(|other| other.artist_key.as_ref() == Some(artist))
            .count();
        if from_artist >= MAX_PER_ARTIST {
            return false;
        }
    }
    let Some(vector) = song.vector.as_ref() else {
        return true;
    };
    !chosen.iter().any(|other| {
        other.vector.as_ref().is_some_and(|other_vector| {
            let similarity = dot(other_vector, vector);
            similarity >= COPY_SIMILARITY
                || (similarity >= VERSION_MIN_SIMILARITY && is_same_song(other, song))
        })
    })
}

/// The average sound of what you've played, with favourites counting more. Null with no history.
fn taste(songs: &[&Song]) -> Option<Vec<f32>> {
    let played: Vec<&Song> = songs
        .iter()
        .copied()
        .filter(|song| song.score() > 0 && song.vector.is_some())
        .collect();
    let mut out = vec![0.0; played.first()?.vector.as_ref()?.len()];
    for song in &played {
        let vector = song.vector.as_ref()?;
        let weight = song.score() as f32;
        for (i, value) in out.iter_mut().enumerate() {
            if let Some(&component) = vector.get(i) {
                *value += component * weight;
            }
        }
    }
    let norm: f32 = out.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut out {
            *value /= norm;
        }
    }
    Some(out)
}

/// The dot product over the dimensions both vectors have.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn song(key: &str, degrees: Option<f64>) -> Song {
        let vector = degrees.map(|degrees| {
            let r = degrees.to_radians();
            vec![r.cos() as f32, r.sin() as f32]
        });
        Song {
            key: key.to_owned(),
            vector,
            plays: 0,
            skips: 0,
            liked: false,
            artist_key: Some(key.to_owned()),
            album_key: Some(key.to_owned()),
        }
    }

    fn keys(picked: &[Song]) -> Vec<&str> {
        picked.iter().map(|song| song.key.as_str()).collect()
    }

    #[test]
    fn the_favourites_come_first() {
        let songs = vec![
            Song {
                plays: 1,
                ..song("rare", None)
            },
            Song {
                plays: 9,
                ..song("most", None)
            },
            Song {
                plays: 4,
                ..song("some", None)
            },
        ];
        assert_eq!(
            keys(&pick_without_check(&songs, 1, 3)),
            ["most", "some", "rare"]
        );
    }

    #[test]
    fn a_like_counts_towards_a_favourite() {
        let songs = vec![
            Song {
                plays: 1,
                ..song("played", None)
            },
            Song {
                liked: true,
                ..song("liked", None)
            },
        ];
        assert_eq!(keys(&pick_without_check(&songs, 1, 1)), ["liked"]);
    }

    #[test]
    fn the_rest_are_unplayed_songs_that_sound_like_your_taste() {
        let favourites: Vec<Song> = [0.0, 12.0, -12.0, 24.0]
            .into_iter()
            .enumerate()
            .map(|(i, degrees)| Song {
                plays: 5,
                ..song(&format!("f{i}"), Some(degrees))
            })
            .collect();
        let mut songs = favourites;
        songs.push(song("near", Some(36.0)));
        songs.push(song("far", Some(170.0)));
        let picked_songs = pick_without_check(&songs, 1, 5);
        let picked = keys(&picked_songs);
        assert!(picked.contains(&"near"));
        assert!(!picked.contains(&"far"));
    }

    #[test]
    fn a_song_you_keep_skipping_is_left_out() {
        let songs = vec![
            Song {
                plays: 3,
                skips: 5,
                ..song("skipped", None)
            },
            Song {
                plays: 1,
                ..song("other", None)
            },
        ];
        assert_eq!(keys(&pick_without_check(&songs, 1, 2)), ["other"]);
    }

    #[test]
    fn one_album_takes_one_tile() {
        let songs = vec![
            Song {
                plays: 9,
                album_key: Some("a".to_owned()),
                ..song("a1", None)
            },
            Song {
                plays: 8,
                album_key: Some("a".to_owned()),
                ..song("a2", None)
            },
            Song {
                plays: 1,
                ..song("b", None)
            },
        ];
        assert_eq!(keys(&pick_without_check(&songs, 1, 3)), ["a1", "b"]);
    }

    #[test]
    fn one_artist_takes_at_most_two_tiles() {
        let songs = vec![
            Song {
                plays: 9,
                artist_key: Some("x".to_owned()),
                ..song("x1", None)
            },
            Song {
                plays: 8,
                artist_key: Some("x".to_owned()),
                ..song("x2", None)
            },
            Song {
                plays: 7,
                artist_key: Some("x".to_owned()),
                ..song("x3", None)
            },
            Song {
                plays: 1,
                ..song("y", None)
            },
        ];
        assert_eq!(keys(&pick_without_check(&songs, 1, 4)), ["x1", "x2", "y"]);
    }

    #[test]
    fn two_copies_of_a_song_take_one_tile() {
        let songs = vec![
            Song {
                plays: 9,
                ..song("copy1", Some(40.0))
            },
            Song {
                plays: 8,
                ..song("copy2", Some(40.5))
            },
            Song {
                plays: 1,
                ..song("other", Some(90.0))
            },
        ];
        assert_eq!(keys(&pick_without_check(&songs, 1, 3)), ["copy1", "other"]);
    }

    #[test]
    fn two_language_versions_of_a_song_take_one_tile() {
        let songs = vec![
            Song {
                plays: 9,
                ..song("aaruyire", Some(0.0))
            },
            Song {
                plays: 8,
                ..song("tere-bina", Some(25.0))
            },
            Song {
                plays: 1,
                ..song("other", Some(80.0))
            },
        ];
        let picked = pick(&songs, 1, 3, |a, b| {
            HashSet::from([a.key.as_str(), b.key.as_str()])
                == HashSet::from(["aaruyire", "tere-bina"])
        });
        assert_eq!(keys(&picked), ["aaruyire", "other"]);
    }

    #[test]
    fn it_stays_the_same_within_a_day() {
        let mut songs: Vec<Song> = (0..60)
            .map(|i| song(&format!("s{i}"), Some(i as f64 * 3.0)))
            .collect();
        songs.push(Song {
            plays: 2,
            ..song("played", None)
        });
        assert_eq!(
            pick_without_check(&songs, 5, 9),
            pick_without_check(&songs, 5, 9)
        );
    }

    #[test]
    fn it_changes_from_day_to_day() {
        let mut songs: Vec<Song> = (0..60)
            .map(|i| song(&format!("s{i}"), Some(i as f64 * 3.0)))
            .collect();
        songs.push(Song {
            plays: 2,
            ..song("played", None)
        });
        let days: Vec<Vec<String>> = (1..=5)
            .map(|day| {
                pick_without_check(&songs, day, 9)
                    .into_iter()
                    .map(|song| song.key)
                    .collect()
            })
            .collect();
        assert!(days.iter().any(|day| day != &days[0]));
    }

    #[test]
    fn it_still_fills_up_with_no_history_and_no_analysis() {
        let songs: Vec<Song> = (0..20).map(|i| song(&format!("s{i}"), None)).collect();
        assert_eq!(pick_without_check(&songs, 1, 9).len(), 9);
    }

    #[test]
    fn a_small_library_gives_what_it_has() {
        let songs = vec![song("a", None), song("b", None)];
        assert_eq!(pick_without_check(&songs, 1, 9).len(), 2);
    }
}
