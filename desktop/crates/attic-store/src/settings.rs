//! Port of data/AppSettings.kt.
//!
//! Android keeps these values in SharedPreferences; desktop keeps the same keys, as text, in the
//! `settings` table. Every setter writes through [`Store`] and reports `Change::Settings`. The
//! Android-only `ui_style` preference is left out: desktop draws only the Expressive style.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::Store;

/// How the app chooses its light and dark look. Saved as the enum name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThemeMode {
    /// Follow the system setting.
    System,
    /// Always dark. The default.
    #[default]
    Dark,
    /// Always light.
    Light,
}

impl ThemeMode {
    /// The name Android writes to preferences.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    /// Reads a saved name, returning `None` for a value from an older version.
    pub fn parse(saved: &str) -> Option<Self> {
        match saved {
            "System" => Some(Self::System),
            "Dark" => Some(Self::Dark),
            "Light" => Some(Self::Light),
            _ => None,
        }
    }
}

/// What happens between songs. Saved as the enum name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TransitionMode {
    /// The next song starts when this one ends.
    #[default]
    Off,
    /// A fixed fade over the crossfade length.
    Crossfade,
    /// Planned from analysis, falling back to a fixed fade for songs without it.
    Smart,
}

impl TransitionMode {
    /// The name Android writes to preferences.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Crossfade => "Crossfade",
            Self::Smart => "Smart",
        }
    }

    /// Reads a saved name, returning `None` for a value from an older version.
    pub fn parse(saved: &str) -> Option<Self> {
        match saved {
            "Off" => Some(Self::Off),
            "Crossfade" => Some(Self::Crossfade),
            "Smart" => Some(Self::Smart),
            _ => None,
        }
    }
}

/// The crossfade lengths offered in settings, in seconds.
pub const CROSSFADE_CHOICES: [i32; 6] = [2, 4, 6, 8, 10, 12];

/// The crossfade length used when the saved value is missing or not offered.
pub const DEFAULT_CROSSFADE_SECONDS: i32 = 6;

/// The saved transition mode and crossfade length, as `TransitionSetting` in AppSettings.kt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionSetting {
    /// What happens between songs.
    pub mode: TransitionMode,
    /// Crossfade length in seconds, one of [`CROSSFADE_CHOICES`].
    pub seconds: i32,
}

impl TransitionSetting {
    /// Reads the two saved values. Before `transitions` existed, a crossfade length alone chose
    /// Crossfade; a length of zero meant Off. The fallback uses the raw saved length, so an unknown
    /// mode with a positive length still means Crossfade at a valid length.
    pub fn read(saved_mode: Option<&str>, saved_seconds: i32) -> Self {
        let seconds = if CROSSFADE_CHOICES.contains(&saved_seconds) {
            saved_seconds
        } else {
            DEFAULT_CROSSFADE_SECONDS
        };
        let mode = saved_mode
            .and_then(TransitionMode::parse)
            .unwrap_or(if saved_seconds > 0 {
                TransitionMode::Crossfade
            } else {
                TransitionMode::Off
            });
        Self { mode, seconds }
    }

    /// The setting of an install that has never saved either value.
    pub fn new_install() -> Self {
        Self {
            mode: TransitionMode::Off,
            seconds: DEFAULT_CROSSFADE_SECONDS,
        }
    }
}

/// Moods, genres and languages picked for mood mixes. `updated_at` is 0 until the first save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Interests {
    /// Mood ids, in the order picked.
    pub moods: Vec<String>,
    /// Genre keys.
    pub genres: Vec<String>,
    /// Language codes.
    pub languages: Vec<String>,
    /// Milliseconds since the epoch when the picks were last saved.
    pub updated_at: i64,
}

impl Interests {
    /// True when no picks have been made.
    pub fn is_empty(&self) -> bool {
        self.moods.is_empty() && self.genres.is_empty() && self.languages.is_empty()
    }

    /// True when a restore may still fill these in: never saved, and no picks.
    pub fn is_unset(&self) -> bool {
        self.updated_at == 0 && self.is_empty()
    }
}

/// The desktop window's saved size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSize {
    /// Window width in pixels.
    pub width: u32,
    /// Window height in pixels.
    pub height: u32,
}

const KEY_ONBOARDING_DONE: &str = "onboarding_done";
const KEY_THEME: &str = "theme";
const KEY_AUTOPLAY: &str = "autoplay";
const KEY_VOLUME_LEVELLING: &str = "volume_levelling";
const KEY_TRANSITIONS: &str = "transitions";
const KEY_CROSSFADE_SECONDS: &str = "crossfade_seconds";
const KEY_EQUALISER_ON: &str = "equaliser_on";
const KEY_EQUALISER_DEFAULT: &str = "equaliser_default";
const KEY_INTEREST_MOODS: &str = "interest_moods";
const KEY_INTEREST_GENRES: &str = "interest_genres";
const KEY_INTEREST_LANGUAGES: &str = "interest_languages";
const KEY_INTERESTS_UPDATED: &str = "interests_updated_at";
const KEY_MOOD_PROMPT_DISMISSED: &str = "mood_prompt_dismissed";
const KEY_MUSIC_FOLDERS: &str = "music_folders";
const KEY_WINDOW_SIZE: &str = "window_size";
const KEY_VOLUME: &str = "volume";

