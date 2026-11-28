//! The window shell: navigation rail, content area, player bar and overlays (desktop/DESIGN.md).

use crate::route::Router;

pub mod frame;

pub fn show(ui: &mut egui::Ui, router: &mut Router) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.label(format!("{:?}", router.current()));
    });
}
