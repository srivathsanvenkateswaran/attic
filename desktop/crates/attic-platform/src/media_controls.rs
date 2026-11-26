//! System Now Playing metadata, media keys and transport commands, wrapped around souvlaki.
//!
//! macOS registers remote commands against the app's run loop. Create [`MediaControls`] on the main
//! thread in eframe's creation callback, after the window exists, and keep it in the app struct for
//! as long as the app runs. Dropping it detaches the handlers. Linux uses MPRIS over D-Bus; Windows
//! registers SMTC against the window's HWND. Get that handle from eframe with [`window_hwnd`],
//! passing `&cc` in the app creator or `&frame` in `update`.
//!
//! Position is published as an anchor when playback state changes or the user seeks. The system
//! advances the elapsed time itself, so routine progress reports do not need to be sent again.

use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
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
    #[error("system media controls refused the request: {0}")]
    System(#[from] souvlaki::Error),
}

/// A handle to the system's media controls. Commands arrive on a crossbeam channel.
#[derive(Debug)]
pub struct MediaControls {
    inner: souvlaki::MediaControls,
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
        let dbus = dbus_name(app_name);
        let config = PlatformConfig {
            display_name: app_name,
            dbus_name: &dbus,
            hwnd,
        };
        let mut inner = souvlaki::MediaControls::new(config)?;
        let (tx, rx) = crossbeam_channel::unbounded();
        inner.attach(move |event| {
            if let Some(command) = command_from_event(event) {
                let _ = tx.send(command);
            }
        })?;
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
        let cover = metadata.cover.map(cover_url);
        self.duration = metadata.duration;
        self.inner.set_metadata(MediaMetadata {
            title: metadata.title,
            artist: metadata.artist,
            album: metadata.album,
            duration: metadata.duration,
            cover_url: cover.as_deref(),
        })?;
        Ok(())
    }

    /// Publish a new playback state at the current position.
    pub fn set_state(&mut self, state: PlaybackState) -> Result<(), MediaControlsError> {
        let now = Instant::now();
        let position = self.position_at(now);
        self.publish(state, position, now)
    }

    /// Report an absolute position. Only a real seek is published; ordinary progress is left to the
    /// system's clock.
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
        self.publish(self.state, position, now)
    }

    /// Publish the shuffle state after accepting a [`MediaCommand::SetShuffle`]. Available where
    /// souvlaki supports it: macOS and iOS.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub fn set_shuffle(&mut self, shuffle: Option<bool>) -> Result<(), MediaControlsError> {
        self.inner.set_shuffle(shuffle)?;
        Ok(())
    }

    /// Confirm a volume change. Only MPRIS emits volume commands.
    #[cfg(all(unix, not(target_os = "macos")))]
    pub fn set_volume(&mut self, volume: f64) -> Result<(), MediaControlsError> {
        self.inner.set_volume(volume)?;
        Ok(())
    }

    fn position_at(&self, now: Instant) -> Duration {
        let mut position = if self.state == PlaybackState::Playing {
            self.position
                .saturating_add(now.saturating_duration_since(self.anchored_at))
        } else {
            self.position
        };
        if let Some(duration) = self.duration {
            position = position.min(duration);
        }
        position
    }

    fn publish(
        &mut self,
        state: PlaybackState,
        position: Duration,
        now: Instant,
    ) -> Result<(), MediaControlsError> {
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
        self.state = state;
        self.position = position;
        self.anchored_at = now;
        Ok(())
    }
}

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

fn cover_url(path: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        // souvlaki strips `file://` on Windows and uses the rest as a native path.
        format!("file://{}", path.display())
    }
    #[cfg(not(target_os = "windows"))]
    {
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
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use souvlaki::{MediaControlEvent, MediaPosition, SeekDirection as SouvlakiDirection};

    use super::{MediaCommand, SeekDirection, command_from_event, cover_url, dbus_name, drift};

    #[test]
    fn transport_events_become_commands() {
        let cases = [
            (MediaControlEvent::Play, MediaCommand::Play),
            (MediaControlEvent::Pause, MediaCommand::Pause),
            (MediaControlEvent::Toggle, MediaCommand::Toggle),
            (MediaControlEvent::Next, MediaCommand::Next),
            (MediaControlEvent::Previous, MediaCommand::Previous),
            (MediaControlEvent::Stop, MediaCommand::Stop),
            (
                MediaControlEvent::Seek(SouvlakiDirection::Backward),
                MediaCommand::Seek(SeekDirection::Backward),
            ),
            (
                MediaControlEvent::SeekBy(SouvlakiDirection::Forward, Duration::from_secs(5)),
                MediaCommand::SeekBy {
                    direction: SeekDirection::Forward,
                    offset: Duration::from_secs(5),
                },
            ),
            (
                MediaControlEvent::SetPosition(MediaPosition(Duration::from_millis(1_500))),
                MediaCommand::SetPosition(Duration::from_millis(1_500)),
            ),
            (
                MediaControlEvent::SetVolume(0.5),
                MediaCommand::SetVolume(0.5),
            ),
            (
                MediaControlEvent::SetShuffle(true),
                MediaCommand::SetShuffle(true),
            ),
            (
                MediaControlEvent::OpenUri("file:///song.mp3".to_owned()),
                MediaCommand::OpenUri("file:///song.mp3".to_owned()),
            ),
            (MediaControlEvent::Raise, MediaCommand::Raise),
            (MediaControlEvent::Quit, MediaCommand::Quit),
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

    #[test]
    fn dbus_names_are_valid_identifiers() {
        assert_eq!(dbus_name("Attic"), "app.attic.attic");
        assert_eq!(dbus_name("Attic 1.3!"), "app.attic.attic.1.3");
        assert_eq!(dbus_name(""), "app.attic");
    }

    #[cfg(not(target_os = "windows"))]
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
