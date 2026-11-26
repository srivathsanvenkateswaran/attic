//! Song radio: pick the nearest sound, adjusted for composer, taste and flow.
//! Ported from `radio/RadioEngine.kt`. The caller supplies the songs, the sound vectors and a
//! predicate for two songs being versions of one another; nothing here reads a database.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use attic_core::records::FlowTraits;

/// The language tag for a song without vocals. Such a song fits any session.
pub const NO_VOCALS: &str = "none";
/// The seed key of a collection session. No song has this key.
pub const COLLECTION_SEED: &str = "collection:";
/// How much flow can move a candidate. Kept under the composer boost and far under the spread of sound similarity.
pub const FLOW_WEIGHT: f32 = 0.02;

const SEED_WEIGHT: f32 = 0.5;
const COMPOSER_BOOST: f32 = 0.03;
const UNLABELLED_PENALTY: f32 = 0.03;
const CROSS_MIN_SIMILARITY: f32 = 0.72;
/// A typical pair of songs in the library scored 0.54, so this keeps out unrelated music.
const MIN_SIMILARITY: f32 = 0.62;
const VERSION_MIN_SIMILARITY: f32 = 0.80;
const DUPLICATE_SIMILARITY: f32 = 0.985;
const MAX_PER_ALBUM: usize = 2;
const MAX_IN_A_ROW: usize = 2;
const LANGUAGE_WINDOW: usize = 5;

/// What radio knows about one analysed song. `vector` is a unit vector.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioSong {
    pub key: String,
    pub vector: Vec<f32>,
    pub language: Option<String>,
    pub artist_key: Option<String>,
    pub album_key: Option<String>,
    pub affinity: f32,
    /// Normalised names from the composer tag. Empty when the file has none.
    pub composer_keys: HashSet<String>,
    /// Tempo, energy and key from transition analysis, for ordering picks that follow on well.
    pub flow: Option<FlowTraits>,
}

impl RadioSong {
    pub const NO_VOCALS: &'static str = NO_VOCALS;

    /// A song with no labels, taste or flow. Callers fill in what analysis knows.
    pub fn new(key: impl Into<String>, vector: Vec<f32>) -> Self {
        Self {
            key: key.into(),
            vector,
            language: None,
            artist_key: None,
            album_key: None,
            affinity: 0.0,
            composer_keys: HashSet::new(),
            flow: None,
        }
    }
}

/// How well `next` follows on from `previous`, -0.5 to 1: the mean of whichever of tempo, energy and key
/// both songs have, 0 when they share none. Pure arithmetic, so radio's order stays deterministic.
pub struct Flow;

impl Flow {
    pub fn score(previous: Option<&FlowTraits>, next: Option<&FlowTraits>) -> f32 {
        let (Some(previous), Some(next)) = (previous, next) else {
            return 0.0;
        };
        let mut sum = 0.0;
        let mut parts = 0;
        if let Some(score) = tempo(
            previous.outro_bpm.or(previous.intro_bpm),
            next.intro_bpm.or(next.outro_bpm),
        ) {
            sum += score;
            parts += 1;
        }
        if let (Some(a), Some(b)) = (previous.energy, next.energy) {
            sum += (1.0 - 2.0 * (a - b).abs()).clamp(-0.5, 1.0);
            parts += 1;
        }
        if let (Some(a), Some(b)) = (previous.key, next.key) {
            sum += match camelot_distance(a, b) {
                0 | 1 => 1.0,
                2 => 0.0,
                _ => -0.5,
            };
            parts += 1;
        }
        if parts == 0 { 0.0 } else { sum / parts as f32 }
    }
}

/// Within 3 % (half and double time allowed) +1, falling to 0 at 8 %, -0.5 beyond.
fn tempo(a: Option<f64>, b: Option<f64>) -> Option<f32> {
    let (Some(a), Some(b)) = (a, b) else {
        return None;
    };
    if a <= 0.0 || b <= 0.0 {
        return None;
    }
    let mut ratio = b / a;
    while ratio > 1.5 {
        ratio /= 2.0;
    }
    while ratio < 0.75 {
        ratio *= 2.0;
    }
    let gap = (1.0 - ratio).abs();
    Some(if gap <= 0.03 {
        1.0
    } else if gap <= 0.08 {
        (1.0 - (gap - 0.03) / 0.05) as f32
    } else {
        -0.5
    })
}

/// Steps apart on the Camelot wheel (0–6), counting a relative major/minor pair as one step.
fn camelot_distance(a: i32, b: i32) -> i32 {
    fn position(key: i32) -> (i32, bool) {
        let minor = key >= 12;
        // Relative minor shares the major's position: A minor (21) sits with C major (0).
        let root = if minor { key - 9 } else { key }.rem_euclid(12);
        ((root * 7).rem_euclid(12), minor)
    }
    let (pa, ma) = position(a);
    let (pb, mb) = position(b);
    let around = (pa - pb).abs();
    around.min(12 - around) + i32::from(ma != mb)
}

/// One radio session. `cross_every` is how often a song from another language may appear.
#[derive(Debug, Clone)]
pub struct RadioState {
    pub seed_key: String,
    pub cross_every: usize,
    pub recent: HashSet<String>,
    /// A sound to steer toward in place of the seed song's: a genre's centre or a collection's average.
    pub seed_vector: Option<Vec<f32>>,
    /// Songs never to pick, with every other version of them: the collection the seed came from.
    pub exclude: HashSet<String>,
    /// When set, picks keep to these languages instead of following the session's, and none crosses over.
    /// Mood radio sets this from the listener's interests.
    pub languages: Option<HashSet<String>>,
    played_keys: Vec<String>,
    skipped_keys: HashSet<String>,
    since_cross: usize,
    pending_cross: Option<String>,
}

