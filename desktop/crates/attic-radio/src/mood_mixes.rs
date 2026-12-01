//! Mood mixes: seven moods recognised from stored classifier scores, ranked by fit, picks and
//! listening, then a day's 25 drawn from the best 50 with a generator seeded by the day. Ported from
//! `home/MoodMixes.kt` and `home/MoodMixCache.kt`; `docs/features/mood-mixes.md` explains the numbers.
//! The classifier itself is not ported: callers pass the decoded mood signals in.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use crate::taste_mixes::KotlinRandom;

/// The moods Attic builds mixes for, in the order they are always shown. `id` is what settings and
/// backups store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mood {
    Chill,
    Happy,
    Energetic,
    Focus,
    Party,
    Melancholy,
    Romantic,
}

impl Mood {
    pub const ALL: [Mood; 7] = [
        Mood::Chill,
        Mood::Happy,
        Mood::Energetic,
        Mood::Focus,
        Mood::Party,
        Mood::Melancholy,
        Mood::Romantic,
    ];

    /// The stored id, or `None` for an unknown mood.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mood| mood.id() == id)
    }

    /// The stored id.
    pub const fn id(self) -> &'static str {
        match self {
            Mood::Chill => "chill",
            Mood::Happy => "happy",
            Mood::Energetic => "energetic",
            Mood::Focus => "focus",
            Mood::Party => "party",
            Mood::Melancholy => "melancholy",
            Mood::Romantic => "romantic",
        }
    }

    /// Position in the fixed order, used to seed each mood's daily draw.
    const fn ordinal(self) -> usize {
        match self {
            Mood::Chill => 0,
            Mood::Happy => 1,
            Mood::Energetic => 2,
            Mood::Focus => 3,
            Mood::Party => 4,
            Mood::Melancholy => 5,
            Mood::Romantic => 6,
        }
    }
}

/// Outcome written to the listening log when a song finishes.
pub const FINISHED: &str = "finished";
/// Outcome written when a song is only partly heard.
pub const PARTIAL: &str = "partial";
/// Outcome written when a song is skipped.
pub const SKIPPED: &str = "skipped";
/// Outcome written when a song is removed from the queue.
pub const REMOVED: &str = "removed";

/// The language label for a song without vocals.
pub const NO_VOCALS: &str = "none";

/// First index of the moodtheme tags in the stored signals.
pub const THEME_START: usize = 8;
/// Number of stored mood signals: eight single heads, then 56 tags.
pub const SIGNALS_SIZE: usize = 64;

pub const HAPPY_IDX: usize = 0;
pub const SAD_IDX: usize = 1;
pub const RELAXED_IDX: usize = 2;
pub const AGGRESSIVE_IDX: usize = 3;
pub const PARTY_IDX: usize = 4;
pub const DANCEABLE_IDX: usize = 5;
pub const INSTRUMENTAL_IDX: usize = 6;
pub const ENGAGEMENT_IDX: usize = 7;

/// The moodtheme head's tags, in the order of its output, as Essentia's metadata lists them.
pub const THEME_TAGS: [&str; 56] = [
    "action",
    "adventure",
    "advertising",
    "background",
    "ballad",
    "calm",
    "children",
    "christmas",
    "commercial",
    "cool",
    "corporate",
    "dark",
    "deep",
    "documentary",
    "drama",
    "dramatic",
    "dream",
    "emotional",
    "energetic",
    "epic",
    "fast",
    "film",
    "fun",
    "funny",
    "game",
    "groovy",
    "happy",
    "heavy",
    "holiday",
    "hopeful",
    "inspiring",
    "love",
    "meditative",
    "melancholic",
    "melodic",
    "motivational",
    "movie",
    "nature",
    "party",
    "positive",
    "powerful",
    "relaxing",
    "retro",
    "romantic",
    "sad",
    "sexy",
    "slow",
    "soft",
    "soundscape",
    "space",
    "sport",
    "summer",
    "trailer",
    "travel",
    "upbeat",
    "uplifting",
];

const fn same(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn tag_index(name: &str) -> usize {
    let mut i = 0;
    while i < THEME_TAGS.len() {
        if same(THEME_TAGS[i], name) {
            return THEME_START + i;
        }
        i += 1;
    }
    usize::MAX
}

/// The signal index of a moodtheme tag, or `None` for a name the head doesn't have.
pub fn tag(name: &str) -> Option<usize> {
    let index = tag_index(name);
    (index < SIGNALS_SIZE).then_some(index)
}

/// A signal a term reads: one stored value, or the mean of some moodtheme tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Signal {
    pub name: &'static str,
    pub indices: &'static [usize],
}

impl Signal {
    /// A signal with a name and the signal indices it averages.
    pub const fn new(name: &'static str, indices: &'static [usize]) -> Self {
        Self { name, indices }
    }

    /// The stored value, NaN when any part of the signal is missing.
    pub fn of(&self, signals: &[f32]) -> f32 {
        let mut sum = 0.0f32;
        for &index in self.indices {
            let Some(value) = signals.get(index) else {
                return f32::NAN;
            };
            if value.is_nan() {
                return f32::NAN;
            }
            sum += *value;
        }
        sum / self.indices.len() as f32
    }
}

/// Single classifier outputs used by the recipes.
pub const HAPPY: Signal = Signal::new("happy", &[HAPPY_IDX]);
pub const SAD: Signal = Signal::new("sad", &[SAD_IDX]);
pub const RELAXED: Signal = Signal::new("relaxed", &[RELAXED_IDX]);
pub const AGGRESSIVE: Signal = Signal::new("aggressive", &[AGGRESSIVE_IDX]);
pub const PARTY: Signal = Signal::new("party", &[PARTY_IDX]);
pub const DANCEABLE: Signal = Signal::new("danceable", &[DANCEABLE_IDX]);
pub const INSTRUMENTAL: Signal = Signal::new("instrumental", &[INSTRUMENTAL_IDX]);
pub const ENGAGEMENT: Signal = Signal::new("engagement", &[ENGAGEMENT_IDX]);

/// Groups of moodtheme tags, averaged into one signal each.
pub const CALM_TAGS: Signal = Signal::new(
    "calm+relaxing+soft",
    &[tag_index("calm"), tag_index("relaxing"), tag_index("soft")],
);
pub const HAPPY_TAGS: Signal = Signal::new(
    "happy+positive+uplifting+fun",
    &[
        tag_index("happy"),
        tag_index("positive"),
        tag_index("uplifting"),
        tag_index("fun"),
    ],
);
pub const ENERGY_TAGS: Signal = Signal::new(
    "energetic+upbeat+powerful+fast",
    &[
        tag_index("energetic"),
        tag_index("upbeat"),
        tag_index("powerful"),
        tag_index("fast"),
    ],
);
pub const FOCUS_TAGS: Signal = Signal::new(
    "background+meditative+calm+soundscape",
    &[
        tag_index("background"),
        tag_index("meditative"),
        tag_index("calm"),
        tag_index("soundscape"),
    ],
);
pub const PARTY_TAGS: Signal = Signal::new(
    "party+fun+groovy",
    &[tag_index("party"), tag_index("fun"), tag_index("groovy")],
);
pub const SAD_TAGS: Signal = Signal::new(
    "melancholic+sad+emotional",
    &[
        tag_index("melancholic"),
        tag_index("sad"),
        tag_index("emotional"),
    ],
);
pub const LOVE_TAGS: Signal =
    Signal::new("romantic+love", &[tag_index("romantic"), tag_index("love")]);

