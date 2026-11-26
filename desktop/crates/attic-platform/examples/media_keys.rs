//! A small window for trying media keys and the system's Now Playing panel.
//!
//! Run with `cargo run -p attic-platform --example media_keys`. Registering on the main thread in
//! eframe's creation callback is what souvlaki needs on macOS; the app keeps the handle for life.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use attic_platform::media_controls::{
    MediaCommand, MediaControls, MediaControlsError, PlaybackState, TrackMetadata,
};
use attic_platform::paths::cache_dir;
use crossbeam_channel::Receiver;
use eframe::egui;

/// An eight-pixel square cover, so the panel has something to show.
const COVER_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0,
    0, 0, 75, 109, 41, 220, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 56, 17, 101, 131, 21, 49,
    12, 45, 9, 0, 83, 198, 87, 129, 23, 159, 173, 32, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "Attic media keys",
        eframe::NativeOptions::default(),
        Box::new(|_ctx| {
            let (controls, commands) = match register() {
                Ok(app) => (Some(app.0), Some(app.1)),
                Err(error) => {
                    eprintln!("media controls unavailable: {error}");
                    (None, None)
                }
            };
            Ok(Box::new(MediaKeysApp {
                controls,
                commands,
                state: PlaybackState::Paused,
                last: "no command yet".to_owned(),
            }))
        }),
    )
}

fn register() -> Result<(MediaControls, Receiver<MediaCommand>), MediaControlsError> {
    let cover = cached_cover();
    let mut controls = MediaControls::new("Attic Media Keys", None)?;
    let metadata = TrackMetadata {
        title: Some("Media Keys Test"),
        artist: Some("Attic"),
        album: Some("Desktop"),
        duration: Some(Duration::from_secs(215)),
        cover: cover.as_deref(),
    };
    if let Err(error) = controls.set_metadata(metadata) {
        eprintln!("could not publish metadata: {error}");
    }
    if let Err(error) = controls.set_state(PlaybackState::Paused) {
        eprintln!("could not publish playback state: {error}");
    }
    let commands = controls.commands().clone();
    Ok((controls, commands))
}

fn cached_cover() -> Option<PathBuf> {
    let dir = match cache_dir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("no cache folder: {error}");
            return None;
        }
    };
    let path = dir.join("media-keys-cover.png");
    match std::fs::write(&path, COVER_PNG) {
        Ok(()) => Some(path),
        Err(error) => {
            eprintln!("could not write the cover: {error}");
            None
        }
    }
}

struct MediaKeysApp {
    controls: Option<MediaControls>,
    commands: Option<Receiver<MediaCommand>>,
    state: PlaybackState,
    last: String,
}

impl MediaKeysApp {
    fn publish_state(&mut self, state: PlaybackState) {
        self.state = state;
        if let Some(controls) = self.controls.as_mut()
            && let Err(error) = controls.set_state(state)
        {
            let _ = write!(self.last, " / state error: {error}");
        }
    }

    fn publish_position(&mut self, position: Duration) {
        if let Some(controls) = self.controls.as_mut()
            && let Err(error) = controls.set_position(position)
        {
            let _ = write!(self.last, " / position error: {error}");
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn publish_shuffle(&mut self, shuffle: bool) {
        if let Some(controls) = self.controls.as_mut()
            && let Err(error) = controls.set_shuffle(Some(shuffle))
        {
            let _ = write!(self.last, " / shuffle error: {error}");
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    fn publish_shuffle(&mut self, _shuffle: bool) {}

    #[cfg(all(unix, not(target_os = "macos")))]
    fn publish_volume(&mut self, volume: f64) {
        if let Some(controls) = self.controls.as_mut()
            && let Err(error) = controls.set_volume(volume)
        {
            let _ = write!(self.last, " / volume error: {error}");
        }
    }

    #[cfg(not(all(unix, not(target_os = "macos"))))]
    fn publish_volume(&mut self, _volume: f64) {}

    fn handle(&mut self, command: MediaCommand) {
        self.last = format!("{command:?}");
        match command {
            MediaCommand::Play => self.publish_state(PlaybackState::Playing),
            MediaCommand::Pause => self.publish_state(PlaybackState::Paused),
            MediaCommand::Toggle => self.publish_state(match self.state {
                PlaybackState::Playing => PlaybackState::Paused,
                _ => PlaybackState::Playing,
            }),
            MediaCommand::Stop => self.publish_state(PlaybackState::Stopped),
            MediaCommand::SetPosition(position) => self.publish_position(position),
            MediaCommand::SeekBy { direction, offset } => {
                let position = match direction {
                    attic_platform::media_controls::SeekDirection::Forward => {
                        Duration::from_secs(42).saturating_add(offset)
                    }
                    attic_platform::media_controls::SeekDirection::Backward => {
                        Duration::from_secs(42).saturating_sub(offset)
                    }
                };
                self.publish_position(position);
            }
            MediaCommand::Seek(_) => self.publish_position(Duration::from_secs(60)),
            MediaCommand::SetShuffle(shuffle) => self.publish_shuffle(shuffle),
            MediaCommand::SetVolume(volume) => self.publish_volume(volume),
            _ => {}
        }
    }
}

impl eframe::App for MediaKeysApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut changed = false;
        if let Some(commands) = self.commands.clone() {
            while let Ok(command) = commands.try_recv() {
                self.handle(command);
                changed = true;
            }
        }
        if changed {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.heading("Attic media keys");
        ui.label("Press a media key or use the system's Now Playing controls.");
        ui.label(format!("State: {:?}", self.state));
        ui.label(format!("Last command: {}", self.last));
        if ui.button("Play").clicked() {
            self.handle(MediaCommand::Play);
        }
        if ui.button("Pause").clicked() {
            self.handle(MediaCommand::Pause);
        }
        if ui.button("Seek to 1:30").clicked() {
            self.handle(MediaCommand::SetPosition(Duration::from_secs(90)));
        }
    }
}
