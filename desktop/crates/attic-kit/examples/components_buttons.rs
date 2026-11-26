//! Gallery of the kit's buttons. Run with `cargo run -p attic-kit --example components_buttons`.
//!
//! Press D to switch between the light and dark app schemes. Hover, click and Tab through the
//! controls to see their layers, focus rings and pressed states.

use attic_kit::components::buttons::{
    ButtonOpts, ButtonSize, ButtonVariant, IconButtonOpts, IconButtonVariant, IconButtonWidth,
    ToggleOpts, button, button_group, extended_fab, fab, floating_toolbar, heart_button,
    icon_button, split_button, toggle_button, with_icon_tint,
};
use attic_kit::{Scheme, Symbol, TextStyle, set_app_scheme, text, theme, update_focus_mode};
use eframe::App;
use egui::Key;

struct Gallery {
    dark: bool,
    checked: bool,
    favourite: bool,
    expanded: bool,
    rows: Vec<String>,
}

impl App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        update_focus_mode(&ctx);
        if ui.input(|input| input.key_pressed(Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            text(
                ui,
                TextStyle::TitleLarge,
                format!(
                    "Buttons — {} theme",
                    if self.dark { "dark" } else { "light" }
                ),
            );
            text(
                ui,
                TextStyle::BodySmall,
                "Press D to switch theme. Tab moves focus, Enter or Space presses.",
            );

            section(ui, "Labelled buttons", |ui| {
                for variant in [
                    ButtonVariant::Filled,
                    ButtonVariant::Tonal,
                    ButtonVariant::Outlined,
                    ButtonVariant::Text,
                ] {
                    row(ui, &format!("{variant:?}"), |ui| {
                        for size in [ButtonSize::Small, ButtonSize::Medium] {
                            for enabled in [true, false] {
                                if button(
                                    ui,
                                    "Play",
                                    ButtonOpts {
                                        variant,
                                        size,
                                        enabled,
                                        ..Default::default()
                                    },
                                )
                                .clicked()
                                {
                                    self.rows.push(format!("{variant:?} {size:?} pressed"));
                                }
                            }
                        }
                    });
                }
                row(ui, "glyphs", |ui| {
                    button(
                        ui,
                        "Play",
                        ButtonOpts {
                            leading: Some(Symbol::PlayArrow),
                            ..Default::default()
                        },
                    );
                    button(
                        ui,
                        "More",
                        ButtonOpts {
                            variant: ButtonVariant::Tonal,
                            leading: Some(Symbol::Sort),
                            leading_filled: false,
                            trailing: Some(Symbol::ChevronRight),
                            ..Default::default()
                        },
                    );
                    button(
                        ui,
                        "Delete playlist",
                        ButtonOpts {
                            variant: ButtonVariant::Text,
                            content_color: Some(Scheme::app(self.dark).error),
                            ..Default::default()
                        },
                    );
                });
                row(ui, "squared off", |ui| {
                    button(
                        ui,
                        "Pause",
                        ButtonOpts {
                            squared: true,
                            leading: Some(Symbol::Pause),
                            ..Default::default()
                        },
                    );
                    button(
                        ui,
                        "Pause",
                        ButtonOpts {
                            size: ButtonSize::Medium,
                            squared: true,
                            leading: Some(Symbol::Pause),
                            ..Default::default()
                        },
                    );
                });
            });

            section(ui, "Icon buttons", |ui| {
                for variant in [
                    IconButtonVariant::Standard,
                    IconButtonVariant::Filled,
                    IconButtonVariant::Tonal,
                    IconButtonVariant::Outlined,
                ] {
                    row(ui, &format!("{variant:?}"), |ui| {
                        for (medium, width) in [
                            (false, IconButtonWidth::Narrow),
                            (false, IconButtonWidth::Default),
                            (false, IconButtonWidth::Wide),
                            (true, IconButtonWidth::Default),
                        ] {
                            icon_button(
                                ui,
                                Symbol::Add,
                                "Add playlist",
                                IconButtonOpts {
                                    variant,
                                    medium,
                                    width,
                                    ..Default::default()
                                },
                            );
                        }
                        icon_button(
                            ui,
                            Symbol::Add,
                            "Add playlist",
                            IconButtonOpts {
                                variant,
                                enabled: false,
                                ..Default::default()
                            },
                        );
                        icon_button(
                            ui,
                            Symbol::Favorite,
                            "Favourite",
                            IconButtonOpts {
                                variant,
                                filled: true,
                                dense: true,
                                ..Default::default()
                            },
                        );
                    });
                }
                row(ui, "tint", |ui| {
                    with_icon_tint(ui, Scheme::app(self.dark).error, |ui| {
                        icon_button(ui, Symbol::Delete, "Delete", IconButtonOpts::default());
                    });
                    icon_button(ui, Symbol::Delete, "Delete", IconButtonOpts::default());
                });
            });

            section(ui, "Toggles and heart", |ui| {
                row(ui, "toggle", |ui| {
                    let states = [false, true];
                    for (tonal, enabled) in [(false, true), (true, true), (false, false)] {
                        for checked in states {
                            if toggle_button(
                                ui,
                                Symbol::Shuffle,
                                checked,
                                "Shuffle ⌘S",
                                ToggleOpts {
                                    tonal_when_off: tonal,
                                    enabled,
                                    ..Default::default()
                                },
                            )
                            .clicked()
                            {
                                self.checked = !self.checked;
                            }
                        }
                    }
                });
                row(ui, "toggle sizes", |ui| {
                    toggle_button(
                        ui,
                        Symbol::ViewList,
                        self.checked,
                        "Show as grid",
                        ToggleOpts::default(),
                    );
                    toggle_button(
                        ui,
                        Symbol::GridView,
                        self.checked,
                        "Show as list",
                        ToggleOpts {
                            medium: true,
                            width: IconButtonWidth::Wide,
                            ..Default::default()
                        },
                    );
                });
                row(ui, "heart", |ui| {
                    if heart_button(ui, self.favourite, true).clicked() {
                        self.favourite = !self.favourite;
                    }
                    heart_button(ui, false, false);
                    heart_button(ui, true, false);
                });
            });

            section(ui, "Button groups", |ui| {
                button_group(ui, true, 8.0, |group| {
                    group.item(1.0, |ui| {
                        button(
                            ui,
                            "Songs",
                            ButtonOpts {
                                variant: ButtonVariant::Tonal,
                                fill_width: true,
                                ..Default::default()
                            },
                        )
                    });
                    group.item(2.0, |ui| {
                        button(
                            ui,
                            "Albums",
                            ButtonOpts {
                                variant: ButtonVariant::Tonal,
                                fill_width: true,
                                ..Default::default()
                            },
                        )
                    });
                });
                button_group(ui, false, 8.0, |group| {
                    group.item(1.0, |ui| {
                        button(
                            ui,
                            "Sort by title",
                            ButtonOpts {
                                variant: ButtonVariant::Outlined,
                                ..Default::default()
                            },
                        )
                    });
                    group.item(1.0, |ui| {
                        button(
                            ui,
                            "Sort by date",
                            ButtonOpts {
                                variant: ButtonVariant::Outlined,
                                ..Default::default()
                            },
                        )
                    });
                });
            });

            section(ui, "FABs and split button", |ui| {
                row(ui, "FAB", |ui| {
                    fab(ui, Symbol::Add, "New playlist", false);
                    fab(ui, Symbol::PlaylistAdd, "New playlist", true);
                });
                row(ui, "extended FAB", |ui| {
                    if extended_fab(ui, "New playlist", Symbol::Add, self.expanded).clicked() {
                        self.expanded = !self.expanded;
                    }
                    extended_fab(ui, "New playlist", Symbol::Add, false);
                });
                let split = split_button(ui, "Sort by title", "Sort options", Some(Symbol::Sort));
                if split.action.clicked() {
                    self.rows.push("sort action".to_owned());
                }
                if split.menu.clicked() {
                    self.rows.push("sort menu".to_owned());
                }
            });

            section(ui, "Floating toolbars", |ui| {
                floating_toolbar(ui, false, false, 64.0, |ui| {
                    icon_button(ui, Symbol::Shuffle, "Shuffle", IconButtonOpts::default());
                    icon_button(ui, Symbol::Repeat, "Repeat", IconButtonOpts::default());
                    icon_button(ui, Symbol::Favorite, "Favourite", IconButtonOpts::default());
                });
                floating_toolbar(ui, true, true, 56.0, |ui| {
                    icon_button(ui, Symbol::PlayArrow, "Play", IconButtonOpts::default());
                });
            });

            section(ui, "Pressed responses", |ui| {
                for line in &self.rows {
                    text(ui, TextStyle::BodySmall, line);
                }
            });
        });
    }
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(8.0);
    text(ui, TextStyle::TitleMedium, title);
    ui.add_space(4.0);
    add(ui);
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        text(ui, TextStyle::LabelMedium, label);
        ui.add_space(8.0);
        add(ui);
    });
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit buttons",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            Ok(Box::new(Gallery {
                dark: false,
                checked: false,
                favourite: false,
                expanded: true,
                rows: Vec::new(),
            }))
        }),
    )
}
