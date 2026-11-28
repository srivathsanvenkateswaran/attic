//! The textures screens draw, on top of the library service's cover loader.
//!
//! A screen asks for a cover at a logical size; [`CoverTextures`] rounds that to one of the library's
//! decode sizes and starts a load if the image is not cached yet. Finished covers are uploaded in
//! small batches by [`CoverTextures::pump`], so a fast scroll never spends a whole frame uploading.
//! Uploaded textures are held in a byte-bounded cache: covers that have not been drawn for a while go
//! first when memory is reclaimed. A cover's seed colour comes from a worker thread and is cached by
//! key for the player bar and the other cover-tinted surfaces.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use attic_kit::seed_from_pixels;
use attic_library::artwork::Cover;
use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{Color32, ColorImage, Context, TextureHandle, TextureId, TextureOptions};

use crate::screens::Covers;
use crate::services::library::{CoverKey, LibraryEvent, LibraryService};

/// The pixel sizes the library caches. A request rounds up to the next one.
pub const COVER_SIZES: [u32; 4] = [64, 160, 320, 640];
/// Upper bound on the RGBA bytes held by uploaded textures: 128 MiB, about five hundred 256² covers.
pub const TEXTURE_BYTES: usize = 128 * 1024 * 1024;
/// Most uploads in one call to `pump`.
pub const UPLOADS_PER_FRAME: usize = 6;

/// An idle texture is reclaimed ahead of one drawn recently.
const STALE_FRAMES: u64 = 90;
/// A request this old has no usable source; stop waking the app for it.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Wake interval while decodes or seeds are outstanding.
const REPAINT_INTERVAL: Duration = Duration::from_millis(32);

type ImageKey = (CoverKey, u32);

struct TextureEntry {
    handle: TextureHandle,
    bytes: usize,
    last_draw: u64,
}

#[derive(Default)]
struct State {
    textures: HashMap<ImageKey, TextureEntry>,
    bytes: usize,
    /// Requests in order, so uploads follow the order rows asked for them.
    pending: VecDeque<(ImageKey, Instant)>,
    pending_keys: HashSet<ImageKey>,
    /// Keys the library reported as having no image, or whose request timed out.
    no_art: HashSet<CoverKey>,
    /// `Some(None)` means the cover is known to have no usable colour.
    seeds: HashMap<CoverKey, Option<Color32>>,
    seed_sent: HashSet<CoverKey>,
    frame: u64,
}

struct SeedJob {
    key: CoverKey,
    cover: Arc<Cover>,
}

struct SeedDone {
    key: CoverKey,
    seed: Option<Color32>,
}

/// A cover source for screens: library decodes, uploaded to egui textures a few per frame.
///
/// Clone-free and meant for the UI thread. `texture` and `seed` can be called while a screen draws;
/// `pump` runs once per frame before drawing.
pub struct CoverTextures {
    ctx: Context,
    library: LibraryService,
    state: RefCell<State>,
    events: Receiver<LibraryEvent>,
    seed_jobs: Option<Sender<SeedJob>>,
    seed_done: Receiver<SeedDone>,
    max_bytes: usize,
    uploads_per_frame: usize,
}

impl CoverTextures {
    /// Watches `library` for covers and uploads them into `ctx`.
    pub fn new(ctx: Context, library: LibraryService) -> Self {
        Self::with_limits(ctx, library, TEXTURE_BYTES, UPLOADS_PER_FRAME)
    }

