//! Port of ui/model/WrappedModel.kt. The Recap page, the story and the ten cards are plain data
//! built from `RecapSnapshot`, the library and the player snapshot. Card text is computed here with
//! the shared strings, so a screen only has to draw what it is given.

use std::collections::{HashMap, HashSet};

use attic_core::language_labels;
use attic_core::models::Library;
use attic_core::strings::{self};
use attic_radio::recap::{LanguageShare, ListenerType, Recap, RecapPeriod};
use jiff::civil::Date;
use jiff::{Span, fmt::strtime};

use crate::services::home::epoch_day_at;
#[cfg(test)]
use crate::services::home::epoch_day_of;
use crate::services::library::CoverKey;
use crate::services::player::PlayerState;
use crate::services::recap::RecapSnapshot;

/// Groups digits as Android's `NumberFormat.getIntegerInstance()` does in English.
fn grouped(n: i64) -> String {
    let digits = n.to_string();
    let (negative, rest) = digits
        .strip_prefix('-')
        .map_or((false, digits.as_str()), |rest| (true, rest));
    let mut out = String::with_capacity(rest.len() + rest.len() / 3 + usize::from(negative));
    if negative {
        out.push('-');
    }
    for (at, ch) in rest.chars().enumerate() {
        if at > 0 && (rest.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Howard Hinnant's civil calendar algorithm, for the epoch day the snapshot carries.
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

/// A share as a whole percent, cut toward zero as Kotlin's `toInt()` does.
fn percent(share: f32) -> i64 {
    (share * 100.0) as i64
}

fn format_day(pattern: &str, day: Date) -> String {
    strtime::format(pattern, day).unwrap_or_default()
}

/// A plural count split into the figure and its word, as Kotlin's `splitCount` does.
fn split_count(plural: &str, figure: &str) -> (String, String) {
    match plural.find(figure) {
        Some(at) => (
            figure.to_owned(),
            format!("{} {}", &plural[..at], &plural[at + figure.len()..])
                .trim()
                .to_owned(),
        ),
        None => (figure.to_owned(), plural.to_owned()),
    }
}

fn play_count(n: i32) -> (String, String) {
    let figure = grouped(i64::from(n));
    split_count(
        &strings::fmt(strings::recap_plays(i64::from(n)), &[&figure]),
        &figure,
    )
}

fn plural(template: &str, figure: i64) -> String {
    strings::fmt(template, &[&grouped(figure)])
}

// ── Data looked up in the library ─────────────────────────────────────────────

/// A ranked song with the text and cover the page and cards show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedSongRow {
    pub key: String,
    pub cover: CoverKey,
    pub title: String,
    pub artist: String,
    pub plays: i32,
    pub listened_ms: i64,
    pub plays_label: String,
    /// The song playing right now, for the current-row look and moving wave.
    pub current: bool,
}

/// A ranked artist with the cover chosen for them and their minutes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedArtistRow {
    pub key: String,
    pub name: String,
    pub cover: Option<CoverKey>,
    pub plays: i32,
    pub listened_ms: i64,
    pub minutes_label: String,
}

/// One language in the bar, legend and languages card.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageRow {
    pub code: String,
    pub name: String,
    pub share: f32,
    pub percent_label: String,
}

/// A recap with its songs and artists looked up in the library, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapData {
    pub period: RecapPeriod,
    pub recap: Recap,
    pub songs: Vec<RankedSongRow>,
    pub artists: Vec<RankedArtistRow>,
    pub artist_covers: HashMap<String, CoverKey>,
    /// The local day these periods were built for.
    pub today: Date,
    pub headline: String,
    pub period_label: String,
    pub listener_type: ListenerType,
    pub listener_title: String,
    pub clock_line: String,
    pub busiest_hour: usize,
    /// Where today falls in the period, for the Minutes card's seek line.
    pub elapsed: f32,
    /// The Intro card's characters: the year, a short month, "Week" or "All".
    pub intro_word: String,
    pub footnote: Option<String>,
}

impl RecapData {
    /// Whole minutes listened in the period.
    pub fn minutes(&self) -> i64 {
        self.recap.minutes()
    }
}

fn year_ended(day: Date) -> bool {
    day.month() == 12 && day.day() >= 24
}

fn headline(period: RecapPeriod, day: Date) -> String {
    let year = day.year().to_string();
    match period {
        RecapPeriod::Week => strings::RECAP_HEADLINE_WEEK.to_owned(),
        RecapPeriod::Month => {
            strings::fmt(strings::RECAP_HEADLINE_MONTH, &[&format_day("%B", day)])
        }
        RecapPeriod::Year => strings::fmt(
            if year_ended(day) {
                strings::RECAP_HEADLINE_YEAR
            } else {
                strings::RECAP_HEADLINE_YEAR_SO_FAR
            },
            &[&year],
        ),
        RecapPeriod::AllTime => strings::RECAP_HEADLINE_ALL_TIME.to_owned(),
    }
}

fn period_label(period: RecapPeriod, day: Date) -> String {
    match period {
        RecapPeriod::Week => {
            let monday = day
                .checked_sub(Span::new().days(i64::from(day.weekday().to_monday_zero_offset())))
                .unwrap_or(day);
            strings::fmt(strings::CARD_PERIOD_WEEK, &[&format_day("%-d %b", monday)])
        }
        RecapPeriod::Month => strings::fmt(
            strings::CARD_PERIOD_MONTH,
            &[&format_day("%B", day), &day.year().to_string()],
        ),
        RecapPeriod::Year => {
            if year_ended(day) {
                day.year().to_string()
            } else {
                strings::fmt(strings::CARD_PERIOD_YEAR_SO_FAR, &[&day.year().to_string()])
            }
        }
        RecapPeriod::AllTime => strings::CARD_PERIOD_ALL_TIME.to_owned(),
    }
}

/// The hour listening peaks in, midnight first; ties go to the earlier hour.
pub fn busiest_hour(hours: &[i64; 24]) -> usize {
    let mut peak = 0;
    for hour in 1..24 {
        if hours[hour] > hours[peak] {
            peak = hour;
        }
    }
    peak
}

