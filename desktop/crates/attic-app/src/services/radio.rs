//! Port of radio/RadioController.kt. Runs one radio session for the player and keeps the Home
//! grid. The session, its engine and the chroma cache live on one worker thread; callers only send
//! keys and read a snapshot.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use attic_analysis::analyzer::SongAnalyzer;
use attic_analysis::effnet;
use attic_analysis::melody;
use attic_analysis::transition_meter::{MIN_CONFIDENCE, TRANSITIONS_VERSION};
use attic_core::models::{Library, Track};
use attic_core::records::FlowTraits;
use attic_core::{language_labels, strings, title_cleaner};
use attic_radio::mood_mixes::Mood;
use attic_radio::radio_engine::{Centroid, RadioEngine, RadioSong, RadioState, RadioTaste};
use attic_radio::speed_dial;
use attic_store::{Change, Store};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use parking_lot::{Mutex, RwLock};

use super::home::{epoch_day_at, now_millis};
use super::player::{RadioFeed, RadioSeed, RadioStart};

/// Supplies the current library. The library service owns rescanning and swaps this snapshot.
pub type LibrarySource = Arc<dyn Fn() -> Arc<Library> + Send + Sync>;
/// Supplies the day's mood fits, normally the Home feed's `mood_fits`.
pub type MoodFitsSource = Arc<dyn Fn(Mood) -> Vec<String> + Send + Sync>;

/// Kotlin's `SongAnalyzer.MODEL_VERSION` and `MoodScorer.VERSION`, both 1.
const MODEL_VERSION: i32 = 1;
const MIN_KEY_CONFIDENCE: f32 = 0.1;
const RECENT_TO_AVOID: i32 = 30;
const SPEED_DIAL_SIZE: usize = 9;
const CHROMA_CACHE: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum RadioError {
    #[error("radio service is no longer running")]
    Stopped,
    #[error("database: {0}")]
    Store(#[from] attic_store::StoreError),
}

/// What happened when the seed was checked before a session could start.
enum SeedAnalysis {
    Ready,
    /// The file could not be decoded, so radio cannot play it.
    Unreadable,
    /// The model or the store failed; this says nothing about the file.
    Unavailable,
}

/// What a screen can read without touching the worker: the Home grid and the last notice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RadioSnapshot {
    pub speed_dial: Vec<String>,
    pub message: Option<String>,
    /// The running session's context and seed song, published so a frame never waits for the worker.
    pub seed: Option<(String, String)>,
}

/// The song a radio opening should play first, and the context its queue plays under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioOpening {
    pub seed_key: String,
    pub context: String,
}

type Predicate = Box<dyn for<'a, 'b> Fn(&'a RadioSong, &'b RadioSong) -> bool + Send + Sync>;
type SpeedPredicate =
    Box<dyn for<'a, 'b> Fn(&'a speed_dial::Song, &'b speed_dial::Song) -> bool + Send + Sync>;
type Reply<T> = Sender<T>;

enum Command {
    RefreshSpeedDial(Reply<()>),
    LibraryChanged,
    Begin {
        seed: String,
        title: Option<String>,
        steer: Option<Vec<f32>>,
        mood: Option<Mood>,
        exclude: Vec<String>,
        reply: Reply<String>,
    },
    Genre {
        name: String,
        keys: Vec<String>,
        reply: Reply<Option<RadioOpening>>,
    },
    Mood {
        mood: Mood,
        name: String,
        mix_keys: Vec<String>,
        reply: Reply<Option<RadioOpening>>,
    },
    PlayingMoodMix {
        context: String,
        mood: Mood,
        keys: Vec<String>,
    },
    #[cfg(test)]
    MoodMixContext {
        context: String,
        reply: Reply<Option<(Mood, Vec<String>)>>,
    },
    Continue {
        seed: String,
        from: Option<String>,
        reply: Reply<Option<String>>,
    },
    Resume {
        seed: String,
        context: String,
    },
    Stop {
        context: Option<String>,
    },
    #[cfg(test)]
    HoldForTest {
        started: Sender<()>,
        gate: Receiver<()>,
    },
    #[cfg(test)]
    IsActive {
        context: Option<String>,
        reply: Reply<bool>,
    },
    IsCrossPick {
        key: String,
        reply: Reply<bool>,
    },
    Skipped {
        key: String,
    },
    Played {
        context: String,
        keys: Vec<String>,
    },
    Pick {
        context: String,
        in_queue: Vec<String>,
        count: usize,
        queue_would_end: bool,
        reply: Reply<Vec<String>>,
    },
    SmartPicks {
        collection: Vec<String>,
        count: usize,
        reply: Reply<Vec<String>>,
    },
    Shutdown,
}

/// Reads the melody fingerprints once and keeps the last few, as Android's `chromaCache` does.
/// Two songs with the same melody are versions of one song, even in different languages.
pub(crate) struct SameSong {
    store: Store,
    cache: Mutex<HashMap<String, Vec<u8>>>,
}

