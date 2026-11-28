//! The About viewport: one small window, opened from the app menu or Settings.

use egui::{Key, ViewportBuilder, ViewportId, vec2};

use crate::model::settings::about;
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
pub fn show(app: &mut AtticApp) {
    if !app.about_window {
        app.about_ctx = None;
        return;
    }
    let model = about::build(env!("CARGO_PKG_VERSION"));
    let ctx = app.ctx.clone();
    let open = &mut app.about_window;
    let actions = &mut app.actions;
    let about_ctx = &mut app.about_ctx;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("attic.about"),
        ViewportBuilder::default()
            .with_title(model.title)
            .with_inner_size(vec2(360.0, 420.0))
            .with_resizable(false),
        move |ui, _class| {
            *about_ctx = Some(ui.ctx().clone());
            if ui
                .input(|input| input.viewport().close_requested() || input.key_pressed(Key::Escape))
            {
                *open = false;
                return;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                let fill = attic_kit::scheme(ui).surface;
                ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
                for intent in show_about(ui, &model, &NoCovers) {
                    match intent {
                        AboutIntent::OpenUrl(url) => {
                            actions.push(AppAction::OpenUrl(url.to_owned()));
                        }
                        AboutIntent::OpenLicences => {
                            *open = false;
                            actions.push(AppAction::Navigate(Route::Licences));
                            actions.push(AppAction::ShowWindow);
                        }
                    }
                }
            });
        },
    );
}