fn hour_name(hour: usize) -> String {
    match hour {
        0 => strings::HOUR_MIDNIGHT.to_owned(),
        12 => strings::HOUR_NOON.to_owned(),
        1..=11 => strings::fmt(strings::HOUR_AM, &[&(hour as i32)]),
        _ => strings::fmt(strings::HOUR_PM, &[&((hour - 12) as i32)]),
    }
}

fn clock_line(kind: ListenerType, hours: &[i64; 24]) -> String {
    strings::fmt(
        strings::RECAP_BUSIEST_HOUR,
        &[&kind.line(), &hour_name(busiest_hour(hours))],
    )
}

fn elapsed(period: RecapPeriod, day: Date) -> f32 {
    match period {
        RecapPeriod::Week => (i32::from(day.weekday().to_monday_zero_offset()) + 1) as f32 / 7.0,
        RecapPeriod::Month => f32::from(day.day()) / f32::from(day.days_in_month()),
        RecapPeriod::Year => {
            f32::from(day.day_of_year()) / f32::from(day.last_of_year().day_of_year())
        }
        RecapPeriod::AllTime => 1.0,
    }
}

fn intro_word(period: RecapPeriod, day: Date) -> String {
    let word = match period {
        RecapPeriod::Year => day.year().to_string(),
        RecapPeriod::Month => format_day("%b", day)
            .trim_end_matches('.')
            .chars()
            .take(3)
            .collect(),
        RecapPeriod::Week => strings::CARD_INTRO_WORD_WEEK.to_owned(),
        RecapPeriod::AllTime => strings::CARD_INTRO_WORD_ALL.to_owned(),
    };
    word.chars().take(4).collect()
}

fn footnote(recap: &Recap) -> Option<String> {
    recap.logged_since.map(|since| {
        let (year, month, day) = civil_from_days(epoch_day_at(since));
        let since = jiff::civil::date(year as i16, month as i8, day as i8);
        strings::fmt(strings::RECAP_FOOTNOTE, &[&format_day("%-d %B %Y", since)])
    })
}

/// Looks a recap's songs and artists up in the library and computes every string shared by the
/// page, story and cards. Each artist gets art no higher-ranked artist already shows; songs on one
/// album share a cover, so albums count once.
pub fn build_recap_data(
    recap: &Recap,
    period: RecapPeriod,
    library: &Library,
    today: Date,
    current_key: Option<&str>,
) -> RecapData {
    let songs: Vec<RankedSongRow> = recap
        .top_songs
        .iter()
        .filter_map(|ranked| {
            library.track(&ranked.key).map(|track| RankedSongRow {
                key: ranked.key.clone(),
                cover: CoverKey::Track(track.key.clone()),
                title: track.title.clone(),
                artist: track.artist.clone(),
                plays: ranked.plays,
                listened_ms: ranked.listened_ms,
                plays_label: strings::fmt(
                    strings::recap_plays(i64::from(ranked.plays)),
                    &[&grouped(i64::from(ranked.plays))],
                ),
                current: current_key == Some(ranked.key.as_str()),
            })
        })
        .collect();
    let artists: Vec<RankedArtistRow> = recap
        .top_artists
        .iter()
        .filter_map(|ranked| {
            library.artist(&ranked.key).map(|artist| RankedArtistRow {
                key: ranked.key.clone(),
                name: artist.name.clone(),
                cover: None,
                plays: ranked.plays,
                listened_ms: ranked.listened_ms,
                minutes_label: strings::fmt(
                    strings::RECAP_MINUTES_SHORT,
                    &[&grouped(ranked.listened_ms / 60_000)],
                ),
            })
        })
        .collect();
    let mut used = HashSet::new();
    let mut covers = HashMap::new();
    for ranked in &recap.top_artists {
        let Some(artist) = library.artist(&ranked.key) else {
            continue;
        };
        let mut candidates: Vec<&attic_core::models::Track> = songs
            .iter()
            .filter_map(|row| library.track(&row.key))
            .filter(|track| track.artist_keys.contains(&artist.key))
            .collect();
        candidates.extend(artist.tracks.iter());
        let art = |track: &attic_core::models::Track| {
            track.album_key.clone().unwrap_or_else(|| track.key.clone())
        };
        let picked = candidates
            .iter()
            .find(|track| !used.contains(&art(track)))
            .or_else(|| candidates.first())
            .copied();
        if let Some(track) = picked {
            used.insert(art(track));
            covers.insert(artist.key.clone(), CoverKey::Track(track.key.clone()));
        }
    }
    let artists = artists
        .into_iter()
        .map(|mut artist| {
            artist.cover = covers.get(&artist.key).cloned();
            artist
        })
        .collect();
    let kind = recap.listener_type();
    RecapData {
        period,
        recap: recap.clone(),
        songs,
        artists,
        artist_covers: covers,
        today,
        headline: headline(period, today),
        period_label: period_label(period, today),
        listener_type: kind,
        listener_title: kind.title().to_owned(),
        clock_line: clock_line(kind, &recap.hours),
        busiest_hour: busiest_hour(&recap.hours),
        elapsed: elapsed(period, today),
        intro_word: intro_word(period, today),
        footnote: footnote(recap),
    }
}

/// Builds the data from a snapshot's save day and one of its four periods.
pub fn data_from_snapshot(
    snapshot: &RecapSnapshot,
    library: &Library,
    player: &PlayerState,
    period: RecapPeriod,
) -> Option<RecapData> {
    let (year, month, day) = civil_from_days(snapshot.day);
    let today = jiff::civil::date(year as i16, month as i8, day as i8);
    snapshot
        .recaps
        .iter()
        .find(|(saved, _)| *saved == period)
        .map(|(_, recap)| {
            build_recap_data(recap, period, library, today, player.current_key.as_deref())
        })
}

// ── The cards ─────────────────────────────────────────────────────────────────

/// The ten cards, in story order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecapCard {
    Intro,
    Minutes,
    TopSong,
    TopSongs,
    TopArtist,
    TopArtists,
    Languages,
    Clock,
    Highlights,
    Summary,
}

