//! Port of data/backup/BackupRepository.kt: turn the user's data into Android's backup file and
//! merge such a file back in. The file's types, codec and planner live in `attic_core::backup`.
//!
//! Android's cloud copy and its one-shot restore on a new install have no desktop equivalent, so
//! the file the user picks is the only way in and out. Settings and mood-mix picks are part of the
//! file; song analysis is not, because it is rebuilt from the audio.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use attic_core::backup::{
    Backup, BackupEqualiser, BackupInterests, BackupLanguage, BackupLike, BackupListen,
    BackupLyrics, BackupPlay, BackupPlaylist, BackupQueue, BackupReadError, BackupReadReason,
    BackupSettings, ExistingData, ExistingPlaylist, MAX_BYTES, RestoreReport, decode_bytes, encode,
    interests, listen_id, match_songs, plan,
};
use attic_core::records::{EQ_SCOPE_ALBUM, EQ_SCOPE_SONG, PlaylistTrack};
use attic_store::Store;
use attic_store::settings::ThemeMode;
use parking_lot::Mutex;
use thiserror::Error;

/// Something went wrong while writing, reading or restoring a backup.
#[derive(Debug, Error)]
pub enum BackupError {
    /// The file could not be opened or written.
    #[error("backup file: {0}")]
    Io(#[from] std::io::Error),
    /// The file is not a backup this version can use.
    #[error("backup file: {0}")]
    Read(#[from] BackupReadError),
    /// A read or write of the database failed.
    #[error("store: {0}")]
    Store(#[from] attic_store::StoreError),
}

impl BackupError {
    /// The dialog to show when this happened while opening or restoring a file.
    pub fn problem(&self) -> RestoreProblem {
        match self {
            Self::Io(_) => RestoreProblem::CouldNotOpen,
            Self::Read(error) => RestoreProblem::from(error.reason),
            Self::Store(_) => RestoreProblem::Failed,
        }
    }
}

/// Result of an operation on backup files; errors carry the reason for the UI's dialog.
pub type Result<T> = std::result::Result<T, BackupError>;

/// Why a backup could not be read or merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreProblem {
    /// Not JSON, or JSON without the format marker.
    NotABackup,
    /// Written by a newer version of the app.
    TooNew,
    /// Cut short, a field of the wrong type, or a broken gzip stream.
    Damaged,
    /// Larger than any real backup.
    TooLarge,
    /// The file could not be opened.
    CouldNotOpen,
    /// The merge failed.
    Failed,
}

impl From<BackupReadReason> for RestoreProblem {
    fn from(reason: BackupReadReason) -> Self {
        match reason {
            BackupReadReason::NotABackup => Self::NotABackup,
            BackupReadReason::TooNew => Self::TooNew,
            BackupReadReason::Damaged => Self::Damaged,
            BackupReadReason::TooLarge => Self::TooLarge,
        }
    }
}

/// The counts shown in the question before a restore. Android's `BackupSummary`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackupSummary {
    /// When the file was written, in milliseconds since the epoch.
    pub created_at: i64,
    /// Favourites in the file.
    pub likes: i32,
    /// Playlists in the file.
    pub playlists: i32,
    /// Listens with a positive duration, as Android's "plays" count.
    pub plays: i32,
    /// Songs with saved lyrics.
    pub lyrics: i32,
}

impl BackupSummary {
    /// Counts for the file about to be restored.
    pub fn of(backup: &Backup) -> Self {
        Self {
            created_at: backup.created_at,
            likes: count(backup.likes.len()),
            playlists: count(backup.playlists.len()),
            plays: count(
                backup
                    .listens
                    .iter()
                    .filter(|listen| listen.listened_ms > 0)
                    .count(),
            ),
            lyrics: count(backup.lyrics.len()),
        }
    }
}

/// Which songs in a backup found a song in this library, and which did not. The restore dialog
/// shows the counts in [`RestoreReport`]; screens that list missing songs use these names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SongMatches {
    /// Backup keys that matched, by path or by unique file name.
    pub matched: Vec<String>,
    /// Backup keys that found nothing here. Their rows are still restored under the old key.
    pub missing: Vec<String>,
}

impl SongMatches {
    /// Matches the file's songs against the library's keys as the restore planner does.
    pub fn of(backup: &Backup, library_keys: &BTreeSet<String>) -> Self {
        let songs = backup.songs();
        let matches = match_songs(&songs, library_keys);
        let mut found = Self::default();
        for song in songs {
            if matches.contains_key(&song) {
                found.matched.push(song);
            } else {
                found.missing.push(song);
            }
        }
        found
    }
}

/// Backs up and restores the database and settings. Clones share one store and one lock, so two
/// restores cannot interleave. Methods are safe to call from worker threads.
#[derive(Clone)]
pub struct BackupService {
    store: Store,
    app_version: Option<String>,
    lock: Arc<Mutex<()>>,
}

