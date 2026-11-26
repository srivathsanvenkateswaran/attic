//! Port of ui/model/SheetModels.kt (song menu, playlist picker, language, share, sleep timer).
//!
//! Android's composable state and actions become plain values. A screen passes the services'
//! snapshots to a `build` function, then turns the keys and flags here into app actions. The
//! Android share sheet has no desktop equivalent, so [`build_song_share`] lists the file actions
//! DESKTOP's Share dialog offers instead.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use attic_core::models::{Library, Track};
use attic_core::open_with::{ExternalTrack, TrackExt};
use attic_core::sleep_timer::{SleepChoice, SleepTimerStatus};
use attic_core::strings::{self};
use attic_core::{language_labels, title_cleaner};

use crate::services::equaliser::EqPill;
use crate::services::library::CoverKey;
use crate::services::player::PlayerState;
use crate::services::user_data::UserDataSnapshot;

/// Groups digits the way Android's `NumberFormat.getIntegerInstance()` does in English.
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

fn song_count_text(n: i64) -> String {
    strings::fmt(strings::song_count(n), &[&grouped(n)])
}

// ── Song menu ─────────────────────────────────────────────────────────────────

/// What replaces the menu after an item is chosen, porting Android's four picking flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MenuReplacement {
    #[default]
    Menu,
    PlaylistPicker,
    LanguagePicker,
    SleepTimer,
    Equaliser,
}

/// The equaliser row's inputs. The service supplies the pill and switch; the preset name comes from
/// its resolved curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EqualiserMenuInfo<'a> {
    pub on: bool,
    pub pill: EqPill,
    pub preset_name: &'a str,
}

/// Where the menu opened and what else it needs. `language` is the resolved code, `now_elapsed_ms`
/// is the player's monotonic clock for the sleep timer's countdown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackMenuInput<'a> {
    pub playlist_id: Option<i64>,
    pub from_queue: bool,
    pub from_now_playing: bool,
    pub language: Option<&'a str>,
    pub equaliser: Option<EqualiserMenuInfo<'a>>,
    pub replacement: MenuReplacement,
    pub now_elapsed_ms: i64,
}

/// What the menu shows of the sleep timer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepTimerMenuState {
    pub choice: SleepChoice,
    pub remaining_ms: Option<i64>,
    pub label: String,
    pub summary: Option<String>,
}

/// The label of one sleep timer row, from `SleepTimerText.kt`.
pub fn sleep_choice_label(choice: SleepChoice) -> &'static str {
    match choice {
        SleepChoice::Minutes15 => strings::SLEEP_TIMER_15,
        SleepChoice::Minutes30 => strings::SLEEP_TIMER_30,
        SleepChoice::Minutes45 => strings::SLEEP_TIMER_45,
        SleepChoice::Minutes60 => strings::SLEEP_TIMER_60,
        SleepChoice::EndOfSong => strings::SLEEP_TIMER_END_OF_SONG,
        SleepChoice::Off => strings::SLEEP_TIMER_OFF,
    }
}

/// The menu row's value and the dialog's summary. Whole minutes round up.
pub fn sleep_timer_summary(choice: SleepChoice, remaining_ms: Option<i64>) -> Option<String> {
    match (choice, remaining_ms) {
        (SleepChoice::Off, _) => None,
        (SleepChoice::EndOfSong, _) => Some(strings::SLEEP_TIMER_STOPS_AFTER_SONG.to_owned()),
        (_, None) => None,
        (_, Some(remaining)) if remaining < 60_000 => {
            Some(strings::SLEEP_TIMER_UNDER_A_MINUTE.to_owned())
        }
        (_, Some(remaining)) => Some(strings::fmt(
            strings::SLEEP_TIMER_MINUTES_LEFT,
            &[&((remaining + 59_999) / 60_000)],
        )),
    }
}

/// Builds the timer row from the player's snapshot and the current monotonic clock.
pub fn build_sleep_timer(status: &SleepTimerStatus, now_elapsed_ms: i64) -> SleepTimerMenuState {
    let remaining_ms = status.remaining_ms(now_elapsed_ms);
    SleepTimerMenuState {
        choice: status.choice,
        remaining_ms,
        label: strings::SLEEP_TIMER.to_owned(),
        summary: sleep_timer_summary(status.choice, remaining_ms),
    }
}

