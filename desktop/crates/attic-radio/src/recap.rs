//! Port of wrapped/Recap.kt. Builds the Recap from a listening log and the library.

use std::collections::HashMap;
use std::ops::Range;

use attic_core::language_labels;
use attic_core::records::{ListenRow, ListeningEvent};
use attic_core::strings;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::{Deserialize, Serialize};

use attic_core::models::Library;

/// One logged listen, as the recap reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listen {
    pub track_key: String,
    pub started_at: i64,
    pub listened_ms: i64,
    pub outcome: String,
    pub context_name: Option<String>,
}

/// What the recap needs to know about a song. `language` is a code from LanguageLabels, or None.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SongInfo {
    pub artist_keys: Vec<String>,
    pub language: Option<String>,
}

/// A listen row the recap can read. Both log row types implement it, so callers pass either.
pub trait ListenInput {
    fn track_key(&self) -> &str;
    fn started_at(&self) -> i64;
    fn listened_ms(&self) -> i64;
    fn outcome(&self) -> &str;
    fn context_name(&self) -> Option<&str>;
}

impl ListenInput for ListenRow {
    fn track_key(&self) -> &str {
        &self.track_key
    }
    fn started_at(&self) -> i64 {
        self.started_at
    }
    fn listened_ms(&self) -> i64 {
        self.listened_ms
    }
    fn outcome(&self) -> &str {
        &self.outcome
    }
    fn context_name(&self) -> Option<&str> {
        self.context_name.as_deref()
    }
}

impl ListenInput for ListeningEvent {
    fn track_key(&self) -> &str {
        &self.track_key
    }
    fn started_at(&self) -> i64 {
        self.started_at
    }
    fn listened_ms(&self) -> i64 {
        self.listened_ms
    }
    fn outcome(&self) -> &str {
        &self.outcome
    }
    fn context_name(&self) -> Option<&str> {
        self.context_name.as_deref()
    }
}

impl<L: ListenInput + ?Sized> ListenInput for &L {
    fn track_key(&self) -> &str {
        (**self).track_key()
    }
    fn started_at(&self) -> i64 {
        (**self).started_at()
    }
    fn listened_ms(&self) -> i64 {
        (**self).listened_ms()
    }
    fn outcome(&self) -> &str {
        (**self).outcome()
    }
    fn context_name(&self) -> Option<&str> {
        (**self).context_name()
    }
}

/// The four periods the Recap covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecapPeriod {
    Week,
    Month,
    Year,
    AllTime,
}

impl RecapPeriod {
    /// The label shown for the period.
    pub fn label(self) -> &'static str {
        match self {
            Self::Week => strings::RECAP_PERIOD_WEEK,
            Self::Month => strings::RECAP_PERIOD_MONTH,
            Self::Year => strings::RECAP_PERIOD_YEAR,
            Self::AllTime => strings::RECAP_PERIOD_ALL_TIME,
        }
    }

    /// Start inclusive, end exclusive, in epoch milliseconds. All time starts at zero.
    ///
    /// The start is local midnight in `zone`, so a day with a daylight-saving change still has
    /// one start, even when it lasts 23 or 25 hours.
    pub fn range(self, now: i64, zone: &TimeZone) -> Range<i64> {
        let today = local_date(now, zone);
        let start = match self {
            Self::Week => today
                .checked_sub(Span::new().days(i64::from(today.weekday().to_monday_zero_offset())))
                .unwrap_or(today),
            Self::Month => today.first_of_month(),
            Self::Year => today.first_of_year(),
            Self::AllTime => return 0..i64::MAX,
        };
        let midnight = start.at(0, 0, 0, 0);
        let start_ms = zone
            .to_zoned_datetime(midnight)
            .or_else(|_| midnight.to_zoned_datetime(TimeZone::UTC))
            .map(|zoned| zoned.timestamp().as_millisecond())
            .unwrap_or(0);
        start_ms..i64::MAX
    }
}

/// A song ranked by plays, then by time listened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankedSong {
    pub key: String,
    pub plays: i32,
    pub listened_ms: i64,
}

/// An artist ranked by time listened, then by plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankedArtist {
    pub key: String,
    pub plays: i32,
    pub listened_ms: i64,
}

/// A language's share of the listening time with a known language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageShare {
    pub language: String,
    pub listened_ms: i64,
    pub share: f32,
}

