//! every surface in the kit: sheet heads and rows, cards, empty states, progress, settings rows,
//! the three dialog widths, a confirm dialog and snackbars with and without an action.
//!
//! Run with `cargo run -p attic-kit --example components_surfaces`. D toggles light and dark.

use attic_kit::color::Scheme;
use attic_kit::components::surfaces::{
    DialogHead, DialogOpts, DialogResponse, EmptyPicture, FieldOpts, LyricState, SetIcon,
    SnackbarPlacement, SwitchOpts, confirm_dialog, dialog, dialog_body, dialog_text_field,
    empty_state, info_card, key_value, linear_progress, loading_state, lyric_line, row_columns,
    set_icon_row, set_row, set_switch_row, settings_section, sheet_divider, sheet_header,
    sheet_row, sheet_subtitle, sheet_title, snackbar_at, switch, tile_columns,
};
use attic_kit::{Symbol, TextStyle, install, set_app_scheme, text, update_focus_mode};
use eframe::App;
use egui::Id;
use egui::Ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenDialog {
    Short,
    Medium,
    Wide,
    Confirm,
}

struct SurfacesExample {
    dark: bool,
    open: Option<OpenDialog>,
    name: String,
    checked: bool,
    fraction: f32,
    snackbar: &'static str,
    action: Option<&'static str>,
}

impl Default for SurfacesExample {
    fn default() -> Self {
        Self {
            dark: false,
            open: None,
            name: String::new(),
            checked: false,
            fraction: 0.4,
            snackbar: "Playing next",
            action: None,
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit surfaces",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_always_on_top(),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            Ok(Box::new(SurfacesExample::default()))
        }),
    )
}

