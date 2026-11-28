//! Ports `playback/eq/EqualiserStore.kt`, `playback/LevelStore.kt` and
//! `playback/TransitionStore.kt`.
//!
//! The store holds one cached snapshot. Reads from the player take a lock on that snapshot and do no
//! I/O; a watcher refreshes it when the database reports a change. Android's row that opens the
//! phone's own equaliser panel is left out: a desktop has no such panel to open.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use attic_analysis::analyzer::LOUDNESS_VERSION;
use attic_analysis::transition_meter::TRANSITIONS_VERSION;
use attic_audio::eq::{
    EqCurve, EqPreset as BuiltInPreset, EqScope, EqTarget, EqualiserState, presets,
};
use attic_audio::levelling::{self, LevelTrack, MeasuredLevel, TagGain};
use attic_core::models::{Library, Track};
use attic_core::records::{
    EQ_SCOPE_ALBUM, EQ_SCOPE_SONG, EqPreset as PresetRow, EqSetting as SettingRow, SongLoudness,
    SongTransitions,
};
use attic_library::tags::ReplayGainTags;
use attic_store::Store;
use attic_store::settings::TransitionSetting;
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EqualiserError {
    #[error("database: {0}")]
    Store(#[from] attic_store::StoreError),
}

pub type Result<T> = std::result::Result<T, EqualiserError>;

/// What Now Playing shows for a song. `Default` is the menu row's label; the pill itself hides it,
/// as Android's indicator does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqPill {
    None,
    Song,
    Album,
    Default,
}

/// A named curve of the user's own, oldest first in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct UserPreset {
    pub id: i64,
    pub name: String,
    pub curve: EqCurve,
}

/// A song or album with a curve of its own, as the Settings page lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnSetting {
    pub target: EqTarget,
    pub title: String,
    pub subtitle: String,
    pub curve: EqCurve,
}

/// What the player must apply after a setting moves. The key is a library track key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackUpdate {
    /// Send SetEq: the curve for this song changed.
    Curve { key: String },
    /// Send SetGain: the levelling gain for this song changed.
    Gain { key: String },
    /// A switch or the default changed; re-read the curve and gain for the current song.
    Current,
}

#[derive(Clone, Default)]
struct UpdateBus {
    senders: Arc<Mutex<Vec<Sender<PlaybackUpdate>>>>,
}

impl UpdateBus {
    fn subscribe(&self) -> Receiver<PlaybackUpdate> {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.senders.lock().push(tx);
        rx
    }

    fn send(&self, update: PlaybackUpdate) {
        self.senders
            .lock()
            .retain(|sender| sender.send(update.clone()).is_ok());
    }
}

/// The snapshot the player reads. `library` and `tags` come from the app; everything else is read
/// from the store.
struct Cache {
    eq: EqualiserState,
    user_presets: Vec<UserPreset>,
    library: Arc<Library>,
    tags: HashMap<String, ReplayGainTags>,
    measured_songs: HashMap<String, MeasuredLevel>,
    measured_albums: HashMap<String, MeasuredLevel>,
    transitions: HashMap<String, SongTransitions>,
    levelling: bool,
    transition: TransitionSetting,
    version: u64,
}

