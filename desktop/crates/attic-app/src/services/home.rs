//! Port of home/HomeFeed.kt. Builds everything Home reads — the hero data, the Home grid, the
//! history shelves, the day's taste mixes and mood mixes — on one worker thread and publishes one
//! snapshot. Mixes live in text caches in a folder the caller owns, as on Android.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use attic_analysis::effnet::{self, assets_dir};
use attic_analysis::mood_heads::MoodSignals;
use attic_analysis::styles::StyleLabels;
use attic_core::genres::{self, StyleScore};
use attic_core::models::Library;
use attic_core::records::History;
use attic_core::title_cleaner;
use attic_radio::home_shelves;
use attic_radio::mood_mixes::{self, Mood};
use attic_radio::speed_dial;
use attic_radio::taste_mixes::{self, MixCache};
use attic_store::{Change, Store};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use parking_lot::RwLock;
use rand::SeedableRng;
use rand::seq::SliceRandom;

use super::radio::{LibrarySource, SameSong};

/// Kotlin's `SongAnalyzer.MODEL_VERSION` and `MoodScorer.VERSION`, both 1.
const MODEL_VERSION: i32 = 1;
const SPEED_DIAL_SIZE: usize = 9;
const START_LISTENING_SIZE: usize = 4;
const SQL_CHUNK: usize = 500;
/// TasteMixes needs three mixes of at least four played or liked songs each.
const MIN_MIX_SEEDS: usize = 12;
const TASTE_CACHE_FILE: &str = "taste-mixes.txt";
const MOOD_CACHE_FILE: &str = "mood-mixes.txt";

/// Supplies the clock, in epoch milliseconds. Tests can freeze or move it.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Milliseconds since the epoch. `jiff` would be equally happy here.
pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

fn zoned_at(millis: i64) -> Option<ZonedDateTime> {
    Timestamp::from_millisecond(millis)
        .ok()
        .map(|stamp| stamp.to_zoned_datetime(TimeZone::system()))
}

/// The local calendar day, as `LocalDate.now().toEpochDay()` gives it.
pub(crate) fn epoch_day_at(millis: i64) -> i64 {
    zoned_at(millis).map_or_else(
        || millis.div_euclid(86_400_000),
        |zoned| {
            let date = zoned.date();
            days_from_civil(date.year() as i32, date.month() as u8, date.day() as u8)
        },
    )
}

/// The local UTC offset at one instant, for the Recap's wall-clock hours and days.
pub(crate) fn local_offset_ms(millis: i64) -> i64 {
    zoned_at(millis).map_or(0, |zoned| i64::from(zoned.offset().seconds()) * 1000)
}

/// The local year, month and day containing an instant.
pub(crate) fn local_date_at(millis: i64) -> (i32, u8, u8) {
    zoned_at(millis).map_or_else(
        || {
            let days = millis.div_euclid(86_400_000);
            let (year, month, day) = civil_from_days(days);
            (year, month, day)
        },
        |zoned| {
            let date = zoned.date();
            (date.year() as i32, date.month() as u8, date.day() as u8)
        },
    )
}

/// The epoch day of a local calendar date.
pub(crate) fn epoch_day_of(year: i32, month: u8, day: u8) -> i64 {
    days_from_civil(year, month, day)
}

/// Epoch milliseconds when a local calendar day began, used for the Recap's period boundaries.
pub(crate) fn local_midnight_of_day(epoch_day: i64) -> i64 {
    let (year, month, day) = civil_from_days(epoch_day);
    jiff::civil::DateTime::new(year as i16, month as i8, day as i8, 0, 0, 0, 0)
        .ok()
        .and_then(|date| date.to_zoned_datetime(TimeZone::system()).ok())
        .map_or_else(
            || epoch_day.saturating_mul(86_400_000),
            |midnight| midnight.timestamp().as_millisecond(),
        )
}

