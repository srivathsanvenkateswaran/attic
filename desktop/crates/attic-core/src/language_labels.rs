//! Port of data/LanguageLabels.kt. Works out a song's language from what the library already says.
//! `None` means it can't tell.

use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;

use crate::strings::{
    LANGUAGE_ENGLISH, LANGUAGE_HINDI, LANGUAGE_KANNADA, LANGUAGE_MALAYALAM, LANGUAGE_NO_VOCALS,
    LANGUAGE_TAMIL, LANGUAGE_TELUGU, LANGUAGE_UNKNOWN,
};

/** Fits any session: an instrumental, or a genre where the words aren't the point. */
pub const NO_VOCALS: &str = "none";

/** Offered when correcting a song by hand, in the order shown. */
pub const CHOICES: &[(&str, &str)] = &[
    ("ta", LANGUAGE_TAMIL),
    ("hi", LANGUAGE_HINDI),
    ("te", LANGUAGE_TELUGU),
    ("ml", LANGUAGE_MALAYALAM),
    ("kn", LANGUAGE_KANNADA),
    ("en", LANGUAGE_ENGLISH),
    (NO_VOCALS, LANGUAGE_NO_VOCALS),
];

const FOLDERS: &[(&str, &str)] = &[
    ("Tamil", "ta"),
    ("Hindi", "hi"),
    ("English", "en"),
    ("Phonk", NO_VOCALS),
];

static ALBUM_WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\((Tamil|Hindi|Telugu|Malayalam|Kannada)\)")
        .expect("valid album language pattern")
});

/// The name to show for a stored code, or `Unknown`.
pub fn display_name(code: Option<&str>) -> String {
    CHOICES
        .iter()
        .find(|(candidate, _)| Some(*candidate) == code)
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| LANGUAGE_UNKNOWN.to_string())
}

/// A stored label comes from your own correction or an imported file, so it beats any guess.
pub fn resolve(
    folder: Option<&str>,
    album: Option<&str>,
    stored: Option<&str>,
    lyrics: Option<&str>,
    instrumental: bool,
) -> Option<String> {
    if let Some(stored) = stored {
        return Some(stored.to_string());
    }
    if let Some(code) = folder.and_then(|folder| {
        FOLDERS
            .iter()
            .find(|(name, _)| *name == folder)
            .map(|(_, code)| *code)
    }) {
        return Some(code.to_string());
    }
    if let Some(name) = album
        && let Some(captures) = ALBUM_WORDS.captures(name)
        && let Some(word) = captures.get(1)
    {
        let code = match word.as_str().to_lowercase().as_str() {
            "tamil" => "ta",
            "hindi" => "hi",
            "telugu" => "te",
            "malayalam" => "ml",
            "kannada" => "kn",
            _ => return None,
        };
        return Some(code.to_string());
    }
    if instrumental {
        return Some(NO_VOCALS.to_string());
    }
    lyrics.and_then(from_script)
}

/// Romanized lyrics stay unknown, because Tamil and Hindi look alike in Latin letters.
fn from_script(text: &str) -> Option<String> {
    let tamil = text.chars().filter(|ch| ('஀'..='௿').contains(ch)).count();
    let hindi = text.chars().filter(|ch| ('ऀ'..='ॿ').contains(ch)).count();
    let latin = text.chars().filter(|ch| ch.is_ascii_alphabetic()).count();
    if tamil > latin && tamil >= hindi {
        Some("ta".to_string())
    } else if hindi > latin {
        Some("hi".to_string())
    } else {
        None
    }
}

/// One song per line, `path<TAB>language`. Anything else is ignored.
pub fn parse_import(text: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 2 || parts[0].trim().is_empty() || parts[1].trim().is_empty() {
            continue;
        }
        result.insert(parts[0].to_string(), parts[1].trim().to_string());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(
        folder: Option<&str>,
        album: Option<&str>,
        stored: Option<&str>,
        lyrics: Option<&str>,
        instrumental: bool,
    ) -> Option<String> {
        super::resolve(folder, album, stored, lyrics, instrumental)
    }

    #[test]
    fn a_stored_label_wins_over_everything() {
        assert_eq!(
            resolve(Some("Tamil"), None, Some("hi"), None, false),
            Some("hi".to_string())
        );
    }

    #[test]
    fn themed_folders_name_the_language() {
        assert_eq!(
            resolve(Some("Tamil"), None, None, None, false),
            Some("ta".to_string())
        );
        assert_eq!(
            resolve(Some("Hindi"), None, None, None, false),
            Some("hi".to_string())
        );
        assert_eq!(
            resolve(Some("English"), None, None, None, false),
            Some("en".to_string())
        );
    }

    #[test]
    fn phonk_counts_as_having_no_language() {
        assert_eq!(
            resolve(Some("Phonk"), None, None, None, false),
            Some(NO_VOCALS.to_string())
        );
    }

    #[test]
    fn an_album_name_can_name_the_language() {
        assert_eq!(
            resolve(None, Some("Roja (Tamil)"), None, None, false),
            Some("ta".to_string())
        );
        assert_eq!(
            resolve(None, Some("Roja (Telugu)"), None, None, false),
            Some("te".to_string())
        );
    }

    #[test]
    fn tamil_script_lyrics_mean_tamil() {
        assert_eq!(
            resolve(None, None, None, Some("உன்னாலே உன்னாலே உன்னாலே"), false),
            Some("ta".to_string())
        );
    }

    #[test]
    fn devanagari_lyrics_mean_hindi() {
        assert_eq!(
            resolve(None, None, None, Some("तेरे बिना बेसुवादी बेसुवादी"), false),
            Some("hi".to_string())
        );
    }

    #[test]
    fn romanized_lyrics_say_nothing() {
        assert_eq!(
            resolve(
                None,
                None,
                None,
                Some("Tere bina besuadi besuadi ratiyan"),
                false
            ),
            None
        );
    }

    #[test]
    fn lyrics_marked_instrumental_mean_no_vocals() {
        assert_eq!(
            resolve(None, None, None, None, true),
            Some(NO_VOCALS.to_string())
        );
    }

    #[test]
    fn an_artist_folder_alone_says_nothing() {
        assert_eq!(
            resolve(Some("Harris Jayaraj"), Some("Minnale"), None, None, false),
            None
        );
    }

    #[test]
    fn the_import_file_is_path_tab_language() {
        let parsed =
            parse_import("Music/Offline/A/b.m4a\tta\n\nbad line\nMusic/Offline/C/d.mp3\thi\n");
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed.get("Music/Offline/A/b.m4a").map(String::as_str),
            Some("ta")
        );
        assert_eq!(
            parsed.get("Music/Offline/C/d.mp3").map(String::as_str),
            Some("hi")
        );
    }

    #[test]
    fn every_choice_has_a_display_name() {
        assert_eq!(display_name(Some("ta")), "Tamil");
        assert_eq!(display_name(Some(NO_VOCALS)), "No vocals");
        assert_eq!(display_name(None), "Unknown");
    }
}