impl BackupService {
    /// Uses `store` for every read and write, and stamps new files with `app_version`.
    pub fn new(store: Store, app_version: Option<String>) -> Self {
        Self {
            store,
            app_version,
            lock: Arc::new(Mutex::new(())),
        }
    }

    /// Everything Android puts in a backup, in the file's own types.
    pub fn export(&self) -> Result<Backup> {
        let curves = self.store.all_eq_settings()?;
        let for_scope = |scope: &str| -> Vec<BackupEqualiser> {
            curves
                .iter()
                .filter(|curve| curve.scope == scope)
                .map(|curve| BackupEqualiser {
                    target: curve.key.clone(),
                    gains: curve.gains.clone(),
                    saved_at: curve.saved_at,
                })
                .collect()
        };
        let likes = self
            .store
            .all_liked()?
            .into_iter()
            .map(|like| BackupLike {
                song: like.track_key,
                liked_at: like.liked_at,
            })
            .collect();
        let tracks = self.store.all_playlist_tracks()?;
        let playlists = self
            .store
            .all_playlists()?
            .into_iter()
            .map(|playlist| BackupPlaylist {
                name: playlist.name,
                created_at: playlist.created_at,
                songs: tracks
                    .iter()
                    .filter(|track| track.playlist_id == playlist.id)
                    .map(|track| track.track_key.clone())
                    .collect(),
            })
            .collect();
        let plays = self
            .store
            .all_history()?
            .into_iter()
            .map(|play| BackupPlay {
                song: play.track_key,
                last_played_at: play.last_played_at,
                play_count: play.play_count,
            })
            .collect();
        let listens = self
            .store
            .all_events()?
            .into_iter()
            .map(|event| BackupListen {
                song: event.track_key,
                started_at: event.started_at,
                listened_ms: event.listened_ms,
                duration_ms: event.duration_ms,
                outcome: event.outcome,
                context: event.context_name,
                radio_cross: event.radio_cross,
            })
            .collect();
        let lyrics = self
            .store
            .all_found_lyrics()?
            .into_iter()
            .map(|row| BackupLyrics {
                song: row.track_key,
                synced: row.synced,
                plain: row.plain,
                instrumental: row.instrumental,
                fetched_at: row.fetched_at,
            })
            .collect();
        let languages = self
            .store
            .stored_languages()?
            .into_iter()
            .map(|row| BackupLanguage {
                song: row.track_key,
                language: row.language,
                source: row.source,
            })
            .collect();
        let queue = self.store.saved_queue()?.map(|queue| BackupQueue {
            songs: split_keys(&queue.queue_keys),
            index: queue.index,
            position_ms: queue.position_ms,
            repeat_mode: queue.repeat_mode,
            shuffle: queue.shuffle,
            base_order: queue.base_keys.as_deref().map(split_keys),
            context: queue.context_name,
            radio_seed: queue.radio_seed,
        });
        let presets = self
            .store
            .all_eq_presets()?
            .into_iter()
            .map(|preset| attic_core::backup::BackupEqualiserPreset {
                name: preset.name,
                gains: preset.gains,
                created_at: preset.created_at,
            })
            .collect();
        let picks = self.store.interests()?;
        let interests = (!picks.is_unset()).then_some(BackupInterests {
            moods: picks.moods,
            genres: picks.genres,
            languages: picks.languages,
            updated_at: picks.updated_at,
        });
        Ok(Backup {
            created_at: now_millis(),
            app_version: self.app_version.clone(),
            settings: Some(BackupSettings {
                theme: Some(self.store.theme_mode()?.as_str().to_owned()),
                // Desktop draws only the Expressive style, and ignores this field on restore.
                ui_style: Some("Expressive".to_owned()),
                autoplay: Some(self.store.autoplay()?),
                equaliser_on: Some(self.store.equaliser_on()?),
                equaliser_default: Some(self.store.equaliser_default()?),
            }),
            likes,
            playlists,
            plays,
            listens,
            lyrics,
            languages,
            queue,
            equaliser_songs: for_scope(EQ_SCOPE_SONG),
            equaliser_albums: for_scope(EQ_SCOPE_ALBUM),
            equaliser_presets: presets,
            interests,
        })
    }

    /// Writes a backup of everything now as plain UTF-8 JSON. The file beside the target is
    /// renamed over it, so replacing a larger backup leaves none of the old file behind.
    pub fn write_to(&self, path: &Path) -> Result<()> {
        let _guard = self.lock.lock();
        let text = encode(&self.export()?);
        let partial = path.with_extension(format!("partial-{}", std::process::id()));
        std::fs::write(&partial, text.as_bytes())?;
        if let Err(error) = std::fs::rename(&partial, path) {
            let _ = std::fs::remove_file(&partial);
            return Err(error.into());
        }
        Ok(())
    }