impl SameSong {
    pub(crate) fn new(store: Store) -> Self {
        Self {
            store,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn chroma(&self, key: &str) -> Vec<u8> {
        if let Some(cached) = self.cache.lock().get(key).cloned() {
            return cached;
        }
        let bytes = self.store.chroma(key).ok().flatten().unwrap_or_default();
        let mut cache = self.cache.lock();
        if !cache.contains_key(key)
            && cache.len() >= CHROMA_CACHE
            && let Some(oldest) = cache.keys().next().cloned()
        {
            cache.remove(&oldest);
        }
        cache.insert(key.to_owned(), bytes.clone());
        bytes
    }

    pub(crate) fn check(&self, first: &str, second: &str) -> bool {
        melody::score(&self.chroma(first), &self.chroma(second)) > melody::SAME_SONG
    }

    /// A fresh predicate for one engine. A boxed closure satisfies the engine's `Fn` bound; an
    /// `Arc<dyn Fn>` would need deref at the call site, which generics don't do.
    pub(crate) fn predicate(self: &Arc<Self>) -> Predicate {
        let check = Arc::clone(self);
        Box::new(move |a: &RadioSong, b: &RadioSong| check.check(&a.key, &b.key))
    }

    /// The same check for a Home grid song, whose type has no key on the radio engine's side.
    pub(crate) fn speed_predicate(self: &Arc<Self>) -> SpeedPredicate {
        let check = Arc::clone(self);
        Box::new(move |a: &speed_dial::Song, b: &speed_dial::Song| check.check(&a.key, &b.key))
    }
}

struct Session {
    seed_key: String,
    context_name: String,
    seed_vector: Option<Vec<f32>>,
    mood: Option<Mood>,
    /// A mood mix that just played: its songs and their other versions are never picked.
    exclude: HashSet<String>,
    pool: Option<HashSet<String>>,
    /// False until the player reports this context, so old queue events can't end a new session.
    seen: bool,
    engine: Option<RadioEngine<Predicate>>,
    state: Option<RadioState>,
    analyzed_count: usize,
    /// How many songs this session can pick from, for the partial-radio notice.
    song_count: usize,
    tracks: HashMap<String, Track>,
    cross_picks: HashSet<String>,
    pending_skips: Vec<String>,
    /// Set when the seed can't be read, so the worker drops the session.
    dead: bool,
}

impl Session {
    fn new(
        seed_key: String,
        context_name: String,
        seed_vector: Option<Vec<f32>>,
        mood: Option<Mood>,
        exclude: HashSet<String>,
    ) -> Self {
        Self {
            seed_key,
            context_name,
            seed_vector,
            mood,
            exclude,
            pool: None,
            seen: false,
            engine: None,
            state: None,
            analyzed_count: 0,
            song_count: 0,
            tracks: HashMap::new(),
            cross_picks: HashSet::new(),
            pending_skips: Vec::new(),
            dead: false,
        }
    }
}

struct Inputs {
    songs: Vec<RadioSong>,
    tracks: HashMap<String, Track>,
    analyzed_count: usize,
}

struct Worker {
    store: Store,
    library: LibrarySource,
    mood_fits: MoodFitsSource,
    same_song: Arc<SameSong>,
    snapshot: Arc<RwLock<Arc<RadioSnapshot>>>,
    session: Option<Session>,
    mood_mix_contexts: HashMap<String, (Mood, Vec<String>)>,
    stopped_context: Option<String>,
    inputs: Option<Inputs>,
    day: i64,
}

impl Worker {
    fn publish(&self, snapshot: RadioSnapshot) {
        *self.snapshot.write() = Arc::new(snapshot);
    }

    fn notice(&self, message: String) {
        let mut snapshot = self.snapshot.read().clone().as_ref().clone();
        snapshot.message = Some(message);
        self.publish(snapshot);
    }

    /// Publishes the seed of the current session, or clears it when there is none. Cheap: a frame
    /// reads this instead of asking the worker and waiting for it.
    fn publish_seed(&self) {
        let mut snapshot = self.snapshot.read().clone().as_ref().clone();
        snapshot.seed = self
            .session
            .as_ref()
            .map(|session| (session.context_name.clone(), session.seed_key.clone()));
        self.publish(snapshot);
    }

    fn library(&self) -> Arc<Library> {
        (self.library)()
    }

    fn context_name(title: &str) -> String {
        strings::CONTEXT_RADIO.replacen("%1$s", title, 1)
    }

    /// Every analysed song as radio sees it. Read again when analysis, likes or languages change.
    fn inputs(&mut self) -> Result<&Inputs, RadioError> {
        if self.inputs.is_none() {
            let store = &self.store;
            let library = self.library();
            let stored: HashMap<String, String> = store
                .stored_languages()?
                .into_iter()
                .map(|row| {
                    let key = row.track_key.clone();
                    (key, row.language)
                })
                .collect();
            let lyrics: HashMap<String, _> = store
                .lyrics_texts()?
                .into_iter()
                .map(|row| {
                    let key = row.track_key.clone();
                    (key, row)
                })
                .collect();
            let liked: HashSet<String> = store.liked_keys()?.into_iter().collect();
            let mut outcomes: HashMap<String, Vec<_>> = HashMap::new();
            for row in store.outcome_counts()? {
                outcomes.entry(row.track_key.clone()).or_default().push(row);
            }
            let flow: HashMap<String, FlowTraits> = store
                .flow_traits(TRANSITIONS_VERSION)?
                .into_iter()
                .map(|row| {
                    let traits = FlowTraits {
                        intro_bpm: row
                            .intro_bpm
                            .filter(|_| row.intro_beat_confidence.unwrap_or(0.0) >= MIN_CONFIDENCE),
                        outro_bpm: row
                            .outro_bpm
                            .filter(|_| row.outro_beat_confidence.unwrap_or(0.0) >= MIN_CONFIDENCE),
                        key: row
                            .key
                            .filter(|_| row.key_confidence.unwrap_or(0.0) >= MIN_KEY_CONFIDENCE),
                        ..row
                    };
                    (traits.track_key.clone(), traits)
                })
                .collect();
            let mut songs = Vec::new();
            let mut tracks = HashMap::new();
            for row in store.embeddings(MODEL_VERSION)? {
                let Some(track) = library.track(&row.track_key) else {
                    continue;
                };
                let text = lyrics.get(&track.key);
                let counts = outcomes.get(&track.key).map(Vec::as_slice).unwrap_or(&[]);
                tracks.insert(track.key.clone(), track.clone());
                let composer = track
                    .composer
                    .as_deref()
                    .map(|name| title_cleaner::split_credits(name, false))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|name| title_cleaner::normalize(&name))
                    .collect();
                songs.push(RadioSong {
                    key: track.key.clone(),
                    vector: effnet::to_floats(&row.embedding),
                    language: language_labels::resolve(
                        track.folder.as_deref(),
                        track.album.as_deref(),
                        stored.get(&track.key).map(String::as_str),
                        text.and_then(|row| row.plain.as_deref().or(row.synced.as_deref())),
                        text.is_some_and(|row| row.instrumental),
                    ),
                    artist_key: track.artist_keys.first().cloned(),
                    album_key: track.album_key.clone(),
                    affinity: RadioTaste::affinity(
                        liked.contains(&track.key),
                        count_outcomes(counts, "finished"),
                        count_outcomes(counts, "skipped") + count_outcomes(counts, "removed"),
                    ),
                    composer_keys: composer,
                    flow: flow.get(&track.key).cloned(),
                });
            }
            let analyzed_count = store.analyzed_keys_now(MODEL_VERSION)?.len();
            self.inputs = Some(Inputs {
                songs,
                tracks,
                analyzed_count,
            });
        }
        // The cache was filled above; a failed store read returns early.
        self.inputs.as_ref().ok_or(RadioError::Stopped)
    }

    fn invalidate(&mut self) {
        self.inputs = None;
    }

    fn refresh_speed_dial(&mut self) -> Result<(), RadioError> {
        let library = self.library();
        let day = epoch_day_at(now_millis());
        let played: HashMap<String, i32> = self
            .store
            .play_counts()?
            .into_iter()
            .map(|row| (row.track_key, row.play_count))
            .collect();
        let mut skips: HashMap<String, i32> = HashMap::new();
        for row in self.store.outcome_counts()? {
            if row.outcome == "skipped" || row.outcome == "removed" {
                *skips.entry(row.track_key).or_default() += row.total;
            }
        }
        let liked: HashSet<String> = self.store.liked_keys()?.into_iter().collect();
        let by_key: HashMap<String, Vec<f32>> = self
            .inputs()?
            .songs
            .iter()
            .map(|song| (song.key.clone(), song.vector.clone()))
            .collect();
        let candidates: Vec<speed_dial::Song> = library
            .tracks
            .iter()
            .map(|track| speed_dial::Song {
                key: track.key.clone(),
                vector: by_key.get(&track.key).cloned(),
                plays: played.get(&track.key).copied().unwrap_or(0),
                skips: skips.get(&track.key).copied().unwrap_or(0),
                liked: liked.contains(&track.key),
                artist_key: track.artist_keys.first().cloned(),
                album_key: track.album_key.clone(),
            })
            .collect();
        let check = self.same_song.speed_predicate();
        let keys = speed_dial::pick(&candidates, day, SPEED_DIAL_SIZE, |a, b| check(a, b))
            .into_iter()
            .map(|song| song.key)
            .collect();
        self.day = day;
        let mut snapshot = self.snapshot.read().clone().as_ref().clone();
        snapshot.speed_dial = keys;
        self.publish(snapshot);
        Ok(())
    }

    /// Songs the mood session may pick from; other sessions use the whole analysed library.
    fn in_pool(songs: Vec<RadioSong>, current: &Session) -> Vec<RadioSong> {
        let Some(pool) = &current.pool else {
            return songs;
        };
        songs
            .into_iter()
            .filter(|song| pool.contains(&song.key) || current.exclude.contains(&song.key))
            .collect()
    }

    /// Builds a fresh engine from the current inputs without losing the session's progress.
    fn rebuild(&self, current: &mut Session, songs: Vec<RadioSong>) {
        current.song_count = songs.len();
        current.engine = Some(RadioEngine::new(songs, self.same_song.predicate()));
        current.analyzed_count = self
            .inputs
            .as_ref()
            .map_or(0, |inputs| inputs.analyzed_count);
        current.tracks = self
            .inputs
            .as_ref()
            .map(|inputs| inputs.tracks.clone())
            .unwrap_or_default();
    }

    /// Analyses the seed on the spot when background analysis has not reached it yet, as Android's
    /// `ensureAnalyzed` does. Only a file that cannot be decoded is reported as unreadable.
    fn ensure_analyzed(&mut self, key: &str) -> Result<SeedAnalysis, RadioError> {
        if self.store.chroma(key)?.is_some() {
            return Ok(SeedAnalysis::Ready);
        }
        let Some(track) = self.library().track(key).cloned() else {
            return Ok(SeedAnalysis::Unreadable);
        };
        let mut analyzer = match SongAnalyzer::new() {
            Ok(analyzer) => analyzer,
            Err(error) => {
                log::error!("could not load the sound model for the radio seed: {error}");
                return Ok(SeedAnalysis::Unavailable);
            }
        };
        let analysis = analyzer.analyze(key, &track.path, now_millis());
        if analysis.sound.is_none() {
            return Ok(SeedAnalysis::Unreadable);
        }
        if let Err(error) = self.store.save_song_analysis(
            analysis.song_analysis.as_ref(),
            analysis.styles.as_ref(),
            Some(&analysis.loudness),
            Some(&analysis.transitions),
        ) {
            log::warn!("could not save the analysis of radio seed {key}: {error}");
            return Ok(SeedAnalysis::Unavailable);
        }
        // The seed's embedding was just written; the cached inputs must include it.
        self.invalidate();
        Ok(SeedAnalysis::Ready)
    }

    /// Prepares a session on its first pick. Returns false when the seed cannot be read.
    fn prepare(&mut self, current: &mut Session) -> Result<bool, RadioError> {
        match self.ensure_analyzed(&current.seed_key)? {
            SeedAnalysis::Ready => {}
            SeedAnalysis::Unreadable => {
                self.notice(strings::MESSAGE_RADIO_UNREADABLE.to_owned());
                self.stopped_context = Some(current.context_name.clone());
                current.dead = true;
                return Ok(false);
            }
            SeedAnalysis::Unavailable => {
                self.stopped_context = Some(current.context_name.clone());
                current.dead = true;
                return Ok(false);
            }
        }
        let mut steer = current.seed_vector.clone();
        let mut languages = None;
        if current.mood.is_some() {
            let fits: HashSet<String> = (self.mood_fits)(current.mood.unwrap_or(Mood::Chill))
                .into_iter()
                .chain(std::iter::once(current.seed_key.clone()))
                .collect();
            current.pool = Some(fits);
            let interests = self.store.interests()?;
            languages = (!interests.languages.is_empty())
                .then(|| interests.languages.into_iter().collect::<HashSet<String>>());
        }
        let songs = {
            let inputs = self.inputs()?;
            Self::in_pool(inputs.songs.clone(), current)
        };
        if current.mood.is_some() && steer.is_none() {
            let excluded: Vec<Vec<f32>> = songs
                .iter()
                .filter(|song| current.exclude.contains(&song.key))
                .map(|song| song.vector.clone())
                .collect();
            steer = Centroid::of(&excluded);
        }
        let cross = self.store.cross_counts()?;
        let total = |outcomes: &[&str]| -> i32 {
            cross
                .iter()
                .filter(|row| outcomes.contains(&row.outcome.as_str()))
                .map(|row| row.total)
                .sum()
        };
        let mut state = RadioState::new(
            current.seed_key.clone(),
            RadioTaste::cross_every(total(&["finished"]), total(&["skipped", "removed"])),
        );
        state.recent = self
            .store
            .recent_keys(RECENT_TO_AVOID)?
            .into_iter()
            .collect::<HashSet<String>>();
        state.recent.remove(&current.seed_key);
        state.seed_vector = steer;
        state.exclude = current.exclude.clone();
        state.languages = languages;
        for key in current.pending_skips.drain(..) {
            state.skipped(&key);
        }
        current.state = Some(state);
        self.rebuild(current, songs);
        let songs_now = current.song_count;
        let library_size = self.library().tracks.len();
        if songs_now < library_size {
            self.notice(
                strings::MESSAGE_RADIO_PARTIAL
                    .replacen("%1$s", &songs_now.to_string(), 1)
                    .replacen("%2$s", &library_size.to_string(), 1),
            );
        }
        Ok(true)
    }

    fn begin(
        &mut self,
        seed: String,
        title: Option<String>,
        steer: Option<Vec<f32>>,
        mood: Option<Mood>,
        exclude: Vec<String>,
    ) -> String {
        let name = Self::context_name(&title.unwrap_or_else(|| seed.clone()));
        self.session = Some(Session::new(
            seed,
            name.clone(),
            steer,
            mood,
            exclude.into_iter().collect(),
        ));
        self.stopped_context = None;
        self.publish_seed();
        name
    }

    fn stop(&mut self, context: Option<String>) {
        self.session = None;
        self.stopped_context = context;
        self.publish_seed();
    }

    #[cfg(test)]
    fn is_active(&mut self, context: Option<String>) -> bool {
        if context != self.stopped_context {
            self.stopped_context = None;
        }
        let Some(current) = self.session.as_mut() else {
            return false;
        };
        if context.as_deref() == Some(current.context_name.as_str()) {
            current.seen = true;
            return true;
        }
        if current.seen {
            self.session = None;
            self.publish_seed();
        }
        false
    }

    fn open_genre(
        &mut self,
        name: String,
        keys: Vec<String>,
    ) -> Result<Option<RadioOpening>, RadioError> {
        let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
        let vectors: HashMap<String, Vec<f32>> = self
            .inputs()?
            .songs
            .iter()
            .filter(|song| wanted.contains(song.key.as_str()))
            .map(|song| (song.key.clone(), song.vector.clone()))
            .collect();
        let all: Vec<Vec<f32>> = vectors.values().cloned().collect();
        let Some(centre) = Centroid::of(&all) else {
            self.notice(strings::MESSAGE_GENRE_RADIO_UNANALYSED.to_owned());
            return Ok(None);
        };
        let Some(seed_key) = Centroid::nearest(&centre, &vectors) else {
            self.notice(strings::MESSAGE_GENRE_RADIO_UNANALYSED.to_owned());
            return Ok(None);
        };
        let context = self.begin(seed_key.clone(), Some(name), Some(centre), None, Vec::new());
        Ok(Some(RadioOpening { seed_key, context }))
    }

    fn open_mood(
        &mut self,
        mood: Mood,
        name: String,
        mix_keys: Vec<String>,
    ) -> Result<Option<RadioOpening>, RadioError> {
        let fits = (self.mood_fits)(mood);
        let wanted: HashSet<&str> = fits
            .iter()
            .chain(mix_keys.iter())
            .map(String::as_str)
            .collect();
        let vectors: HashMap<String, Vec<f32>> = self
            .inputs()?
            .songs
            .iter()
            .filter(|song| wanted.contains(song.key.as_str()))
            .map(|song| (song.key.clone(), song.vector.clone()))
            .collect();
        let centre = Centroid::of(
            &mix_keys
                .iter()
                .filter_map(|key| vectors.get(key))
                .cloned()
                .collect::<Vec<_>>(),
        )
        .or_else(|| {
            Centroid::of(
                &fits
                    .iter()
                    .filter_map(|key| vectors.get(key))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        });
        let fit_vectors: HashMap<String, Vec<f32>> = vectors
            .into_iter()
            .filter(|(key, _)| fits.contains(key))
            .collect();
        let seed_key = centre
            .as_ref()
            .and_then(|centre| Centroid::nearest(centre, &fit_vectors));
        let Some((seed_key, centre)) = seed_key.zip(centre) else {
            self.notice(strings::MESSAGE_MOOD_RADIO_UNANALYSED.to_owned());
            return Ok(None);
        };
        let context = self.begin(
            seed_key.clone(),
            Some(name),
            Some(centre),
            Some(mood),
            Vec::new(),
        );
        Ok(Some(RadioOpening { seed_key, context }))
    }

    fn continue_from(&mut self, seed: String, from: Option<String>) -> Option<String> {
        if from.as_deref() == self.stopped_context.as_deref() {
            return None;
        }
        if let Some(context) = &from
            && let Some((mood, keys)) = self.mood_mix_contexts.get(context).cloned()
        {
            let name = Self::context_name(context);
            if Some(name.as_str()) == self.stopped_context.as_deref() {
                return None;
            }
            let exclude = keys.into_iter().filter(|key| *key != seed).collect();
            let mut session = Session::new(seed, name.clone(), None, Some(mood), exclude);
            session.seen = true;
            self.session = Some(session);
            self.publish_seed();
            return Some(name);
        }
        let title = self
            .library()
            .track(&seed)
            .map(|track| track.title.clone())
            .unwrap_or_else(|| seed.clone());
        let name = Self::context_name(&title);
        if Some(name.as_str()) == self.stopped_context.as_deref() {
            return None;
        }
        let mut session = Session::new(seed, name.clone(), None, None, HashSet::new());
        session.seen = true;
        self.session = Some(session);
        self.publish_seed();
        Some(name)
    }

    fn pick(
        &mut self,
        context: &str,
        in_queue: Vec<String>,
        count: usize,
        queue_would_end: bool,
    ) -> Result<Vec<String>, RadioError> {
        let Some(mut current) = self.session.take() else {
            return Ok(Vec::new());
        };
        if current.context_name != context {
            self.session = Some(current);
            return Ok(Vec::new());
        }
        let picks = self.pick_session(&mut current, in_queue, count, queue_would_end);
        if current.dead {
            self.stopped_context = Some(current.context_name.clone());
            self.publish_seed();
        } else {
            self.session = Some(current);
        }
        picks
    }

    fn pick_session(
        &mut self,
        current: &mut Session,
        in_queue: Vec<String>,
        count: usize,
        queue_would_end: bool,
    ) -> Result<Vec<String>, RadioError> {
        if current.engine.is_none() && !self.prepare(current)? {
            return Ok(Vec::new());
        }
        let analyzed_now = self.store.analyzed_keys_now(MODEL_VERSION)?.len();
        if self.inputs.is_none() || analyzed_now != current.analyzed_count {
            self.invalidate();
            let songs = {
                let inputs = self.inputs()?;
                Self::in_pool(inputs.songs.clone(), current)
            };
            self.rebuild(current, songs);
        }
        let engine = current.engine.as_ref().ok_or(RadioError::Stopped)?;
        let state = current.state.as_mut().ok_or(RadioError::Stopped)?;
        let mut picks = Vec::with_capacity(count);
        for key in in_queue {
            if !state.played_keys().contains(&key) {
                state.played(&key);
            }
        }
        for _ in 0..count {
            let Some(next) = engine.next(state, queue_would_end && picks.is_empty()) else {
                break;
            };
            if state.pending_cross() == Some(next.key.as_str()) {
                current.cross_picks.insert(next.key.clone());
            }
            state.played(&next.key);
            if current.tracks.contains_key(&next.key) {
                picks.push(next.key.clone());
            }
        }
        Ok(picks)
    }

    fn smart_picks(
        &mut self,
        collection: Vec<String>,
        count: usize,
    ) -> Result<Vec<String>, RadioError> {
        if count == 0 || collection.is_empty() {
            return Ok(Vec::new());
        }
        let recent = self.store.recent_keys(RECENT_TO_AVOID)?;
        let all: Vec<RadioSong> = self.inputs()?.songs.clone();
        let wanted: HashSet<&str> = collection.iter().map(String::as_str).collect();
        let members: Vec<RadioSong> = all
            .iter()
            .filter(|song| wanted.contains(song.key.as_str()))
            .cloned()
            .collect();
        if members.is_empty() {
            return Ok(Vec::new());
        }
        let mut state = RadioState::for_collection(&members, recent);
        let engine = RadioEngine::new(all, self.same_song.predicate());
        let mut picks = Vec::with_capacity(count);
        while picks.len() < count {
            let Some(next) = engine.next(&mut state, false) else {
                break;
            };
            state.played(&next.key);
            picks.push(next.key.clone());
        }
        Ok(picks)
    }

    fn run(
        &mut self,
        commands: Receiver<Command>,
        changes: Receiver<Change>,
        tick: Receiver<InstantTick>,
    ) {
        let _ = self.refresh_speed_dial();
        loop {
            crossbeam_channel::select! {
                recv(commands) -> command => match command {
                    Ok(Command::Shutdown) | Err(_) => break,
                    Ok(command) => self.handle(command),
                },
                recv(changes) -> change => {
                    if let Ok(change) = change
                        && matches!(change, Change::Analysis | Change::Liked | Change::ListeningEvents | Change::Languages | Change::Lyrics | Change::Settings)
                    {
                        self.invalidate();
                        let _ = self.refresh_speed_dial();
                    }
                },
                recv(tick) -> _ => {
                    let day = epoch_day_at(now_millis());
                    if day != self.day {
                        let _ = self.refresh_speed_dial();
                    }
                },
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::RefreshSpeedDial(reply) => {
                let _ = self.refresh_speed_dial();
                let _ = reply.send(());
            }
            Command::LibraryChanged => {
                self.invalidate();
                let _ = self.refresh_speed_dial();
            }
            Command::Begin {
                seed,
                title,
                steer,
                mood,
                exclude,
                reply,
            } => {
                let context = self.begin(seed, title, steer, mood, exclude);
                let _ = reply.send(context);
            }
            Command::Genre { name, keys, reply } => {
                let opening = self.open_genre(name, keys);
                let _ = reply.send(opening.unwrap_or(None));
            }
            Command::Mood {
                mood,
                name,
                mix_keys,
                reply,
            } => {
                let opening = self.open_mood(mood, name, mix_keys);
                let _ = reply.send(opening.unwrap_or(None));
            }
            Command::PlayingMoodMix {
                context,
                mood,
                keys,
            } => {
                self.mood_mix_contexts.insert(context, (mood, keys));
            }
            #[cfg(test)]
            Command::MoodMixContext { context, reply } => {
                let _ = reply.send(self.mood_mix_contexts.get(&context).cloned());
            }
            Command::Continue { seed, from, reply } => {
                let _ = reply.send(self.continue_from(seed, from));
            }
            Command::Resume { seed, context } => {
                if self.session.is_none() {
                    let mut session = Session::new(seed, context, None, None, HashSet::new());
                    session.seen = true;
                    self.session = Some(session);
                    self.publish_seed();
                }
            }
            Command::Stop { context } => self.stop(context),
            #[cfg(test)]
            Command::HoldForTest { started, gate } => {
                let _ = started.send(());
                let _ = gate.recv();
            }
            #[cfg(test)]
            Command::IsActive { context, reply } => {
                let _ = reply.send(self.is_active(context));
            }
            Command::IsCrossPick { key, reply } => {
                let _ = reply.send(
                    self.session
                        .as_ref()
                        .is_some_and(|session| session.cross_picks.contains(&key)),
                );
            }
            Command::Skipped { key } => {
                if let Some(session) = self.session.as_mut() {
                    if let Some(state) = session.state.as_mut() {
                        state.skipped(&key);
                    } else {
                        session.pending_skips.push(key);
                    }
                }
            }
            Command::Played { context, keys } => {
                if let Some(session) = self.session.as_mut()
                    && session.context_name == context
                    && let Some(state) = session.state.as_mut()
                {
                    for key in keys {
                        if !state.played_keys().contains(&key) {
                            state.played(&key);
                        }
                    }
                }
            }
            Command::Pick {
                context,
                in_queue,
                count,
                queue_would_end,
                reply,
            } => {
                let picks = self
                    .pick(&context, in_queue, count, queue_would_end)
                    .unwrap_or_default();
                let _ = reply.send(picks);
            }
            Command::SmartPicks {
                collection,
                count,
                reply,
            } => {
                let picks = self.smart_picks(collection, count).unwrap_or_default();
                let _ = reply.send(picks);
            }
            Command::Shutdown => {}
        }
    }
}

fn count_outcomes(counts: &[attic_core::records::OutcomeCount], outcome: &str) -> i32 {
    counts
        .iter()
        .filter(|row| row.outcome == outcome)
        .map(|row| row.total)
        .sum()
}

/// A one-second tick, used only to notice a new local day.
type InstantTick = std::time::Instant;

/// Runs the radio the player asks to keep filled. Clone for screens and the player; every method
/// is safe to call from any thread and never blocks a UI frame.
#[derive(Clone)]
pub struct RadioController {
    commands: Sender<Command>,
    snapshot: Arc<RwLock<Arc<RadioSnapshot>>>,
}

impl RadioController {
    /// Starts the worker. `library` returns the current library snapshot, `mood_fits` the day's
    /// fitting songs for a mood; a controller with no mood radio can pass an empty closure.
    pub fn new(store: Store, library: LibrarySource, mood_fits: MoodFitsSource) -> Self {
        let snapshot = Arc::new(RwLock::new(Arc::new(RadioSnapshot::default())));
        let (commands, receiver) = unbounded();
        let changes = store.subscribe();
        let tick = crossbeam_channel::tick(std::time::Duration::from_secs(1));
        let same_song = Arc::new(SameSong::new(store.clone()));
        let mut worker = Worker {
            same_song,
            store,
            library,
            mood_fits,
            snapshot: Arc::clone(&snapshot),
            session: None,
            mood_mix_contexts: HashMap::new(),
            stopped_context: None,
            inputs: None,
            day: epoch_day_at(now_millis()),
        };
        if let Err(error) = std::thread::Builder::new()
            .name("attic-radio".to_owned())
            .spawn(move || worker.run(receiver, changes, tick))
        {
            log::error!("couldn't start the radio worker: {error}");
        }
        let service = Self { commands, snapshot };
        // The first grid is ready before a screen can read the snapshot.
        service.refresh_speed_dial();
        service
    }

    /// The Home grid and latest notice, cheap to copy each frame.
    pub fn snapshot(&self) -> Arc<RadioSnapshot> {
        self.snapshot.read().clone()
    }

    fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Command, fallback: T) -> T {
        let (reply, receiver) = bounded(1);
        if self.commands.send(make(reply)).is_err() {
            log::warn!("radio worker has stopped");
            return fallback;
        }
        receiver.recv().unwrap_or(fallback)
    }

    /// Reads likes, plays and outcomes again for the Home grid. Cheap enough to call as Home appears.
    pub fn refresh_speed_dial(&self) {
        self.ask(Command::RefreshSpeedDial, ())
    }

    /// Call after a library rescan so analysed songs and Home's grid are re-read.
    pub fn library_changed(&self) {
        let _ = self.commands.send(Command::LibraryChanged);
    }

    /// Opens a session seeded from one song and returns its context name for the player.
    pub fn begin(
        &self,
        seed_key: String,
        title: Option<String>,
        steer_to: Option<Vec<f32>>,
        mood: Option<Mood>,
        exclude: Vec<String>,
    ) -> String {
        self.ask(
            |reply| Command::Begin {
                seed: seed_key,
                title,
                steer: steer_to,
                mood,
                exclude,
                reply,
            },
            String::new(),
        )
    }

    /// Opens genre radio from the song nearest the genre's sound, or reports that none is analysed.
    pub fn open_genre_radio(&self, name: String, keys: Vec<String>) -> Option<RadioOpening> {
        self.ask(|reply| Command::Genre { name, keys, reply }, None)
    }

    /// Opens mood radio from the song nearest the day's mix, picking only songs that fit the mood.
    pub fn open_mood_radio(
        &self,
        mood: Mood,
        name: String,
        mix_keys: Vec<String>,
    ) -> Option<RadioOpening> {
        self.ask(
            |reply| Command::Mood {
                mood,
                name,
                mix_keys,
                reply,
            },
            None,
        )
    }

    /// Remembers a mood mix playing under `context`, so autoplay carries on as that mood's radio.
    pub fn playing_mood_mix(&self, context: String, mood: Mood, keys: Vec<String>) {
        let _ = self.commands.send(Command::PlayingMoodMix {
            context,
            mood,
            keys,
        });
    }

    /// The mix remembered for a context, for tests of mood autoplay.
    #[cfg(test)]
    pub fn mood_mix_context_for_test(&self, context: String) -> Option<(Mood, Vec<String>)> {
        self.ask(|reply| Command::MoodMixContext { context, reply }, None)
    }

    /// Takes over at the end of an ordinary queue. Returns the new context, or None to leave autoplay alone.
    pub fn continue_from(&self, seed_key: String, from_context: Option<String>) -> Option<String> {
        self.ask(
            |reply| Command::Continue {
                seed: seed_key,
                from: from_context,
                reply,
            },
            None,
        )
    }

    /// Resumes a saved session when nothing else is running.
    pub fn resume(&self, seed_key: String, context: String) {
        let _ = self.commands.send(Command::Resume {
            seed: seed_key,
            context,
        });
    }

    /// Ends the session. `context` keeps an ordinary queue from being refilled.
    pub fn stop(&self, context: Option<String>) {
        let _ = self.commands.send(Command::Stop { context });
    }

    /// Holds the worker on a gate, for tests that a frame never waits for it.
    #[cfg(test)]
    pub fn hold_worker_for_test(&self, started: Sender<()>, gate: Receiver<()>) {
        let _ = self.commands.send(Command::HoldForTest { started, gate });
    }

    /// True while the player is playing this session's context.
    #[cfg(test)]
    pub fn is_active(&self, context: Option<String>) -> bool {
        self.ask(|reply| Command::IsActive { context, reply }, false)
    }

    /// Whether a pick was chosen as this session's cross-language song.
    pub fn is_cross_pick(&self, key: String) -> bool {
        self.ask(|reply| Command::IsCrossPick { key, reply }, false)
    }

    /// The player reports a skipped song; it is never picked again in this session.
    pub fn skipped(&self, key: String) {
        let _ = self.commands.send(Command::Skipped { key });
    }

    /// Songs the player has already queued, so radio does not return them again.
    pub fn played(&self, context: String, keys: Vec<String>) {
        let _ = self.commands.send(Command::Played { context, keys });
    }

    /// The next `count` song keys for this session, leaving out `in_queue`.
    pub fn next(
        &self,
        context: String,
        in_queue: Vec<String>,
        count: usize,
        queue_would_end: bool,
    ) -> Vec<String> {
        self.ask(
            |reply| Command::Pick {
                context,
                in_queue,
                count,
                queue_would_end,
                reply,
            },
            Vec::new(),
        )
    }

    /// Smart shuffle's picks for a playlist or Favourites, without touching a running session.
    pub fn smart_picks(&self, collection: Vec<String>, count: usize) -> Vec<String> {
        self.ask(
            |reply| Command::SmartPicks {
                collection,
                count,
                reply,
            },
            Vec::new(),
        )
    }
}

impl Drop for RadioController {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
    }
}

/// The player asks for songs without naming the session, so this adapter remembers the context
/// `start` returned and passes it to the controller's context-aware calls. Genre and mood seeds
/// arrive with their collection's keys; the controller chooses the seed song nearest its sound.
#[derive(Clone)]
pub struct PlayerRadioFeed {
    controller: RadioController,
    context: Arc<RwLock<Option<String>>>,
}

impl PlayerRadioFeed {
    /// Wraps a controller for the player's `RadioFeed` seam.
    pub fn new(controller: RadioController) -> Self {
        Self {
            controller,
            context: Arc::new(RwLock::new(None)),
        }
    }
}

impl RadioFeed for PlayerRadioFeed {
    fn start(&self, seed: RadioSeed) -> Option<RadioStart> {
        let opening = match seed {
            RadioSeed::Song { key, name } => {
                let context =
                    self.controller
                        .begin(key.clone(), Some(name), None, None, Vec::new());
                (!context.is_empty()).then_some(RadioStart {
                    seed_key: key,
                    context,
                })
            }
            RadioSeed::Genre { name, keys, .. } => self
                .controller
                .open_genre_radio(name, keys)
                .map(|opening| RadioStart {
                    seed_key: opening.seed_key,
                    context: opening.context,
                }),
            RadioSeed::Mood { name, keys, .. } => {
                let mood = Mood::from_id(&name.to_lowercase()).unwrap_or(Mood::Chill);
                self.controller
                    .open_mood_radio(mood, name, keys)
                    .map(|opening| RadioStart {
                        seed_key: opening.seed_key,
                        context: opening.context,
                    })
            }
        }?;
        *self.context.write() = Some(opening.context.clone());
        Some(opening)
    }