/// What the equaliser row shows, porting `equaliserSummary`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualiserMenuState {
    pub on: bool,
    pub pill: EqPill,
    pub label: String,
    pub value: String,
}

/// Builds the equaliser row's text from the service's switch, pill and preset name.
pub fn build_equaliser_menu(info: &EqualiserMenuInfo<'_>) -> EqualiserMenuState {
    let value = if !info.on {
        strings::EQUALISER_OFF.to_owned()
    } else {
        match info.pill {
            EqPill::Song => strings::fmt(strings::EQUALISER_STATE_SONG, &[&info.preset_name]),
            EqPill::Album => strings::fmt(strings::EQUALISER_STATE_ALBUM, &[&info.preset_name]),
            EqPill::Default | EqPill::None => info.preset_name.to_owned(),
        }
    };
    EqualiserMenuState {
        on: info.on,
        pill: info.pill,
        label: strings::EQUALISER.to_owned(),
        value,
    }
}

/// One song's menu as the screen draws it. Every `can_*` flag is an enabled rule; the keys let the
/// screen push actions without reaching into the services.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackMenuModel {
    pub key: String,
    pub cover: CoverKey,
    pub title: String,
    pub artist: String,
    pub liked: bool,
    pub like_label: String,
    pub language_code: Option<String>,
    pub language_name: String,
    pub language_label: String,
    pub in_playlist: bool,
    pub playlist_id: Option<i64>,
    pub remove_from_queue: bool,
    pub can_play_next: bool,
    pub can_add_to_queue: bool,
    pub can_start_radio: bool,
    pub can_toggle_like: bool,
    pub can_pick_playlist: bool,
    pub can_pick_language: bool,
    pub can_remove_from_playlist: bool,
    pub can_go_to_album: bool,
    pub can_go_to_artist: bool,
    pub can_share: bool,
    pub album_key: Option<String>,
    pub album_name: Option<String>,
    pub artist_key: Option<String>,
    pub artist_name: Option<String>,
    pub artist_cover: Option<CoverKey>,
    pub share_path: Option<PathBuf>,
    pub external: bool,
    pub sleep_timer: Option<SleepTimerMenuState>,
    pub equaliser: Option<EqualiserMenuState>,
    pub replacement: MenuReplacement,
}

impl TrackMenuModel {
    /// False when an external file has no applicable items, so the row has no more button.
    pub fn has_items(&self) -> bool {
        self.sleep_timer.is_some()
            || self.equaliser.is_some()
            || self.can_play_next
            || self.can_add_to_queue
            || self.can_start_radio
            || self.can_toggle_like
            || self.can_pick_playlist
            || self.can_pick_language
            || self.can_remove_from_playlist
            || self.remove_from_queue
            || self.can_go_to_album
            || self.can_go_to_artist
            || self.can_share
    }
}

fn external_name(key: &str) -> String {
    ExternalTrack::uri_of(key)
        .and_then(|uri| Path::new(uri).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| key.to_owned())
}