/// Epoch milliseconds when the local day containing `millis` began.
pub(crate) fn local_midnight_ms(millis: i64) -> i64 {
    zoned_at(millis)
        .and_then(|zoned| {
            let date = zoned.date();
            jiff::civil::DateTime::new(date.year(), date.month(), date.day(), 0, 0, 0, 0)
                .ok()?
                .to_zoned_datetime(zoned.time_zone().clone())
                .ok()
        })
        .map_or_else(
            || epoch_day_at(millis).saturating_mul(86_400_000),
            |midnight| midnight.timestamp().as_millisecond(),
        )
}

// Howard Hinnant's civil calendar algorithms, used when jiff has no zone for an instant.
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let mut y = i64::from(year);
    let m = i64::from(month);
    y -= i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days.saturating_add(719_468);
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        (y + i64::from(month <= 2)).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        month as u8,
        day as u8,
    )
}

/// Bridges the analysis crate's stored labels to the genre rules in the core crate.
struct GenreLabels(StyleLabels);

impl genres::StyleLabels for GenreLabels {
    fn genre(&self, index: usize) -> Option<&str> {
        self.0.labels.get(index).map(|_| self.0.genre(index))
    }
}

/// Everything Home shows that the feed owns. Song keys are mapped to tracks by the screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    /// The local day these mixes belong to.
    pub day: i64,
    pub shelves: home_shelves::Result,
    pub mixes: Vec<taste_mixes::Mix>,
    /// Every mood with a mix today, in mood order. Home narrows these to the listener's picks.
    pub mood_mixes: Vec<mood_mixes::Mix>,
    /// The listener's picks, for `mood_mixes::for_home`.
    pub mood_picks: mood_mixes::Picks,
    /// False until the first refresh has worked out the mood mixes.
    pub moods_built: bool,
    pub speed_dial: Vec<String>,
    /// Four songs picked at random before the listener has played anything.
    pub start_listening: Vec<String>,
    pub favourites: Vec<String>,
    pub recent: Vec<String>,
    pub biggest_album_keys: Vec<String>,
    pub biggest_artist_keys: Vec<String>,
    pub spotlight_artist_key: Option<String>,
}

type Reply<T> = Sender<T>;

enum Command {
    Refresh(Reply<()>),
    LibraryChanged,
    MoodFits {
        mood: Mood,
        reply: Reply<Vec<String>>,
    },
    Shutdown,
}

struct Worker {
    store: Store,
    library: LibrarySource,
    clock: Clock,
    cache_dir: PathBuf,
    same_song: Arc<SameSong>,
    snapshot: Arc<RwLock<Arc<Feed>>>,
    mix_cache: Option<MixCache>,
    mood_cache: Option<mood_mixes::MoodMixCache>,
    fits: Option<BTreeMap<Mood, Vec<String>>>,
    day: i64,
}

impl Worker {
    fn publish(&self, feed: Feed) {
        *self.snapshot.write() = Arc::new(feed);
    }

    fn library(&self) -> Arc<Library> {
        (self.library)()
    }

    fn read_mix_cache(&self) -> Option<MixCache> {
        std::fs::read_to_string(self.cache_dir.join(TASTE_CACHE_FILE))
            .ok()
            .and_then(|text| MixCache::decode(&text))
    }

    fn write_mix_cache(&self, cache: &MixCache) {
        if let Err(error) = std::fs::create_dir_all(&self.cache_dir)
            .and_then(|_| std::fs::write(self.cache_dir.join(TASTE_CACHE_FILE), cache.encode()))
        {
            log::warn!("couldn't save the mixes: {error}");
        }
    }

    fn read_mood_cache(&self) -> Option<mood_mixes::MoodMixCache> {
        std::fs::read_to_string(self.cache_dir.join(MOOD_CACHE_FILE))
            .ok()
            .and_then(|text| mood_mixes::MoodMixCache::decode(&text))
    }