/// No genre name or language code contains this separator.
const LIST_SEPARATOR: char = '\u{001F}';
const LIST_SEPARATOR_STR: &str = "\u{001F}";

fn bool_text(value: bool) -> String {
    value.to_string()
}

fn read_bool(raw: Option<&str>, default: bool) -> bool {
    raw.and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn read_i64(raw: Option<&str>, default: i64) -> i64 {
    raw.and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn read_list(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(LIST_SEPARATOR)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn write_list(values: &[String]) -> String {
    values.join(LIST_SEPARATOR_STR)
}

impl Store {
    /// The saved first-run decision: `None` when it was never decided.
    pub fn onboarding_done(&self) -> Result<Option<bool>> {
        Ok(self
            .setting(KEY_ONBOARDING_DONE)?
            .and_then(|raw| raw.parse().ok()))
    }

    /// Records the first-run decision.
    pub fn set_onboarding_done(&self, done: bool) -> Result<()> {
        self.set_setting(KEY_ONBOARDING_DONE, &bool_text(done))
    }

    /// The chosen light, dark or system look. Dark when nothing valid is saved.
    pub fn theme_mode(&self) -> Result<ThemeMode> {
        Ok(self
            .setting(KEY_THEME)?
            .and_then(|raw| ThemeMode::parse(&raw))
            .unwrap_or_default())
    }

    /// Saves the light, dark or system look.
    pub fn set_theme_mode(&self, mode: ThemeMode) -> Result<()> {
        self.set_setting(KEY_THEME, mode.as_str())
    }

    /// Whether radio carries on from the last song of a queue. On by default.
    pub fn autoplay(&self) -> Result<bool> {
        let raw = self.setting(KEY_AUTOPLAY)?;
        Ok(read_bool(raw.as_deref(), true))
    }

    /// Saves whether radio carries on from the last song of a queue.
    pub fn set_autoplay(&self, enabled: bool) -> Result<()> {
        self.set_setting(KEY_AUTOPLAY, &bool_text(enabled))
    }

    /// Whether songs play at a matched loudness. On by default.
    pub fn volume_levelling(&self) -> Result<bool> {
        let raw = self.setting(KEY_VOLUME_LEVELLING)?;
        Ok(read_bool(raw.as_deref(), true))
    }

    /// Saves whether songs play at a matched loudness.
    pub fn set_volume_levelling(&self, enabled: bool) -> Result<()> {
        self.set_setting(KEY_VOLUME_LEVELLING, &bool_text(enabled))
    }

    /// The saved transition mode and crossfade length.
    pub fn transition_setting(&self) -> Result<TransitionSetting> {
        let mode = self.setting(KEY_TRANSITIONS)?;
        let seconds = self.setting(KEY_CROSSFADE_SECONDS)?;
        let seconds = read_i64(seconds.as_deref(), 0);
        Ok(TransitionSetting::read(
            mode.as_deref(),
            i32::try_from(seconds).unwrap_or(0),
        ))
    }

    /// The saved crossfade length in seconds, with 6 on a new install. A setter writes the value
    /// as given; [`Store::transition_setting`] applies the offered-length check on a fresh read.
    pub fn crossfade_seconds(&self) -> Result<i32> {
        let seconds = self.setting(KEY_CROSSFADE_SECONDS)?;
        Ok(seconds
            .and_then(|raw| raw.parse::<i32>().ok())
            .unwrap_or(DEFAULT_CROSSFADE_SECONDS))
    }

    /// What happens between songs. Off by default. Named for the mode because `Store::transitions`
    /// is the analysis query of the same name in MusicDao.
    pub fn transition_mode(&self) -> Result<TransitionMode> {
        Ok(self.transition_setting()?.mode)
    }

    /// Saves the transition mode, keeping the current crossfade length.
    pub fn set_transition_mode(&self, mode: TransitionMode) -> Result<()> {
        let seconds = self.crossfade_seconds()?;
        self.set_settings(&[
            (KEY_TRANSITIONS, mode.as_str().to_string()),
            (KEY_CROSSFADE_SECONDS, seconds.to_string()),
        ])
    }

    /// Saves the crossfade length, keeping the current transition mode.
    pub fn set_crossfade_seconds(&self, seconds: i32) -> Result<()> {
        let mode = self.transition_mode()?;
        self.set_settings(&[
            (KEY_CROSSFADE_SECONDS, seconds.to_string()),
            (KEY_TRANSITIONS, mode.as_str().to_string()),
        ])
    }

    /// Whether the equaliser applies anything at all. Off by default.
    pub fn equaliser_on(&self) -> Result<bool> {
        let raw = self.setting(KEY_EQUALISER_ON)?;
        Ok(read_bool(raw.as_deref(), false))
    }

    /// Saves the equaliser's switch. Writing the value already saved does nothing.
    pub fn set_equaliser_on(&self, on: bool) -> Result<()> {
        if self.equaliser_on()? == on {
            return Ok(());
        }
        self.set_setting(KEY_EQUALISER_ON, &bool_text(on))
    }

    /// The curve songs without their own curve play with. Empty is flat.
    pub fn equaliser_default(&self) -> Result<String> {
        Ok(self.setting(KEY_EQUALISER_DEFAULT)?.unwrap_or_default())
    }

    /// Saves the default equaliser curve. Writing the curve already saved does nothing.
    pub fn set_equaliser_default(&self, gains: &str) -> Result<()> {
        if self.equaliser_default()? == gains {
            return Ok(());
        }
        self.set_setting(KEY_EQUALISER_DEFAULT, gains)
    }

    /// The mood, genre and language picks for mood mixes.
    pub fn interests(&self) -> Result<Interests> {
        let moods = self.setting(KEY_INTEREST_MOODS)?;
        let genres = self.setting(KEY_INTEREST_GENRES)?;
        let languages = self.setting(KEY_INTEREST_LANGUAGES)?;
        let updated_at = self.setting(KEY_INTERESTS_UPDATED)?;
        Ok(Interests {
            moods: read_list(moods.as_deref()),
            genres: read_list(genres.as_deref()),
            languages: read_list(languages.as_deref()),
            updated_at: read_i64(updated_at.as_deref(), 0),
        })
    }

    /// Saves the mood, genre and language picks together.
    pub fn set_interests(&self, interests: &Interests) -> Result<()> {
        self.set_settings(&[
            (KEY_INTEREST_MOODS, write_list(&interests.moods)),
            (KEY_INTEREST_GENRES, write_list(&interests.genres)),
            (KEY_INTEREST_LANGUAGES, write_list(&interests.languages)),
            (KEY_INTERESTS_UPDATED, interests.updated_at.to_string()),
        ])
    }

    /// Whether Home's card asking for picks has been answered or dismissed.
    pub fn mood_prompt_dismissed(&self) -> Result<bool> {
        let raw = self.setting(KEY_MOOD_PROMPT_DISMISSED)?;
        Ok(read_bool(raw.as_deref(), false))
    }

    /// Dismisses Home's card asking for picks.
    pub fn dismiss_mood_prompt(&self) -> Result<()> {
        self.set_setting(KEY_MOOD_PROMPT_DISMISSED, &bool_text(true))
    }

    /// Folders scanned for music. Desktop replaces Android's MediaStore scan. Empty by default.
    pub fn music_folders(&self) -> Result<Vec<PathBuf>> {
        match self.setting(KEY_MUSIC_FOLDERS)? {
            Some(raw) => serde_json::from_str(&raw).map_err(|error| {
                crate::StoreError::Other(format!("invalid music folders: {error}"))
            }),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the folders to scan, as a JSON list of absolute paths.
    pub fn set_music_folders(&self, folders: &[PathBuf]) -> Result<()> {
        let raw = serde_json::to_string(folders)
            .map_err(|error| crate::StoreError::Other(format!("cannot save folders: {error}")))?;
        self.set_setting(KEY_MUSIC_FOLDERS, &raw)
    }

    /// The saved window size, if the window has been sized before.
    pub fn window_size(&self) -> Result<Option<WindowSize>> {
        match self.setting(KEY_WINDOW_SIZE)? {
            Some(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|error| crate::StoreError::Other(format!("invalid window size: {error}"))),
            None => Ok(None),
        }
    }

    /// Saves the window size.
    pub fn set_window_size(&self, size: WindowSize) -> Result<()> {
        let raw = serde_json::to_string(&size).map_err(|error| {
            crate::StoreError::Other(format!("cannot save window size: {error}"))
        })?;
        self.set_setting(KEY_WINDOW_SIZE, &raw)
    }

    /// Playback volume from 0.0 to 1.0. Full volume by default.
    pub fn volume(&self) -> Result<f64> {
        let raw = self.setting(KEY_VOLUME)?;
        Ok(raw
            .and_then(|value| value.parse::<f64>().ok())
            .map(|value| value.clamp(0.0, 1.0))
            .unwrap_or(1.0))
    }

    /// Saves playback volume, clamping it to 0.0 to 1.0.
    pub fn set_volume(&self, volume: f64) -> Result<()> {
        let volume = if volume.is_nan() {
            1.0
        } else {
            volume.clamp(0.0, 1.0)
        };
        self.set_setting(KEY_VOLUME, &volume.to_string())
    }
}
