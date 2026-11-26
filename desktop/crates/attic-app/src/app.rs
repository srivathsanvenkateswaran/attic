//! The eframe app: owns the services and the router, and draws the shell each frame.

use crate::route::Router;

pub struct AtticApp {
    pub router: Router,
}

impl AtticApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        attic_kit::theme::install(&cc.egui_ctx);
        Self {
            router: Router::default(),
        }
    }
}

impl eframe::App for AtticApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::shell::show(ui, &mut self.router);
    }
}