/// One part of a mood's fit: a signal's percentile, or one minus it when inverted.
#[derive(Clone, Debug)]
pub struct Term {
    pub weight: f32,
    pub signal: Signal,
    pub inverted: bool,
}

impl Term {
    const fn new(weight: f32, signal: Signal, inverted: bool) -> Self {
        Self {
            weight,
            signal,
            inverted,
        }
    }
}

/// A condition on a raw value, so a library with few such songs doesn't fill the mood with its least
/// unlike ones.
#[derive(Clone, Debug)]
pub struct Gate {
    pub signal: Signal,
    pub at_least: Option<f32>,
    pub at_most: Option<f32>,
}

impl Gate {
    const fn new(signal: Signal, at_least: Option<f32>, at_most: Option<f32>) -> Self {
        Self {
            signal,
            at_least,
            at_most,
        }
    }

    /// Whether a song's raw signal falls inside the gate. Missing values fail it.
    pub fn passes(&self, signals: &[f32]) -> bool {
        let value = self.signal.of(signals);
        if value.is_nan() {
            return false;
        }
        self.at_least.is_none_or(|limit| value >= limit)
            && self.at_most.is_none_or(|limit| value <= limit)
    }
}

/// How a mood is recognised. A song lacking a required signal can't fit it.
#[derive(Clone, Debug)]
pub struct Recipe {
    pub terms: Vec<Term>,
    pub gates: Vec<Gate>,
    pub required: Option<Signal>,
}

impl Recipe {
    const fn new(terms: Vec<Term>, gates: Vec<Gate>, required: Option<Signal>) -> Self {
        Self {
            terms,
            gates,
            required,
        }
    }
}

/// The fit recipe for every mood.
pub static RECIPES: LazyLock<BTreeMap<Mood, Recipe>> = LazyLock::new(|| {
    BTreeMap::from([
        (
            Mood::Chill,
            Recipe::new(
                vec![
                    Term::new(3.0, RELAXED, false),
                    Term::new(2.0, CALM_TAGS, false),
                    Term::new(1.0, AGGRESSIVE, true),
                    Term::new(1.0, ENGAGEMENT, true),
                ],
                vec![Gate::new(RELAXED, Some(0.5), None)],
                None,
            ),
        ),
        (
            Mood::Happy,
            Recipe::new(
                vec![
                    Term::new(3.0, HAPPY, false),
                    Term::new(2.0, HAPPY_TAGS, false),
                    Term::new(1.0, SAD, true),
                ],
                vec![Gate::new(HAPPY, Some(0.5), None)],
                None,
            ),
        ),
        (
            Mood::Energetic,
            Recipe::new(
                vec![
                    Term::new(2.0, ENERGY_TAGS, false),
                    Term::new(2.0, ENGAGEMENT, false),
                    Term::new(1.0, DANCEABLE, false),
                    Term::new(2.0, RELAXED, true),
                ],
                vec![Gate::new(RELAXED, None, Some(0.5))],
                None,
            ),
        ),
        (
            Mood::Focus,
            Recipe::new(
                vec![
                    Term::new(3.0, INSTRUMENTAL, false),
                    Term::new(2.0, FOCUS_TAGS, false),
                    Term::new(1.0, RELAXED, false),
                    Term::new(2.0, ENGAGEMENT, true),
                ],
                vec![
                    Gate::new(INSTRUMENTAL, Some(0.3), None),
                    Gate::new(AGGRESSIVE, None, Some(0.5)),
                ],
                None,
            ),
        ),
        (
            Mood::Party,
            Recipe::new(
                vec![
                    Term::new(3.0, PARTY, false),
                    Term::new(2.0, DANCEABLE, false),
                    Term::new(1.0, PARTY_TAGS, false),
                    Term::new(1.0, ENGAGEMENT, false),
                ],
                vec![Gate::new(PARTY, Some(0.5), None)],
                None,
            ),
        ),
        (
            Mood::Melancholy,
            Recipe::new(
                vec![
                    Term::new(3.0, SAD, false),
                    Term::new(2.0, SAD_TAGS, false),
                    Term::new(1.0, HAPPY, true),
                    Term::new(1.0, PARTY, true),
                ],
                vec![Gate::new(SAD, Some(0.5), None)],
                None,
            ),
        ),
        (
            Mood::Romantic,
            Recipe::new(
                vec![
                    Term::new(3.0, LOVE_TAGS, false),
                    Term::new(1.0, RELAXED, false),
                    Term::new(1.0, AGGRESSIVE, true),
                    Term::new(1.0, PARTY, true),
                    Term::new(1.0, INSTRUMENTAL, true),
                ],
                vec![
                    Gate::new(AGGRESSIVE, None, Some(0.3)),
                    Gate::new(INSTRUMENTAL, None, Some(0.5)),
                ],
                Some(LOVE_TAGS),
            ),
        ),
    ])
});

pub const MIX_SIZE: usize = 25;
pub const MIN_SONGS: usize = 8;
pub const POOL_SIZE: usize = 50;
pub const FIT_FLOOR: f32 = 0.6;
pub const MAX_PER_ARTIST: usize = 3;
pub const MAX_PER_ALBUM: usize = 2;

pub const GENRE_WEIGHT: f32 = 0.10;
pub const LANGUAGE_WEIGHT: f32 = 0.10;
pub const TASTE_WEIGHT: f32 = 0.15;
pub const FRESH_WEIGHT: f32 = 0.20;

/// A listen counts half as much after this long, so what you play now outweighs months ago.
pub const TASTE_HALF_LIFE_MS: i64 = 30 * 86_400_000;
/// How quickly "you just heard this" wears off: half after twelve hours.
pub const FRESH_HALF_LIFE_MS: i64 = 12 * 3_600_000;
/// Skips that leave a song out of every mood mix, when they also outnumber its finished listens.
pub const SKIPS_TO_EXCLUDE: i32 = 3;

const COPY_SIMILARITY: f32 = 0.985;

/// What scoring needs to know about one analysed song. `signals` holds one value per mood signal,
/// NaN where missing.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub key: String,
    pub signals: Vec<f32>,
    pub language: Option<String>,
    pub genres: HashSet<String>,
    pub artist_key: Option<String>,
    pub album_key: Option<String>,
    pub liked: bool,
}

/// One `listening_events` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listen {
    pub key: String,
    pub started_at: i64,
    pub outcome: String,
}

/// The moods, genres and languages you picked. Any of them may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    pub moods: Vec<Mood>,
    pub genres: HashSet<String>,
    pub languages: HashSet<String>,
}

/// A song that fits a mood, with its score for the mix.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub song: Song,
    pub fit: f32,
    pub score: f32,
}

/// One day's mix: its songs in play order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mix {
    pub mood: Mood,
    pub keys: Vec<String>,
}

