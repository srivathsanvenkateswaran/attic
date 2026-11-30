//! System Now Playing metadata, media keys and transport commands.
//!
//! macOS and Windows use souvlaki. Create [`MediaControls`] on the main thread in eframe's creation
//! callback, after the window exists, and keep it in the app struct for as long as the app runs.
//! Dropping it detaches the handlers. Linux runs Attic's own MPRIS service on zbus: it holds a
//! position anchor and answers `Position` with anchor + elapsed while playing, and emits `Seeked`
//! when the app publishes a seek.
//!
//! When there is no session bus, the Linux service logs once and leaves the app running without
//! media controls. The command channel stays usable.

use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
use souvlaki::{MediaControlEvent, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};

/// How far a reported position may drift before it counts as a seek.
const SEEK_TOLERANCE: Duration = Duration::from_secs(2);

/// Extracts the Win32 window handle from eframe's `Frame` or `CreationContext`.
///
/// Both implement `raw_window_handle::HasWindowHandle`. Pass `&cc` in the app creator or `&frame`
/// in `update`; the main window must stay alive while the controls are registered. Returns `None`
/// on macOS and Linux, and when eframe has no window yet.
pub fn window_hwnd(handle: &impl raw_window_handle::HasWindowHandle) -> Option<*mut c_void> {
    use raw_window_handle::RawWindowHandle;

    let window = handle.window_handle().ok()?;
    match window.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as *mut c_void),
        _ => None,
    }
}

/// Commands from media keys, the lock screen or the system's Now Playing panel.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MediaCommand {
    /// Start playback.
    Play,
    /// Pause playback.
    Pause,
    /// Play if paused, pause if playing.
    Toggle,
    /// Move to the next item.
    Next,
    /// Move to the previous item.
    Previous,
    /// Stop playback.
    Stop,
    /// Seek an unspecified amount, such as a held media key.
    Seek(SeekDirection),
    /// Seek by an amount chosen by the system.
    SeekBy {
        /// Which way to move.
        direction: SeekDirection,
        /// How far to move.
        offset: Duration,
    },
    /// Jump to an absolute position in the current song.
    SetPosition(Duration),
    /// Change the volume. Only emitted by MPRIS; the player must publish the result with
    /// `MediaControls::set_volume`.
    SetVolume(f64),
    /// Turn shuffle on or off, then publish the accepted state with
    /// `MediaControls::set_shuffle` where that is available.
    SetShuffle(bool),
    /// Open a URI in the player.
    OpenUri(String),
    /// Bring the player to the front.
    Raise,
    /// Quit the player.
    Quit,
}

/// Direction of a seek request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekDirection {
    /// Later in the song.
    Forward,
    /// Earlier in the song.
    Backward,
}

/// The playback state to publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// Nothing is playing.
    Stopped,
    /// Paused at the published position.
    Paused,
    /// Playing on from the published position.
    Playing,
}

/// Metadata for the current song. `cover` is a cached JPEG or PNG file; no download is done here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackMetadata<'a> {
    /// Song title.
    pub title: Option<&'a str>,
    /// Artist.
    pub artist: Option<&'a str>,
    /// Album.
    pub album: Option<&'a str>,
    /// Total length.
    pub duration: Option<Duration>,
    /// Path to a local cover image.
    pub cover: Option<&'a Path>,
}