impl RecapCard {
    /// The name Android uses in `attic-recap-{card}-{seconds}.png`.
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Minutes => "minutes",
            Self::TopSong => "top-song",
            Self::TopSongs => "top-songs",
            Self::TopArtist => "top-artist",
            Self::TopArtists => "top-artists",
            Self::Languages => "languages",
            Self::Clock => "listening-clock",
            Self::Highlights => "highlights",
            Self::Summary => "summary",
        }
    }

    /// The cards this recap has enough data for, in story order.
    pub fn available(data: &RecapData) -> Vec<Self> {
        use RecapCard::*;
        [
            Intro, Minutes, TopSong, TopSongs, TopArtist, TopArtists, Languages, Clock, Highlights,
            Summary,
        ]
        .into_iter()
        .filter(|card| match card {
            TopSong => !data.songs.is_empty(),
            TopSongs => data.songs.len() >= 3,
            TopArtist => !data.artists.is_empty(),
            TopArtists => data.artists.len() >= 3,
            Languages => !data.recap.languages.is_empty(),
            Highlights => data.recap.biggest_day.is_some(),
            _ => true,
        })
        .collect()
    }

    /// The cover that colours the card, dealt from the period's top songs.
    fn cover(self, data: &RecapData) -> Option<CoverKey> {
        let songs: Vec<&RankedSongRow> = data.songs.iter().collect();
        let song = |rank: usize| {
            if songs.is_empty() {
                None
            } else {
                Some(songs[rank % songs.len()].cover.clone())
            }
        };
        match self {
            Self::Intro | Self::TopSong | Self::Summary => song(0),
            Self::Minutes | Self::Clock => song(3),
            Self::TopSongs => song(1),
            Self::TopArtist => data
                .artists
                .first()
                .and_then(|artist| data.artist_covers.get(&artist.key).cloned())
                .or_else(|| song(0)),
            Self::TopArtists => song(4),
            Self::Languages => song(2),
            Self::Highlights => song(5),
        }
    }
}

/// Card 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroCardData {
    pub line: String,
    pub body: String,
    pub word: String,
}

/// Card 2. `progress` is where today falls in the period, from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct MinutesCardData {
    pub lead: String,
    pub figure: String,
    pub unit: String,
    pub detail: String,
    pub progress: f32,
}

/// Card 3 and its rows on card 4: the plays plural is split for the figure badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopSongCardData {
    pub label: String,
    pub cover: Option<CoverKey>,
    pub title: String,
    pub artist: String,
    pub plays_figure: String,
    pub plays_word: String,
}

/// One row of card 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSongRow {
    pub rank: usize,
    pub cover: CoverKey,
    pub title: String,
    pub artist: String,
    pub plays_figure: String,
    pub plays_word: String,
}

/// Card 4.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopSongsCardData {
    pub headline: String,
    pub rows: Vec<CardSongRow>,
}

/// Card 5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopArtistCardData {
    pub label: String,
    pub cover: Option<CoverKey>,
    pub name: String,
    pub body: String,
}

/// One artist on card 6.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardArtistRow {
    pub rank: usize,
    pub cover: Option<CoverKey>,
    pub name: String,
    pub minutes_label: String,
}

/// Card 6.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopArtistsCardData {
    pub headline: String,
    pub first: Option<CardArtistRow>,
    pub rest: Vec<CardArtistRow>,
}

/// One tile of card 7's treemap.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageTile {
    pub code: String,
    pub name: String,
    pub share: f32,
    pub percent_label: String,
}

/// Card 7.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguagesCardData {
    pub label: String,
    pub tiles: Vec<LanguageTile>,
}

/// Card 8.
#[derive(Debug, Clone, PartialEq)]
pub struct ClockCardData {
    pub label: String,
    pub listener_title: String,
    pub clock_line: String,
    pub hours: [i64; 24],
    pub busiest_hour: usize,
}

/// One cell of card 9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    pub value: String,
    pub line: String,
}

/// Card 9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightsCardData {
    pub headline: String,
    pub items: Vec<Highlight>,
}

/// A top-songs or top-artists block on card 10.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryBlock {
    pub label: String,
    pub name: String,
    pub cover: Option<CoverKey>,
    pub more: Vec<CoverKey>,
}

/// Card 10.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryCardData {
    pub headline: String,
    pub top_songs: Option<SummaryBlock>,
    pub top_artists: Option<SummaryBlock>,
    pub minutes_label: String,
    pub mostly_in: String,
}

/// The content of one card. A screen draws the variant named by [`RecapCardData::card`].
#[derive(Debug, Clone, PartialEq)]
pub enum CardContent {
    Intro(IntroCardData),
    Minutes(MinutesCardData),
    TopSong(TopSongCardData),
    TopSongs(TopSongsCardData),
    TopArtist(TopArtistCardData),
    TopArtists(TopArtistsCardData),
    Languages(LanguagesCardData),
    Clock(ClockCardData),
    Highlights(HighlightsCardData),
    Summary(SummaryCardData),
}

/// One card's cover, footer text and content, for the story, thumbnails and share image.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapCardData {
    pub card: RecapCard,
    pub cover: Option<CoverKey>,
    pub period_label: String,
    pub content: CardContent,
}

fn minutes_detail(data: &RecapData) -> String {
    let days = plural(
        strings::recap_days(data.recap.days_listened as i64),
        data.recap.days_listened as i64,
    );
    let hours = data.minutes() / 60;
    if hours >= 1 {
        let hours_text = plural(strings::card_hours(hours), hours);
        strings::fmt(strings::CARD_MINUTES_HOURS_DAYS, &[&hours_text, &days])
    } else {
        strings::fmt(strings::CARD_MINUTES_STARTING, &[&days])
    }
}

fn song_card(row: &RankedSongRow) -> TopSongCardData {
    let (figure, word) = play_count(row.plays);
    TopSongCardData {
        label: strings::CARD_TOP_SONG.to_owned(),
        cover: Some(row.cover.clone()),
        title: row.title.clone(),
        artist: row.artist.clone(),
        plays_figure: figure,
        plays_word: word,
    }
}