impl Cache {
    fn read(store: &Store, library: Arc<Library>, tags: HashMap<String, ReplayGainTags>) -> Self {
        let on = store.equaliser_on().unwrap_or_else(|error| {
            log::warn!("cannot read the equaliser switch: {error}");
            false
        });
        let saved_default = store.equaliser_default().unwrap_or_default();
        let default = EqCurve::decode(Some(&saved_default)).unwrap_or(EqCurve::FLAT);
        let rows = store.eq_settings().unwrap_or_else(|error| {
            log::warn!("cannot read equaliser settings: {error}");
            Vec::new()
        });
        let mut eq = EqualiserState::empty();
        eq.on = on;
        eq.default = default;
        for row in rows {
            let Some(curve) = EqCurve::decode(Some(&row.gains)) else {
                continue;
            };
            match row.scope.as_str() {
                EQ_SCOPE_SONG => {
                    eq.songs.insert(row.key, curve);
                }
                EQ_SCOPE_ALBUM => {
                    eq.albums.insert(row.key, curve);
                }
                _ => {}
            }
        }

        let preset_rows = store.eq_presets().unwrap_or_else(|error| {
            log::warn!("cannot read equaliser presets: {error}");
            Vec::new()
        });
        let user_presets = preset_rows
            .into_iter()
            .filter_map(|row| {
                EqCurve::decode(Some(&row.gains)).map(|curve| UserPreset {
                    id: row.id,
                    name: row.name,
                    curve,
                })
            })
            .collect();

        let loudness = store.loudness(LOUDNESS_VERSION).unwrap_or_else(|error| {
            log::warn!("cannot read measured loudness: {error}");
            Vec::new()
        });
        let measured_songs = loudness
            .into_iter()
            .filter_map(|row: SongLoudness| {
                row.integrated_lufs.map(|lufs| {
                    (
                        row.track_key,
                        MeasuredLevel {
                            lufs,
                            peak: row.sample_peak,
                        },
                    )
                })
            })
            .collect();
        let measured_albums = album_levels(&measured_songs, &library);

        let transition_rows = store
            .transitions(TRANSITIONS_VERSION)
            .unwrap_or_else(|error| {
                log::warn!("cannot read measured transitions: {error}");
                Vec::new()
            });
        let transitions = transition_rows
            .into_iter()
            .filter(usable_transitions)
            .map(|row| (row.track_key.clone(), row))
            .collect();

        let levelling = store.volume_levelling().unwrap_or_else(|error| {
            log::warn!("cannot read the levelling switch: {error}");
            true
        });
        let transition = store.transition_setting().unwrap_or_else(|error| {
            log::warn!("cannot read the transition setting: {error}");
            TransitionSetting::new_install()
        });

        Self {
            eq,
            user_presets,
            library,
            tags,
            measured_songs,
            measured_albums,
            transitions,
            levelling,
            transition,
            version: 0,
        }
    }
}

/// One album level, only when every song on it has been measured.
fn album_levels(
    songs: &HashMap<String, MeasuredLevel>,
    library: &Library,
) -> HashMap<String, MeasuredLevel> {
    let mut albums: HashMap<&str, Vec<(&Track, MeasuredLevel)>> = HashMap::new();
    for track in &library.tracks {
        let Some(album) = track.album_key.as_deref() else {
            continue;
        };
        let Some(level) = songs.get(&track.key) else {
            continue;
        };
        albums.entry(album).or_default().push((track, *level));
    }
    let mut levels = HashMap::new();
    for (album, tracks) in albums {
        if tracks.len() < library_album_size(library, album) {
            continue;
        }
        let measured: Vec<(MeasuredLevel, i64)> = tracks
            .into_iter()
            .map(|(track, level)| (level, track.duration_ms))
            .collect();
        if let Some(level) = levelling::album_level(&measured) {
            levels.insert(album.to_owned(), level);
        }
    }
    levels
}

fn library_album_size(library: &Library, album: &str) -> usize {
    library
        .tracks
        .iter()
        .filter(|track| track.album_key.as_deref() == Some(album))
        .count()
}

/// Android's TransitionStore drops a row that could not be measured.
fn usable_transitions(row: &SongTransitions) -> bool {
    row.decoded_ms.is_some()
        && row.audio_start_ms.is_some()
        && row.audio_end_ms.is_some()
        && row.outro_start_ms.is_some()
        && row.intro_energy.is_some()
        && row.outro_energy.is_some()
}

fn tag_gain(tags: &ReplayGainTags) -> TagGain {
    TagGain {
        track_gain_db: tags.track_gain_db,
        track_peak: tags.track_peak,
        album_gain_db: tags.album_gain_db,
        album_peak: tags.album_peak,
    }
}

