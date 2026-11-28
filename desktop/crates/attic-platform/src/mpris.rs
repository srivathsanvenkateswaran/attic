//! Attic's MPRIS 2 service on Linux.
//!
//! souvlaki publishes a frozen position and cannot emit `Seeked`, so panels count from an old
//! anchor after a seek. This service owns the anchor and answers `Position` with anchor + elapsed
//! while playing. It runs on one thread with zbus's blocking connection; command events go back to
//! the app on the same channel souvlaki used.
//!
//! A missing session bus is not an error for the app. The thread logs once and stops, and the
//! media controls become a no-op.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{RecvTimeoutError, Sender, unbounded};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, Value};

use crate::media_controls::{
    MediaCommand, MediaControlsError, MetadataValue, PlaybackState, SeekDirection,
    metadata_entries, mime_types, position_micros,
};

const BUS_NAME: &str = "org.mpris.MediaPlayer2.attic";
const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

#[derive(Debug)]
pub(crate) struct MprisControls {
    events: Option<Sender<ServiceEvent>>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone, Debug)]
enum ServiceEvent {
    Metadata(Vec<(&'static str, MetadataValue)>),
    Playback {
        state: PlaybackState,
        position: Duration,
    },
    Seeked(Duration),
    Volume(f64),
    Kill,
}

impl MprisControls {
    /// Start the service. `commands` is the channel the app drains every frame.
    pub(crate) fn new(commands: Sender<MediaCommand>) -> Self {
        let (events, rx) = unbounded();
        let service_events = events.clone();
        let thread = thread::Builder::new()
            .name("attic-mpris".to_owned())
            .spawn(move || {
                if let Err(error) = run_service(service_events, rx, commands) {
                    log::warn!("MPRIS is unavailable: {error}");
                }
            });
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(error) => {
                log::warn!("cannot start the MPRIS thread: {error}");
                None
            }
        };
        Self {
            events: Some(events),
            thread,
        }
    }

    pub(crate) fn set_metadata(
        &self,
        entries: Vec<(&'static str, MetadataValue)>,
    ) -> Result<(), MediaControlsError> {
        self.send(ServiceEvent::Metadata(entries))
    }

    pub(crate) fn set_playback(
        &self,
        state: PlaybackState,
        position: Duration,
    ) -> Result<(), MediaControlsError> {
        self.send(ServiceEvent::Playback { state, position })
    }

    pub(crate) fn set_seeked(&self, position: Duration) -> Result<(), MediaControlsError> {
        self.send(ServiceEvent::Seeked(position))
    }

    pub(crate) fn set_volume(&self, volume: f64) -> Result<(), MediaControlsError> {
        self.send(ServiceEvent::Volume(volume.clamp(0.0, 1.0)))
    }

    fn send(&self, event: ServiceEvent) -> Result<(), MediaControlsError> {
        match &self.events {
            Some(events) if events.send(event).is_ok() => Ok(()),
            _ => Err(MediaControlsError::Unavailable),
        }
    }
}

impl Drop for MprisControls {
    fn drop(&mut self) {
        if let Some(events) = self.events.take() {
            let _ = events.send(ServiceEvent::Kill);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// State both the interface getters and the service loop read. The loop writes it before it emits
/// the matching property change or `Seeked`, so clients never see a stale property.
#[derive(Debug)]
struct SharedState {
    metadata: HashMap<&'static str, Value<'static>>,
    track_id: String,
    playback: PlaybackState,
    anchor_micros: i64,
    anchored_at: Instant,
    duration: Option<Duration>,
    volume: f64,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            metadata: metadata_values(metadata_entries(&crate::media_controls::MprisMetadata {
                track_id: NO_TRACK.to_owned(),
                length: None,
                art_url: None,
                title: None,
                artist: None,
                album: None,
            })),
            track_id: NO_TRACK.to_owned(),
            playback: PlaybackState::Stopped,
            anchor_micros: 0,
            anchored_at: Instant::now(),
            duration: None,
            volume: 1.0,
        }
    }
}

impl SharedState {
    fn position(&self) -> i64 {
        position_micros(
            self.playback,
            self.anchor_micros,
            Instant::now().saturating_duration_since(self.anchored_at),
            self.duration,
        )
    }

    fn set_anchor(&mut self, position: Duration) {
        self.anchor_micros = i64::try_from(position.as_micros()).unwrap_or(i64::MAX);
        self.anchored_at = Instant::now();
    }

    fn clamp(&self, micros: i64) -> i64 {
        let max = self.duration.map_or(i64::MAX, |duration| {
            i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
        });
        micros.clamp(0, max)
    }
}

fn metadata_values(
    entries: Vec<(&'static str, MetadataValue)>,
) -> HashMap<&'static str, Value<'static>> {
    entries
        .into_iter()
        .map(|(key, value)| {
            let value = match value {
                MetadataValue::Text(text) => Value::new(text),
                MetadataValue::List(list) => Value::new(list),
                MetadataValue::Integer(integer) => Value::new(integer),
                MetadataValue::Path(path) => Value::new(ObjectPath::from_string_unchecked(path)),
            };
            (key, value)
        })
        .collect()
}

#[derive(Debug)]
struct AppInterface {
    commands: Sender<MediaCommand>,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl AppInterface {
    fn raise(&self) {
        let _ = self.commands.send(MediaCommand::Raise);
    }

    fn quit(&self) {
        let _ = self.commands.send(MediaCommand::Quit);
    }

    #[zbus(property)]
    fn identity(&self) -> &'static str {
        "Attic"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &'static str {
        "attic"
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<&'static str> {
        vec!["file"]
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        mime_types(attic_library::AUDIO_EXTENSIONS)
    }
}

#[derive(Debug)]
struct PlayerInterface {
    shared: Arc<Mutex<SharedState>>,
    commands: Sender<MediaCommand>,
    events: Sender<ServiceEvent>,
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl PlayerInterface {
    fn play(&self) {
        let _ = self.commands.send(MediaCommand::Play);
    }

    fn pause(&self) {
        let _ = self.commands.send(MediaCommand::Pause);
    }

    fn play_pause(&self) {
        let _ = self.commands.send(MediaCommand::Toggle);
    }

    fn stop(&self) {
        let _ = self.commands.send(MediaCommand::Stop);
    }

    fn next(&self) {
        let _ = self.commands.send(MediaCommand::Next);
    }

    fn previous(&self) {
        let _ = self.commands.send(MediaCommand::Previous);
    }

    /// MPRIS sends a signed microsecond offset. Panels move their own clock by it, so answer with
    /// `Seeked` at the position Attic will actually play. The signal goes through the service
    /// loop, never out of a D-Bus method callback.
    fn seek(&self, offset: i64) {
        let position = {
            let mut shared = self.shared.lock().unwrap();
            let target = shared.clamp(shared.position().saturating_add(offset));
            shared.set_anchor(Duration::from_micros(target.max(0) as u64));
            target
        };
        let direction = if offset < 0 {
            SeekDirection::Backward
        } else {
            SeekDirection::Forward
        };
        let _ = self.commands.send(MediaCommand::SeekBy {
            direction,
            offset: Duration::from_micros(offset.unsigned_abs()),
        });
        let _ = self.events.send(ServiceEvent::Seeked(Duration::from_micros(
            position.max(0) as u64
        )));
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let (accepted, target) = {
            let mut shared = self.shared.lock().unwrap();
            if track_id.as_str() != shared.track_id {
                (false, 0)
            } else {
                let target = shared.clamp(position);
                shared.set_anchor(Duration::from_micros(target.max(0) as u64));
                (true, target)
            }
        };
        if !accepted {
            return;
        }
        let _ = self
            .commands
            .send(MediaCommand::SetPosition(Duration::from_micros(
                target as u64,
            )));
        let _ = self
            .events
            .send(ServiceEvent::Seeked(Duration::from_micros(target as u64)));
    }

    fn open_uri(&self, uri: String) {
        let _ = self.commands.send(MediaCommand::OpenUri(uri));
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        match self.shared.lock().unwrap().playback {
            PlaybackState::Stopped => "Stopped",
            PlaybackState::Paused => "Paused",
            PlaybackState::Playing => "Playing",
        }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        self.shared.lock().unwrap().metadata.clone()
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        self.shared.lock().unwrap().position()
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.shared.lock().unwrap().volume
    }

    #[zbus(property)]
    fn set_volume(&mut self, volume: f64) {
        let volume = volume.clamp(0.0, 1.0);
        self.shared.lock().unwrap().volume = volume;
        let _ = self.commands.send(MediaCommand::SetVolume(volume));
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

fn run_service(
    events: Sender<ServiceEvent>,
    rx: crossbeam_channel::Receiver<ServiceEvent>,
    commands: Sender<MediaCommand>,
) -> zbus::Result<()> {
    let connection = zbus::blocking::Connection::session()?;
    connection.request_name(BUS_NAME)?;

    let shared = Arc::new(Mutex::new(SharedState::default()));
    let app = AppInterface {
        commands: commands.clone(),
    };
    let player = PlayerInterface {
        shared: shared.clone(),
        commands,
        events,
    };
    let server = connection.object_server();
    server.at(OBJECT_PATH, app)?;
    server.at(OBJECT_PATH, player)?;
    let player_ref = server.interface::<_, PlayerInterface>(OBJECT_PATH)?;

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(ServiceEvent::Kill) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => continue,
            Ok(event) => {
                let emitter = player_ref.signal_emitter();
                match event {
                    ServiceEvent::Metadata(entries) => {
                        let track_id = entries
                            .iter()
                            .find(|(key, _)| *key == "mpris:trackid")
                            .and_then(|(_, value)| match value {
                                MetadataValue::Path(path) => Some(path.clone()),
                                _ => None,
                            })
                            .unwrap_or_else(|| NO_TRACK.to_owned());
                        let duration = entries
                            .iter()
                            .find(|(key, _)| *key == "mpris:length")
                            .and_then(|(_, value)| match value {
                                MetadataValue::Integer(micros) => {
                                    u64::try_from(*micros).ok().map(Duration::from_micros)
                                }
                                _ => None,
                            });
                        let values = metadata_values(entries);
                        let mut shared = shared.lock().unwrap();
                        shared.track_id = track_id;
                        shared.duration = duration;
                        shared.metadata = values;
                        shared.anchor_micros = 0;
                        shared.anchored_at = Instant::now();
                        drop(shared);
                        zbus::block_on(player_ref.get().metadata_changed(emitter))?;
                    }
                    ServiceEvent::Playback { state, position } => {
                        let mut shared = shared.lock().unwrap();
                        shared.playback = state;
                        shared.set_anchor(position);
                        drop(shared);
                        zbus::block_on(player_ref.get().playback_status_changed(emitter))?;
                    }
                    ServiceEvent::Seeked(position) => {
                        let mut shared = shared.lock().unwrap();
                        shared.set_anchor(position);
                        let micros = shared.anchor_micros;
                        drop(shared);
                        zbus::block_on(PlayerInterface::seeked(emitter, micros))?;
                    }
                    ServiceEvent::Volume(volume) => {
                        shared.lock().unwrap().volume = volume;
                        zbus::block_on(player_ref.get().volume_changed(emitter))?;
                    }
                    ServiceEvent::Kill => break,
                }
            }
        }
    }

    Ok(())
}