    fn next(&self, n: usize, exclude: &[String]) -> Vec<String> {
        let Some(context) = self.context.read().clone() else {
            return Vec::new();
        };
        // The player tops up a running queue, so it is not at the very end when it asks.
        self.controller.next(context, exclude.to_vec(), n, false)
    }

    fn smart_picks(&self, collection: Vec<String>, count: usize) -> Vec<String> {
        self.controller.smart_picks(collection, count)
    }

    fn played(&self, key: &str) {
        if let Some(context) = self.context.read().clone() {
            self.controller.played(context, vec![key.to_owned()]);
        }
    }

    fn skipped(&self, key: &str) {
        self.controller.skipped(key.to_owned());
    }

    fn stop(&self) {
        let context = self.context.write().take();
        self.controller.stop(context);
    }

    fn is_cross_pick(&self, key: &str) -> bool {
        self.controller.is_cross_pick(key.to_owned())
    }

    fn resume(&self, seed: &str, context: &str) {
        self.controller.resume(seed.to_owned(), context.to_owned());
        *self.context.write() = Some(context.to_owned());
    }

    fn continue_from(&self, key: &str, from_context: Option<&str>) -> Option<String> {
        let context = self
            .controller
            .continue_from(key.to_owned(), from_context.map(str::to_owned))?;
        *self.context.write() = Some(context.clone());
        Some(context)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use attic_core::models::{Album, Artist, FolderPlaylist};
    use attic_core::records::{Liked, SongAnalysis, SongLanguage};
    use attic_radio::radio_engine::RadioTaste;

    use super::*;

    const NOW: i64 = 1_795_435_200_000;

    fn track(key: &str, title: &str, folder: Option<&str>) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 0,
            title: title.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: vec![format!("artist-{key}")],
            album: None,
            album_key: None,
            folder: folder.map(str::to_owned),
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: NOW / 1000,
            genre: None,
            composer: None,
            path: PathBuf::from(key),
        }
    }