fn song_row(rank: usize, row: &RankedSongRow) -> CardSongRow {
    let (figure, word) = play_count(row.plays);
    CardSongRow {
        rank,
        cover: row.cover.clone(),
        title: row.title.clone(),
        artist: row.artist.clone(),
        plays_figure: figure,
        plays_word: word,
    }
}

fn artist_row(rank: usize, data: &RecapData, row: &RankedArtistRow) -> CardArtistRow {
    CardArtistRow {
        rank,
        cover: data
            .artist_covers
            .get(&row.key)
            .cloned()
            .or_else(|| row.cover.clone()),
        name: row.name.clone(),
        minutes_label: strings::fmt(strings::CARD_MINUTES, &[&grouped(row.listened_ms / 60_000)]),
    }
}

fn highlights(data: &RecapData) -> Vec<Highlight> {
    let mut items = Vec::new();
    if let Some(day) = &data.recap.biggest_day {
        let date = jiff::civil::date(day.date.year(), day.date.month(), day.date.day());
        items.push(Highlight {
            value: strings::fmt(
                strings::CARD_HIGHLIGHT_BIGGEST_DAY_VALUE,
                &[&grouped(day.listened_ms / 60_000)],
            ),
            line: strings::fmt(
                strings::CARD_HIGHLIGHT_BIGGEST_DAY,
                &[&format_day("%A %-d %B", date)],
            ),
        });
    }
    if let Some(repeat) = &data.recap.on_repeat
        && let Some(song) = data.songs.iter().find(|row| row.key == repeat.key)
    {
        items.push(Highlight {
            value: strings::fmt(strings::CARD_TIMES, &[&grouped(i64::from(repeat.plays))]),
            line: strings::fmt(strings::CARD_HIGHLIGHT_REPEAT, &[&song.title]),
        });
    }
    if data.recap.longest_streak >= 2 {
        let days = data.recap.longest_streak as i64;
        items.push(Highlight {
            value: plural(strings::recap_days(days), days),
            line: strings::CARD_HIGHLIGHT_STREAK.to_owned(),
        });
    }
    if data.recap.discoveries > 0 {
        let n = data.recap.discoveries as i64;
        items.push(Highlight {
            value: grouped(n),
            line: plural(strings::card_highlight_first_plays(n), n),
        });
    }
    if data.recap.radio_share >= 0.05 {
        items.push(Highlight {
            value: strings::fmt(
                strings::RECAP_PERCENT,
                &[&((data.recap.radio_share * 100.0) as i64)],
            ),
            line: strings::CARD_HIGHLIGHT_RADIO.to_owned(),
        });
    }
    items.truncate(4);
    items
}

fn summary_block(
    label: &str,
    name: String,
    cover: Option<CoverKey>,
    more: Vec<CoverKey>,
) -> SummaryBlock {
    SummaryBlock {
        label: label.to_owned(),
        name,
        cover,
        more,
    }
}

/// Builds one card's data. Cards whose data is missing keep their labels and draw placeholders
/// rather than failing: availability is decided by [`RecapCard::available`].
pub fn build_card(card: RecapCard, data: &RecapData) -> RecapCardData {
    let intro_line = match data.period {
        RecapPeriod::Week => strings::CARD_INTRO_WEEK,
        RecapPeriod::Month => strings::CARD_INTRO_MONTH,
        RecapPeriod::Year => strings::CARD_INTRO_YEAR,
        RecapPeriod::AllTime => strings::CARD_INTRO_ALL_TIME,
    };
    let content = match card {
        RecapCard::Intro => CardContent::Intro(IntroCardData {
            line: intro_line.to_owned(),
            body: strings::fmt(
                strings::CARD_INTRO_BODY,
                &[
                    &grouped(data.minutes()),
                    &grouped(data.recap.song_count as i64),
                ],
            ),
            word: data.intro_word.clone(),
        }),
        RecapCard::Minutes => CardContent::Minutes(MinutesCardData {
            lead: strings::CARD_MINUTES_LEAD.to_owned(),
            figure: grouped(data.minutes()),
            unit: strings::CARD_MINUTES_UNIT.to_owned(),
            detail: minutes_detail(data),
            progress: data.elapsed.clamp(0.0, 1.0),
        }),
        RecapCard::TopSong => {
            CardContent::TopSong(data.songs.first().map(song_card).unwrap_or_else(|| {
                TopSongCardData {
                    label: strings::CARD_TOP_SONG.to_owned(),
                    cover: None,
                    title: String::new(),
                    artist: String::new(),
                    plays_figure: String::new(),
                    plays_word: String::new(),
                }
            }))
        }
        RecapCard::TopSongs => CardContent::TopSongs(TopSongsCardData {
            headline: strings::CARD_TOP_SONGS_HEADLINE.replace('\n', " "),
            rows: data
                .songs
                .iter()
                .take(5)
                .enumerate()
                .map(|(at, row)| song_row(at + 1, row))
                .collect(),
        }),
        RecapCard::TopArtist => CardContent::TopArtist(
            data.artists
                .first()
                .map(|artist| TopArtistCardData {
                    label: strings::CARD_TOP_ARTIST.to_owned(),
                    cover: artist.cover.clone(),
                    name: artist.name.clone(),
                    body: strings::fmt(
                        strings::CARD_TOP_ARTIST_BODY,
                        &[
                            &grouped(artist.listened_ms / 60_000),
                            &strings::fmt(
                                strings::recap_plays(i64::from(artist.plays)),
                                &[&grouped(i64::from(artist.plays))],
                            ),
                            &grouped(data.recap.artist_count as i64),
                        ],
                    ),
                })
                .unwrap_or_else(|| TopArtistCardData {
                    label: strings::CARD_TOP_ARTIST.to_owned(),
                    cover: None,
                    name: String::new(),
                    body: String::new(),
                }),
        ),
        RecapCard::TopArtists => {
            let rows: Vec<CardArtistRow> = data
                .artists
                .iter()
                .take(5)
                .enumerate()
                .map(|(at, row)| artist_row(at + 1, data, row))
                .collect();
            CardContent::TopArtists(TopArtistsCardData {
                headline: strings::CARD_TOP_ARTISTS_HEADLINE.replace('\n', " "),
                first: rows.first().cloned(),
                rest: rows.into_iter().skip(1).collect(),
            })
        }
        RecapCard::Languages => CardContent::Languages(LanguagesCardData {
            label: strings::CARD_LANGUAGES_LABEL.to_owned(),
            tiles: data
                .recap
                .languages
                .iter()
                .take(5)
                .map(|share| LanguageTile {
                    name: language_labels::display_name(Some(&share.language)),
                    code: share.language.clone(),
                    share: share.share,
                    percent_label: strings::fmt(strings::RECAP_PERCENT, &[&percent(share.share)]),
                })
                .collect(),
        }),
        RecapCard::Clock => CardContent::Clock(ClockCardData {
            label: strings::CARD_CLOCK_LABEL.to_owned(),
            listener_title: data.listener_title.clone(),
            clock_line: data.clock_line.clone(),
            hours: data.recap.hours,
            busiest_hour: data.busiest_hour,
        }),
        RecapCard::Highlights => CardContent::Highlights(HighlightsCardData {
            headline: strings::CARD_HIGHLIGHTS_HEADLINE.to_owned(),
            items: highlights(data),
        }),
        RecapCard::Summary => {
            let song = data.songs.first().map(|row| {
                summary_block(
                    strings::CARD_SUMMARY_TOP_SONGS,
                    row.title.clone(),
                    Some(row.cover.clone()),
                    data.songs
                        .iter()
                        .skip(1)
                        .take(4)
                        .map(|row| row.cover.clone())
                        .collect(),
                )
            });
            let artist = data.artists.first().map(|row| {
                summary_block(
                    strings::CARD_SUMMARY_TOP_ARTISTS,
                    row.name.clone(),
                    row.cover.clone(),
                    data.artists
                        .iter()
                        .skip(1)
                        .take(4)
                        .filter_map(|row| row.cover.clone())
                        .collect(),
                )
            });
            let mostly_in = data
                .recap
                .languages
                .first()
                .map(|share: &LanguageShare| language_labels::display_name(Some(&share.language)))
                .unwrap_or_else(|| data.listener_title.clone());
            CardContent::Summary(SummaryCardData {
                headline: data.headline.clone(),
                top_songs: song,
                top_artists: artist,
                minutes_label: grouped(data.minutes()),
                mostly_in,
            })
        }
    };
    RecapCardData {
        card,
        cover: card.cover(data),
        period_label: data.period_label.clone(),
        content,
    }
}