/// Builds the song menu. Library songs get every filing and navigation item; a one-off file keeps
/// only the playback rows and, in the queue, "Remove from queue".
pub fn build_track_menu(
    track: &Track,
    library: &Library,
    user: &UserDataSnapshot,
    player: &PlayerState,
    input: &TrackMenuInput<'_>,
) -> TrackMenuModel {
    let external = track.is_external();
    let library_song = !external;
    let title = if external {
        external_name(&track.key)
    } else {
        track.title.clone()
    };
    let artist = if external {
        String::new()
    } else {
        track.artist.clone()
    };
    let album_key = track
        .album_key
        .as_ref()
        .filter(|key| library.album(key).is_some())
        .cloned();
    let artist_key = track
        .artist_keys
        .iter()
        .find(|key| library.artist(key).is_some())
        .cloned();
    let artist_entry = artist_key.as_ref().and_then(|key| library.artist(key));
    let artist_cover = artist_entry.and_then(|entry| {
        entry
            .tracks
            .iter()
            .find(|candidate| candidate.key == track.key)
            .or_else(|| entry.tracks.first())
            .map(|candidate| CoverKey::Track(candidate.key.clone()))
    });
    let language_code = input.language.map(str::to_owned);
    let language_name = language_labels::display_name(input.language);
    let sleep_timer = input
        .from_now_playing
        .then(|| build_sleep_timer(&player.sleep, input.now_elapsed_ms));
    let equaliser = input.equaliser.as_ref().map(build_equaliser_menu);
    let cover = if external {
        CoverKey::Path(PathBuf::from(
            ExternalTrack::uri_of(&track.key).unwrap_or(&track.key),
        ))
    } else {
        CoverKey::Track(track.key.clone())
    };

    TrackMenuModel {
        key: track.key.clone(),
        cover,
        title: title.clone(),
        artist,
        liked: user.is_liked(&track.key),
        like_label: if user.is_liked(&track.key) {
            strings::FAVOURITE_REMOVE
        } else {
            strings::FAVOURITE_ADD
        }
        .to_owned(),
        language_label: strings::fmt(strings::MENU_LANGUAGE, &[&language_name]),
        language_code,
        language_name,
        in_playlist: input.playlist_id.is_some(),
        playlist_id: input.playlist_id,
        remove_from_queue: input.from_queue,
        can_play_next: library_song,
        can_add_to_queue: library_song,
        can_start_radio: library_song,
        can_toggle_like: library_song,
        can_pick_playlist: library_song,
        can_pick_language: library_song,
        can_remove_from_playlist: library_song && input.playlist_id.is_some(),
        can_go_to_album: library_song && album_key.is_some(),
        can_go_to_artist: library_song && artist_key.is_some(),
        can_share: library_song,
        album_key: album_key.clone(),
        album_name: album_key.and_then(|key| library.album(&key).map(|album| album.name.clone())),
        artist_key: artist_key.clone(),
        artist_name: artist_key
            .and_then(|key| library.artist(&key).map(|artist| artist.name.clone())),
        artist_cover,
        share_path: library_song.then(|| track.path.clone()),
        external,
        sleep_timer,
        equaliser,
        replacement: input.replacement,
    }
}

// ── Sleep timer dialog ────────────────────────────────────────────────────────

/// One row of the sleep timer dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepTimerChoice {
    pub choice: SleepChoice,
    pub label: String,
    pub selected: bool,
}

/// The sleep timer dialog, including the summary beside its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SleepTimerDialogModel {
    pub title: String,
    pub summary: Option<String>,
    pub choices: Vec<SleepTimerChoice>,
    pub cancel: String,
}

/// All six choices in menu order, with the current one selected. Off is selected with no timer.
pub fn build_sleep_timer_dialog(
    status: &SleepTimerStatus,
    now_elapsed_ms: i64,
) -> SleepTimerDialogModel {
    let remaining_ms = status.remaining_ms(now_elapsed_ms);
    let choices = [
        SleepChoice::Minutes15,
        SleepChoice::Minutes30,
        SleepChoice::Minutes45,
        SleepChoice::Minutes60,
        SleepChoice::EndOfSong,
        SleepChoice::Off,
    ]
    .into_iter()
    .map(|choice| SleepTimerChoice {
        label: sleep_choice_label(choice).to_owned(),
        selected: choice == status.choice,
        choice,
    })
    .collect();
    SleepTimerDialogModel {
        title: strings::SLEEP_TIMER.to_owned(),
        summary: sleep_timer_summary(status.choice, remaining_ms),
        choices,
        cancel: strings::CANCEL.to_owned(),
    }
}

// ── Playlist picker ───────────────────────────────────────────────────────────

/// One playlist row in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerPlaylist {
    pub id: i64,
    pub name: String,
    pub song_count: usize,
    pub count_label: String,
    pub already_in: bool,
    /// Covers from different albums, for the row's mosaic.
    pub covers: Vec<CoverKey>,
}

/// The Add to playlist dialog. `song_title` names a single song; `song_count` covers both cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistPickerModel {
    pub title: String,
    pub subtitle: String,
    pub playlists: Vec<PickerPlaylist>,
    pub creating: bool,
    pub song_title: Option<String>,
    pub song_count: usize,
    pub new_playlist_label: String,
    pub cancel: String,
}

