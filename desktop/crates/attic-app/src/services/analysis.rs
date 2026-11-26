//! Port of analysis/AnalysisWorker.kt, AnalysisStore.kt, MoodScorer.kt and AnalysisProgress.kt.
//! Songs are worked through one at a time on a background thread, and every result is saved as soon
//! as its song is done, so stopping or closing the app loses nothing.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use attic_analysis::analyzer::{
    Analysis, AnalysisProgress, LOUDNESS_VERSION, MODEL_VERSION, MOOD_VERSION, MoodScorer,
    SongAnalyzer, measure_rows,
};
use attic_analysis::transition_meter::TRANSITIONS_VERSION;
use attic_core::models::{Library, Track};
use attic_core::records::SongStyles;
use attic_store::{Store, StoreError};
use crossbeam_channel::{Receiver, Sender, TryRecvError};
use parking_lot::Mutex;

/// Recently played songs go first, up to Android's 200.
pub const RECENT_FIRST: i32 = 200;
/// Mood scores are worked out this often, so new songs reach mixes before the run ends.
pub const MOOD_EVERY: usize = 50;
/// One batch of stored embeddings, as Android's MoodScorer reads them.
pub const MOOD_BATCH: i32 = 128;

const DONE_SHOWN: Duration = Duration::from_secs(6);
const WAIT_TICK: Duration = Duration::from_secs(2);

/// What a song still needs from the analysis worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisNeed {
    /// A decode and a model run: sound, styles, loudness and transitions come from that one decode.
    Full,
    /// Only loudness or transitions are missing: a decode with no model run, a second or two.
    Measure,
}

/// A song is done only once the model's work, its loudness and its transitions are all saved.
/// `finished` holds songs read with styles and a known embedding length, or found unreadable.
pub fn need(
    key: &str,
    finished: &HashSet<String>,
    measured: &HashSet<String>,
    transitioned: &HashSet<String>,
) -> Option<AnalysisNeed> {
    if !finished.contains(key) {
        Some(AnalysisNeed::Full)
    } else if !measured.contains(key) || !transitioned.contains(key) {
        Some(AnalysisNeed::Measure)
    } else {
        None
    }
}

/// Which songs the worker still has to visit, and in what order. Kept apart from the thread so the
/// decisions can be tested without a database. Songs missing loudness come first (it changes how
/// they sound), then songs radio cannot use yet, then quick transition backfills, then songs analysed
/// before Attic stored styles or embedding lengths. Within each group the most recently played come
/// first. A song needing the model gets everything else from the same decode.
pub fn plan(
    keys: &[String],
    finished: &HashSet<String>,
    analyzed: &HashSet<String>,
    measured: &HashSet<String>,
    transitioned: &HashSet<String>,
    recent: &[String],
) -> Vec<(String, AnalysisNeed)> {
    let order: HashMap<&str, usize> = recent
        .iter()
        .enumerate()
        .map(|(index, key)| (key.as_str(), index))
        .collect();
    let mut todo: Vec<(String, AnalysisNeed)> = keys
        .iter()
        .filter_map(|key| {
            need(key, finished, measured, transitioned).map(|what| (key.clone(), what))
        })
        .collect();
    todo.sort_by_key(|(key, what)| {
        let group = if *what == AnalysisNeed::Measure && !measured.contains(key) {
            0
        } else if *what == AnalysisNeed::Full && !analyzed.contains(key) {
            1
        } else if *what == AnalysisNeed::Measure {
            2
        } else {
            3
        };
        (
            group,
            order.get(key.as_str()).copied().unwrap_or(usize::MAX),
        )
    });
    todo
}

/// Whether analysis may run now. Android waits for a charger; desktop waits for mains power unless
/// the user started a run by hand, and pause holds it for this session.
pub trait PowerSource: Send + Sync {
    fn on_ac(&self) -> bool;
}

/// Reads the machine's power state. Windows and Linux are treated as always on AC for now: desktop
/// analysis is a background thread there, not a battery-constrained phone job.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemPower;

impl PowerSource for SystemPower {
    fn on_ac(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            macos_on_ac()
        }
        #[cfg(not(target_os = "macos"))]
        {
            true
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_on_ac() -> bool {
    match std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
    {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            if text.contains("'Battery Power'") {
                false
            } else {
                // 'AC Power', or no battery at all. Both let analysis run.
                true
            }
        }
        // The question is only whether to wait. Run rather than wait forever on a failed probe.
        _ => true,
    }
}

/// The worker thread's priority. The app runs analysis below playback and drawing; tests can ask for
/// normal priority so a loaded machine does not starve the worker they are waiting on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadPriority {
    Background,
    Normal,
}

/// Why the indicator is not moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    /// Paused by the user for this session.
    User,
    /// Waiting for mains power, as Android waits for a charger.
    OnBattery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisState {
    Idle,
    Running,
    Paused,
    Waiting,
    Done,
}

