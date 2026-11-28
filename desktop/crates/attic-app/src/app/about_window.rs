//! The About viewport: one small window, opened from the app menu or Settings.
//!
//! A screenshot run draws the same content in the main window, where the one-shot capture can see
//! it. The viewport is still the path a person uses.

use egui::{Id, Key, Order, Rect, ViewportBuilder, ViewportId, vec2};

use crate::model::settings::about::{self, AboutModel};
use crate::route::Route;
use crate::screens::NoCovers;
use crate::screens::settings::about::{AboutIntent, show as show_about};

use super::AtticApp;
use super::actions::AppAction;

/// Opens the About window, or brings the existing one forward.
pub fn open(app: &mut AtticApp) {
    app.about_window = true;
    app.ctx.request_repaint();
}

/// Draws the About window while it is open.
pub fn show(app: &mut AtticApp, ui: &mut egui::Ui) {
    if !app.about_window {
        return;
    }
    let model = about::build(env!("CARGO_PKG_VERSION"));
    if app.screenshot.is_some() {
        let rect = Rect::from_center_size(ui.ctx().viewport_rect().center(), vec2(360.0, 420.0));
        egui::Area::new(Id::NULL.with("attic::about_capture"))
            .order(Order::Foreground)
            .interactable(false)
            .fixed_pos(rect.min)
            .default_size(rect.size())
            .show(ui.ctx(), |ui| {
                draw(ui, &model, &mut app.about_window, &mut app.actions);
            });
        return;
    }

    let ctx = app.ctx.clone();
    let open = &mut app.about_window;
    let actions = &mut app.actions;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("attic.about"),
        ViewportBuilder::default()
            .with_title(model.title)
            .with_inner_size(vec2(360.0, 420.0))
            .with_resizable(false),
        move |ui, _class| {
            if ui
                .input(|input| input.viewport().close_requested() || input.key_pressed(Key::Escape))
            {
                *open = false;
                return;
            }
            egui::CentralPanel::default().show(ui, |ui| draw(ui, &model, open, actions));
        },
    );
}

fn draw(ui: &mut egui::Ui, model: &AboutModel, open: &mut bool, actions: &mut Vec<AppAction>) {
    let fill = attic_kit::scheme(ui).surface;
    ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
    for intent in show_about(ui, model, &NoCovers) {
        match intent {
            AboutIntent::OpenUrl(url) => actions.push(AppAction::OpenUrl(url.to_owned())),
            AboutIntent::OpenLicences => {
                *open = false;
                actions.push(AppAction::Navigate(Route::Licences));
                actions.push(AppAction::ShowWindow);
            }
        }
    }
}
