//! Headless screenshot of end-aligned list rows, for visual review of the kit fix.
//!
//! Writes `/tmp/attic-shots/kit-rows-after.png` at 2x. Like the app's screenshot tests, a missing
//! GPU adapter leaves the test passing with a message rather than failing the gate.

use std::path::PathBuf;

use attic_kit::components::lists::{
    CellOpts, CollectionRowOpts, RowLead, SongRowOpts, collection_row, group_cell, row_drag_handle,
    row_more_button, row_smart_pick_mark, song_row,
};
use attic_kit::components::surfaces::{SwitchOpts, set_row, set_switch_row, switch};
use attic_kit::{Scheme, Symbol, TextStyle, install, set_app_scheme, text};

fn shots_dir() -> PathBuf {
    std::env::var_os("ATTIC_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/attic-shots"))
}

#[test]
fn writes_a_png_of_rows_with_end_aligned_trailing_slots() {
    let scheme = Scheme::app(false);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(620.0, 520.0))
        .with_pixels_per_point(2.0)
        .with_max_steps(240)
        .wgpu()
        .with_context_setup(move |ctx| {
            install(ctx);
            set_app_scheme(ctx, &scheme);
        })
        .build_ui(|ui| {
            let fill = attic_kit::scheme(ui).surface;
            ui.painter().rect_filled(ui.max_rect(), 0.0, fill);

            let titles = [
                "Paper Lanterns",
                "A song with a name that runs on and on and cannot fit beside the menu",
            ];
            for (index, title) in titles.iter().enumerate() {
                if index > 0 {
                    ui.add_space(12.0);
                }
                group_cell(ui, index, titles.len(), CellOpts::default(), |ui| {
                    song_row(
                        ui,
                        title,
                        "Mira Okafor · an artist with a name that also runs on",
                        RowLead::Cover(None),
                        SongRowOpts::default(),
                        |ui| {
                            row_more_button(ui, title);
                        },
                    );
                });
            }
            ui.add_space(12.0);
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                song_row(
                    ui,
                    "Blue Hour",
                    "Mira Okafor",
                    RowLead::Number(3),
                    SongRowOpts::default(),
                    |ui| {
                        row_smart_pick_mark(ui);
                        row_drag_handle(ui, "Blue Hour");
                    },
                );
            });
            ui.add_space(12.0);
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                collection_row(
                    ui,
                    "The long way home, an album that needs an ellipsis here",
                    "Album · 11 songs",
                    CollectionRowOpts::default(),
                    |ui| {
                        ui.allocate_space(egui::vec2(56.0, 56.0));
                    },
                    Some(|ui: &mut egui::Ui| {
                        row_more_button(ui, "The long way home");
                    }),
                );
            });
            ui.add_space(12.0);
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                set_switch_row(
                    ui,
                    "Equaliser",
                    true,
                    Some("Shape the sound"),
                    Some(Symbol::Equalizer),
                );
            });
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                set_row(
                    ui,
                    "Theme",
                    Some("System, dark or light"),
                    Some(Symbol::Palette),
                    Some(|ui: &mut egui::Ui| {
                        text(ui, TextStyle::Figures, "System");
                    }),
                    true,
                );
            });
            group_cell(ui, 0, 1, CellOpts::default(), |ui| {
                set_row(
                    ui,
                    "Backup",
                    None,
                    None,
                    Some(|ui: &mut egui::Ui| {
                        switch(
                            ui,
                            false,
                            SwitchOpts {
                                enabled: false,
                                dense: true,
                                interactive: false,
                            },
                        );
                    }),
                    true,
                );
            });
        });

    harness.run_steps(30);
    match harness.render() {
        Ok(image) => {
            let dir = shots_dir();
            std::fs::create_dir_all(&dir).expect("create the shots directory");
            let path = dir.join("kit-rows-after.png");
            image.save(&path).expect("save the kit rows screenshot");
            assert!(path.exists());
        }
        Err(message) => eprintln!("no GPU for screenshots here: {message}"),
    }
}