/// A calendar day and the time listened on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayTotal {
    pub date: Date,
    pub listened_ms: i64,
}

/// A song played at least three times in one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepeatDay {
    pub key: String,
    pub date: Date,
    pub plays: i32,
}

/// Everything the Recap screen computes from a listening log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recap {
    pub listened_ms: i64,
    pub plays: i32,
    pub song_count: usize,
    pub artist_count: usize,
    pub top_songs: Vec<RankedSong>,
    pub top_artists: Vec<RankedArtist>,
    pub languages: Vec<LanguageShare>,
    /// Listening time by the hour it started in, midnight first.
    pub hours: [i64; 24],
    pub days_listened: usize,
    pub longest_streak: i32,
    pub biggest_day: Option<DayTotal>,
    pub on_repeat: Option<RepeatDay>,
    /// Songs whose first play ever falls inside this period.
    pub discoveries: usize,
    /// Share of listening time that radio chose.
    pub radio_share: f32,
    pub first_listen: Option<Listen>,
    /// When the listening log begins, which is as far back as any recap can see.
    pub logged_since: Option<i64>,
}

impl Recap {
    pub fn minutes(&self) -> i64 {
        self.listened_ms / 60_000
    }

    pub fn is_empty(&self) -> bool {
        self.plays == 0
    }

    pub fn listener_type(&self) -> ListenerType {
        ListenerType::from(&self.hours)
    }
}

/// When in the day someone mostly listens, from the three-hour stretch with the most listening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListenerType {
    NightOwl,
    EarlyRiser,
    Daytime,
    Evening,
}

impl ListenerType {
    /// The short name of this listener type.
    pub fn title(self) -> &'static str {
        match self {
            Self::NightOwl => strings::LISTENER_NIGHT_OWL,
            Self::EarlyRiser => strings::LISTENER_EARLY_RISER,
            Self::Daytime => strings::LISTENER_DAYTIME,
            Self::Evening => strings::LISTENER_EVENING,
        }
    }

    /// The line describing this listener type.
    pub fn line(self) -> &'static str {
        match self {
            Self::NightOwl => strings::LISTENER_NIGHT_OWL_LINE,
            Self::EarlyRiser => strings::LISTENER_EARLY_RISER_LINE,
            Self::Daytime => strings::LISTENER_DAYTIME_LINE,
            Self::Evening => strings::LISTENER_EVENING_LINE,
        }
    }

    /// Finds the three-hour stretch with the most listening and names the time of day it starts.
    pub fn from(hours: &[i64]) -> Self {
        let hour_at = |i: usize| hours.get(i).copied().unwrap_or(0);
        let mut peak = 0usize;
        let mut best = i64::MIN;
        for h in 0..24 {
            let total = hour_at(h)
                .saturating_add(hour_at((h + 1) % 24))
                .saturating_add(hour_at((h + 2) % 24));
            if total > best {
                best = total;
                peak = h;
            }
        }
        match (peak + 1) % 24 {
            5..=9 => Self::EarlyRiser,
            10..=16 => Self::Daytime,
            17..=21 => Self::Evening,
            _ => Self::NightOwl,
        }
    }
}

/// The local date and clock hour of an epoch-millisecond instant.
///
/// Instants outside jiff's range are clamped to its limits, so a corrupt log cannot panic.
fn local_parts(millis: i64, zone: &TimeZone) -> (Date, usize) {
    let timestamp = Timestamp::from_millisecond(millis).unwrap_or(if millis < 0 {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    });
    let zoned = timestamp.to_zoned_datetime(zone.clone());
    (zoned.date(), zoned.hour() as usize)
}

fn local_date(millis: i64, zone: &TimeZone) -> Date {
    local_parts(millis, zone).0
}

/// A listen this long or longer counts as a play, the threshold streaming services use.
pub const PLAY_MS: i64 = 30_000;
const FINISHED: &str = "finished";
const RADIO_PREFIX: &str = "Radio · ";
const TOP: usize = 10;
const REPEAT_MIN: i32 = 3;

fn is_play<L: ListenInput + ?Sized>(listen: &L) -> bool {
    listen.listened_ms() >= PLAY_MS || listen.outcome() == FINISHED
}

fn as_listen<L: ListenInput + ?Sized>(listen: &L) -> Listen {
    Listen {
        track_key: listen.track_key().to_owned(),
        started_at: listen.started_at(),
        listened_ms: listen.listened_ms(),
        outcome: listen.outcome().to_owned(),
        context_name: listen.context_name().map(str::to_owned),
    }
}