/// Each value's percentile among the non-missing ones: 0 for the lowest, 1 for the highest, equal
/// values sharing the mean of their ranks. NaN stays NaN; a single value is 0.5.
pub fn percentiles(values: &[f32]) -> Vec<f32> {
    let mut present: Vec<usize> = (0..values.len()).filter(|&i| !values[i].is_nan()).collect();
    present.sort_by(|&a, &b| {
        values[a]
            .partial_cmp(&values[b])
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.cmp(&b))
    });
    let mut out = vec![f32::NAN; values.len()];
    if present.is_empty() {
        return out;
    }
    if present.len() == 1 {
        out[present[0]] = 0.5;
        return out;
    }
    let mut start = 0;
    while start < present.len() {
        let mut end = start;
        while end + 1 < present.len() && values[present[end + 1]] == values[present[start]] {
            end += 1;
        }
        let rank = (start + end) as f64 / 2.0;
        for &i in &present[start..=end] {
            out[i] = (rank / (present.len() - 1) as f64) as f32;
        }
        start = end + 1;
    }
    out
}

/// Every song's fit for a mood, NaN where it doesn't fit: it fails a gate, lacks the required
/// signal, has no term left, or falls under the floor. `ranks` holds each signal's percentiles.
pub fn fits(mood: Mood, songs: &[Song], ranks: &HashMap<Signal, Vec<f32>>) -> Vec<f32> {
    let Some(recipe) = RECIPES.get(&mood) else {
        return vec![f32::NAN; songs.len()];
    };
    songs
        .iter()
        .enumerate()
        .map(|(i, song)| {
            let signals = &song.signals;
            if recipe
                .required
                .is_some_and(|signal| signal.of(signals).is_nan())
            {
                return f32::NAN;
            }
            if recipe.gates.iter().any(|gate| !gate.passes(signals)) {
                return f32::NAN;
            }
            let mut sum = 0.0f32;
            let mut total_weight = 0.0f32;
            for term in &recipe.terms {
                let Some(percentile) = ranks
                    .get(&term.signal)
                    .and_then(|values| values.get(i))
                    .copied()
                else {
                    return f32::NAN;
                };
                // Missing for this song: the term drops out and the rest are rescaled.
                if percentile.is_nan() {
                    continue;
                }
                sum += term.weight
                    * if term.inverted {
                        1.0 - percentile
                    } else {
                        percentile
                    };
                total_weight += term.weight;
            }
            if total_weight == 0.0f32 {
                return f32::NAN;
            }
            let fit = sum / total_weight;
            if fit >= FIT_FLOOR { fit } else { f32::NAN }
        })
        .collect()
}

/// The percentiles of every signal the recipes read, over `songs`.
pub fn ranks(songs: &[Song]) -> HashMap<Signal, Vec<f32>> {
    let mut signals: Vec<Signal> = Vec::new();
    for recipe in RECIPES.values() {
        for term in &recipe.terms {
            if !signals.iter().any(|signal| signal.name == term.signal.name) {
                signals.push(term.signal);
            }
        }
    }
    signals
        .into_iter()
        .map(|signal| {
            let values: Vec<f32> = songs.iter().map(|song| signal.of(&song.signals)).collect();
            (signal, percentiles(&values))
        })
        .collect()
}

/// Per song: likes up, skips down, recent listens counting more. Clamped to −1..1.
pub fn taste(liked: bool, played: f64, skipped: f64) -> f32 {
    let value = 0.5 * if liked { 1.0 } else { 0.0 } + 0.5 * played / (played + 2.0)
        - 0.8 * skipped / (skipped + 1.0);
    (value as f32).clamp(-1.0, 1.0)
}

/// 1 just after you heard the song, 0.5 twelve hours on, near 0 after two days; 0 if never heard.
pub fn fresh(last_heard_at: Option<i64>, now_ms: i64) -> f32 {
    let Some(last_heard_at) = last_heard_at else {
        return 0.0;
    };
    let age = now_ms.wrapping_sub(last_heard_at).max(0);
    0.5f64.powf(age as f64 / FRESH_HALF_LIFE_MS as f64) as f32
}

/// What the listening log says about each song, worked out once for every mood.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    /// Finished and partial listens, each weighted by its age.
    pub played: HashMap<String, f64>,
    /// Skipped and removed listens, weighted the same way.
    pub skipped: HashMap<String, f64>,
    pub skips: HashMap<String, i32>,
    pub finishes: HashMap<String, i32>,
    pub last_heard: HashMap<String, i64>,
}

impl History {
    /// Skipped often enough, and more often than finished, to be left out.
    pub fn is_skipped(&self, key: &str) -> bool {
        let count = self.skips.get(key).copied().unwrap_or(0);
        count >= SKIPS_TO_EXCLUDE && count > self.finishes.get(key).copied().unwrap_or(0)
    }

    /// Builds the history from listening events, weighting each by its age at `now_ms`.
    pub fn of(listens: &[Listen], now_ms: i64) -> Self {
        let mut history = Self::default();
        for listen in listens {
            let age = now_ms.wrapping_sub(listen.started_at).max(0);
            let weight = 0.5f64.powf(age as f64 / TASTE_HALF_LIFE_MS as f64);
            if listen.outcome == SKIPPED || listen.outcome == REMOVED {
                *history.skipped.entry(listen.key.clone()).or_default() += weight;
                *history.skips.entry(listen.key.clone()).or_default() += 1;
            } else {
                *history.played.entry(listen.key.clone()).or_default() += weight;
                if listen.outcome == FINISHED {
                    *history.finishes.entry(listen.key.clone()).or_default() += 1;
                }
            }
            let last = history.last_heard.entry(listen.key.clone()).or_default();
            *last = (*last).max(listen.started_at);
        }
        history
    }
}

