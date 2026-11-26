//! Port of data/GenreRepository.kt: Search's Genres from tags, falling back to the model styles
//! analysis saved.
//!
//! Android rebuilds the list on `Dispatchers.Default` whenever the library or the styles table
//! changes, keeping only the latest request. This service does the same on its own thread: a screen
//! hands over the library with [`Genres::request_rebuild`], analysis changes reuse the last library,
//! and a screen reads the published `Arc` without waiting.

use std::{collections::HashMap, sync::Arc, thread};

use attic_analysis::styles::{StyleCodec, StyleLabels};
use attic_core::genres::Genre;
use attic_core::{Library, Track, genres as core_genres, library_search, title_cleaner};
use attic_store::{Change, Result as StoreResult, Store};
use crossbeam_channel::{Receiver, Sender, select};
use parking_lot::{Mutex, RwLock};

/// Parses the model's Discogs style labels bundled with the app, as Android reads them from assets.
pub fn bundled_labels() -> Result<StyleLabels, attic_analysis::styles::StyleError> {
    StyleLabels::parse(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../app/src/main/assets/discogs-effnet-bsdynamic-1.json"
    )))
}

/// Adapts the analysis label list to the core genre trait and ignores out-of-range indices, so a
/// corrupt style row cannot panic the rebuild.
struct Labels<'a>(&'a StyleLabels);

impl attic_core::genres::StyleLabels for Labels<'_> {
    fn genre(&self, index: usize) -> Option<&str> {
        let label = self.0.labels.get(index)?;
        Some(
            label
                .split_once(StyleLabels::SEPARATOR)
                .map_or(label.as_str(), |(genre, _)| genre),
        )
    }
}

/// The genre index the UI shows. Clone to share one service between screens; all methods are safe
/// to call from any thread.
#[derive(Clone)]
pub struct Genres {
    store: Store,
    labels: Arc<StyleLabels>,
    model_version: i32,
    snapshot: Arc<RwLock<Option<Arc<Vec<Genre>>>>>,
    pending: Arc<Mutex<Option<Library>>>,
    wake: Sender<()>,
    shutdown: Sender<()>,
}

impl Genres {
    /// Starts the rebuild thread. `model_version` is the model whose styles Android reads with
    /// `SongAnalyzer.MODEL_VERSION`; the caller owns that constant.
    pub fn new(store: Store, labels: Arc<StyleLabels>, model_version: i32) -> Self {
        let snapshot = Arc::new(RwLock::new(None));
        let pending = Arc::new(Mutex::new(None));
        let changes = store.subscribe();
        let (wake, wake_rx) = crossbeam_channel::unbounded();
        let (shutdown, shutdown_rx) = crossbeam_channel::bounded(0);
        let worker = WorkerState {
            store: store.clone(),
            labels: Arc::clone(&labels),
            model_version,
            snapshot: Arc::clone(&snapshot),
            pending: Arc::clone(&pending),
        };
        if let Err(error) = spawn_worker(worker, wake_rx, changes, shutdown_rx) {
            log::warn!("cannot start genre worker: {error}");
        }
        Self {
            store,
            labels,
            model_version,
            snapshot,
            pending,
            wake,
            shutdown,
        }
    }

    /// The model version whose styles are read.
    pub fn model_version(&self) -> i32 {
        self.model_version
    }

    /// The built index, or `None` until the first build, as Android's nullable `StateFlow`.
    pub fn genres(&self) -> Option<Arc<Vec<Genre>>> {
        self.snapshot.read().clone()
    }

    /// One genre by its normalized key.
    pub fn genre(&self, key: &str) -> Option<Genre> {
        self.genres()?
            .iter()
            .find(|genre| genre.key == key)
            .cloned()
    }

    /// A genre's songs, in library order.
    pub fn tracks(&self, key: &str) -> Vec<Track> {
        self.genre(key)
            .map(|genre| genre.tracks)
            .unwrap_or_default()
    }