impl RadioState {
    pub const COLLECTION_SEED: &'static str = COLLECTION_SEED;

    /// A session seeded by one song. That song is already in the session and never comes back.
    pub fn new(seed_key: impl Into<String>, cross_every: usize) -> Self {
        let seed_key = seed_key.into();
        let mut played_keys = Vec::new();
        // A collection's seed key names no song; a genre's names the song already playing.
        if seed_key != COLLECTION_SEED {
            played_keys.push(seed_key.clone());
        }
        Self {
            seed_key,
            cross_every,
            recent: HashSet::new(),
            seed_vector: None,
            exclude: HashSet::new(),
            languages: None,
            played_keys,
            skipped_keys: HashSet::new(),
            since_cross: 0,
            pending_cross: None,
        }
    }

    /// A session seeded by a collection (a playlist, favourites) rather than a song: its seed is the
    /// normalised average of the collection's sounds, its songs are never picked, and picks keep to
    /// the collection's languages.
    pub fn for_collection(
        members: &[RadioSong],
        recent: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        let languages: HashSet<String> = members
            .iter()
            .filter_map(|song| song.language.as_deref())
            .filter(|language| *language != NO_VOCALS)
            .map(str::to_owned)
            .collect();
        let vectors: Vec<Vec<f32>> = members.iter().map(|song| song.vector.clone()).collect();
        // Kotlin requires one vector; an empty collection gets an empty vector here instead of failing.
        let centre = Centroid::of(&vectors)
            .unwrap_or_else(|| vec![0.0; members.first().map_or(0, |song| song.vector.len())]);
        let mut state = Self::new(COLLECTION_SEED, usize::MAX);
        state.recent = recent
            .into_iter()
            .map(|key| key.as_ref().to_owned())
            .collect();
        state.seed_vector = Some(centre);
        state.exclude = members.iter().map(|song| song.key.clone()).collect();
        state.languages = (!languages.is_empty()).then_some(languages);
        state
    }

    /// Keys already queued, including the seed song.
    pub fn played_keys(&self) -> &[String] {
        &self.played_keys
    }

    /// The cross-language pick just returned, so the controller can mark it as one.
    pub fn pending_cross(&self) -> Option<&str> {
        self.pending_cross.as_deref()
    }

    /// Records a song as queued, so it can't be picked again and steers what comes next.
    pub fn played(&mut self, key: &str) {
        self.played_keys.push(key.to_owned());
        if Some(key) == self.pending_cross.as_deref() {
            self.since_cross = 0;
        } else {
            self.since_cross += 1;
        }
        self.pending_cross = None;
    }

    /// A skipped or removed song is never queued again, and the session moves away from its sound.
    pub fn skipped(&mut self, key: &str) {
        self.skipped_keys.insert(key.to_owned());
    }
}

/// Picks the next song: nearest in sound to the session so far, then adjusted for composer, taste and
/// how well it follows on from the last song, filtered to the session's language and to one version
/// of each song.
pub struct RadioEngine<F>
where
    F: Fn(&RadioSong, &RadioSong) -> bool,
{
    songs: Vec<RadioSong>,
    by_key: HashMap<String, usize>,
    /// Whether two close-sounding songs are really one song. Slow, so it runs on as few pairs as possible.
    is_same_song: F,
    same_song_answers: RefCell<HashMap<(String, String), bool>>,
}

