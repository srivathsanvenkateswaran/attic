//! Port of `ui/model/EqualiserModel.kt`: the editor, the Now Playing dialog, the track-menu row,
//! the pill's scope and the Settings page that lists songs and albums with their own setting.
//!
//! The Android row that opens the phone's own equaliser panel is left out: a desktop has none.
//! Saving, clearing and choosing presets are app actions; the model carries the values and names
//! those actions need, not the actions themselves.

use attic_audio::eq::{
    EqBands, EqCurve, EqPreset, EqResponse, EqScope, EqTarget, EqualiserState, presets,
};
use attic_core::models::{Library, Track};
use attic_core::strings;
use attic_core::strings::fmt;

use crate::services::equaliser::UserPreset;

use super::count;

/// One preset chip. `key` is a built-in id, or `user:<id>` for one of the person's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqPresetChip {
    pub key: String,
    pub name: String,
    pub user_id: Option<i64>,
}

impl EqPresetChip {
    pub fn is_user(&self) -> bool {
        self.user_id.is_some()
    }
}

/// The preset dialog that is open, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EqPresetDialog {
    /// "Save as preset": names the curve now shown.
    Save,
    Rename {
        id: i64,
        name: String,
    },
    Delete {
        id: i64,
        name: String,
    },
}

/// What an editor draws. The user's presets come first, oldest first, then the built-ins; "Custom"
/// and "Save as preset" are the screen's own chips, shown when `selected` is none.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualiserEditorState {
    /// Off: nothing is applied, but every control still works and turns the equaliser on.
    pub on: bool,
    pub curve: EqCurve,
    pub presets: Vec<EqPresetChip>,
    pub selected: Option<EqPresetChip>,
    pub dialog: Option<EqPresetDialog>,
}

impl EqualiserEditorState {
    /// The name the curve goes by in lists and menus.
    pub fn preset_name(&self, custom_name: &str) -> String {
        self.selected
            .as_ref()
            .map_or_else(|| custom_name.to_owned(), |chip| chip.name.clone())
    }

    /// Whether `name` belongs to another preset already, ignoring case and edge spaces.
    /// `except_id` is the preset being renamed, which may keep its own name.
    pub fn name_taken(&self, name: &str, except_id: Option<i64>) -> bool {
        let wanted = name.trim().to_lowercase();
        self.presets
            .iter()
            .any(|chip| chip.user_id != except_id && chip.name.trim().to_lowercase() == wanted)
    }
}

/// Inputs for [`build_editor`].
#[derive(Debug, Clone)]
pub struct EditorInput<'a> {
    pub on: bool,
    pub curve: EqCurve,
    pub user_presets: &'a [UserPreset],
    pub dialog: Option<EqPresetDialog>,
}

fn user_key(id: i64) -> String {
    format!("user:{id}")
}

/// The chips in display order, each with the curve it stands for.
fn chips_with_curves(user: &[UserPreset]) -> Vec<(EqPresetChip, EqCurve)> {
    let mut chips: Vec<(EqPresetChip, EqCurve)> = user
        .iter()
        .map(|preset| {
            (
                EqPresetChip {
                    key: user_key(preset.id),
                    name: preset.name.clone(),
                    user_id: Some(preset.id),
                },
                preset.curve,
            )
        })
        .collect();
    chips.extend(presets().iter().map(|preset| {
        (
            EqPresetChip {
                key: preset.id.clone(),
                name: preset_name_of_id(&preset.id).to_owned(),
                user_id: None,
            },
            preset.curve,
        )
    }));
    chips
}

/// The name of a built-in preset.
pub fn preset_name_of_id(id: &str) -> &'static str {
    attic_audio::eq::name_of(id)
}

/// The chip `curve` is, or none when it is a custom curve. Built-ins are checked first.
pub fn selected_chip(curve: EqCurve, user: &[UserPreset]) -> Option<EqPresetChip> {
    let own: Vec<EqPreset> = user
        .iter()
        .map(|preset| EqPreset {
            id: user_key(preset.id),
            curve: preset.curve,
        })
        .collect();
    let matched = attic_audio::eq::match_curve(&curve, &own)?;
    chips_with_curves(user)
        .into_iter()
        .find(|(chip, _)| chip.key == matched.id)
        .map(|(chip, _)| chip)
}

