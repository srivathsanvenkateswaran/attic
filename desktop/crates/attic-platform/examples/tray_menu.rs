//! Runs an eframe window with the menu-bar item and the application menu installed. The window
//! shows the last action received from either menu. The small window opened by the status item is
//! a stand-in for the popover the app must draw with the kit; this example only shows the action
//! flow and the state the tray module hands over.

use std::sync::Arc;

use attic_platform::{
    menus::{AppMenu, MenuAction, RepeatMode},
    tray::{RECENT_ALBUMS, RecentAlbum, Tray, TrayAction, TrayState, TrayTrack},
};
use crossbeam_channel::{Receiver, unbounded};
use eframe::{App, CreationContext, NativeOptions, egui};
use muda::MenuEvent;
use tray_icon::TrayIconEvent;

enum LastAction {
    Tray(TrayAction),
    Menu(MenuAction),
}

struct Demo {
    tray: Tray,
    menu: AppMenu,
    raw_events: Receiver<MenuEvent>,
    icon_events: Receiver<TrayIconEvent>,
    state: TrayState,
    last: String,
    repeat: RepeatMode,
    muted: bool,
    fullscreen: bool,
    popover_open: bool,
    recap_available: bool,
}

impl Demo {
    fn new(cc: &CreationContext<'_>) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut tray = Tray::new()?;
        let menu = AppMenu::new()?;
        let (sender, raw_events) = unbounded();
        let (icon_sender, icon_events) = unbounded();
        let ctx = cc.egui_ctx.clone();
        // One handler per event source for the whole process. Both wake the winit loop through
        // egui, and the app hands each event to the menus from `update` on the main thread.
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = sender.send(event.clone());
            ctx.request_repaint();
        })));
        let ctx = cc.egui_ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = icon_sender.send(event);
            ctx.request_repaint();
        }));

        let state = TrayState {
            track: Some(TrayTrack {
                key: "demo.song".into(),
                title: "No song loaded".into(),
                artist: "Open a folder in File".into(),
                position_ms: 0,
                duration_ms: 0,
                in_library: true,
            }),
            playing: false,
            liked: false,
            recent_albums: vec![
                RecentAlbum {
                    key: "demo.album.1".into(),
                    name: "Album one".into(),
                },
                RecentAlbum {
                    key: "demo.album.2".into(),
                    name: "Album two".into(),
                },
            ],
        };
        tray.update(&state);
        Ok(Self {
            tray,
            menu,
            raw_events,
            icon_events,
            state,
            last: "No action yet".into(),
            repeat: RepeatMode::Off,
            muted: false,
            fullscreen: false,
            popover_open: false,
            recap_available: true,
        })
    }

    fn refresh_state(&mut self) {
        self.tray.update(&self.state);
        self.menu.set_playing(self.state.playing);
        self.menu.set_shuffle(false);
        self.menu.set_repeat(self.repeat);
        self.menu.set_liked(self.state.liked);
        self.menu.set_muted(self.muted);
        self.menu.set_full_screen(self.fullscreen);
        self.menu.set_has_queue(self.state.track.is_some());
        self.menu.set_recap_available(self.recap_available);
    }

    fn apply(&mut self, action: LastAction, ctx: &egui::Context) {
        match action {
            LastAction::Tray(action) => {
                self.last = format!("Menu bar: {action:?}");
                match action {
                    TrayAction::TogglePlayback => self.state.playing = !self.state.playing,
                    TrayAction::ToggleLike => self.state.liked = !self.state.liked,
                    TrayAction::TogglePopover => self.popover_open = !self.popover_open,
                    TrayAction::ShowPopover => self.popover_open = true,
                    TrayAction::OpenAlbum { key } => {
                        if let Some(album) = self.state.recent_albums.iter().find(|a| a.key == key)
                        {
                            self.last = format!("Open album: {}", album.name);
                        }
                        self.popover_open = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    TrayAction::Show => {
                        self.popover_open = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    TrayAction::Next | TrayAction::Previous => {}
                }
            }
            LastAction::Menu(action) => {
                self.last = format!("Application menu: {action:?}");
                match action {
                    MenuAction::PlayPause => self.state.playing = !self.state.playing,
                    MenuAction::ToggleLike => self.state.liked = !self.state.liked,
                    MenuAction::ToggleShuffle => {}
                    MenuAction::Repeat(mode) => self.repeat = mode,
                    MenuAction::StepRepeat => {
                        self.repeat = match self.repeat {
                            RepeatMode::Off => RepeatMode::All,
                            RepeatMode::All => RepeatMode::One,
                            RepeatMode::One => RepeatMode::Off,
                        };
                    }
                    MenuAction::ToggleMute => self.muted = !self.muted,
                    MenuAction::ToggleFullScreen => {
                        self.fullscreen = !self.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                    }
                    MenuAction::Minimize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    MenuAction::CloseWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    MenuAction::ShowWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    MenuAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    MenuAction::About
                    | MenuAction::Settings
                    | MenuAction::Hide
                    | MenuAction::HideOthers
                    | MenuAction::ShowAll
                    | MenuAction::Services
                    | MenuAction::AddMusicFolder
                    | MenuAction::RescanLibrary
                    | MenuAction::NewPlaylist
                    | MenuAction::BackUp
                    | MenuAction::Restore
                    | MenuAction::Undo
                    | MenuAction::Redo
                    | MenuAction::Cut
                    | MenuAction::Copy
                    | MenuAction::Paste
                    | MenuAction::SelectAll
                    | MenuAction::Find
                    | MenuAction::Next
                    | MenuAction::Previous
                    | MenuAction::SeekForward
                    | MenuAction::SeekBack
                    | MenuAction::VolumeUp
                    | MenuAction::VolumeDown
                    | MenuAction::Equaliser
                    | MenuAction::SleepTimer
                    | MenuAction::Home
                    | MenuAction::Search
                    | MenuAction::Library
                    | MenuAction::NowPlaying
                    | MenuAction::UpNext
                    | MenuAction::Lyrics
                    | MenuAction::Recap
                    | MenuAction::ActualSize
                    | MenuAction::ZoomIn
                    | MenuAction::ZoomOut
                    | MenuAction::ZoomWindow
                    | MenuAction::BringAllToFront
                    | MenuAction::HelpSite
                    | MenuAction::Privacy
                    | MenuAction::Licences
                    | MenuAction::Report => {}
                }
            }
        }
        self.refresh_state();
    }
}

impl App for Demo {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for event in self.raw_events.try_iter() {
            self.tray.handle_event(&event);
            self.menu.handle_event(&event);
        }
        for event in self.icon_events.try_iter() {
            self.tray.handle_icon_event(&event);
        }
        let mut actions = Vec::new();
        while let Ok(action) = self.tray.actions().try_recv() {
            actions.push(LastAction::Tray(action));
        }
        while let Ok(action) = self.menu.actions().try_recv() {
            actions.push(LastAction::Menu(action));
        }
        // Space, ⌘F and ⌘R are shown in the menu but handled here, not by muda.
        let mut in_app = Vec::new();
        ctx.input(|input| {
            if input.key_pressed(egui::Key::Space) {
                in_app.push(MenuAction::PlayPause);
            }
            if input.modifiers.command && input.key_pressed(egui::Key::F) {
                in_app.push(MenuAction::Search);
            }
            if input.modifiers.command && input.key_pressed(egui::Key::R) {
                in_app.push(MenuAction::StepRepeat);
            }
            if input.key_pressed(egui::Key::Escape) && self.popover_open {
                self.popover_open = false;
            }
        });
        for action in in_app {
            actions.push(LastAction::Menu(action));
        }
        for action in actions {
            self.apply(action, ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let last = self.last.clone();
        let playing = self.state.playing;
        let track = self.state.track.clone();
        let albums = self.state.recent_albums.clone();
        let mut popover_open = self.popover_open;
        let mut close_popover = false;
        ui.heading("Attic menu and menu-bar demo");
        ui.label(format!("Last action: {last}"));
        ui.label(format!("Playing: {playing}"));
        ui.label("Use the menu bar item and the application menu, or press Space.");

        // The real popover is a 320 × 273 kit surface drawn by the app. This window only proves
        // that the tray's click, menu and state arrive in the right place.
        egui::Window::new("Mini player demo")
            .open(&mut popover_open)
            .show(ui.ctx(), |ui| {
                match &track {
                    Some(track) => {
                        ui.label(&track.title);
                        ui.label(&track.artist);
                        ui.label(format!("{} / {} ms", track.position_ms, track.duration_ms));
                        if ui.button("Play/Pause").clicked() {
                            self.state.playing = !self.state.playing;
                        }
                        if ui.button("Previous").clicked() {
                            self.last = "Popover: previous".into();
                        }
                        if ui.button("Next").clicked() {
                            self.last = "Popover: next".into();
                        }
                        if track.in_library && ui.button("Like").clicked() {
                            self.state.liked = !self.state.liked;
                        }
                    }
                    None => {
                        ui.label("Nothing playing");
                    }
                }
                for album in albums.iter().take(RECENT_ALBUMS) {
                    if ui.button(&album.name).clicked() {
                        self.last = format!("Open album: {}", album.name);
                        close_popover = true;
                    }
                }
                if ui.button("Open Attic").clicked() {
                    close_popover = true;
                }
            });
        self.popover_open = popover_open && !close_popover;
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic menu demo",
        NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(Demo::new(cc)?))),
    )
}