    fn library(keys: &[&str], folder: Option<&str>) -> Arc<Library> {
        let tracks: Vec<Track> = keys
            .iter()
            .enumerate()
            .map(|(i, key)| track(key, &format!("Song {i}"), folder))
            .collect();
        Arc::new(Library::new(
            tracks,
            Vec::<Album>::new(),
            Vec::<Artist>::new(),
            Vec::<FolderPlaylist>::new(),
        ))
    }

    fn store_with_songs(keys: &[&str], vectors: &[Vec<f32>]) -> Store {
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        for (i, key) in keys.iter().enumerate() {
            store
                .save_analysis(&SongAnalysis {
                    track_key: (*key).to_owned(),
                    model_version: MODEL_VERSION,
                    embedding: Some(effnet::to_bytes(&vectors[i])),
                    chroma: Some(vec![i as u8; 36]),
                    analyzed_at: NOW,
                    embedding_norm: None,
                })
                .unwrap();
        }
        store
    }

    fn unit(values: Vec<f32>) -> Vec<f32> {
        let norm: f32 = values.iter().map(|value| value * value).sum::<f32>().sqrt();
        values.into_iter().map(|value| value / norm).collect()
    }

    fn controller(
        store: Store,
        lib: Arc<Library>,
        fits: impl Fn(Mood) -> Vec<String> + Send + Sync + 'static,
    ) -> RadioController {
        RadioController::new(store, Arc::new(move || Arc::clone(&lib)), Arc::new(fits))
    }

