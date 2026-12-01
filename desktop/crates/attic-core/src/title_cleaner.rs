//! Port of data/TitleCleaner.kt. Text cleanup for tags and filenames, display only: files are
//! never rewritten.

use std::sync::LazyLock;

use regex::Regex;
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

static YOUTUBE_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*\[[A-Za-z0-9_-]{11}\]\s*$").expect("valid YouTube id pattern")
});
static EXTENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.[A-Za-z0-9]{2,4}$").expect("valid extension pattern"));
// The Kotlin lookahead only checks that a character follows the separators; every character outside
// this class is already non-whitespace, so matching the separators and checking the match end is the
// same test without lookaround (which Rust's regex engine does not support).
static LEADING_TRACK_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^((?-u:\d){1,3})(?-u:[\s._-])+").expect("valid track number pattern")
});
static MULTISPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+").expect("valid space pattern"));

/** Bracketed upload noise. "(The Official 2010 FIFA World Cup Song)" names the song, so it stays. */
static BRACKET_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\s*[(\[]\s*(?:(?:the\s+)?official\b[^)\]]*\b(?:video|audio|lyrics?|visuali[sz]er)\b[^)\]]*|lyrics?(?:\s+video)?|audio|video|explicit|hd|hq|4k)\s*[)\]]",
    )
    .expect("valid bracket noise pattern")
});
static TRAILING_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:\s+-)?\s+(?:official\s+)?(?:music\s+)?(?:video\s+song|video|lyric|lyrics|hd|hq)\s*$",
    )
    .expect("valid trailing noise pattern")
});
static FEATURING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:ft|feat)\.?\s+([^()\[\]]+)").expect("valid featuring pattern")
});
static BRACKETED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[(\[][^)\]]*[)\]]").expect("valid bracketed pattern"));
static CREDIT_SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*,\s*|\s+&\s+|\s+(?:feat\.?|ft\.?)\s+").expect("valid credit pattern")
});
static RIP_CREDIT_SPLIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*,\s*|\s+&\s+|\s+x\s+").expect("valid rip credit pattern"));

/** YouTube's upload categories. Downloaders copy the video's category into the genre tag, so a
 * song from YouTube says "Music" or "People & Blogs", which describes the upload, not the song. */
const YOUTUBE_CATEGORIES: &[&str] = &[
    "music",
    "film & animation",
    "autos & vehicles",
    "pets & animals",
    "sports",
    "travel & events",
    "gaming",
    "people & blogs",
    "entertainment",
    "news & politics",
    "howto & style",
    "education",
    "science & technology",
    "nonprofits & activism",
];