    /// Reads a plain or gzipped backup file, refusing anything over [`MAX_BYTES`].
    pub fn read_from(&self, path: &Path) -> Result<Backup> {
        if std::fs::metadata(path)?.len() > MAX_BYTES as u64 {
            return Err(BackupReadError::new(BackupReadReason::TooLarge).into());
        }
        Ok(decode_bytes(&std::fs::read(path)?)?)
    }

    /// Merges a backup into the store against the library's keys. Nothing is deleted. Settings
    /// come from the file when `apply_settings` is true; mood-mix picks fill in only where this
    /// install has never saved any. Store's bulk writes each commit on its own, so this serialises
    /// restores rather than wrapping them in one rollback-able transaction.
    pub fn restore(
        &self,
        backup: &Backup,
        library_keys: &BTreeSet<String>,
        apply_settings: bool,
    ) -> Result<RestoreReport> {
        let _guard = self.lock.lock();
        let plan = plan(backup, &self.existing()?, library_keys);
        self.store.insert_liked(&plan.likes)?;
        for new in &plan.new_playlists {
            let id = self.store.insert_playlist(&new.entity)?;
            let tracks = positioned(&new.keys, id);
            self.store.insert_playlist_tracks_if_absent(&tracks)?;
        }
        // A map has no useful order of its own; playlists are merged in id order so that the
        // appended songs land in a predictable place.
        let mut additions: Vec<_> = plan.playlist_additions.iter().collect();
        additions.sort_by_key(|(id, _)| **id);
        for (id, keys) in additions {
            let start = self.store.max_position(*id)?.saturating_add(1);
            let tracks: Vec<_> = keys
                .iter()
                .enumerate()
                .map(|(offset, key)| PlaylistTrack {
                    playlist_id: *id,
                    track_key: key.clone(),
                    position: start.saturating_add(i32::try_from(offset).unwrap_or(i32::MAX)),
                })
                .collect();
            self.store.insert_playlist_tracks_if_absent(&tracks)?;
        }
        self.store.save_history(&plan.history)?;
        self.store.insert_events(&plan.listens)?;
        self.store.save_lyrics_many(&plan.lyrics)?;
        self.store.save_languages(&plan.languages)?;
        if let Some(queue) = plan.queue {
            self.store.save_queue(&queue)?;
        }
        self.store.insert_eq_settings_if_absent(&plan.equaliser)?;
        self.store.insert_eq_presets(&plan.equaliser_presets)?;
        if apply_settings && let Some(settings) = &backup.settings {
            self.apply_settings(settings)?;
        }
        let picks = interests(backup.interests.as_ref(), &self.store.interests()?);
        if let Some(picks) = &picks {
            self.store.set_interests(picks)?;
        }
        let mut report = plan.report;
        report.interests_added = picks.is_some();
        Ok(report)
    }

    /// Reads a file and restores it in one call.
    #[cfg(test)]
    pub fn restore_from(
        &self,
        path: &Path,
        library_keys: &BTreeSet<String>,
        apply_settings: bool,
    ) -> Result<RestoreReport> {
        let backup = self.read_from(path)?;
        self.restore(&backup, library_keys, apply_settings)
    }

    /// Restores against a built library's song keys.
    pub fn restore_library(
        &self,
        backup: &Backup,
        library: &attic_core::Library,
        apply_settings: bool,
    ) -> Result<RestoreReport> {
        self.restore(
            backup,
            &library.track_by_key.keys().cloned().collect(),
            apply_settings,
        )
    }

    /// What the restore must compare the file against: the rows a merge looks at.
    fn existing(&self) -> attic_store::Result<ExistingData> {
        let playlists = self.store.all_playlists()?;
        let tracks = self.store.all_playlist_tracks()?;
        let history = self.store.all_history()?;
        Ok(ExistingData {
            liked_keys: self
                .store
                .all_liked()?
                .into_iter()
                .map(|like| like.track_key)
                .collect(),
            playlists: playlists
                .into_iter()
                .map(|playlist| {
                    let keys = tracks
                        .iter()
                        .filter(|track| track.playlist_id == playlist.id)
                        .map(|track| track.track_key.clone())
                        .collect();
                    ExistingPlaylist {
                        id: playlist.id,
                        name: playlist.name,
                        keys,
                    }
                })
                .collect(),
            history: history
                .into_iter()
                .map(|row| (row.track_key.clone(), row))
                .collect(),
            listen_ids: self
                .store
                .event_starts()?
                .into_iter()
                .map(|event| listen_id(&event.track_key, event.started_at))
                .collect(),
            lyrics_found_keys: self.store.lyrics_found_keys()?.into_iter().collect(),
            language_sources: self
                .store
                .stored_languages()?
                .into_iter()
                .map(|row| (row.track_key, row.source))
                .collect(),
            has_saved_queue: self.store.saved_queue()?.is_some(),
            equaliser_targets: self
                .store
                .all_eq_settings()?
                .into_iter()
                .map(|curve| (curve.scope, curve.key))
                .collect(),
            equaliser_preset_names: self
                .store
                .all_eq_presets()?
                .into_iter()
                .map(|preset| preset.name)
                .collect(),
        })
    }