/// Why a media control request failed.
#[derive(Debug, thiserror::Error)]
pub enum MediaControlsError {
    /// The platform backend refused a registration or update.
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    #[error("system media controls refused the request: {0}")]
    System(#[from] souvlaki::Error),
    /// The MPRIS thread stopped, usually because there is no session bus.
    #[cfg(target_os = "linux")]
    #[error("MPRIS is not running")]
    Unavailable,
}

/// A handle to the system's media controls. Commands arrive on a crossbeam channel.
#[derive(Debug)]
pub struct MediaControls {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    inner: souvlaki::MediaControls,
    #[cfg(target_os = "linux")]
    inner: crate::mpris::MprisControls,
    commands: Receiver<MediaCommand>,
    state: PlaybackState,
    position: Duration,
    anchored_at: Instant,
    duration: Option<Duration>,
}

impl MediaControls {
    /// Register with the system. Only Windows uses `hwnd`: pass [`window_hwnd`] of the eframe
    /// `CreationContext`, and `None` elsewhere.
    pub fn new(app_name: &str, hwnd: Option<*mut c_void>) -> Result<Self, MediaControlsError> {
        let (tx, rx) = crossbeam_channel::unbounded();

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
        let inner = {
            let dbus = dbus_name(app_name);
            let config = PlatformConfig {
                display_name: app_name,
                dbus_name: &dbus,
                hwnd,
            };
            let mut inner = souvlaki::MediaControls::new(config)?;
            inner.attach(move |event| {
                if let Some(command) = command_from_event(event) {
                    let _ = tx.send(command);
                }
            })?;
            inner
        };

        #[cfg(target_os = "linux")]
        let inner = {
            let _ = (app_name, hwnd);
            crate::mpris::MprisControls::new(tx)
        };

        Ok(Self {
            inner,
            commands: rx,
            state: PlaybackState::Stopped,
            position: Duration::ZERO,
            anchored_at: Instant::now(),
            duration: None,
        })
    }

    /// The channel that receives commands from media keys and Now Playing controls.
    pub fn commands(&self) -> &Receiver<MediaCommand> {
        &self.commands
    }

    /// The next pending command, without blocking.
    pub fn try_recv_command(&self) -> Option<MediaCommand> {
        self.commands.try_recv().ok()
    }

    /// Publish the song's title, artist, album, length and local cover art.
    pub fn set_metadata(&mut self, metadata: TrackMetadata<'_>) -> Result<(), MediaControlsError> {
        self.duration = metadata.duration;

        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
        {
            let cover = metadata.cover.map(cover_url);
            self.inner.set_metadata(MediaMetadata {
                title: metadata.title,
                artist: metadata.artist,
                album: metadata.album,
                duration: metadata.duration,
                cover_url: cover.as_deref(),
            })?;
        }

        #[cfg(target_os = "linux")]
        self.inner
            .set_metadata(metadata_entries(&metadata_from(metadata)))?;

        Ok(())
    }

    /// Publish a new playback state at the current position.
    pub fn set_state(&mut self, state: PlaybackState) -> Result<(), MediaControlsError> {
        let now = Instant::now();
        let position = self.position_at(now);
        self.publish(state, position, now)
    }

    /// Report an absolute position. Only a real seek is published; ordinary progress is left to the
    /// system's clock. On Linux the publication also emits `Seeked`.
    pub fn set_position(&mut self, position: Duration) -> Result<(), MediaControlsError> {
        let now = Instant::now();
        if self.state == PlaybackState::Stopped {
            self.position = position;
            self.anchored_at = now;
            return Ok(());
        }
        if drift(position, self.position_at(now)) < SEEK_TOLERANCE {
            return Ok(());
        }
        self.publish(self.state, position, now)?;
        #[cfg(target_os = "linux")]
        self.inner.set_seeked(position)?;
        Ok(())
    }

    /// Publish the shuffle state after accepting a [`MediaCommand::SetShuffle`]. Available where
    /// souvlaki supports it: macOS and iOS.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn set_shuffle(&mut self, shuffle: Option<bool>) -> Result<(), MediaControlsError> {
        self.inner.set_shuffle(shuffle)?;
        Ok(())
    }

    /// Confirm a volume change. Only MPRIS emits volume commands.
    #[cfg(target_os = "linux")]
    pub fn set_volume(&mut self, volume: f64) -> Result<(), MediaControlsError> {
        self.inner.set_volume(volume)?;
        Ok(())
    }

    fn position_at(&self, now: Instant) -> Duration {
        position_at(
            self.state,
            self.position,
            now.saturating_duration_since(self.anchored_at),
            self.duration,
        )
    }

