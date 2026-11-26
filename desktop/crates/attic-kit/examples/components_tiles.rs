//! The tiles example: every component in `attic_kit::components::tiles`, with generated cover art.
//!
//! Run with `cargo run -p attic-kit --example components_tiles`. D toggles light and dark.
//! Screen capture of app windows is not available in this session, so this only checks that the
//! example starts and renders without panicking.

use attic_kit::color::Scheme;
use attic_kit::components::surfaces::tile_columns;
use attic_kit::components::tiles::{
    HeroArt, HeroOpts, TileOpts, browse_columns, browse_tile, favourites_pill, hero_caption,
    hero_carousel, instant_mix_pill, instant_mixes, recap_card, shelf_with_tile_width, spotlight,
    stat_tile, tile, tile_grid,
};
use attic_kit::{install, scheme, set_app_scheme, update_focus_mode};
use egui::{Color32, Id, Layout, TextureId, Ui, vec2};

struct TilesExample {
    dark: bool,
    art: Vec<TextureId>,
    seed: Color32,
}

impl TilesExample {
    fn new(ctx: &egui::Context) -> Self {
        install(ctx);
        set_app_scheme(ctx, &Scheme::app(false));
        let art = (0..6)
            .map(|index| {
                let image = gradient(index);
                ctx.load_texture(
                    format!("tiles example {index}"),
                    image,
                    egui::TextureOptions::LINEAR,
                )
                .id()
            })
            .collect();
        Self {
            dark: false,
            art,
            seed: Color32::from_rgb(124, 49, 29),
        }
    }

    fn texture(&self, index: usize) -> TextureId {
        self.art[index % self.art.len()]
    }

    fn cover(&self, ui: &mut Ui, size: f32, index: usize) {
        let response = ui.allocate_response(vec2(size, size), egui::Sense::hover());
        let rect = response.rect;
        let colors = scheme(ui);
        ui.painter().rect_filled(
            rect,
            attic_kit::shapes::cover_radius(size),
            colors.surface_container_highest,
        );
        let mut mesh = attic_kit::shapes::textured_mesh(
            &attic_kit::shapes::rounded_rect_outline(rect, attic_kit::shapes::cover(size)),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        mesh.texture_id = self.texture(index);
        ui.painter().add(mesh);
    }
}

fn gradient(index: usize) -> egui::ColorImage {
    let mut image = egui::ColorImage::new([64, 64], vec![Color32::from_rgb(124, 49, 29); 64 * 64]);
    for y in 0..64 {
        for x in 0..64 {
            let t = (x + y) as f32 / 126.0;
            let hue = (index as f32 * 47.0 + t * 60.0) as u8;
            image.pixels[y * 64 + x] =
                Color32::from_rgb(hue.wrapping_add(40), 80 + t as u8 * 100, 180 - t as u8 * 60);
        }
    }
    image
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit tiles",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1184.0, 800.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(TilesExample::new(&cc.egui_ctx)))),
    )
}

