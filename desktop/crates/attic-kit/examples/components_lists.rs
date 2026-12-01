//! Every list component in DESIGN.md, in each variant and state, with a 2,000-row virtual list.
//!
//! Run with `cargo run -p attic-kit --example components_lists`. D toggles light and dark.

use attic_kit::color::Scheme;
use attic_kit::components::lists::{
    CellOpts, CollectionRowOpts, DragResult, RowLead, SongRowOpts, collection_row, group_cell,
    group_cell_color, group_items, liftable_cell, list_group, reorderable_items, row_add_toggle,
    row_count, row_drag_handle, row_more_button, row_remove_button, row_smart_pick_mark, song_row,
    with_group_cell_color,
};
use attic_kit::components::navigation::{list_label, section_header};
use attic_kit::components::surfaces::{
    SetIcon, SetIconOpts, large_title, large_title_page, readable_padding, row_title, set_icon_row,
    set_note, set_note_status, set_radio_row, set_row, set_switch_row, settings_section, status,
    supporting_text,
};
use attic_kit::{
    ScrollOpts, Symbol, TextStyle, install, scroll_area, set_app_scheme, symbol, text,
    update_focus_mode,
};
use egui::{Id, Ui};

struct Demo {
    dark: bool,
    added: bool,
    checked: bool,
    selected: usize,
    lifted: bool,
    rows: Vec<String>,
    last: String,
}

impl Default for Demo {
    fn default() -> Self {
        Self {
            dark: false,
            added: false,
            checked: true,
            selected: 1,
            lifted: false,
            rows: [
                "Paper Lanterns",
                "Slow Ferry",
                "Blue Hour",
                "The Long Way Home",
                "Cassette Sky",
                "Low Tide",
            ]
            .map(str::to_owned)
            .to_vec(),
            last: "nothing clicked yet".to_owned(),
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit: lists",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 900.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            Ok(Box::new(Demo::default()))
        }),
    )
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);

        egui::CentralPanel::default().show(ui, |ui| {
            scroll_area(
                ui,
                Id::NULL.with("lists_example"),
                ScrollOpts::default(),
                |ui| {
                    self.cells(ui);
                    self.rows(ui);
                    self.trailing(ui);
                    self.collections(ui);
                    self.settings(ui);
                    self.reorder(ui);
                    self.virtual_list(ui);
                },
            );
        });
    }
}

impl Demo {
    fn heading(ui: &mut Ui, value: &str) {
        section_header(ui, value, None, None::<fn(&mut Ui)>);
    }

    fn cells(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Group cells");
        list_group(ui, 3, |ui, index| {
            ui.allocate_space(egui::vec2(ui.available_width(), 40.0));
            if index == 1 {
                text(ui, TextStyle::BodyMedium, format!("cell {index}"));
            }
        });
        ui.add_space(12.0);
        with_group_cell_color(ui, attic_kit::scheme(ui).surface_container_highest, |ui| {
            group_cell(ui, 0, 2, CellOpts::default(), |ui| {
                text(ui, TextStyle::BodyMedium, "a cell in a dialog");
            });
            group_cell(ui, 1, 2, CellOpts::default(), |ui| {
                text(ui, TextStyle::BodyMedium, "dialog cell colour");
            });
        });
        ui.add_space(12.0);
        liftable_cell(ui, 0, 2, self.lifted, |ui| {
            text(ui, TextStyle::BodyMedium, "liftable (press L)");
        });
        liftable_cell(ui, 1, 2, false, |ui| {
            text(ui, TextStyle::BodyMedium, "its neighbour");
        });
        if ui.input(|input| input.key_pressed(egui::Key::L)) {
            self.lifted = !self.lifted;
        }
        text(
            ui,
            TextStyle::BodySmall,
            format!("group cell colour: {:?}", group_cell_color(ui)),
        );
    }