/// The name a curve goes by in a list or menu row.
pub fn preset_name_of(curve: EqCurve, user: &[UserPreset]) -> String {
    selected_chip(curve, user)
        .map(|chip| chip.name)
        .unwrap_or_else(|| strings::EQUALISER_PRESET_CUSTOM.to_owned())
}

/// Builds the editor for whatever setting the screen is showing.
pub fn build_editor(input: &EditorInput<'_>) -> EqualiserEditorState {
    EqualiserEditorState {
        on: input.on,
        curve: input.curve,
        presets: chips_with_curves(input.user_presets)
            .into_iter()
            .map(|(chip, _)| chip)
            .collect(),
        selected: selected_chip(input.curve, input.user_presets),
        dialog: input.dialog.clone(),
    }
}

/// What removing a song's or album's own setting leads to, which decides the button's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqRemoval {
    /// The song's own setting goes and it plays with the default.
    SongToDefault,
    /// The song's own setting goes and its album's takes over.
    SongToAlbum,
    /// The album's setting goes.
    AlbumToDefault,
}

/// The Now Playing dialog's state.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualiserSheetState {
    pub editor: EqualiserEditorState,
    /// Which setting the song plays with, and so which one the dialog changes.
    pub scope: EqScope,
    pub song_title: String,
    pub album_name: Option<String>,
    /// The library key, for the cover beside an own setting.
    pub key: String,
    pub can_save_for_song: bool,
    pub can_save_for_album: bool,
    pub removal: Option<EqRemoval>,
}

/// Inputs for [`build_sheet`]. The editor is built by the caller because it holds dialog state.
#[derive(Debug, Clone)]
pub struct SheetInput<'a> {
    pub editor: EqualiserEditorState,
    pub track: &'a Track,
    pub library: &'a Library,
    pub state: &'a EqualiserState,
}

/// Builds the equaliser for the song that is playing.
pub fn build_sheet(input: &SheetInput<'_>) -> EqualiserSheetState {
    let track = input.track;
    let album_key = track
        .album_key
        .as_deref()
        .filter(|key| input.library.album_by_key.contains_key(*key));
    let resolved = input.state.resolve(Some(&track.key), album_key);
    let removal = match resolved.scope {
        EqScope::Song => Some(
            album_key
                .filter(|key| input.state.albums.contains_key(*key))
                .map_or(EqRemoval::SongToDefault, |_| EqRemoval::SongToAlbum),
        ),
        EqScope::Album => Some(EqRemoval::AlbumToDefault),
        EqScope::Default => None,
    };
    EqualiserSheetState {
        editor: input.editor.clone(),
        scope: resolved.scope,
        song_title: track.title.clone(),
        album_name: album_key
            .and_then(|key| input.library.album_by_key.get(key))
            .map(|index| input.library.albums[*index].name.clone()),
        key: track.key.clone(),
        can_save_for_song: resolved.scope != EqScope::Song,
        can_save_for_album: album_key.is_some() && resolved.scope == EqScope::Default,
        removal,
    }
}

/// The equaliser as the track menu's row shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualiserMenuState {
    pub on: bool,
    pub scope: EqScope,
    pub preset_name: String,
}

/// The menu row's second line: "Off", the default's preset, or "This song · Vocal".
pub fn equaliser_summary(state: &EqualiserMenuState) -> String {
    if !state.on {
        return strings::EQUALISER_OFF.to_owned();
    }
    match state.scope {
        EqScope::Song => fmt(strings::EQUALISER_STATE_SONG, &[&state.preset_name]),
        EqScope::Album => fmt(strings::EQUALISER_STATE_ALBUM, &[&state.preset_name]),
        EqScope::Default => state.preset_name.clone(),
    }
}

/// Inputs for [`build_menu_state`].
#[derive(Debug, Clone)]
pub struct MenuInput<'a> {
    pub state: &'a EqualiserState,
    pub user_presets: &'a [UserPreset],
    pub track: &'a Track,
    pub library: &'a Library,
}