    fn apply_settings(&self, saved: &BackupSettings) -> Result<()> {
        // A name this version doesn't know is left alone, as Android's firstOrNull does.
        if let Some(theme) = saved.theme.as_deref().and_then(ThemeMode::parse) {
            self.store.set_theme_mode(theme)?;
        }
        if let Some(on) = saved.autoplay {
            self.store.set_autoplay(on)?;
        }
        if let Some(on) = saved.equaliser_on {
            self.store.set_equaliser_on(on)?;
        }
        if let Some(gains) = &saved.equaliser_default {
            self.store.set_equaliser_default(gains)?;
        }
        // `uiStyle` is read and ignored: desktop draws one style.
        Ok(())
    }
}

fn split_keys(text: &str) -> Vec<String> {
    text.split('\n')
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect()
}

fn positioned(keys: &[String], playlist_id: i64) -> Vec<PlaylistTrack> {
    keys.iter()
        .enumerate()
        .map(|(index, key)| PlaylistTrack {
            playlist_id,
            track_key: key.clone(),
            position: i32::try_from(index).unwrap_or(i32::MAX),
        })
        .collect()
}

fn count(value: usize) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn now_millis() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    i64::try_from(elapsed).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use attic_core::records::{
        EQ_SCOPE_ALBUM, EqPreset, EqSetting, History, Liked, ListeningEvent, Lyrics, Playlist,
        SavedQueue, SongLanguage,
    };
    use attic_store::settings::{Interests, TransitionMode};
    use tempfile::tempdir;

    use super::*;

    const KABIRA: &str = "Music/Hindi/Kabira.mp3";
    const VIVA: &str = "Music/English/Viva La Vida.mp3";
    const AARUYIRE: &str = "Music/Tamil/Aaruyire.mp3";
    const GONE: &str = "Music/Other/Gone.mp3";

    fn store() -> Store {
        attic_store::open(Path::new(":memory:")).expect("an in-memory store opens")
    }

    fn library_keys() -> BTreeSet<String> {
        BTreeSet::from([KABIRA.to_owned(), VIVA.to_owned(), AARUYIRE.to_owned()])
    }

    fn service(store: &Store) -> BackupService {
        BackupService::new(store.clone(), Some("1.3.0".to_owned()))
    }

    fn liked(key: &str, at: i64) -> Liked {
        Liked {
            track_key: key.to_owned(),
            liked_at: at,
        }
    }

    fn history(key: &str, at: i64, plays: i32) -> History {
        History {
            track_key: key.to_owned(),
            last_played_at: at,
            play_count: plays,
        }
    }

    fn listen(key: &str, at: i64, heard: i64) -> ListeningEvent {
        ListeningEvent {
            id: 0,
            track_key: key.to_owned(),
            started_at: at,
            listened_ms: heard,
            duration_ms: 200_000,
            outcome: "finished".to_owned(),
            context_name: Some("Late drive".to_owned()),
            radio_cross: false,
        }
    }

    fn lyrics(key: &str, plain: &str, at: i64) -> Lyrics {
        Lyrics {
            track_key: key.to_owned(),
            synced: None,
            plain: Some(plain.to_owned()),
            instrumental: false,
            found: true,
            fetched_at: at,
            source: "lrclib".to_owned(),
        }
    }

    fn fill(store: &Store) {
        store
            .insert_liked(&[liked(KABIRA, 10), liked(VIVA, 20)])
            .unwrap();
        let id = store
            .insert_playlist(&Playlist {
                id: 0,
                name: "Late drive".to_owned(),
                created_at: 5,
            })
            .unwrap();
        store
            .insert_playlist_tracks(&positioned(&[VIVA.to_owned(), KABIRA.to_owned()], id))
            .unwrap();
        store
            .save_history(&[history(KABIRA, 300, 4), history(VIVA, 250, 2)])
            .unwrap();
        store
            .insert_events(&[listen(KABIRA, 100, 180_000), listen(VIVA, 200, 9_000)])
            .unwrap();
        store
            .save_lyrics_many(&[lyrics(KABIRA, "words", 9), lyrics(VIVA, "more words", 8)])
            .unwrap();
        store
            .save_languages(&[
                SongLanguage {
                    track_key: KABIRA.to_owned(),
                    language: "hi".to_owned(),
                    source: "manual".to_owned(),
                },
                SongLanguage {
                    track_key: VIVA.to_owned(),
                    language: "en".to_owned(),
                    source: "manual".to_owned(),
                },
            ])
            .unwrap();
        store
            .save_queue(&SavedQueue {
                queue_keys: format!("{KABIRA}\n{VIVA}"),
                index: 1,
                position_ms: 5_000,
                repeat_mode: 2,
                shuffle: true,
                base_keys: Some(format!("{VIVA}\n{KABIRA}")),
                context_name: Some("Late drive".to_owned()),
                radio_seed: Some(KABIRA.to_owned()),
            })
            .unwrap();
        store
            .save_eq_setting(&EqSetting {
                scope: EQ_SCOPE_SONG.to_owned(),
                key: KABIRA.to_owned(),
                gains: "1,1,1,1,1,1,1,1,1,1".to_owned(),
                saved_at: 11,
            })
            .unwrap();
        store
            .save_eq_setting(&EqSetting {
                scope: EQ_SCOPE_ALBUM.to_owned(),
                key: "monsoon tapes|kavya".to_owned(),
                gains: "2,2,2,2,2,2,2,2,2,2".to_owned(),
                saved_at: 12,
            })
            .unwrap();
        store
            .insert_eq_preset(&EqPreset {
                id: 0,
                name: "Car".to_owned(),
                gains: "3,3,3,3,3,3,3,3,3,3".to_owned(),
                created_at: 13,
            })
            .unwrap();
        store.set_theme_mode(ThemeMode::Light).unwrap();
        store.set_autoplay(false).unwrap();
        store.set_equaliser_on(true).unwrap();
        store.set_equaliser_default("4,4,4,4,4,4,4,4,4,4").unwrap();
        store
            .set_interests(&Interests {
                moods: vec!["chill".to_owned(), "focus".to_owned()],
                genres: vec!["pop".to_owned()],
                languages: vec!["ta".to_owned()],
                updated_at: 14,
            })
            .unwrap();
    }

    // Listening rows get a new id on restore; the id is not part of the file.
    fn listens_without_ids(events: Vec<ListeningEvent>) -> Vec<ListeningEvent> {
        events
            .into_iter()
            .map(|mut event| {
                event.id = 0;
                event
            })
            .collect()
    }

    #[test]
    fn round_trip_restores_every_table_and_setting() {
        let original = store();
        fill(&original);
        let dir = tempdir().unwrap();
        let file = dir.path().join("backup.json");
        service(&original).write_to(&file).unwrap();
        let backup = service(&original).read_from(&file).unwrap();
        assert_eq!(Some("1.3.0".to_owned()), backup.app_version);
        assert_eq!(
            BackupSummary {
                created_at: backup.created_at,
                likes: 2,
                playlists: 1,
                plays: 2,
                lyrics: 2,
            },
            BackupSummary::of(&backup)
        );
        let restored = store();
        let report = service(&restored)
            .restore(&backup, &library_keys(), true)
            .unwrap();
        assert_eq!(2, report.likes_added);
        assert_eq!(1, report.playlists_added);
        assert_eq!(2, report.listens_added);
        assert_eq!(2, report.lyrics_added);
        assert_eq!(2, report.songs_matched);
        assert_eq!(0, report.songs_missing);
        assert!(report.interests_added);

        assert_eq!(original.all_liked().unwrap(), restored.all_liked().unwrap());
        assert_eq!(
            original.all_playlists().unwrap(),
            restored.all_playlists().unwrap()
        );
        assert_eq!(
            original.all_playlist_tracks().unwrap(),
            restored.all_playlist_tracks().unwrap()
        );
        assert_eq!(
            original.all_history().unwrap(),
            restored.all_history().unwrap()
        );
        assert_eq!(
            listens_without_ids(original.all_events().unwrap()),
            listens_without_ids(restored.all_events().unwrap())
        );
        assert_eq!(
            original.all_found_lyrics().unwrap(),
            restored.all_found_lyrics().unwrap()
        );
        assert_eq!(
            original.stored_languages().unwrap(),
            restored.stored_languages().unwrap()
        );
        assert_eq!(
            original.saved_queue().unwrap(),
            restored.saved_queue().unwrap()
        );
        assert_eq!(
            original.all_eq_settings().unwrap(),
            restored.all_eq_settings().unwrap()
        );
        assert_eq!(
            original.all_eq_presets().unwrap(),
            restored.all_eq_presets().unwrap()
        );
        assert_eq!(ThemeMode::Light, restored.theme_mode().unwrap());
        assert!(!restored.autoplay().unwrap());
        assert!(restored.equaliser_on().unwrap());
        assert_eq!("4,4,4,4,4,4,4,4,4,4", restored.equaliser_default().unwrap());
        assert_eq!(original.interests().unwrap(), restored.interests().unwrap());
    }

    #[test]
    fn restore_into_a_store_with_data_keeps_what_is_here() {
        let here = store();
        here.insert_liked(&[liked(KABIRA, 999)]).unwrap();
        let playlist_id = here
            .insert_playlist(&Playlist {
                id: 0,
                name: "late DRIVE".to_owned(),
                created_at: 1,
            })
            .unwrap();
        here.insert_playlist_tracks(&positioned(&[KABIRA.to_owned()], playlist_id))
            .unwrap();
        here.save_history(&[history(KABIRA, 500, 3)]).unwrap();
        here.insert_events(&[listen(KABIRA, 100, 180_000)]).unwrap();
        here.save_lyrics(&lyrics(KABIRA, "kept words", 20)).unwrap();
        here.save_language(&SongLanguage {
            track_key: KABIRA.to_owned(),
            language: "en".to_owned(),
            source: "manual".to_owned(),
        })
        .unwrap();
        here.save_language(&SongLanguage {
            track_key: VIVA.to_owned(),
            language: "fr".to_owned(),
            source: "imported".to_owned(),
        })
        .unwrap();
        here.save_queue(&SavedQueue {
            queue_keys: VIVA.to_owned(),
            index: 0,
            position_ms: 1,
            repeat_mode: 0,
            shuffle: false,
            base_keys: None,
            context_name: None,
            radio_seed: None,
        })
        .unwrap();
        here.save_eq_setting(&EqSetting {
            scope: EQ_SCOPE_SONG.to_owned(),
            key: KABIRA.to_owned(),
            gains: "9,9,9,9,9,9,9,9,9,9".to_owned(),
            saved_at: 99,
        })
        .unwrap();
        here.insert_eq_preset(&EqPreset {
            id: 0,
            name: "car".to_owned(),
            gains: "8,8,8,8,8,8,8,8,8,8".to_owned(),
            created_at: 7,
        })
        .unwrap();
        here.set_interests(&Interests {
            moods: vec!["party".to_owned()],
            genres: Vec::new(),
            languages: Vec::new(),
            updated_at: 6,
        })
        .unwrap();

        let other = store();
        fill(&other);
        let backup = service(&other).export().unwrap();
        let report = service(&here)
            .restore(&backup, &library_keys(), true)
            .unwrap();
        assert_eq!(1, report.likes_added);
        assert_eq!(0, report.playlists_added);
        assert_eq!(1, report.playlists_merged);
        assert_eq!(1, report.listens_added);
        assert_eq!(1, report.lyrics_added);
        assert!(!report.interests_added);

        assert_eq!(
            vec![liked(VIVA, 20), liked(KABIRA, 999)],
            here.all_liked().unwrap()
        );
        assert_eq!(1, here.all_playlists().unwrap().len());
        assert_eq!(
            vec![KABIRA.to_owned(), VIVA.to_owned()],
            here.playlist_keys(playlist_id).unwrap()
        );
        assert_eq!(
            vec![history(KABIRA, 500, 4), history(VIVA, 250, 2),],
            here.all_history().unwrap()
        );
        assert_eq!(2, here.all_events().unwrap().len());
        assert_eq!(
            Some("kept words".to_owned()),
            here.lyrics(KABIRA).unwrap().unwrap().plain
        );
        assert_eq!(
            "more words".to_owned(),
            here.lyrics(VIVA).unwrap().unwrap().plain.unwrap()
        );
        assert_eq!("en", here.stored_language(KABIRA).unwrap().unwrap());
        assert_eq!("en", here.stored_language(VIVA).unwrap().unwrap());
        assert_eq!(
            "manual",
            here.stored_languages()
                .unwrap()
                .iter()
                .find(|row| row.track_key == VIVA)
                .unwrap()
                .source
        );
        assert_eq!(
            VIVA.to_owned(),
            here.saved_queue().unwrap().unwrap().queue_keys
        );
        let curves = here.all_eq_settings().unwrap();
        assert_eq!(2, curves.len());
        assert_eq!(
            "9,9,9,9,9,9,9,9,9,9",
            curves
                .iter()
                .find(|curve| curve.scope == EQ_SCOPE_SONG && curve.key == KABIRA)
                .unwrap()
                .gains
        );
        assert_eq!(1, here.all_eq_presets().unwrap().len());
        assert_eq!("party", here.interests().unwrap().moods[0]);
    }

    #[test]
    fn missing_songs_are_reported_and_kept_under_the_old_key() {
        let here = store();
        let backup = Backup {
            created_at: 1,
            likes: vec![
                BackupLike {
                    song: GONE.to_owned(),
                    liked_at: 1,
                },
                BackupLike {
                    song: AARUYIRE.to_owned(),
                    liked_at: 2,
                },
            ],
            playlists: vec![BackupPlaylist {
                name: "Mixed".to_owned(),
                created_at: 1,
                songs: vec![GONE.to_owned(), KABIRA.to_owned()],
            }],
            ..Default::default()
        };
        let keys = library_keys();
        let matches = SongMatches::of(&backup, &keys);
        assert_eq!(
            vec![KABIRA.to_owned(), AARUYIRE.to_owned()],
            matches.matched
        );
        assert_eq!(vec![GONE.to_owned()], matches.missing);
        let report = service(&here).restore(&backup, &keys, false).unwrap();
        assert_eq!(2, report.songs_matched);
        assert_eq!(1, report.songs_missing);
        assert_eq!(2, report.likes_added);
        let mut liked: HashMap<_, _> = here
            .all_liked()
            .unwrap()
            .into_iter()
            .map(|row| (row.track_key, row.liked_at))
            .collect();
        assert_eq!(Some(1), liked.remove(GONE));
        assert_eq!(Some(2), liked.remove(AARUYIRE));
        assert!(liked.is_empty());
        assert_eq!(
            vec![GONE.to_owned(), KABIRA.to_owned()],
            here.playlist_keys(here.all_playlists().unwrap()[0].id)
                .unwrap()
        );
    }

    #[test]
    fn a_corrupt_file_reports_why_and_changes_nothing() {
        let here = store();
        here.insert_liked(&[liked(KABIRA, 1)]).unwrap();
        let dir = tempdir().unwrap();
        let file = dir.path().join("bad.json");
        std::fs::write(&file, b"not a backup").unwrap();
        let error = service(&here)
            .restore_from(&file, &library_keys(), true)
            .unwrap_err();
        assert_eq!(RestoreProblem::NotABackup, error.problem());
        assert_eq!(vec![liked(KABIRA, 1)], here.all_liked().unwrap());

        std::fs::write(
            &file,
            r#"{"format":"attic-backup","schemaVersion":9,"createdAt":1}"#,
        )
        .unwrap();
        assert_eq!(
            RestoreProblem::TooNew,
            service(&here)
                .restore_from(&file, &library_keys(), true)
                .unwrap_err()
                .problem()
        );
        std::fs::write(
            &file,
            r#"{"format":"attic-backup","schemaVersion":3,"createdAt":"oops"}"#,
        )
        .unwrap();
        assert_eq!(
            RestoreProblem::Damaged,
            service(&here)
                .restore_from(&file, &library_keys(), true)
                .unwrap_err()
                .problem()
        );
        let missing = dir.path().join("gone.json");
        assert_eq!(
            RestoreProblem::CouldNotOpen,
            service(&here)
                .restore_from(&missing, &library_keys(), true)
                .unwrap_err()
                .problem()
        );
        assert_eq!(vec![liked(KABIRA, 1)], here.all_liked().unwrap());
    }

    #[test]
    fn android_format_json_restores_without_settings_when_asked() {
        let json = concat!(
            r#"{"format":"attic-backup","schemaVersion":3,"createdAt":1795392000000,"#,
            r#""appVersion":"1.2.9","#,
            r#""settings":{"theme":"Light","uiStyle":"Comfort","autoplay":false,"equaliserOn":true,"equaliserDefault":"5,5,5,5,5,5,5,5,5,5"},"#,
            r#""likes":[{"song":"Music/Hindi/Kabira.mp3","likedAt":1790000000000}],"#,
            r#""playlists":[{"name":"Late drive","createdAt":1780000000000,"songs":["Music/Hindi/Kabira.mp3","Music/Offline/English/Viva La Vida.mp3"]}],"#,
            r#""plays":[{"song":"Music/Hindi/Kabira.mp3","lastPlayedAt":1794000000000,"playCount":214}],"#,
            r#""listens":[{"song":"Music/Hindi/Kabira.mp3","startedAt":1794000000000,"listenedMs":180000,"durationMs":240000,"outcome":"finished","context":"Late drive","radioCross":false}],"#,
            r#""lyrics":[{"song":"Music/Hindi/Kabira.mp3","synced":"[00:01.00] line","fetchedAt":1793000000000}],"#,
            r#""languages":[{"song":"Music/Hindi/Kabira.mp3","language":"hi","source":"manual"}],"#,
            r#""queue":{"songs":["Music/Hindi/Kabira.mp3"],"index":0,"positionMs":107000,"repeatMode":0,"shuffle":true,"baseOrder":["Music/Hindi/Kabira.mp3"],"context":"Late drive","radioSeed":null},"#,
            r#""equaliser":{"songs":[{"song":"Music/Hindi/Kabira.mp3","gains":"1,1,1,1,1,1,1,1,1,1","savedAt":1794100000000}],"#,
            r#""albums":[{"album":"monsoon tapes|kavya","gains":"2,2,2,2,2,2,2,2,2,2","savedAt":1794200000000}],"#,
            r#""presets":[{"name":"Car","gains":"3,3,3,3,3,3,3,3,3,3","createdAt":1794300000000}]},"#,
            r#""interests":{"moods":["chill","focus"],"genres":["hip hop"],"languages":["ta"],"updatedAt":1795392000000}}"#
        );
        let dir = tempdir().unwrap();
        let file = dir.path().join("phone.json");
        std::fs::write(&file, json).unwrap();
        let here = store();
        here.set_theme_mode(ThemeMode::System).unwrap();
        let backup = service(&here).read_from(&file).unwrap();
        assert_eq!(1795392000000, BackupSummary::of(&backup).created_at);
        let report = service(&here)
            .restore(&backup, &library_keys(), false)
            .unwrap();
        assert!(report.interests_added);
        assert_eq!(ThemeMode::System, here.theme_mode().unwrap());
        assert!(here.autoplay().unwrap());
        assert!(!here.equaliser_on().unwrap());
        assert_eq!(
            vec!["chill".to_owned(), "focus".to_owned()],
            here.interests().unwrap().moods
        );
        assert_eq!(
            vec![liked(KABIRA, 1790000000000)],
            here.all_liked().unwrap()
        );
        // The file's path differs, so the unique file name matched this library's copy.
        assert_eq!(
            vec![KABIRA.to_owned(), VIVA.to_owned()],
            here.playlist_keys(here.all_playlists().unwrap()[0].id)
                .unwrap()
        );
        assert_eq!(
            history(KABIRA, 1794000000000, 214),
            here.all_history().unwrap()[0]
        );
        assert_eq!(1, here.all_events().unwrap().len());
        assert!(here.lyrics(KABIRA).unwrap().unwrap().found);
        assert_eq!("hi", here.stored_language(KABIRA).unwrap().unwrap());
        assert_eq!(KABIRA, here.saved_queue().unwrap().unwrap().queue_keys);
        assert_eq!(2, here.all_eq_settings().unwrap().len());
        assert_eq!(1, here.all_eq_presets().unwrap().len());
    }

    #[test]
    fn a_gzipped_file_reads_and_an_empty_file_does_not_change_the_store() {
        let original = store();
        fill(&original);
        let dir = tempdir().unwrap();
        let plain = dir.path().join("plain.json");
        service(&original).write_to(&plain).unwrap();
        let gzipped = dir.path().join("plain.json.gz");
        std::fs::write(
            &gzipped,
            attic_core::backup::gzip(&std::fs::read_to_string(&plain).unwrap()),
        )
        .unwrap();
        let here = store();
        let backup = service(&here).read_from(&gzipped).unwrap();
        assert_eq!(2, backup.likes.len());

        let empty = dir.path().join("empty.json");
        std::fs::write(&empty, "").unwrap();
        assert_eq!(
            RestoreProblem::NotABackup,
            service(&here)
                .restore_from(&empty, &library_keys(), false)
                .unwrap_err()
                .problem()
        );
        assert!(here.all_liked().unwrap().is_empty());
    }

    #[test]
    fn restoring_the_same_file_twice_adds_nothing() {
        let original = store();
        fill(&original);
        let backup = service(&original).export().unwrap();
        let here = store();
        let backup_service = service(&here);
        backup_service
            .restore(&backup, &library_keys(), true)
            .unwrap();
        let first = (
            here.all_liked().unwrap(),
            here.all_playlists().unwrap(),
            here.all_playlist_tracks().unwrap(),
            here.all_history().unwrap(),
            here.all_events().unwrap(),
            here.all_eq_presets().unwrap(),
        );
        let again = backup_service
            .restore(&backup, &library_keys(), true)
            .unwrap();
        assert_eq!(0, again.likes_added);
        assert_eq!(0, again.playlists_added);
        assert_eq!(0, again.playlists_merged);
        assert_eq!(0, again.listens_added);
        assert_eq!(0, again.lyrics_added);
        assert!(!again.interests_added);
        assert_eq!(
            first,
            (
                here.all_liked().unwrap(),
                here.all_playlists().unwrap(),
                here.all_playlist_tracks().unwrap(),
                here.all_history().unwrap(),
                here.all_events().unwrap(),
                here.all_eq_presets().unwrap(),
            )
        );
    }

    #[test]
    fn transition_settings_are_outside_the_file() {
        let original = store();
        original.set_transition_mode(TransitionMode::Smart).unwrap();
        original.set_crossfade_seconds(10).unwrap();
        let dir = tempdir().unwrap();
        let file = dir.path().join("backup.json");
        service(&original).write_to(&file).unwrap();
        let here = store();
        service(&here)
            .restore_from(&file, &library_keys(), true)
            .unwrap();
        // The file carries none of these, so this install keeps its own.
        assert_eq!(TransitionMode::Off, here.transition_mode().unwrap());
        assert_eq!(6, here.crossfade_seconds().unwrap());
    }
}
