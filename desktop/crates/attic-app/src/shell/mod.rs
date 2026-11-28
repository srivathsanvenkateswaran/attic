//! The window shell: navigation rail, content area, player bar and overlays (desktop/DESIGN.md).
//!
//! This is a temporary placeholder so the wired app can be driven and screens can be checked while
//! their view models land. The screen tasks replace this file with the rail, player bar and
//! overlays drawn from their models.

use attic_kit::components::buttons::{ButtonOpts, button};
use egui::Ui;

pub mod frame;

use crate::app::AppAction;
use crate::route::{Overlay, Router, Tab};

pub fn show(ui: &mut Ui, router: &mut Router, actions: &mut Vec<AppAction>, songs: usize) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.horizontal(|ui| {
            for tab in Tab::ALL {
                let label = match tab {
                    Tab::Home => "Home",
                    Tab::Search => "Search",
                    Tab::Library => "Library",
                };
                if button(ui, label, ButtonOpts::default()).clicked() {
                    actions.push(AppAction::SelectTab(tab));
                }
            }
        });

        ui.heading(format!("{:?}", router.current()));
        ui.label(format!("{songs} songs in the library"));
        ui.label(format!(
            "tab {:?}, overlays {:?}",
            router.tab, router.overlays
        ));

        ui.horizontal(|ui| {
            if button(ui, "Play / pause", ButtonOpts::default()).clicked() {
                actions.push(AppAction::TogglePlayPause);
            }
            if button(ui, "Next", ButtonOpts::default()).clicked() {
                actions.push(AppAction::Next);
            }
            if button(ui, "Previous", ButtonOpts::default()).clicked() {
                actions.push(AppAction::Previous);
            }
        });
        ui.horizontal(|ui| {
            if button(ui, "Now Playing", ButtonOpts::default()).clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::NowPlaying));
            }
            if button(ui, "Queue", ButtonOpts::default()).clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::Queue));
            }
            if button(ui, "Lyrics", ButtonOpts::default()).clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::Lyrics));
            }
        });

        if let Some(dialog) = &router.dialog {
            ui.label(format!("Dialog: {dialog:?}"));
            if button(ui, "Close dialog", ButtonOpts::default()).clicked() {
                actions.push(AppAction::CloseDialog);
            }
        }
        if let Some(menu) = &router.menu {
            ui.label(format!("Menu: {menu:?}"));
            if button(ui, "Close menu", ButtonOpts::default()).clicked() {
                actions.push(AppAction::CloseMenu);
            }
        }
        for snackbar in &router.snackbars {
            ui.label(&snackbar.message);
        }
    });
}