/// The menu row's state for a song.
pub fn build_menu_state(input: &MenuInput<'_>) -> EqualiserMenuState {
    let track = input.track;
    let album_key = track
        .album_key
        .as_deref()
        .filter(|key| input.library.album_by_key.contains_key(*key));
    let resolved = input.state.resolve(Some(&track.key), album_key);
    EqualiserMenuState {
        on: input.state.on,
        scope: resolved.scope,
        preset_name: preset_name_of(resolved.curve, input.user_presets),
    }
}

/// Song or Album while Now Playing shows its equaliser indicator, `None` otherwise.
pub fn indicator(state: &EqualiserState, track: Option<&Track>) -> Option<EqScope> {
    let track = track?;
    if !state.on {
        return None;
    }
    let scope = state
        .resolve(Some(&track.key), track.album_key.as_deref())
        .scope;
    (scope != EqScope::Default).then_some(scope)
}

/// A song or album with its own setting, as the Settings page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqOwnRow {
    pub target: EqTarget,
    /// The library key, which the screen uses to ask for a cover.
    pub key: String,
    pub title: String,
    pub subtitle: String,
    /// The preset the setting is, or "Custom".
    pub preset: String,
}

/// The Settings page's state.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualiserPageState {
    /// Always the default.
    pub editor: EqualiserEditorState,
    /// Sorted by title, ignoring case. Rows for things no longer in the library are left out.
    pub albums: Vec<EqOwnRow>,
    pub songs: Vec<EqOwnRow>,
}

/// Inputs for [`build_page`].
#[derive(Debug, Clone)]
pub struct PageInput<'a> {
    pub state: &'a EqualiserState,
    pub user_presets: &'a [UserPreset],
    pub library: &'a Library,
    pub dialog: Option<EqPresetDialog>,
}

/// Builds Settings › Playback › Equaliser.
pub fn build_page(input: &PageInput<'_>) -> EqualiserPageState {
    let editor = build_editor(&EditorInput {
        on: input.state.on,
        curve: input.state.default,
        user_presets: input.user_presets,
        dialog: input.dialog.clone(),
    });
    let mut albums: Vec<EqOwnRow> = input
        .state
        .albums
        .iter()
        .filter_map(|(key, curve)| {
            let album = input
                .library
                .album_by_key
                .get(key)
                .map(|index| &input.library.albums[*index])?;
            Some(EqOwnRow {
                target: EqTarget::Album(key.clone()),
                key: key.clone(),
                title: album.name.clone(),
                subtitle: album.artist.clone(),
                preset: preset_name_of(*curve, input.user_presets),
            })
        })
        .collect();
    let mut songs: Vec<EqOwnRow> = input
        .state
        .songs
        .iter()
        .filter_map(|(key, curve)| {
            let track = input
                .library
                .track_by_key
                .get(key)
                .map(|index| &input.library.tracks[*index])?;
            Some(EqOwnRow {
                target: EqTarget::Song(key.clone()),
                key: key.clone(),
                title: track.title.clone(),
                subtitle: track.artist.clone(),
                preset: preset_name_of(*curve, input.user_presets),
            })
        })
        .collect();
    let by_title = |a: &EqOwnRow, b: &EqOwnRow| a.title.to_lowercase().cmp(&b.title.to_lowercase());
    albums.sort_by(by_title);
    songs.sort_by(by_title);
    EqualiserPageState {
        editor,
        albums,
        songs,
    }
}

/// The Settings › Playback row's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualiserSettingsRow {
    pub on: bool,
    /// The default's preset name, or "Custom".
    pub preset_name: String,
    /// Songs and albums with their own setting that are still in the library.
    pub own_songs: usize,
    pub own_albums: usize,
}

/// Inputs for [`build_settings_row`].
#[derive(Debug, Clone)]
pub struct SettingsRowInput<'a> {
    pub state: &'a EqualiserState,
    pub user_presets: &'a [UserPreset],
    pub library: &'a Library,
}

/// Builds the equaliser row from the player's state and the library.
pub fn build_settings_row(input: &SettingsRowInput<'_>) -> EqualiserSettingsRow {
    EqualiserSettingsRow {
        on: input.state.on,
        preset_name: preset_name_of(input.state.default, input.user_presets),
        own_songs: input
            .state
            .songs
            .keys()
            .filter(|key| input.library.track_by_key.contains_key(*key))
            .count(),
        own_albums: input
            .state
            .albums
            .keys()
            .filter(|key| input.library.album_by_key.contains_key(*key))
            .count(),
    }
}

