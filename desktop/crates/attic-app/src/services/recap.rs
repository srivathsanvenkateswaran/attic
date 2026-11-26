//! Port of wrapped/WrappedRepository.kt. Reads the listening log and resolves each song's language
//! from the library and saved corrections, then asks `attic_radio::recap` for every period Home
//! offers. The work runs on one worker thread; screens copy a snapshot.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use attic_core::models::Library;
use attic_core::records::ListenRow;
use attic_core::{language_labels, strings};
use attic_radio::recap::{self, ListenInput, Recap, RecapPeriod};
use attic_store::{Change, Store};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use parking_lot::RwLock;

use super::home::{
    Clock, epoch_day_at, epoch_day_of, local_midnight_of_day, local_offset_ms, now_millis,
};

use super::radio::LibrarySource;

const DAY_MS: i64 = 86_400_000;

/// The Recap for each period, plus the listen count that decides whether Home shows its card.
#[derive(Clone, Debug, PartialEq)]
pub struct RecapSnapshot {
    pub recaps: Vec<(RecapPeriod, Recap)>,
    pub listen_count: i32,
    /// The local day these periods were built for.
    pub day: i64,
}

/// An empty Recap for the moment before the worker's first snapshot arrives.
fn empty_recap() -> Recap {
    Recap {
        listened_ms: 0,
        plays: 0,
        song_count: 0,
        artist_count: 0,
        top_songs: Vec::new(),
        top_artists: Vec::new(),
        languages: Vec::new(),
        hours: [0; 24],
        days_listened: 0,
        longest_streak: 0,
        biggest_day: None,
        on_repeat: None,
        discoveries: 0,
        radio_share: 0.0,
        first_listen: None,
        logged_since: None,
    }
}

impl Default for RecapSnapshot {
    fn default() -> Self {
        Self {
            recaps: [
                RecapPeriod::Week,
                RecapPeriod::Month,
                RecapPeriod::Year,
                RecapPeriod::AllTime,
            ]
            .into_iter()
            .map(|period| (period, empty_recap()))
            .collect(),
            listen_count: 0,
            day: 0,
        }
    }
}

/// A stored listen moved onto the wall-clock timeline the Recap's UTC arithmetic expects.
struct WallListen(recap::Listen);

impl ListenInput for WallListen {
    fn track_key(&self) -> &str {
        &self.0.track_key
    }
    fn started_at(&self) -> i64 {
        self.0.started_at
    }
    fn listened_ms(&self) -> i64 {
        self.0.listened_ms
    }
    fn outcome(&self) -> &str {
        &self.0.outcome
    }
    fn context_name(&self) -> Option<&str> {
        self.0.context_name.as_deref()
    }
}

type Reply<T> = Sender<T>;

enum Command {
    Refresh(Reply<()>),
    LibraryChanged,
    Shutdown,
}

struct Worker {
    store: Store,
    library: LibrarySource,
    clock: Clock,
    snapshot: Arc<RwLock<Arc<RecapSnapshot>>>,
}

impl Worker {
    fn publish(&self, snapshot: RecapSnapshot) {
        *self.snapshot.write() = Arc::new(snapshot);
    }

    /// Recap's arithmetic is UTC-based. Shifting instants by the local offset makes its hours and
    /// days wall-clock hours and days, as `ZoneId.systemDefault()` does on Android.
    fn wall_clock(listens: &[ListenRow]) -> Vec<WallListen> {
        listens
            .iter()
            .map(|row| {
                WallListen(recap::Listen {
                    track_key: row.track_key.clone(),
                    started_at: row
                        .started_at
                        .saturating_add(local_offset_ms(row.started_at)),
                    listened_ms: row.listened_ms,
                    outcome: row.outcome.clone(),
                    context_name: row.context_name.clone(),
                })
            })
            .collect()
    }

    /// Undoes [`Self::wall_clock`] on an instant Recap copied back into its result.
    fn instant(pseudo_ms: i64) -> i64 {
        let offset = local_offset_ms(pseudo_ms);
        let real = pseudo_ms.saturating_sub(offset);
        pseudo_ms.saturating_sub(local_offset_ms(real))
    }

    /// Start of the period's first local day, inclusive, in epoch milliseconds.
    fn start_of(period: RecapPeriod, now_ms: i64) -> i64 {
        match period {
            RecapPeriod::AllTime => 0,
            RecapPeriod::Week => {
                // Kotlin's Monday-first week, with epoch day 0 a Thursday.
                let weekday = (epoch_day_at(now_ms) + 3).rem_euclid(7);
                local_midnight_of_day(epoch_day_at(now_ms) - weekday)
            }
            RecapPeriod::Month => {
                let (year, month, _) = super::home::local_date_at(now_ms);
                local_midnight_of_day(epoch_day_of(year, month, 1))
            }
            RecapPeriod::Year => {
                let (year, _, _) = super::home::local_date_at(now_ms);
                local_midnight_of_day(epoch_day_of(year, 1, 1))
            }
        }
    }

