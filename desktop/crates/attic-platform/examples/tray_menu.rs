//! Runs an eframe window with the menu-bar item and the application menu installed. The window
//! shows the last action received from either menu.

use std::sync::Arc;

use attic_platform::{
    menus::{AppMenu, MenuAction},
    tray::{RecentAlbum, Tray, TrayAction, TrayState, TrayTrack},
};
use crossbeam_channel::{Receiver, unbounded};
use eframe::{App, CreationContext, NativeOptions, egui};
use muda::MenuEvent;

enum LastAction {
    Tray(TrayAction),
    Menu(MenuAction),
}

struct Demo {
    tray: Tray,
    menu: AppMenu,
    raw_events: Receiver<MenuEvent>,
    state: TrayState,
    last: String,
    fullscreen: bool,
}

impl Demo {
    fn new(cc: &CreationContext<'_>) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut tray = Tray::new()?;
        let menu = AppMenu::new()?;
        let (sender, raw_events) = unbounded();
        let ctx = cc.egui_ctx.clone();
        // One handler for the whole process. It wakes the winit loop through egui, and the app
        // hands each event to both menus from `update` on the main thread.
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = sender.send(event.clone());
            ctx.request_repaint();
        })));

        let state = TrayState {
            track: Some(TrayTrack {
                title: "No song loaded".into(),
                artist: "Open a folder in File".into(),
            }),
            playing: false,
            shuffle: false,
            repeat: false,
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
            state,
            last: "No action yet".into(),
            fullscreen: false,
        })
    }

    fn refresh_state(&mut self) {
        self.tray.update(&self.state);
        self.menu.set_playing(self.state.playing);
        self.menu.set_shuffle(self.state.shuffle);
        self.menu.set_repeat(self.state.repeat);
        self.menu.set_liked(self.state.liked);
    }

    fn apply(&mut self, action: LastAction, ctx: &egui::Context) {
        match action {
            LastAction::Tray(action) => {
                self.last = format!("Menu bar: {action:?}");
                match action {
                    TrayAction::TogglePlayback => self.state.playing = !self.state.playing,
                    TrayAction::ToggleLike => self.state.liked = !self.state.liked,
                    TrayAction::ToggleShuffle => self.state.shuffle = !self.state.shuffle,
                    TrayAction::ToggleRepeat => self.state.repeat = !self.state.repeat,
                    TrayAction::PlayAlbum { key } => {
                        if let Some(album) = self.state.recent_albums.iter().find(|a| a.key == key)
                        {
                            self.last = format!("Playing {}", album.name);
                        }
                    }
                    TrayAction::Show => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                    TrayAction::Quit | TrayAction::Next | TrayAction::Previous => {}
                }
            }
            LastAction::Menu(action) => {
                self.last = format!("Application menu: {action:?}");
                match action {
                    MenuAction::PlayPause => self.state.playing = !self.state.playing,
                    MenuAction::ToggleLike => self.state.liked = !self.state.liked,
                    MenuAction::ToggleShuffle => self.state.shuffle = !self.state.shuffle,
                    MenuAction::ToggleRepeat => self.state.repeat = !self.state.repeat,
                    MenuAction::ToggleFullScreen => {
                        self.fullscreen = !self.fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                    }
                    MenuAction::Minimize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    MenuAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    MenuAction::About
                    | MenuAction::Settings
                    | MenuAction::Hide
                    | MenuAction::HideOthers
                    | MenuAction::Undo
                    | MenuAction::Redo
                    | MenuAction::Cut
                    | MenuAction::Copy
                    | MenuAction::Paste
                    | MenuAction::SelectAll
                    | MenuAction::AddMusicFolder
                    | MenuAction::RescanLibrary
                    | MenuAction::ImportBackup
                    | MenuAction::ExportBackup
                    | MenuAction::Next
                    | MenuAction::Previous
                    | MenuAction::VolumeUp
                    | MenuAction::VolumeDown
                    | MenuAction::SleepTimer
                    | MenuAction::StartRadio
                    | MenuAction::Home
                    | MenuAction::Search
                    | MenuAction::Library
                    | MenuAction::NowPlaying
                    | MenuAction::Queue
                    | MenuAction::Lyrics
                    | MenuAction::Zoom
                    | MenuAction::Website
                    | MenuAction::Privacy
                    | MenuAction::Licences => {}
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
        let mut actions = Vec::new();
        while let Ok(action) = self.tray.actions().try_recv() {
            actions.push(LastAction::Tray(action));
        }
        while let Ok(action) = self.menu.actions().try_recv() {
            actions.push(LastAction::Menu(action));
        }
        // Space and Cmd+F are shown in the menu but handled here, not by muda.
        let mut in_app = Vec::new();
        ctx.input(|input| {
            if input.key_pressed(egui::Key::Space) {
                in_app.push(MenuAction::PlayPause);
            }
            if input.modifiers.command && input.key_pressed(egui::Key::F) {
                in_app.push(MenuAction::Search);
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
        ui.heading("Attic menu and menu-bar demo");
        ui.label(format!("Last action: {}", self.last));
        ui.label(format!("Playing: {}", self.state.playing));
        ui.label("Use the menu bar item and the application menu, or press Space.");
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic menu demo",
        NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(Demo::new(cc)?))),
    )
}
