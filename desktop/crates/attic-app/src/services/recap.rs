//! Port of wrapped/WrappedRepository.kt. Reads the listening log and resolves each song's language
//! from the library and saved corrections, then asks `attic_radio::recap` for every period Home
//! offers. The work runs on one worker thread; screens copy a snapshot.

use std::collections::HashMap;
use std::sync::Arc;

use attic_core::models::Library;
use attic_core::{language_labels, strings};
use attic_radio::recap::{self, Recap, RecapPeriod};
use attic_store::{Change, Store};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use parking_lot::RwLock;

use super::home::{Clock, epoch_day_of, now_millis};
use super::radio::LibrarySource;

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
    zone: TimeZone,
    snapshot: Arc<RwLock<Arc<RecapSnapshot>>>,
}

impl Worker {
    fn publish(&self, snapshot: RecapSnapshot) {
        *self.snapshot.write() = Arc::new(snapshot);
    }

    /// The calendar day containing an instant in the Recap's zone. Outside jiff's range the UTC
    /// day is close enough for the once-a-second day-change check.
    fn day(millis: i64, zone: &TimeZone) -> i64 {
        Timestamp::from_millisecond(millis)
            .map(|stamp| {
                let date = stamp.to_zoned_datetime(zone.clone()).date();
                epoch_day_of(date.year() as i32, date.month() as u8, date.day() as u8)
            })
            .unwrap_or_else(|_| millis.div_euclid(86_400_000))
    }

    /// Stored corrections and lyrics win over the folder and album guesses in the crate. The crate
    /// takes these resolved codes and builds one song profile per library track.
    fn resolved_languages(&self, library: &Library) -> HashMap<String, String> {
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
        library
            .tracks
            .iter()
            .filter_map(|track| {
                let text = lyrics.get(&track.key);
                language_labels::resolve(
                    track.folder.as_deref(),
                    track.album.as_deref(),
                    stored.get(&track.key).map(String::as_str),
                    text.and_then(|row| row.plain.as_deref().or(row.synced.as_deref())),
                    text.is_some_and(|row| row.instrumental),
                )
                .map(|language| (track.key.clone(), language))
            })
            .collect()
    }