/// Builds the Recap from the whole log, a period range and the songs in the library.
///
/// `all` is the whole log, so discoveries can tell first plays from returning ones. Days and
/// hours are taken from `zone`, as on Android.
pub fn build<L: ListenInput>(
    all: &[L],
    range: Range<i64>,
    songs: &HashMap<String, SongInfo>,
    zone: &TimeZone,
) -> Recap {
    let mut in_range: Vec<&L> = all
        .iter()
        .filter(|l| range.contains(&l.started_at()) && l.listened_ms() > 0)
        .collect();
    in_range.sort_by_key(|l| l.started_at());
    let played: Vec<&L> = in_range.iter().copied().filter(|l| is_play(*l)).collect();
    let listened_ms = in_range
        .iter()
        .fold(0i64, |sum, l| sum.saturating_add(l.listened_ms()));

    // Keep first-seen order so equal-ranked entries keep the order of the log, as Kotlin's
    // stable sort does.
    let mut song_stats: HashMap<String, RankedSong> = HashMap::new();
    let mut song_order: Vec<String> = Vec::new();
    for listen in &played {
        let key = listen.track_key();
        let entry = song_stats.entry(key.to_owned()).or_insert_with(|| {
            song_order.push(key.to_owned());
            RankedSong {
                key: key.to_owned(),
                plays: 0,
                listened_ms: 0,
            }
        });
        entry.plays = entry.plays.saturating_add(1);
        entry.listened_ms = entry.listened_ms.saturating_add(listen.listened_ms());
    }
    let mut top_songs: Vec<RankedSong> = song_order
        .iter()
        .map(|key| song_stats[key].clone())
        .collect();
    top_songs.sort_by(|a, b| {
        b.plays
            .cmp(&a.plays)
            .then_with(|| b.listened_ms.cmp(&a.listened_ms))
    });

    let mut artist_time: HashMap<String, i64> = HashMap::new();
    let mut artist_plays: HashMap<String, i32> = HashMap::new();
    let mut artist_order: Vec<String> = Vec::new();
    for listen in &in_range {
        let keys = songs
            .get(listen.track_key())
            .map(|song| song.artist_keys.as_slice())
            .unwrap_or_default();
        for key in keys {
            if !artist_time.contains_key(key) {
                artist_order.push(key.clone());
            }
            let time = artist_time.entry(key.clone()).or_insert(0);
            *time = time.saturating_add(listen.listened_ms());
            if is_play(*listen) {
                let plays = artist_plays.entry(key.clone()).or_insert(0);
                *plays = plays.saturating_add(1);
            }
        }
    }
    let mut top_artists: Vec<RankedArtist> = artist_order
        .iter()
        .filter_map(|key| {
            let plays = *artist_plays.get(key).unwrap_or(&0);
            if plays <= 0 {
                return None;
            }
            Some(RankedArtist {
                key: key.clone(),
                plays,
                listened_ms: artist_time[key],
            })
        })
        .collect();
    top_artists.sort_by(|a, b| {
        b.listened_ms
            .cmp(&a.listened_ms)
            .then_with(|| b.plays.cmp(&a.plays))
    });

    let mut language_time: HashMap<String, i64> = HashMap::new();
    let mut language_order: Vec<String> = Vec::new();
    for listen in &in_range {
        if let Some(language) = songs
            .get(listen.track_key())
            .and_then(|song| song.language.as_deref())
        {
            if !language_time.contains_key(language) {
                language_order.push(language.to_owned());
            }
            let time = language_time.entry(language.to_owned()).or_insert(0);
            *time = time.saturating_add(listen.listened_ms());
        }
    }
    let known_ms: i64 = language_time
        .values()
        .fold(0, |sum, ms| sum.saturating_add(*ms));
    let mut languages: Vec<LanguageShare> = language_order
        .iter()
        .map(|language| {
            let listened_ms = language_time[language];
            LanguageShare {
                language: language.clone(),
                listened_ms,
                share: if known_ms == 0 {
                    0.0
                } else {
                    listened_ms as f32 / known_ms as f32
                },
            }
        })
        .collect();
    languages.sort_by_key(|l| std::cmp::Reverse(l.listened_ms));

    let mut hours = [0i64; 24];
    let mut by_day: HashMap<Date, i64> = HashMap::new();
    let mut day_order: Vec<Date> = Vec::new();
    for listen in &in_range {
        let (date, hour) = local_parts(listen.started_at(), zone);
        hours[hour] = hours[hour].saturating_add(listen.listened_ms());
        if !by_day.contains_key(&date) {
            day_order.push(date);
        }
        let time = by_day.entry(date).or_insert(0);
        *time = time.saturating_add(listen.listened_ms());
    }
    let mut days: Vec<Date> = by_day.keys().copied().collect();
    days.sort_unstable();
    let biggest_day = day_order
        .iter()
        .filter_map(|date| by_day.get(date).map(|ms| (*date, *ms)))
        .fold(None, |best, (date, ms)| match best {
            Some((_, best_ms)) if best_ms >= ms => best,
            _ => Some((date, ms)),
        })
        .map(|(date, listened_ms)| DayTotal { date, listened_ms });

    let mut repeat_counts: HashMap<(String, Date), i32> = HashMap::new();
    let mut repeat_order: Vec<(String, Date)> = Vec::new();
    for listen in &played {
        let key = (
            listen.track_key().to_owned(),
            local_date(listen.started_at(), zone),
        );
        if !repeat_counts.contains_key(&key) {
            repeat_order.push(key.clone());
        }
        let count = repeat_counts.entry(key).or_insert(0);
        *count = count.saturating_add(1);
    }
    let mut on_repeat: Option<RepeatDay> = None;
    for (key, date) in repeat_order {
        let plays = repeat_counts[&(key.clone(), date)];
        if plays < REPEAT_MIN {
            continue;
        }
        let candidate = RepeatDay { key, date, plays };
        let better = match &on_repeat {
            Some(best) => {
                candidate.plays > best.plays
                    || (candidate.plays == best.plays && candidate.date > best.date)
            }
            None => true,
        };
        if better {
            on_repeat = Some(candidate);
        }
    }

    let mut first_plays: HashMap<String, i64> = HashMap::new();
    for listen in all {
        if !is_play(listen) {
            continue;
        }
        let seen = first_plays.get(listen.track_key()).copied();
        if seen.is_none_or(|seen| listen.started_at() < seen) {
            first_plays.insert(listen.track_key().to_owned(), listen.started_at());
        }
    }
    let discoveries = first_plays
        .values()
        .filter(|started_at| range.contains(*started_at))
        .count();

    let radio_ms = in_range
        .iter()
        .filter(|l| {
            l.context_name()
                .is_some_and(|name| name.starts_with(RADIO_PREFIX))
        })
        .fold(0i64, |sum, l| sum.saturating_add(l.listened_ms()));

    Recap {
        listened_ms,
        plays: played.len() as i32,
        song_count: top_songs.len(),
        artist_count: top_artists.len(),
        top_songs: {
            top_songs.truncate(TOP);
            top_songs
        },
        top_artists: {
            top_artists.truncate(TOP);
            top_artists
        },
        languages,
        hours,
        days_listened: days.len(),
        longest_streak: longest_streak(&days),
        biggest_day,
        on_repeat,
        discoveries,
        radio_share: if listened_ms == 0 {
            0.0
        } else {
            radio_ms as f32 / listened_ms as f32
        },
        first_listen: played.first().map(|l| as_listen(*l)),
        logged_since: all.iter().map(|l| l.started_at()).min(),
    }
}