// ── The Recap page ────────────────────────────────────────────────────────────

/// Loading, no plays in the period, or the full page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecapLoadState {
    #[default]
    Loading,
    Empty,
    Loaded,
}

/// One segment of the period switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapPeriodOption {
    pub period: RecapPeriod,
    pub label: String,
    pub selected: bool,
}

/// The labels of the six stat cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapStatLabels {
    pub minutes: String,
    pub plays: String,
    pub songs: String,
    pub artists: String,
    pub days: String,
    pub longest_streak: String,
}

/// Everything the Recap screen draws from one snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapModel {
    pub title: String,
    pub period: RecapPeriod,
    pub periods: Vec<RecapPeriodOption>,
    pub state: RecapLoadState,
    pub data: Option<RecapData>,
    pub headline: String,
    pub banner_body: String,
    pub stats: RecapStatLabels,
    pub top_songs: Vec<RankedSongRow>,
    pub top_artists: Vec<RankedArtistRow>,
    pub languages: Vec<LanguageRow>,
    pub cards: Vec<RecapCard>,
    pub story_at: Option<usize>,
    pub top_songs_playing: bool,
    pub current_key: Option<String>,
    pub playing: bool,
    pub top_songs_context: &'static str,
    pub play_label: String,
    pub share_a_card_label: String,
    pub top_songs_label: String,
    pub top_artists_label: String,
    pub languages_label: String,
    pub when_you_listen_label: String,
    pub empty_title: String,
    pub empty_body: String,
}

fn empty_title(period: RecapPeriod) -> &'static str {
    match period {
        RecapPeriod::Week => strings::RECAP_EMPTY_WEEK,
        RecapPeriod::Month => strings::RECAP_EMPTY_MONTH,
        RecapPeriod::Year => strings::RECAP_EMPTY_YEAR,
        RecapPeriod::AllTime => strings::RECAP_EMPTY_ALL_TIME,
    }
}

