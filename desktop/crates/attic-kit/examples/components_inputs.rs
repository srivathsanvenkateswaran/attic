//! Every input component in every state. Run with:
//! `cargo run -p attic-kit --example components_inputs`
//! D toggles light and dark.

use attic_kit::color::Scheme;
use attic_kit::components::inputs::{SliderOpts, slider};
use attic_kit::components::navigation::{SearchLead, search_field};
use attic_kit::components::surfaces::{
    FieldOpts, RadioOpts, SwitchOpts, dialog_text_field, radio, radio_value, switch, switch_value,
};
use attic_kit::{TextStyle, install, secondary_text, set_app_scheme, text, update_focus_mode};

#[derive(Default)]
struct Inputs {
    dark: bool,
    search_glyph: String,
    search_back: String,
    name: String,
    error_name: String,
    switch_off: bool,
    switch_on: bool,
    radio_chosen: bool,
    radio_off: bool,
    volume: f32,
    muted: bool,
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit inputs",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_always_on_top(),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            Ok(Box::<Inputs>::default())
        }),
    )
}

impl eframe::App for Inputs {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);
        self.volume = self.volume.clamp(0.0, 1.0);

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.set_width(680.0);
                heading(ui, "Search field");
                secondary_text(
                    ui,
                    TextStyle::BodySmall,
                    "Glyph, empty — right click for the text menu",
                );
                let _ = search_field(
                    ui,
                    &mut self.search_glyph,
                    "Search your music",
                    SearchLead::Glyph,
                );
                ui.add_space(8.0);
                secondary_text(
                    ui,
                    TextStyle::BodySmall,
                    "Back, with text — Esc clears, then leaves",
                );
                let back = search_field(
                    ui,
                    &mut self.search_back,
                    "Search your music",
                    SearchLead::Back,
                );
                if back.back {
                    self.search_back.clear();
                }

                heading(ui, "Dialog text fields");
                secondary_text(ui, TextStyle::BodySmall, "At rest");
                let _ =
                    dialog_text_field(ui, &mut self.name, "Playlist name", FieldOpts::default());
                ui.add_space(8.0);
                secondary_text(ui, TextStyle::BodySmall, "Prefilled, error line");
                let _ = dialog_text_field(
                    ui,
                    &mut self.error_name,
                    "Playlist name",
                    FieldOpts {
                        error: Some("That name is already used."),
                        caret_at_end: true,
                        ..Default::default()
                    },
                );

                heading(ui, "Switches");
                ui.horizontal(|ui| {
                    let _ = switch_value(ui, &mut self.switch_off, SwitchOpts::new());
                    secondary_text(ui, TextStyle::BodySmall, "off");
                });
                ui.horizontal(|ui| {
                    let _ = switch_value(ui, &mut self.switch_on, SwitchOpts::new());
                    secondary_text(ui, TextStyle::BodySmall, "on");
                });
                ui.horizontal(|ui| {
                    let _ = switch(
                        ui,
                        false,
                        SwitchOpts {
                            enabled: false,
                            ..SwitchOpts::default()
                        },
                    );
                    secondary_text(ui, TextStyle::BodySmall, "disabled off");
                });
                ui.horizontal(|ui| {
                    let _ = switch(
                        ui,
                        true,
                        SwitchOpts {
                            enabled: false,
                            ..SwitchOpts::default()
                        },
                    );
                    secondary_text(ui, TextStyle::BodySmall, "disabled on");
                });
                ui.horizontal(|ui| {
                    let _ = switch(
                        ui,
                        true,
                        SwitchOpts {
                            interactive: false,
                            ..SwitchOpts::default()
                        },
                    );
                    secondary_text(ui, TextStyle::BodySmall, "decoration in a settings row");
                });

                heading(ui, "Radios");
                ui.horizontal(|ui| {
                    let _ = radio_value(ui, &mut self.radio_off, RadioOpts::new());
                    secondary_text(ui, TextStyle::BodySmall, "unselected");
                });
                ui.horizontal(|ui| {
                    let _ = radio_value(ui, &mut self.radio_chosen, RadioOpts::new());
                    secondary_text(ui, TextStyle::BodySmall, "selected");
                });
                ui.horizontal(|ui| {
                    let _ = radio(
                        ui,
                        false,
                        RadioOpts {
                            enabled: false,
                            ..RadioOpts::default()
                        },
                    );
                    secondary_text(ui, TextStyle::BodySmall, "disabled");
                });
                ui.horizontal(|ui| {
                    let _ = radio(
                        ui,
                        true,
                        RadioOpts {
                            interactive: false,
                            ..RadioOpts::default()
                        },
                    );
                    secondary_text(ui, TextStyle::BodySmall, "decoration in a settings row");
                });

                heading(ui, "Slider");
                ui.add_space(8.0);
                let result = slider(
                    ui,
                    &mut self.volume,
                    0.0..=1.0,
                    SliderOpts {
                        enabled: true,
                        step: Some(0.01),
                        description: None,
                    },
                );
                if result.changed {
                    self.muted = false;
                }
                secondary_text(
                    ui,
                    TextStyle::BodySmall,
                    format!(
                        "volume {}%, muted {}",
                        (self.volume * 100.0).round() as u32,
                        self.muted
                    ),
                );
                ui.add_space(8.0);
                let mut level = 0.35_f32;
                let _ = slider(
                    ui,
                    &mut level,
                    0.0..=1.0,
                    SliderOpts {
                        enabled: false,
                        step: Some(0.01),
                        description: None,
                    },
                );
                secondary_text(ui, TextStyle::BodySmall, "disabled");
                ui.add_space(24.0);
            });
        });
    }
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(12.0);
    text(ui, TextStyle::TitleLarge, title);
    ui.add_space(8.0);
}
