//! Recap share images: one 1080 × 1920 PNG from the card's 360 × 640 drawing.
//!
//! The offscreen pass uses egui_kittest's wgpu renderer, the same path the design screenshots use.
//! It is a normal dependency here, not a test-only one, so the app can render outside a viewport.
//! Copy uses arboard's image support; Save uses the native save dialog and writes the same bytes.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use arboard::ImageData;
use attic_kit::Scheme;
use attic_kit::color::seed_from_pixels;
use attic_platform::dialogs::{DialogOutcome, FileFilter, PendingDialog};
use attic_radio::recap::RecapPeriod;
use egui::{ColorImage, Context, Pos2, Rect, TextureId, TextureOptions, vec2};
use parking_lot::Mutex;
use thiserror::Error;

use crate::covers::{CoverTextures, cover_bucket};
use crate::model::recap::{
    RecapCard, RecapCardData, ShareImageText, StoryModel, build_recap_page, build_share_image,
    build_story,
};
use crate::screens::Covers;
use crate::screens::recap::card_painter;
use crate::services::library::{CoverKey, LibraryService};

use super::AtticApp;

const WIDTH_PT: f32 = 360.0;
const HEIGHT_PT: f32 = 640.0;
const PIXELS_PER_POINT: f32 = 3.0;

/// Which share action the story asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareKind {
    Save,
    Copy,
}

/// What can go wrong while making a share image.
#[derive(Debug, Error)]
pub enum ShareError {
    #[error("offscreen rendering: {0}")]
    Render(String),
    #[error("PNG encoding: {0}")]
    Png(#[from] image::ImageError),
    #[error("clipboard: {0}")]
    Clipboard(#[from] arboard::Error),
}

struct PendingShare {
    dialog: PendingDialog<PathBuf>,
    bytes: Vec<u8>,
    text: ShareImageText,
}

static PENDING: Mutex<Option<PendingShare>> = Mutex::new(None);

/// Renders one card to PNG bytes. `covers` is the source for art and cover seeds.
#[cfg(test)]
pub fn render_card_png(card: &RecapCardData, covers: &dyn Covers) -> Result<Vec<u8>, ShareError> {
    render_with(card, covers, None)
}

/// The full pass, with an optional slot the offscreen cover source can read the harness context
/// from. Textures belong to the context that renders them; the main app's textures cannot be used
/// in this second renderer.
fn render_with(
    card: &RecapCardData,
    covers: &dyn Covers,
    context: Option<Arc<Mutex<Option<Context>>>>,
) -> Result<Vec<u8>, ShareError> {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(vec2(WIDTH_PT, HEIGHT_PT))
        .with_pixels_per_point(PIXELS_PER_POINT)
        .with_max_steps(2)
        .wgpu()
        .with_context_setup(move |ctx| {
            attic_kit::theme::install(ctx);
            attic_kit::set_app_scheme(ctx, &Scheme::app(true));
            if let Some(slot) = context {
                *slot.lock() = Some(ctx.clone());
            }
        })
        .build_ui(card_painter(
            card,
            covers,
            Rect::from_min_size(Pos2::ZERO, vec2(WIDTH_PT, HEIGHT_PT)),
        ));
    harness.run_steps(1);
    let image = harness.render().map_err(ShareError::Render)?;
    if image.width() != 1080 || image.height() != 1920 {
        return Err(ShareError::Render(format!(
            "expected 1080 x 1920 pixels, got {} x {}",
            image.width(),
            image.height()
        )));
    }
    let mut bytes = Vec::with_capacity(image.len());
    image.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    Ok(bytes)
}

/// Covers for the offscreen pass. Seeds come from the app's cache; art is decoded by the library
/// and uploaded into the offscreen context on demand.
struct OffscreenCovers<'a> {
    library: &'a LibraryService,
    app_covers: &'a CoverTextures,
    context: Arc<Mutex<Option<Context>>>,
    textures: RefCell<HashMap<CoverKey, TextureHandleHolder>>,
}

struct TextureHandleHolder(egui::TextureHandle);

impl<'a> OffscreenCovers<'a> {
    fn new(
        library: &'a LibraryService,
        app_covers: &'a CoverTextures,
        context: Arc<Mutex<Option<Context>>>,
    ) -> Self {
        Self {
            library,
            app_covers,
            context,
            textures: RefCell::new(HashMap::new()),
        }
    }

    fn cover(&self, key: &CoverKey, size: u32) -> Option<Arc<attic_library::artwork::Cover>> {
        self.library.cover(key, size)
    }
}

impl Covers for OffscreenCovers<'_> {
    fn texture(&self, key: &CoverKey, size_pt: f32) -> Option<TextureId> {
        if let Some(holder) = self.textures.borrow().get(key) {
            return Some(holder.0.id());
        }
        let ctx = self.context.lock().clone()?;
        let size = cover_bucket(size_pt, PIXELS_PER_POINT);
        let cover = self.cover(key, size)?;
        let width = cover.width as usize;
        let height = cover.height as usize;
        if width == 0 || height != width || cover.pixels.len() != width * height * 4 {
            return None;
        }
        let image = ColorImage::from_rgba_unmultiplied([width, height], &cover.pixels);
        let handle = ctx.load_texture(
            format!("share cover {key:?}"),
            image,
            TextureOptions::LINEAR,
        );
        let id = handle.id();
        self.textures
            .borrow_mut()
            .insert(key.clone(), TextureHandleHolder(handle));
        Some(id)
    }