/// Builds the Recap page. A missing period is Loading; a saved recap with no plays is Empty.
pub fn build_recap_page(
    snapshot: &RecapSnapshot,
    library: &Library,
    player: &PlayerState,
    period: RecapPeriod,
    story_at: Option<usize>,
) -> RecapModel {
    let periods = [
        RecapPeriod::Week,
        RecapPeriod::Month,
        RecapPeriod::Year,
        RecapPeriod::AllTime,
    ]
    .into_iter()
    .map(|candidate| RecapPeriodOption {
        label: candidate.label().to_owned(),
        selected: candidate == period,
        period: candidate,
    })
    .collect();
    let data = data_from_snapshot(snapshot, library, player, period);
    let state = match &data {
        None => RecapLoadState::Loading,
        Some(data) if data.recap.is_empty() => RecapLoadState::Empty,
        Some(_) => RecapLoadState::Loaded,
    };
    let (headline, banner_body, cards) = match &data {
        Some(data) if state == RecapLoadState::Loaded => (
            data.headline.clone(),
            strings::fmt(
                strings::RECAP_BANNER_BODY,
                &[
                    &grouped(data.minutes()),
                    &(RecapCard::available(data).len() as i64),
                ],
            ),
            RecapCard::available(data),
        ),
        _ => (String::new(), String::new(), Vec::new()),
    };
    let (top_songs, top_artists, languages) = match &data {
        Some(data) if state == RecapLoadState::Loaded => (
            data.songs.clone(),
            data.artists.clone(),
            data.recap
                .languages
                .iter()
                .map(|share| LanguageRow {
                    code: share.language.clone(),
                    name: language_labels::display_name(Some(&share.language)),
                    share: share.share,
                    percent_label: strings::fmt(strings::RECAP_PERCENT, &[&percent(share.share)]),
                })
                .collect(),
        ),
        _ => (Vec::new(), Vec::new(), Vec::new()),
    };
    let top_songs_playing = player.playing
        && player.context_name.as_deref() == Some(strings::DESKTOP_RECAP_TOP_SONGS_CONTEXT);
    RecapModel {
        title: strings::RECAP_TITLE.to_owned(),
        period,
        periods,
        state,
        data,
        headline,
        banner_body,
        stats: RecapStatLabels {
            minutes: strings::RECAP_STAT_MINUTES.to_owned(),
            plays: strings::RECAP_STAT_PLAYS.to_owned(),
            songs: strings::RECAP_STAT_SONGS.to_owned(),
            artists: strings::RECAP_STAT_ARTISTS.to_owned(),
            days: strings::RECAP_STAT_DAYS.to_owned(),
            longest_streak: strings::RECAP_STAT_LONGEST_STREAK.to_owned(),
        },
        top_songs,
        top_artists,
        languages,
        cards,
        story_at,
        top_songs_playing,
        current_key: player.current_key.clone(),
        playing: player.playing,
        top_songs_context: strings::DESKTOP_RECAP_TOP_SONGS_CONTEXT,
        play_label: strings::RECAP_PLAY.to_owned(),
        share_a_card_label: strings::RECAP_SHARE_A_CARD.to_owned(),
        top_songs_label: strings::RECAP_TOP_SONGS.to_owned(),
        top_artists_label: strings::RECAP_TOP_ARTISTS.to_owned(),
        languages_label: strings::RECAP_LANGUAGES.to_owned(),
        when_you_listen_label: strings::RECAP_WHEN_YOU_LISTEN.to_owned(),
        empty_title: empty_title(period).to_owned(),
        empty_body: strings::RECAP_EMPTY_BODY.to_owned(),
    }
}

// ── The story and the share image ─────────────────────────────────────────────

/// One page of the story, with the card already built.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryPage {
    pub card: RecapCard,
    pub content: RecapCardData,
}

/// The text a share-image dialog needs, including the file it will write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareImageText {
    pub file_stem: String,
    pub file_name: String,
    pub save_title: String,
    pub file_type: String,
    pub saved_message: String,
    pub copy_message: String,
    pub copy_failed: String,
}

/// Builds the PNG's name and the messages for a story card.
pub fn build_share_image(card: RecapCard, now_secs: i64) -> ShareImageText {
    let file_stem = format!("attic-recap-{}-{}", card.file_name(), now_secs);
    ShareImageText {
        file_name: format!("{file_stem}.png"),
        file_stem,
        save_title: strings::DESKTOP_STORY_SAVE_TITLE.to_owned(),
        file_type: strings::DESKTOP_PNG_FILE_TYPE.to_owned(),
        saved_message: strings::DESKTOP_MESSAGE_SAVED_IMAGE.to_owned(),
        copy_message: strings::DESKTOP_MESSAGE_COPIED_IMAGE.to_owned(),
        copy_failed: strings::DESKTOP_MESSAGE_COPY_FAILED.to_owned(),
    }
}

/// The story overlay. Pages are in story order; the start card is clamped to that list.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryModel {
    pub title: String,
    pub period_label: String,
    pub pages: Vec<StoryPage>,
    pub index: usize,
    pub position: String,
    /// How long one card stays on screen.
    pub card_ms: i64,
    pub close_label: String,
    pub save_label: String,
    pub copy_label: String,
    pub image: ShareImageText,
}

impl StoryModel {
    /// The card showing now.
    pub fn current(&self) -> Option<&StoryPage> {
        self.pages.get(self.index)
    }
}

