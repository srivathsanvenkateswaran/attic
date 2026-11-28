//! Open-source licences: the list under Settings and one notice's text.
//!
//! Both are detail pages with a large title that collapses into the bar. The list opens a notice;
//! the text page reads the paragraphs the shell loaded and can only go back.

use egui::{Id, Ui};

use attic_core::strings;
use attic_kit::ScrollOpts;
use attic_kit::foundation::spacing::space;

use crate::model::settings::licences::{LicenceState, OpenSourceNotice};
use crate::screens::Covers;

use super::{content_column, record};

fn list_scroll_id() -> Id {
    Id::NULL.with("attic::screens::licences::list")
}

fn detail_scroll_id() -> Id {
    Id::NULL.with("attic::screens::licences::detail")
}

/// A click in the list, or back from either page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenceIntent {
    Back,
    Open(String),
}

/// Scroll position, owned by the shell so returning from a notice restores it.
#[derive(Debug, Clone, Copy, Default)]
pub struct LicencesViewState {
    pub scroll_offset: f32,
}

/// The list of notices, in the order the model gives them.
pub fn show(
    ui: &mut Ui,
    notices: &[OpenSourceNotice],
    _covers: &dyn Covers,
    state: &mut LicencesViewState,
) -> Vec<LicenceIntent> {
    let title = strings::SETTINGS_LICENCES;
    let mut intents = Vec::new();
    let offset = state.scroll_offset;
    let bar = attic_kit::large_title_page(ui, title, offset, true, |ui| {
        let scroll = attic_kit::scroll_area(ui, list_scroll_id(), ScrollOpts::default(), |ui| {
            content_column(ui, |ui| {
                attic_kit::large_title(ui, title, 8.0);
                attic_kit::list_group(ui, notices.len(), |ui, index| {
                    let notice = &notices[index];
                    let rect = ui.available_rect_before_wrap();
                    let row = attic_kit::set_row(
                        ui,
                        &notice.name,
                        Some(&notice.licence),
                        None,
                        None::<fn(&mut Ui)>,
                        true,
                    );
                    record(
                        if index == 0 {
                            "licence-0"
                        } else {
                            "licence-row"
                        },
                        rect,
                    );
                    if row.clicked() || row.activated {
                        intents.push(LicenceIntent::Open(notice.id.clone()));
                    }
                });
            });
        });
        state.scroll_offset = scroll.offset;
    });
    if bar.back {
        intents.push(LicenceIntent::Back);
    }
    intents
}

/// One notice's text, as selectable paragraphs under a large title.
pub fn show_detail(
    ui: &mut Ui,
    model: &LicenceState,
    _covers: &dyn Covers,
    state: &mut LicencesViewState,
) -> Vec<LicenceIntent> {
    let title = model.notice.name.as_str();
    let mut intents = Vec::new();
    let offset = state.scroll_offset;
    let bar = attic_kit::large_title_page(ui, title, offset, true, |ui| {
        let scroll = attic_kit::scroll_area(ui, detail_scroll_id(), ScrollOpts::default(), |ui| {
            content_column(ui, |ui| {
                attic_kit::large_title(ui, title, 8.0);
                if let Some(paragraphs) = &model.paragraphs {
                    let colors = attic_kit::scheme(ui);
                    ui.horizontal(|ui| {
                        ui.add_space(space::COMPONENT_MARGIN);
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - space::COMPONENT_MARGIN).max(1.0));
                            for paragraph in paragraphs {
                                ui.add_space(6.0);
                                attic_kit::selectable_text(
                                    ui,
                                    attic_kit::TextStyle::BodyMedium,
                                    paragraph.clone(),
                                    colors.on_surface_variant,
                                    128,
                                );
                                ui.add_space(6.0);
                            }
                        });
                    });
                } else {
                    ui.add_space(76.0);
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - 48.0) / 2.0).max(0.0));
                        attic_kit::loading_indicator(ui, false, 48.0);
                    });
                    ui.add_space(76.0);
                }
            });
        });
        state.scroll_offset = scroll.offset;
    });
    if bar.back {
        intents.push(LicenceIntent::Back);
    }
    intents
}
