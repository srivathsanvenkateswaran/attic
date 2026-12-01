//! Settings, Open-source licences and the About window (desktop/DESIGN.md, Screens).
//!
//! Three pure views. [`page`] draws the Settings page, [`licences`] its list and one notice, and
//! [`about`] the contents of the About viewport. The shell owns the view state in each module and
//! maps the intents to app actions; nothing here calls a service.

pub mod about;
pub mod licences;
pub mod page;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use egui::{Rect, Ui};

/// The centred, at most 752 wide column Settings and its sub-pages draw in.
pub(super) fn content_column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let inset = attic_kit::foundation::spacing::readable_inset(ui.available_width());
    let width = (ui.available_width() - inset * 2.0).max(1.0);
    ui.horizontal(|ui| {
        ui.add_space(inset);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

/// The kit's menu rows borrow their labels as `&'static str`. The choices here are fixed, so each
/// distinct label is allocated once rather than once per frame.
pub(super) fn menu_label(text: &str) -> &'static str {
    static LABELS: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let labels = LABELS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut labels = labels
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(label) = labels.get(text) {
        return label;
    }
    let label: &'static str = Box::leak(text.to_owned().into_boxed_str());
    labels.insert(text.to_owned(), label);
    label
}

/// Remember where an interactive row landed, for headless click tests.
pub(super) fn record(name: &'static str, rect: Rect) {
    #[cfg(test)]
    tests::probes::record(name, rect);
    #[cfg(not(test))]
    {
        let _ = (name, rect);
    }
}
