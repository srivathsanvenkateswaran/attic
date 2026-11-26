//! The pure part of `EqualiserStore.kt`: the immutable state and the rule for resolving a song's
//! curve. The coroutines, Room and settings writes are storage work and are not ported here.

use std::collections::HashMap;

use attic_core::records::{EQ_SCOPE_ALBUM, EQ_SCOPE_SONG};

use crate::eq::EqCurve;

/// Where a song's curve comes from, in the order they are looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqScope {
    Song,
    Album,
    Default,
}

/// A curve and where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedEq {
    pub curve: EqCurve,
    pub scope: EqScope,
}

/// Something a curve can be saved for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EqTarget {
    Song(String),
    Album(String),
    Default,
}

/// One saved row, as read from storage. The scope is [`EQ_SCOPE_SONG`] or [`EQ_SCOPE_ALBUM`];
/// anything else is dropped by [`EqualiserState::from_rows`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqSettingRow {
    pub scope: String,
    pub key: String,
    pub gains: String,
}

/// Everything the equaliser holds, as one immutable value.
#[derive(Debug, Clone, PartialEq)]
pub struct EqualiserState {
    pub on: bool,
    pub default: EqCurve,
    pub songs: HashMap<String, EqCurve>,
    pub albums: HashMap<String, EqCurve>,
}

impl EqualiserState {
    /// Off, flat, with no per-song or per-album curves.
    pub fn empty() -> Self {
        Self {
            on: false,
            default: EqCurve::FLAT,
            songs: HashMap::new(),
            albums: HashMap::new(),
        }
    }

    /// The curve `track_key` plays with: its own, else its album's, else the default. This is the
    /// whole rule; the playback thread, the sheet and the Now Playing indicator all ask it.
    pub fn resolve(&self, track_key: Option<&str>, album_key: Option<&str>) -> ResolvedEq {
        if let Some(curve) = track_key.and_then(|key| self.songs.get(key)) {
            return ResolvedEq {
                curve: *curve,
                scope: EqScope::Song,
            };
        }
        if let Some(curve) = album_key.and_then(|key| self.albums.get(key)) {
            return ResolvedEq {
                curve: *curve,
                scope: EqScope::Album,
            };
        }
        ResolvedEq {
            curve: self.default,
            scope: EqScope::Default,
        }
    }

    /// The curve saved for `target`, or `None` when a song or album has no setting of its own.
    pub fn curve_of(&self, target: &EqTarget) -> Option<EqCurve> {
        match target {
            EqTarget::Song(key) => self.songs.get(key).copied(),
            EqTarget::Album(key) => self.albums.get(key).copied(),
            EqTarget::Default => Some(self.default),
        }
    }

    /// Builds the maps from saved rows, dropping any whose curve can't be read or whose scope is
    /// not one of the two the equaliser uses.
    pub fn from_rows(on: bool, default: EqCurve, rows: &[EqSettingRow]) -> Self {
        let mut songs = HashMap::new();
        let mut albums = HashMap::new();
        for row in rows {
            let Some(curve) = EqCurve::decode(Some(&row.gains)) else {
                continue;
            };
            match row.scope.as_str() {
                EQ_SCOPE_SONG => {
                    songs.insert(row.key.clone(), curve);
                }
                EQ_SCOPE_ALBUM => {
                    albums.insert(row.key.clone(), curve);
                }
                _ => {}
            }
        }
        Self {
            on,
            default,
            songs,
            albums,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::presets;

    fn state() -> EqualiserState {
        EqualiserState {
            on: true,
            default: presets::preset_by_id(presets::LOUDNESS).unwrap().curve,
            songs: HashMap::from([(
                "Music/Monsoon/01 Rain.mp3".to_string(),
                presets::preset_by_id(presets::VOCAL).unwrap().curve,
            )]),
            albums: HashMap::from([(
                "monsoon tapes|kavya".to_string(),
                presets::preset_by_id(presets::BASS_BOOST).unwrap().curve,
            )]),
        }
    }

    #[test]
    fn a_songs_own_curve_comes_first() {
        let resolved = state().resolve(
            Some("Music/Monsoon/01 Rain.mp3"),
            Some("monsoon tapes|kavya"),
        );
        assert_eq!(
            presets::preset_by_id(presets::VOCAL).unwrap().curve,
            resolved.curve
        );
        assert_eq!(EqScope::Song, resolved.scope);
    }

    #[test]
    fn then_its_albums() {
        let resolved = state().resolve(
            Some("Music/Monsoon/02 Tide.mp3"),
            Some("monsoon tapes|kavya"),
        );
        assert_eq!(
            presets::preset_by_id(presets::BASS_BOOST).unwrap().curve,
            resolved.curve
        );
        assert_eq!(EqScope::Album, resolved.scope);
    }

    #[test]
    fn then_the_default() {
        let state = state();
        for (track, album) in [
            (Some("Music/Other.mp3"), Some("night bus|")),
            (Some("Music/Other.mp3"), None),
            (None, None),
        ] {
            let resolved = state.resolve(track, album);
            assert_eq!(
                presets::preset_by_id(presets::LOUDNESS).unwrap().curve,
                resolved.curve
            );
            assert_eq!(EqScope::Default, resolved.scope);
        }
    }

    #[test]
    fn removing_the_songs_curve_falls_back_to_the_album() {
        let mut after = state();
        after.songs.remove("Music/Monsoon/01 Rain.mp3");
        assert_eq!(
            EqScope::Album,
            after
                .resolve(
                    Some("Music/Monsoon/01 Rain.mp3"),
                    Some("monsoon tapes|kavya")
                )
                .scope
        );
    }

    #[test]
    fn saved_rows_are_sorted_into_songs_and_albums_and_bad_ones_dropped() {
        let song = presets::preset_by_id(presets::VOCAL).unwrap();
        let album = presets::preset_by_id(presets::BASS_BOOST).unwrap();
        let rows = [
            EqSettingRow {
                scope: EQ_SCOPE_SONG.to_string(),
                key: "a.mp3".to_string(),
                gains: song.curve.encode(),
            },
            EqSettingRow {
                scope: EQ_SCOPE_ALBUM.to_string(),
                key: "a.mp3".to_string(),
                gains: album.curve.encode(),
            },
            EqSettingRow {
                scope: EQ_SCOPE_SONG.to_string(),
                key: "b.mp3".to_string(),
                gains: "not a curve".to_string(),
            },
            EqSettingRow {
                scope: "folder".to_string(),
                key: "Music/".to_string(),
                gains: song.curve.encode(),
            },
        ];
        let built = EqualiserState::from_rows(false, EqCurve::FLAT, &rows);
        assert_eq!(
            HashMap::from([("a.mp3".to_string(), song.curve)]),
            built.songs
        );
        assert_eq!(
            HashMap::from([("a.mp3".to_string(), album.curve)]),
            built.albums
        );
    }
}