    fn rows(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Song rows");
        let leads = [
            RowLead::Cover(None),
            RowLead::Number(7),
            RowLead::RankedCover(2, None),
            RowLead::RankedArtist(3, None),
            RowLead::None,
        ];
        for (index, lead) in leads.into_iter().enumerate() {
            let row = song_row(
                ui,
                "Paper Lanterns",
                "Mira Okafor",
                lead,
                SongRowOpts {
                    current: index == 0,
                    playing: index == 0,
                    ..Default::default()
                },
                |ui| {
                    row_more_button(ui, "Paper Lanterns");
                },
            );
            if row.clicked() {
                self.last = format!("lead {index} clicked");
            }
        }
        let lifted = song_row(
            ui,
            "Slow Ferry",
            "Mira Okafor",
            RowLead::Cover(None),
            SongRowOpts {
                lifted: true,
                has_menu: true,
                ..Default::default()
            },
            |ui| {
                row_count(ui, "187 plays");
            },
        );
        if lifted.secondary_clicked() {
            self.last = "the menu key opened the lifted row".to_owned();
        }
        let clipped_title = "A song with a name that runs on and on and cannot fit beside the menu";
        song_row(
            ui,
            clipped_title,
            "Mira Okafor · from an album whose name also runs on",
            RowLead::Cover(None),
            SongRowOpts::default(),
            |ui| {
                row_more_button(ui, clipped_title);
            },
        );
        let empty = song_row(
            ui,
            "Mira Okafor",
            "",
            RowLead::RankedArtist(1, None),
            SongRowOpts::default(),
            |_| {},
        );
        if empty.clicked() {
            self.last = "artist clicked".to_owned();
        }
        let inert = song_row(
            ui,
            "An inert row",
            "no click, no menu",
            RowLead::None,
            SongRowOpts {
                clickable: false,
                ..Default::default()
            },
            |_| {},
        );
        let _ = inert.response.clone();
    }