    #[test]
    fn the_snapshot_publishes_the_seed_without_a_worker_wait() {
        let keys = ["seed", "other"];
        let radio = controller(
            store_with_songs(&keys, &[unit(vec![1.0, 0.0]), unit(vec![0.0, 1.0])]),
            library(&keys, None),
            |_| Vec::new(),
        );
        let context = radio.begin("seed".to_owned(), None, None, None, Vec::new());
        assert_eq!(Some((context, "seed".to_owned())), radio.snapshot().seed);
        radio.stop(None);
        // `stop` is a non-blocking send; a later reply means the worker has applied it.
        let _ = radio.is_active(None);
        assert_eq!(None, radio.snapshot().seed);
    }

    #[test]
    fn song_radio_picks_similar_songs_and_honours_skips() {
        let keys = ["seed", "near", "far", "third", "fourth"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.95, 0.3]),
            unit(vec![0.0, 1.0]),
            unit(vec![0.9, 0.4]),
            unit(vec![0.2, 0.98]),
        ];
        let store = store_with_songs(&keys, &vectors);
        let lib = library(&keys, Some("English"));
        let radio = controller(store, lib, |_| Vec::new());

        let context = radio.begin("seed".to_owned(), None, None, None, Vec::new());
        assert_eq!("Radio · seed", context);
        assert!(radio.is_active(Some(context.clone())));
        let picks = radio.next(context.clone(), Vec::new(), 1, true);
        assert_eq!(vec!["near".to_owned()], picks);

        radio.skipped("near".to_owned());
        let next = radio.next(context.clone(), Vec::new(), 1, true);
        assert_eq!(1, next.len());
        assert!(!next.contains(&"near".to_owned()));
        radio.stop(Some(context));
        assert!(
            radio
                .next("Radio · seed".to_owned(), Vec::new(), 1, false)
                .is_empty()
        );
    }

    #[test]
    fn mood_radio_uses_the_day_s_fits_and_language_interests() {
        let keys = ["seed", "fit", "other"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.9, 0.3]),
            unit(vec![0.0, 1.0]),
        ];
        let store = store_with_songs(&keys, &vectors);
        store
            .save_language(&SongLanguage {
                track_key: "seed".to_owned(),
                language: "ta".to_owned(),
                source: "manual".to_owned(),
            })
            .unwrap();
        store
            .save_language(&SongLanguage {
                track_key: "fit".to_owned(),
                language: "hi".to_owned(),
                source: "manual".to_owned(),
            })
            .unwrap();
        let lib = library(&keys, None);
        let radio = controller(store, lib, |mood| {
            assert_eq!(Mood::Chill, mood);
            vec!["fit".to_owned(), "seed".to_owned()]
        });

        let opening = radio
            .open_mood_radio(Mood::Chill, "Chill".to_owned(), vec!["fit".to_owned()])
            .expect("opening");
        assert_eq!("Radio · Chill", opening.context);
        // The fit is closer in sound, but the Hindi song doesn't fit the Tamil seed's language.
        let picks = radio.next(opening.context, Vec::new(), 2, false);
        assert!(!picks.contains(&"fit".to_owned()));
    }

    #[test]
    fn same_melody_keeps_one_version_of_a_song() {
        let keys = ["a", "b", "other"];
        // Chroma like the analysis codec writes it: one dominant pitch class, its fifth, and
        // a low floor elsewhere. Identical fingerprints score well above the same-song threshold.
        let mut chroma = Vec::new();
        for frame in 0..400 {
            let note = (frame * 5) % 12;
            for class in 0..12 {
                let level = if class == note {
                    242
                } else if class == (note + 7) % 12 {
                    64
                } else {
                    15
                };
                chroma.push(level);
            }
        }
        let mut other_chroma = Vec::new();
        for frame in 0..400 {
            let note = (frame * 7 + 3) % 12;
            for class in 0..12 {
                let level = if class == note {
                    242
                } else if class == (note + 7) % 12 {
                    64
                } else {
                    15
                };
                other_chroma.push(level);
            }
        }
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        for (key, vector, fingerprint) in [
            ("a", unit(vec![1.0, 0.0]), chroma.clone()),
            ("b", unit(vec![1.0, 0.05]), chroma.clone()),
            ("other", unit(vec![0.0, 1.0]), other_chroma),
        ] {
            store
                .save_analysis(&SongAnalysis {
                    track_key: key.to_owned(),
                    model_version: MODEL_VERSION,
                    embedding: Some(effnet::to_bytes(&vector)),
                    chroma: Some(fingerprint),
                    analyzed_at: NOW,
                    embedding_norm: None,
                })
                .unwrap();
        }
        let radio = controller(store.clone(), library(&keys, None), |_| Vec::new());
        let check = SameSong::new(store);
        assert!(check.check("a", "b"));
        assert!(!check.check("a", "other"));

        let context = radio.begin("a".to_owned(), None, None, None, Vec::new());
        let picks = radio.next(context, Vec::new(), 3, true);
        assert_eq!(
            vec!["other".to_owned()],
            picks,
            "the seed's other version is left out, even with the queue ending"
        );
    }

    #[test]
    fn smart_picks_exclude_the_collection() {
        let keys = ["one", "two", "three", "four", "five"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.9, 0.2]),
            unit(vec![0.95, 0.1]),
            unit(vec![0.8, 0.4]),
            unit(vec![0.0, 1.0]),
        ];
        let store = store_with_songs(&keys, &vectors);
        let radio = controller(store, library(&keys, None), |_| Vec::new());
        let picks = radio.smart_picks(vec!["one".to_owned(), "two".to_owned()], 2);
        assert!(!picks.is_empty());
        assert!(!picks.contains(&"one".to_owned()));
        assert!(!picks.contains(&"two".to_owned()));
    }

    #[test]
    fn likes_move_affinity_and_taste_stays_bounded() {
        assert_eq!(0.03, RadioTaste::affinity(true, 0, 0));
        assert!(RadioTaste::affinity(true, 3, 0) > RadioTaste::affinity(false, 3, 0));
        assert_eq!(10, RadioTaste::cross_every(0, 0));
    }

    #[test]
    fn an_unreadable_seed_reports_the_radio_message() {
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let radio = controller(store, library(&[], None), |_| Vec::new());
        let context = radio.begin("missing".to_owned(), None, None, None, Vec::new());
        assert!(radio.next(context, Vec::new(), 1, false).is_empty());
        assert_eq!(
            Some(strings::MESSAGE_RADIO_UNREADABLE.to_owned()),
            radio.snapshot().message
        );
    }

    #[test]
    fn player_feed_drives_the_queue() {
        let keys = ["seed", "near", "third", "fourth", "far"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.95, 0.3]),
            unit(vec![0.9, 0.4]),
            unit(vec![0.85, 0.5]),
            unit(vec![0.0, 1.0]),
        ];
        let store = store_with_songs(&keys, &vectors);
        let feed = PlayerRadioFeed::new(controller(store, library(&keys, Some("English")), |_| {
            Vec::new()
        }));

        let opening = feed
            .start(RadioSeed::Song {
                key: "seed".to_owned(),
                name: "Seed".to_owned(),
            })
            .unwrap();
        assert_eq!("Radio · Seed", opening.context);
        assert_eq!("seed", opening.seed_key);
        let picks = feed.next(2, &["seed".to_owned()]);
        assert_eq!(2, picks.len());
        assert!(!picks.contains(&"seed".to_owned()));
        feed.played(&picks[0]);
        feed.skipped(&picks[1]);
        let next = feed.next(1, &["seed".to_owned()]);
        assert!(!next.contains(&picks[1]));
        assert!(!feed.is_cross_pick(&picks[0]));

        feed.stop();
        assert!(feed.next(2, &[]).is_empty());
    }

    #[test]
    fn player_feed_maps_genre_and_mood_seeds() {
        let keys = ["seed", "near", "far"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.9, 0.4]),
            unit(vec![0.6, 0.8]),
        ];
        let feed = PlayerRadioFeed::new(controller(
            store_with_songs(&keys, &vectors),
            library(&keys, Some("English")),
            |_| Vec::new(),
        ));
        let genre = feed
            .start(RadioSeed::Genre {
                key: "rock".to_owned(),
                name: "Rock".to_owned(),
                keys: keys.iter().map(|key| (*key).to_owned()).collect(),
            })
            .unwrap();
        assert_eq!("Radio · Rock", genre.context);
        assert_eq!("near", genre.seed_key, "the song nearest the genre's sound");
        assert_eq!(2, feed.next(2, &[]).len());

        let keys = ["seed", "local", "fit"];
        let vectors = [
            unit(vec![1.0, 0.0]),
            unit(vec![0.95, 0.3]),
            unit(vec![0.9, 0.4]),
        ];
        let store = store_with_songs(&keys, &vectors);
        for (key, language) in [("seed", "ta"), ("local", "ta"), ("fit", "hi")] {
            store
                .save_language(&SongLanguage {
                    track_key: key.to_owned(),
                    language: language.to_owned(),
                    source: "manual".to_owned(),
                })
                .unwrap();
        }
        let feed = PlayerRadioFeed::new(controller(store, library(&keys, None), |_| {
            vec!["fit".to_owned(), "local".to_owned(), "seed".to_owned()]
        }));
        let mood = feed
            .start(RadioSeed::Mood {
                key: "chill".to_owned(),
                name: "Chill".to_owned(),
                keys: vec!["seed".to_owned(), "local".to_owned(), "fit".to_owned()],
            })
            .unwrap();
        assert_eq!("Radio · Chill", mood.context);
        assert_eq!("local", mood.seed_key, "the fit nearest the mix's sound");
        // The Hindi song doesn't fit the Tamil seed's language, and is its other version.
        assert_eq!(vec!["seed".to_owned()], feed.next(2, &[]));
    }

    #[test]
    fn speed_dial_is_read_by_the_controller() {
        let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
        let vectors: Vec<Vec<f32>> = keys
            .iter()
            .enumerate()
            .map(|(i, _)| unit(vec![1.0, i as f32 / 10.0]))
            .collect();
        let store = store_with_songs(&keys, &vectors);
        store
            .like(&Liked {
                track_key: "a".to_owned(),
                liked_at: NOW,
            })
            .unwrap();
        let radio = controller(store, library(&keys, None), |_| Vec::new());
        radio.refresh_speed_dial();
        let snapshot = radio.snapshot();
        assert!(!snapshot.speed_dial.is_empty());
        assert!(snapshot.speed_dial.len() <= SPEED_DIAL_SIZE);
    }
}
