//! The eframe app: owns the services, the UI state and the native platform handles.
//!
//! Screens draw from the state in `Router` and push `AppAction`s. `logic` pumps services on the
//! main thread; `ui` draws the shell, handles the keyboard and drains the action queue.

mod about_window;
mod actions;
mod app_menu;
mod debug_launch;
mod keys;
mod mini_player_viewport;
pub mod open_files;
mod platform;
mod repaint;
mod screenshot;
pub mod share_image;
mod wiring;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use attic_kit::color::Scheme;
use attic_platform::media_controls::{MediaControls, window_hwnd};

use attic_platform::menus::{AppMenu, MenuAction};
use attic_platform::tray::Tray;
use attic_store::settings::ThemeMode;
use crossbeam_channel::Receiver;
use egui::{Pos2, Theme};
use parking_lot::Mutex;

use self::screenshot::Screenshot;

use crate::covers::CoverTextures;
use crate::model::recap::StoryModel;
use crate::route::Router;
use crate::screens::recap::StoryViewState;
use crate::services::Services;
use crate::services::ServicesError;
use crate::services::analysis::AnalysisSnapshot;
use crate::services::equaliser::PlaybackUpdate;
use crate::services::library::LibraryEvent;
use crate::services::lyrics::LyricsEvent;

pub use actions::AppAction;
/// Call from the rail's mark on Windows and Linux; see `app_menu::show_app_menu`.
#[allow(unused_imports)]
pub(crate) use app_menu::show_app_menu;
pub use debug_launch::DebugLaunch;
/// Called by the Recap story's intent mapping once it lands.
#[allow(unused_imports)]
pub use share_image::{ShareKind, share_recap_card};

const WINDOW_POSITION_KEY: &str = "attic.window_position";
const WINDOW_FULLSCREEN_KEY: &str = "attic.window_fullscreen";

/// Native handles that must be created on the main thread and live as long as the app.
struct PlatformHandles {
    menu: Option<AppMenu>,
    tray: Option<Tray>,
    media: Option<MediaControls>,
}

/// The window state kept between runs. Size lives in the store; position and full screen live in
/// eframe's persistence storage because the store's `WindowSize` has no fields for them.
#[derive(Debug, Clone)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub position: Option<Pos2>,
    pub fullscreen: bool,
    pub maximized: bool,
}

/// The app itself. Every field is private to the crate so screens get a narrow seam.
pub struct AtticApp {
    pub services: Services,
    /// Art and cover colours for screens and the mini player.
    pub covers: CoverTextures,
    pub router: Router,
    pub ctx: egui::Context,
    pub actions: Vec<AppAction>,
    pub menu: Option<AppMenu>,
    pub tray: Option<Tray>,
    pub media: Option<MediaControls>,
    pub pending: actions::PendingFiles,
    pub restore_path: Option<PathBuf>,
    pub debug: DebugLaunch,
    pub window: WindowState,
    pub theme: ThemeMode,
    pub dark: bool,
    pub search_focus: bool,
    pub volume_before_mute: Option<f32>,
    pub menu_seen: Vec<MenuAction>,
    /// True while the separate About window exists.
    pub about_window: bool,
    /// The Recap story the shell draws; the share image reads its current card.
    pub recap_story: Option<StoryModel>,
    pub story_view: StoryViewState,
    pub recap_available: bool,
    pub played_from_launch: bool,
    /// True while a text field owns focus, so Space and Escape stay with the field.
    pub text_field_focused: bool,
    /// Set by `--attic-screenshot`; drives one capture and then closes the window.
    pub screenshot: Option<Screenshot>,
    pub pending_drops: Arc<Mutex<Vec<PathBuf>>>,
    pub library_rx: Receiver<LibraryEvent>,
    pub equaliser_rx: Receiver<PlaybackUpdate>,
    pub analysis_rx: Receiver<AnalysisSnapshot>,
    pub lyrics_rx: Receiver<LyricsEvent>,
    pub user_rx: Receiver<()>,
    pub last_progress_repaint: Instant,
}