/// Builds the picker from the saved playlists (newest first) and the library's tracks.
pub fn build_playlist_picker(
    library: &Library,
    user: &UserDataSnapshot,
    track_keys: &[String],
    creating: bool,
) -> PlaylistPickerModel {
    let playlists = user
        .playlists
        .iter()
        .map(|playlist| {
            let count = playlist.track_keys.len();
            let tracks: Vec<&Track> = playlist
                .track_keys
                .iter()
                .filter_map(|key| library.track(key))
                .collect();
            let mut seen = HashSet::new();
            let covers = tracks
                .iter()
                .filter(|track| {
                    seen.insert(track.album_key.clone().unwrap_or_else(|| track.key.clone()))
                })
                .map(|track| CoverKey::Track(track.key.clone()))
                .collect();
            PickerPlaylist {
                id: playlist.id,
                name: playlist.name.clone(),
                song_count: count,
                count_label: song_count_text(count as i64),
                already_in: track_keys
                    .iter()
                    .all(|key| playlist.track_keys.contains(key)),
                covers,
            }
        })
        .collect();
    let song_title = match track_keys {
        [key] => library.track(key).map(|track| track.title.clone()),
        _ => None,
    };
    let subtitle = song_title
        .clone()
        .unwrap_or_else(|| song_count_text(track_keys.len() as i64));
    PlaylistPickerModel {
        title: strings::PLAYLIST_PICKER_TITLE.to_owned(),
        subtitle,
        playlists,
        creating,
        song_title,
        song_count: track_keys.len(),
        new_playlist_label: strings::PLAYLIST_PICKER_NEW.to_owned(),
        cancel: strings::CANCEL.to_owned(),
    }
}

// ── Playlist name and delete dialogs ──────────────────────────────────────────

/// Which of the three ways the name dialog opened.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlaylistNameKind {
    /// Library's New playlist button or File › New Playlist…: opens the new playlist.
    #[default]
    New,
    /// "New playlist" inside the picker: adds the picked songs after creating.
    NewInPicker,
    Rename,
}

/// The name field and its only rule: the name cannot be blank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistNameModel {
    pub title: String,
    pub confirm: String,
    pub label: String,
    pub cancel: String,
    /// The field's text when the dialog opened, for a caller that seeds it.
    pub initial_name: String,
    pub name: String,
    pub can_confirm: bool,
}

impl PlaylistNameModel {
    /// The name the app saves, without its surrounding spaces.
    pub fn trimmed_name(&self) -> String {
        self.name.trim().to_owned()
    }
}

/// Builds the new-playlist or rename dialog. `name` is the field's current text.
pub fn build_playlist_name(kind: PlaylistNameKind, initial: &str, name: &str) -> PlaylistNameModel {
    let (title, confirm) = match kind {
        PlaylistNameKind::New => (strings::DIALOG_NAME_PLAYLIST_TITLE, strings::CREATE),
        PlaylistNameKind::NewInPicker => (strings::DIALOG_NEW_PLAYLIST_TITLE, strings::CREATE),
        PlaylistNameKind::Rename => (strings::DIALOG_RENAME_PLAYLIST_TITLE, strings::RENAME),
    };
    PlaylistNameModel {
        title: title.to_owned(),
        confirm: confirm.to_owned(),
        label: strings::DIALOG_PLAYLIST_NAME_LABEL.to_owned(),
        cancel: strings::CANCEL.to_owned(),
        initial_name: initial.to_owned(),
        name: name.to_owned(),
        can_confirm: !name.trim().is_empty(),
    }
}

/// The delete-playlist confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletePlaylistModel {
    pub name: String,
    pub title: String,
    pub body: String,
    pub confirm: String,
    pub cancel: String,
}

/// Builds the dialog's text from the playlist's name.
pub fn build_delete_playlist(name: &str) -> DeletePlaylistModel {
    DeletePlaylistModel {
        name: name.to_owned(),
        title: strings::fmt(strings::DIALOG_DELETE_PLAYLIST_TITLE, &[&name]),
        body: strings::DIALOG_DELETE_PLAYLIST_BODY.to_owned(),
        confirm: strings::DIALOG_DELETE_PLAYLIST_CONFIRM.to_owned(),
        cancel: strings::CANCEL.to_owned(),
    }
}