    fn seed(&self, key: &CoverKey) -> Option<egui::Color32> {
        self.app_covers.seed(key).or_else(|| {
            let cover = self.cover(key, 64)?;
            seed_from_pixels(&cover.pixels, cover.width as usize, cover.height as usize)
        })
    }
}

/// Handles a story's Save or Copy intent. The story must keep `busy` set until [`pump`] clears it.
pub fn share_recap_card(app: &mut AtticApp, kind: ShareKind) {
    if app.story_view.busy {
        return;
    }
    let Some(card) = current_card(app) else {
        app.story_view.message = Some("No card to share".to_owned());
        return;
    };
    let text = build_share_image(card.card, now_secs());
    app.story_view.busy = true;
    app.story_view.message = None;

    let context = Arc::new(Mutex::new(None));
    let covers = OffscreenCovers::new(&app.services.library, &app.covers, context.clone());
    let bytes = match render_with(&card, &covers, Some(context)) {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!("cannot render the share image: {error}");
            app.story_view.busy = false;
            app.story_view.message = Some(text.copy_failed);
            return;
        }
    };

    match kind {
        ShareKind::Save => {
            let filter = FileFilter {
                name: text.file_type.clone(),
                extensions: vec!["png".to_owned()],
            };
            let dialog = attic_platform::dialogs::save_image(
                text.file_name.clone(),
                text.save_title.clone(),
                filter,
            );
            *PENDING.lock() = Some(PendingShare {
                dialog,
                bytes,
                text,
            });
        }
        ShareKind::Copy => {
            app.story_view.busy = false;
            match copy(&bytes) {
                Ok(()) => app.story_view.message = Some(text.copy_message),
                Err(error) => {
                    log::warn!("cannot copy the share image: {error}");
                    app.story_view.message = Some(text.copy_failed);
                }
            }
        }
    }
}

/// Polls the save dialog from `logic`, writes the PNG once a path is chosen and releases the story.
pub fn pump(app: &mut AtticApp) {
    let Some(pending) = PENDING.lock().take() else {
        return;
    };
    match pending.dialog.try_take() {
        Some(DialogOutcome::Selected(path)) => {
            let message = match fs::write(&path, &pending.bytes) {
                Ok(()) => pending.text.saved_message,
                Err(error) => {
                    log::warn!("cannot save {}: {error}", path.display());
                    attic_core::strings::MESSAGE_SAVE_FAILED.to_owned()
                }
            };
            app.story_view.message = Some(message);
            app.story_view.busy = false;
        }
        Some(DialogOutcome::Cancelled) => {
            app.story_view.busy = false;
        }
        None => *PENDING.lock() = Some(pending),
    }
}

fn copy(png: &[u8]) -> Result<(), ShareError> {
    let image = image::load_from_memory(png)?.to_rgba8();
    let mut clipboard = arboard::Clipboard::new()?;
    clipboard.set_image(ImageData {
        width: image.width() as usize,
        height: image.height() as usize,
        bytes: Cow::Owned(image.into_raw()),
    })?;
    Ok(())
}

fn current_card(app: &AtticApp) -> Option<RecapCardData> {
    if let Some(story) = &app.recap_story {
        return story.current().map(|page| page.content.clone());
    }
    let snapshot = app.services.recap.snapshot();
    let library = app.services.library.library();
    let player = app.services.player.state();
    let page = build_recap_page(&snapshot, &library, &player, RecapPeriod::Year, None);
    let data = page.data.as_ref()?;
    let cards = RecapCard::available(data);
    let story: StoryModel = build_story(data, &cards, 0, now_secs());
    story.current().map(|item| item.content.clone())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use egui::Color32;

    use super::*;
    use crate::screens::NoCovers;
    use crate::screens::recap::{card_seed, test_data};

    fn rendered(card: &RecapCardData, covers: &dyn Covers) -> Option<image::RgbaImage> {
        match render_with(card, covers, None) {
            Ok(bytes) => Some(image::load_from_memory(&bytes).expect("a PNG").to_rgba8()),
            Err(ShareError::Render(message)) => {
                eprintln!("no GPU for the share image test here: {message}");
                None
            }
            Err(error) => panic!("unexpected share image error: {error}"),
        }
    }

    #[test]
    fn renders_a_card_at_three_times_the_canvas_size() {
        let card = test_data::cards()[1].clone();
        let Some(image) = rendered(&card, &NoCovers) else {
            return;
        };
        assert_eq!((image.width(), image.height()), (1080, 1920));
    }

    #[test]
    fn the_card_fills_every_edge_of_the_share_image() {
        let card = test_data::cards()[1].clone();
        let Some(image) = rendered(&card, &NoCovers) else {
            return;
        };
        let ground = Scheme::from_seed(card_seed(&card, &NoCovers), true).primary;
        for (x, y) in [
            (0, 0),
            (1079, 0),
            (0, 1919),
            (1079, 1919),
            (540, 0),
            (540, 1919),
            (0, 960),
            (1079, 960),
        ] {
            let pixel = image.get_pixel(x, y);
            assert_eq!(pixel.0[3], 255, "pixel ({x},{y}) is transparent");
            assert_eq!(
                Color32::from_rgb(pixel.0[0], pixel.0[1], pixel.0[2]),
                ground,
                "pixel ({x},{y}) is not the card colour"
            );
        }
    }
}
