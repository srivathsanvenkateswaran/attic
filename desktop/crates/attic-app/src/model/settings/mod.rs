//! Ports of `ui/model/SettingsModel.kt`, `EqualiserModel.kt`, `LicencesModel.kt`,
//! `OnboardingModel.kt`, `BackupText.kt` and `BackupController.kt`.
//!
//! Each submodule is plain data built from snapshots. Nothing here does I/O except the licence
//! text loader, which is a plain function taking a path, as the porting brief allows.

pub mod about;
pub mod backup;
pub mod equaliser;
pub mod licences;
pub mod onboarding;
// The main Settings page model lives at `settings::settings`, as in the brief.
#[allow(clippy::module_inception)]
pub mod settings;
pub mod sleep_timer;

/// A count written the way `NumberFormat.getIntegerInstance()` writes it in English.
pub(crate) fn count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Counts of signed values, for restore reports and backup summaries.
pub(crate) fn signed_count(n: i32) -> String {
    count(n.max(0) as usize)
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const SHORT_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn local_date(ms: i64) -> Option<(i32, u8, u8, u8, u8)> {
    let stamp = jiff::Timestamp::from_millisecond(ms).ok()?;
    let zoned = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    let date = zoned.date();
    let time = zoned.time();
    Some((
        date.year() as i32,
        date.month() as u8,
        date.day() as u8,
        time.hour() as u8,
        time.minute() as u8,
    ))
}

/// The long date used in the restore question, like `23 November 2026`.
pub(crate) fn long_date(ms: i64) -> Option<String> {
    let (year, month, day, _, _) = local_date(ms)?;
    let name = MONTHS.get(month.saturating_sub(1) as usize).copied()?;
    Some(format!("{day} {name} {year}"))
}

/// The medium date and short time used by the last-scan line, like `26 Nov 2026, 14:32`.
pub(crate) fn scan_date(ms: i64) -> Option<String> {
    let (year, month, day, hour, minute) = local_date(ms)?;
    let name = SHORT_MONTHS
        .get(month.saturating_sub(1) as usize)
        .copied()?;
    Some(format!("{day} {name} {year}, {hour:02}:{minute:02}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_counts_in_threes() {
        assert_eq!("0", count(0));
        assert_eq!("999", count(999));
        assert_eq!("1,000", count(1_000));
        assert_eq!("6,212", count(6_212));
    }

    #[test]
    fn formats_dates_without_a_locale_table() {
        let stamp = jiff::civil::date(2026, 11, 23)
            .at(14, 32, 0, 0)
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .unwrap()
            .timestamp()
            .as_millisecond();
        assert_eq!(Some("23 November 2026".to_owned()), long_date(stamp));
        assert_eq!(Some("23 Nov 2026, 14:32".to_owned()), scan_date(stamp));
        assert_eq!(None, long_date(i64::MAX));
    }
}