impl AtticApp {
    /// Builds the app in eframe's creation callback, on the main thread.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        debug: DebugLaunch,
        launch_size: Option<attic_store::settings::WindowSize>,
    ) -> Result<Self, ServicesError> {
        let ctx = cc.egui_ctx.clone();
        attic_kit::theme::install(&ctx);

        let services = Services::new()?;
        let theme = debug
            .theme
            .unwrap_or_else(|| services.store.theme_mode().unwrap_or(ThemeMode::Dark));
        let dark = resolve_dark(&ctx, theme);
        apply_scheme(&ctx, dark);

        let mut window = wiring::initial_window(&services.store, launch_size.or(debug.size));
        if let Some(storage) = cc.storage {
            if let Some(position) = eframe::get_value::<[f32; 2]>(storage, WINDOW_POSITION_KEY) {
                window.position = Some(Pos2::new(position[0], position[1]));
            }
            window.fullscreen =
                eframe::get_value::<bool>(storage, WINDOW_FULLSCREEN_KEY).unwrap_or(false);
        }

        let menu = match AppMenu::new() {
            Ok(menu) => Some(menu),
            Err(error) => {
                log::warn!("cannot build the application menu: {error}");
                None
            }
        };
        let tray = match Tray::new() {
            Ok(tray) => Some(tray),
            Err(error) => {
                log::warn!("cannot build the menu-bar item: {error}");
                None
            }
        };
        let media = match MediaControls::new("Attic", window_hwnd(cc)) {
            Ok(media) => Some(media),
            Err(error) => {
                log::warn!("cannot register the system media controls: {error}");
                None
            }
        };
        platform::install_handlers(&ctx);

        let screenshot = debug
            .screenshot
            .clone()
            .map(|path| Screenshot::new(path, debug.wait_ms));
        let handles = PlatformHandles { menu, tray, media };
        let mut app = Self::assemble(services, ctx, debug, window, theme, handles);
        app.screenshot = screenshot;

        if let Some(position) = app.window.position {
            app.ctx
                .send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
        }
        app.ctx
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.window.fullscreen));
        app.ctx
            .send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                960.0, 640.0,
            )));

        wiring::apply_debug_launch(&mut app);
        wiring::pump(&mut app);
        Ok(app)
    }

    /// Builds the shared state from services and platform handles. Also used by the tests, with no
    /// native menu or media controls.
    fn assemble(
        services: Services,
        ctx: egui::Context,
        debug: DebugLaunch,
        window: WindowState,
        theme: ThemeMode,
        handles: PlatformHandles,
    ) -> Self {
        let PlatformHandles { menu, tray, media } = handles;
        let dark = resolve_dark(&ctx, theme);
        let library_rx = services.library.subscribe();
        let equaliser_rx = services.equaliser.subscribe_updates();
        let analysis_rx = services.analysis.subscribe();
        let lyrics_rx = services.lyrics.subscribe();
        let user_rx = services.user_data.subscribe_snapshots();
        let covers = CoverTextures::new(ctx.clone(), services.library.clone());
        Self {
            services,
            covers,
            router: Router::default(),
            actions: Vec::new(),
            menu,
            tray,
            media,
            pending: actions::PendingFiles::default(),
            restore_path: None,
            library_rx,
            equaliser_rx,
            analysis_rx,
            lyrics_rx,
            user_rx,
            ctx,
            debug,
            window,
            theme,
            dark,
            search_focus: false,
            volume_before_mute: None,
            menu_seen: Vec::new(),
            about_window: false,
            recap_story: None,
            story_view: StoryViewState::default(),
            recap_available: false,
            played_from_launch: false,
            text_field_focused: false,
            screenshot: None,
            pending_drops: Arc::new(Mutex::new(Vec::new())),
            last_progress_repaint: Instant::now(),
        }
    }

    /// Follows the system appearance while the theme is set to System.
    pub(crate) fn apply_current_theme(&mut self) {
        let mode = self.theme;
        let dark = resolve_dark(&self.ctx, mode);
        if dark != self.dark {
            self.dark = dark;
            apply_scheme(&self.ctx, dark);
        }
    }

    /// Saves a theme choice and applies it this frame.
    pub(crate) fn set_theme(&mut self, mode: ThemeMode) {
        self.theme = mode;
        let dark = resolve_dark(&self.ctx, mode);
        if dark != self.dark {
            self.dark = dark;
            apply_scheme(&self.ctx, dark);
        }
        self.ctx.request_repaint();
    }

    /// True for one frame after ⌘F, so the Search screen can focus its field.
    pub fn take_search_focus(&mut self) -> bool {
        let wanted = self.search_focus;
        self.search_focus = false;
        wanted
    }
}

