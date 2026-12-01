//! Every navigation component in every state. Run with:
//! `cargo run -p attic-kit --example components_navigation`.
//! D toggles light and dark.

use attic_kit::color::Scheme;
use attic_kit::components::navigation::{
    AppBarSurface, ChipOpts, NavItem, SearchLead, SegOpts, chip_row, connected_button_group,
    detail_app_bar, filter_chip, list_label, navigation_rail, root_app_bar, scrolled_fraction,
    search_field, section_header,
};
use attic_kit::{
    ScrollOpts, Symbol, TextStyle, install, scroll_area, set_app_scheme, symbol, text,
    update_focus_mode,
};
use egui::{Id, Key, Rect, Sense, Vec2, vec2};

struct Example {
    dark: bool,
    destination: usize,
    glyph_query: String,
    back_query: String,
    chips: [bool; 4],
    segment: usize,
    recap_segment: usize,
}

impl Default for Example {
    fn default() -> Self {
        Self {
            dark: true,
            destination: 0,
            glyph_query: String::new(),
            back_query: String::from("night drives"),
            chips: [true, false, false, false],
            segment: 0,
            recap_segment: 1,
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit — navigation",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size(vec2(1000.0, 900.0)),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(true));
            Ok(Box::new(Example::default()))
        }),
    )
}

impl eframe::App for Example {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if ui.input(|input| input.key_pressed(Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(ui.ctx(), &Scheme::app(self.dark));
        }
        update_focus_mode(ui.ctx());

        egui::CentralPanel::default().show(ui, |ui| {
            scroll_area(
                ui,
                Id::NULL.with("nav_example"),
                ScrollOpts::default(),
                |ui| {
                    heading(ui, "Navigation rail");
                    ui.horizontal(|ui| {
                        let items = [
                            NavItem {
                                label: "Home",
                                symbol: Symbol::Home,
                            },
                            NavItem {
                                label: "Search",
                                symbol: Symbol::Search,
                            },
                            NavItem {
                                label: "Library",
                                symbol: Symbol::LibraryMusic,
                            },
                            NavItem {
                                label: "Settings",
                                symbol: Symbol::Settings,
                            },
                        ];
                        if let Some(index) =
                            navigation_rail(ui, &items, 1, self.destination, |ui| {
                                let rect =
                                    ui.allocate_response(Vec2::splat(40.0), Sense::hover()).rect;
                                let tint = attic_kit::scheme(ui).primary;
                                ui.painter().circle_filled(rect.center(), 6.0, tint);
                            })
                        {
                            self.destination = index;
                        }
                        ui.add_space(16.0);
                        ui.vertical(|ui| {
                            text(ui, TextStyle::BodyMedium, "Selected destination");
                            text(
                                ui,
                                TextStyle::BodySmall,
                                ["Home", "Search", "Library", "Settings"][self.destination],
                            );
                            text(
                                ui,
                                TextStyle::BodySmall,
                                "The dot at the rail's foot is the analysis slot.",
                            );
                        });
                    });

                    heading(ui, "Root top bars");
                    for scroll in [0.0, 0.5, 1.0] {
                        text(ui, TextStyle::BodySmall, format!("scrolled = {scroll}"));
                        root_app_bar(ui, "Attic", scroll, settings_slot);
                    }

                    heading(ui, "Detail top bars");
                    for surface in [
                        AppBarSurface::Plain,
                        AppBarSurface::Scrolled,
                        AppBarSurface::OverArt,
                    ] {
                        for back in [true, false] {
                            text(
                                ui,
                                TextStyle::BodySmall,
                                format!("{surface:?}, back = {back}"),
                            );
                            let response =
                                detail_app_bar(ui, "Paper Lanterns", surface, back, |ui| {
                                    settings_slot(ui);
                                    action_slot(ui, Symbol::Sort);
                                });
                            if response.back {
                                // A screen would pop its stack here.
                            }
                        }
                    }

                    heading(ui, "Search fields");
                    text(ui, TextStyle::BodySmall, "Glyph lead, empty");
                    let glyph = search_field(
                        ui,
                        &mut self.glyph_query,
                        "Search your music",
                        SearchLead::Glyph,
                    );
                    if glyph.submitted || glyph.cleared {
                        // A screen would run the query or clear its model here.
                    }
                    text(ui, TextStyle::BodySmall, "Back lead, with text");
                    let back = search_field(
                        ui,
                        &mut self.back_query,
                        "Search your music",
                        SearchLead::Back,
                    );
                    if back.back {
                        self.back_query.clear();
                    }

                    heading(ui, "Filter chips");
                    ui.horizontal(|ui| {
                        for (index, label) in ["Playlists", "Albums", "Songs", "Folders"]
                            .into_iter()
                            .enumerate()
                        {
                            let opts = ChipOpts {
                                trailing: if index == 3 {
                                    Some(Symbol::Close)
                                } else {
                                    None
                                },
                                ..ChipOpts::default()
                            };
                            if filter_chip(ui, label, self.chips[index], opts).clicked() {
                                self.chips[index] = !self.chips[index];
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        filter_chip(
                            ui,
                            "Disabled off",
                            false,
                            ChipOpts {
                                enabled: false,
                                ..ChipOpts::default()
                            },
                        );
                        filter_chip(
                            ui,
                            "Disabled on",
                            true,
                            ChipOpts {
                                enabled: false,
                                ..ChipOpts::default()
                            },
                        );
                    });
                    chip_row(ui, |ui| {
                        filter_chip(ui, "In a chip row", true, ChipOpts::default());
                        filter_chip(ui, "Second", false, ChipOpts::default());
                    });

                    heading(ui, "Connected button groups");
                    if let Some(index) = connected_button_group(
                        ui,
                        &["All", "Albums", "Artists", "Folders"],
                        self.segment,
                        SegOpts::default(),
                    ) {
                        self.segment = index;
                    }
                    if let Some(index) = connected_button_group(
                        ui,
                        &["This week", "This month", "This year", "All time"],
                        self.recap_segment,
                        SegOpts {
                            label_width: 86,
                            selected_weight: 1.3,
                            ..SegOpts::default()
                        },
                    ) {
                        self.recap_segment = index;
                    }
                    text(
                        ui,
                        TextStyle::BodySmall,
                        format!("scrolled_fraction(24) = {}", scrolled_fraction(24.0)),
                    );

                    heading(ui, "Headings");
                    section_header(ui, "Instant mixes", None, None::<fn(&mut egui::Ui)>);
                    section_header(
                        ui,
                        "Albums",
                        Some("Picked at random from your songs"),
                        None::<fn(&mut egui::Ui)>,
                    );
                    section_header(
                        ui,
                        "Top songs",
                        Some("From the last 30 days"),
                        Some(|ui: &mut egui::Ui| {
                            action_slot(ui, Symbol::PlayArrow);
                        }),
                    );
                    list_label(ui, "Up next, 9 songs");
                },
            );
        });
    }
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(12.0);
    text(ui, TextStyle::TitleLarge, title);
    ui.add_space(4.0);
}

/// A stand-in for the app's settings icon button: a 48 box with a kit glyph.
fn settings_slot(ui: &mut egui::Ui) {
    action_slot(ui, Symbol::Settings);
}

fn action_slot(ui: &mut egui::Ui, glyph: Symbol) {
    let response = ui.allocate_response(Vec2::splat(48.0), Sense::click());
    let rect = Rect::from_center_size(response.rect.center(), Vec2::splat(24.0));
    let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let tint = attic_kit::scheme(ui).on_surface_variant;
    symbol(&mut icon_ui, glyph, 24.0, false, tint);
}