// ── Add songs ─────────────────────────────────────────────────────────────────

/// One song row in the Add songs dialog. Both tooltips are ready for the kit's icon buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddSongsRow {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub cover: CoverKey,
    pub selected: bool,
    pub add_cd: String,
    pub remove_cd: String,
}

/// The Add songs dialog, with the query already applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddSongsModel {
    pub query: String,
    pub matches: Vec<AddSongsRow>,
    pub playlist_name: Option<String>,
    pub subtitle: String,
    pub title: String,
    pub placeholder: String,
    pub close: String,
}

/// Builds the dialog. A blank query shows every song in library order; otherwise the title and
/// artist together must contain the searchable query, as Kotlin's `rememberAddSongsModel` does.
pub fn build_add_songs(
    library: &Library,
    user: &UserDataSnapshot,
    playlist_id: i64,
    query: &str,
) -> AddSongsModel {
    let playlist = user.playlist(playlist_id);
    let existing: HashSet<&str> = playlist
        .map(|playlist| playlist.track_keys.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let name = playlist.map(|playlist| playlist.name.clone());
    let count = playlist.map_or(0, |playlist| playlist.track_keys.len());
    let needle = title_cleaner::searchable(query);
    let matches = library
        .tracks
        .iter()
        .filter(|track| {
            needle.is_empty()
                || title_cleaner::searchable(&format!("{} {}", track.title, track.artist))
                    .contains(&needle)
        })
        .map(|track| {
            let selected = existing.contains(track.key.as_str());
            AddSongsRow {
                key: track.key.clone(),
                title: track.title.clone(),
                artist: track.artist.clone(),
                cover: CoverKey::Track(track.key.clone()),
                selected,
                add_cd: strings::fmt(strings::ADD_SONGS_ADD_CD, &[&track.title]),
                remove_cd: strings::fmt(strings::ADD_SONGS_REMOVE_CD, &[&track.title]),
            }
        })
        .collect();
    let subtitle = match &name {
        Some(name) => strings::fmt(
            strings::ADD_SONGS_SUBTITLE,
            &[&name, &song_count_text(count as i64)],
        ),
        None => song_count_text(count as i64),
    };
    AddSongsModel {
        query: query.to_owned(),
        matches,
        playlist_name: name,
        subtitle,
        title: strings::ADD_SONGS_TITLE.to_owned(),
        placeholder: strings::ADD_SONGS_PLACEHOLDER.to_owned(),
        close: strings::CLOSE.to_owned(),
    }
}

// ── Song language ─────────────────────────────────────────────────────────────

/// Where the current code came from. Android's picker shows only the code; the store keeps the
/// source alongside it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LanguageSource {
    Manual,
    Imported,
    Guessed,
    #[default]
    Unknown,
}

impl LanguageSource {
    /// Names the store's source id, or `None` for a guess from the library.
    pub fn of(source: Option<&str>) -> Self {
        match source {
            Some(source) if source == crate::services::user_data::SOURCE_MANUAL => Self::Manual,
            Some(source) if source == crate::services::user_data::SOURCE_IMPORTED => Self::Imported,
            Some(_) => Self::Unknown,
            None => Self::Guessed,
        }
    }
}

/// One language row, with the current code checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageChoice {
    pub code: String,
    pub name: String,
    pub selected: bool,
}

/// The song language dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguagePickerModel {
    pub current: Option<String>,
    pub choices: Vec<LanguageChoice>,
    pub song_title: Option<String>,
    pub source: LanguageSource,
    pub title: String,
    pub cancel: String,
}

/// Builds the seven choices in the order Android offers them.
pub fn build_language_picker(
    current: Option<&str>,
    song_title: Option<&str>,
    source: LanguageSource,
) -> LanguagePickerModel {
    LanguagePickerModel {
        current: current.map(str::to_owned),
        choices: language_labels::CHOICES
            .iter()
            .map(|(code, name)| LanguageChoice {
                code: (*code).to_owned(),
                name: (*name).to_owned(),
                selected: Some(*code) == current,
            })
            .collect(),
        song_title: song_title.map(str::to_owned),
        source,
        title: strings::LANGUAGE_PICKER_TITLE.to_owned(),
        cancel: strings::CANCEL.to_owned(),
    }
}