    /// Stored corrections and lyrics win over the folder and album guesses in the crate.
    fn song_info(
        &self,
        library: &Library,
        listens: &[ListenRow],
    ) -> HashMap<String, recap::SongInfo> {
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
        let heard: HashSet<&str> = listens.iter().map(|row| row.track_key.as_str()).collect();
        library
            .tracks
            .iter()
            .filter(|track| heard.contains(track.key.as_str()))
            .map(|track| {
                let text = lyrics.get(&track.key);
                let language = language_labels::resolve(
                    track.folder.as_deref(),
                    track.album.as_deref(),
                    stored.get(&track.key).map(String::as_str),
                    text.and_then(|row| row.plain.as_deref().or(row.synced.as_deref())),
                    text.is_some_and(|row| row.instrumental),
                );
                (
                    track.key.clone(),
                    recap::SongInfo {
                        artist_keys: track
                            .artist_keys
                            .iter()
                            .filter(|key| library.artist_by_key.contains_key(*key))
                            .cloned()
                            .collect(),
                        language,
                    },
                )
            })
            .collect()
    }

    fn refresh(&mut self) {
        let now_ms = (self.clock)();
        let library = (self.library)();
        let listens = self.store.listens().unwrap_or_default();
        let info = self.song_info(&library, &listens);
        let shifted = Self::wall_clock(&listens);
        let mut recaps = Vec::new();
        for period in [
            RecapPeriod::Week,
            RecapPeriod::Month,
            RecapPeriod::Year,
            RecapPeriod::AllTime,
        ] {
            let local_start = Self::start_of(period, now_ms);
            let start = local_start.saturating_add(local_offset_ms(local_start));
            let mut built = recap::build(&shifted, start..i64::MAX, &info);
            if let Some(listen) = built.first_listen.as_mut() {
                listen.started_at = Self::instant(listen.started_at);
            }
            if let Some(logged) = built.logged_since.as_mut() {
                *logged = Self::instant(*logged);
            }
            recaps.push((period, built));
        }
        let snapshot = RecapSnapshot {
            recaps,
            listen_count: self.store.listen_count().unwrap_or(0),
            day: epoch_day_at(now_ms),
        };
        if self.snapshot.read().as_ref() != &snapshot {
            self.publish(snapshot);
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
                    Ok(Command::Refresh(reply)) => {
                        self.refresh();
                        let _ = reply.send(());
                    }
                    Ok(Command::LibraryChanged) => self.refresh(),
                },
                recv(changes) -> change => {
                    if let Ok(change) = change
                        && matches!(change, Change::ListeningEvents | Change::Languages | Change::Lyrics | Change::Analysis)
                    {
                        self.refresh();
                    }
                },
                recv(tick) -> _ => {
                    if epoch_day_at((self.clock)()) != self.snapshot.read().day {
                        self.refresh();
                    }
                },
            }
        }
    }
}

/// Reads the listening log and builds each period's Recap. Clone for screens; all methods are
/// safe to call from any thread and read only the published snapshot.
#[derive(Clone)]
pub struct RecapRepository {
    commands: Sender<Command>,
    snapshot: Arc<RwLock<Arc<RecapSnapshot>>>,
}

impl RecapRepository {
    /// Starts the worker and builds the Recap for every period.
    pub fn new(store: Store, library: LibrarySource) -> Self {
        Self::with_clock(store, library, Arc::new(now_millis))
    }

    /// The same repository with an injected clock, for tests.
    pub fn with_clock(store: Store, library: LibrarySource, clock: Clock) -> Self {
        let snapshot = Arc::new(RwLock::new(Arc::new(RecapSnapshot::default())));
        let (commands, receiver) = unbounded();
        let changes = store.subscribe();
        let tick = crossbeam_channel::tick(std::time::Duration::from_secs(1));
        let mut worker = Worker {
            store,
            library,
            clock,
            snapshot: Arc::clone(&snapshot),
        };
        if let Err(error) = std::thread::Builder::new()
            .name("attic-recap".to_owned())
            .spawn(move || worker.run(receiver, changes, tick))
        {
            log::error!("couldn't start the recap worker: {error}");
        }
        let service = Self { commands, snapshot };
        // Build the first four periods before a screen can read the snapshot.
        service.refresh();
        service
    }

