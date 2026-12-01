//! Every cover variant from DESIGN.md, in one window. D toggles light and dark; Space switches
//! the picture, so a texture painted for the first time fades in.
//!
//! Run with `cargo run -p attic-kit --example components_covers`.

use attic_kit::color::Scheme;
use attic_kit::components::covers::{
    CoverShape, artist_cover, cover, favourites_art, mosaic, no_art,
};
use attic_kit::{TextStyle, install, set_app_scheme, text};
use eframe::App;
use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};

const SHAPES: &[(CoverShape, &str)] = &[
    (CoverShape::BySize, "BySize"),
    (CoverShape::Square, "Square"),
    (CoverShape::Circle, "Circle"),
    (CoverShape::Cookie, "Cookie"),
    (CoverShape::Rounded(12), "Rounded(12)"),
];

struct Covers {
    dark: bool,
    art: usize,
    textures: Vec<TextureHandle>,
}

impl App for Covers {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        if ui.input(|input| input.key_pressed(egui::Key::Space)) {
            self.art = (self.art + 1) % self.textures.len();
        }

        let ids: Vec<TextureId> = self.textures.iter().map(TextureHandle::id).collect();
        let art = Some(ids[self.art]);

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                text(
                    ui,
                    TextStyle::TitleLarge,
                    "Covers — D toggles theme, Space switches art",
                );

                section(ui, "cover: sizes, with art", |ui| {
                    for &size in &[40.0, 48.0, 64.0, 100.0, 128.0, 180.0, 200.0] {
                        ui.vertical(|ui| {
                            cover(ui, art, Some(size), CoverShape::BySize);
                            label(ui, format!("{size:.0}"));
                        });
                    }
                });
                section(ui, "cover: shapes", |ui| {
                    for &(shape, name) in SHAPES {
                        for &picture in &[Some(ids[0]), None] {
                            ui.vertical(|ui| {
                                cover(ui, picture, Some(72.0), shape);
                                label(
                                    ui,
                                    format!(
                                        "{name} {}",
                                        if picture.is_some() { "art" } else { "no art" }
                                    ),
                                );
                            });
                        }
                    }
                });
                section(ui, "artist_cover: never a circle", |ui| {
                    for &size in &[48.0, 72.0, 120.0] {
                        ui.vertical(|ui| {
                            artist_cover(ui, art, Some(size));
                            label(ui, format!("{size:.0}"));
                        });
                    }
                });
                section(ui, "mosaic: four, two, one, none", |ui| {
                    for &(shape, name) in SHAPES {
                        for &count in &[4, 2, 1, 0] {
                            ui.vertical(|ui| {
                                mosaic(ui, &ids[..count], Some(88.0), shape);
                                label(ui, format!("{name} ×{count}"));
                            });
                        }
                    }
                });
                section(ui, "favourites_art", |ui| {
                    for &(shape, name) in SHAPES {
                        for &size in &[48.0, 88.0] {
                            ui.vertical(|ui| {
                                favourites_art(ui, Some(size), shape);
                                label(ui, format!("{name} {size:.0}"));
                            });
                        }
                    }
                });
                section(ui, "no_art", |ui| {
                    for &(shape, name) in SHAPES {
                        for &size in &[48.0, 88.0] {
                            ui.vertical(|ui| {
                                no_art(ui, Some(size), shape);
                                label(ui, format!("{name} {size:.0}"));
                            });
                        }
                    }
                });
                section(ui, "cover with no size fills the width", |ui| {
                    ui.horizontal(|ui| {
                        ui.set_width(240.0);
                        cover(ui, art, None, CoverShape::BySize);
                    });
                });
            });
        });
    }
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(12.0);
    text(ui, TextStyle::TitleMedium, title);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| add(ui));
    ui.add_space(8.0);
}

fn label(ui: &mut egui::Ui, value: String) {
    text(ui, TextStyle::BodySmall, value);
}

/// Four flat gradients, generated so the example needs no asset file.
fn art_images() -> Vec<ColorImage> {
    let side = 128;
    let pairs: [(u8, u8, u8); 4] = [
        (204, 88, 62),
        (72, 132, 180),
        (122, 92, 168),
        (182, 158, 72),
    ];
    pairs
        .into_iter()
        .map(|(r, g, b)| {
            let mut pixels = Vec::with_capacity(side * side);
            for y in 0..side {
                for x in 0..side {
                    let t = (x + y) as f32 / (2 * side) as f32;
                    let mix = |channel: u8| (f32::from(channel) * (0.55 + 0.45 * t)) as u8;
                    pixels.push(Color32::from_rgb(mix(r), mix(g), mix(b)));
                }
            }
            ColorImage::new([side, side], pixels)
        })
        .collect()
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit covers",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1120.0, 820.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            let textures = art_images()
                .into_iter()
                .enumerate()
                .map(|(index, image)| {
                    cc.egui_ctx.load_texture(
                        format!("cover gradient {index}"),
                        image,
                        TextureOptions::LINEAR,
                    )
                })
                .collect();
            Ok(Box::new(Covers {
                dark: false,
                art: 0,
                textures,
            }))
        }),
    )
}