    fn write_mood_cache(&self, cache: &mood_mixes::MoodMixCache) {
        if let Err(error) = std::fs::create_dir_all(&self.cache_dir)
            .and_then(|_| std::fs::write(self.cache_dir.join(MOOD_CACHE_FILE), cache.encode()))
        {
            log::warn!("couldn't save the mood mixes: {error}");
        }
    }

    fn picks(&self) -> mood_mixes::Picks {
        let interests = self.store.interests().unwrap_or_default();
        mood_mixes::Picks {
            moods: interests
                .moods
                .iter()
                .filter_map(|id| Mood::from_id(id))
                .collect(),
            genres: interests.genres.into_iter().collect(),
            languages: interests.languages.into_iter().collect(),
        }
    }

    fn speed_dial(&self, library: &Library) -> Vec<String> {
        let vectors: HashMap<String, Vec<f32>> = self
            .store
            .embeddings(MODEL_VERSION)
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.track_key, effnet::to_floats(&row.embedding)))
            .collect();
        let plays: HashMap<String, i32> = self
            .store
            .play_counts()
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.track_key, row.play_count))
            .collect();
        let mut skips: HashMap<String, i32> = HashMap::new();
        for row in self.store.outcome_counts().unwrap_or_default() {
            if row.outcome == "skipped" || row.outcome == "removed" {
                *skips.entry(row.track_key).or_default() += row.total;
            }
        }
        let liked: HashSet<String> = self
            .store
            .liked_keys()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let candidates: Vec<speed_dial::Song> = library
            .tracks
            .iter()
            .map(|track| speed_dial::Song {
                key: track.key.clone(),
                vector: vectors.get(&track.key).cloned(),
                plays: plays.get(&track.key).copied().unwrap_or(0),
                skips: skips.get(&track.key).copied().unwrap_or(0),
                liked: liked.contains(&track.key),
                artist_key: track.artist_keys.first().cloned(),
                album_key: track.album_key.clone(),
            })
            .collect();
        let check = self.same_song.speed_predicate();
        let day = epoch_day_at((self.clock)());
        speed_dial::pick(&candidates, day, SPEED_DIAL_SIZE, |a, b| check(a, b))
            .into_iter()
            .map(|song| song.key)
            .collect()
    }

    /// The day's taste mixes, rebuilt only when the day or the number of analysed seeds changes.
    fn taste_mixes(
        &mut self,
        library: &Library,
        history: &[History],
        liked: &HashSet<String>,
        day: i64,
    ) -> Vec<taste_mixes::Mix> {
        let analysed: HashSet<String> = self
            .store
            .analyzed_keys_now(MODEL_VERSION)
            .unwrap_or_default()
            .into_iter()
            .collect();
        let seeds_now = history
            .iter()
            .map(|row| row.track_key.as_str())
            .chain(liked.iter().map(String::as_str))
            .filter(|key| analysed.contains(*key) && library.track(key).is_some())
            .count();
        let cached = self.mix_cache.clone().or_else(|| self.read_mix_cache());
        if let Some(cache) = cached
            && cache.is_current(day, seeds_now)
        {
            self.mix_cache = Some(cache.clone());
            return cache.mixes;
        }
        let built = if seeds_now < MIN_MIX_SEEDS {
            MixCache {
                day,
                seeds: seeds_now,
                mixes: Vec::new(),
            }
        } else {
            let vectors: HashMap<String, Vec<f32>> = self
                .store
                .embeddings(MODEL_VERSION)
                .unwrap_or_default()
                .into_iter()
                .map(|row| (row.track_key, effnet::to_floats(&row.embedding)))
                .collect();
            let plays: HashMap<String, i32> = history
                .iter()
                .map(|row| (row.track_key.clone(), row.play_count))
                .collect();
            let mut skips: HashMap<String, i32> = HashMap::new();
            for row in self.store.outcome_counts().unwrap_or_default() {
                if row.outcome == "skipped" || row.outcome == "removed" {
                    *skips.entry(row.track_key).or_default() += row.total;
                }
            }
            let songs: Vec<taste_mixes::Song> = library
                .tracks
                .iter()
                .map(|track| taste_mixes::Song {
                    key: track.key.clone(),
                    vector: vectors.get(&track.key).cloned(),
                    plays: plays.get(&track.key).copied().unwrap_or(0),
                    skips: skips.get(&track.key).copied().unwrap_or(0),
                    liked: liked.contains(&track.key),
                    artist_key: track.artist_keys.first().cloned(),
                })
                .collect();
            MixCache {
                day,
                seeds: seeds_now,
                mixes: taste_mixes::build(&songs, day),
            }
        };
        self.mix_cache = Some(built.clone());
        self.write_mix_cache(&built);
        built.mixes
    }

    /// Style labels are only needed when the listener picked genres by name. The analysis crate
    /// owns the list; this adapter gives the core genre rules the one method they need from it.
    fn style_labels() -> Option<GenreLabels> {
        let path = assets_dir().ok()?.join(StyleLabels::ASSET);
        let text = std::fs::read_to_string(path).ok()?;
        StyleLabels::parse(&text).ok().map(GenreLabels)
    }

    /// Every mood's fitting songs. Genres and languages are only worked out when picked.
    fn mood_candidates(
        &self,
        library: &Library,
        liked: &HashSet<String>,
        now_ms: i64,
        picks: &mood_mixes::Picks,
    ) -> Option<BTreeMap<Mood, Vec<mood_mixes::Candidate>>> {
        let rows = self.store.moods(MODEL_VERSION).unwrap_or_default();
        if rows.is_empty() {
            return None;
        }
        let styles: Option<GenreLabels> = if picks.genres.is_empty() {
            None
        } else {
            Self::style_labels()
        };
        let style_rows: HashMap<String, Vec<StyleScore>> = match &styles {
            Some(_) => self
                .store
                .styles_now(MODEL_VERSION)
                .unwrap_or_default()
                .into_iter()
                .map(|row| {
                    let scores = attic_analysis::styles::StyleCodec::decode(&row.top)
                        .into_iter()
                        .map(|score| attic_core::genres::StyleScore {
                            label: score.label,
                            score: score.score,
                        })
                        .collect();
                    (row.track_key, scores)
                })
                .collect(),
            None => HashMap::new(),
        };
        let stored: HashMap<String, String> = self
            .store
            .stored_languages()
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.track_key, row.language))
            .collect();
        let lyrics: HashMap<String, _> = self
            .store
            .lyrics_texts()
            .unwrap_or_default()
            .into_iter()
            .map(|row| {
                let key = row.track_key.clone();
                (key, row)
            })
            .collect();
        let mut songs = Vec::new();
        for row in rows {
            let Some(track) = library.track(&row.track_key) else {
                continue;
            };
            let text = lyrics.get(&track.key);
            let genres = styles
                .as_ref()
                .map(|labels| {
                    genres::song_genres(
                        track,
                        style_rows.get(&track.key).map(Vec::as_slice),
                        labels,
                    )
                    .into_iter()
                    .map(|name| title_cleaner::normalize(&name))
                    .collect::<HashSet<String>>()
                })
                .unwrap_or_default();
            songs.push(mood_mixes::Song {
                key: track.key.clone(),
                signals: MoodSignals::decode(&row.scores),
                language: if picks.languages.is_empty() {
                    None
                } else {
                    attic_core::language_labels::resolve(
                        track.folder.as_deref(),
                        track.album.as_deref(),
                        stored.get(&track.key).map(String::as_str),
                        text.and_then(|row| row.plain.as_deref().or(row.synced.as_deref())),
                        text.is_some_and(|row| row.instrumental),
                    )
                },
                genres,
                artist_key: track.artist_keys.first().cloned(),
                album_key: track.album_key.clone(),
                liked: liked.contains(&track.key),
            });
        }
        let listens = self
            .store
            .listens()
            .unwrap_or_default()
            .into_iter()
            .map(|row| mood_mixes::Listen {
                key: row.track_key,
                started_at: row.started_at,
                outcome: row.outcome,
            })
            .collect::<Vec<_>>();
        Some(mood_mixes::candidates(&songs, picks, &listens, now_ms))
    }

    /// Today's mood mixes. The cache keeps them fixed for the day unless the inputs change.
    fn mood_mixes(
        &mut self,
        library: &Library,
        liked: &HashSet<String>,
        now_ms: i64,
        day: i64,
        picks: &mood_mixes::Picks,
    ) -> Vec<mood_mixes::Mix> {
        let scored = self.store.mood_count(MODEL_VERSION).unwrap_or(0).max(0) as usize;
        let inputs = mood_mixes::MoodMixCache::inputs(picks, MODEL_VERSION, scored);
        let cached = self.mood_cache.clone().or_else(|| self.read_mood_cache());
        if let Some(cache) = cached
            && cache.is_current(day, &inputs)
        {
            self.mood_cache = Some(cache.clone());
            return cache.mixes;
        }
        if scored < mood_mixes::MIN_SONGS {
            let cache = mood_mixes::MoodMixCache {
                day,
                inputs,
                mixes: Vec::new(),
            };
            self.mood_cache = Some(cache.clone());
            self.write_mood_cache(&cache);
            return cache.mixes;
        }
        let candidates = self.mood_candidates(library, liked, now_ms, picks);
        self.fits = candidates.as_ref().map(|all| {
            all.iter()
                .map(|(mood, list)| {
                    (
                        *mood,
                        list.iter()
                            .map(|candidate| candidate.song.key.clone())
                            .collect(),
                    )
                })
                .collect()
        });
        let pools: BTreeMap<Mood, Vec<mood_mixes::Candidate>> = candidates
            .unwrap_or_default()
            .into_iter()
            .map(|(mood, list)| (mood, mood_mixes::pool(&list)))
            .collect();
        // Only the pools' embeddings are read, so one version of a recording doesn't crowd a mix.
        let keys: Vec<String> = pools
            .values()
            .flat_map(|pool| pool.iter().map(|candidate| candidate.song.key.clone()))
            .collect::<HashSet<String>>()
            .into_iter()
            .collect();
        let mut vectors = HashMap::new();
        for chunk in keys.chunks(SQL_CHUNK) {
            for row in self
                .store
                .embeddings_for(MODEL_VERSION, chunk)
                .unwrap_or_default()
            {
                vectors.insert(row.track_key, effnet::to_floats(&row.embedding));
            }
        }
        let mixes = pools
            .into_iter()
            .filter_map(|(mood, pool)| mood_mixes::mix(mood, &pool, day, &vectors))
            .collect();
        let cache = mood_mixes::MoodMixCache { day, inputs, mixes };
        self.mood_cache = Some(cache.clone());
        self.write_mood_cache(&cache);
        cache.mixes
    }

    fn mood_fits(&mut self, mood: Mood) -> Vec<String> {
        if self.fits.is_none() {
            let library = self.library();
            let liked: HashSet<String> = self
                .store
                .liked_keys()
                .unwrap_or_default()
                .into_iter()
                .collect();
            let picks = self.picks();
            self.fits = self
                .mood_candidates(&library, &liked, (self.clock)(), &picks)
                .map(|all| {
                    all.into_iter()
                        .map(|(mood, list)| {
                            (
                                mood,
                                list.into_iter()
                                    .map(|candidate| candidate.song.key)
                                    .collect(),
                            )
                        })
                        .collect()
                });
        }
        self.fits
            .as_ref()
            .and_then(|all| all.get(&mood))
            .cloned()
            .unwrap_or_default()
    }

    fn refresh(&mut self) {
        let now_ms = (self.clock)();
        let day = epoch_day_at(now_ms);
        let library = self.library();
        let history = self.store.all_history().unwrap_or_default();
        let liked: HashMap<String, i64> = self
            .store
            .all_liked()
            .unwrap_or_default()
            .into_iter()
            .map(|row| (row.track_key, row.liked_at))
            .collect();
        let shelves = home_shelves::build(
            &library
                .tracks
                .iter()
                .map(|track| home_shelves::Song {
                    key: track.key.clone(),
                    date_added_sec: track.date_added_sec,
                })
                .collect::<Vec<_>>(),
            &history
                .iter()
                .map(|row| home_shelves::Played {
                    key: row.track_key.clone(),
                    last_played_at: row.last_played_at,
                    play_count: row.play_count,
                })
                .collect::<Vec<_>>(),
            &self
                .store
                .listens_since(now_ms.saturating_sub(home_shelves::ON_REPEAT_DAYS * 86_400_000))
                .unwrap_or_default()
                .into_iter()
                .map(|row| home_shelves::Listen {
                    key: row.track_key,
                    started_at: row.started_at,
                    outcome: row.outcome,
                })
                .collect::<Vec<_>>(),
            &liked,
            now_ms,
        );
        let liked_keys: HashSet<String> = liked.keys().cloned().collect();
        let mixes = self.taste_mixes(&library, &history, &liked_keys, day);
        let picks = self.picks();
        let mood_mixes = self.mood_mixes(&library, &liked_keys, now_ms, day, &picks);
        let recent = self
            .store
            .recent_keys(12)
            .unwrap_or_default()
            .into_iter()
            .filter(|key| library.track(key).is_some())
            .collect::<Vec<_>>();
        let start_listening = if recent.is_empty() {
            let mut songs = library.tracks.clone();
            let mut random = rand::rngs::StdRng::seed_from_u64(day as u64);
            songs.shuffle(&mut random);
            songs
                .into_iter()
                .take(START_LISTENING_SIZE)
                .map(|song| song.key)
                .collect()
        } else {
            Vec::new()
        };
        let mut biggest_albums = library.albums.clone();
        biggest_albums.sort_by(|a, b| {
            b.tracks
                .len()
                .cmp(&a.tracks.len())
                .then_with(|| a.key.cmp(&b.key))
        });
        let mut biggest_artists = library.artists.clone();
        biggest_artists.sort_by(|a, b| {
            b.tracks
                .len()
                .cmp(&a.tracks.len())
                .then_with(|| a.key.cmp(&b.key))
        });
        let feed = Feed {
            day,
            shelves,
            mixes,
            mood_mixes,
            mood_picks: picks,
            moods_built: true,
            speed_dial: self.speed_dial(&library),
            start_listening,
            favourites: liked_keys
                .into_iter()
                .filter(|key| library.track(key).is_some())
                .collect(),
            recent,
            biggest_album_keys: biggest_albums
                .into_iter()
                .take(14)
                .map(|album| album.key)
                .collect(),
            biggest_artist_keys: biggest_artists
                .iter()
                .take(14)
                .map(|artist| artist.key.clone())
                .collect(),
            spotlight_artist_key: biggest_artists
                .iter()
                .find(|artist| artist.albums.len() >= 2)
                .map(|artist| artist.key.clone()),
        };
        self.day = day;
        if self.snapshot.read().as_ref() != &feed {
            self.publish(feed);
        }
    }

    fn run(
        &mut self,
        commands: Receiver<Command>,
        changes: Receiver<Change>,
        tick: Receiver<std::time::Instant>,
    ) {
        self.refresh();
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
                        self.fits = None;
                        self.refresh();
                    }
                },
                recv(tick) -> _ => {
                    if epoch_day_at((self.clock)()) != self.day {
                        self.fits = None;
                        self.mix_cache = None;
                        self.mood_cache = None;
                        self.refresh();
                    }
                },
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Refresh(reply) => {
                self.refresh();
                let _ = reply.send(());
            }
            Command::LibraryChanged => {
                self.fits = None;
                self.refresh();
            }
            Command::MoodFits { mood, reply } => {
                let _ = reply.send(self.mood_fits(mood));
            }
            Command::Shutdown => {}
        }
    }
}

