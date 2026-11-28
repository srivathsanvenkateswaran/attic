//! Long-lived services shared by every screen, ported from the Android app's repositories and
//! playback service. Each runs its slow work off the UI thread; a screen's model reads them, and a
//! screen never calls them directly (desktop/DESIGN.md, Rules).
//!
//! Methods kept for screens other workstreams still wire are allowed until those screens land.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use attic_analysis::analyzer::MODEL_VERSION;
use attic_analysis::styles::StyleLabels;
use attic_core::models::Track;
use attic_radio::mood_mixes::Mood;
use attic_store::Store;
use parking_lot::{Mutex, RwLock};
use thiserror::Error;

use crate::services::analysis::AnalysisService;
use crate::services::backup::BackupService;
use crate::services::equaliser::Equaliser;
use crate::services::genres::Genres;
use crate::services::home::HomeFeed;
use crate::services::library::LibraryService;
use crate::services::lyrics::LyricsService;
use crate::services::player::{CoverPath, Player, PlayerSources};
use crate::services::radio::{PlayerRadioFeed, RadioController};
use crate::services::recap::RecapRepository;
use crate::services::user_data::UserData;

pub mod analysis;
pub mod backup;
pub mod equaliser;
pub mod genres;
pub mod home;
pub mod library;
pub mod lyrics;
pub mod player;
pub mod radio;
pub mod recap;
pub mod user_data;