/// Builds the story from the Recap data, its available cards and the card it opens at.
pub fn build_story(
    data: &RecapData,
    cards: &[RecapCard],
    start: usize,
    now_secs: i64,
) -> StoryModel {
    let pages: Vec<StoryPage> = cards
        .iter()
        .map(|&card| StoryPage {
            card,
            content: build_card(card, data),
        })
        .collect();
    let index = start.min(pages.len().saturating_sub(1));
    let position = strings::fmt(
        strings::STORY_POSITION,
        &[&(index as i64 + 1), &(pages.len() as i64)],
    );
    let image = build_share_image(
        pages.get(index).map_or(RecapCard::Intro, |page| page.card),
        now_secs,
    );
    StoryModel {
        title: strings::RECAP_TITLE.to_owned(),
        period_label: data.period_label.clone(),
        pages,
        index,
        position,
        card_ms: 7_000,
        close_label: strings::STORY_CLOSE.to_owned(),
        save_label: strings::DESKTOP_STORY_SAVE.to_owned(),
        copy_label: strings::DESKTOP_STORY_COPY.to_owned(),
        image,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::models::{Album, Artist, Track};
    use attic_radio::recap::{DayTotal, RankedArtist, RankedSong, RepeatDay};
    use jiff::civil::date;

    use super::*;

    fn track(key: &str, title: &str, artist: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 1,
            title: title.to_owned(),
            artist: artist.to_owned(),
            artist_keys: vec![format!("{artist}-key")],
            album: Some("Album".to_owned()),
            album_key: Some("album".to_owned()),
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from(key),
        }
    }

    fn library() -> Library {
        let songs = vec![
            track("one", "First song", "Singer"),
            track("two", "Second song", "Singer"),
            track("three", "Third song", "Singer"),
            track("four", "Fourth song", "Singer"),
            track("five", "Fifth song", "Singer"),
            track("six", "Sixth song", "Singer"),
        ];
        let artists = songs
            .iter()
            .map(|song| Artist {
                key: format!("{}-key", song.artist),
                name: song.artist.clone(),
                tracks: songs.clone(),
                albums: Vec::new(),
            })
            .collect();
        Library::new(
            songs.clone(),
            vec![Album {
                key: "album".to_owned(),
                name: "Album".to_owned(),
                artist: "Singer".to_owned(),
                artist_key: Some("Singer-key".to_owned()),
                tracks: songs,
                year: None,
            }],
            artists,
            Vec::new(),
        )
    }

    fn recap() -> Recap {
        let mut hours = [0; 24];
        hours[21] = 3_600_000;
        hours[22] = 3_600_000;
        hours[23] = 3_600_000;
        Recap {
            listened_ms: 1_106_400_000,
            plays: 21,
            song_count: 6,
            artist_count: 3,
            top_songs: (1..=6)
                .map(|n| RankedSong {
                    key: ["one", "two", "three", "four", "five", "six"][n - 1].to_owned(),
                    plays: 30 - n as i32,
                    listened_ms: n as i64 * 60_000,
                })
                .collect(),
            top_artists: ["Singer-key", "Singer-key", "Singer-key"]
                .into_iter()
                .enumerate()
                .map(|(n, key)| RankedArtist {
                    key: key.to_owned(),
                    plays: 10 - n as i32,
                    listened_ms: [90_i64, 60, 30][n] * 60_000,
                })
                .collect(),
            languages: vec![
                LanguageShare {
                    language: "ta".to_owned(),
                    listened_ms: 600_000,
                    share: 0.42,
                },
                LanguageShare {
                    language: "hi".to_owned(),
                    listened_ms: 300_000,
                    share: 0.28,
                },
            ],
            hours,
            days_listened: 12,
            longest_streak: 4,
            biggest_day: Some(DayTotal {
                date: date(2026, 11, 14),
                listened_ms: 3_600_000,
            }),
            on_repeat: Some(RepeatDay {
                key: "two".to_owned(),
                date: date(2026, 11, 14),
                plays: 3,
            }),
            discoveries: 2,
            radio_share: 0.1,
            first_listen: None,
            logged_since: Some(
                jiff::civil::date(2026, 1, 3)
                    .at(0, 0, 0, 0)
                    .in_tz("UTC")
                    .unwrap()
                    .timestamp()
                    .as_millisecond(),
            ),
        }
    }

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

    fn snapshot() -> RecapSnapshot {
        let period = RecapPeriod::Year;
        let day = epoch_day_of(2026, 11, 26);
        RecapSnapshot {
            recaps: [
                RecapPeriod::Week,
                RecapPeriod::Month,
                period,
                RecapPeriod::AllTime,
            ]
            .into_iter()
            .map(|saved| {
                (
                    saved,
                    if saved == period {
                        recap()
                    } else {
                        empty_recap()
                    },
                )
            })
            .collect(),
            listen_count: 21,
            day,
        }
    }

    #[test]
    fn the_page_offers_four_periods_and_the_years_cards() {
        let model = build_recap_page(
            &snapshot(),
            &library(),
            &PlayerState::default(),
            RecapPeriod::Year,
            None,
        );
        assert_eq!(RecapLoadState::Loaded, model.state);
        assert_eq!(4, model.periods.len());
        assert!(model.periods[2].selected);
        assert_eq!("This year", model.periods[2].label);
        assert_eq!("Your 2026 so far", model.headline);
        assert_eq!(
            "2026 so far",
            model.data.as_ref().unwrap().period_label.as_str()
        );
        assert_eq!(
            "18,440 minutes of music, told in 10 cards you can share.",
            model.banner_body
        );
        assert_eq!(10, model.cards.len());
        assert_eq!("29 plays", model.top_songs[0].plays_label);
        assert_eq!("90 min", model.top_artists[0].minutes_label);
        assert_eq!("42%", model.languages[0].percent_label);
        assert_eq!(
            "Counted from Attic's listening log, which began on 3 January 2026. A song counts as a play after 30 seconds.",
            model.data.as_ref().unwrap().footnote.as_deref().unwrap()
        );
    }

    #[test]
    fn wording_follows_the_period_and_the_day() {
        let library = library();
        let player = PlayerState::default();
        let source = snapshot();
        let mut snapshot = source.clone();
        snapshot.day = epoch_day_of(2026, 11, 23);
        let week = build_recap_page(&snapshot, &library, &player, RecapPeriod::Week, None);
        let week = week.data.as_ref().unwrap();
        assert_eq!("Your week in music", week.headline);
        assert_eq!("Week of 23 Nov", week.period_label);
        assert_eq!("Week", week.intro_word);

        let month = build_recap_page(&source, &library, &player, RecapPeriod::Month, None);
        let month = month.data.as_ref().unwrap();
        assert_eq!("Your November in music", month.headline);
        assert_eq!("November 2026", month.period_label);
        assert_eq!("Nov", month.intro_word);

        let mut snapshot = source.clone();
        snapshot.day = epoch_day_of(2026, 12, 24);
        let year = build_recap_page(&snapshot, &library, &player, RecapPeriod::Year, None);
        let year = year.data.as_ref().unwrap();
        assert_eq!("Your 2026 Recap", year.headline);
        assert_eq!("2026", year.period_label);

        let all = build_recap_page(&source, &library, &player, RecapPeriod::AllTime, None);
        let all = all.data.as_ref().unwrap();
        assert_eq!("Everything you've played", all.headline);
        assert_eq!("All time", all.period_label);
        assert_eq!("All", all.intro_word);
        assert_eq!(1.0, all.elapsed);
    }

    #[test]
    fn cards_appear_only_with_enough_data() {
        let mut data = build_recap_data(
            &recap(),
            RecapPeriod::Year,
            &library(),
            date(2026, 11, 26),
            None,
        );
        assert_eq!((1..=10).count(), RecapCard::available(&data).len());
        data.songs.truncate(2);
        data.artists.truncate(2);
        data.recap.languages.clear();
        data.recap.biggest_day = None;
        let cards = RecapCard::available(&data);
        assert_eq!(
            vec![
                RecapCard::Intro,
                RecapCard::Minutes,
                RecapCard::TopSong,
                RecapCard::TopArtist,
                RecapCard::Clock,
                RecapCard::Summary
            ],
            cards
        );
    }

    #[test]
    fn every_card_has_its_text_and_cover() {
        let data = build_recap_data(
            &recap(),
            RecapPeriod::Year,
            &library(),
            date(2026, 11, 26),
            Some("two"),
        );
        let cards: HashMap<_, _> = RecapCard::available(&data)
            .into_iter()
            .map(|card| (card, build_card(card, &data)))
            .collect();
        let CardContent::Intro(intro) = &cards[&RecapCard::Intro].content else {
            panic!("intro card");
        };
        assert_eq!("Your year so far", intro.line);
        assert_eq!(
            "18,440 minutes across 6 songs. Here's what you played.",
            intro.body
        );
        assert_eq!("2026", intro.word);
        let CardContent::Minutes(minutes) = &cards[&RecapCard::Minutes].content else {
            panic!("minutes card");
        };
        assert_eq!("18,440", minutes.figure);
        assert_eq!("That's about 307 hours across 12 days.", minutes.detail);
        assert!(minutes.progress > 0.90 && minutes.progress < 0.91);
        let CardContent::TopSong(song) = &cards[&RecapCard::TopSong].content else {
            panic!("top song card");
        };
        assert_eq!("First song", song.title);
        assert_eq!("29", song.plays_figure);
        assert_eq!("plays", song.plays_word);
        let CardContent::TopSongs(songs) = &cards[&RecapCard::TopSongs].content else {
            panic!("top songs card");
        };
        assert_eq!("Songs you kept coming back to", songs.headline);
        assert_eq!(5, songs.rows.len());
        assert_eq!(1, songs.rows[0].rank);
        assert_eq!("Second song", songs.rows[1].title);
        let CardContent::TopArtist(artist) = &cards[&RecapCard::TopArtist].content else {
            panic!("top artist card");
        };
        assert_eq!("Singer", artist.name);
        assert_eq!(
            "90 minutes over 10 plays. Number one of the 3 artists you played.",
            artist.body
        );
        let CardContent::TopArtists(artists) = &cards[&RecapCard::TopArtists].content else {
            panic!("top artists card");
        };
        assert_eq!("The artists on repeat", artists.headline);
        assert_eq!("90 minutes", artists.first.as_ref().unwrap().minutes_label);
        assert_eq!(2, artists.rest.len());
        let CardContent::Languages(languages) = &cards[&RecapCard::Languages].content else {
            panic!("languages card");
        };
        assert_eq!("Tamil", languages.tiles[0].name);
        assert_eq!("42%", languages.tiles[0].percent_label);
        let CardContent::Clock(clock) = &cards[&RecapCard::Clock].content else {
            panic!("clock card");
        };
        assert_eq!("Night owl", clock.listener_title);
        assert_eq!(21, clock.busiest_hour);
        assert_eq!(
            "Most of your listening happens after dark. Your busiest hour starts at 9 pm.",
            clock.clock_line
        );
        let CardContent::Highlights(highlights) = &cards[&RecapCard::Highlights].content else {
            panic!("highlights card");
        };
        assert_eq!("60 min", highlights.items[0].value);
        assert_eq!(
            "on Saturday 14 November, your biggest day",
            highlights.items[0].line
        );
        assert_eq!("3×", highlights.items[1].value);
        assert_eq!("in a row with music", highlights.items[2].line);
        assert_eq!("2", highlights.items[3].value);
        assert_eq!("songs played for the first time", highlights.items[3].line);
        assert_eq!(4, highlights.items.len());
        let CardContent::Summary(summary) = &cards[&RecapCard::Summary].content else {
            panic!("summary card");
        };
        assert_eq!("Your 2026 so far", summary.headline);
        assert_eq!("First song", summary.top_songs.as_ref().unwrap().name);
        assert_eq!("18,440", summary.minutes_label);
        assert_eq!("Tamil", summary.mostly_in);
    }

    #[test]
    fn story_pages_follow_card_order_and_clamp_the_start() {
        let data = build_recap_data(
            &recap(),
            RecapPeriod::Year,
            &library(),
            date(2026, 11, 26),
            None,
        );
        let cards = RecapCard::available(&data);
        let story = build_story(&data, &cards, 4, 1_700_000_000);
        assert_eq!(10, story.pages.len());
        assert_eq!(4, story.index);
        assert_eq!("5 of 10", story.position);
        assert_eq!(RecapCard::TopArtist, story.current().unwrap().card);
        assert_eq!("attic-recap-top-artist-1700000000", story.image.file_stem);
        assert_eq!(
            "attic-recap-top-artist-1700000000.png",
            story.image.file_name
        );
        assert_eq!(7_000, story.card_ms);
        let last = build_story(&data, &cards, 99, 0);
        assert_eq!(9, last.index);
        assert_eq!("10 of 10", last.position);
    }

    #[test]
    fn empty_and_loading_states_leave_no_story() {
        let mut snapshot = snapshot();
        let period = RecapPeriod::Year;
        let at = snapshot
            .recaps
            .iter()
            .position(|(saved, _)| *saved == period)
            .unwrap();
        snapshot.recaps[at].1.plays = 0;
        let empty = build_recap_page(&snapshot, &library(), &PlayerState::default(), period, None);
        assert_eq!(RecapLoadState::Empty, empty.state);
        assert_eq!("Nothing played this year yet", empty.empty_title);
        assert!(empty.cards.is_empty());
        snapshot.recaps.remove(at);
        let loading =
            build_recap_page(&snapshot, &library(), &PlayerState::default(), period, None);
        assert_eq!(RecapLoadState::Loading, loading.state);
    }

    #[test]
    fn playing_the_top_songs_is_known_from_the_context() {
        let player = PlayerState {
            playing: true,
            context_name: Some(strings::DESKTOP_RECAP_TOP_SONGS_CONTEXT.to_owned()),
            current_key: Some("two".to_owned()),
            ..Default::default()
        };
        let model = build_recap_page(&snapshot(), &library(), &player, RecapPeriod::Year, Some(2));
        assert!(model.top_songs_playing);
        assert!(model.playing);
        assert_eq!(Some("two"), model.current_key.as_deref());
        assert!(model.top_songs.iter().any(|row| row.current));
        assert_eq!(Some(2), model.story_at);
    }
}