impl App for SurfacesExample {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("400 dialog").clicked() {
                    self.open = Some(OpenDialog::Short);
                }
                if ui.button("560 dialog").clicked() {
                    self.open = Some(OpenDialog::Medium);
                }
                if ui.button("720 dialog").clicked() {
                    self.open = Some(OpenDialog::Wide);
                }
                if ui.button("Confirm dialog").clicked() {
                    self.open = Some(OpenDialog::Confirm);
                }
                if ui.button("Snackbar").clicked() {
                    self.snackbar = "Added to playlist";
                    self.action = None;
                }
                if ui.button("Snackbar with action").clicked() {
                    self.snackbar = "File copied";
                    self.action = Some("Undo");
                }
            });

            attic_kit::foundation::scroll::scroll_area(
                ui,
                Id::NULL.with("surfaces example"),
                attic_kit::ScrollOpts::default(),
                |ui| {
                    text(ui, TextStyle::HeadlineSmallEmphasized, "Surfaces");

                    text(ui, TextStyle::TitleLarge, "Sheet head and rows");
                    ui.set_width(560.0);
                    sheet_header(ui, "Mira Okafor", "Khan Saab", |ui, side| {
                        ui.allocate_ui(egui::Vec2::splat(side), |ui| {
                            ui.centered_and_justified(|ui| {
                                text(ui, TextStyle::BodySmall, "art");
                            });
                        });
                    });
                    sheet_title(ui, "Add to playlist");
                    sheet_subtitle(ui, "Choose where to file this song", 1);
                    sheet_divider(ui);
                    sheet_row(ui, Symbol::Add, "New playlist", Default::default());
                    sheet_row(
                        ui,
                        Symbol::Check,
                        "Favourites",
                        attic_kit::components::surfaces::SheetRowOpts {
                            selected: true,
                            ..Default::default()
                        },
                    );

                    text(ui, TextStyle::TitleLarge, "Cards and lyric lines");
                    info_card(ui, Some("Credits"), Some(Symbol::Info), |ui| {
                        key_value(ui, "Performed by", "Mira Okafor");
                        key_value(ui, "Composed by", "Khan Saab");
                    });
                    info_card(ui, Some("Lyrics"), Some(Symbol::Lyrics), |ui| {
                        lyric_line(ui, "A line already sung", LyricState::Sung, false, None);
                        lyric_line(ui, "The line being sung", LyricState::Current, false, None);
                        lyric_line(ui, "A line to come", LyricState::Upcoming, false, None);
                    });

                    text(ui, TextStyle::TitleLarge, "Empty states");
                    for (title, picture) in [
                        ("Nothing here yet", EmptyPicture::Clover(Symbol::MusicNote)),
                        ("No results", EmptyPicture::Symbol(Symbol::SearchOff)),
                        ("Attic", EmptyPicture::Mark),
                        ("Nothing up next", EmptyPicture::None),
                    ] {
                        empty_state(
                            ui,
                            title,
                            Some("Try another search"),
                            picture,
                            None::<fn(&mut Ui)>,
                        );
                    }

                    text(ui, TextStyle::TitleLarge, "Progress and loading");
                    linear_progress(ui, self.fraction);
                    self.fraction = (self.fraction + 0.001) % 1.0;
                    ui.add(egui::Slider::new(&mut self.fraction, 0.0..=1.0));

                    text(ui, TextStyle::TitleLarge, "Settings rows");
                    settings_section(ui, "Appearance");
                    set_row(
                        ui,
                        "Theme",
                        Some("Follow the system"),
                        Some(Symbol::Palette),
                        None::<fn(&mut Ui)>,
                        true,
                    );
                    set_switch_row(ui, "Show lyrics", self.checked, None, None);
                    let mut custom = |ui: &mut Ui| {
                        text(ui, TextStyle::BodySmall, "custom");
                    };
                    set_icon_row(
                        ui,
                        SetIcon::Custom(&mut custom),
                        Default::default(),
                        None::<fn(&mut Ui)>,
                        |ui| {
                            text(ui, TextStyle::SettingTitle, "Custom icon row");
                        },
                    );
                    switch(
                        ui,
                        self.checked,
                        SwitchOpts {
                            enabled: true,
                            ..SwitchOpts::default()
                        },
                    );
                    if ui.ctx().input(|input| input.key_pressed(egui::Key::Space)) {
                        self.checked = !self.checked;
                    }

                    text(ui, TextStyle::TitleLarge, "Layout helpers");
                    text(
                        ui,
                        TextStyle::BodyMedium,
                        format!(
                            "row columns: {}, tile columns: {}",
                            row_columns(ui.available_width()),
                            tile_columns(ui.available_width())
                        ),
                    );

                    text(ui, TextStyle::TitleLarge, "Loading state");
                    loading_state(ui, Id::NULL.with("example loading"));
                },
            );
        });

        if let Some(response) = snackbar_at(
            ui,
            self.snackbar,
            self.action,
            SnackbarPlacement::Content { player_bar: false },
        ) && response.clicked()
        {
            self.snackbar = "Action tapped";
            self.action = None;
        }

        let dialog_id = Id::NULL.with("example dialog");
        let response = match self.open {
            Some(OpenDialog::Short | OpenDialog::Medium | OpenDialog::Wide) => {
                let width = match self.open {
                    Some(OpenDialog::Short) => 400.0,
                    Some(OpenDialog::Wide) => 720.0,
                    _ => 560.0,
                };
                dialog(
                    ui,
                    dialog_id,
                    DialogOpts {
                        width,
                        body: Some("A short sentence under the dialog's title."),
                        confirm: "Create",
                        dismiss: Some("Cancel"),
                        ..DialogOpts::default()
                    },
                    DialogHead::Title("Playlist name"),
                    |ui| {
                        dialog_body(ui, |ui| {
                            dialog_text_field(
                                ui,
                                &mut self.name,
                                "Playlist name",
                                FieldOpts {
                                    select_all_on_open: true,
                                    ..FieldOpts::default()
                                },
                            );
                        });
                    },
                    |_| {},
                )
            }
            Some(OpenDialog::Confirm) => confirm_dialog(
                ui,
                dialog_id,
                "Delete playlist?",
                Some("This removes the playlist but not its songs."),
                "Delete",
                true,
            ),
            None => DialogResponse::none(),
        };
        if response.dismissed || response.confirmed {
            self.open = None;
        }
    }
}