// ── Share ─────────────────────────────────────────────────────────────────────

/// The desktop rows that stand in for Android's share sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareAction {
    Reveal,
    CopyFile,
    SaveCopy,
    CopyImage,
    SaveImage,
}

/// A share dialog row, with its label already resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareRow {
    pub action: ShareAction,
    pub label: String,
}

/// What the share dialog is showing: a song's file or a Recap picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareSubject {
    Song {
        key: String,
        title: String,
        artist: String,
        cover: CoverKey,
        path: PathBuf,
    },
    Image {
        name: String,
    },
}

/// The Share dialog. Android hands the song's file to its share sheet; desktop offers the three
/// file actions, or two picture actions for a Recap card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareModel {
    pub title: String,
    pub subject: ShareSubject,
    pub rows: Vec<ShareRow>,
    pub cancel: String,
}

fn row(action: ShareAction, label: &str) -> ShareRow {
    ShareRow {
        action,
        label: label.to_owned(),
    }
}

/// Builds the song's share dialog from a tracked file.
pub fn build_song_share(track: &Track) -> ShareModel {
    let path = if track.is_external() {
        ExternalTrack::uri_of(&track.key).map_or_else(|| track.path.clone(), PathBuf::from)
    } else {
        track.path.clone()
    };
    let title = if track.is_external() {
        external_name(&track.key)
    } else {
        track.title.clone()
    };
    let artist = if track.is_external() {
        String::new()
    } else {
        track.artist.clone()
    };
    ShareModel {
        title: strings::MENU_SHARE.to_owned(),
        subject: ShareSubject::Song {
            key: track.key.clone(),
            title,
            artist,
            cover: if track.is_external() {
                CoverKey::Path(path.clone())
            } else {
                CoverKey::Track(track.key.clone())
            },
            path,
        },
        rows: vec![
            row(ShareAction::Reveal, strings::DESKTOP_SHARE_REVEAL),
            row(ShareAction::CopyFile, strings::DESKTOP_SHARE_COPY_FILE),
            row(ShareAction::SaveCopy, strings::DESKTOP_SHARE_SAVE_COPY),
        ],
        cancel: strings::CANCEL.to_owned(),
    }
}

