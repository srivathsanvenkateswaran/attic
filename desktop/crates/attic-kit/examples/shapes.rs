//! Gallery of the kit's shapes. Run with `cargo run -p attic-kit --example shapes`.

use attic_kit::shapes::{
    BURST, CLOVER, COOKIE, CornerRadii, NOW_AMPLITUDE, NOW_STROKE, NOW_WAVELENGTH, PUFF,
    SEEK_AMPLITUDE, SEEK_WAVELENGTH, SUNNY, Wave, advance_phase, cover_outline, cover_radius,
    group_item_shape, loader_outline, lobed, on_corner, oval_shape, paint_shape, paint_texture,
    pill_outline, pill_shape, play_corner, play_outline, rounded_polygon, rounded_rect_outline,
};
use eframe::App;
use egui::{
    Color32, ColorImage, Rect, Sense, Stroke, TextureHandle, TextureOptions, Vec2,
    epaint::PathStroke, pos2, vec2,
};

struct ShapeGallery {
    cover: Option<TextureHandle>,
    playing: bool,
    progress: f32,
}

impl App for ShapeGallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        let seconds = ctx.input(|input| input.time);
        let time_ms = (seconds * 1000.0) as f32;
        let phase = advance_phase(0.0, time_ms, 1000.0);
        let ink = ui.style().visuals.text_color();
        let fill = Color32::from_rgb(83, 105, 196);
        let accent = Color32::from_rgb(196, 83, 58);
        let stroke = PathStroke::new(1.0, ink.gamma_multiply(0.5));

        if self.cover.is_none() {
            self.cover = Some(ctx.load_texture("kit cover", cover_image(), TextureOptions::LINEAR));
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Corner tokens");
            for size in [48.0, 96.0] {
                ui.horizontal_wrapped(|ui| {
                    for radius in [4.0, 8.0, 12.0, 16.0, 20.0, 28.0, 32.0, 48.0] {
                        let rect = swatch(ui, size, format!("{size:.0}: {radius:.0}dp"));
                        let outline = rounded_rect_outline(rect, CornerRadii::same(radius));
                        paint_shape(ui.painter(), &outline, fill, stroke.clone());
                    }
                    let rect = swatch(ui, size, format!("{size:.0}: full"));
                    paint_shape(ui.painter(), &pill_outline(rect), fill, stroke.clone());
                });
            }

            ui.heading("Covers follow their size");
            ui.horizontal_wrapped(|ui| {
                for size in [40.0, 48.0, 64.0, 100.0, 128.0, 180.0, 200.0] {
                    let rect = swatch(ui, size, format!("{size:.0} → {:.0}", cover_radius(size)));
                    paint_shape(ui.painter(), &cover_outline(rect), fill, stroke.clone());
                }
            });

            ui.heading("Controls and group rows");
            ui.horizontal_wrapped(|ui| {
                for height in [36.0, 40.0, 56.0, 80.0] {
                    let rect = swatch(
                        ui,
                        96.0,
                        format!("on {height:.0} → {:.0}", on_corner(height)),
                    );
                    let box_rect =
                        Rect::from_center_size(rect.center(), vec2(height * 2.0, height));
                    paint_shape(
                        ui.painter(),
                        &rounded_rect_outline(box_rect, CornerRadii::same(on_corner(height))),
                        fill,
                        stroke.clone(),
                    );
                }
                let rect = swatch(ui, 96.0, "play".to_owned());
                let box_rect = Rect::from_center_size(rect.center(), vec2(76.0, 40.0));
                paint_shape(
                    ui.painter(),
                    &play_outline(box_rect, true),
                    accent,
                    stroke.clone(),
                );
                ui.label(format!("playing corner {}", play_corner(40.0)));
            });
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(120.0, 96.0), Sense::hover());
                for index in 0..3 {
                    let row = Rect::from_min_size(
                        pos2(rect.min.x, rect.min.y + index as f32 * 32.0 + 2.0),
                        vec2(rect.width(), 30.0),
                    );
                    paint_shape(
                        ui.painter(),
                        &rounded_rect_outline(row, group_item_shape(index, 3)),
                        fill,
                        stroke.clone(),
                    );
                }
                ui.label("group: 20 outside, 4 inside, 2 apart");
            });

            ui.heading("Radial shapes");
            ui.horizontal_wrapped(|ui| {
                for (name, shape) in [
                    ("cookie", &*COOKIE),
                    ("clover", &*CLOVER),
                    ("sunny", &*SUNNY),
                    ("puff", &*PUFF),
                    ("burst", &*BURST),
                ] {
                    for size in [48.0, 96.0, 144.0] {
                        let rect = swatch(ui, size, format!("{name} {size:.0}"));
                        paint_shape(
                            ui.painter(),
                            &shape.outline(rect, 0.0),
                            fill,
                            stroke.clone(),
                        );
                    }
                }
            });

            ui.heading("Polygon and star outlines");
            ui.horizontal_wrapped(|ui| {
                for (name, shape) in [
                    ("pentagon", rounded_polygon(5, 0.35)),
                    ("8 lobed", lobed(8, 0.10)),
                    ("4 lobed", lobed(4, 0.22)),
                    ("pill", pill_shape()),
                    ("oval", oval_shape()),
                ] {
                    let rect = swatch(ui, 96.0, name);
                    paint_shape(
                        ui.painter(),
                        &shape.outline(rect, 0.0),
                        fill,
                        stroke.clone(),
                    );
                }
            });

            ui.heading("Loading indicator");
            ui.horizontal_wrapped(|ui| {
                for size in [48.0, 96.0] {
                    let rect = swatch(ui, size, format!("morph {size:.0}"));
                    paint_shape(
                        ui.painter(),
                        &loader_outline(time_ms, rect),
                        accent,
                        PathStroke::NONE,
                    );
                }
            });

            ui.heading("A cover clipped to the cookie");
            ui.horizontal_wrapped(|ui| {
                if let Some(texture) = &self.cover {
                    let rect = swatch(ui, 144.0, "clipped texture".to_owned());
                    paint_texture(
                        ui.painter(),
                        texture.id(),
                        &COOKIE.outline(rect, 0.0),
                        rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            });

            ui.heading("Wavy progress");
            ui.checkbox(&mut self.playing, "Playing");
            ui.add(egui::Slider::new(&mut self.progress, 0.0..=1.0).text("Progress"));
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width().max(120.0), 44.0), Sense::hover());
            let y = rect.center().y;
            let amplitude = if self.playing { SEEK_AMPLITUDE } else { 0.0 };
            let wave = Wave {
                start_x: rect.min.x + 2.0,
                end_x: rect.min.x + 2.0 + (rect.width() - 4.0) * self.progress,
                center_y: y,
                wavelength: SEEK_WAVELENGTH,
                amplitude,
                phase,
                stroke: 4.0,
            };
            wave.paint(ui.painter(), fill);
            if wave.end_x + 8.0 < rect.max.x - 2.0 {
                ui.painter().line_segment(
                    [pos2(wave.end_x + 8.0, y), pos2(rect.max.x - 2.0, y)],
                    Stroke::new(4.0, fill.gamma_multiply(0.35)),
                );
            }
            ui.painter().rect_filled(
                Rect::from_center_size(pos2(wave.end_x + 4.0, y), vec2(4.0, 28.0)),
                2.0,
                fill,
            );

            let (rect, _) = ui.allocate_exact_size(vec2(20.0, 10.0), Sense::hover());
            Wave {
                start_x: rect.min.x + NOW_STROKE / 2.0,
                end_x: rect.max.x - NOW_STROKE / 2.0,
                center_y: rect.center().y,
                wavelength: NOW_WAVELENGTH,
                amplitude: if self.playing { NOW_AMPLITUDE } else { 0.0 },
                phase,
                stroke: NOW_STROKE,
            }
            .paint(ui.painter(), fill);
        });
    }
}

/// Allocate a square with a label underneath and return the square.
fn swatch(ui: &mut egui::Ui, size: f32, label: impl Into<String>) -> Rect {
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        ui.label(label.into());
        rect
    })
    .inner
}

/// A small cover-like image, generated so the example needs no asset file.
fn cover_image() -> ColorImage {
    let side = 96;
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let t = x as f32 / side as f32;
            let band = (y / 12) % 2 == 0;
            let (r, g, b) = if band {
                (202.0 + 30.0 * t, 88.0 + 50.0 * t, 62.0 + 40.0 * t)
            } else {
                (239.0 - 30.0 * t, 218.0 - 40.0 * t, 178.0 - 30.0 * t)
            };
            pixels.push(Color32::from_rgb(r as u8, g as u8, b as u8));
        }
    }
    ColorImage::new([side, side], pixels)
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 820.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Attic kit shapes",
        options,
        Box::new(|_| {
            Ok(Box::new(ShapeGallery {
                cover: None,
                playing: true,
                progress: 0.45,
            }))
        }),
    )
}