    fn with_limits(
        ctx: Context,
        library: LibraryService,
        max_bytes: usize,
        uploads_per_frame: usize,
    ) -> Self {
        let events = library.subscribe();
        let (job_tx, job_rx) = unbounded::<SeedJob>();
        let (done_tx, done_rx) = unbounded::<SeedDone>();
        let worker = thread::Builder::new()
            .name("attic-cover-seed".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    let seed = seed_from_pixels(
                        &job.cover.pixels,
                        job.cover.width as usize,
                        job.cover.height as usize,
                    );
                    let _ = done_tx.send(SeedDone { key: job.key, seed });
                }
            });
        let seed_jobs = match worker {
            Ok(_) => Some(job_tx),
            Err(error) => {
                log::warn!("cannot start the cover seed thread: {error}");
                None
            }
        };
        Self {
            ctx,
            library,
            state: RefCell::new(State::default()),
            events,
            seed_jobs,
            seed_done: done_rx,
            max_bytes,
            uploads_per_frame,
        }
    }

    /// Uploads finished covers, reclaims memory and reads seed colours. Call once per frame.
    pub fn pump(&mut self) {
        let mut state = self.state.borrow_mut();
        state.frame = state.frame.wrapping_add(1);
        let frame = state.frame;
        let mut repaint = false;

        while let Ok(event) = self.events.try_recv() {
            match event {
                LibraryEvent::CoverReady {
                    key, cover: None, ..
                } => {
                    state.no_art.insert(key.clone());
                    drop_key(&mut state, &key);
                }
                LibraryEvent::ScanFinished { .. } | LibraryEvent::FoldersChanged(_) => {
                    state.no_art.clear();
                }
                _ => {}
            }
        }
        while let Ok(done) = self.seed_done.try_recv() {
            state.seeds.insert(done.key, done.seed);
            repaint = true;
        }

        let mut expired = Vec::new();
        let mut ready = Vec::with_capacity(self.uploads_per_frame);
        for (image_key, since) in &state.pending {
            if since.elapsed() >= REQUEST_TIMEOUT {
                expired.push(image_key.clone());
            } else if ready.len() < self.uploads_per_frame
                && let Some(cover) = self.library.cover(&image_key.0, image_key.1)
            {
                ready.push((image_key.clone(), cover));
            }
        }
        for image_key in expired {
            state.no_art.insert(image_key.0.clone());
            state.pending_keys.remove(&image_key);
            state.pending.retain(|(key, _)| *key != image_key);
        }

        for (image_key, cover) in ready {
            let width = usize::try_from(cover.width).unwrap_or(0);
            let height = usize::try_from(cover.height).unwrap_or(0);
            let pixels = width
                .checked_mul(height)
                .and_then(|count| count.checked_mul(4))
                .is_some_and(|count| count == cover.pixels.len());
            if !pixels {
                state.no_art.insert(image_key.0.clone());
                drop_key(&mut state, &image_key.0);
                continue;
            }

            let image = ColorImage::from_rgba_unmultiplied([width, height], &cover.pixels);
            let name = format!("cover {:?} {}", image_key.0, image_key.1);
            // LINEAR filters both ways and has no mipmaps, which is what square cover art wants.
            let handle = self.ctx.load_texture(name, image, TextureOptions::LINEAR);
            if let Some(old) = state.textures.insert(
                image_key.clone(),
                TextureEntry {
                    handle,
                    bytes: cover.pixels.len(),
                    last_draw: frame,
                },
            ) {
                state.bytes = state.bytes.saturating_sub(old.bytes);
            }
            state.bytes = state.bytes.saturating_add(cover.pixels.len());
            state.pending_keys.remove(&image_key);
            state.pending.retain(|(key, _)| *key != image_key);

            let key = image_key.0.clone();
            if !state.seeds.contains_key(&key) && state.seed_sent.insert(key.clone()) {
                let job = SeedJob {
                    key: key.clone(),
                    cover: Arc::clone(&cover),
                };
                let sent = self
                    .seed_jobs
                    .as_ref()
                    .is_some_and(|tx| tx.send(job).is_ok());
                if !sent {
                    let seed = seed_from_pixels(&cover.pixels, width, height);
                    state.seeds.insert(key, seed);
                }
            }
            repaint = true;
        }

        evict(&mut state, self.max_bytes, frame);
        if repaint {
            self.ctx.request_repaint();
        }
        if !state.pending.is_empty() || state.seed_sent.len() > state.seeds.len() {
            self.ctx.request_repaint_after(REPAINT_INTERVAL);
        }
    }
}

impl Covers for CoverTextures {
    fn texture(&self, key: &CoverKey, size_pt: f32) -> Option<TextureId> {
        let image_key = (
            key.clone(),
            cover_bucket(size_pt, self.ctx.pixels_per_point()),
        );
        let mut state = self.state.borrow_mut();
        let frame = state.frame;
        if let Some(entry) = state.textures.get_mut(&image_key) {
            entry.last_draw = frame;
            return Some(entry.handle.id());
        }
        if !state.no_art.contains(key) && state.pending_keys.insert(image_key.clone()) {
            state.pending.push_back((image_key.clone(), Instant::now()));
            drop(state);
            self.library.request_cover(key.clone(), image_key.1);
            self.ctx.request_repaint_after(REPAINT_INTERVAL);
        }
        None
    }

    fn seed(&self, key: &CoverKey) -> Option<Color32> {
        self.state.borrow().seeds.get(key).copied().flatten()
    }
}

/// The smallest library size whose square covers `size_pt` at the current pixel density.
///
/// Zero, negative and non-finite sizes take the smallest bucket; anything above 640 takes the
/// largest, so the library is never asked for a size it does not cache.
pub fn cover_bucket(size_pt: f32, pixels_per_point: f32) -> u32 {
    let pixels = size_pt * pixels_per_point;
    if !pixels.is_finite() || pixels <= COVER_SIZES[0] as f32 {
        COVER_SIZES[0]
    } else {
        for &size in &COVER_SIZES[1..] {
            if pixels <= size as f32 {
                return size;
            }
        }
        COVER_SIZES[COVER_SIZES.len() - 1]
    }
}

fn drop_key(state: &mut State, key: &CoverKey) {
    state
        .pending
        .retain(|((pending_key, _), _)| pending_key != key);
    state
        .pending_keys
        .retain(|(pending_key, _)| pending_key != key);
}