/// Publishes Home's feed from a worker and reads it back without blocking a frame. Clone for screens.
#[derive(Clone)]
pub struct HomeFeed {
    commands: Sender<Command>,
    snapshot: Arc<RwLock<Arc<Feed>>>,
}

impl HomeFeed {
    /// Starts the worker. `cache_dir` holds the two daily mix cache files.
    pub fn new(store: Store, library: LibrarySource, cache_dir: PathBuf) -> Self {
        Self::with_clock(store, library, cache_dir, Arc::new(now_millis))
    }

    /// The same feed with an injected clock, for tests and for a simulated day change.
    pub fn with_clock(
        store: Store,
        library: LibrarySource,
        cache_dir: PathBuf,
        clock: Clock,
    ) -> Self {
        let snapshot = Arc::new(RwLock::new(Arc::new(Feed::default())));
        let (commands, receiver) = unbounded();
        let changes = store.subscribe();
        let tick = crossbeam_channel::tick(std::time::Duration::from_secs(1));
        let mut worker = Worker {
            same_song: Arc::new(SameSong::new(store.clone())),
            store,
            library,
            clock,
            cache_dir,
            snapshot: Arc::clone(&snapshot),
            mix_cache: None,
            mood_cache: None,
            fits: None,
            day: epoch_day_at(now_millis()),
        };
        if let Err(error) = std::thread::Builder::new()
            .name("attic-home".to_owned())
            .spawn(move || worker.run(receiver, changes, tick))
        {
            log::error!("couldn't start the home worker: {error}");
        }
        let service = Self { commands, snapshot };
        // Publish the first feed before a screen can read the snapshot.
        service.refresh();
        service
    }