impl eframe::App for TilesExample {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);
        let colors = scheme(ui);
        let ground = colors.surface;

        egui::CentralPanel::default().show(ui, |ui| {
            attic_kit::scroll_area(ui, Id::NULL.with("tiles example"), Default::default(), |ui| {
                ui.heading("Tiles");
                ui.label("D toggles light and dark. Tiles, shelves, the carousel, mixes and browse tiles.");

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    tile(ui, "Paper Lanterns", Some("Mira Okafor"), TileOpts::default(), |ui, width| {
                        self.cover(ui, width, 0);
                    });
                    tile(ui, "Mira Okafor", None, TileOpts { artist: true, ..TileOpts::default() }, |ui, width| {
                        self.cover(ui, width, 1);
                    });
                    tile(ui, "Porch Light", Some("Kavya Raman"), TileOpts { now: true, playing: true, ..TileOpts::default() }, |ui, width| {
                        self.cover(ui, width, 2);
                    });
                });

                ui.add_space(24.0);
                ui.allocate_ui_with_layout(vec2(880.0, 220.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    shelf_with_tile_width(ui, Id::NULL.with("example shelf"), ground, 112.0, |ui| {
                        for index in 0..8 {
                            tile(ui, &format!("Song {index}"), Some("Mira Okafor"), TileOpts { width: Some(112.0), ..TileOpts::default() }, |ui, width| {
                                self.cover(ui, width, index);
                            });
                            ui.add_space(attic_kit::space::SHELF_GAP);
                        }
                    });
                });

                ui.add_space(24.0);
                let columns = tile_columns(880.0);
                ui.label(format!("Tile grid: {columns} columns"));
                let names: Vec<String> = (0..14).map(|i| format!("Album {i}")).collect();
                tile_grid(ui, &names, columns, |ui, name| {
                    tile(ui, name, Some("Mira Okafor"), TileOpts { width: None, ..TileOpts::default() }, |ui, width| {
                        self.cover(ui, width, 3);
                    });
                });

                ui.add_space(24.0);
                ui.horizontal(|ui| {
                    favourites_pill(ui, "42", "songs", "Favourites", 248.0);
                    ui.add_space(8.0);
                    ui.allocate_ui_with_layout(vec2(700.0, 300.0), Layout::top_down(egui::Align::LEFT), |ui| {
                        hero_carousel(
                            ui,
                            Id::NULL.with("example hero"),
                            5,
                            HeroOpts::default(),
                            None::<fn(&mut Ui)>,
                            |index| HeroArt::Cover(Some(self.texture(index))),
                            |ui, index| { hero_caption(ui, &format!("Place {index}"), "Mira Okafor, 2025"); },
                        );
                    });
                });

                ui.add_space(24.0);
                ui.horizontal(|ui| {
                    instant_mix_pill(ui, "Porch Light", Some(self.texture(0)), true, false);
                    instant_mix_pill(ui, "Platform Ettu", Some(self.texture(1)), false, false);
                });
                let mixes: Vec<String> = (0..9).map(|i| format!("Mix {i}")).collect();
                ui.allocate_ui_with_layout(vec2(880.0, 220.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    instant_mixes(ui, &mixes, 3, |ui, title| {
                        instant_mix_pill(ui, title, Some(self.texture(2)), false, true);
                    });
                });

                ui.add_space(24.0);
                ui.allocate_ui_with_layout(vec2(880.0, 220.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    recap_card(ui, "Your 2026 so far", "18,420 minutes. See your top songs and cards to share.", |ui, size| {
                        self.cover(ui, size, 4);
                    });
                });

                ui.add_space(24.0);
                ui.allocate_ui_with_layout(vec2(880.0, 240.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    spotlight(ui, "More from", "Mira Okafor", Some(self.texture(5)), |ui| {
                        shelf_with_tile_width(ui, Id::NULL.with("example spotlight shelf"), colors.surface_container, 120.0, |ui| {
                            for index in 0..4 {
                                tile(ui, &format!("Album {index}"), None, TileOpts { width: Some(120.0), ..TileOpts::default() }, |ui, width| {
                                    self.cover(ui, width, index);
                                });
                                ui.add_space(attic_kit::space::SHELF_GAP);
                            }
                        });
                    });
                });

                ui.add_space(24.0);
                let browse_columns = browse_columns(880.0);
                ui.label(format!("Browse tiles: {browse_columns} columns"));
                ui.allocate_ui_with_layout(vec2(880.0, 100.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    browse_tile(ui, "Folders", Some("24 songs"), Some(self.seed), |ui, size| {
                        self.cover(ui, size, 0);
                    });
                });
                ui.allocate_ui_with_layout(vec2(880.0, 100.0), Layout::top_down(egui::Align::LEFT), |ui| {
                    browse_tile(ui, "Genres", None, Some(self.seed), |ui, size| {
                        self.cover(ui, size, 1);
                    });
                });

                ui.add_space(24.0);
                ui.horizontal(|ui| {
                    stat_tile(ui, "18,420", "minutes", true);
                    ui.add_space(8.0);
                    stat_tile(ui, "142", "artists", false);
                });
                ui.add_space(24.0);
            });
        });
    }
}
