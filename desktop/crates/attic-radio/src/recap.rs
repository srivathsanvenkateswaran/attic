//! Port of wrapped/Recap.kt. Builds the Recap from a listening log and the library.

use std::collections::HashMap;
use std::ops::Range;

use attic_core::records::{ListenRow, ListeningEvent};
use attic_core::strings;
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
    pub fn range(self, now: i64) -> Range<i64> {
        let today = CivilDate::from_millis(now);
        let start = match self {
            Self::Week => today.plus_days(-i64::from(today.weekday())),
            Self::Month => CivilDate {
                year: today.year,
                month: today.month,
                day: 1,
            },
            Self::Year => CivilDate {
                year: today.year,
                month: 1,
                day: 1,
            },
            Self::AllTime => return 0..i64::MAX,
        };
        start.to_millis()..i64::MAX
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
    pub date: CivilDate,
    pub listened_ms: i64,
}

/// A song played at least three times in one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepeatDay {
    pub key: String,
    pub date: CivilDate,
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

/// A day on the calendar, used to group listens and find streaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CivilDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl CivilDate {
    /// Returns None for a month or day that isn't on the calendar.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// The day containing an epoch-millisecond instant.
    pub fn from_millis(millis: i64) -> Self {
        civil_from_days(millis.div_euclid(86_400_000))
    }

    /// The epoch millisecond when this day starts.
    pub fn to_millis(self) -> i64 {
        days_from_civil(self.year, self.month, self.day).saturating_mul(86_400_000)
    }

    /// Adds whole days, crossing month and year boundaries.
    pub fn plus_days(self, days: i64) -> Self {
        civil_from_days(days_from_civil(self.year, self.month, self.day).saturating_add(days))
    }

    /// Monday is 0 and Sunday is 6.
    fn weekday(self) -> u8 {
        let days = days_from_civil(self.year, self.month, self.day);
        (days + 3).rem_euclid(7) as u8
    }
}

fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

// Days relative to 1970-01-01, from Howard Hinnant's civil calendar algorithms.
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

fn civil_from_days(days: i64) -> CivilDate {
    let z = days.saturating_add(719_468);
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(month <= 2);
    CivilDate {
        year: clamp_year(year),
        month: month as u8,
        day: day as u8,
    }
}

fn clamp_year(year: i64) -> i32 {
    i32::try_from(year).unwrap_or(if year > 0 { i32::MAX } else { i32::MIN })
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
/// `all` is the whole log, so discoveries can tell first plays from returning ones.
pub fn build<L: ListenInput>(
    all: &[L],
    range: Range<i64>,
    songs: &HashMap<String, SongInfo>,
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
    let mut by_day: HashMap<CivilDate, i64> = HashMap::new();
    let mut day_order: Vec<CivilDate> = Vec::new();
    for listen in &in_range {
        let started_at = listen.started_at();
        let hour = (started_at.rem_euclid(86_400_000) / 3_600_000) as usize;
        hours[hour] = hours[hour].saturating_add(listen.listened_ms());
        let date = CivilDate::from_millis(started_at);
        if !by_day.contains_key(&date) {
            day_order.push(date);
        }
        let time = by_day.entry(date).or_insert(0);
        *time = time.saturating_add(listen.listened_ms());
    }
    let mut days: Vec<CivilDate> = by_day.keys().copied().collect();
    days.sort_unstable();
    let biggest_day = day_order
        .iter()
        .filter_map(|date| by_day.get(date).map(|ms| (*date, *ms)))
        .fold(None, |best, (date, ms)| match best {
            Some((_, best_ms)) if best_ms >= ms => best,
            _ => Some((date, ms)),
        })
        .map(|(date, listened_ms)| DayTotal { date, listened_ms });

    let mut repeat_counts: HashMap<(String, CivilDate), i32> = HashMap::new();
    let mut repeat_order: Vec<(String, CivilDate)> = Vec::new();
    for listen in &played {
        let key = (
            listen.track_key().to_owned(),
            CivilDate::from_millis(listen.started_at()),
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

/// Builds the Recap for one period from a log and the songs looked up in the library.
///
/// This is the repository half of the port: it filters out listens to songs no longer in the
/// library, then passes the period's range and the library's song info to `build`.
pub fn recap<L: ListenInput>(period: RecapPeriod, all: &[L], library: &Library, now: i64) -> Recap {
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
                    language: guess_language(track.folder.as_deref(), track.album.as_deref()),
                },
            )
        })
        .collect();
    let known: Vec<&L> = all
        .iter()
        .filter(|l| library.track_by_key.contains_key(l.track_key()))
        .collect();
    build(&known, period.range(now), &songs)
}

// The library can only guess from folder and album names. Stored corrections and lyrics come from
// the repository on Android; they aren't part of the library or the listening log.
fn guess_language(folder: Option<&str>, album: Option<&str>) -> Option<String> {
    let by_folder = match folder {
        Some("Tamil") => Some("ta"),
        Some("Hindi") => Some("hi"),
        Some("English") => Some("en"),
        Some("Phonk") => Some("none"),
        _ => None,
    };
    if let Some(code) = by_folder {
        return Some(code.to_owned());
    }
    let album = album?.to_ascii_lowercase();
    for (word, code) in [
        ("tamil", "ta"),
        ("hindi", "hi"),
        ("telugu", "te"),
        ("malayalam", "ml"),
        ("kannada", "kn"),
    ] {
        if album.contains(&format!("({word})")) {
            return Some(code.to_owned());
        }
    }
    None
}

/// The most days in a row with any listening. `days` must be sorted.
pub fn longest_streak(days: &[CivilDate]) -> i32 {
    let mut best = 0;
    let mut run = 0;
    let mut previous: Option<CivilDate> = None;
    for &day in days {
        run = if previous.is_some_and(|prev| prev.plus_days(1) == day) {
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

    fn at_month(day: u8, hour: i64, month: u8) -> i64 {
        CivilDate::new(2026, month, day).unwrap().to_millis() + hour * 3_600_000
    }

    fn at(day: u8, hour: i64) -> i64 {
        at_month(day, hour, 11)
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
        build(log, range, &songs())
    }

    fn all() -> Range<i64> {
        RecapPeriod::AllTime.range(0)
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
        let range = RecapPeriod::Month.range(at(5, 9));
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
        let range = RecapPeriod::Week.range(at(11, 15));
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
        let range = RecapPeriod::Month.range(at(5, 9));
        assert_eq!(2, build_log(&log, range).discoveries);
    }

    #[test]
    fn streak_counts_consecutive_days() {
        let days: Vec<CivilDate> = [1, 2, 3, 5, 6]
            .iter()
            .map(|&day| CivilDate::new(2026, 11, day).unwrap())
            .collect();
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
        let recap = build(&events, all(), &songs());
        assert_eq!(1, recap.plays);
        assert_eq!("a", recap.first_listen.unwrap().track_key);
    }

    #[test]
    fn builds_from_the_library_and_current_time() {
        let track =
            |key: &str, artist_keys: Vec<String>, folder: Option<&str>| attic_core::models::Track {
                key: key.to_owned(),
                media_id: 0,
                title: key.to_owned(),
                artist: "Artist".to_owned(),
                artist_keys,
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
            };
        let library = Library::new(
            vec![track("a", vec!["ed".to_owned()], Some("English"))],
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
        let recap = recap(RecapPeriod::AllTime, &log, &library, at(2, 0));
        assert_eq!(1, recap.plays);
        assert_eq!(1, recap.artist_count);
        assert_eq!("en", recap.languages[0].language);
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