/// Every song that fits each mood, best first by score, ties by key. Songs you skip are left out;
/// so, when any language is picked, are songs in a language you didn't pick (unless that leaves
/// fewer than eight songs). Moods with no fitting song are absent.
pub fn candidates(
    songs: &[Song],
    picks: &Picks,
    listens: &[Listen],
    now_ms: i64,
) -> BTreeMap<Mood, Vec<Candidate>> {
    let mut ordered = songs.to_vec();
    ordered.sort_by(|a, b| a.key.cmp(&b.key));
    let ranked = ranks(&ordered);
    let history = History::of(listens, now_ms);
    let extras: Vec<f32> = ordered
        .iter()
        .map(|song| {
            let genre = if !picks.genres.is_empty()
                && song.genres.iter().any(|genre| picks.genres.contains(genre))
            {
                1.0
            } else {
                0.0
            };
            let language = if picks.languages.is_empty() {
                0.0
            } else if song
                .language
                .as_deref()
                .is_some_and(|language| picks.languages.contains(language))
            {
                1.0
            } else if song
                .language
                .as_deref()
                .is_none_or(|language| language == NO_VOCALS)
            {
                0.5
            } else {
                0.0
            };
            let played = history.played.get(&song.key).copied().unwrap_or(0.0);
            let skipped = history.skipped.get(&song.key).copied().unwrap_or(0.0);
            let taste = taste(song.liked, played, skipped);
            let fresh = fresh(history.last_heard.get(&song.key).copied(), now_ms);
            GENRE_WEIGHT * genre + LANGUAGE_WEIGHT * language + TASTE_WEIGHT * taste
                - FRESH_WEIGHT * fresh
        })
        .collect();
    let mut result = BTreeMap::new();
    for mood in Mood::ALL {
        let fit = fits(mood, &ordered, &ranked);
        let all: Vec<Candidate> = ordered
            .iter()
            .enumerate()
            .filter(|(i, song)| !fit[*i].is_nan() && !history.is_skipped(&song.key))
            .map(|(i, song)| Candidate {
                song: song.clone(),
                fit: fit[i],
                score: fit[i] + extras[i],
            })
            .collect();
        let in_language = if picks.languages.is_empty() {
            all
        } else {
            let filtered: Vec<Candidate> = all
                .iter()
                .filter(|candidate| {
                    candidate.song.language.as_deref().is_none_or(|language| {
                        language == NO_VOCALS || picks.languages.contains(language)
                    })
                })
                .cloned()
                .collect();
            if filtered.len() >= MIN_SONGS {
                filtered
            } else {
                all
            }
        };
        if !in_language.is_empty() {
            let mut in_language = in_language;
            in_language.sort_by(|a, b| {
                desc_f32(a.score, b.score).then_with(|| a.song.key.cmp(&b.song.key))
            });
            result.insert(mood, in_language);
        }
    }
    result
}

/// The first fifty of each mood's candidates: the only songs a day's mix is drawn from.
pub fn pool(candidates: &[Candidate]) -> Vec<Candidate> {
    candidates.iter().take(POOL_SIZE).cloned().collect()
}

/// The day's mix for a mood: a weighted draw seeded by the day and mood, then one version of each
/// recording, the artist and album caps, twenty-five songs, and no artist twice in a row where that
/// can be helped. `None` when fewer than eight songs are left.
pub fn mix(
    mood: Mood,
    pool: &[Candidate],
    day: i64,
    vectors: &HashMap<String, Vec<f32>>,
) -> Option<Mix> {
    if pool.len() < MIN_SONGS {
        return None;
    }
    let mut random = KotlinRandom::new(day.wrapping_mul(31).wrapping_add(mood.ordinal() as i64));
    let lowest = pool.iter().fold(f32::INFINITY, |lowest, candidate| {
        if candidate.score < lowest {
            candidate.score
        } else {
            lowest
        }
    });
    // Efraimidis and Spirakis: key = u^(1/w), compared as ln(u) / w. Draws go in key order, so the
    // pool's own order can't change them.
    let mut by_key: Vec<&Candidate> = pool.iter().collect();
    by_key.sort_by(|a, b| a.song.key.cmp(&b.song.key));
    let mut drawn: Vec<(&Candidate, f64)> = by_key
        .into_iter()
        .map(|candidate| {
            let u = 1.0 - random.next_double(); // In (0, 1], so ln is finite.
            let weight = (candidate.score - lowest + 0.05) as f64;
            (candidate, u.ln() / weight)
        })
        .collect();
    drawn.sort_by(|(a_song, a_key), (b_song, b_key)| {
        desc_f64(*a_key, *b_key).then_with(|| a_song.song.key.cmp(&b_song.song.key))
    });

    let mut taken: Vec<&Song> = Vec::with_capacity(MIX_SIZE);
    let mut per_artist: HashMap<&str, usize> = HashMap::new();
    let mut per_album: HashMap<&str, usize> = HashMap::new();
    for (candidate, _) in drawn {
        let song = &candidate.song;
        if taken.len() == MIX_SIZE {
            break;
        }
        if song
            .artist_key
            .as_deref()
            .is_some_and(|artist| per_artist.get(artist).copied().unwrap_or(0) >= MAX_PER_ARTIST)
        {
            continue;
        }
        if song
            .album_key
            .as_deref()
            .is_some_and(|album| per_album.get(album).copied().unwrap_or(0) >= MAX_PER_ALBUM)
        {
            continue;
        }
        if let Some(vector) = vectors.get(&song.key)
            && taken.iter().any(|other| {
                vectors
                    .get(&other.key)
                    .is_some_and(|other_vector| dot(other_vector, vector) >= COPY_SIMILARITY)
            })
        {
            continue;
        }
        taken.push(song);
        if let Some(artist) = song.artist_key.as_deref() {
            *per_artist.entry(artist).or_default() += 1;
        }
        if let Some(album) = song.album_key.as_deref() {
            *per_album.entry(album).or_default() += 1;
        }
    }
    if taken.len() < MIN_SONGS {
        return None;
    }
    let spread = spread_artists(taken.into_iter().cloned().collect());
    Some(Mix {
        mood,
        keys: spread.into_iter().map(|song| song.key).collect(),
    })
}

/// Moves a song that would follow its own artist to the next place where it doesn't, keeping the
/// rest in order.
pub fn spread_artists(songs: Vec<Song>) -> Vec<Song> {
    let mut out = songs;
    for i in 1..out.len() {
        let Some(previous) = out[i - 1].artist_key.clone() else {
            continue;
        };
        if out[i].artist_key.as_deref() != Some(previous.as_str()) {
            continue;
        }
        let Some(j) =
            (i + 1..out.len()).find(|&j| out[j].artist_key.as_deref() != Some(previous.as_str()))
        else {
            break;
        };
        let song = out.remove(j);
        out.insert(i, song);
    }
    out
}

/// Every mood's mix for the day, in mood order, leaving out moods with too few songs.
pub fn build(
    songs: &[Song],
    picks: &Picks,
    listens: &[Listen],
    now_ms: i64,
    day: i64,
    vectors: &HashMap<String, Vec<f32>>,
) -> Vec<Mix> {
    candidates(songs, picks, listens, now_ms)
        .into_iter()
        .filter_map(|(mood, list)| mix(mood, &pool(&list), day, vectors))
        .collect()
}

/// The mixes Home shows: your picked moods' mixes in your order, or every mix when none is picked.
pub fn for_home(mixes: &[Mix], picks: &Picks) -> Vec<Mix> {
    if picks.moods.is_empty() {
        return mixes.to_vec();
    }
    picks
        .moods
        .iter()
        .filter_map(|mood| mixes.iter().find(|mix| mix.mood == *mood).cloned())
        .collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0f32, |sum, (x, y)| sum + *x * *y)
}

fn desc_f32(a: f32, b: f32) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

fn desc_f64(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

/// The day's mood mixes as saved between launches. `inputs` fingerprints everything but the
/// listening log: picks, scoring version and how many songs had scores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoodMixCache {
    pub day: i64,
    pub inputs: String,
    pub mixes: Vec<Mix>,
}

impl MoodMixCache {
    const VERSION: &'static str = "1";
    const FIELD: char = '\u{001e}';
    const ITEM: char = '\u{001f}';

    /// True when this cache still describes today's inputs.
    pub fn is_current(&self, today: i64, inputs_now: &str) -> bool {
        self.day == today && self.inputs == inputs_now
    }