    /// All four periods, cheap to copy each frame.
    pub fn snapshot(&self) -> Arc<RecapSnapshot> {
        self.snapshot.read().clone()
    }

    /// One period's Recap, named the way the UI's period switch names it.
    pub fn recap(&self, period: RecapPeriod) -> Recap {
        self.snapshot()
            .recaps
            .iter()
            .find(|(saved, _)| *saved == period)
            .map(|(_, recap)| recap.clone())
            .unwrap_or_else(empty_recap)
    }

    /// The label shown for a period, from the shared strings.
    pub fn label(period: RecapPeriod) -> &'static str {
        match period {
            RecapPeriod::Week => strings::RECAP_PERIOD_WEEK,
            RecapPeriod::Month => strings::RECAP_PERIOD_MONTH,
            RecapPeriod::Year => strings::RECAP_PERIOD_YEAR,
            RecapPeriod::AllTime => strings::RECAP_PERIOD_ALL_TIME,
        }
    }

    /// Re-reads the log after a rescan or an explicit request.
    pub fn refresh(&self) {
        let (reply, receiver) = bounded(1);
        if self.commands.send(Command::Refresh(reply)).is_ok() {
            let _ = receiver.recv();
        }
    }

    /// Call after a library rescan so listens to removed songs drop out.
    pub fn library_changed(&self) {
        let _ = self.commands.send(Command::LibraryChanged);
    }
}

impl Drop for RecapRepository {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use attic_core::models::{Album, Artist, FolderPlaylist, Track};
    use attic_core::records::{ListeningEvent, SongLanguage};

    use super::super::home::local_midnight_ms;
    use super::*;

    fn track(key: &str, folder: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 0,
            title: key.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: vec!["artist".to_owned()],
            album: None,
            album_key: None,
            folder: Some(folder.to_owned()),
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from(key),
        }
    }

    fn listen(store: &Store, key: &str, at: i64) {
        store
            .insert_event(&ListeningEvent {
                id: 0,
                track_key: key.to_owned(),
                started_at: at,
                listened_ms: 90_000,
                duration_ms: 180_000,
                outcome: "finished".to_owned(),
                context_name: Some("Radio · Test".to_owned()),
                radio_cross: false,
            })
            .unwrap();
    }

    #[test]
    fn recap_counts_the_listens_in_each_period() {
        let now = local_midnight_ms(now_millis()) + 12 * 3_600_000;
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let lib = Arc::new(Library::new(
            vec![
                track("one", "English"),
                track("two", "Tamil"),
                track("old", "English"),
            ],
            Vec::<Album>::new(),
            vec![Artist {
                key: "artist".to_owned(),
                name: "Artist".to_owned(),
                tracks: Vec::new(),
                albums: Vec::new(),
            }],
            Vec::<FolderPlaylist>::new(),
        ));
        listen(&store, "one", now - 3_600_000);
        listen(&store, "two", now - 2 * 3_600_000);
        listen(&store, "old", now - 120 * DAY_MS);
        store
            .save_language(&SongLanguage {
                track_key: "two".to_owned(),
                language: "ta".to_owned(),
                source: "manual".to_owned(),
            })
            .unwrap();

        let repo = RecapRepository::new(store, Arc::new(move || Arc::clone(&lib)));
        let week = repo.recap(RecapPeriod::Week);
        assert_eq!(2, week.plays);
        assert_eq!(2, week.song_count);
        assert_eq!(180_000, week.listened_ms);
        assert_eq!(1.0, week.radio_share);
        assert!(week.languages.iter().any(|share| share.language == "ta"));
        let all_time = repo.recap(RecapPeriod::AllTime);
        assert_eq!(3, all_time.plays);
        assert_eq!(3, repo.snapshot().listen_count);
    }

    #[test]
    fn hours_and_period_starts_follow_the_system_zone() {
        let now = local_midnight_ms(now_millis()) + 12 * 3_600_000;
        let start = Worker::start_of(RecapPeriod::Week, now);
        assert!(start <= now);
        assert_eq!(0, (epoch_day_at(start) + 3).rem_euclid(7));
        let listens = [ListenRow {
            track_key: "one".to_owned(),
            started_at: now,
            listened_ms: 60_000,
            outcome: "finished".to_owned(),
            context_name: None,
        }];
        let shifted = Worker::wall_clock(&listens);
        assert_eq!(now + local_offset_ms(now), shifted[0].0.started_at);
        assert_eq!(now, Worker::instant(shifted[0].0.started_at));
    }
}