impl<F> RadioEngine<F>
where
    F: Fn(&RadioSong, &RadioSong) -> bool,
{
    pub fn new(songs: Vec<RadioSong>, is_same_song: F) -> Self {
        let by_key = songs
            .iter()
            .enumerate()
            .map(|(i, song)| (song.key.clone(), i))
            .collect();
        Self {
            songs,
            by_key,
            is_same_song,
            same_song_answers: RefCell::new(HashMap::new()),
        }
    }

    /// Nothing, if no song is close enough. `queue_would_end` accepts the closest left, so music keeps playing.
    pub fn next(&self, state: &mut RadioState, queue_would_end: bool) -> Option<&RadioSong> {
        // Genre radio keeps its opening song's details (language, artist) and steers by the genre's centre;
        // a collection's seed is no song, so it is only the vector.
        let seed: Cow<'_, RadioSong> = match self.by_key.get(&state.seed_key) {
            Some(&i) => Cow::Borrowed(&self.songs[i]),
            None => {
                let vector = state.seed_vector.as_ref()?;
                Cow::Owned(RadioSong::new(state.seed_key.clone(), vector.clone()))
            }
        };
        let played: Vec<&RadioSong> = state
            .played_keys
            .iter()
            .filter_map(|key| self.by_key.get(key).map(|&i| &self.songs[i]))
            .collect();
        let session_language = session_language(&played).or_else(|| seed.language.clone());
        // A seed vector steers in place of the seed song's own sound.
        let steer = state.seed_vector.as_ref().unwrap_or(&seed.vector);
        let query = query(steer, &played, &state.skipped_keys);
        // A collection's own songs count as played for spotting other versions of them.
        let heard: Vec<&RadioSong> = if state.exclude.is_empty() {
            played.clone()
        } else {
            played
                .iter()
                .copied()
                .chain(
                    state
                        .exclude
                        .iter()
                        .filter_map(|key| self.by_key.get(key).map(|&i| &self.songs[i])),
                )
                .collect()
        };

        // The song the pick will follow, for the flow term. A collection's first pick follows nothing.
        let previous = played.last().copied();
        let mut ranked: Vec<Candidate<'_>> = self
            .songs
            .iter()
            .filter(|song| {
                !state.played_keys.contains(&song.key)
                    && !state.skipped_keys.contains(&song.key)
                    && !state.exclude.contains(&song.key)
            })
            .map(|song| Candidate {
                song,
                similarity: dot(&query, &song.vector),
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.score_for(&seed, previous)
                .total_cmp(&a.score_for(&seed, previous))
        });

        if state.since_cross + 1 >= state.cross_every {
            let cross = self.first_usable(&ranked, &heard, |candidate| {
                is_other_language(candidate.song, session_language.as_deref())
                    && candidate.similarity >= CROSS_MIN_SIMILARITY
                    && fits_caps(candidate.song, &played)
                    && !state.recent.contains(&candidate.song.key)
            });
            if let Some(cross) = cross {
                state.pending_cross = Some(cross.key.clone());
                return Some(cross);
            }
        }

        let close = |candidate: &Candidate<'_>| candidate.similarity >= MIN_SIMILARITY;
        let in_language = |candidate: &Candidate<'_>| {
            if candidate.song.language.as_deref() == Some(NO_VOCALS) {
                candidate.similarity >= CROSS_MIN_SIMILARITY
            } else if let Some(languages) = &state.languages {
                candidate
                    .song
                    .language
                    .as_ref()
                    .is_none_or(|language| languages.contains(language))
            } else {
                is_session_language(candidate.song, session_language.as_deref())
            }
        };
        self.first_usable(&ranked, &heard, |candidate| {
            close(candidate)
                && in_language(candidate)
                && fits_caps(candidate.song, &played)
                && !state.recent.contains(&candidate.song.key)
        })
        .or_else(|| {
            self.first_usable(&ranked, &heard, |candidate| {
                close(candidate) && in_language(candidate) && fits_caps(candidate.song, &played)
            })
        })
        .or_else(|| {
            self.first_usable(&ranked, &heard, |candidate| {
                close(candidate) && in_language(candidate)
            })
        })
        .or_else(|| {
            if queue_would_end {
                self.first_usable(&ranked, &heard, close)
                    .or_else(|| self.first_usable(&ranked, &heard, |_| true))
            } else {
                None
            }
        })
    }

    fn first_usable<'a, 'b>(
        &self,
        ranked: &'b [Candidate<'a>],
        played: &[&RadioSong],
        allowed: impl Fn(&Candidate<'a>) -> bool,
    ) -> Option<&'a RadioSong> {
        ranked
            .iter()
            .find(|candidate| {
                allowed(candidate) && played.iter().all(|song| !self.same(song, candidate.song))
            })
            .map(|candidate| candidate.song)
    }

    fn same(&self, played: &RadioSong, candidate: &RadioSong) -> bool {
        let similarity = dot(&played.vector, &candidate.vector);
        if similarity >= DUPLICATE_SIMILARITY {
            return true;
        }
        if similarity < VERSION_MIN_SIMILARITY {
            return false;
        }
        let pair = if played.key <= candidate.key {
            (played.key.clone(), candidate.key.clone())
        } else {
            (candidate.key.clone(), played.key.clone())
        };
        let cached = self.same_song_answers.borrow().get(&pair).copied();
        if let Some(answer) = cached {
            return answer;
        }
        let answer = (self.is_same_song)(played, candidate);
        self.same_song_answers.borrow_mut().insert(pair, answer);
        answer
    }
}

struct Candidate<'a> {
    song: &'a RadioSong,
    similarity: f32,
}

impl Candidate<'_> {
    fn score_for(&self, seed: &RadioSong, previous: Option<&RadioSong>) -> f32 {
        let mut score = self.similarity + self.song.affinity;
        if same_composer(self.song, seed) {
            score += COMPOSER_BOOST;
        }
        if self.song.language.is_none() {
            score -= UNLABELLED_PENALTY;
        }
        score
            + FLOW_WEIGHT
                * Flow::score(
                    previous.and_then(|song| song.flow.as_ref()),
                    self.song.flow.as_ref(),
                )
    }
}

/// Shares a composer with the seed. With a composer tag on both songs that tag decides; otherwise
/// the lead artist stands in, which for a film soundtrack filed by music director is the composer.
fn same_composer(song: &RadioSong, seed: &RadioSong) -> bool {
    if !song.composer_keys.is_empty() && !seed.composer_keys.is_empty() {
        song.composer_keys
            .iter()
            .any(|composer| seed.composer_keys.contains(composer))
    } else {
        song.artist_key.is_some() && song.artist_key == seed.artist_key
    }
}

fn fits_caps(song: &RadioSong, played: &[&RadioSong]) -> bool {
    if let Some(album) = &song.album_key {
        let from_album = played
            .iter()
            .filter(|other| other.album_key.as_ref() == Some(album))
            .count();
        if from_album >= MAX_PER_ALBUM {
            return false;
        }
    }
    if let Some(artist) = &song.artist_key
        && played.len() >= MAX_IN_A_ROW
        && played[played.len() - MAX_IN_A_ROW..]
            .iter()
            .all(|other| other.artist_key.as_ref() == Some(artist))
    {
        return false;
    }
    true
}