/// Frees the least recently drawn handles first, and idle ones ahead of freshly drawn ones.
fn evict(state: &mut State, max_bytes: usize, frame: u64) {
    while state.bytes > max_bytes && !state.textures.is_empty() {
        let victim = state
            .textures
            .iter()
            .min_by_key(|(_, entry)| {
                let idle = frame.saturating_sub(entry.last_draw) >= STALE_FRAMES;
                (if idle { 0 } else { 1 }, entry.last_draw)
            })
            .map(|(key, _)| key.clone());
        let Some(key) = victim else { break };
        if let Some(entry) = state.textures.remove(&key) {
            state.bytes = state.bytes.saturating_sub(entry.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    use attic_store::Store;
    use egui::{Color32, ColorImage, TextureOptions};

    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../attic-library/tests/artwork_lyrics/fixtures")
            .join(name)
    }

    fn library(root: &Path) -> LibraryService {
        let store = Store::open(&root.join("attic.sqlite")).expect("a store");
        LibraryService::with_cache_dir(store, root.join("cache")).expect("a service")
    }

    fn wait_until(mut ready: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if ready() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn a_fixture_cover_is_uploaded_after_pump() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let song = dir.path().join("Song.mp3");
        fs::copy(fixture("mp3_cover.mp3"), &song).expect("a song with a cover");
        let ctx = Context::default();
        let mut covers = CoverTextures::new(ctx.clone(), library(dir.path()));
        let key = CoverKey::Path(song);

        assert_eq!(covers.texture(&key, 56.0), None);
        let mut id = None;
        assert!(wait_until(|| {
            covers.pump();
            id = covers.texture(&key, 56.0);
            id.is_some()
        }));
        let id = id.expect("the cover was uploaded");
        assert!(ctx.tex_manager().read().meta(id).is_some());
        assert_eq!(covers.texture(&key, 56.0), Some(id));
        assert_eq!(covers.state.borrow().pending.len(), 0);
    }

    #[test]
    fn buckets_follow_physical_pixels() {
        assert_eq!(cover_bucket(56.0, 1.0), 64);
        assert_eq!(cover_bucket(64.0, 1.0), 64);
        assert_eq!(cover_bucket(64.1, 1.0), 160);
        assert_eq!(cover_bucket(60.0, 2.0), 160);
        assert_eq!(cover_bucket(160.0, 2.0), 320);
        assert_eq!(cover_bucket(200.0, 2.0), 640);
        assert_eq!(cover_bucket(1000.0, 1.0), 640);
        assert_eq!(cover_bucket(f32::NAN, 1.0), 64);
        assert_eq!(cover_bucket(-4.0, 1.0), 64);
    }

    #[test]
    fn repeated_requests_do_not_queue_another_decode() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let covers = CoverTextures::new(Context::default(), library(dir.path()));
        let key = CoverKey::Path(dir.path().join("missing.mp3"));
        for _ in 0..5 {
            assert_eq!(covers.texture(&key, 40.0), None);
        }
        assert_eq!(covers.state.borrow().pending.len(), 1);
    }

    #[test]
    fn idle_textures_go_first_when_memory_is_reclaimed() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let ctx = Context::default();
        let budget = 4 * 64 * 64 * 4;
        let covers = CoverTextures::with_limits(ctx.clone(), library(dir.path()), budget, 6);
        let mut keys = Vec::new();
        {
            let mut state = covers.state.borrow_mut();
            state.frame = 100;
            for n in 0..8_u64 {
                let key = CoverKey::Path(dir.path().join(format!("{n}.mp3")));
                let image = ColorImage::new([64, 64], vec![Color32::from_gray(n as u8); 64 * 64]);
                let handle = ctx.load_texture(format!("cover {n}"), image, TextureOptions::LINEAR);
                state.textures.insert(
                    (key.clone(), 64),
                    TextureEntry {
                        handle,
                        bytes: 64 * 64 * 4,
                        last_draw: if n < 4 { 1 } else { 100 },
                    },
                );
                keys.push(key);
            }
            state.bytes = 8 * 64 * 64 * 4;
        }
        let before = ctx.tex_manager().read().num_allocated();

        evict(&mut covers.state.borrow_mut(), budget, 100);

        let state = covers.state.borrow();
        assert_eq!(state.bytes, budget);
        assert_eq!(ctx.tex_manager().read().num_allocated(), before - 4);
        for (n, key) in keys.iter().enumerate() {
            assert_eq!(
                state.textures.contains_key(&(key.clone(), 64)),
                n >= 4,
                "cover {n}"
            );
        }
    }

    #[test]
    fn a_coloured_cover_gets_a_seed_once() {
        let dir = tempfile::tempdir().expect("a temp folder");
        let song = dir.path().join("Song.mp3");
        fs::copy(fixture("mp3_cover.mp3"), &song).expect("a song with a cover");
        let mut covers = CoverTextures::new(Context::default(), library(dir.path()));
        let key = CoverKey::Path(song);

        assert!(wait_until(|| {
            covers.pump();
            let _ = covers.texture(&key, 300.0);
            covers.seed(&key).is_some()
        }));
        let seed = covers.seed(&key).expect("the cover's seed");
        assert_ne!(seed, Color32::TRANSPARENT);
        assert_eq!(covers.state.borrow().seed_sent.len(), 1);
    }
}
