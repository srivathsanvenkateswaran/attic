//! A small eframe window for checking the kit's fonts, symbols and script fallbacks.
//!
//! Run with `cargo run -p attic-kit --example type_specimen`.

use attic_kit::{symbols, theme, typography};

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit specimen",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(Specimen { filled: false }))
        }),
    )
}

struct Specimen {
    filled: bool,
}

impl eframe::App for Specimen {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Type");
                ui.label("Each row is one role from Type.kt, at its size, line height and tracking.");
                ui.separator();
                for role in typography::TYPE_SCALE.all() {
                    ui.add(egui::Label::new(role.rich_text("Attic — 1234")).selectable(false));
                    ui.monospace(format!(
                        "{}  {}sp / {}sp  w{} wd{} r{} o{}  {}",
                        role.name,
                        role.size as u16,
                        role.line_height as u16,
                        role.weight,
                        role.width,
                        role.round,
                        role.optical_size,
                        role.font
                    ));
                    ui.add_space(4.0);
                }

                ui.separator();
                ui.heading("Symbols");
                ui.checkbox(&mut self.filled, "Filled");
                let tint = ui.visuals().text_color();
                egui::Grid::new("symbols").num_columns(8).spacing([8.0, 8.0]).show(ui, |ui| {
                    for symbol in symbols::Symbol::ALL {
                        ui.vertical_centered(|ui| {
                            symbols::icon(ui, symbol, self.filled, 24.0, tint);
                            ui.small(symbol.ligature());
                        });
                    }
                });

                ui.separator();
                ui.heading("Script fallbacks");
                ui.label("These lines are not in Google Sans Flex. They should come from the system fonts.");
                for (script, line) in [
                    ("Tamil", "இந்த பாடல் இரவில் கேட்க நல்லது — தமிழ் எழுத்துக்கள்."),
                    ("Devanagari", "यह गाना शाम को सुनना अच्छा लगेगा — हिंदी अक्षर।"),
                    ("CJK", "日本語と中文、한국어도 잘 보여야 합니다。"),
                    ("Symbols", "♪ · → ← … × − € ♫"),
                    ("Emoji", "Music 🎧 and a bright ☀️ day 🎵"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(script);
                        ui.add(egui::Label::new(typography::TYPE_SCALE.body_large.rich_text(line)));
                    });
                }
            });
        });
    }
}