    /// Encodes the cache with separators no file path or mood id contains.
    pub fn encode(&self) -> String {
        let mut out = format!(
            "{}{}{}{}{}",
            Self::VERSION,
            Self::FIELD,
            self.day,
            Self::FIELD,
            self.inputs
        );
        for mix in &self.mixes {
            out.push('\n');
            out.push_str(mix.mood.id());
            out.push(Self::FIELD);
            out.push_str(&mix.keys.join(&Self::ITEM.to_string()));
        }
        out
    }

    /// The fingerprint `is_current` compares. Order within the picks matters only for moods, as Home
    /// shows them in that order.
    pub fn inputs(picks: &Picks, scoring_version: i32, scored_songs: usize) -> String {
        let moods = picks
            .moods
            .iter()
            .map(|mood| mood.id())
            .collect::<Vec<_>>()
            .join(",");
        let mut genres: Vec<&str> = picks.genres.iter().map(String::as_str).collect();
        genres.sort_unstable();
        let mut languages: Vec<&str> = picks.languages.iter().map(String::as_str).collect();
        languages.sort_unstable();
        [
            scoring_version.to_string(),
            scored_songs.to_string(),
            moods,
            genres.join(","),
            languages.join(","),
        ]
        .join("|")
    }

    /// `None` for anything this version didn't write, so the mixes are built again.
    pub fn decode(text: &str) -> Option<Self> {
        let lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let head: Vec<&str> = lines[0].split(Self::FIELD).collect();
        if head.len() != 3 || head[0] != Self::VERSION {
            return None;
        }
        let day = head[1].parse::<i64>().ok()?;
        let mut mixes = Vec::new();
        for line in lines.iter().skip(1) {
            let parts: Vec<&str> = line.split(Self::FIELD).collect();
            if parts.len() != 2 {
                return None;
            }
            mixes.push(Mix {
                mood: Mood::from_id(parts[0])?,
                keys: if parts[1].is_empty() {
                    Vec::new()
                } else {
                    parts[1].split(Self::ITEM).map(str::to_string).collect()
                },
            });
        }
        Some(Self {
            day,
            inputs: head[2].to_string(),
            mixes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;
    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 20_000;

    /// Everything at 0.5, every tag at 0.1, unless given. Approximate scores lack engagement and tags.
    fn signals(exact: bool, set: &[(usize, f32)]) -> Vec<f32> {
        let mut out = vec![0.1f32; SIGNALS_SIZE];
        for value in out.iter_mut().take(THEME_START) {
            *value = 0.5;
        }
        if !exact {
            out[ENGAGEMENT_IDX] = f32::NAN;
            for value in out.iter_mut().skip(THEME_START) {
                *value = f32::NAN;
            }
        }
        for &(index, value) in set {
            out[index] = value;
        }
        out
    }

    fn song(
        key: &str,
        signals: Vec<f32>,
        language: Option<&str>,
        genres: &[&str],
        artist: Option<&str>,
        album: Option<&str>,
        liked: bool,
    ) -> Song {
        Song {
            key: key.to_string(),
            signals,
            language: language.map(str::to_string),
            genres: genres.iter().map(|genre| genre.to_string()).collect(),
            artist_key: artist.map(str::to_string),
            album_key: album.map(str::to_string),
            liked,
        }
    }

    /// A chill song: relaxed by `relax`, calm tags, not aggressive, not engaging.
    #[allow(clippy::too_many_arguments)]
    fn chill(
        key: &str,
        relax: f32,
        exact: bool,
        language: Option<&str>,
        artist: &str,
        album: &str,
        genres: &[&str],
        liked: bool,
    ) -> Song {
        let engagement = if exact { 1.0 - relax } else { f32::NAN };
        let calm = if exact { relax / 2.0 } else { f32::NAN };
        let values = vec![
            (RELAXED_IDX, relax),
            (AGGRESSIVE_IDX, 0.05),
            (HAPPY_IDX, 0.3),
            (PARTY_IDX, 0.2),
            (ENGAGEMENT_IDX, engagement),
            (tag("calm").unwrap(), calm),
            (tag("relaxing").unwrap(), calm),
            (tag("soft").unwrap(), calm),
        ];
        song(
            key,
            signals(exact, &values),
            language,
            genres,
            Some(artist),
            Some(album),
            liked,
        )
    }

    fn plain_chill(key: &str, relax: f32) -> Song {
        chill(
            key,
            relax,
            true,
            None,
            &format!("artist:{key}"),
            &format!("album:{key}"),
            &[],
            false,
        )
    }

    fn loud(key: &str) -> Song {
        let values = vec![
            (RELAXED_IDX, 0.1),
            (AGGRESSIVE_IDX, 0.9),
            (PARTY_IDX, 0.9),
            (DANCEABLE_IDX, 0.9),
            (ENGAGEMENT_IDX, 0.9),
        ];
        song(
            key,
            signals(true, &values),
            None,
            &[],
            Some(&format!("artist:{key}")),
            Some(&format!("album:{key}")),
            false,
        )
    }

    fn library(chill_count: usize, loud_count: usize) -> Vec<Song> {
        let mut songs: Vec<Song> = (0..chill_count)
            .map(|i| {
                plain_chill(
                    &format!("chill{i:02}"),
                    0.55 + 0.4 * i as f32 / chill_count as f32,
                )
            })
            .collect();
        songs.extend((0..loud_count).map(|i| loud(&format!("loud{i:02}"))));
        songs
    }

    /// Loud songs alongside, so the calm ones rank high on every Chill term instead of tying.
    fn filled(songs: Vec<Song>) -> Vec<Song> {
        let mut filled = songs;
        filled.extend((0..20).map(|i| loud(&format!("zz{i:02}"))));
        filled
    }

    fn keys_of(candidates: Option<&Vec<Candidate>>) -> Vec<&str> {
        candidates.map_or_else(Vec::new, |list| {
            list.iter()
                .map(|candidate| candidate.song.key.as_str())
                .collect()
        })
    }

    fn score_of(candidates: &[Candidate], key: &str) -> f32 {
        candidates
            .iter()
            .find(|candidate| candidate.song.key == key)
            .unwrap()
            .score
    }

    fn build_chill(songs: &[Song]) -> Option<Mix> {
        build(songs, &Picks::default(), &[], NOW, DAY, &HashMap::new())
            .into_iter()
            .find(|mix| mix.mood == Mood::Chill)
    }

    fn unit(seed: i64) -> Vec<f32> {
        let mut random = KotlinRandom::new(seed);
        let mut vector: Vec<f32> = (0..16).map(|_| random.next_float() - 0.5).collect();
        let norm = vector
            .iter()
            .fold(0.0f64, |sum, value| sum + (*value as f64) * (*value as f64))
            .sqrt() as f32;
        vector.iter_mut().for_each(|value| *value /= norm);
        vector
    }

    #[test]
    fn percentiles_run_from_zero_to_one_and_ties_share_their_mean_rank() {
        let p = percentiles(&[0.2, 0.9, 0.5, 0.5, f32::NAN]);
        assert!((p[0] - 0.0).abs() < 1e-6);
        assert!((p[1] - 1.0).abs() < 1e-6);
        assert!((p[2] - 0.5).abs() < 1e-6);
        assert!((p[3] - 0.5).abs() < 1e-6);
        assert!(p[4].is_nan());
        assert!((percentiles(&[f32::NAN, 0.3])[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn fit_is_the_weighted_mean_of_percentiles() {
        let songs = vec![plain_chill("a", 0.9), plain_chill("b", 0.6)];
        let fit = fits(Mood::Chill, &songs, &ranks(&songs));
        assert!((fit[0] - 6.5 / 7.0).abs() < 1e-5);
        assert!(fit[1].is_nan());
    }

    #[test]
    fn a_gate_keeps_out_songs_that_rank_well_but_are_not_that_mood() {
        let songs: Vec<Song> = (0..20)
            .map(|i| plain_chill(&format!("s{i}"), 0.1 + i as f32 * 0.01))
            .collect();
        let result = candidates(&songs, &Picks::default(), &[], NOW);
        assert!(!result.contains_key(&Mood::Chill));
    }

    #[test]
    fn a_missing_term_drops_out_and_the_rest_are_rescaled() {
        let exact = chill("a", 0.9, true, None, "a", "a", &[], false);
        let approximate = chill("b", 0.9, false, None, "b", "b", &[], false);
        let c = plain_chill("c", 0.6);
        let d = chill("d", 0.6, false, None, "d", "d", &[], false);
        let songs = vec![exact, approximate, c, d];
        let fit = fits(Mood::Chill, &songs, &ranks(&songs));
        assert!((fit[1] - 0.75).abs() < 1e-5);
        assert!(!fit[0].is_nan());
    }

    #[test]
    fn romantic_needs_the_tags_so_approximate_scores_never_fit_it() {
        let tender = |key: String, exact: bool| {
            let values = vec![
                (AGGRESSIVE_IDX, 0.02),
                (INSTRUMENTAL_IDX, 0.05),
                (PARTY_IDX, 0.1),
                (RELAXED_IDX, 0.9),
                (tag("romantic").unwrap(), if exact { 0.4 } else { f32::NAN }),
                (tag("love").unwrap(), if exact { 0.4 } else { f32::NAN }),
            ];
            song(&key, signals(exact, &values), None, &[], None, None, false)
        };
        let mut songs: Vec<Song> = (0..10).map(|i| tender(format!("exact{i}"), true)).collect();
        songs.extend((0..10).map(|i| tender(format!("approx{i}"), false)));
        songs.extend((0..10).map(|i| loud(&format!("loud{i}"))));
        let romantic = candidates(&songs, &Picks::default(), &[], NOW)
            .get(&Mood::Romantic)
            .cloned();
        let keys: HashSet<&str> = keys_of(romantic.as_ref()).into_iter().collect();
        assert_eq!(
            (0..10).map(|i| format!("exact{i}")).collect::<HashSet<_>>(),
            keys.into_iter().map(str::to_string).collect::<HashSet<_>>()
        );
    }

    #[test]
    fn every_mood_has_a_recipe_and_each_recipe_reads_real_tags() {
        assert_eq!(
            Mood::ALL.into_iter().collect::<HashSet<_>>(),
            RECIPES.keys().copied().collect::<HashSet<_>>()
        );
        assert!(LOVE_TAGS.indices.iter().all(|&index| index >= THEME_START));
    }

    #[test]
    fn taste_and_freshness_follow_the_formula() {
        assert_eq!(0.0, taste(false, 0.0, 0.0));
        assert!((taste(true, 2.0, 0.0) - 0.75).abs() < 1e-6);
        assert!((taste(false, 0.0, 1.0) + 0.4).abs() < 1e-6);
        assert!((taste(false, 0.0, 1e9) + 0.8).abs() < 1e-6);
        assert_eq!(1.0, fresh(Some(NOW), NOW));
        assert!((fresh(Some(NOW - 12 * HOUR), NOW) - 0.5).abs() < 1e-6);
        assert_eq!(0.0, fresh(None, NOW));
        assert_eq!(1.0, fresh(Some(NOW + HOUR), NOW));
    }

    #[test]
    fn a_listen_counts_half_after_thirty_days() {
        let listens = vec![
            Listen {
                key: "a".to_string(),
                started_at: NOW,
                outcome: FINISHED.to_string(),
            },
            Listen {
                key: "a".to_string(),
                started_at: NOW - 30 * 24 * HOUR,
                outcome: PARTIAL.to_string(),
            },
            Listen {
                key: "b".to_string(),
                started_at: NOW - 60 * 24 * HOUR,
                outcome: SKIPPED.to_string(),
            },
        ];
        let history = History::of(&listens, NOW);
        assert!((history.played["a"] - 1.5).abs() < 1e-9);
        assert!((history.skipped["b"] - 0.25).abs() < 1e-9);
        assert_eq!(NOW, history.last_heard["a"]);
        assert_eq!(1, history.finishes["a"]);
    }

    #[test]
    fn picks_and_likes_raise_a_song_and_a_just_heard_one_falls() {
        let songs = filled(
            (0..12)
                .map(|i| plain_chill(&format!("s{i:02}"), 0.8))
                .collect(),
        );
        let plain = candidates(&songs, &Picks::default(), &[], NOW);
        let base = score_of(plain.get(&Mood::Chill).unwrap(), "s05");

        let liked: Vec<Song> = songs
            .iter()
            .map(|song| {
                if song.key == "s05" {
                    chill("s05", 0.8, true, None, "a5", "album:s05", &[], true)
                } else {
                    song.clone()
                }
            })
            .collect();
        let liked_score = score_of(
            candidates(&liked, &Picks::default(), &[], NOW)
                .get(&Mood::Chill)
                .unwrap(),
            "s05",
        );
        assert!((liked_score - (base + TASTE_WEIGHT * 0.5)).abs() < 1e-5);

        let heard = vec![Listen {
            key: "s05".to_string(),
            started_at: NOW - HOUR,
            outcome: PARTIAL.to_string(),
        }];
        let heard_score = score_of(
            candidates(&songs, &Picks::default(), &heard, NOW)
                .get(&Mood::Chill)
                .unwrap(),
            "s05",
        );
        let expected = base
            + TASTE_WEIGHT
                * taste(
                    false,
                    0.5f64.powf(HOUR as f64 / TASTE_HALF_LIFE_MS as f64),
                    0.0,
                )
            - FRESH_WEIGHT * fresh(Some(NOW - HOUR), NOW);
        assert!((heard_score - expected).abs() < 1e-5);
        assert!(heard_score < base);
    }

    #[test]
    fn a_picked_genre_adds_its_weight() {
        let songs = filled(
            (0..12)
                .map(|i| {
                    let genres: &[&str] = if i == 3 { &["folk"] } else { &["pop"] };
                    chill(
                        &format!("s{i:02}"),
                        0.8,
                        true,
                        None,
                        &format!("artist:s{i:02}"),
                        &format!("album:s{i:02}"),
                        genres,
                        false,
                    )
                })
                .collect(),
        );
        let none = candidates(&songs, &Picks::default(), &[], NOW);
        let folk_picks = Picks {
            genres: HashSet::from(["folk".to_string()]),
            ..Picks::default()
        };
        let folk = candidates(&songs, &folk_picks, &[], NOW);
        assert_eq!("s03", folk[&Mood::Chill][0].song.key);
        let expected = score_of(none.get(&Mood::Chill).unwrap(), "s03") + GENRE_WEIGHT;
        assert!((folk[&Mood::Chill][0].score - expected).abs() < 1e-5);
    }

    #[test]
    fn picks_languages_leaves_others_out_but_keeps_unknown_and_no_vocals() {
        let mut songs = filled(
            (0..10)
                .map(|i| plain_chill(&format!("ta{i}"), 0.8))
                .collect(),
        );
        songs.extend((0..5).map(|i| {
            let mut song = plain_chill(&format!("hi{i}"), 0.8);
            song.language = Some("hi".to_string());
            song
        }));
        let mut unknown = plain_chill("unknown", 0.8);
        unknown.language = None;
        let mut instrumental = plain_chill("instrumental", 0.8);
        instrumental.language = Some(NO_VOCALS.to_string());
        songs.extend([unknown, instrumental]);
        let picks = Picks {
            languages: HashSet::from(["ta".to_string()]),
            ..Picks::default()
        };
        let result = candidates(&songs, &picks, &[], NOW);
        let chill = keys_of(result.get(&Mood::Chill));
        assert!(chill.iter().all(|key| !key.starts_with("hi")));
        assert!(chill.contains(&"unknown") && chill.contains(&"instrumental"));
        assert_eq!(12, chill.len());
    }

    #[test]
    fn the_language_filter_is_dropped_when_too_few_songs_are_left() {
        let mut songs: Vec<Song> = (0..3)
            .map(|i| {
                let mut song = plain_chill(&format!("ta{i}"), 0.8);
                song.language = Some("ta".to_string());
                song
            })
            .collect();
        songs.extend((0..10).map(|i| {
            let mut song = plain_chill(&format!("hi{i}"), 0.8);
            song.language = Some("hi".to_string());
            song
        }));
        let songs = filled(songs);
        let picks = Picks {
            languages: HashSet::from(["ta".to_string()]),
            ..Picks::default()
        };
        let chill = candidates(&songs, &picks, &[], NOW);
        assert_eq!(13, chill[&Mood::Chill].len());
        let top: HashSet<&str> = chill[&Mood::Chill]
            .iter()
            .take(3)
            .map(|candidate| candidate.song.key.as_str())
            .collect();
        assert_eq!(HashSet::from(["ta0", "ta1", "ta2"]), top);
    }

    #[test]
    fn a_song_you_skip_is_left_out() {
        let songs = filled(
            (0..12)
                .map(|i| plain_chill(&format!("s{i:02}"), 0.8))
                .collect(),
        );
        let mut skips: Vec<Listen> = (0..3)
            .map(|i| Listen {
                key: "s04".to_string(),
                started_at: NOW - (i + 1) * 24 * HOUR,
                outcome: SKIPPED.to_string(),
            })
            .collect();
        skips.push(Listen {
            key: "s04".to_string(),
            started_at: NOW - 10 * 24 * HOUR,
            outcome: FINISHED.to_string(),
        });
        assert!(
            !keys_of(candidates(&songs, &Picks::default(), &skips, NOW).get(&Mood::Chill))
                .contains(&"s04")
        );
        skips.extend((0..2).map(|_| Listen {
            key: "s04".to_string(),
            started_at: NOW - 20 * 24 * HOUR,
            outcome: FINISHED.to_string(),
        }));
        assert!(
            keys_of(candidates(&songs, &Picks::default(), &skips, NOW).get(&Mood::Chill))
                .contains(&"s04")
        );
    }

    #[test]
    fn the_same_inputs_give_the_same_mix() {
        let songs = library(100, 30);
        let first = build_chill(&songs).unwrap();
        let mut shuffled = songs.clone();
        crate::taste_mixes::shuffle_with(&mut shuffled, &mut KotlinRandom::new(7));
        assert_eq!(first, build_chill(&songs).unwrap());
        assert_eq!(first, build_chill(&shuffled).unwrap());
        assert_eq!(MIX_SIZE, first.keys.len());
        let distinct: HashSet<&String> = first.keys.iter().collect();
        assert_eq!(first.keys.len(), distinct.len());
    }

    #[test]
    fn another_day_draws_another_mix_from_the_same_pool() {
        let songs = library(100, 30);
        let today = build_chill(&songs).unwrap();
        let tomorrow = build(
            &songs,
            &Picks::default(),
            &[],
            NOW,
            DAY + 1,
            &HashMap::new(),
        )
        .into_iter()
        .find(|mix| mix.mood == Mood::Chill)
        .unwrap();
        assert_ne!(today.keys, tomorrow.keys);
        let pool = pool(&candidates(&songs, &Picks::default(), &[], NOW)[&Mood::Chill]);
        let pool_keys: HashSet<&str> = pool
            .iter()
            .map(|candidate| candidate.song.key.as_str())
            .collect();
        assert!(
            today
                .keys
                .iter()
                .all(|key| pool_keys.contains(key.as_str()))
        );
        assert!(
            tomorrow
                .keys
                .iter()
                .all(|key| pool_keys.contains(key.as_str()))
        );
        assert_eq!(POOL_SIZE, pool.len());
    }

    #[test]
    fn higher_scores_are_likelier_to_make_the_cut() {
        let songs = library(60, 30);
        let pool = pool(&candidates(&songs, &Picks::default(), &[], NOW)[&Mood::Chill]);
        let top: HashSet<&str> = pool
            .iter()
            .take(10)
            .map(|candidate| candidate.song.key.as_str())
            .collect();
        let bottom: HashSet<&str> = pool
            .iter()
            .skip(40)
            .map(|candidate| candidate.song.key.as_str())
            .collect();
        let no_vectors: HashMap<String, Vec<f32>> = HashMap::new();
        let mut top_count = 0;
        let mut bottom_count = 0;
        for day in 0..60 {
            let keys = mix(Mood::Chill, &pool, DAY + day, &no_vectors)
                .unwrap()
                .keys;
            top_count += keys.iter().filter(|key| top.contains(key.as_str())).count();
            bottom_count += keys
                .iter()
                .filter(|key| bottom.contains(key.as_str()))
                .count();
        }
        assert!(
            top_count > bottom_count,
            "top {top_count}, bottom {bottom_count}"
        );
    }

    #[test]
    fn a_change_in_picks_changes_the_mix() {
        let songs = filled(
            (0..60)
                .map(|i| plain_chill(&format!("s{i:02}"), 0.6 + 0.3 * (i % 7) as f32 / 7.0))
                .collect(),
        );
        let songs: Vec<Song> = songs
            .into_iter()
            .map(|mut song| {
                let index = song
                    .key
                    .strip_prefix('s')
                    .and_then(|key| key.parse::<usize>().ok())
                    .unwrap_or(0);
                if index % 5 == 0 {
                    song.genres.insert("folk".to_string());
                }
                song
            })
            .collect();
        let folk_picks = Picks {
            genres: HashSet::from(["folk".to_string()]),
            ..Picks::default()
        };
        assert_ne!(
            build_chill(&songs).unwrap(),
            build(&songs, &folk_picks, &[], NOW, DAY, &HashMap::new())
                .into_iter()
                .find(|mix| mix.mood == Mood::Chill)
                .unwrap()
        );
    }

    #[test]
    fn one_version_of_each_recording() {
        let songs = filled(
            (0..12)
                .map(|i| plain_chill(&format!("s{i:02}"), 0.8))
                .collect(),
        );
        let mut vectors: HashMap<String, Vec<f32>> = songs
            .iter()
            .filter(|song| song.key.starts_with('s'))
            .enumerate()
            .map(|(i, song)| (song.key.clone(), unit(i as i64)))
            .collect();
        vectors.insert("s01".to_string(), vectors["s00"].clone());
        let mix = build(&songs, &Picks::default(), &[], NOW, DAY, &vectors)
            .into_iter()
            .find(|mix| mix.mood == Mood::Chill)
            .unwrap();
        assert!(!(mix.keys.contains(&"s00".to_string()) && mix.keys.contains(&"s01".to_string())));
        assert_eq!(11, mix.keys.len());
    }

    #[test]
    fn artist_and_album_caps_hold() {
        let songs = filled(
            (0..40)
                .map(|i| {
                    chill(
                        &format!("s{i:02}"),
                        0.8,
                        true,
                        None,
                        &format!("artist{}", i % 4),
                        &format!("album{}", i % 10),
                        &[],
                        false,
                    )
                })
                .collect(),
        );
        let mix = build_chill(&songs).unwrap();
        let mut artists: HashMap<&String, usize> = HashMap::new();
        let mut albums: HashMap<&String, usize> = HashMap::new();
        for key in &mix.keys {
            let song = songs.iter().find(|song| &song.key == key).unwrap();
            *artists
                .entry(song.artist_key.as_ref().unwrap())
                .or_default() += 1;
            *albums.entry(song.album_key.as_ref().unwrap()).or_default() += 1;
        }
        assert!(artists.values().all(|&count| count <= MAX_PER_ARTIST));
        assert!(albums.values().all(|&count| count <= MAX_PER_ALBUM));
        assert_eq!(4 * MAX_PER_ARTIST, mix.keys.len());
    }

    #[test]
    fn fewer_than_eight_songs_make_no_mix() {
        assert!(build_chill(&library(7, 30)).is_none());
        assert_eq!(8, build_chill(&library(8, 30)).unwrap().keys.len());
    }

    #[test]
    fn no_artist_twice_in_a_row_where_that_can_be_helped() {
        let s = |key: &str, artist: &str| chill(key, 0.8, true, None, artist, "album", &[], false);
        let spread = spread_artists(vec![
            s("1", "a"),
            s("2", "a"),
            s("3", "b"),
            s("4", "a"),
            s("5", "c"),
        ]);
        let keys: Vec<&str> = spread.iter().map(|song| song.key.as_str()).collect();
        assert_eq!(vec!["1", "3", "2", "5", "4"], keys);
        let two = spread_artists(vec![s("1", "a"), s("2", "a")]);
        let keys: Vec<&str> = two.iter().map(|song| song.key.as_str()).collect();
        assert_eq!(vec!["1", "2"], keys);
    }

    #[test]
    fn home_shows_picked_moods_in_their_order_or_every_mix() {
        let mixes = vec![
            Mix {
                mood: Mood::Chill,
                keys: vec!["a".to_string()],
            },
            Mix {
                mood: Mood::Party,
                keys: vec!["b".to_string()],
            },
            Mix {
                mood: Mood::Focus,
                keys: vec!["c".to_string()],
            },
        ];
        assert_eq!(mixes, for_home(&mixes, &Picks::default()));
        let picked = Picks {
            moods: vec![Mood::Focus, Mood::Romantic, Mood::Chill],
            ..Picks::default()
        };
        let shown: Vec<Mood> = for_home(&mixes, &picked)
            .into_iter()
            .map(|mix| mix.mood)
            .collect();
        assert_eq!(vec![Mood::Focus, Mood::Chill], shown);
    }

    #[test]
    fn mood_ids_round_trip() {
        for mood in Mood::ALL {
            assert_eq!(Some(mood), Mood::from_id(mood.id()));
        }
        assert!(Mood::from_id("grumpy").is_none());
    }

    #[test]
    fn caches_round_trip_and_go_stale() {
        let picks = Picks {
            moods: vec![Mood::Focus, Mood::Chill],
            genres: HashSet::from(["pop".to_string(), "folk".to_string()]),
            languages: HashSet::from(["ta".to_string()]),
        };
        let cache = MoodMixCache {
            day: 20_000,
            inputs: MoodMixCache::inputs(&picks, 1, 742),
            mixes: vec![
                Mix {
                    mood: Mood::Chill,
                    keys: vec!["Music/a b.mp3".to_string(), "Music/Tamil/ச.m4a".to_string()],
                },
                Mix {
                    mood: Mood::Party,
                    keys: Vec::new(),
                },
            ],
        };
        assert_eq!(Some(cache.clone()), MoodMixCache::decode(&cache.encode()));
        assert!(cache.is_current(20_000, &MoodMixCache::inputs(&picks, 1, 742)));
        assert!(!cache.is_current(20_001, &cache.inputs));
        assert!(!cache.is_current(20_000, &MoodMixCache::inputs(&picks, 1, 743)));
        assert!(!cache.is_current(20_000, &MoodMixCache::inputs(&picks, 2, 742)));
        let no_languages = Picks {
            languages: HashSet::new(),
            ..picks.clone()
        };
        assert!(!cache.is_current(20_000, &MoodMixCache::inputs(&no_languages, 1, 742)));
    }

    #[test]
    fn genre_and_language_order_does_not_matter_but_mood_order_does() {
        let picks = Picks {
            moods: vec![Mood::Focus, Mood::Chill],
            genres: HashSet::from(["pop".to_string(), "folk".to_string()]),
            languages: HashSet::from(["ta".to_string()]),
        };
        let reversed = Picks {
            genres: HashSet::from(["folk".to_string(), "pop".to_string()]),
            ..picks.clone()
        };
        assert_eq!(
            MoodMixCache::inputs(&picks, 1, 1),
            MoodMixCache::inputs(&reversed, 1, 1)
        );
        let moods_reversed = Picks {
            moods: vec![Mood::Chill, Mood::Focus],
            ..picks.clone()
        };
        assert_ne!(
            MoodMixCache::inputs(&picks, 1, 1),
            MoodMixCache::inputs(&moods_reversed, 1, 1)
        );
    }

    #[test]
    fn anything_else_is_rebuilt() {
        assert!(MoodMixCache::decode("2\u{001e}20000\u{001e}x").is_none());
        assert!(MoodMixCache::decode("garbage").is_none());
        let cache = MoodMixCache {
            day: 20_000,
            inputs: "x".to_string(),
            mixes: vec![Mix {
                mood: Mood::Chill,
                keys: vec!["a".to_string()],
            }],
        };
        assert!(MoodMixCache::decode(&cache.encode().replace("chill", "grumpy")).is_none());
    }
}