    fn trailing(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Trailing controls and hints");
        list_label(ui, "Controls in a row");
        song_row(
            ui,
            "Blue Hour",
            "Mira Okafor",
            RowLead::Cover(None),
            SongRowOpts::default(),
            |ui| {
                row_smart_pick_mark(ui);
                row_remove_button(ui, "Blue Hour");
                row_drag_handle(ui, "Blue Hour");
            },
        );
        song_row(
            ui,
            "The Long Way Home",
            "Mira Okafor",
            RowLead::None,
            SongRowOpts::default(),
            |ui| {
                if row_add_toggle(ui, "The Long Way Home", self.added).clicked() {
                    self.added = !self.added;
                }
            },
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            row_more_button(ui, "Cassette Sky");
            row_drag_handle(ui, "Cassette Sky");
            row_add_toggle(ui, "Cassette Sky", self.added);
            row_count(ui, "12 plays");
            row_smart_pick_mark(ui);
        });
        text(
            ui,
            TextStyle::BodySmall,
            format!("Last action: {}", self.last),
        );
    }

    fn collections(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Collection rows");
        for (selected, clickable) in [(false, true), (true, true), (false, false)] {
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                let row = collection_row(
                    ui,
                    "Paper Lanterns",
                    "Album · 11 songs",
                    CollectionRowOpts {
                        selected,
                        clickable,
                        has_menu: clickable,
                    },
                    |ui| {
                        ui.allocate_space(egui::vec2(56.0, 56.0));
                    },
                    Some(|ui: &mut Ui| {
                        row_more_button(ui, "Paper Lanterns");
                    }),
                );
                if row.clicked() {
                    self.last = format!("collection {selected}/{clickable} clicked");
                }
            });
            ui.add_space(12.0);
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Settings rows");
        large_title(ui, "Settings", 16.0);
        settings_section(ui, "Appearance");
        set_row(
            ui,
            "Theme",
            Some("System, dark or light"),
            Some(Symbol::Palette),
            Some(|ui: &mut Ui| {
                text(ui, TextStyle::Figures, "System");
            }),
            true,
        );
        let toggle = set_switch_row(
            ui,
            "Equaliser",
            self.checked,
            Some("Shape the sound"),
            Some(Symbol::Equalizer),
        );
        if toggle.clicked() {
            self.checked = !self.checked;
        }
        for index in 0..3 {
            let row = set_radio_row(
                ui,
                ["System", "Dark", "Light"][index],
                self.selected == index,
                None,
            );
            if row.clicked() {
                self.selected = index;
            }
        }
        set_icon_row(
            ui,
            SetIcon::Symbol(Symbol::Info),
            SetIconOpts {
                center: true,
                clickable: true,
            },
            Some(|ui: &mut Ui| {
                symbol(
                    ui,
                    Symbol::ChevronRight,
                    20.0,
                    false,
                    attic_kit::scheme(ui).on_surface_variant,
                );
            }),
            |ui| {
                row_title(ui, "Open-source licences");
            },
        );
        let mut custom = |ui: &mut Ui| {
            symbol(
                ui,
                Symbol::Favorite,
                20.0,
                true,
                attic_kit::scheme(ui).on_secondary_container,
            );
        };
        set_icon_row(
            ui,
            SetIcon::Custom(&mut custom),
            SetIconOpts::default(),
            None::<fn(&mut Ui)>,
            |ui| {
                row_title(ui, "Favourites");
                supporting_text(ui, "Songs you marked with the heart.");
                status(ui, "Synced on this device", false);
            },
        );
        settings_section(ui, "Backup");
        set_note(ui, "Backups stay on this device.", |ui| {
            set_note_status(ui, "Backing up…");
        });
        text(
            ui,
            TextStyle::BodySmall,
            format!("Readable inset at 1184: {}", readable_padding(1184.0)),
        );
        let bar = large_title_page(ui, "Licences", 45.0, true, |ui| {
            text(
                ui,
                TextStyle::BodyMedium,
                "Page content under the collapsed bar.",
            );
        });
        if bar.back {
            self.last = "back in the large title page".to_owned();
        }
    }

    fn reorder(&mut self, ui: &mut Ui) {
        Self::heading(ui, "Reorderable rows");
        let items = self.rows.clone();
        let mut scroll = 0.0f32;
        let DragResult {
            moved,
            from,
            to,
            autoscroll,
            ..
        } = reorderable_items(
            ui,
            Id::NULL.with("reorder_example"),
            &items,
            64.0,
            |ui, index, title, lifted| {
                song_row(
                    ui,
                    title,
                    "Mira Okafor",
                    RowLead::Number(index as u32 + 1),
                    SongRowOpts {
                        lifted,
                        ..Default::default()
                    },
                    |ui| {
                        row_drag_handle(ui, title);
                    },
                );
            },
        );
        scroll += autoscroll;
        let _ = scroll;
        if moved
            && let (Some(from), Some(to)) = (from, to)
            && from < self.rows.len()
            && to < self.rows.len()
            && from != to
        {
            let row = self.rows.remove(from);
            self.rows.insert(to, row);
            self.last = format!("moved row {from} to {to}");
        }
    }

    fn virtual_list(&mut self, ui: &mut Ui) {
        Self::heading(ui, "2,000 virtual rows");
        let items: Vec<String> = (0..2000).map(|i| format!("Song {i}")).collect();
        let output = group_items(ui, &items, 64.0, |ui, index, title| {
            song_row(
                ui,
                title,
                "Mira Okafor",
                RowLead::Number(index as u32 + 1),
                SongRowOpts::default(),
                |ui| {
                    row_more_button(ui, title);
                },
            );
        });
        text(
            ui,
            TextStyle::BodySmall,
            format!(
                "scroll offset {}, content height {}",
                output.offset, output.content_height
            ),
        );
    }
}