    /// The current feed, cheap to copy each frame.
    pub fn snapshot(&self) -> Arc<Feed> {
        self.snapshot.read().clone()
    }

    fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Command, fallback: T) -> T {
        let (reply, receiver) = bounded(1);
        if self.commands.send(make(reply)).is_err() {
            log::warn!("home worker has stopped");
            return fallback;
        }
        receiver.recv().unwrap_or(fallback)
    }

    /// Reads the log again, as Home appearing does. The worker skips publishing an equal feed.
    pub fn refresh(&self) {
        self.ask(Command::Refresh, ())
    }

    /// Call after a library rescan so shelves, mixes and the hero follow the new library.
    pub fn library_changed(&self) {
        let _ = self.commands.send(Command::LibraryChanged);
    }

    /// The songs that fit a mood best, as today's mixes were built from.
    pub fn mood_fits(&self, mood: Mood) -> Vec<String> {
        self.ask(|reply| Command::MoodFits { mood, reply }, Vec::new())
    }

    /// Publishes a feed directly, for tests that need a mood mix without waiting for a day's analysis.
    #[cfg(test)]
    pub fn publish_for_test(&self, feed: Feed) {
        *self.snapshot.write() = Arc::new(feed);
    }

    /// Today's mixes narrowed to the listener's mood picks, as Home shows them.
    pub fn mood_mixes_for_home(&self) -> Vec<mood_mixes::Mix> {
        let feed = self.snapshot();
        mood_mixes::for_home(&feed.mood_mixes, &feed.mood_picks)
    }
}