/// The row's value line: "Off" or the default's preset name.
pub fn equaliser_row_value(row: &EqualiserSettingsRow) -> String {
    if row.on {
        row.preset_name.clone()
    } else {
        strings::EQUALISER_OFF.to_owned()
    }
}

/// "With their own setting: 4 songs, 2 albums", or none when nothing has its own.
pub fn equaliser_own_summary(row: &EqualiserSettingsRow) -> Option<String> {
    let songs = fmt(
        strings::song_count(row.own_songs as i64),
        &[&count(row.own_songs)],
    );
    let albums = fmt(
        strings::album_count(row.own_albums as i64),
        &[&count(row.own_albums)],
    );
    let counts = match (row.own_songs, row.own_albums) {
        (0, 0) => return None,
        (0, _) => albums,
        (_, 0) => songs,
        _ => fmt(strings::SETTINGS_EQUALISER_OWN_BOTH, &[&songs, &albums]),
    };
    Some(fmt(strings::SETTINGS_EQUALISER_OWN, &[&counts]))
}

/// What drawing ten bands needs, without reaching into the audio engine.
pub struct EqualiserBands;

impl EqualiserBands {
    pub const COUNT: usize = EqBands::COUNT;
    pub const MIN_DB: f32 = EqBands::MIN_DB;
    pub const MAX_DB: f32 = EqBands::MAX_DB;

    /// "31", "62" … "16k", under the sliders.
    pub fn labels() -> Vec<String> {
        EqBands::LABELS
            .iter()
            .map(|label| (*label).to_owned())
            .collect()
    }

    /// The drawing's x axis: ten octaves on a log scale, each band centred in its tenth.
    pub fn from_hz() -> f64 {
        EqBands::FREQUENCIES_HZ[0] / 2.0_f64.sqrt()
    }

    pub fn to_hz() -> f64 {
        EqBands::FREQUENCIES_HZ[Self::COUNT - 1] * 2.0_f64.sqrt()
    }

    /// The real response of one gain per band at `points` frequencies spread along the drawing's
    /// width, without the pre-gain. `None` for an impossible point count.
    pub fn response(gains_db: &[f32], points: usize) -> Option<Vec<f32>> {
        let gains: Vec<f32> = gains_db
            .iter()
            .map(|gain| gain.clamp(Self::MIN_DB, Self::MAX_DB))
            .collect();
        let curve = EqCurve::from_slice(&gains)?;
        EqResponse::with_options(&curve, 48_000, points, Self::from_hz(), Self::to_hz())
            .map(|response| response.gains_db)
    }

    /// The x of band `index`'s centre as a fraction of the drawing's width.
    pub fn centre(index: usize) -> Option<f32> {
        (index < Self::COUNT).then(|| (index as f32 + 0.5) / Self::COUNT as f32)
    }