    fn publish(
        &mut self,
        state: PlaybackState,
        position: Duration,
        now: Instant,
    ) -> Result<(), MediaControlsError> {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
        {
            let playback = match state {
                PlaybackState::Stopped => MediaPlayback::Stopped,
                PlaybackState::Paused => MediaPlayback::Paused {
                    progress: Some(MediaPosition(position)),
                },
                PlaybackState::Playing => MediaPlayback::Playing {
                    progress: Some(MediaPosition(position)),
                },
            };
            self.inner.set_playback(playback)?;
        }

        #[cfg(target_os = "linux")]
        self.inner.set_playback(state, position)?;

        self.state = state;
        self.position = position;
        self.anchored_at = now;
        Ok(())
    }
}

/// Position from an anchor and the time since it was published. Clamped to the song's length.
/// This is what Linux answers `org.mpris.MediaPlayer2.Player.Position` with.
pub fn position_at(
    state: PlaybackState,
    anchor: Duration,
    elapsed: Duration,
    duration: Option<Duration>,
) -> Duration {
    let position = if state == PlaybackState::Playing {
        anchor.saturating_add(elapsed)
    } else {
        anchor
    };
    match duration {
        Some(length) => position.min(length),
        None => position,
    }
}

/// Position in the microseconds MPRIS uses, clamped to non-negative and to the song's length.
pub fn position_micros(
    state: PlaybackState,
    anchor_micros: i64,
    elapsed: Duration,
    duration: Option<Duration>,
) -> i64 {
    let anchor = Duration::from_micros(anchor_micros.max(0) as u64);
    let micros = position_at(state, anchor, elapsed, duration).as_micros();
    micros.min(i64::MAX as u128) as i64
}

/// A value in the `a{sv}` metadata dictionary MPRIS publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataValue {
    /// `s`
    Text(String),
    /// `as`
    List(Vec<String>),
    /// `x`
    Integer(i64),
    /// `o`
    Path(String),
}

/// The metadata MPRIS publishes for the current song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MprisMetadata {
    /// Object path unique to the song.
    pub track_id: String,
    /// Length in microseconds.
    pub length: Option<i64>,
    /// `file://` URL of the cached cover.
    pub art_url: Option<String>,
    /// Song title.
    pub title: Option<String>,
    /// Artist, published as a one-element list.
    pub artist: Option<String>,
    /// Album.
    pub album: Option<String>,
}

/// Builds the `a{sv}` metadata dictionary. Kept free of zbus types so the contents can be tested
/// on every platform.
pub fn metadata_entries(metadata: &MprisMetadata) -> Vec<(&'static str, MetadataValue)> {
    let mut entries = vec![(
        "mpris:trackid",
        MetadataValue::Path(metadata.track_id.clone()),
    )];
    if let Some(length) = metadata.length {
        entries.push(("mpris:length", MetadataValue::Integer(length)));
    }
    if let Some(url) = &metadata.art_url {
        entries.push(("mpris:artUrl", MetadataValue::Text(url.clone())));
    }
    if let Some(title) = &metadata.title {
        entries.push(("xesam:title", MetadataValue::Text(title.clone())));
    }
    if let Some(artist) = &metadata.artist {
        entries.push(("xesam:artist", MetadataValue::List(vec![artist.clone()])));
    }
    if let Some(album) = &metadata.album {
        entries.push(("xesam:album", MetadataValue::Text(album.clone())));
    }
    entries
}

/// Builds the MPRIS metadata from the player's view of a song.
pub fn metadata_from(metadata: TrackMetadata<'_>) -> MprisMetadata {
    MprisMetadata {
        track_id: track_id(&metadata),
        length: metadata
            .duration
            .and_then(|duration| i64::try_from(duration.as_micros()).ok().or(Some(i64::MAX))),
        art_url: metadata.cover.map(cover_file_url),
        title: metadata.title.map(str::to_owned),
        artist: metadata.artist.map(str::to_owned),
        album: metadata.album.map(str::to_owned),
    }
}