fn resolve_dark(ctx: &egui::Context, mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => ctx.system_theme() != Some(Theme::Light),
    }
}

/// Feeds the fixed app scheme to egui's widgets and to the kit's scheme scope.
fn apply_scheme(ctx: &egui::Context, dark: bool) {
    attic_kit::set_app_scheme(ctx, &Scheme::app(dark));
    ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
}

impl eframe::App for AtticApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_current_theme();
        self.covers.pump();
        if let Some(media) = &mut self.media {
            self.services.player.pump_media_controls(media);
        }
        wiring::pump(self);
        open_files::pump(self);
        share_image::pump(self);
        platform::pump_events(self);
        screenshot::collect(self, ctx);
        repaint::tick(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx();
        platform::sync_state(self, self.recap_available);
        track_window(self, frame);

        // A screen flags its own text fields; egui reports a focus id for buttons too.
        let text_focus = self.text_field_focused;
        let current_key = self.services.player.state().current_key;
        let focus_index = self.router.focused_row;
        keys::handle_input(
            ctx,
            &mut self.actions,
            &self.menu_seen,
            text_focus,
            current_key.as_deref(),
            focus_index,
        );

        let songs = self.services.library.library().tracks.len();
        crate::shell::show(ui, &mut self.router, &mut self.actions, songs);
        mini_player_viewport::show(self);
        about_window::show(self);
        wiring::drain_actions(self);
        screenshot::tick(self);
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if raw_input.dropped_files.is_empty() {
            return;
        }
        let mut pending = self.pending_drops.lock();
        for file in raw_input.dropped_files.drain(..) {
            pending.push(file.path().to_path_buf());
        }
        self.ctx.request_repaint();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Some(position) = self.window.position {
            eframe::set_value(storage, WINDOW_POSITION_KEY, &[position.x, position.y]);
        }
        eframe::set_value(storage, WINDOW_FULLSCREEN_KEY, &self.window.fullscreen);
    }

    fn on_exit(&mut self) {
        self.services.analysis.stop();
        if let Ok(Some(size)) = self.services.store.window_size()
            && (size.width != self.window.width || size.height != self.window.height)
            && let Err(error) =
                self.services
                    .store
                    .set_window_size(attic_store::settings::WindowSize {
                        width: self.window.width,
                        height: self.window.height,
                    })
        {
            log::warn!("cannot save the window size: {error}");
        }
    }
}

/// Reads the viewport each frame and saves a changed size, position or state.
fn track_window(app: &mut AtticApp, frame: &mut eframe::Frame) {
    let viewport = app.ctx.input(|input| input.viewport().clone());
    let mut changed = false;
    if let Some(rect) = viewport.inner_rect {
        let width = rect.width().max(960.0).round() as u32;
        let height = rect.height().max(640.0).round() as u32;
        if width != app.window.width || height != app.window.height {
            app.window.width = width;
            app.window.height = height;
            let size = attic_store::settings::WindowSize { width, height };
            if let Err(error) = app.services.store.set_window_size(size) {
                log::warn!("cannot save the window size: {error}");
            }
            changed = true;
        }
    }
    if let Some(rect) = viewport.outer_rect {
        let position = Pos2::new(rect.min.x, rect.min.y);
        if app.window.position != Some(position) {
            app.window.position = Some(position);
            changed = true;
        }
    }
    if let Some(fullscreen) = viewport.fullscreen
        && fullscreen != app.window.fullscreen
    {
        app.window.fullscreen = fullscreen;
        changed = true;
    }
    if let Some(maximized) = viewport.maximized
        && maximized != app.window.maximized
    {
        app.window.maximized = maximized;
        changed = true;
    }
    if changed && let Some(storage) = frame.storage_mut() {
        eframe::App::save(app, storage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_scheme_feeds_both_egui_themes() {
        let ctx = egui::Context::default();
        apply_scheme(&ctx, true);
        assert!(ctx.style_of(Theme::Dark).visuals.dark_mode);
        apply_scheme(&ctx, false);
        assert!(!ctx.style_of(Theme::Light).visuals.dark_mode);
    }

    #[test]
    fn system_theme_defaults_to_dark_until_reported() {
        let ctx = egui::Context::default();
        assert!(resolve_dark(&ctx, ThemeMode::System));
        assert!(resolve_dark(&ctx, ThemeMode::Dark));
        assert!(!resolve_dark(&ctx, ThemeMode::Light));
    }
}