/// Builds the Recap for one period in the system time zone.
///
/// `resolved` holds language codes resolved outside the library, such as a song's saved
/// correction. They win over the folder and album guess, as they do on Android.
pub fn recap<L: ListenInput>(
    period: RecapPeriod,
    all: &[L],
    library: &Library,
    resolved: &HashMap<String, String>,
    now: i64,
) -> Recap {
    recap_in(period, all, library, resolved, now, &TimeZone::system())
}

/// Builds the Recap for one period in `zone`.
///
/// This is the repository half of the port: it filters out listens to songs no longer in the
/// library, works out each song's language and passes the period's range to `build`.
pub fn recap_in<L: ListenInput>(
    period: RecapPeriod,
    all: &[L],
    library: &Library,
    resolved: &HashMap<String, String>,
    now: i64,
    zone: &TimeZone,
) -> Recap {
    let songs: HashMap<String, SongInfo> = library
        .tracks
        .iter()
        .map(|track| {
            (
                track.key.clone(),
                SongInfo {
                    artist_keys: track
                        .artist_keys
                        .iter()
                        .filter(|key| library.artist_by_key.contains_key(*key))
                        .cloned()
                        .collect(),
                    language: language_labels::resolve(
                        track.folder.as_deref(),
                        track.album.as_deref(),
                        resolved.get(&track.key).map(String::as_str),
                        None,
                        false,
                    ),
                },
            )
        })
        .collect();
    let known: Vec<&L> = all
        .iter()
        .filter(|l| library.track_by_key.contains_key(l.track_key()))
        .collect();
    build(&known, period.range(now, zone), &songs, zone)
}