    /// Genres whose name matches a Search query. Prefix matches come first, then names that
    /// contain the query, as in `LibrarySearch.matching`.
    pub fn matching(&self, query: &str) -> Vec<Genre> {
        let Some(genres) = self.genres() else {
            return Vec::new();
        };
        let q = title_cleaner::searchable(query);
        library_search::matching(&genres, &q, |genre| genre.name.clone(), |_| String::new())
            .into_iter()
            .cloned()
            .collect()
    }

    /// Asks the worker to build the index for a library. During a backfill or a scan several
    /// requests can arrive before the thread wakes; only the most recent library is built.
    pub fn request_rebuild(&self, library: Library) {
        *self.pending.lock() = Some(library);
        let _ = self.wake.send(());
    }

    /// The library the last [`Genres::request_rebuild`] handed over, used when analysis writes new
    /// styles and the screen doesn't need to send the library again.
    pub fn library(&self) -> Option<Library> {
        self.pending.lock().clone()
    }

    /// Builds and publishes the index for a library on the calling thread. Use this when the caller
    /// already is on a worker thread, or when a build must finish before reading the snapshot.
    pub fn rebuild(&self, library: &Library) -> StoreResult<()> {
        let built = build_from(&self.store, library, &self.labels, self.model_version)?;
        *self.snapshot.write() = Some(Arc::new(built));
        Ok(())
    }

    /// Rebuilds from the last library handed to [`Genres::request_rebuild`], if there was one.
    /// Analysis writes send `Change::Analysis`; the worker calls this so new styles show up.
    pub fn refresh(&self) -> StoreResult<()> {
        match self.library() {
            Some(library) => self.rebuild(&library),
            None => Ok(()),
        }
    }
}

/// Builds the list from tags in the library and styles in the store. The codec scores are converted
/// to the core genre type; they share Android's byte layout but are separate Rust types.
fn build_from(
    store: &Store,
    library: &Library,
    labels: &StyleLabels,
    model_version: i32,
) -> StoreResult<Vec<Genre>> {
    let styles: HashMap<String, Vec<core_genres::StyleScore>> = store
        .styles(model_version)?
        .into_iter()
        .map(|row| {
            let scores = StyleCodec::decode(&row.top)
                .into_iter()
                .map(|score| core_genres::StyleScore {
                    label: score.label,
                    score: score.score,
                })
                .collect();
            (row.track_key, scores)
        })
        .collect();
    Ok(core_genres::build(library, &styles, &Labels(labels)))
}

/// Publishes a built list. Called only by the worker thread.
fn publish(snapshot: &RwLock<Option<Arc<Vec<Genre>>>>, genres: Vec<Genre>) {
    *snapshot.write() = Some(Arc::new(genres));
}

/// What the rebuild thread needs, shared with the service without cloning the library on every
/// request.
struct WorkerState {
    store: Store,
    labels: Arc<StyleLabels>,
    model_version: i32,
    snapshot: Arc<RwLock<Option<Arc<Vec<Genre>>>>>,
    pending: Arc<Mutex<Option<Library>>>,
}