/// The most common known language in the last few songs. A tie goes to the most recent.
fn session_language(played: &[&RadioSong]) -> Option<String> {
    let recent: Vec<&str> = played
        .iter()
        .rev()
        .take(LANGUAGE_WINDOW)
        .filter_map(|song| song.language.as_deref())
        .filter(|language| *language != NO_VOCALS)
        .collect();
    let mut languages: Vec<&str> = Vec::new();
    for language in &recent {
        if !languages.contains(language) {
            languages.push(language);
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for language in languages {
        let count = recent.iter().filter(|other| **other == language).count();
        if best.is_none_or(|(_, best_count)| count > best_count) {
            best = Some((language, count));
        }
    }
    best.map(|(language, _)| language.to_owned())
}

fn is_session_language(song: &RadioSong, session: Option<&str>) -> bool {
    song.language.is_none() || session.is_none() || song.language.as_deref() == session
}

fn is_other_language(song: &RadioSong, session: Option<&str>) -> bool {
    song.language
        .as_deref()
        .is_some_and(|language| language != NO_VOCALS && Some(language) != session)
}

/// Half the seed, half recent songs with newer ones counting more. Skipped songs count against.
fn query(seed: &[f32], played: &[&RadioSong], skipped: &HashSet<String>) -> Vec<f32> {
    let mut out: Vec<f32> = seed.to_vec();
    for value in &mut out {
        *value *= SEED_WEIGHT;
    }
    let mut weight = (1.0 - SEED_WEIGHT) / 2.0;
    for song in played.iter().rev() {
        let signed = if skipped.contains(&song.key) {
            -weight
        } else {
            weight
        };
        for (i, value) in out.iter_mut().enumerate() {
            if let Some(&component) = song.vector.get(i) {
                *value += signed * component;
            }
        }
        weight /= 2.0;
    }
    let norm: f32 = out.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut out {
            *value /= norm;
        }
    }
    out
}

/// The dot product over the dimensions both vectors have.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The middle of a group of songs' sound, for radio that starts from a genre rather than one song.
pub struct Centroid;

impl Centroid {
    /// The normalised mean of unit `vectors`, or None for none (or vectors that cancel out).
    pub fn of(vectors: &[Vec<f32>]) -> Option<Vec<f32>> {
        let first = vectors.first()?;
        let mut sum = vec![0.0; first.len()];
        for vector in vectors {
            for (i, value) in sum.iter_mut().enumerate() {
                if let Some(&component) = vector.get(i) {
                    *value += component;
                }
            }
        }
        let norm: f32 = sum.iter().map(|value| value * value).sum::<f32>().sqrt();
        if norm == 0.0 {
            return None;
        }
        for value in &mut sum {
            *value /= norm;
        }
        Some(sum)
    }

    /// The key whose vector is closest to `centre`, the song a genre's radio opens with.
    pub fn nearest(centre: &[f32], vectors: &HashMap<String, Vec<f32>>) -> Option<String> {
        let mut keys: Vec<&str> = vectors.keys().map(String::as_str).collect();
        keys.sort_unstable();
        keys.into_iter()
            .min_by(|a, b| dot(centre, &vectors[*b]).total_cmp(&dot(centre, &vectors[*a])))
            .map(str::to_owned)
    }
}

/// Turns the listening log into the numbers radio uses.
pub struct RadioTaste;

impl RadioTaste {
    const BASE_SHARE: f64 = 0.1;
    const SMOOTHING: f64 = 4.0;

    /// One song in this many comes from another language, adjusted by how those picks went.
    pub fn cross_every(finished: i32, skipped: i32) -> usize {
        let share = Self::BASE_SHARE * (f64::from(finished) + Self::SMOOTHING)
            / (f64::from(skipped) + Self::SMOOTHING);
        // Kotlin's roundToInt is round-half-up, matching f64::round.
        let every = (1.0 / share).round() as i64;
        every.clamp(3, 30) as usize
    }

    /// A small nudge up or down, kept below the differences that sound similarity makes.
    pub fn affinity(liked: bool, finished: i32, skipped: i32) -> f32 {
        let mut score = if liked { 0.03 } else { 0.0 };
        score += 0.01 * finished.min(3) as f32;
        score -= 0.03 * skipped.min(3) as f32;
        score
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn traits(bpm: Option<f64>, energy: Option<f32>, key: Option<i32>) -> FlowTraits {
        FlowTraits {
            track_key: "traits".to_owned(),
            intro_bpm: bpm,
            intro_beat_confidence: Some(1.0),
            outro_bpm: bpm,
            outro_beat_confidence: Some(1.0),
            energy,
            key,
            key_confidence: Some(1.0),
        }
    }

    /// Songs on a circle, so an angle sets how similar two songs are: cosine of the angle between them.
    fn song(key: &str, degrees: f64) -> RadioSong {
        let r = degrees.to_radians();
        RadioSong {
            key: key.to_owned(),
            vector: vec![r.cos() as f32, r.sin() as f32],
            language: Some("ta".to_owned()),
            artist_key: Some(key.to_owned()),
            album_key: Some(key.to_owned()),
            affinity: 0.0,
            composer_keys: HashSet::new(),
            flow: None,
        }
    }

    fn composers(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn engine(songs: Vec<RadioSong>) -> RadioEngine<impl Fn(&RadioSong, &RadioSong) -> bool> {
        RadioEngine::new(songs, |_, _| false)
    }

    fn chain<F>(engine: &RadioEngine<F>, seed: &str, n: usize) -> Vec<String>
    where
        F: Fn(&RadioSong, &RadioSong) -> bool,
    {
        chain_cross(engine, seed, n, 1000)
    }

    fn chain_cross<F>(
        engine: &RadioEngine<F>,
        seed: &str,
        n: usize,
        cross_every: usize,
    ) -> Vec<String>
    where
        F: Fn(&RadioSong, &RadioSong) -> bool,
    {
        let mut state = RadioState::new(seed, cross_every);
        let mut picked = Vec::new();
        for _ in 0..n {
            let Some(next) = engine.next(&mut state, false) else {
                break;
            };
            picked.push(next.key.clone());
            state.played(&next.key);
        }
        picked
    }

    fn from_collection<F>(
        engine: &RadioEngine<F>,
        members: &[RadioSong],
        n: usize,
        recent: HashSet<String>,
    ) -> Vec<String>
    where
        F: Fn(&RadioSong, &RadioSong) -> bool,
    {
        let mut state = RadioState::for_collection(members, recent);
        let mut picked = Vec::new();
        for _ in 0..n {
            let Some(next) = engine.next(&mut state, false) else {
                break;
            };
            picked.push(next.key.clone());
            state.played(&next.key);
        }
        picked
    }

    fn assert_close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected}, got {actual}"
        );
    }

    // ---- flow ----

    #[test]
    fn of_two_equally_close_songs_the_one_that_flows_comes_first() {
        let seed = traits(Some(124.0), Some(0.6), Some(9)); // A major
        let e = engine(vec![
            RadioSong {
                flow: Some(seed.clone()),
                ..song("seed", 0.0)
            },
            RadioSong {
                flow: Some(traits(Some(97.0), Some(0.1), Some(3))),
                ..song("clash", -20.0)
            }, // D# major, slow and calm
            RadioSong {
                flow: Some(traits(Some(125.0), Some(0.65), Some(4))),
                ..song("flows", 20.0)
            }, // E major, a fifth up
        ]);
        assert_eq!(chain(&e, "seed", 2), ["flows", "clash"]);
        // Mirrored, so it isn't the angle's sign that decides.
        let mirrored = engine(vec![
            RadioSong {
                flow: Some(seed.clone()),
                ..song("seed", 0.0)
            },
            RadioSong {
                flow: Some(traits(Some(97.0), Some(0.1), Some(3))),
                ..song("clash", 20.0)
            },
            RadioSong {
                flow: Some(traits(Some(125.0), Some(0.65), Some(4))),
                ..song("flows", -20.0)
            },
        ]);
        assert_eq!(chain(&mirrored, "seed", 2), ["flows", "clash"]);
    }

    #[test]
    fn flow_never_outweighs_a_clearly_closer_sound() {
        let e = engine(vec![
            RadioSong {
                flow: Some(traits(Some(124.0), Some(0.6), Some(9))),
                ..song("seed", 0.0)
            },
            RadioSong {
                flow: Some(traits(Some(80.0), Some(0.0), Some(3))),
                ..song("closer", 10.0)
            },
            RadioSong {
                flow: Some(traits(Some(124.0), Some(0.6), Some(9))),
                ..song("flows", 20.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 1), ["closer"]);
    }

    #[test]
    fn follows_the_last_song_not_the_seed() {
        // After "a" (fast), the fast candidate flows better even though the seed was slow. The session then
        // steers about 4° toward "a", which leaves "slow" a touch closer in sound than "fast".
        let e = engine(vec![
            RadioSong {
                flow: Some(traits(Some(80.0), None, None)),
                ..song("seed", 0.0)
            },
            RadioSong {
                flow: Some(traits(Some(150.0), None, None)),
                ..song("a", -11.0)
            },
            RadioSong {
                flow: Some(traits(Some(80.0), None, None)),
                ..song("slow", 20.0)
            },
            RadioSong {
                flow: Some(traits(Some(151.0), None, None)),
                ..song("fast", -28.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 3), ["a", "fast", "slow"]);
    }

    #[test]
    fn songs_without_traits_rank_as_before() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                flow: Some(traits(Some(120.0), None, None)),
                ..song("far", 40.0)
            },
            song("near", 10.0),
        ]);
        assert_eq!(chain(&e, "seed", 2), ["near", "far"]);
    }

    #[test]
    fn the_same_session_gives_the_same_order() {
        let songs: Vec<RadioSong> = (0..30)
            .map(|i| RadioSong {
                flow: Some(traits(
                    Some(90.0 + (i * 3 % 50) as f64),
                    Some((i % 7) as f32 / 7.0),
                    Some(i % 24),
                )),
                ..song(&format!("s{i}"), (i * 37 % 60 - 30) as f64)
            })
            .collect();
        let mut all = vec![RadioSong {
            flow: Some(traits(Some(110.0), Some(0.5), Some(0))),
            ..song("seed", 0.0)
        }];
        all.extend(songs);
        let first = chain(&engine(all.clone()), "seed", 12);
        for _ in 0..3 {
            assert_eq!(chain(&engine(all.clone()), "seed", 12), first);
        }
    }

    #[test]
    fn flow_scores() {
        assert_close(
            Flow::score(
                Some(&traits(Some(120.0), Some(0.5), Some(0))),
                Some(&traits(Some(121.0), Some(0.5), Some(7))),
            ),
            1.0,
            1e-6,
        );
        assert_close(
            Flow::score(
                Some(&traits(Some(87.0), None, None)),
                Some(&traits(Some(174.0), None, None)),
            ),
            1.0,
            1e-6,
        ); // half time
        assert_close(
            Flow::score(
                Some(&traits(Some(120.0), None, None)),
                Some(&traits(Some(140.0), None, None)),
            ),
            -0.5,
            1e-6,
        );
        assert_close(
            Flow::score(
                Some(&traits(None, None, None)),
                Some(&traits(None, None, None)),
            ),
            0.0,
            0.0,
        );
        assert_close(
            Flow::score(None, Some(&traits(Some(120.0), None, None))),
            0.0,
            0.0,
        );
    }

    #[test]
    fn picks_the_closest_song_first() {
        let e = engine(vec![
            song("seed", 0.0),
            song("far", 40.0),
            song("near", 10.0),
        ]);
        assert_eq!(chain(&e, "seed", 2), ["near", "far"]);
    }

    #[test]
    fn never_repeats_a_song() {
        let e = engine(vec![song("seed", 0.0), song("a", 15.0)]);
        assert_eq!(chain(&e, "seed", 5), ["a"]);
    }

    #[test]
    fn stays_in_the_session_language_outside_the_cross_slot() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 15.0)
            },
            song("tamil", 30.0),
        ]);
        assert_eq!(chain(&e, "seed", 1), ["tamil"]);
    }

    #[test]
    fn the_cross_slot_plays_a_strong_match_from_another_language() {
        let e = engine(vec![
            song("seed", 0.0),
            song("tamil", 30.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 15.0)
            },
            song("tamil2", 50.0),
        ]);
        assert_eq!(chain_cross(&e, "seed", 3, 2), ["tamil", "hindi", "tamil2"]);
    }

    #[test]
    fn a_weak_other_language_match_does_not_get_the_cross_slot() {
        let e = engine(vec![
            song("seed", 0.0),
            song("tamil", 30.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 80.0)
            },
            song("tamil2", 50.0),
        ]);
        assert_eq!(chain_cross(&e, "seed", 2, 2), ["tamil", "tamil2"]);
    }

    #[test]
    fn an_unlabelled_song_never_takes_the_cross_slot() {
        let e = engine(vec![
            song("seed", 0.0),
            song("tamil", 30.0),
            RadioSong {
                language: None,
                ..song("unknown", 15.0)
            },
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 20.0)
            },
        ]);
        let mut state = RadioState::new("seed", 2);
        state.played("tamil");
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("hindi")
        );
    }

    #[test]
    fn an_unlabelled_song_can_play_in_a_session_slot_below_a_labelled_one() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: None,
                ..song("unknown", 15.0)
            },
            song("tamil", -18.0),
        ]);
        assert_eq!(chain(&e, "seed", 2), ["tamil", "unknown"]);
    }

    #[test]
    fn songs_without_vocals_fit_any_session() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some(NO_VOCALS.to_owned()),
                ..song("instrumental", 15.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 1), ["instrumental"]);
    }

    #[test]
    fn another_version_of_a_played_song_is_skipped() {
        let e = RadioEngine::new(
            vec![
                song("aaruyire", 0.0),
                song("tere-bina", 20.0),
                song("other", 50.0),
            ],
            |a, b| {
                HashSet::from([a.key.as_str(), b.key.as_str()])
                    == HashSet::from(["aaruyire", "tere-bina"])
            },
        );
        assert_eq!(chain(&e, "aaruyire", 2), ["other"]);
    }

    #[test]
    fn the_same_song_check_only_runs_on_close_sounding_pairs() {
        let asked = RefCell::new(Vec::new());
        let e = RadioEngine::new(
            vec![
                song("seed", 0.0),
                song("close", 20.0),
                song("distant", 60.0),
            ],
            |_, b: &RadioSong| {
                asked.borrow_mut().push(b.key.clone());
                false
            },
        );
        chain(&e, "seed", 2);
        assert_eq!(asked.borrow().as_slice(), ["close"]);
    }

    #[test]
    fn an_almost_identical_vector_is_treated_as_the_same_song_without_asking() {
        let e = RadioEngine::new(
            vec![song("seed", 0.0), song("copy", 0.5), song("other", 50.0)],
            |_, _| panic!("should not ask"),
        );
        assert_eq!(chain(&e, "seed", 1), ["other"]);
    }

    #[test]
    fn the_seed_composer_gets_a_boost() {
        let e = engine(vec![
            RadioSong {
                artist_key: Some("rahman".to_owned()),
                ..song("seed", 0.0)
            },
            song("other", 10.0),
            RadioSong {
                artist_key: Some("rahman".to_owned()),
                ..song("rahman2", 11.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 1), ["rahman2"]);
    }

    #[test]
    fn a_composer_tag_on_both_songs_decides_the_boost_over_the_artist() {
        // Same performer, different composers: no boost, so the closer song wins.
        let e = engine(vec![
            RadioSong {
                composer_keys: composers(&["ilaiyaraaja"]),
                artist_key: Some("spb".to_owned()),
                ..song("seed", 0.0)
            },
            RadioSong {
                composer_keys: composers(&["devi"]),
                ..song("other", 10.0)
            },
            RadioSong {
                composer_keys: composers(&["rahman"]),
                artist_key: Some("spb".to_owned()),
                ..song("spb2", 11.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 1), ["other"]);
        // Different performers, same composer: the boost goes to the composer's song.
        let f = engine(vec![
            RadioSong {
                composer_keys: composers(&["ilaiyaraaja"]),
                artist_key: Some("spb".to_owned()),
                ..song("seed", 0.0)
            },
            RadioSong {
                composer_keys: composers(&["devi"]),
                ..song("other", 10.0)
            },
            RadioSong {
                composer_keys: composers(&["ilaiyaraaja", "vaali"]),
                artist_key: Some("yesudas".to_owned()),
                ..song("yesudas", 11.0)
            },
        ]);
        assert_eq!(chain(&f, "seed", 1), ["yesudas"]);
    }

    #[test]
    fn without_a_composer_tag_the_artist_stands_in() {
        let e = engine(vec![
            RadioSong {
                artist_key: Some("rahman".to_owned()),
                composer_keys: composers(&["rahman"]),
                ..song("seed", 0.0)
            },
            song("other", 10.0),
            RadioSong {
                artist_key: Some("rahman".to_owned()),
                ..song("rahman2", 11.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 1), ["rahman2"]);
    }

    #[test]
    fn one_artist_cannot_take_more_than_two_slots_in_a_row() {
        let e = engine(vec![
            RadioSong {
                artist_key: Some("x".to_owned()),
                ..song("seed", 0.0)
            },
            RadioSong {
                artist_key: Some("x".to_owned()),
                ..song("x1", 12.0)
            },
            RadioSong {
                artist_key: Some("x".to_owned()),
                ..song("x2", 24.0)
            },
            RadioSong {
                artist_key: Some("x".to_owned()),
                ..song("x3", 36.0)
            },
            RadioSong {
                artist_key: Some("y".to_owned()),
                ..song("y", 48.0)
            },
        ]);
        assert_eq!(chain(&e, "seed", 2), ["x1", "y"]);
    }

    #[test]
    fn an_album_is_capped_at_two_songs_in_a_session() {
        let e = engine(vec![
            RadioSong {
                album_key: Some("a".to_owned()),
                ..song("seed", 0.0)
            },
            RadioSong {
                album_key: Some("a".to_owned()),
                ..song("a1", 12.0)
            },
            RadioSong {
                album_key: Some("a".to_owned()),
                ..song("a2", 24.0)
            },
            song("b", 48.0),
        ]);
        assert_eq!(chain(&e, "seed", 2), ["a1", "b"]);
    }

    #[test]
    fn affinity_moves_a_song_up() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                affinity: -0.2,
                ..song("skipped", 10.0)
            },
            song("other", 15.0),
        ]);
        assert_eq!(chain(&e, "seed", 1), ["other"]);
    }

    #[test]
    fn recently_played_songs_are_avoided_until_nothing_else_is_left() {
        let e = engine(vec![
            song("seed", 0.0),
            song("recent", 15.0),
            song("fresh", 40.0),
        ]);
        let mut state = RadioState::new("seed", 1000);
        state.recent.insert("recent".to_owned());
        let first = e.next(&mut state, false).unwrap().key.clone();
        assert_eq!(first, "fresh");
        state.played(&first);
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("recent")
        );
    }

    #[test]
    fn the_session_language_follows_what_is_being_played() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("h1", 20.0)
            },
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("h2", 35.0)
            },
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("h3", 50.0)
            },
            song("t", 15.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("h4", 65.0)
            },
        ]);
        let mut state = RadioState::new("seed", 1000);
        for key in ["h1", "h2", "h3"] {
            state.played(key);
        }
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("h4")
        );
    }

    #[test]
    fn a_skipped_song_pushes_the_query_away_from_it() {
        let e = engine(vec![
            song("seed", 0.0),
            song("skipped", 30.0),
            song("skippedNear", 45.0),
            song("oppositeSide", -35.0),
        ]);
        let mut state = RadioState::new("seed", 1000);
        state.played("skipped");
        state.skipped("skipped");
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("oppositeSide")
        );
    }

    #[test]
    fn a_removed_song_is_not_queued_again() {
        let e = engine(vec![
            song("seed", 0.0),
            song("removed", 15.0),
            song("other", 30.0),
        ]);
        let mut state = RadioState::new("seed", 1000);
        state.skipped("removed");
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("other")
        );
    }

    #[test]
    fn a_song_that_sounds_nothing_alike_is_not_queued() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some(NO_VOCALS.to_owned()),
                ..song("phonk", 80.0)
            },
        ]);
        assert!(e.next(&mut RadioState::new("seed", 1000), false).is_none());
    }

    #[test]
    fn when_the_queue_would_run_out_the_closest_remaining_song_plays() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some(NO_VOCALS.to_owned()),
                ..song("phonk", 80.0)
            },
        ]);
        let next = e.next(&mut RadioState::new("seed", 1000), true);
        assert_eq!(next.map(|song| song.key.as_str()), Some("phonk"));
    }

    #[test]
    fn swapping_in_more_songs_keeps_the_session() {
        let mut state = RadioState::new("seed", 1000);
        state.played("old");
        let e = engine(vec![
            song("seed", 0.0),
            song("old", 15.0),
            song("new", 30.0),
        ]);
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("new")
        );
    }

    #[test]
    fn an_unknown_seed_gives_nothing() {
        let e = engine(vec![song("a", 0.0)]);
        assert!(e.next(&mut RadioState::new("missing", 10), false).is_none());
    }

    #[test]
    fn an_empty_pool_gives_nothing() {
        let e = engine(vec![song("seed", 0.0)]);
        assert!(e.next(&mut RadioState::new("seed", 10), false).is_none());
    }

    #[test]
    fn a_thin_language_pool_leaves_the_queue_short_rather_than_switching_language() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 10.0)
            },
        ]);
        assert!(e.next(&mut RadioState::new("seed", 1000), false).is_none());
    }

    #[test]
    fn when_the_queue_would_run_out_other_languages_are_allowed() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 40.0)
            },
            song("tamil", 80.0),
        ]);
        let next = e.next(&mut RadioState::new("seed", 1000), true);
        assert_eq!(next.map(|song| song.key.as_str()), Some("hindi"));
    }

    #[test]
    fn a_song_without_vocals_needs_a_strong_match_to_join_a_session() {
        let e = engine(vec![
            song("seed", 0.0),
            RadioSong {
                language: Some(NO_VOCALS.to_owned()),
                ..song("phonk", 48.0)
            },
        ]);
        assert!(e.next(&mut RadioState::new("seed", 1000), false).is_none());
    }

    #[test]
    fn the_cross_language_share_grows_when_those_picks_get_finished() {
        assert!(RadioTaste::cross_every(8, 0) < RadioTaste::cross_every(0, 0));
    }

    #[test]
    fn the_cross_language_share_shrinks_when_those_picks_get_skipped() {
        assert!(RadioTaste::cross_every(0, 8) > RadioTaste::cross_every(0, 0));
    }

    #[test]
    fn the_default_is_one_song_in_ten() {
        assert_eq!(RadioTaste::cross_every(0, 0), 10);
    }

    #[test]
    fn skips_lower_affinity_and_finishes_raise_it() {
        assert!(RadioTaste::affinity(false, 0, 3) < 0.0);
        assert!(RadioTaste::affinity(true, 2, 0) > 0.0);
        assert_eq!(RadioTaste::affinity(false, 0, 0), 0.0);
    }

    // A collection seed (smart shuffle)

    #[test]
    fn a_collection_seed_picks_what_sounds_like_its_middle() {
        // The playlist sits at -20 and 20 degrees, so its middle is 0: "middle" is closest, "edge" further.
        let members = vec![song("p1", -20.0), song("p2", 20.0)];
        let mut all = members.clone();
        all.extend([song("edge", 40.0), song("middle", 2.0), song("far", 90.0)]);
        let e = engine(all);
        assert_eq!(
            from_collection(&e, &members, 3, HashSet::new()),
            ["middle", "edge"]
        );
    }

    #[test]
    fn a_collection_seed_never_picks_the_collections_own_songs() {
        let members = vec![song("p1", 0.0), song("p2", 5.0), song("p3", 10.0)];
        let mut all = members.clone();
        all.push(song("other", 30.0));
        let e = engine(all);
        assert_eq!(from_collection(&e, &members, 5, HashSet::new()), ["other"]);
    }

    #[test]
    fn a_collection_seed_leaves_out_other_versions_of_its_songs() {
        let members = vec![song("p1", 0.0), song("p2", 10.0)];
        let all = vec![
            members[0].clone(),
            members[1].clone(),
            song("p1Copy", 0.5),
            song("p2Remix", 25.0),
            song("fresh", 30.0),
        ];
        let e = RadioEngine::new(all, |a, b| {
            HashSet::from([a.key.as_str(), b.key.as_str()]) == HashSet::from(["p2", "p2Remix"])
        });
        assert_eq!(from_collection(&e, &members, 3, HashSet::new()), ["fresh"]);
    }

    #[test]
    fn a_collection_seed_keeps_to_the_collections_languages() {
        let members = vec![
            RadioSong {
                language: Some("ta".to_owned()),
                ..song("tamil", -40.0)
            },
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hindi", 40.0)
            },
        ];
        let e = engine(vec![
            members[0].clone(),
            members[1].clone(),
            RadioSong {
                language: Some("ta".to_owned()),
                ..song("ta2", -15.0)
            },
            RadioSong {
                language: Some("hi".to_owned()),
                ..song("hi2", 15.0)
            },
            RadioSong {
                language: Some("te".to_owned()),
                ..song("te", 0.0)
            },
            RadioSong {
                language: None,
                ..song("unknown", -28.0)
            },
        ]);
        let picked = from_collection(&e, &members, 4, HashSet::new());
        assert_eq!(
            picked.iter().map(String::as_str).collect::<HashSet<_>>(),
            HashSet::from(["ta2", "hi2", "unknown"])
        );
    }

    #[test]
    fn a_collection_seed_prefers_songs_you_havent_played_lately() {
        let members = vec![song("p1", 0.0)];
        let e = engine(vec![
            members[0].clone(),
            song("recent", 15.0),
            song("rare", 25.0),
        ]);
        assert_eq!(
            from_collection(&e, &members, 2, HashSet::from(["recent".to_owned()])),
            ["rare", "recent"]
        );
    }

    #[test]
    fn song_radio_is_unchanged_by_collection_seeds() {
        // The seed song itself is still never picked, and stays the anchor.
        let e = engine(vec![
            song("seed", 0.0),
            song("near", 10.0),
            song("far", 40.0),
        ]);
        assert_eq!(chain(&e, "seed", 3), ["near", "far"]);
    }

    #[test]
    fn centroid_is_the_normalised_mean() {
        let c = Centroid::of(&[vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
        assert_close(c[0], std::f32::consts::FRAC_1_SQRT_2, 1e-4);
        assert_close(c[1], std::f32::consts::FRAC_1_SQRT_2, 1e-4);
        assert!(Centroid::of(&[]).is_none());
        assert!(Centroid::of(&[vec![1.0, 0.0], vec![-1.0, 0.0]]).is_none());
    }

    #[test]
    fn genre_radio_opens_with_the_song_nearest_the_middle() {
        let vectors: HashMap<String, Vec<f32>> = [0.0_f64, 40.0, 80.0]
            .into_iter()
            .map(|degrees| {
                let r = degrees.to_radians();
                (
                    format!("s{degrees:?}"),
                    vec![r.cos() as f32, r.sin() as f32],
                )
            })
            .collect();
        let centre = Centroid::of(&vectors.values().cloned().collect::<Vec<_>>()).unwrap();
        assert_eq!(
            Centroid::nearest(&centre, &vectors).as_deref(),
            Some("s40.0")
        );
    }

    #[test]
    fn a_seed_vector_steers_in_place_of_the_seed_song() {
        // The seed song sits at 0 degrees, but the session is steered towards 60.
        let e = engine(vec![
            song("seed", 0.0),
            song("nearSeed", 10.0),
            song("nearMiddle", 55.0),
        ]);
        let r = 60.0_f64.to_radians();
        let mut state = RadioState::new("seed", 1000);
        state.seed_vector = Some(vec![r.cos() as f32, r.sin() as f32]);
        assert_eq!(
            e.next(&mut state, false).map(|song| song.key.as_str()),
            Some("nearMiddle")
        );
    }

    #[test]
    fn genre_radio_never_repeats_the_song_it_opened_with() {
        // Steered toward 5 degrees, where the opening song itself sits closest: it must still not come back.
        let e = engine(vec![
            song("seed", 5.0),
            song("near", 15.0),
            song("far", 40.0),
        ]);
        let r = 5.0_f64.to_radians();
        let mut state = RadioState::new("seed", 1000);
        state.seed_vector = Some(vec![r.cos() as f32, r.sin() as f32]);
        let mut picked = Vec::new();
        for _ in 0..3 {
            let Some(next) = e.next(&mut state, true) else {
                break;
            };
            picked.push(next.key.clone());
            state.played(&next.key);
        }
        assert_eq!(picked, ["near", "far"]);
    }
}