fn level_track(track: &Track) -> LevelTrack {
    LevelTrack {
        key: track.key.clone(),
        album_key: track.album_key.clone(),
        track_number: Some(track.track_number.unwrap_or(1)),
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

fn refresh(store: &Store, cache: &Arc<Mutex<Cache>>, bus: &UpdateBus, gate: &Mutex<()>) {
    let _gate = gate.lock();
    let (library, tags) = {
        let held = cache.lock();
        (Arc::clone(&held.library), held.tags.clone())
    };
    let mut next = Cache::read(store, library, tags);
    let changed = {
        let mut held = cache.lock();
        let changed = held.eq != next.eq
            || held.measured_songs != next.measured_songs
            || held.measured_albums != next.measured_albums
            || held.transitions != next.transitions
            || held.user_presets != next.user_presets
            || held.levelling != next.levelling
            || held.transition != next.transition;
        if changed {
            next.version = held.version.saturating_add(1);
        }
        *held = next;
        changed
    };
    if changed {
        bus.send(PlaybackUpdate::Current);
    }
}

/// The equaliser, volume levelling and transition settings, as one cached service.
#[derive(Clone)]
pub struct Equaliser {
    store: Store,
    cache: Arc<Mutex<Cache>>,
    bus: UpdateBus,
    /// Held across a cache update and its store write, so the watcher never reads a half-written change.
    gate: Arc<Mutex<()>>,
}

impl Equaliser {
    /// Opens the cached view of `store` and watches it for changes on a background thread.
    pub fn new(store: Store) -> Self {
        let cache = Arc::new(Mutex::new(Cache::read(
            &store,
            Arc::new(Library::default()),
            HashMap::new(),
        )));
        let bus = UpdateBus::default();
        let gate = Arc::new(Mutex::new(()));
        let watcher_cache = Arc::clone(&cache);
        let watcher_bus = bus.clone();
        let watcher_gate = Arc::clone(&gate);
        let watcher_store = store.clone();
        let receiver = store.subscribe();
        if let Err(error) = std::thread::Builder::new()
            .name("attic-equaliser".to_owned())
            .spawn(move || {
                while receiver.recv().is_ok() {
                    while receiver.try_recv().is_ok() {}
                    refresh(&watcher_store, &watcher_cache, &watcher_bus, &watcher_gate);
                }
            })
        {
            log::warn!("cannot start the equaliser watcher: {error}");
        }
        Self {
            store,
            cache,
            bus,
            gate,
        }
    }

    /// The cached settings as one immutable value, for the editor's models.
    pub fn state(&self) -> EqualiserState {
        self.cache.lock().eq.clone()
    }

    /// A channel of curve and gain changes for the player to apply mid-song.
    pub fn subscribe_updates(&self) -> Receiver<PlaybackUpdate> {
        self.bus.subscribe()
    }

    /// Moves when any cached setting moves, as Android's `EqSource.version` does.
    pub fn version(&self) -> u64 {
        self.cache.lock().version
    }

    /// The library the app is currently showing. Needed to build album levels and the Settings lists.
    /// Call again after each scan.
    pub fn replace_library(&self, library: Library) {
        let _gate = self.gate.lock();
        let changed = {
            let mut held = self.cache.lock();
            held.library = Arc::new(library);
            let albums = album_levels(&held.measured_songs, &held.library);
            if albums == held.measured_albums {
                false
            } else {
                held.measured_albums = albums;
                held.version = held.version.saturating_add(1);
                true
            }
        };
        if changed {
            self.bus.send(PlaybackUpdate::Current);
        }
    }

    /// Replaces the ReplayGain values read from files. Tags beat measured loudness. Call after each scan.
    pub fn replace_tags(&self, tags: HashMap<String, ReplayGainTags>) {
        let _gate = self.gate.lock();
        let mut changed: Vec<String> = {
            let mut held = self.cache.lock();
            let keys: Vec<&String> = held
                .tags
                .keys()
                .chain(tags.keys())
                .collect::<std::collections::HashSet<_>>()
                .into_iter()
                .collect();
            let changed: Vec<String> = keys
                .into_iter()
                .filter(|key| held.tags.get(*key) != tags.get(*key))
                .cloned()
                .collect();
            if !changed.is_empty() {
                held.tags = tags;
                held.version = held.version.saturating_add(1);
            }
            changed
        };
        changed.sort_unstable();
        changed.dedup();
        for key in changed {
            self.bus.send(PlaybackUpdate::Gain { key });
        }
    }

    /// The curve this song plays with, or `None` while the equaliser is off or the curve is flat.
    pub fn curve_for(&self, track: &Track) -> Option<Vec<f32>> {
        let held = self.cache.lock();
        if !held.eq.on {
            return None;
        }
        let resolved = held
            .eq
            .resolve(Some(&track.key), track.album_key.as_deref());
        if resolved.curve.is_flat() {
            return None;
        }
        Some(resolved.curve.gains().to_vec())
    }

    /// The scope to show for `track`: its own curve, its album's or the default. Off shows nothing.
    pub fn pill_for(&self, track: &Track) -> EqPill {
        let held = self.cache.lock();
        if !held.eq.on {
            return EqPill::None;
        }
        match held
            .eq
            .resolve(Some(&track.key), track.album_key.as_deref())
            .scope
        {
            EqScope::Song => EqPill::Song,
            EqScope::Album => EqPill::Album,
            EqScope::Default => EqPill::Default,
        }
    }

    /// Whether the equaliser applies anything at all.
    pub fn is_on(&self) -> bool {
        self.cache.lock().eq.on
    }

    /// Turns the equaliser on or off.
    pub fn set_on(&self, on: bool) -> Result<()> {
        let _gate = self.gate.lock();
        if self.cache.lock().eq.on == on {
            return Ok(());
        }
        {
            let mut held = self.cache.lock();
            held.eq.on = on;
            held.version = held.version.saturating_add(1);
        }
        self.store.set_equaliser_on(on)?;
        self.bus.send(PlaybackUpdate::Current);
        Ok(())
    }

    /// The curve songs without a setting of their own play with.
    pub fn default_curve(&self) -> EqCurve {
        self.cache.lock().eq.default
    }

    /// The curve saved for `target`, if it has one of its own.
    pub fn curve_of(&self, target: &EqTarget) -> Option<EqCurve> {
        self.cache.lock().eq.curve_of(target)
    }

    /// Sets a curve. A change turns the equaliser on, so it can be heard.
    pub fn set(&self, target: EqTarget, curve: EqCurve) -> Result<()> {
        let _gate = self.gate.lock();
        let curve = curve.coerced().into_owned();
        let (was_on, affected) = {
            let mut held = self.cache.lock();
            let was_on = held.eq.on;
            match &target {
                EqTarget::Song(key) => {
                    held.eq.songs.insert(key.clone(), curve);
                }
                EqTarget::Album(key) => {
                    held.eq.albums.insert(key.clone(), curve);
                }
                EqTarget::Default => held.eq.default = curve,
            }
            held.eq.on = true;
            held.version = held.version.saturating_add(1);
            (was_on, affected_keys(&held, &target))
        };
        if !was_on {
            self.store.set_equaliser_on(true)?;
        }
        match &target {
            EqTarget::Song(key) => self.store.save_eq_setting(&SettingRow {
                scope: EQ_SCOPE_SONG.to_owned(),
                key: key.clone(),
                gains: curve.encode(),
                saved_at: now_ms(),
            })?,
            EqTarget::Album(key) => self.store.save_eq_setting(&SettingRow {
                scope: EQ_SCOPE_ALBUM.to_owned(),
                key: key.clone(),
                gains: curve.encode(),
                saved_at: now_ms(),
            })?,
            EqTarget::Default => self.store.set_equaliser_default(&curve.encode())?,
        }
        self.notify_curve(affected);
        Ok(())
    }

    /// Removes a song's or album's own curve so it falls back to the next one in line. Clearing the
    /// default makes it flat; Android does not delete that setting either.
    pub fn clear(&self, target: EqTarget) -> Result<()> {
        let _gate = self.gate.lock();
        let affected = {
            let mut held = self.cache.lock();
            match &target {
                EqTarget::Song(key) => {
                    held.eq.songs.remove(key);
                }
                EqTarget::Album(key) => {
                    held.eq.albums.remove(key);
                }
                EqTarget::Default => held.eq.default = EqCurve::FLAT,
            }
            held.version = held.version.saturating_add(1);
            affected_keys(&held, &target)
        };
        match &target {
            EqTarget::Song(key) => self.store.delete_eq_setting(EQ_SCOPE_SONG, key)?,
            EqTarget::Album(key) => self.store.delete_eq_setting(EQ_SCOPE_ALBUM, key)?,
            EqTarget::Default => self.store.set_equaliser_default(&EqCurve::FLAT.encode())?,
        }
        self.notify_curve(affected);
        Ok(())
    }

    fn notify_curve(&self, affected: Vec<String>) {
        if affected.is_empty() {
            self.bus.send(PlaybackUpdate::Current);
        } else {
            for key in affected {
                self.bus.send(PlaybackUpdate::Curve { key });
            }
        }
    }

    /// The user's presets, oldest first.
    pub fn user_presets(&self) -> Vec<UserPreset> {
        self.cache.lock().user_presets.clone()
    }

    /// The built-in presets, in the order they appear in the editor.
    pub fn built_in_presets(&self) -> &'static [BuiltInPreset] {
        presets()
    }

    /// Saves a curve under a name of the user's own and returns its id.
    pub fn save_preset(&self, name: &str, curve: EqCurve) -> Result<i64> {
        let id = self.store.insert_eq_preset(&PresetRow {
            id: 0,
            name: name.trim().to_owned(),
            gains: curve.coerced().encode(),
            created_at: now_ms(),
        })?;
        refresh(&self.store, &self.cache, &self.bus, &self.gate);
        Ok(id)
    }

    /// Renames one of the user's presets.
    pub fn rename_preset(&self, id: i64, name: &str) -> Result<()> {
        self.store.rename_eq_preset(id, name.trim())?;
        refresh(&self.store, &self.cache, &self.bus, &self.gate);
        Ok(())
    }

    /// Deletes one of the user's presets.
    pub fn delete_preset(&self, id: i64) -> Result<()> {
        self.store.delete_eq_preset(id)?;
        refresh(&self.store, &self.cache, &self.bus, &self.gate);
        Ok(())
    }

    /// Albums with their own curve, sorted by name. Albums outside the library are left out.
    pub fn own_album_settings(&self) -> Vec<OwnSetting> {
        let held = self.cache.lock();
        let mut rows: Vec<OwnSetting> = held
            .eq
            .albums
            .iter()
            .filter_map(|(key, curve)| {
                held.library.album(key).map(|album| OwnSetting {
                    target: EqTarget::Album(key.clone()),
                    title: album.name.clone(),
                    subtitle: album.artist.clone(),
                    curve: *curve,
                })
            })
            .collect();
        rows.sort_by_key(|row| row.title.to_lowercase());
        rows
    }

    /// Songs with their own curve, sorted by title. Songs outside the library are left out.
    pub fn own_song_settings(&self) -> Vec<OwnSetting> {
        let held = self.cache.lock();
        let mut rows: Vec<OwnSetting> = held
            .eq
            .songs
            .iter()
            .filter_map(|(key, curve)| {
                held.library.track(key).map(|track| OwnSetting {
                    target: EqTarget::Song(key.clone()),
                    title: track.title.clone(),
                    subtitle: track.artist.clone(),
                    curve: *curve,
                })
            })
            .collect();
        rows.sort_by_key(|row| row.title.to_lowercase());
        rows
    }

    /// Levelling gain for `track`, in dB. Zero means unity, also when levelling is off.
    /// `album_in_order` says the song runs straight on from or into the next one on its album.
    pub fn gain_for(&self, track: &Track, album_in_order: bool) -> f32 {
        let held = self.cache.lock();
        if !held.levelling {
            return 0.0;
        }
        let current = level_track(track);
        let tags = held
            .tags
            .get(&track.key)
            .map(tag_gain)
            .filter(|t| !t.is_empty());
        let number = current.track_number.unwrap_or(1);
        let (previous, next) = if album_in_order && current.album_key.is_some() {
            (
                Some(LevelTrack {
                    key: String::new(),
                    album_key: current.album_key.clone(),
                    track_number: Some(number.saturating_sub(1)),
                }),
                Some(LevelTrack {
                    key: String::new(),
                    album_key: current.album_key.clone(),
                    track_number: Some(number.saturating_add(1)),
                }),
            )
        } else {
            (None, None)
        };
        levelling::gain_db(
            previous.as_ref(),
            &current,
            next.as_ref(),
            tags.as_ref(),
            |key| held.measured_songs.get(key).copied(),
            |key| held.measured_albums.get(key).copied(),
        )
        .unwrap_or(0.0)
    }

    /// Whether songs are played at a matched loudness.
    pub fn levelling_on(&self) -> bool {
        self.cache.lock().levelling
    }

    /// Turns volume levelling on or off.
    pub fn set_levelling(&self, on: bool) -> Result<()> {
        let _gate = self.gate.lock();
        if self.cache.lock().levelling == on {
            return Ok(());
        }
        {
            let mut held = self.cache.lock();
            held.levelling = on;
            held.version = held.version.saturating_add(1);
        }
        self.store.set_volume_levelling(on)?;
        self.bus.send(PlaybackUpdate::Current);
        Ok(())
    }

    /// What happens between songs, with the chosen crossfade length.
    pub fn transition_setting(&self) -> TransitionSetting {
        self.cache.lock().transition
    }

    /// Saves the transition mode and crossfade length.
    pub fn set_transition_setting(&self, setting: TransitionSetting) -> Result<()> {
        let _gate = self.gate.lock();
        if self.cache.lock().transition == setting {
            return Ok(());
        }
        {
            let mut held = self.cache.lock();
            held.transition = setting;
            held.version = held.version.saturating_add(1);
        }
        self.store.set_transition_mode(setting.mode)?;
        self.store.set_crossfade_seconds(setting.seconds)?;
        self.bus.send(PlaybackUpdate::Current);
        Ok(())
    }

    /// The analysis for `key` at the current version, if the song could be measured.
    pub fn transitions_for(&self, key: &str) -> Option<SongTransitions> {
        self.cache.lock().transitions.get(key).cloned()
    }

    /// Reads the store again after a change. Writes through this service already update the cache.
    pub fn refresh(&self) {
        refresh(&self.store, &self.cache, &self.bus, &self.gate);
    }
}

fn affected_keys(cache: &Cache, target: &EqTarget) -> Vec<String> {
    match target {
        EqTarget::Song(key) => vec![key.clone()],
        EqTarget::Album(key) => cache
            .library
            .tracks
            .iter()
            .filter(|track| track.album_key.as_deref() == Some(key.as_str()))
            .map(|track| track.key.clone())
            .collect(),
        EqTarget::Default => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use attic_audio::eq::name_of;
    use attic_core::models::{Album, Artist, FolderPlaylist, Track};
    use attic_store::settings::TransitionMode;
    use std::path::{Path, PathBuf};

    fn store() -> Store {
        attic_store::open(Path::new(":memory:")).unwrap()
    }

    fn curve(band: usize, gain: f32) -> EqCurve {
        let mut gains = [0.0; attic_audio::eq::BAND_COUNT];
        gains[band] = gain;
        EqCurve::new(gains)
    }

    fn track(key: &str, album: Option<&str>, number: Option<i32>) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 1,
            title: key.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: Vec::new(),
            album: album.map(str::to_owned),
            album_key: album.map(str::to_owned),
            folder: None,
            track_number: number,
            duration_ms: 60_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from("/music/song.mp3"),
        }
    }

    fn library(tracks: Vec<Track>) -> Library {
        let albums: Vec<Album> = tracks
            .iter()
            .filter_map(|track| {
                track.album_key.as_ref().map(|key| Album {
                    key: key.clone(),
                    name: key.clone(),
                    artist: track.artist.clone(),
                    artist_key: None,
                    tracks: Vec::new(),
                    year: None,
                })
            })
            .collect();
        Library::new(
            tracks,
            albums,
            Vec::<Artist>::new(),
            Vec::<FolderPlaylist>::new(),
        )
    }

    fn loudness(key: &str, lufs: f64, peak: Option<f64>) -> SongLoudness {
        SongLoudness {
            track_key: key.to_owned(),
            version: LOUDNESS_VERSION,
            integrated_lufs: Some(lufs),
            sample_peak: peak,
            measured_at: 1,
        }
    }

    fn update(rx: &Receiver<PlaybackUpdate>) -> PlaybackUpdate {
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("no playback update")
    }

    #[test]
    fn resolution_prefers_the_song_then_the_album_then_the_default() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let song = track("song", Some("album"), Some(1));
        let other = track("other", Some("album"), Some(2));
        let default = curve(0, 1.0);
        let album = curve(1, 2.0);
        let own = curve(2, 3.0);
        service.set(EqTarget::Default, default).unwrap();
        service.set(EqTarget::Album("album".into()), album).unwrap();
        service.set(EqTarget::Song("song".into()), own).unwrap();

        assert_eq!(Some(own.gains().to_vec()), service.curve_for(&song));
        assert_eq!(Some(album.gains().to_vec()), service.curve_for(&other));
        assert_eq!(EqPill::Song, service.pill_for(&song));
        assert_eq!(EqPill::Album, service.pill_for(&other));
        service.clear(EqTarget::Song("song".into())).unwrap();
        assert_eq!(Some(album.gains().to_vec()), service.curve_for(&song));
        assert_eq!(EqPill::Album, service.pill_for(&song));
        service.clear(EqTarget::Album("album".into())).unwrap();
        assert_eq!(Some(default.gains().to_vec()), service.curve_for(&song));
        assert_eq!(EqPill::Default, service.pill_for(&song));
    }

    #[test]
    fn off_and_flat_curves_reach_no_player() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let song = track("song", None, None);
        service.set(EqTarget::Default, curve(0, 2.0)).unwrap();
        assert!(service.curve_for(&song).is_some());
        service.set_on(false).unwrap();
        assert_eq!(None, service.curve_for(&song));
        assert_eq!(EqPill::None, service.pill_for(&song));
        service.set_on(true).unwrap();
        service.set(EqTarget::Default, EqCurve::FLAT).unwrap();
        assert_eq!(None, service.curve_for(&song));
        service
            .set(EqTarget::Song("song".into()), EqCurve::FLAT)
            .unwrap();
        assert_eq!(None, service.curve_for(&song));
        assert_eq!(EqPill::Song, service.pill_for(&song));
    }

    #[test]
    fn presets_can_be_created_renamed_and_deleted() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let id = service.save_preset("  My curve  ", curve(3, -1.5)).unwrap();
        assert_eq!(1, service.user_presets().len());
        assert_eq!("My curve", service.user_presets()[0].name);
        assert_eq!(curve(3, -1.5), service.user_presets()[0].curve);
        service.rename_preset(id, "  New name ").unwrap();
        assert_eq!("New name", service.user_presets()[0].name);
        service.delete_preset(id).unwrap();
        assert!(service.user_presets().is_empty());
        assert!(db.eq_presets().unwrap().is_empty());
        assert!(!service.built_in_presets().is_empty());
        assert_eq!("Bass boost", name_of("bass_boost"));
    }

    #[test]
    fn the_settings_lists_hold_only_curves_in_the_library() {
        let db = store();
        let service = Equaliser::new(db.clone());
        service.replace_library(library(vec![
            track("song", Some("album"), Some(1)),
            track("untitled", None, None),
        ]));
        service
            .set(EqTarget::Song("song".into()), curve(0, 1.0))
            .unwrap();
        service
            .set(EqTarget::Song("gone".into()), curve(0, 1.0))
            .unwrap();
        service
            .set(EqTarget::Album("album".into()), curve(0, 1.0))
            .unwrap();
        service
            .set(EqTarget::Album("gone album".into()), curve(0, 1.0))
            .unwrap();
        assert_eq!(1, service.own_song_settings().len());
        assert_eq!(1, service.own_album_settings().len());
        assert_eq!(
            EqTarget::Song("song".into()),
            service.own_song_settings()[0].target
        );
    }

    #[test]
    fn tags_win_over_measured_levels() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let song = track("song", Some("album"), Some(2));
        db.save_loudness(&loudness("song", -12.0, Some(1.0)))
            .unwrap();
        service.refresh();
        let measured_gain = service.gain_for(&song, false);
        assert!(
            (measured_gain + 2.0).abs() < 1e-4,
            "measured gain {measured_gain}"
        );

        let tags = ReplayGainTags {
            track_gain_db: Some(-3.0),
            track_peak: Some(0.5),
            album_gain_db: Some(-5.0),
            album_peak: Some(0.6),
        };
        service.replace_tags(HashMap::from([("song".to_owned(), tags)]));
        assert!((service.gain_for(&song, false) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn an_album_in_order_uses_the_album_gain() {
        let db = store();
        let service = Equaliser::new(db.clone());
        service.replace_library(library(vec![
            track("one", Some("album"), Some(1)),
            track("two", Some("album"), Some(2)),
        ]));
        for (key, lufs) in [("one", -10.0), ("two", -20.0)] {
            db.save_loudness(&loudness(key, lufs, Some(0.1))).unwrap();
        }
        service.refresh();
        let two = track("two", Some("album"), Some(2));
        let alone = service.gain_for(&two, false);
        let in_order = service.gain_for(&two, true);
        // A -20 LUFS song wants +6 dB; the album's power average is -12.6 LUFS.
        assert!((alone - 6.0).abs() < 1e-4, "alone {alone}");
        assert!((in_order + 1.4).abs() < 0.01, "in order {in_order}");

        let tags = ReplayGainTags {
            track_gain_db: Some(-3.0),
            track_peak: Some(0.5),
            album_gain_db: Some(-5.0),
            album_peak: Some(0.6),
        };
        service.replace_tags(HashMap::from([("two".to_owned(), tags)]));
        assert!((service.gain_for(&two, false) - 1.0).abs() < 1e-4);
        assert!((service.gain_for(&two, true) + 1.0).abs() < 1e-4);
    }

    #[test]
    fn levelling_off_plays_at_unity() {
        let db = store();
        let service = Equaliser::new(db.clone());
        service.set_levelling(false).unwrap();
        assert_eq!(0.0, service.gain_for(&track("song", None, None), false));
        assert!(!db.volume_levelling().unwrap());
    }

    #[test]
    fn peak_stops_a_replay_gain_boost() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let tags = ReplayGainTags {
            track_gain_db: Some(6.0),
            track_peak: Some(1.0),
            ..ReplayGainTags::default()
        };
        service.replace_tags(HashMap::from([("song".to_owned(), tags)]));
        assert!((service.gain_for(&track("song", None, None), false) + 1.0).abs() < 1e-4);
    }

    #[test]
    fn transition_setting_round_trips_through_the_store() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let setting = TransitionSetting {
            mode: TransitionMode::Smart,
            seconds: 8,
        };
        service.set_transition_setting(setting).unwrap();
        assert_eq!(setting, service.transition_setting());
        assert_eq!(setting, db.transition_setting().unwrap());
        assert_eq!(TransitionMode::Smart, db.transition_mode().unwrap());
        assert_eq!(8, db.crossfade_seconds().unwrap());
        service
            .set_transition_setting(TransitionSetting {
                mode: TransitionMode::Off,
                seconds: 8,
            })
            .unwrap();
        assert_eq!(TransitionMode::Off, service.transition_setting().mode);
    }

    #[test]
    fn measured_transitions_are_served_at_the_current_version() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let mut row = SongTransitions {
            track_key: "song".to_owned(),
            version: TRANSITIONS_VERSION,
            decoded_ms: Some(180_000),
            audio_start_ms: Some(0),
            audio_end_ms: Some(180_000),
            outro_start_ms: Some(170_000),
            intro_bpm: None,
            intro_beat_ms: None,
            intro_beat_confidence: None,
            outro_bpm: None,
            outro_beat_ms: None,
            outro_beat_confidence: None,
            energy: None,
            key: None,
            key_confidence: None,
            intro_energy: Some(vec![0]),
            outro_energy: Some(vec![0]),
            measured_at: 1,
        };
        db.save_transitions(&row).unwrap();
        service.refresh();
        assert_eq!(
            Some(180_000),
            service.transitions_for("song").and_then(|t| t.decoded_ms)
        );
        row.version = TRANSITIONS_VERSION - 1;
        db.save_transitions(&row).unwrap();
        service.refresh();
        assert_eq!(None, service.transitions_for("song"));
    }

    #[test]
    fn the_player_hears_a_curve_change_mid_song() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let rx = service.subscribe_updates();
        service
            .set(EqTarget::Song("song".into()), curve(0, 1.0))
            .unwrap();
        assert_eq!(PlaybackUpdate::Curve { key: "song".into() }, update(&rx));
        service.clear(EqTarget::Song("song".into())).unwrap();
        assert_eq!(PlaybackUpdate::Curve { key: "song".into() }, update(&rx));
    }

    #[test]
    fn a_new_tags_map_reaches_the_player() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let rx = service.subscribe_updates();
        service.replace_tags(HashMap::from([(
            "song".to_owned(),
            ReplayGainTags {
                track_gain_db: Some(-6.0),
                ..ReplayGainTags::default()
            },
        )]));
        assert_eq!(PlaybackUpdate::Gain { key: "song".into() }, update(&rx));
        let tag_gain = service.gain_for(&track("song", None, None), false);
        assert!((tag_gain + 2.0).abs() < 1e-4, "tag gain {tag_gain}");
    }

    #[test]
    fn an_external_equaliser_change_refreshes_the_cache() {
        let db = store();
        let service = Equaliser::new(db.clone());
        let rx = service.subscribe_updates();
        let song = track("song", None, None);
        assert_eq!(None, service.curve_for(&song));
        db.save_eq_setting(&SettingRow {
            scope: EQ_SCOPE_SONG.to_owned(),
            key: "song".to_owned(),
            gains: curve(0, 3.0).encode(),
            saved_at: 1,
        })
        .unwrap();
        db.set_equaliser_on(true).unwrap();
        // The watcher can report the saved curve before the on switch lands. Wait for the cached
        // curve rather than treating the first notice as the finished refresh.
        let wanted = curve(0, 3.0).gains().to_vec();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut saw_current = false;
        while service.curve_for(&song) != Some(wanted.clone()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the equaliser cache did not refresh"
            );
            if let Ok(notice) = rx.recv_timeout(std::time::Duration::from_millis(50)) {
                saw_current |= matches!(notice, PlaybackUpdate::Current);
            }
        }
        for notice in rx.try_iter() {
            saw_current |= matches!(notice, PlaybackUpdate::Current);
        }
        assert!(saw_current, "no playback update");
        assert_eq!(Some(wanted), service.curve_for(&song));
    }
}