/// Stable object path for a song. Tags and the cover path identify it; the FNV hash keeps the path
/// valid no matter what characters or length those strings have.
pub fn track_id(metadata: &TrackMetadata<'_>) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
        }
        hash = (hash ^ 0xff).wrapping_mul(PRIME);
    };
    for part in [metadata.title, metadata.artist, metadata.album] {
        mix(part.unwrap_or("").as_bytes());
    }
    mix(&metadata
        .duration
        .unwrap_or_default()
        .as_micros()
        .to_le_bytes());
    if let Some(cover) = metadata.cover {
        mix(cover.as_os_str().as_encoded_bytes());
    } else {
        mix(b"");
    }
    format!("/attic/track/{hash:016x}")
}

/// MIME types MPRIS advertises for the formats Attic plays.
pub fn mime_types(extensions: &[&str]) -> Vec<String> {
    extensions
        .iter()
        .map(|extension| match *extension {
            "m4a" => "audio/mp4".to_owned(),
            "aif" | "aiff" => "audio/aiff".to_owned(),
            "oga" => "audio/ogg".to_owned(),
            other => format!("audio/{other}"),
        })
        .collect()
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
/// Translate a souvlaki event into a player command. Unknown future events are ignored.
pub fn command_from_event(event: MediaControlEvent) -> Option<MediaCommand> {
    let command = match event {
        MediaControlEvent::Play => MediaCommand::Play,
        MediaControlEvent::Pause => MediaCommand::Pause,
        MediaControlEvent::Toggle => MediaCommand::Toggle,
        MediaControlEvent::Next => MediaCommand::Next,
        MediaControlEvent::Previous => MediaCommand::Previous,
        MediaControlEvent::Stop => MediaCommand::Stop,
        MediaControlEvent::Seek(direction) => MediaCommand::Seek(map_direction(direction)),
        MediaControlEvent::SeekBy(direction, offset) => MediaCommand::SeekBy {
            direction: map_direction(direction),
            offset,
        },
        MediaControlEvent::SetPosition(MediaPosition(position)) => {
            MediaCommand::SetPosition(position)
        }
        MediaControlEvent::SetVolume(volume) => MediaCommand::SetVolume(volume),
        MediaControlEvent::SetShuffle(shuffle) => MediaCommand::SetShuffle(shuffle),
        MediaControlEvent::OpenUri(uri) => MediaCommand::OpenUri(uri),
        MediaControlEvent::Raise => MediaCommand::Raise,
        MediaControlEvent::Quit => MediaCommand::Quit,
        _ => return None,
    };
    Some(command)
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
fn map_direction(direction: souvlaki::SeekDirection) -> SeekDirection {
    match direction {
        souvlaki::SeekDirection::Forward => SeekDirection::Forward,
        souvlaki::SeekDirection::Backward => SeekDirection::Backward,
    }
}

fn drift(a: Duration, b: Duration) -> Duration {
    a.abs_diff(b)
}

// D-Bus names are reverse-domain style; souvlaki uses this to register `org.mpris.MediaPlayer2.*`.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
fn dbus_name(app_name: &str) -> String {
    let mut name = String::from("app.attic");
    let mut pending_separator = true;
    for character in app_name.chars() {
        if character.is_ascii_alphanumeric() {
            if pending_separator {
                name.push('.');
            }
            let _ = name.write_char(character.to_ascii_lowercase());
            pending_separator = false;
        } else {
            pending_separator = true;
        }
    }
    name
}

/// The cover path souvlaki hands to the system media controls on macOS and Windows.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
fn cover_url(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        // souvlaki strips `file://` on Windows and uses the rest as a native path. Percent-encoding
        // it would break cover art there, so this stays a path for the system's own loader.
        format!("file://{}", path.display())
    }
    #[cfg(not(target_os = "windows"))]
    {
        encoded_file_url(path)
    }
}

/// The `file://` URL MPRIS publishes for a cover. Unlike souvlaki's native path, this is a real URL
/// on every host, so spaces and other reserved characters must be encoded there too.
fn cover_file_url(path: &Path) -> String {
    url::Url::from_file_path(path)
        .map(|url| url.to_string())
        .unwrap_or_else(|_| encoded_file_url(path))
}

fn encoded_file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            url.push(char::from(*byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::{
        MetadataValue, MprisMetadata, PlaybackState, TrackMetadata, cover_file_url, drift,
        metadata_entries, metadata_from, mime_types, position_at, position_micros, track_id,
    };
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    use super::{command_from_event, cover_url, dbus_name};

    /// A cover path that is absolute on the host running the tests, with a space to encode.
    fn cover_path() -> &'static Path {
        if cfg!(windows) {
            Path::new(r"C:\My Music\cover.jpg")
        } else {
            Path::new("/tmp/My Music/cover.jpg")
        }
    }

    fn expected_cover_url() -> &'static str {
        if cfg!(windows) {
            "file:///C:/My%20Music/cover.jpg"
        } else {
            "file:///tmp/My%20Music/cover.jpg"
        }
    }

    #[test]
    fn position_advances_only_while_playing() {
        let elapsed = Duration::from_secs(7);
        assert_eq!(
            position_at(
                PlaybackState::Playing,
                Duration::from_secs(10),
                elapsed,
                None
            ),
            Duration::from_secs(17)
        );
        assert_eq!(
            position_at(
                PlaybackState::Paused,
                Duration::from_secs(10),
                elapsed,
                None
            ),
            Duration::from_secs(10)
        );
        assert_eq!(
            position_at(
                PlaybackState::Stopped,
                Duration::from_secs(10),
                elapsed,
                None
            ),
            Duration::from_secs(10)
        );
    }

    #[test]
    fn position_stops_at_the_end_of_the_song() {
        let duration = Some(Duration::from_secs(15));
        assert_eq!(
            position_at(
                PlaybackState::Playing,
                Duration::from_secs(10),
                Duration::from_secs(9),
                duration
            ),
            Duration::from_secs(15)
        );
        assert_eq!(
            position_micros(
                PlaybackState::Playing,
                -5,
                Duration::ZERO,
                Some(Duration::from_millis(900))
            ),
            0
        );
        assert_eq!(
            position_micros(
                PlaybackState::Playing,
                1_000_000,
                Duration::from_millis(250),
                Some(Duration::from_secs(2))
            ),
            1_250_000
        );
    }

    #[test]
    fn metadata_dictionary_has_the_song_identity() {
        let metadata = MprisMetadata {
            track_id: "/attic/track/1".to_owned(),
            length: Some(180_000_000),
            art_url: Some("file:///tmp/cover.jpg".to_owned()),
            title: Some("Song".to_owned()),
            artist: Some("Artist".to_owned()),
            album: Some("Album".to_owned()),
        };
        assert_eq!(
            metadata_entries(&metadata),
            vec![
                (
                    "mpris:trackid",
                    MetadataValue::Path("/attic/track/1".into())
                ),
                ("mpris:length", MetadataValue::Integer(180_000_000)),
                (
                    "mpris:artUrl",
                    MetadataValue::Text("file:///tmp/cover.jpg".into())
                ),
                ("xesam:title", MetadataValue::Text("Song".into())),
                ("xesam:artist", MetadataValue::List(vec!["Artist".into()])),
                ("xesam:album", MetadataValue::Text("Album".into())),
            ]
        );

        let sparse = MprisMetadata {
            track_id: "/attic/track/2".to_owned(),
            ..metadata
        };
        let sparse = MprisMetadata {
            length: None,
            art_url: None,
            title: None,
            artist: None,
            album: None,
            ..sparse
        };
        assert_eq!(metadata_entries(&sparse).len(), 1);
    }

    #[test]
    fn track_id_is_stable_and_song_specific() {
        let first = TrackMetadata {
            title: Some("Song/one"),
            artist: Some("Årtist"),
            album: Some("Album"),
            duration: Some(Duration::from_secs(180)),
            cover: Some(cover_path()),
        };
        let same = first;
        let other = TrackMetadata {
            title: Some("Song/two"),
            ..first
        };
        let id = track_id(&first);
        assert_eq!(id, track_id(&same));
        assert_ne!(id, track_id(&other));
        assert!(id.starts_with("/attic/track/"));
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric() || c == '/'));

        let from_player = metadata_from(first);
        assert_eq!(from_player.track_id, id);
        assert_eq!(from_player.length, Some(180_000_000));
        assert_eq!(from_player.art_url.as_deref(), Some(expected_cover_url()));
    }

    #[test]
    fn mpris_cover_url_encodes_the_path_on_every_host() {
        assert_eq!(cover_file_url(cover_path()), expected_cover_url());
    }

    #[test]
    fn advertised_mime_types_come_from_the_audio_extensions() {
        let types = mime_types(attic_library::AUDIO_EXTENSIONS);
        assert!(types.contains(&"audio/mp3".to_owned()));
        assert!(types.contains(&"audio/mp4".to_owned()));
        assert!(types.contains(&"audio/aiff".to_owned()));
        assert_eq!(types.len(), attic_library::AUDIO_EXTENSIONS.len());
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    #[test]
    fn transport_events_become_commands() {
        use souvlaki::{MediaControlEvent, MediaPosition, SeekDirection as SouvlakiDirection};

        let cases = [
            (MediaControlEvent::Play, super::MediaCommand::Play),
            (MediaControlEvent::Pause, super::MediaCommand::Pause),
            (MediaControlEvent::Toggle, super::MediaCommand::Toggle),
            (MediaControlEvent::Next, super::MediaCommand::Next),
            (MediaControlEvent::Previous, super::MediaCommand::Previous),
            (MediaControlEvent::Stop, super::MediaCommand::Stop),
            (
                MediaControlEvent::Seek(SouvlakiDirection::Backward),
                super::MediaCommand::Seek(super::SeekDirection::Backward),
            ),
            (
                MediaControlEvent::SeekBy(SouvlakiDirection::Forward, Duration::from_secs(5)),
                super::MediaCommand::SeekBy {
                    direction: super::SeekDirection::Forward,
                    offset: Duration::from_secs(5),
                },
            ),
            (
                MediaControlEvent::SetPosition(MediaPosition(Duration::from_millis(1_500))),
                super::MediaCommand::SetPosition(Duration::from_millis(1_500)),
            ),
            (
                MediaControlEvent::SetVolume(0.5),
                super::MediaCommand::SetVolume(0.5),
            ),
            (
                MediaControlEvent::SetShuffle(true),
                super::MediaCommand::SetShuffle(true),
            ),
            (
                MediaControlEvent::OpenUri("file:///song.mp3".to_owned()),
                super::MediaCommand::OpenUri("file:///song.mp3".to_owned()),
            ),
            (MediaControlEvent::Raise, super::MediaCommand::Raise),
            (MediaControlEvent::Quit, super::MediaCommand::Quit),
        ];
        for (event, expected) in cases {
            assert_eq!(command_from_event(event), Some(expected));
        }
    }

    #[test]
    fn duration_math_handles_zero_and_reverse() {
        assert_eq!(
            drift(Duration::from_secs(10), Duration::from_secs(3)),
            Duration::from_secs(7)
        );
        assert_eq!(
            drift(Duration::from_secs(3), Duration::from_secs(10)),
            Duration::from_secs(7)
        );
        assert_eq!(drift(Duration::ZERO, Duration::ZERO), Duration::ZERO);
    }

    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    #[test]
    fn dbus_names_are_valid_identifiers() {
        assert_eq!(dbus_name("Attic"), "app.attic.attic");
        assert_eq!(dbus_name("Attic 1.3!"), "app.attic.attic.1.3");
        assert_eq!(dbus_name(""), "app.attic");
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn cover_is_a_file_url_with_escaped_bytes() {
        assert_eq!(
            cover_url(Path::new("/tmp/My Music/cover.jpg")),
            "file:///tmp/My%20Music/cover.jpg"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn cover_keeps_the_windows_path() {
        assert_eq!(
            cover_url(Path::new(r"C:\covers\cover.jpg")),
            r"file://C:\covers\cover.jpg"
        );
    }
}