/// The genre to show, or `None` for a missing tag, a placeholder or a YouTube category.
pub fn genre(tag: Option<&str>) -> Option<String> {
    let trimmed = tag?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower == "<unknown>" || lower == "unknown" || YOUTUBE_CATEGORIES.contains(&lower.as_str()) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Removes the trailing "[kTpyO8iwlSY]" that YouTube downloads carry. "[Remix]" is too short to match.
pub fn strip_youtube_id(text: &str) -> String {
    YOUTUBE_ID.replace(text, "").trim().to_string()
}

/// Filename to title: drops the extension, the YouTube ID and a leading "05 " track number.
pub fn title_from_filename(display_name: &str) -> String {
    let stem = strip_youtube_id(&EXTENSION.replace(display_name, ""));
    let cleaned = LEADING_TRACK_NUMBER.replace(&stem, "");
    if cleaned.trim().is_empty() {
        stem
    } else {
        cleaned.into_owned()
    }
}

/// The track number a leading "05 " in a filename gives, if any.
pub fn track_number_from_filename(display_name: &str) -> Option<i32> {
    let captures = LEADING_TRACK_NUMBER.captures(display_name)?;
    if captures.get(0)?.end() >= display_name.len() {
        return None;
    }
    captures.get(1)?.as_str().parse().ok()
}

fn is_letter_or_digit(ch: char) -> bool {
    matches!(
        get_general_category(ch),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::DecimalNumber
    )
}

/// Folds case, accents and punctuation, so "A.R. RAHMAN" and "A. R. Rahman" compare equal.
pub fn normalize(text: &str) -> String {
    let mut out = String::new();
    for ch in text.nfd() {
        if get_general_category(ch) == GeneralCategory::NonspacingMark {
            continue;
        }
        if is_letter_or_digit(ch) {
            out.extend(ch.to_lowercase().next());
        }
    }
    out
}

/// Folds case and accents like [`normalize`] but keeps word breaks, for substring search.
pub fn searchable(text: &str) -> String {
    let mut folded = String::new();
    for ch in text.nfd() {
        if get_general_category(ch) == GeneralCategory::NonspacingMark {
            continue;
        }
        if is_letter_or_digit(ch) {
            folded.extend(ch.to_lowercase().next());
        } else {
            folded.push(' ');
        }
    }
    MULTISPACE.replace_all(folded.trim(), " ").to_string()
}

/// Splits a credit tag on commas, ampersands and "feat"/"ft". A rip also splits on "x".
pub fn split_credits(artist: &str, is_rip: bool) -> Vec<String> {
    let re = if is_rip {
        &*RIP_CREDIT_SPLIT
    } else {
        &*CREDIT_SPLIT
    };
    re.split(artist)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// "Vishal-Shekhar, K.K., Vishal-Shekhar" reads as "Vishal-Shekhar, K.K.". Untouched if nothing repeats.
pub fn dedupe_credits(artist: &str) -> String {
    let credits = split_credits(artist, false);
    let mut seen = Vec::new();
    let mut distinct = Vec::new();
    for credit in &credits {
        let key = normalize(credit);
        if !seen.contains(&key) {
            seen.push(key);
            distinct.push(credit.clone());
        }
    }
    if distinct.len() == credits.len() {
        artist.to_string()
    } else {
        distinct.join(", ")
    }
}

/// "OneRepublic - I Ain't Worried" on a properly tagged file: the artist is already known.
pub fn strip_artist_prefix(title: &str, artist_names: &[String]) -> String {
    let mut parts = title.splitn(2, " - ");
    let left = match parts.next() {
        Some(left) => left,
        None => return title.to_string(),
    };
    let right = match parts.next() {
        Some(right) => right,
        None => return title.to_string(),
    };
    let left_key = normalize(left);
    if artist_names.iter().any(|name| normalize(name) == left_key) {
        right.trim().to_string()
    } else {
        title.to_string()
    }
}

/// The pieces a YouTube rip's title gives: what to show, who to credit and the extra collaborators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rip {
    pub title: String,
    pub artist: Option<String>,
    pub credits: Vec<String>,
}

/**
 * Files with no album tag are YouTube rips. Their artist tag is often the uploader's channel
 * ("DopeMusic") and the real artist is inside the title ("Coldplay - Hymn For The Weekend (Lyrics)").
 */
pub fn parse_rip(raw_title: &str, tag_artist: Option<&str>) -> Rip {
    let tag = tag_artist.map(str::trim).filter(|s| !s.is_empty());
    let cleaned = BRACKET_NOISE
        .replace(&raw_title.replace('｜', "|"), "")
        .trim()
        .to_string();
    let has_pipe = cleaned.contains('|');
    let segments: Vec<&str> = cleaned
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let mut head = segments.first().copied().unwrap_or(&cleaned).to_string();
    if head.to_lowercase().ends_with(" songs") && segments.len() > 1 {
        head = segments[1].to_string();
    }
    head = strip_trailing_noise(&head);

    let (left, right) = match head.split_once(" - ") {
        Some((left, right)) => (left.trim().to_string(), strip_trailing_noise(right.trim())),
        None => {
            return Rip {
                title: head,
                artist: tag.map(str::to_string),
                credits: Vec::new(),
            };
        }
    };
    let tag_in_left = tag.is_some_and(|tag| normalize(&left).contains(&normalize(tag)));
    // A name in brackets is a remix credit ("Celestial (Steerner Remix)"), not the performer.
    let tag_in_right =
        tag.is_some_and(|tag| normalize(&BRACKETED.replace(&right, "")).contains(&normalize(tag)));

    if has_pipe && !tag_in_left {
        // "Maryan - Sonapareeya Video | Dhanush": the left side is a film, not a performer.
        Rip {
            title: right,
            artist: tag.map(str::to_string),
            credits: Vec::new(),
        }
    } else if tag_in_right && !tag_in_left {
        // "Nada Nada - Jmilton": the uploader is named on the right, so the song is on the left.
        Rip {
            title: left.clone(),
            artist: tag.map(str::to_string),
            credits: rip_credits(tag, &left),
        }
    } else if left.contains('(') {
        // "BATIDAO FUNK (SUPER SLOWED) - ZXKAI x Rezcaze": artists don't carry parentheticals.
        Rip {
            title: left.clone(),
            artist: Some(right.clone()),
            credits: rip_credits(Some(&right), &left),
        }
    } else {
        Rip {
            title: right.clone(),
            artist: Some(left.clone()),
            credits: rip_credits(Some(&left), &right),
        }
    }
}

fn rip_credits(artist: Option<&str>, title: &str) -> Vec<String> {
    let mut credits = artist
        .map(|artist| split_credits(artist, true))
        .unwrap_or_default();
    if let Some(featured) = FEATURING
        .captures(title)
        .and_then(|captures| captures.get(1))
    {
        credits.extend(split_credits(featured.as_str().trim(), true));
    }
    credits
}

fn strip_trailing_noise(text: &str) -> String {
    let mut result = text.trim().to_string();
    loop {
        let next = TRAILING_NOISE.replace(&result, "").trim().to_string();
        if next == result || next.is_empty() {
            return result;
        }
        result = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_id_only_strips_eleven_character_ids() {
        assert_eq!(strip_youtube_id("Gulabi [kTpyO8iwlSY]"), "Gulabi");
        assert_eq!(strip_youtube_id("Sapphire [Remix]"), "Sapphire [Remix]");
        assert_eq!(strip_youtube_id("X [Official Video]"), "X [Official Video]");
    }

    #[test]
    fn filename_title_drops_extension_id_and_track_number() {
        assert_eq!(title_from_filename("05 Yellow [kTpyO8iwlSY].mp3"), "Yellow");
        assert_eq!(title_from_filename("07 Fallback Song.mp3"), "Fallback Song");
        assert_eq!(track_number_from_filename("07 Fallback Song.mp3"), Some(7));
        assert_eq!(track_number_from_filename("Yellow.mp3"), None);
        assert_eq!(track_number_from_filename("05 "), None);
    }

    #[test]
    fn normalize_and_searchable_fold_case_accents_and_punctuation() {
        assert_eq!(normalize("A.R. RAHMAN"), normalize("A. R. Rahman"));
        assert_eq!(normalize("Día delÍcia"), "diadelicia");
        assert_eq!(
            searchable("Kesariya - Arijit Singh"),
            "kesariya arijit singh"
        );
    }

    #[test]
    fn credits_split_and_dedupe() {
        assert_eq!(
            split_credits("Vishal-Shekhar, K.K. feat. Vishal-Shekhar", false),
            vec!["Vishal-Shekhar", "K.K.", "Vishal-Shekhar"]
        );
        assert_eq!(
            dedupe_credits("Vishal-Shekhar, K.K., Vishal-Shekhar"),
            "Vishal-Shekhar, K.K."
        );
        assert_eq!(
            dedupe_credits("Vishal-Shekhar, K.K."),
            "Vishal-Shekhar, K.K."
        );
        assert_eq!(
            split_credits("KORDHELL x DUDEPLAYA", true),
            vec!["KORDHELL", "DUDEPLAYA"]
        );
    }

    #[test]
    fn strip_prefix_needs_the_whole_left_hand_artist() {
        assert_eq!(
            strip_artist_prefix(
                "OneRepublic - I Ain't Worried",
                &["OneRepublic".to_string()]
            ),
            "I Ain't Worried"
        );
        assert_eq!(
            strip_artist_prefix("Run Down the City - Monica", &["Reble".to_string()]),
            "Run Down the City - Monica"
        );
    }

    #[test]
    fn genre_drops_placeholders_and_upload_categories() {
        assert_eq!(
            genre(Some(" Alternative Rock ")),
            Some("Alternative Rock".to_string())
        );
        assert_eq!(genre(Some("Music")), None);
        assert_eq!(genre(Some("People & Blogs")), None);
        assert_eq!(genre(Some("<unknown>")), None);
        assert_eq!(genre(None), None);
    }

    #[test]
    fn rip_reads_artist_from_title_and_keeps_meaningful_brackets() {
        assert_eq!(
            parse_rip(
                "Coldplay - Hymn For The Weekend (Lyrics)",
                Some("DopeMusic")
            ),
            Rip {
                title: "Hymn For The Weekend".to_string(),
                artist: Some("Coldplay".to_string()),
                credits: vec!["Coldplay".to_string()],
            }
        );
        assert_eq!(
            parse_rip(
                "Shakira - Waka Waka (This Time for Africa) (The Official 2010 FIFA World Cup™ Song)",
                Some("Shakira"),
            )
            .title,
            "Waka Waka (This Time for Africa) (The Official 2010 FIFA World Cup™ Song)"
        );
    }
}