/// Watches for library requests and analysis changes. Stops when the last clone of the service is
/// dropped and its channels disconnect.
fn spawn_worker(
    state: WorkerState,
    wake: Receiver<()>,
    changes: Receiver<Change>,
    shutdown: Receiver<()>,
) -> std::io::Result<()> {
    thread::Builder::new()
        .name("attic-genres".to_owned())
        .spawn(move || {
            let mut library: Option<Library> = None;
            loop {
                select! {
                    recv(shutdown) -> _ => break,
                    recv(wake) -> _ => {
                        if let Some(new_library) = state.pending.lock().clone() {
                            library = Some(new_library);
                        }
                        if let Some(current) = library.as_ref()
                            && let Ok(built) = build_from(
                                &state.store, current, &state.labels, state.model_version,
                            )
                        {
                            publish(&state.snapshot, built);
                        }
                    }
                    recv(changes) -> change => match change {
                        Ok(Change::Analysis) => {
                            if let Some(current) = library.as_ref()
                                && let Ok(built) = build_from(
                                    &state.store, current, &state.labels, state.model_version,
                                )
                            {
                                publish(&state.snapshot, built);
                            }
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    },
                }
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use attic_analysis::styles::StyleScore;
    use attic_core::{Album, Track, records::SongStyles};
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
    };

    fn labels() -> Arc<StyleLabels> {
        let mut names = vec!["Other---Unused".to_owned(); StyleLabels::COUNT];
        names[0] = "Hip Hop---Trap".to_owned();
        Arc::new(StyleLabels::new(names).expect("test labels"))
    }

    const TRAP: usize = 0;

    fn style(score: f32) -> StyleScore {
        StyleScore { label: TRAP, score }
    }

    fn track(key: &str, genre: Option<&str>, album: Option<&str>) -> Track {
        Track {
            key: key.to_owned(),
            media_id: key.len() as i64,
            title: key.to_owned(),
            artist: "A".to_owned(),
            artist_keys: vec!["a".to_owned()],
            album: album.map(str::to_owned),
            album_key: album.map(str::to_owned),
            folder: None,
            track_number: None,
            duration_ms: 180_000,
            year: None,
            date_added_sec: 0,
            genre: genre.map(str::to_owned),
            composer: None,
            path: PathBuf::new(),
        }
    }

    fn library(tracks: Vec<Track>) -> Library {
        let mut by_album: HashMap<String, Vec<Track>> = HashMap::new();
        for item in &tracks {
            if let Some(key) = &item.album_key {
                by_album.entry(key.clone()).or_default().push(item.clone());
            }
        }
        let albums = by_album
            .into_iter()
            .map(|(key, songs)| Album {
                key: key.clone(),
                name: key,
                artist: "A".to_owned(),
                artist_key: Some("a".to_owned()),
                tracks: songs,
                year: None,
            })
            .collect();
        Library::new(tracks, albums, Vec::new(), Vec::new())
    }

    fn repository() -> Genres {
        let store = attic_store::open(Path::new(":memory:")).expect("in-memory store");
        Genres::new(store, labels(), 1)
    }

    fn save_styles(repository: &Genres, keys: &[&str]) {
        let bytes = StyleCodec::encode(&[style(0.4)]).expect("styles");
        for key in keys {
            repository
                .store
                .save_styles(&SongStyles {
                    track_key: (*key).to_owned(),
                    model_version: repository.model_version(),
                    top: bytes.clone(),
                })
                .expect("save styles");
        }
    }

    #[test]
    fn tag_and_model_songs_meet_under_one_name() {
        let repository = repository();
        let tagged: Vec<Track> = (1..=3)
            .map(|i| track(&format!("t{i}"), Some("Hip-Hop"), None))
            .collect();
        let analysed: Vec<Track> = (1..=2)
            .map(|i| track(&format!("m{i}"), None, None))
            .collect();
        save_styles(
            &repository,
            &analysed
                .iter()
                .map(|item| item.key.as_str())
                .collect::<Vec<_>>(),
        );
        repository
            .rebuild(&library([tagged.clone(), analysed.clone()].concat()))
            .expect("rebuild");

        let all = repository.genres().expect("built");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].key, "hiphop");
        // Three songs spell it "Hip-Hop", two "Hip Hop".
        assert_eq!(all[0].name, "Hip-Hop");
        assert_eq!(
            all[0]
                .tracks
                .iter()
                .map(|item| item.key.as_str())
                .collect::<Vec<_>>(),
            [tagged, analysed]
                .concat()
                .iter()
                .map(|item| item.key.as_str())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn genres_under_five_songs_are_left_out() {
        let repository = repository();
        let rock: Vec<Track> = (1..=5)
            .map(|i| track(&format!("r{i}"), Some("Rock"), None))
            .collect();
        let jazz: Vec<Track> = (1..=4)
            .map(|i| track(&format!("j{i}"), Some("Jazz"), None))
            .collect();
        repository
            .rebuild(&library([rock, jazz].concat()))
            .expect("rebuild");
        let all = repository.genres().expect("built");
        assert_eq!(
            all.iter()
                .map(|genre| genre.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Rock"]
        );
    }

    #[test]
    fn biggest_genre_first() {
        let repository = repository();
        let rock: Vec<Track> = (1..=5)
            .map(|i| track(&format!("r{i}"), Some("Rock"), None))
            .collect();
        let pop: Vec<Track> = (1..=7)
            .map(|i| track(&format!("p{i}"), Some("Pop"), None))
            .collect();
        repository
            .rebuild(&library([rock, pop].concat()))
            .expect("rebuild");
        let all = repository.genres().expect("built");
        assert_eq!(
            all.iter()
                .map(|genre| genre.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Pop", "Rock"]
        );
    }

    #[test]
    fn an_album_joins_with_two_songs_and_at_least_half_of_them() {
        let repository = repository();
        let tracks = vec![
            track("m1", Some("Rock"), Some("Mostly")),
            track("m2", Some("Rock"), Some("Mostly")),
            track("m3", Some("Jazz"), Some("Mostly")),
            track("o1", Some("Rock"), Some("Once")),
            track("o2", Some("Jazz"), Some("Once")),
            track("f1", Some("Rock"), Some("Few")),
            track("f2", Some("Rock"), Some("Few")),
        ]
        .into_iter()
        .chain((3..=6).map(|i| track(&format!("f{i}"), Some("Jazz"), Some("Few"))))
        .collect();
        repository.rebuild(&library(tracks)).expect("rebuild");
        let rock = repository.genre("rock").expect("rock genre");
        assert_eq!(
            rock.albums
                .iter()
                .map(|album| album.key.as_str())
                .collect::<Vec<_>>(),
            vec!["Mostly"]
        );
    }

    #[test]
    fn a_genre_page_reads_its_songs_and_search_matches_the_name() {
        let repository = repository();
        let tracks: Vec<Track> = (1..=5)
            .map(|i| track(&format!("r{i}"), Some("Rock"), None))
            .collect();
        repository
            .rebuild(&library(tracks.clone()))
            .expect("rebuild");
        assert_eq!(repository.tracks("rock"), tracks);
        assert_eq!(repository.matching("roc").len(), 1);
        assert!(repository.matching("jazz").is_empty());
        assert!(repository.genre("missing").is_none());
    }

    #[test]
    fn styles_at_another_model_version_do_not_file_a_song() {
        let repository = repository();
        let store = attic_store::open(Path::new(":memory:")).expect("in-memory store");
        let other = Genres::new(store.clone(), labels(), 2);
        save_styles(
            &repository,
            &[
                "Music/A/one.mp3",
                "Music/A/two.mp3",
                "Music/A/three.mp3",
                "Music/A/four.mp3",
                "Music/A/five.mp3",
            ],
        );
        let tracks: Vec<Track> = (1..=5)
            .map(|i| track(&format!("Music/A/{i}.mp3"), None, None))
            .collect();
        other.rebuild(&library(tracks)).expect("rebuild");
        assert!(other.genres().expect("built").is_empty());
    }

    #[test]
    fn bundled_labels_have_the_models_genres() {
        let parsed = bundled_labels().expect("bundled labels");
        assert_eq!(parsed.labels.len(), StyleLabels::COUNT);
        let trap = parsed
            .labels
            .iter()
            .position(|label| label == "Hip Hop---Trap")
            .expect("bundled trap style");
        let genres = core_genres::model_genres(
            &[core_genres::StyleScore {
                label: trap,
                score: 0.4,
            }],
            &Labels(&parsed),
        );
        assert_eq!(genres, vec!["Hip Hop"]);
    }
}