/// Why the app could not open its services.
#[derive(Debug, Error)]
pub enum ServicesError {
    #[error("data folders: {0}")]
    Paths(#[from] attic_platform::paths::PathsError),
    #[error("database: {0}")]
    Store(#[from] attic_store::StoreError),
    #[error("library: {0}")]
    Library(#[from] library::LibraryError),
}

/// Every service the screens read, in one cloneable handle.
///
/// Build this once at launch. The library scan starts as soon as the service exists; the app
/// hands each finished snapshot to the player, equaliser, analysis, genres, lyrics, radio, Home
/// and Recap.
#[derive(Clone)]
pub struct Services {
    pub store: Store,
    pub library: LibraryService,
    pub user_data: UserData,
    pub genres: Genres,
    pub lyrics: LyricsService,
    pub analysis: AnalysisService,
    pub backup: BackupService,
    pub equaliser: Equaliser,
    pub radio: RadioController,
    pub home: HomeFeed,
    pub recap: RecapRepository,
    pub player: Player,
}

impl Services {
    /// Opens the folders from `attic_platform::paths` (honouring `ATTIC_HOME`) and all services in
    /// dependency order. The data folder holds `attic.db`; cache holds covers and mix files; config
    /// is opened so a new install has all three folders.
    pub fn new() -> Result<Self, ServicesError> {
        let data = attic_platform::paths::data_dir()?;
        let cache = attic_platform::paths::cache_dir()?;
        attic_platform::paths::config_dir()?;
        let store = Store::open(&data.join("attic.db"))?;
        let services = Self::with_store_and_cache(store, cache)?;
        let done = services.user_data.import_languages_async(&data);
        if let Err(error) = std::thread::Builder::new()
            .name("attic-language-import".to_owned())
            .spawn(move || match done.recv() {
                Ok(Ok(count)) => log::info!("Imported {count} language labels"),
                Ok(Err(error)) => log::warn!("cannot import language labels: {error}"),
                Err(error) => log::warn!("no reply from the language import: {error}"),
            })
        {
            log::warn!("cannot start the language import: {error}");
        }
        Ok(services)
    }

    /// Opens the services against an existing store, using the platform cache folder.
    pub fn with_store(store: Store) -> Result<Self, ServicesError> {
        let cache = attic_platform::paths::cache_dir()?;
        Self::with_store_and_cache(store, cache)
    }

    /// Opens the services with an explicit cache folder, for tests and screenshot runs.
    pub fn with_store_and_cache(
        store: Store,
        cache_dir: impl Into<PathBuf>,
    ) -> Result<Self, ServicesError> {
        let cache_dir = cache_dir.into();
        let library = LibraryService::with_cache_dir(store.clone(), cache_dir.clone())?;
        let user_data = UserData::new(store.clone());
        let labels = bundled_or_placeholder_labels();
        let genres = Genres::new(store.clone(), labels, MODEL_VERSION);
        let lyrics = LyricsService::new(store.clone());
        let analysis = AnalysisService::new(store.clone(), (*library.library()).clone());
        let backup = BackupService::new(store.clone(), Some(env!("CARGO_PKG_VERSION").to_owned()));
        let equaliser = Equaliser::new(store.clone());

        let source_library = library.clone();
        let library_source: radio::LibrarySource = Arc::new(move || source_library.library());
        let home_slot: Arc<RwLock<Option<HomeFeed>>> = Arc::new(RwLock::new(None));
        let mood_slot = Arc::clone(&home_slot);
        let mood_fits: radio::MoodFitsSource = Arc::new(move |mood: Mood| {
            mood_slot
                .read()
                .as_ref()
                .map_or_else(Vec::new, |home| home.mood_fits(mood))
        });
        let radio = RadioController::new(store.clone(), Arc::clone(&library_source), mood_fits);
        let home = HomeFeed::new(store.clone(), library_source, cache_dir);
        *home_slot.write() = Some(home.clone());
        let recap_library = library.clone();
        let recap = RecapRepository::new(store.clone(), Arc::new(move || recap_library.library()));

        let curve_eq = equaliser.clone();
        let gain_eq = equaliser.clone();
        let pill_eq = equaliser.clone();
        let cover_cache = Arc::new(Mutex::new(HashMap::<String, PathBuf>::new()));
        let cover: CoverPath = Arc::new(move |track: &Track| {
            if let Some(path) = cover_cache.lock().get(&track.key) {
                return Some(path.clone());
            }
            sidecar_cover(&track.path)
        });
        let sources = PlayerSources {
            curve: Arc::new(move |track| curve_eq.curve_for(track)),
            gain: Arc::new(move |track, album_in_order| gain_eq.gain_for(track, album_in_order)),
            eq_scope: Arc::new(move |track| match pill_eq.pill_for(track) {
                equaliser::EqPill::None => player::EqPill::None,
                equaliser::EqPill::Song => player::EqPill::Song,
                equaliser::EqPill::Album => player::EqPill::Album,
                equaliser::EqPill::Default => player::EqPill::Default,
            }),
            cover,
            radio: Some(Arc::new(PlayerRadioFeed::new(radio.clone()))),
        };
        let player = Player::new(store.clone(), sources);

        Ok(Self {
            store,
            library,
            user_data,
            genres,
            lyrics,
            analysis,
            backup,
            equaliser,
            radio,
            home,
            recap,
            player,
        })
    }
}

/// Uses the bundled Discogs labels, or a harmless placeholder set if the file cannot be read.
fn bundled_or_placeholder_labels() -> Arc<StyleLabels> {
    match genres::bundled_labels() {
        Ok(labels) => Arc::new(labels),
        Err(error) => {
            log::warn!("cannot read the bundled style labels: {error}");
            Arc::new(StyleLabels {
                labels: vec!["Other---Unused".to_owned(); StyleLabels::COUNT],
            })
        }
    }
}

/// System Now Playing needs a local image file. Sidecar art beside the song is the only cover the
/// platform can show without writing a new file; embedded art stays in the app's own cover cache.
fn sidecar_cover(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let stem = path.file_stem()?.to_string_lossy();
    let candidates = [
        format!("{stem}.jpg"),
        format!("{stem}.jpeg"),
        format!("{stem}.png"),
        "cover.jpg".to_owned(),
        "cover.png".to_owned(),
        "folder.jpg".to_owned(),
        "album.jpg".to_owned(),
    ];
    candidates
        .iter()
        .map(|name| parent.join(name))
        .find(|candidate| candidate.is_file())
}