impl Drop for HomeFeed {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use attic_core::models::{Album, Artist, FolderPlaylist};
    use attic_core::records::SongAnalysis;

    use super::*;

    fn track(key: &str, added_sec: i64) -> attic_core::models::Track {
        attic_core::models::Track {
            key: key.to_owned(),
            media_id: 0,
            title: key.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: vec!["artist".to_owned()],
            album: None,
            album_key: None,
            folder: Some("English".to_owned()),
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: added_sec,
            genre: None,
            composer: None,
            path: PathBuf::from(key),
        }
    }

    fn library(count: usize, now_ms: i64) -> Arc<Library> {
        let tracks = (0..count)
            .map(|i| track(&format!("song{i}"), now_ms / 1000 - (i as i64 + 1) * 86_400))
            .collect();
        Arc::new(Library::new(
            tracks,
            Vec::<Album>::new(),
            Vec::<Artist>::new(),
            Vec::<FolderPlaylist>::new(),
        ))
    }

    fn analyse(store: &Store, keys: &[String]) {
        for (i, key) in keys.iter().enumerate() {
            let vector = vec![1.0, i as f32 / 100.0, 0.0];
            store
                .save_analysis(&SongAnalysis {
                    track_key: key.clone(),
                    model_version: MODEL_VERSION,
                    embedding: Some(effnet::to_bytes(&vector)),
                    chroma: Some(vec![i as u8; 36]),
                    analyzed_at: 0,
                    embedding_norm: None,
                })
                .unwrap();
        }
    }