    fn refresh(&mut self) {
        let now_ms = (self.clock)();
        let library = (self.library)();
        let listens = self.store.listens().unwrap_or_default();
        let resolved = self.resolved_languages(&library);
        let recaps = [
            RecapPeriod::Week,
            RecapPeriod::Month,
            RecapPeriod::Year,
            RecapPeriod::AllTime,
        ]
        .into_iter()
        .map(|period| {
            (
                period,
                recap::recap_in(period, &listens, &library, &resolved, now_ms, &self.zone),
            )
        })
        .collect();
        let snapshot = RecapSnapshot {
            recaps,
            listen_count: self.store.listen_count().unwrap_or(0),
            day: Self::day(now_ms, &self.zone),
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
                    if Self::day((self.clock)(), &self.zone) != self.snapshot.read().day {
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
        Self::with_zone(store, library, clock, TimeZone::system())
    }

    /// The same repository in a fixed zone, so local days are deterministic in tests.
    fn with_zone(store: Store, library: LibrarySource, clock: Clock, zone: TimeZone) -> Self {
        let snapshot = Arc::new(RwLock::new(Arc::new(RecapSnapshot::default())));
        let (commands, receiver) = unbounded();
        let changes = store.subscribe();
        let tick = crossbeam_channel::tick(std::time::Duration::from_secs(1));
        let mut worker = Worker {
            store,
            library,
            clock,
            zone,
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
    use jiff::civil::date;

    use super::*;

    const DAY_MS: i64 = 86_400_000;

    fn local_ms(zone: &TimeZone, year: i16, month: i8, day: i8, hour: i8, minute: i8) -> i64 {
        zone.to_zoned_datetime(date(year, month, day).at(hour, minute, 0, 0))
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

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
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        let now = local_ms(&zone, 2026, 11, 26, 12, 0);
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
                language: "hi".to_owned(),
                source: "manual".to_owned(),
            })
            .unwrap();

        let repo = RecapRepository::with_zone(
            store,
            Arc::new(move || Arc::clone(&lib)),
            Arc::new(move || now),
            zone,
        );
        let week = repo.recap(RecapPeriod::Week);
        assert_eq!(2, week.plays);
        assert_eq!(2, week.song_count);
        assert_eq!(180_000, week.listened_ms);
        assert_eq!(1.0, week.radio_share);
        assert!(week.languages.iter().any(|share| share.language == "hi"));
        let all_time = repo.recap(RecapPeriod::AllTime);
        assert_eq!(3, all_time.plays);
        assert_eq!(3, repo.snapshot().listen_count);
    }

    #[test]
    fn each_period_builds_cards_from_seeded_listens() {
        use crate::model::recap::{RecapCard, build_recap_data};

        let zone = TimeZone::UTC;
        let now = local_ms(&zone, 2026, 11, 25, 12, 0);
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let artists: Vec<Artist> = ["a1", "a2", "a3"]
            .iter()
            .map(|key| Artist {
                key: (*key).to_owned(),
                name: (*key).to_owned(),
                tracks: Vec::new(),
                albums: Vec::new(),
            })
            .collect();
        let song = |key: &str, folder: &str, artist: &str| {
            let mut track = track(key, folder);
            track.artist_keys = vec![artist.to_owned()];
            track
        };
        let tracks = vec![
            song("week-one", "English", "a1"),
            song("week-two", "Tamil", "a2"),
            song("week-three", "Hindi", "a3"),
            song("month-one", "English", "a1"),
            song("year-one", "Tamil", "a2"),
            song("old-one", "English", "a3"),
        ];
        let lib = Arc::new(Library::new(
            tracks.clone(),
            Vec::<Album>::new(),
            artists.clone(),
            Vec::<FolderPlaylist>::new(),
        ));
        let library_for_cards = Arc::new(Library::new(
            tracks,
            Vec::<Album>::new(),
            artists.clone(),
            Vec::<FolderPlaylist>::new(),
        ));
        // Three qualifying listens inside the week, plus one in each earlier period. Each key
        // gets its own artist, so Top artists also has enough data. Thirty seconds is Android's
        // minimum play; the outcome is deliberately "skipped".
        for (key, at) in [
            ("week-one", local_ms(&zone, 2026, 11, 23, 9, 0)),
            ("week-two", local_ms(&zone, 2026, 11, 23, 12, 0)),
            ("week-three", local_ms(&zone, 2026, 11, 24, 20, 0)),
            ("month-one", local_ms(&zone, 2026, 11, 5, 10, 0)),
            ("year-one", local_ms(&zone, 2026, 6, 3, 10, 0)),
            ("old-one", local_ms(&zone, 2025, 12, 3, 10, 0)),
        ] {
            store
                .insert_event(&ListeningEvent {
                    id: 0,
                    track_key: key.to_owned(),
                    started_at: at,
                    listened_ms: 30_000,
                    duration_ms: 240_000,
                    outcome: "skipped".to_owned(),
                    context_name: None,
                    radio_cross: false,
                })
                .unwrap();
        }

        let repo = RecapRepository::with_zone(
            store,
            Arc::new(move || Arc::clone(&lib)),
            Arc::new(move || now),
            zone,
        );
        let all_cards = vec![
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
        ];
        for period in [
            RecapPeriod::Week,
            RecapPeriod::Month,
            RecapPeriod::Year,
            RecapPeriod::AllTime,
        ] {
            let recap = repo.recap(period);
            assert!(!recap.is_empty(), "{period:?} has no plays");
            let data = build_recap_data(
                &recap,
                period,
                &library_for_cards,
                jiff::civil::date(2026, 11, 25),
                None,
            );
            assert_eq!(all_cards, RecapCard::available(&data), "{period:?}");
        }
    }

    #[test]
    fn a_new_listen_refreshes_the_snapshot() {
        let zone = TimeZone::UTC;
        let now = local_ms(&zone, 2026, 11, 25, 12, 0);
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let lib = Arc::new(Library::new(
            vec![track("one", "English")],
            Vec::<Album>::new(),
            Vec::<Artist>::new(),
            Vec::<FolderPlaylist>::new(),
        ));
        let repo = RecapRepository::with_zone(
            store.clone(),
            Arc::new(move || Arc::clone(&lib)),
            Arc::new(move || now),
            zone,
        );
        assert_eq!(0, repo.snapshot().listen_count);
        listen(&store, "one", now - 3_600_000);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while repo.snapshot().listen_count == 0 && std::time::Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert_eq!(1, repo.snapshot().listen_count);
        assert_eq!(1, repo.snapshot().recaps[2].1.plays);
    }

    #[test]
    fn hours_and_period_starts_follow_the_zone() {
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        // Half past midnight in Kolkata on 2 November is 19:00 UTC the day before. 2 November
        // 2026 is a Monday, so it is also the start of that week.
        let started_at = local_ms(&zone, 2026, 11, 2, 0, 30);
        assert_eq!(local_ms(&TimeZone::UTC, 2026, 11, 1, 19, 0), started_at);
        let now = started_at + 3_600_000;
        let store = attic_store::open(Path::new(":memory:")).unwrap();
        let lib = Arc::new(Library::new(
            vec![track("one", "English")],
            Vec::<Album>::new(),
            vec![Artist {
                key: "artist".to_owned(),
                name: "Artist".to_owned(),
                tracks: Vec::new(),
                albums: Vec::new(),
            }],
            Vec::<FolderPlaylist>::new(),
        ));
        listen(&store, "one", started_at);

        let repo = RecapRepository::with_zone(
            store,
            Arc::new(move || Arc::clone(&lib)),
            Arc::new(move || now),
            zone.clone(),
        );
        let week = repo.recap(RecapPeriod::Week);
        assert_eq!(1, week.plays);
        assert_eq!(90_000, week.hours[0]);
        assert_eq!(
            Some(date(2026, 11, 2)),
            week.biggest_day.map(|day| day.date)
        );
        assert_eq!(
            local_ms(&zone, 2026, 11, 2, 0, 0),
            RecapPeriod::Week.range(now, &zone).start
        );
    }
}