/// The most days in a row with any listening. `days` must be sorted.
pub fn longest_streak(days: &[Date]) -> i32 {
    let mut best = 0;
    let mut run = 0;
    let mut previous: Option<Date> = None;
    for &day in days {
        run = if previous.is_some_and(|prev| prev.tomorrow().is_ok_and(|next| next == day)) {
            run + 1
        } else {
            1
        };
        if run > best {
            best = run;
        }
        previous = Some(day);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use attic_core::models::Track;
    use jiff::civil::date;

    fn at_month(day: i8, hour: i8, month: i8) -> i64 {
        date(2026, month, day)
            .at(hour, 0, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    fn at(day: i8, hour: i8) -> i64 {
        at_month(day, hour, 11)
    }

    fn local_time(zone: &TimeZone, year: i16, month: i8, day: i8, hour: i8, minute: i8) -> i64 {
        zone.to_zoned_datetime(date(year, month, day).at(hour, minute, 0, 0))
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    fn track(key: &str, folder: Option<&str>) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 0,
            title: key.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: vec!["ed".to_owned()],
            album: None,
            album_key: None,
            folder: folder.map(str::to_owned),
            track_number: None,
            duration_ms: 200_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: std::path::PathBuf::new(),
        }
    }

    fn listen_with(
        key: &str,
        started_at: i64,
        ms: i64,
        outcome: &str,
        context: Option<&str>,
    ) -> ListenRow {
        ListenRow {
            track_key: key.to_owned(),
            started_at,
            listened_ms: ms,
            outcome: outcome.to_owned(),
            context_name: context.map(str::to_owned),
        }
    }

    fn listen(key: &str, started_at: i64) -> ListenRow {
        listen_with(key, started_at, 200_000, "finished", Some("English"))
    }

    fn songs() -> HashMap<String, SongInfo> {
        HashMap::from([
            (
                "a".to_owned(),
                SongInfo {
                    artist_keys: vec!["ed".to_owned()],
                    language: Some("en".to_owned()),
                },
            ),
            (
                "b".to_owned(),
                SongInfo {
                    artist_keys: vec!["ed".to_owned(), "steerner".to_owned()],
                    language: Some("en".to_owned()),
                },
            ),
            (
                "c".to_owned(),
                SongInfo {
                    artist_keys: vec!["anirudh".to_owned()],
                    language: Some("ta".to_owned()),
                },
            ),
            (
                "d".to_owned(),
                SongInfo {
                    artist_keys: vec![],
                    language: None,
                },
            ),
        ])
    }

    fn build_log(log: &[ListenRow], range: Range<i64>) -> Recap {
        build(log, range, &songs(), &TimeZone::UTC)
    }

    fn all() -> Range<i64> {
        RecapPeriod::AllTime.range(0, &TimeZone::UTC)
    }

    #[test]
    fn ranks_songs_by_plays_then_time() {
        let log = vec![
            listen("a", at(1, 10)),
            listen("a", at(1, 11)),
            listen_with("b", at(1, 12), 400_000, "finished", Some("English")),
            listen_with("c", at(1, 13), 500_000, "finished", Some("English")),
            listen_with("c", at(1, 14), 500_000, "finished", Some("English")),
        ];
        let recap = build_log(&log, all());
        assert_eq!(
            vec!["c", "a", "b"],
            recap
                .top_songs
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(5, recap.plays);
        assert_eq!(3, recap.song_count);
    }

    #[test]
    fn short_skips_add_time_but_not_plays() {
        let log = vec![
            listen("a", at(1, 10)),
            listen_with("b", at(1, 11), 5_000, "skipped", Some("English")),
        ];
        let recap = build_log(&log, all());
        assert_eq!(1, recap.plays);
        assert_eq!(205_000, recap.listened_ms);
        assert_eq!(
            vec!["a"],
            recap
                .top_songs
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn credits_every_artist_on_a_song() {
        let log = vec![listen("b", at(1, 10)), listen("a", at(1, 11))];
        let recap = build_log(&log, all());
        assert_eq!("ed", recap.top_artists[0].key);
        assert_eq!(2, recap.top_artists[0].plays);
        assert!(recap.top_artists.iter().any(|a| a.key == "steerner"));
    }

    #[test]
    fn language_shares_leave_out_unknown_songs() {
        let log = vec![
            listen_with("a", at(1, 10), 300_000, "finished", Some("English")),
            listen_with("c", at(1, 11), 100_000, "finished", Some("English")),
            listen_with("d", at(1, 12), 900_000, "finished", Some("English")),
        ];
        let recap = build_log(&log, all());
        assert_eq!(
            vec!["en", "ta"],
            recap
                .languages
                .iter()
                .map(|l| l.language.as_str())
                .collect::<Vec<_>>()
        );
        assert!((recap.languages[0].share - 0.75).abs() < 0.001);
    }

    #[test]
    fn period_only_counts_listens_inside() {
        let log = vec![listen("a", at_month(20, 10, 10)), listen("b", at(3, 10))];
        let range = RecapPeriod::Month.range(at(5, 9), &TimeZone::UTC);
        let recap = build_log(&log, range);
        assert_eq!(
            vec!["b"],
            recap
                .top_songs
                .iter()
                .map(|s| s.key.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn week_starts_on_monday() {
        // 11 November 2026 is a Wednesday.
        let range = RecapPeriod::Week.range(at(11, 15), &TimeZone::UTC);
        assert_eq!(at(9, 0), range.start);
    }

    #[test]
    fn discoveries_are_first_plays_in_the_period() {
        let log = vec![
            listen("a", at_month(20, 10, 10)),
            listen("a", at(2, 10)),
            listen("b", at(3, 10)),
            listen("c", at(4, 10)),
        ];
        let range = RecapPeriod::Month.range(at(5, 9), &TimeZone::UTC);
        assert_eq!(2, build_log(&log, range).discoveries);
    }

    #[test]
    fn streak_counts_consecutive_days() {
        let days: Vec<Date> = [1, 2, 3, 5, 6].map(|day| date(2026, 11, day)).to_vec();
        assert_eq!(3, longest_streak(&days));
    }

    #[test]
    fn on_repeat_needs_three_plays_in_a_day() {
        let twice = vec![listen("a", at(1, 10)), listen("a", at(1, 11))];
        assert!(build_log(&twice, all()).on_repeat.is_none());
        let mut thrice = twice.clone();
        thrice.push(listen("a", at(1, 12)));
        assert_eq!(3, build_log(&thrice, all()).on_repeat.unwrap().plays);
    }

    #[test]
    fn radio_share_counts_radio_contexts() {
        let log = vec![
            listen_with(
                "a",
                at(1, 10),
                200_000,
                "finished",
                Some("Radio · Celestial"),
            ),
            listen("b", at(1, 11)),
        ];
        assert!((build_log(&log, all()).radio_share - 0.5).abs() < 0.001);
    }

    #[test]
    fn late_night_listening_is_a_night_owl() {
        let log = vec![
            listen("a", at(1, 23)),
            listen("b", at(2, 0)),
            listen("c", at(2, 1)),
            listen_with("a", at(2, 14), 40_000, "finished", Some("English")),
        ];
        assert_eq!(
            ListenerType::NightOwl,
            build_log(&log, all()).listener_type()
        );
    }

    #[test]
    fn an_empty_log_has_no_stats() {
        let recap = build_log(&[], all());
        assert!(recap.is_empty());
        assert_eq!(0, recap.minutes());
        assert_eq!(0, recap.listened_ms);
        assert!(recap.biggest_day.is_none());
        assert!(recap.on_repeat.is_none());
        assert!(recap.first_listen.is_none());
        assert_eq!(None, recap.logged_since);
        assert_eq!(0.0, recap.radio_share);
    }

    #[test]
    fn accepts_listening_events() {
        let events = vec![ListeningEvent {
            id: 1,
            track_key: "a".to_owned(),
            started_at: at(1, 10),
            listened_ms: 200_000,
            duration_ms: 200_000,
            outcome: "finished".to_owned(),
            context_name: None,
            radio_cross: false,
        }];
        let recap = build(&events, all(), &songs(), &TimeZone::UTC);
        assert_eq!(1, recap.plays);
        assert_eq!("a", recap.first_listen.unwrap().track_key);
    }

    #[test]
    fn builds_from_the_library_and_current_time() {
        let library = Library::new(
            vec![track("a", Some("English"))],
            vec![],
            vec![attic_core::models::Artist {
                key: "ed".to_owned(),
                name: "Ed".to_owned(),
                tracks: vec![],
                albums: vec![],
            }],
            vec![],
        );
        let log = vec![
            listen("a", at(1, 10)),
            listen_with("gone", at(1, 12), 200_000, "finished", Some("English")),
        ];
        let recap = recap_in(
            RecapPeriod::AllTime,
            &log,
            &library,
            &HashMap::new(),
            at(2, 0),
            &TimeZone::UTC,
        );
        assert_eq!(1, recap.plays);
        assert_eq!(1, recap.artist_count);
        assert_eq!("en", recap.languages[0].language);
    }

    #[test]
    fn a_resolved_language_beats_the_folder_guess() {
        let library = Library::new(
            vec![track("a", Some("English"))],
            vec![],
            vec![attic_core::models::Artist {
                key: "ed".to_owned(),
                name: "Ed".to_owned(),
                tracks: vec![],
                albums: vec![],
            }],
            vec![],
        );
        let resolved = HashMap::from([("a".to_owned(), "hi".to_owned())]);
        let log = vec![listen("a", at(1, 10))];
        let recap = recap_in(
            RecapPeriod::AllTime,
            &log,
            &library,
            &resolved,
            at(2, 0),
            &TimeZone::UTC,
        );
        assert_eq!("hi", recap.languages[0].language);
    }

    #[test]
    fn a_listen_at_0030_counts_on_the_local_day() {
        let zone = TimeZone::get("Asia/Kolkata").unwrap();
        let started_at = local_time(&zone, 2026, 11, 2, 0, 30);
        // Half past midnight in Kolkata is 19:00 UTC on the day before.
        assert_eq!(local_time(&TimeZone::UTC, 2026, 11, 1, 19, 0), started_at);
        let range = RecapPeriod::AllTime.range(started_at + 3_600_000, &zone);
        let recap = build(&[listen("a", started_at)], range, &songs(), &zone);
        assert_eq!(200_000, recap.hours[0]);
        assert_eq!(date(2026, 11, 2), recap.biggest_day.unwrap().date);
        assert_eq!(1, recap.days_listened);
    }

    #[test]
    fn a_spring_forward_day_is_one_day_for_streaks() {
        let zone = TimeZone::get("America/New_York").unwrap();
        // 8 March 2026 is the spring-forward day, so noon to noon is only 23 hours.
        let before = local_time(&zone, 2026, 3, 7, 12, 0);
        let spring_forward = local_time(&zone, 2026, 3, 8, 12, 0);
        let after = local_time(&zone, 2026, 3, 9, 12, 0);
        assert_eq!(23 * 3_600_000, spring_forward - before);
        let log = vec![
            listen("a", before),
            listen("a", spring_forward),
            listen("a", after),
        ];
        let range = RecapPeriod::AllTime.range(after + 3_600_000, &zone);
        let recap = build(&log, range, &songs(), &zone);
        assert_eq!(3, recap.days_listened);
        assert_eq!(3, recap.longest_streak);
        assert_eq!(600_000, recap.hours[12]);
    }

    #[test]
    fn period_labels_and_listener_words_come_from_strings() {
        assert_eq!("This week", RecapPeriod::Week.label());
        assert_eq!("Night owl", ListenerType::NightOwl.title());
        assert_eq!(
            "Most of your listening happens after dark.",
            ListenerType::NightOwl.line()
        );
    }

    #[test]
    fn extreme_timestamps_do_not_panic() {
        let log = vec![
            listen_with("a", i64::MIN, 200_000, "finished", None),
            listen_with("b", i64::MAX - 1, i64::MAX, "finished", None),
        ];
        let recap = build_log(&log, i64::MIN..i64::MAX);
        assert_eq!(2, recap.plays);
        assert_eq!(i64::MAX, recap.listened_ms);
    }
}