/// Builds the picture's share dialog, used by the Recap story.
pub fn build_image_share(name: &str) -> ShareModel {
    ShareModel {
        title: strings::MENU_SHARE.to_owned(),
        subject: ShareSubject::Image {
            name: name.to_owned(),
        },
        rows: vec![
            row(ShareAction::CopyImage, strings::DESKTOP_SHARE_COPY_IMAGE),
            row(ShareAction::SaveImage, strings::DESKTOP_SHARE_SAVE_IMAGE),
        ],
        cancel: strings::CANCEL.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use attic_core::models::{Album, Artist};
    use attic_core::sleep_timer::SleepTimerStatus;

    use super::*;

    fn track(key: &str, media_id: i64) -> Track {
        Track {
            key: key.to_owned(),
            media_id,
            title: format!("Title {key}"),
            artist: "Artist".to_owned(),
            artist_keys: vec!["artist".to_owned()],
            album: Some("Album".to_owned()),
            album_key: Some("album".to_owned()),
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from(format!("/Music/{key}")),
        }
    }

    fn library() -> Library {
        let songs = vec![track("one", 1), track("two", 2), track("three", 3)];
        Library::new(
            songs.clone(),
            vec![Album {
                key: "album".to_owned(),
                name: "Paper Lanterns".to_owned(),
                artist: "Artist".to_owned(),
                artist_key: Some("artist".to_owned()),
                tracks: songs.clone(),
                year: None,
            }],
            vec![Artist {
                key: "artist".to_owned(),
                name: "Artist".to_owned(),
                tracks: songs,
                albums: Vec::new(),
            }],
            Vec::new(),
        )
    }

    #[test]
    fn the_menu_offers_library_items_and_not_external_ones() {
        let library = library();
        let user = UserDataSnapshot::default();
        let song = library.track("one").unwrap().clone();
        let input = TrackMenuInput {
            language: Some("ta"),
            ..Default::default()
        };
        let model = build_track_menu(&song, &library, &user, &PlayerState::default(), &input);
        assert!(model.can_play_next && model.can_start_radio && model.can_toggle_like);
        assert!(model.can_pick_playlist && model.can_pick_language && model.can_share);
        assert!(model.can_go_to_album && model.can_go_to_artist);
        assert_eq!(
            strings::MENU_LANGUAGE.replace("%1$s", "Tamil"),
            model.language_label
        );
        assert_eq!("Paper Lanterns", model.album_name.as_deref().unwrap());
        assert_eq!(Some(CoverKey::Track("one".to_owned())), model.artist_cover);
        assert_eq!(strings::FAVOURITE_ADD, model.like_label);

        let mut external = song.clone();
        external.key = ExternalTrack::key_for("/Downloads/Song.mp3");
        let model = build_track_menu(&external, &library, &user, &PlayerState::default(), &input);
        assert!(model.external);
        assert!(!model.can_play_next && !model.can_share && !model.can_pick_playlist);
        assert!(!model.has_items());
    }

    #[test]
    fn the_menu_offers_queue_removal_and_now_playing_rows() {
        let library = library();
        let song = library.track("two").unwrap().clone();
        let player = PlayerState {
            sleep: SleepTimerStatus {
                choice: SleepChoice::EndOfSong,
                ends_at_elapsed_ms: None,
            },
            ..Default::default()
        };
        let input = TrackMenuInput {
            playlist_id: Some(7),
            from_queue: true,
            from_now_playing: true,
            equaliser: Some(EqualiserMenuInfo {
                on: true,
                pill: EqPill::Song,
                preset_name: "Vocal",
            }),
            ..Default::default()
        };
        let model = build_track_menu(
            &song,
            &library,
            &UserDataSnapshot::default(),
            &player,
            &input,
        );
        assert!(model.in_playlist && model.can_remove_from_playlist && model.remove_from_queue);
        assert_eq!(
            Some("After this song"),
            model
                .sleep_timer
                .as_ref()
                .and_then(|t| t.summary.as_deref())
        );
        let eq = model.equaliser.as_ref().unwrap();
        assert_eq!("This song · Vocal", eq.value);

        let mut external = song.clone();
        external.key = ExternalTrack::key_for("/Downloads/Song.mp3");
        let model = build_track_menu(
            &external,
            &library,
            &UserDataSnapshot::default(),
            &player,
            &input,
        );
        assert!(model.remove_from_queue && model.sleep_timer.is_some());
        assert!(!model.can_remove_from_playlist);
        assert!(model.has_items());
    }

    #[test]
    fn sleep_summaries_round_up_and_fade_to_under_a_minute() {
        assert_eq!(None, sleep_timer_summary(SleepChoice::Off, Some(120_000)));
        assert_eq!(
            Some("After this song".to_owned()),
            sleep_timer_summary(SleepChoice::EndOfSong, None)
        );
        assert_eq!(None, sleep_timer_summary(SleepChoice::Minutes15, None));
        assert_eq!(
            Some("Less than a minute left".to_owned()),
            sleep_timer_summary(SleepChoice::Minutes15, Some(59_999))
        );
        assert_eq!(
            Some("12 min left".to_owned()),
            sleep_timer_summary(SleepChoice::Minutes15, Some(660_001))
        );
        let dialog = build_sleep_timer_dialog(
            &SleepTimerStatus {
                choice: SleepChoice::Minutes30,
                ends_at_elapsed_ms: Some(2_000_000),
            },
            1_000_000,
        );
        assert_eq!(6, dialog.choices.len());
        assert_eq!(SleepChoice::Minutes30, dialog.choices[1].choice);
        assert!(dialog.choices[1].selected);
        assert_eq!("30 minutes", dialog.choices[1].label);
        assert_eq!(Some("17 min left".to_owned()), dialog.summary);
    }

    #[test]
    fn the_picker_marks_playlists_that_hold_every_song() {
        let library = library();
        let mut user = UserDataSnapshot::default();
        user.playlists
            .push(crate::services::user_data::UserPlaylist {
                id: 9,
                name: "Long drive".to_owned(),
                track_keys: vec!["one".to_owned(), "two".to_owned()],
            });
        let keys = vec!["one".to_owned(), "two".to_owned()];
        let model = build_playlist_picker(&library, &user, &keys, false);
        assert_eq!("2 songs", model.subtitle);
        assert!(model.playlists[0].already_in);
        assert_eq!("2 songs", model.playlists[0].count_label);
        // Both songs are on one album, so the mosaic holds one cover.
        assert_eq!(
            vec![CoverKey::Track("one".to_owned())],
            model.playlists[0].covers
        );
        let one = build_playlist_picker(&library, &user, &keys[..1], false);
        assert_eq!("Title one", one.subtitle);
        assert!(one.playlists[0].already_in);
        let three = build_playlist_picker(&library, &user, &["three".to_owned()], false);
        assert!(!three.playlists[0].already_in);
    }

    #[test]
    fn name_and_delete_dialogs_resolve_their_text() {
        let blank = build_playlist_name(PlaylistNameKind::New, "", "   ");
        assert!(!blank.can_confirm);
        let named = build_playlist_name(PlaylistNameKind::Rename, "Old", "  New  ");
        assert_eq!("Rename playlist", named.title);
        assert_eq!("Rename", named.confirm);
        assert!(named.can_confirm);
        assert_eq!("New", named.trimmed_name());
        let picker = build_playlist_name(PlaylistNameKind::NewInPicker, "", "");
        assert_eq!("New playlist", picker.title);
        let delete = build_delete_playlist("Long drive");
        assert_eq!("Delete Long drive?", delete.title);
        assert_eq!("Delete playlist", delete.confirm);
    }

    #[test]
    fn add_songs_filters_by_title_and_artist_and_marks_existing() {
        let library = library();
        let mut user = UserDataSnapshot::default();
        user.playlists
            .push(crate::services::user_data::UserPlaylist {
                id: 4,
                name: "Long drive".to_owned(),
                track_keys: vec!["one".to_owned()],
            });
        let all = build_add_songs(&library, &user, 4, "");
        assert_eq!(3, all.matches.len());
        assert_eq!("Long drive, 1 song", all.subtitle);
        assert!(all.matches[0].selected);
        assert_eq!("Add Title two", all.matches[1].add_cd);
        assert_eq!("Remove Title one", all.matches[0].remove_cd);
        let filtered = build_add_songs(&library, &user, 4, "Title two");
        assert_eq!(1, filtered.matches.len());
        assert_eq!("two", filtered.matches[0].key);
    }

    #[test]
    fn the_language_dialog_checks_the_current_code() {
        let model = build_language_picker(
            Some("ta"),
            Some("Iravu Rail"),
            LanguageSource::of(Some(crate::services::user_data::SOURCE_MANUAL)),
        );
        assert_eq!(7, model.choices.len());
        assert_eq!("ta", model.choices[0].code);
        assert!(model.choices[0].selected);
        assert_eq!("Tamil", model.choices[0].name);
        assert_eq!(LanguageSource::Manual, model.source);
        assert_eq!("Iravu Rail", model.song_title.as_deref().unwrap());
        let unknown = build_language_picker(None, None, LanguageSource::Unknown);
        assert!(unknown.choices.iter().all(|choice| !choice.selected));
        assert_eq!(LanguageSource::Guessed, LanguageSource::of(None));
    }

    #[test]
    fn share_dialogs_offer_desktop_actions() {
        let library = library();
        let share = build_song_share(library.track("one").unwrap());
        assert_eq!(
            vec![
                ShareAction::Reveal,
                ShareAction::CopyFile,
                ShareAction::SaveCopy
            ],
            share.rows.iter().map(|row| row.action).collect::<Vec<_>>()
        );
        assert_eq!("Show in folder", share.rows[0].label);
        let ShareSubject::Song { path, .. } = share.subject else {
            panic!("expected a song");
        };
        assert_eq!(PathBuf::from("/Music/one"), path);
        let image = build_image_share("attic-recap-intro-100.png");
        assert_eq!(
            vec![ShareAction::CopyImage, ShareAction::SaveImage],
            image.rows.iter().map(|row| row.action).collect::<Vec<_>>()
        );
        assert_eq!(
            ShareSubject::Image {
                name: "attic-recap-intro-100.png".to_owned()
            },
            image.subject
        );
    }
}