    #[test]
    fn feed_builds_shelves_from_history_and_likes() {
        let now = now_millis();
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let lib = library(12, now);
        for i in 0..4 {
            let key = format!("song{i}");
            store
                .save_history(&[attic_core::records::History {
                    track_key: key.clone(),
                    last_played_at: now - 1_000,
                    play_count: 4,
                }])
                .unwrap();
            for _ in 0..2 {
                store
                    .insert_event(&attic_core::records::ListeningEvent {
                        id: 0,
                        track_key: key.clone(),
                        started_at: now - 2_000,
                        listened_ms: 120_000,
                        duration_ms: 180_000,
                        outcome: "finished".to_owned(),
                        context_name: None,
                        radio_cross: false,
                    })
                    .unwrap();
            }
        }
        let dir = std::env::temp_dir().join(format!("attic-home-shelves-{}", std::process::id()));
        let home = HomeFeed::new(store, Arc::new(move || Arc::clone(&lib)), dir.clone());
        let feed = home.snapshot();
        assert_eq!(4, feed.shelves.on_repeat.len());
        assert!(feed.moods_built);
        assert!(feed.favourites.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn feed_is_stable_within_a_day_and_rebuilt_the_next() {
        let now = now_millis();
        let day = epoch_day_at(now);
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let lib = library(20, now);
        analyse(
            &store,
            &lib.tracks
                .iter()
                .map(|track| track.key.clone())
                .collect::<Vec<_>>(),
        );
        let clock = Arc::new(std::sync::atomic::AtomicI64::new(now));
        let feed_clock: Clock = {
            let clock = Arc::clone(&clock);
            Arc::new(move || clock.load(std::sync::atomic::Ordering::SeqCst))
        };
        let dir = std::env::temp_dir().join(format!("attic-home-test-{}", std::process::id()));
        let home = HomeFeed::with_clock(
            store,
            Arc::new(move || Arc::clone(&lib)),
            dir.clone(),
            feed_clock,
        );

        let first = home.snapshot();
        assert_eq!(day, first.day);
        home.refresh();
        let again = home.snapshot();
        assert_eq!(
            first, again,
            "a second refresh on the same day changes nothing"
        );

        clock.store(now + 86_400_000, std::sync::atomic::Ordering::SeqCst);
        home.refresh();
        let tomorrow = home.snapshot();
        assert_eq!(day + 1, tomorrow.day);
        let cached = std::fs::read_to_string(dir.join(TASTE_CACHE_FILE)).unwrap();
        assert_eq!(day + 1, MixCache::decode(&cached).unwrap().day);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn time_helpers_follow_the_system_zone() {
        let now = now_millis();
        let (year, month, day) = local_date_at(now);
        let midnight = local_midnight_ms(now);
        assert!(midnight <= now && now - midnight < 86_400_000);
        assert_eq!(epoch_day_at(midnight), epoch_day_at(now));
        assert!(local_offset_ms(midnight).abs() <= 24 * 3_600_000);
        assert!(year >= 2020 && (1..=12).contains(&month) && (1..=31).contains(&day));
    }
}
