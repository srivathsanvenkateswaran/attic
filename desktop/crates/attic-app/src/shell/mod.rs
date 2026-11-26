//! The window shell: navigation rail, content area, player bar and overlays (desktop/DESIGN.md).
//!
//! This is a temporary placeholder so the app can be driven while the screen tasks land. They
//! replace this file with the rail, player bar and overlays drawn from their view models.

use crate::app::AppAction;
use crate::route::{Overlay, Router, Tab};

pub fn show(ui: &mut egui::Ui, router: &mut Router, actions: &mut Vec<AppAction>) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.horizontal(|ui| {
            for tab in Tab::ALL {
                let label = match tab {
                    Tab::Home => "Home",
                    Tab::Search => "Search",
                    Tab::Library => "Library",
                };
                if ui.button(label).clicked() {
                    actions.push(AppAction::SelectTab(tab));
                }
            }
        });

        ui.heading(format!("{:?}", router.current()));
        ui.label(format!(
            "tab {:?}, overlays {:?}",
            router.tab, router.overlays
        ));

        ui.horizontal(|ui| {
            if ui.button("Play / pause").clicked() {
                actions.push(AppAction::TogglePlayPause);
            }
            if ui.button("Next").clicked() {
                actions.push(AppAction::Next);
            }
            if ui.button("Previous").clicked() {
                actions.push(AppAction::Previous);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Now Playing").clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::NowPlaying));
            }
            if ui.button("Queue").clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::Queue));
            }
            if ui.button("Lyrics").clicked() {
                actions.push(AppAction::ToggleOverlay(Overlay::Lyrics));
            }
        });

        if let Some(dialog) = &router.dialog {
            ui.label(format!("Dialog: {dialog:?}"));
            if ui.button("Close dialog").clicked() {
                actions.push(AppAction::CloseDialog);
            }
        }
        if let Some(menu) = &router.menu {
            ui.label(format!("Menu: {menu:?}"));
            if ui.button("Close menu").clicked() {
                actions.push(AppAction::CloseMenu);
            }
        }
        for snackbar in &router.snackbars {
            ui.label(&snackbar.message);
        }
    });
}