    /// The value as the bubble says it, with a true minus: "+4", "−2.5", "0".
    pub fn format_db(gain_db: f32) -> String {
        let rounded = (gain_db * 2.0).round() / 2.0;
        if rounded.abs() < 0.25 {
            return "0".to_owned();
        }
        let magnitude = if rounded.fract() == 0.0 {
            (rounded.abs() as i32).to_string()
        } else {
            let text = format!("{:.1}", rounded.abs());
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        if rounded > 0.0 {
            format!("+{magnitude}")
        } else {
            format!("\u{2212}{magnitude}")
        }
    }

    /// A band's accessible name: "31 Hz", "1 kHz".
    pub fn describe(index: usize) -> Option<String> {
        let hz = EqBands::FREQUENCIES_HZ.get(index).copied()?;
        if hz >= 1_000.0 {
            let k = hz / 1_000.0;
            let value = if k.fract() == 0.0 {
                (k as i32).to_string()
            } else {
                k.to_string()
            };
            Some(fmt(strings::EQUALISER_KHZ, &[&value]))
        } else {
            Some(fmt(strings::EQUALISER_HZ, &[&(hz as i32).to_string()]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(id: &str, name: &str, gains: [f32; 10]) -> UserPreset {
        UserPreset {
            id: 7,
            name: name.to_owned(),
            curve: if id == "custom" {
                EqCurve::new(gains)
            } else {
                attic_audio::eq::preset_by_id(id).unwrap().curve
            },
        }
    }

    #[test]
    fn values_carry_their_sign_and_a_true_minus() {
        assert_eq!("+4", EqualiserBands::format_db(4.0));
        assert_eq!("−2.5", EqualiserBands::format_db(-2.5));
        assert_eq!("0", EqualiserBands::format_db(0.0));
        assert_eq!("0", EqualiserBands::format_db(-0.1));
        assert_eq!("+12", EqualiserBands::format_db(12.0));
    }

    #[test]
    fn each_band_sits_in_the_middle_of_its_tenth() {
        assert_eq!(Some(0.05), EqualiserBands::centre(0));
        assert_eq!(Some(0.95), EqualiserBands::centre(9));
        assert_eq!(None, EqualiserBands::centre(10));
    }

    #[test]
    fn the_response_is_flat_at_zero_and_peaks_at_a_boosted_band() {
        let flat = EqualiserBands::response(&[0.0; 10], 96).unwrap();
        assert!(flat.iter().all(|gain| gain.abs() < 1e-3));
        let mut gains = [0.0; 10];
        gains[5] = 6.0;
        let response = EqualiserBands::response(&gains, 100).unwrap();
        assert!((response[55] - 6.0).abs() < 0.3, "{}", response[55]);
        assert_eq!(None, EqualiserBands::response(&[0.0; 9], 96));
    }

    #[test]
    fn chips_put_the_users_first_and_choose_a_matching_built_in() {
        let own = [preset("custom", "My curve", [1.0; 10])];
        let editor = build_editor(&EditorInput {
            on: true,
            curve: EqCurve::FLAT,
            user_presets: &own,
            dialog: None,
        });
        assert_eq!(12, editor.presets.len());
        assert_eq!("user:7", editor.presets[0].key);
        assert!(editor.presets[0].is_user());
        assert_eq!(strings::EQUALISER_PRESET_FLAT, editor.presets[1].name);
        assert_eq!(
            strings::EQUALISER_PRESET_FLAT,
            editor.selected.unwrap().name
        );
    }

    #[test]
    fn a_curve_with_no_preset_is_custom_and_names_are_checked_without_spaces_or_case() {
        let own = [preset("custom", "My curve", [1.0; 10])];
        let editor = build_editor(&EditorInput {
            on: false,
            curve: EqCurve::new([1.25; 10]),
            user_presets: &own,
            dialog: None,
        });
        assert!(editor.selected.is_none());
        assert_eq!("Custom", editor.preset_name("Custom"));
        assert!(editor.name_taken("  MY CURVE ", None));
        assert!(!editor.name_taken("My curve", Some(7)));
        assert_eq!(
            Some(EqPresetDialog::Save),
            build_editor(&EditorInput {
                on: false,
                curve: EqCurve::new([1.25; 10]),
                user_presets: &own,
                dialog: Some(EqPresetDialog::Save),
            })
            .dialog
        );
    }

    #[test]
    fn own_summary_and_row_value_follow_the_switch_and_counts() {
        let row = EqualiserSettingsRow {
            on: true,
            preset_name: "Vocal".to_owned(),
            own_songs: 4,
            own_albums: 2,
        };
        assert_eq!("Vocal", equaliser_row_value(&row));
        assert_eq!(
            Some("With their own setting: 4 songs, 2 albums".to_owned()),
            equaliser_own_summary(&row)
        );
        let off = EqualiserSettingsRow { on: false, ..row };
        assert_eq!("Off", equaliser_row_value(&off));
        assert_eq!(
            None,
            equaliser_own_summary(&EqualiserSettingsRow {
                own_songs: 0,
                own_albums: 0,
                ..off
            })
        );
    }

    #[test]
    fn menu_summary_uses_the_scope() {
        let state = EqualiserMenuState {
            on: true,
            scope: EqScope::Song,
            preset_name: "Vocal".to_owned(),
        };
        assert_eq!("This song · Vocal", equaliser_summary(&state));
        assert_eq!(
            "Off",
            equaliser_summary(&EqualiserMenuState { on: false, ..state })
        );
    }
}