/// One read of progress for the rail's indicator, the Settings row and the moods page.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisSnapshot {
    pub state: AnalysisState,
    pub done: usize,
    pub total: usize,
    /// The key of the song being worked on, if one is.
    pub current: Option<String>,
    pub pause_reason: Option<PauseReason>,
}

impl AnalysisSnapshot {
    pub fn fraction(&self) -> f32 {
        let progress = AnalysisProgress {
            done: u32::try_from(self.done).unwrap_or(u32::MAX),
            total: u32::try_from(self.total).unwrap_or(u32::MAX),
            running: self.state == AnalysisState::Running,
        };
        progress.fraction()
    }
}

struct Shared {
    library: Arc<Library>,
    paused: bool,
    force_on_battery: bool,
    stop: bool,
    done: usize,
    total: usize,
    current: Option<String>,
    state: AnalysisState,
    pause_reason: Option<PauseReason>,
}

impl Shared {
    fn snapshot(&self) -> AnalysisSnapshot {
        AnalysisSnapshot {
            state: self.state,
            done: self.done,
            total: self.total,
            current: self.current.clone(),
            pause_reason: self.pause_reason,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Wake,
    Stop,
}

/// Runs song analysis while the app is open. Clones share one worker, its control channel and its
/// progress subscribers; no method waits for a song to finish.
#[derive(Clone)]
pub struct AnalysisService {
    store: Store,
    shared: Arc<Mutex<Shared>>,
    subscribers: Arc<Mutex<Vec<Sender<AnalysisSnapshot>>>>,
    commands: Sender<Command>,
    power: Arc<dyn PowerSource>,
}

impl AnalysisService {
    /// Starts a service that follows the machine's power state.
    pub fn new(store: Store, library: Library) -> Self {
        Self::with_power_source_and_priority(
            store,
            library,
            Arc::new(SystemPower),
            ThreadPriority::Background,
        )
    }

    /// Starts a service with an injected power source, so scheduling can be tested.
    pub fn with_power_source(store: Store, library: Library, power: Arc<dyn PowerSource>) -> Self {
        Self::with_power_source_and_priority(store, library, power, ThreadPriority::Background)
    }

    /// Starts a service with an injected power source and a chosen worker priority.
    pub fn with_power_source_and_priority(
        store: Store,
        library: Library,
        power: Arc<dyn PowerSource>,
        priority: ThreadPriority,
    ) -> Self {
        let total = library.tracks.len();
        let shared = Arc::new(Mutex::new(Shared {
            library: Arc::new(library),
            paused: false,
            force_on_battery: false,
            stop: false,
            done: 0,
            total,
            current: None,
            state: AnalysisState::Idle,
            pause_reason: None,
        }));
        let subscribers = Arc::new(Mutex::new(Vec::new()));
        let (commands, receiver) = crossbeam_channel::unbounded();
        if let Err(error) = thread::Builder::new()
            .name("song-analysis".to_owned())
            .spawn({
                let store = store.clone();
                let shared = Arc::clone(&shared);
                let subscribers = Arc::clone(&subscribers);
                let power = Arc::clone(&power);
                move || {
                    if priority == ThreadPriority::Background {
                        lower_priority();
                    }
                    worker_loop(store, shared, subscribers, receiver, power);
                }
            })
        {
            log::error!("Could not start the song analysis thread: {error}");
        }
        Self {
            store,
            shared,
            subscribers,
            commands,
            power,
        }
    }

    /// Replaces the library after a scan. A scan that adds songs starts analysis again, as Android's
    /// rescheduling does, even if the user had paused it.
    pub fn set_library(&self, library: Library) {
        let added = {
            let mut shared = self.shared.lock();
            let added = library
                .tracks
                .iter()
                .any(|track| shared.library.track(&track.key).is_none());
            shared.library = Arc::new(library);
            shared.total = shared.library.tracks.len();
            if added {
                shared.paused = false;
            }
            added
        };
        if added || !self.paused() {
            let _ = self.commands.send(Command::Wake);
        }
    }

    /// Holds analysis for this session.
    pub fn pause(&self) {
        {
            let mut shared = self.shared.lock();
            shared.paused = true;
            shared.state = AnalysisState::Paused;
            shared.pause_reason = Some(PauseReason::User);
        }
        self.publish();
        let _ = self.commands.send(Command::Wake);
    }

    /// Continues after a pause. On battery this leaves the worker waiting for mains power.
    pub fn resume(&self) {
        {
            let mut shared = self.shared.lock();
            shared.paused = false;
        }
        let _ = self.commands.send(Command::Wake);
    }

    /// Starts a run without waiting for mains power, as Android's "Analyse now" does.
    pub fn analyse_now_on_battery(&self) {
        {
            let mut shared = self.shared.lock();
            shared.paused = false;
            shared.force_on_battery = true;
        }
        let _ = self.commands.send(Command::Wake);
    }

    /// Stops for app exit. Progress already saved stays saved.
    pub fn stop(&self) {
        {
            let mut shared = self.shared.lock();
            shared.stop = true;
            shared.state = AnalysisState::Idle;
            shared.current = None;
            shared.pause_reason = None;
        }
        self.publish();
        let _ = self.commands.send(Command::Stop);
    }

    /// The current progress, for a screen that draws on its own frame clock.
    pub fn snapshot(&self) -> AnalysisSnapshot {
        self.shared.lock().snapshot()
    }

    /// A channel of progress snapshots, for the rail's indicator and the Settings row. The current
    /// snapshot is sent as soon as a receiver subscribes.
    pub fn subscribe(&self) -> Receiver<AnalysisSnapshot> {
        let (sender, receiver) = crossbeam_channel::unbounded();
        self.subscribers.lock().push(sender);
        let snapshot = self.snapshot();
        let mut subscribers = self.subscribers.lock();
        subscribers.retain(|sender| sender.send(snapshot.clone()).is_ok());
        receiver
    }

    fn paused(&self) -> bool {
        self.shared.lock().paused
    }

    fn publish(&self) {
        publish(&self.shared, &self.subscribers);
    }
}

#[cfg(target_os = "macos")]
fn lower_priority() {
    // Utility QoS keeps decoding and the model behind playback and drawing.
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
}

#[cfg(not(target_os = "macos"))]
fn lower_priority() {}

/// Waits briefly for a control message. A wake makes the worker rebuild its plan.
fn wait_command(
    commands: &Receiver<Command>,
    timeout: Duration,
    need_replan: &mut bool,
    shown_done: &mut bool,
) -> Option<Command> {
    match commands.recv_timeout(timeout) {
        Ok(Command::Wake) => {
            *need_replan = true;
            *shown_done = false;
            Some(Command::Wake)
        }
        Ok(Command::Stop) => Some(Command::Stop),
        Err(_) => None,
    }
}

fn publish(shared: &Mutex<Shared>, subscribers: &Mutex<Vec<Sender<AnalysisSnapshot>>>) {
    let snapshot = shared.lock().snapshot();
    let mut senders = subscribers.lock();
    senders.retain(|sender| sender.send(snapshot.clone()).is_ok());
}

fn set_state(
    shared: &Mutex<Shared>,
    subscribers: &Mutex<Vec<Sender<AnalysisSnapshot>>>,
    state: AnalysisState,
    reason: Option<PauseReason>,
) {
    {
        let mut inner = shared.lock();
        inner.state = state;
        inner.pause_reason = reason;
    }
    publish(shared, subscribers);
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

fn set_of(keys: Vec<String>) -> HashSet<String> {
    keys.into_iter().collect()
}

/// Builds the day's plan from the store's key queries and the current library.
fn plan_for(
    store: &Store,
    shared: &Mutex<Shared>,
) -> Result<(Vec<(Track, AnalysisNeed)>, usize), StoreError> {
    let (library, total) = {
        let inner = shared.lock();
        (Arc::clone(&inner.library), inner.library.tracks.len())
    };
    let finished = set_of(store.finished_keys_now(MODEL_VERSION)?);
    let analyzed = set_of(store.analyzed_keys_now(MODEL_VERSION)?);
    let measured = set_of(store.measured_keys_now(LOUDNESS_VERSION)?);
    let transitioned = set_of(store.transitioned_keys_now(TRANSITIONS_VERSION)?);
    let recent = store.recent_keys(RECENT_FIRST)?;
    let complete =
        set_of(store.complete_keys(MODEL_VERSION, LOUDNESS_VERSION, TRANSITIONS_VERSION)?);
    let done = library
        .tracks
        .iter()
        .filter(|track| complete.contains(&track.key))
        .count();
    let keys: Vec<String> = library
        .tracks
        .iter()
        .map(|track| track.key.clone())
        .collect();
    let todo = plan(
        &keys,
        &finished,
        &analyzed,
        &measured,
        &transitioned,
        &recent,
    )
    .into_iter()
    .filter_map(|(key, what)| library.track(&key).map(|track| (track.clone(), what)))
    .collect();
    {
        let mut inner = shared.lock();
        inner.done = done;
        inner.total = total;
    }
    Ok((todo, total))
}

fn worker_loop(
    store: Store,
    shared: Arc<Mutex<Shared>>,
    subscribers: Arc<Mutex<Vec<Sender<AnalysisSnapshot>>>>,
    commands: Receiver<Command>,
    power: Arc<dyn PowerSource>,
) {
    let mut need_replan = true;
    let mut shown_done = false;
    let mut done_until: Option<Instant> = None;
    // Kotlin's MoodScorer keeps its heads loaded between batches; so does this worker.
    let mut scorer = MoodScorer::new();
    loop {
        loop {
            match commands.try_recv() {
                Ok(Command::Stop) => return,
                Ok(Command::Wake) => {
                    need_replan = true;
                    shown_done = false;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let (stop, paused, allowed) = {
            let inner = shared.lock();
            (
                inner.stop,
                inner.paused,
                !inner.paused && (inner.force_on_battery || power.on_ac()),
            )
        };
        if stop {
            return;
        }
        if !allowed {
            shown_done = false;
            set_state(
                &shared,
                &subscribers,
                if paused {
                    AnalysisState::Paused
                } else {
                    AnalysisState::Waiting
                },
                Some(if paused {
                    PauseReason::User
                } else {
                    PauseReason::OnBattery
                }),
            );
            need_replan = true;
            if wait_command(&commands, WAIT_TICK, &mut need_replan, &mut shown_done)
                == Some(Command::Stop)
            {
                return;
            }
            continue;
        }
        if let Some(until) = done_until {
            if Instant::now() < until {
                if wait_command(
                    &commands,
                    until - Instant::now(),
                    &mut need_replan,
                    &mut shown_done,
                ) == Some(Command::Stop)
                {
                    return;
                }
                continue;
            }
            done_until = None;
            set_state(&shared, &subscribers, AnalysisState::Idle, None);
        }
        if !need_replan {
            if wait_command(&commands, WAIT_TICK, &mut need_replan, &mut shown_done)
                == Some(Command::Stop)
            {
                return;
            }
            continue;
        }
        need_replan = false;
        match plan_for(&store, &shared) {
            Ok((todo, _total)) if todo.is_empty() => {
                if !shown_done {
                    score_missing(&store, &shared, &mut scorer);
                    {
                        let mut inner = shared.lock();
                        inner.done = inner.total;
                        inner.current = None;
                        inner.force_on_battery = false;
                    }
                    set_state(&shared, &subscribers, AnalysisState::Done, None);
                    shown_done = true;
                    done_until = Some(Instant::now() + DONE_SHOWN);
                }
                let left = done_until
                    .map(|until| until.saturating_duration_since(Instant::now()))
                    .unwrap_or(WAIT_TICK);
                if wait_command(
                    &commands,
                    left.max(Duration::from_millis(1)),
                    &mut need_replan,
                    &mut shown_done,
                ) == Some(Command::Stop)
                {
                    return;
                }
                if done_until.is_some_and(|until| Instant::now() >= until) {
                    done_until = None;
                    set_state(&shared, &subscribers, AnalysisState::Idle, None);
                }
            }
            Ok((todo, total)) => {
                shown_done = false;
                run_plan(
                    &store,
                    &shared,
                    &subscribers,
                    power.as_ref(),
                    todo,
                    total,
                    &mut scorer,
                );
                need_replan = true;
            }
            Err(error) => {
                log::error!("Could not plan song analysis: {error}");
                need_replan = true;
                if wait_command(&commands, WAIT_TICK, &mut need_replan, &mut shown_done)
                    == Some(Command::Stop)
                {
                    return;
                }
            }
        }
    }
}

/// Saves the rows of one full analysis. A song that already had an embedding keeps it when its file
/// cannot be read now; it gets an empty styles row and an unknown length so it is not tried again.
fn save_full(store: &Store, key: &str, analysis: Analysis, had_embedding: bool) {
    let keep_old = analysis.sound.is_none() && had_embedding;
    let empty_styles = SongStyles {
        track_key: key.to_owned(),
        model_version: MODEL_VERSION,
        top: Vec::new(),
    };
    let analysis_row = if keep_old {
        None
    } else {
        analysis.song_analysis.as_ref()
    };
    let styles_row = if keep_old {
        match store.has_styles(key, MODEL_VERSION) {
            Ok(false) => Some(&empty_styles),
            Ok(true) => None,
            Err(error) => {
                log::warn!("Could not read styles for {key}: {error}");
                None
            }
        }
    } else {
        analysis.styles.as_ref()
    };
    if let Err(error) = store.save_song_analysis(
        analysis_row,
        styles_row,
        Some(&analysis.loudness),
        Some(&analysis.transitions),
    ) {
        log::warn!("Could not save the analysis of {key}: {error}");
    }
    if keep_old && let Err(error) = store.mark_norm_unknown(key) {
        log::warn!("Could not mark the embedding length of {key} as unknown: {error}");
    }
}

/// Leaves no song shown as current after the worker stops or leaves a plan.
fn clear_current(shared: &Mutex<Shared>, subscribers: &Mutex<Vec<Sender<AnalysisSnapshot>>>) {
    {
        let mut inner = shared.lock();
        inner.current = None;
    }
    publish(shared, subscribers);
}

fn run_plan(
    store: &Store,
    shared: &Mutex<Shared>,
    subscribers: &Mutex<Vec<Sender<AnalysisSnapshot>>>,
    power: &dyn PowerSource,
    todo: Vec<(Track, AnalysisNeed)>,
    total: usize,
    scorer: &mut MoodScorer,
) {
    let mut analyzer: Option<SongAnalyzer> = None;
    let mut analyzed: HashSet<String> = match store.analyzed_keys_now(MODEL_VERSION) {
        Ok(keys) => keys.into_iter().collect(),
        Err(error) => {
            log::warn!("Could not read analysed keys: {error}");
            HashSet::new()
        }
    };
    let mut since_moods = 0;
    set_state(shared, subscribers, AnalysisState::Running, None);
    for (track, what) in todo {
        let allowed = {
            let inner = shared.lock();
            if inner.stop {
                clear_current(shared, subscribers);
                return;
            }
            !inner.paused && (inner.force_on_battery || power.on_ac())
        };
        if !allowed {
            clear_current(shared, subscribers);
            return;
        }
        let started = Instant::now();
        let key = track.key.clone();
        let now = now_ms();
        {
            let mut inner = shared.lock();
            inner.current = Some(key.clone());
        }
        publish(shared, subscribers);
        match what {
            AnalysisNeed::Full => {
                if analyzer.is_none() {
                    match SongAnalyzer::new() {
                        Ok(new_analyzer) => analyzer = Some(new_analyzer),
                        Err(error) => {
                            log::error!("Could not load the sound model: {error}");
                            clear_current(shared, subscribers);
                            return;
                        }
                    }
                }
                if let Some(analyzer) = analyzer.as_mut() {
                    let result = analyzer.analyze(&key, &track.path, now);
                    let transition_ms = u128::from(result.transition_nanos) / 1_000_000;
                    save_full(store, &key, result, analyzed.contains(&key));
                    analyzed.insert(key.clone());
                    log::info!(
                        "Analysed in {} ms (transitions {transition_ms} ms): {key}",
                        started.elapsed().as_millis(),
                    );
                }
            }
            AnalysisNeed::Measure => {
                let (loudness, transitions) = measure_rows(&key, &track.path, now);
                if let Err(error) = store.save_measured(&loudness, &transitions) {
                    log::warn!("Could not save what was measured for {key}: {error}");
                }
                log::info!("Measured in {} ms: {key}", started.elapsed().as_millis());
            }
        }
        {
            let mut inner = shared.lock();
            inner.done += 1;
            inner.total = total;
            inner.current = Some(key);
        }
        publish(shared, subscribers);
        // Mood scores come from the saved embeddings, a batch at a time, so mixes can use new songs
        // before the whole library has been analysed.
        since_moods += 1;
        if since_moods >= MOOD_EVERY {
            score_missing(store, shared, scorer);
            since_moods = 0;
        }
    }
    clear_current(shared, subscribers);
}

/// Scores every embedding that is missing, stale, or approximate while its length is now known.
/// Each batch is written as it finishes, so a stop loses at most one batch.
fn score_missing(store: &Store, shared: &Mutex<Shared>, scorer: &mut MoodScorer) {
    loop {
        if shared.lock().stop {
            return;
        }
        let rows = match store.mood_inputs(MODEL_VERSION, MOOD_VERSION, MOOD_BATCH) {
            Ok(rows) => rows,
            Err(error) => {
                log::warn!("Could not read embeddings to score: {error}");
                return;
            }
        };
        if rows.is_empty() {
            return;
        }
        let scored = match scorer.score_batch(&rows) {
            Ok(scored) => scored,
            Err(error) => {
                log::error!("Could not score moods: {error}");
                return;
            }
        };
        if let Err(error) = store.save_moods(&scored) {
            log::warn!("Could not save mood scores: {error}");
            return;
        }
        // A full batch may be followed by more; a short one was the last.
        if rows.len() < MOOD_BATCH as usize {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use attic_analysis::mood_heads::MoodSignals;
    use attic_core::records::{SongAnalysis, SongLoudness, SongTransitions};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    fn key_set(keys: &[&str]) -> HashSet<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    fn strings(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    fn track(key: &str, path: &str) -> Track {
        Track {
            key: key.to_owned(),
            media_id: 0,
            title: key.to_owned(),
            artist: "Artist".to_owned(),
            artist_keys: vec![],
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 1_000,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from(path),
        }
    }

    fn library(tracks: Vec<Track>) -> Library {
        Library::new(tracks, vec![], vec![], vec![])
    }

    fn store() -> Result<Store, StoreError> {
        attic_store::open(Path::new(":memory:"))
    }

    struct FakePower {
        on_ac: AtomicBool,
    }

    impl FakePower {
        fn new(on_ac: bool) -> Arc<Self> {
            Arc::new(Self {
                on_ac: AtomicBool::new(on_ac),
            })
        }

        fn set(&self, on_ac: bool) {
            self.on_ac.store(on_ac, Ordering::SeqCst);
        }
    }

    impl PowerSource for FakePower {
        fn on_ac(&self) -> bool {
            self.on_ac.load(Ordering::SeqCst)
        }
    }

    /// A WAV with enough audio for one EffNet patch: 128 mel frames at a 256-sample hop is about
    /// 2.1 s, while the bundled tone.wav is only one second.
    struct TempTone(PathBuf);

    impl Drop for TempTone {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn long_tone() -> Result<TempTone, std::io::Error> {
        const RATE: u32 = 16_000;
        const SAMPLES: u32 = RATE * 3;
        let mut wav = Vec::with_capacity(44 + SAMPLES as usize * 2);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + SAMPLES * 2).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&RATE.to_le_bytes());
        wav.extend_from_slice(&(RATE * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(SAMPLES * 2).to_le_bytes());
        for i in 0..SAMPLES {
            let t = f64::from(i) / f64::from(RATE);
            let value =
                (0.3 * f64::from(i16::MAX) * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16;
            wav.extend_from_slice(&value.to_le_bytes());
        }
        let path = std::env::temp_dir().join(format!(
            "attic-analysis-tone-{}-{}.wav",
            std::process::id(),
            now_ms()
        ));
        std::fs::write(&path, wav)?;
        Ok(TempTone(path))
    }

    fn wait_for(
        service: &AnalysisService,
        receiver: &Receiver<AnalysisSnapshot>,
        wanted: AnalysisState,
    ) -> AnalysisSnapshot {
        wait_for_observing(service, receiver, wanted, &mut |_| {})
    }

    /// A loaded machine starves a background worker, so tests wait long enough for the model and
    /// decode. `observe` sees every published snapshot on the way to `wanted`.
    fn wait_for_observing(
        service: &AnalysisService,
        receiver: &Receiver<AnalysisSnapshot>,
        wanted: AnalysisState,
        observe: &mut impl FnMut(&AnalysisSnapshot),
    ) -> AnalysisSnapshot {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let snapshot = service.snapshot();
            observe(&snapshot);
            if snapshot.state == wanted {
                return snapshot;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "never reached {wanted:?}: {snapshot:?}");
            if let Ok(update) = receiver.recv_timeout(left.min(WAIT_TICK)) {
                observe(&update);
                while let Ok(update) = receiver.try_recv() {
                    observe(&update);
                }
            }
        }
    }

    #[test]
    fn a_song_is_done_only_once_model_loudness_and_transitions_are_saved() {
        let all = key_set(&["a"]);
        let none = HashSet::new();
        for finished in [&none, &all] {
            for measured in [&none, &all] {
                for transitioned in [&none, &all] {
                    let expected = if finished != &all {
                        Some(AnalysisNeed::Full)
                    } else if measured != &all || transitioned != &all {
                        Some(AnalysisNeed::Measure)
                    } else {
                        None
                    };
                    assert_eq!(need("a", finished, measured, transitioned), expected);
                }
            }
        }
    }

    #[test]
    fn a_song_missing_styles_loudness_and_transitions_gets_one_full_decode() {
        let todo = plan(
            &strings(&["old"]),
            &HashSet::new(),
            &key_set(&["old"]),
            &HashSet::new(),
            &HashSet::new(),
            &[],
        );
        assert_eq!(todo, vec![("old".to_owned(), AnalysisNeed::Full)]);
    }

    #[test]
    fn loudness_first_then_new_songs_then_transitions_backfill_then_styles() {
        let todo = plan(
            &strings(&["styles", "transitions", "new", "loudness", "done"]),
            &key_set(&["transitions", "loudness", "done"]),
            &key_set(&["styles", "transitions", "loudness", "done"]),
            &key_set(&["transitions", "done"]),
            &key_set(&["loudness", "done"]),
            &[],
        );
        assert_eq!(
            todo,
            vec![
                ("loudness".to_owned(), AnalysisNeed::Measure),
                ("new".to_owned(), AnalysisNeed::Full),
                ("transitions".to_owned(), AnalysisNeed::Measure),
                ("styles".to_owned(), AnalysisNeed::Full),
            ]
        );
    }

    #[test]
    fn a_library_analysed_before_transitions_needs_only_quick_decodes() {
        let keys = strings(&["a", "b", "c"]);
        let all = key_set(&["a", "b", "c"]);
        let todo = plan(&keys, &all, &all, &all, &HashSet::new(), &strings(&["b"]));
        assert_eq!(
            todo.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            vec!["b", "a", "c"]
        );
        assert!(todo.iter().all(|(_, what)| *what == AnalysisNeed::Measure));
    }

    #[test]
    fn recently_played_songs_come_first_within_a_group() {
        let todo = plan(
            &strings(&["a", "b", "c"]),
            &HashSet::new(),
            &HashSet::new(),
            &HashSet::new(),
            &HashSet::new(),
            &strings(&["c", "b"]),
        );
        assert_eq!(
            todo.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(),
            vec!["c", "b", "a"]
        );
    }

    #[test]
    fn an_unreadable_file_is_not_retried_until_a_version_changes() -> Result<(), StoreError> {
        let store = store()?;
        store.save_song_analysis(
            Some(&SongAnalysis {
                track_key: "old".to_owned(),
                model_version: MODEL_VERSION,
                embedding: None,
                chroma: None,
                analyzed_at: 1,
                embedding_norm: None,
            }),
            Some(&SongStyles {
                track_key: "old".to_owned(),
                model_version: MODEL_VERSION,
                top: Vec::new(),
            }),
            Some(&SongLoudness {
                track_key: "old".to_owned(),
                version: LOUDNESS_VERSION,
                integrated_lufs: None,
                sample_peak: None,
                measured_at: 1,
            }),
            Some(&SongTransitions {
                track_key: "old".to_owned(),
                version: TRANSITIONS_VERSION,
                decoded_ms: None,
                audio_start_ms: None,
                audio_end_ms: None,
                outro_start_ms: None,
                intro_bpm: None,
                intro_beat_ms: None,
                intro_beat_confidence: None,
                outro_bpm: None,
                outro_beat_ms: None,
                outro_beat_confidence: None,
                energy: None,
                key: None,
                key_confidence: None,
                intro_energy: None,
                outro_energy: None,
                measured_at: 1,
            }),
        )?;
        let finished = set_of(store.finished_keys_now(MODEL_VERSION)?);
        let analyzed = set_of(store.analyzed_keys_now(MODEL_VERSION)?);
        let measured = set_of(store.measured_keys_now(LOUDNESS_VERSION)?);
        let transitioned = set_of(store.transitioned_keys_now(TRANSITIONS_VERSION)?);
        let todo = plan(
            &strings(&["old"]),
            &finished,
            &analyzed,
            &measured,
            &transitioned,
            &[],
        );
        assert!(todo.is_empty());
        // A version bump makes only the stale step run again.
        let stale = plan(
            &strings(&["old"]),
            &finished,
            &analyzed,
            &measured,
            &HashSet::new(),
            &[],
        );
        assert_eq!(stale, vec![("old".to_owned(), AnalysisNeed::Measure)]);
        Ok(())
    }

    #[test]
    fn a_version_bump_reruns_only_the_stale_step() -> Result<(), StoreError> {
        let store = store()?;
        store.save_song_analysis(
            Some(&SongAnalysis {
                track_key: "a".to_owned(),
                model_version: MODEL_VERSION,
                embedding: Some(vec![0; 4]),
                chroma: Some(vec![0; 12]),
                analyzed_at: 1,
                embedding_norm: Some(1.0),
            }),
            Some(&SongStyles {
                track_key: "a".to_owned(),
                model_version: MODEL_VERSION,
                top: vec![0; 20],
            }),
            Some(&SongLoudness {
                track_key: "a".to_owned(),
                version: LOUDNESS_VERSION,
                integrated_lufs: Some(-18.0),
                sample_peak: Some(0.9),
                measured_at: 1,
            }),
            None,
        )?;
        let finished = set_of(store.finished_keys_now(MODEL_VERSION)?);
        let analyzed = set_of(store.analyzed_keys_now(MODEL_VERSION)?);
        let measured = set_of(store.measured_keys_now(LOUDNESS_VERSION)?);
        let transitioned = set_of(store.transitioned_keys_now(TRANSITIONS_VERSION)?);
        assert_eq!(
            plan(
                &strings(&["a"]),
                &finished,
                &analyzed,
                &measured,
                &transitioned,
                &[]
            ),
            vec![("a".to_owned(), AnalysisNeed::Measure)]
        );
        // A new model version asks for the full decode, with no second pass for the still-current rows.
        let stale_model = plan(
            &strings(&["a"]),
            &HashSet::new(),
            &HashSet::new(),
            &measured,
            &transitioned,
            &[],
        );
        assert_eq!(stale_model, vec![("a".to_owned(), AnalysisNeed::Full)]);
        Ok(())
    }

    #[test]
    fn an_unreadable_file_is_saved_once_and_not_retried() -> Result<(), StoreError> {
        let store = store()?;
        store.save_song_analysis(
            Some(&SongAnalysis {
                track_key: "bad".to_owned(),
                model_version: MODEL_VERSION,
                embedding: Some(vec![0; 4]),
                chroma: Some(vec![0; 12]),
                analyzed_at: 1,
                embedding_norm: Some(1.0),
            }),
            Some(&SongStyles {
                track_key: "bad".to_owned(),
                model_version: MODEL_VERSION,
                top: vec![0; 20],
            }),
            Some(&SongLoudness {
                track_key: "bad".to_owned(),
                version: LOUDNESS_VERSION,
                integrated_lufs: Some(-18.0),
                sample_peak: Some(0.9),
                measured_at: 1,
            }),
            None,
        )?;
        let missing = "/no/such/attic-fixture.mp3";
        let service = AnalysisService::with_power_source(
            store.clone(),
            library(vec![track("bad", missing)]),
            FakePower::new(true),
        );
        let receiver = service.subscribe();
        wait_for(&service, &receiver, AnalysisState::Done);
        service.stop();
        let transitions = store.transitioned_keys_now(TRANSITIONS_VERSION)?;
        assert_eq!(transitions, strings(&["bad"]));
        // The row records that the file was unreadable, so radio skips it too.
        assert!(store.transitions(TRANSITIONS_VERSION)?.is_empty());
        let finished = set_of(store.finished_keys_now(MODEL_VERSION)?);
        let analyzed = set_of(store.analyzed_keys_now(MODEL_VERSION)?);
        let measured = set_of(store.measured_keys_now(LOUDNESS_VERSION)?);
        let transitioned = set_of(transitions);
        assert!(
            plan(
                &strings(&["bad"]),
                &finished,
                &analyzed,
                &measured,
                &transitioned,
                &[],
            )
            .is_empty()
        );
        Ok(())
    }

    #[test]
    fn pause_resume_and_power_change_the_state_on_a_fake_source() -> Result<(), StoreError> {
        let store = store()?;
        let power = FakePower::new(false);
        let service = AnalysisService::with_power_source(store, library(vec![]), power.clone());
        let receiver = service.subscribe();
        let waiting = wait_for(&service, &receiver, AnalysisState::Waiting);
        assert_eq!(waiting.pause_reason, Some(PauseReason::OnBattery));
        service.pause();
        assert!(matches!(
            service.snapshot(),
            AnalysisSnapshot {
                state: AnalysisState::Paused,
                pause_reason: Some(PauseReason::User),
                ..
            }
        ));
        service.resume();
        wait_for(&service, &receiver, AnalysisState::Waiting);
        power.set(true);
        wait_for(&service, &receiver, AnalysisState::Done);
        service.stop();
        Ok(())
    }

    #[test]
    fn progress_is_published_with_the_counts() -> Result<(), StoreError> {
        let store = store()?;
        let service =
            AnalysisService::with_power_source(store, library(vec![]), FakePower::new(true));
        let receiver = service.subscribe();
        let snapshot = wait_for(&service, &receiver, AnalysisState::Done);
        assert_eq!((snapshot.done, snapshot.total), (0, 0));
        assert_eq!(snapshot.fraction(), 0.0);
        assert_eq!(snapshot.current, None);
        service.stop();
        Ok(())
    }

    #[test]
    fn an_end_to_end_analysis_saves_every_row() -> Result<(), Box<dyn std::error::Error>> {
        let store = store()?;
        let tone = long_tone()?;
        let track = track("tone", &tone.0.to_string_lossy());
        let service = AnalysisService::with_power_source_and_priority(
            store.clone(),
            library(vec![track]),
            FakePower::new(true),
            ThreadPriority::Normal,
        );
        let receiver = service.subscribe();
        let started = Instant::now();
        let mut saw_current = false;
        let snapshot = wait_for_observing(&service, &receiver, AnalysisState::Done, &mut |s| {
            if s.state == AnalysisState::Running && s.current.as_deref() == Some("tone") {
                saw_current = true;
            }
        });
        let elapsed = started.elapsed();
        service.stop();
        assert_eq!(snapshot.done, 1);
        assert_eq!(snapshot.total, 1);
        assert!(
            saw_current,
            "the worker never published the song as current"
        );
        println!("analysed one fixture in {:?}", elapsed);
        let analysis = store.embeddings(MODEL_VERSION)?;
        assert_eq!(analysis.len(), 1);
        assert_eq!(analysis[0].embedding.len(), 1280 * 4);
        assert_eq!(store.styles_now(MODEL_VERSION)?.len(), 1);
        assert_eq!(store.measured_keys_now(LOUDNESS_VERSION)?.len(), 1);
        assert_eq!(store.transitioned_keys_now(TRANSITIONS_VERSION)?.len(), 1);
        assert_eq!(store.mood_count(MOOD_VERSION)?, 1);
        let moods = store.moods(MOOD_VERSION)?;
        assert_eq!(moods[0].scores.len(), MoodSignals::SIZE * 2);
        Ok(())
    }
}
