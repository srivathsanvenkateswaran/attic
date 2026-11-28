//! One-shot screenshots for `--attic-screenshot`.
//!
//! egui 0.37 returns the pixels through `ViewportCommand::Screenshot` and a
//! `ScreenshotCallback`, not through an input event. The callback runs on the render thread, so it
//! sends the image over a channel; the next `logic` pass writes the PNG and closes the window.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, bounded};
use egui::ColorImage;

use crate::services::library::LibraryService;

use super::AtticApp;

/// How long after the last cover or scan event a frame must settle before capture.
const SETTLE: Duration = Duration::from_millis(400);
/// Never wait longer than this for covers that never arrive.
const MAX_WAIT: Duration = Duration::from_secs(3);
/// Frames drawn before capture, so a first frame with incomplete layout cannot be saved.
const MIN_FRAMES: u32 = 4;

pub struct Screenshot {
    pub path: PathBuf,
    started: Instant,
    wait: Duration,
    last_change: Instant,
    frames: u32,
    requested: bool,
    tx: Sender<Arc<ColorImage>>,
    rx: Receiver<Arc<ColorImage>>,
}

impl Screenshot {
    pub fn new(path: PathBuf, wait_ms: u64) -> Self {
        let (tx, rx) = bounded(1);
        Self {
            path,
            started: Instant::now(),
            wait: Duration::from_millis(wait_ms),
            last_change: Instant::now(),
            frames: 0,
            requested: false,
            tx,
            rx,
        }
    }
}

/// Marks new library or playback data as arrived, delaying capture until the frame settled.
pub fn note_change(app: &mut AtticApp) {
    if let Some(shot) = &mut app.screenshot {
        shot.last_change = Instant::now();
    }
}

/// Writes a completed capture and asks the window to close. Called from `logic`.
pub fn collect(app: &mut AtticApp, ctx: &egui::Context) {
    let image = app
        .screenshot
        .as_ref()
        .and_then(|shot| shot.rx.try_recv().ok());
    if let Some(image) = image {
        let shot = app.screenshot.take().expect("a capture was pending");
        match save(&shot.path, &image) {
            Ok(()) => log::info!("screenshot written to {}", shot.path.display()),
            Err(error) => log::warn!("cannot write {}: {error}", shot.path.display()),
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// Requests one capture once the app has drawn and the library has settled. Called from `ui`, after
/// the shell has drawn this frame.
pub fn tick(app: &mut AtticApp) {
    // The About viewport is its own window. Capture it while it is open, so a screenshot run for
    // `--attic-screen about` saves the window the person would see.
    let ctx = app
        .about_ctx
        .clone()
        .filter(|_| app.about_window)
        .unwrap_or_else(|| app.ctx.clone());
    let Some(shot) = &mut app.screenshot else {
        return;
    };
    shot.frames = shot.frames.saturating_add(1);
    if shot.requested || !shot.ready(&app.services.library) {
        // Keep the frame loop alive until the library and covers have settled.
        ctx.request_repaint_after(Duration::from_millis(100));
        return;
    }
    shot.requested = true;
    let tx = shot.tx.clone();
    let wake = ctx.clone();
    ctx.request_screenshot(move |image| {
        let _ = tx.send(image);
        wake.request_repaint();
    });
}

impl Screenshot {
    fn ready(&self, library: &LibraryService) -> bool {
        let elapsed = self.started.elapsed();
        let loaded = library.scan_status().done || elapsed >= MAX_WAIT;
        let settled = elapsed >= MAX_WAIT || self.last_change.elapsed() >= SETTLE;
        self.frames >= MIN_FRAMES && elapsed >= self.wait && loaded && settled
    }
}

/// Converts egui's RGBA pixels to a PNG on disk.
fn save(path: &PathBuf, image: &ColorImage) -> Result<(), String> {
    let [width, height] = image.size;
    if width == 0 || height == 0 || image.pixels.len() != width * height {
        return Err("the screenshot has no pixels".to_owned());
    }
    let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
    }
    let buffer = image::RgbaImage::from_raw(width as u32, height as u32, rgba)
        .ok_or_else(|| "the screenshot dimensions overflow".to_owned())?;
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        return Err(format!("cannot create {}: {error}", parent.display()));
    }
    buffer.save(path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_capture_waits_for_frames() {
        let shot = Screenshot::new(PathBuf::from("/tmp/shot.png"), 25);
        assert_eq!(shot.frames, 0);
        assert!(!shot.requested);
        assert!(shot.started.elapsed() < MAX_WAIT);
    }
}
