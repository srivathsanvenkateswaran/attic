//! A gallery for the kit's foundations: type, symbols, state layers, tooltips, the scrollbar,
//! anchored surfaces and the motion tokens. Component tasks add their own section functions here.
//!
//! Run with `cargo run -p attic-kit --example gallery`. F2 toggles light and dark.

use attic_kit::color::Scheme;
use attic_kit::foundation::menu::{MenuItem, PopoverResponse, open_popover, popover};
use attic_kit::foundation::motion;
use attic_kit::foundation::tooltip::tooltip;
use attic_kit::{
    CornerRadii, LayerShape, MenuAnchor, ScrollOpts, TextStyle, close_menu, command_shortcut,
    context_menu, focus_ring_if_focused, install, layout_box, mark, open_context_menu, open_menu,
    scheme, scroll_area, secondary_text, set_app_scheme, state_layer, symbol_job, text,
    text_max_lines, update_focus_mode, wordmark,
};
use egui::{Align, Id, Pos2, Rect, Sense, Vec2};

struct Gallery {
    dark: bool,
    filled: bool,
    motion_target: f32,
    menu_at: Pos2,
    popover_anchor: Rect,
    picked: String,
    frame: usize,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            dark: false,
            filled: false,
            motion_target: 1.0,
            menu_at: Pos2::ZERO,
            popover_anchor: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.0)),
            picked: "nothing yet".to_owned(),
            frame: 0,
        }
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic kit gallery",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_always_on_top(),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            Ok(Box::new(Gallery::default()))
        }),
    )
}

impl eframe::App for Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ui.input(|input| input.key_pressed(egui::Key::F2)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);
        self.frame += 1;

        egui::CentralPanel::default().show(ui, |ui| {
            scroll_area(ui, Id::NULL.with("gallery"), ScrollOpts::default(), |ui| {
                section_type(ui);
                section_components(ui);
                section_symbols(ui, self);
                section_state(ui);
                section_tooltip(ui);
                section_scroll(ui);
                section_context_menu(ui, self);
                section_popover(ui, self);
                section_motion(ui, self);
            });
        });

        let menu_id = Id::NULL.with("gallery_context_menu");
        context_menu(ui, menu_id, self.menu_at, |menu| {
            let items = ["Play next", "Add to playlist", "Remove"];
            for (index, label) in items.into_iter().enumerate() {
                if menu.item(MenuItem {
                    symbol: None,
                    label,
                    danger: index == 2,
                    checked: None,
                    shortcut: None,
                    enabled: true,
                }) {
                    self.picked = label.to_owned();
                }
            }
        });
        let popover_id = Id::NULL.with("gallery_popover");
        let _: PopoverResponse = popover(ui, popover_id, self.popover_anchor, |ui| {
            text(ui, TextStyle::BodyMedium, "Volume");
            ui.add(egui::Slider::new(&mut self.motion_target, 0.0..=1.0));
        });
    }
}

fn heading(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    text(ui, TextStyle::TitleLarge, title);
    ui.add_space(8.0);
    ui.separator();
}

fn section_type(ui: &mut egui::Ui) {
    heading(ui, "Type scale");
    for style in TextStyle::ALL {
        ui.horizontal(|ui| {
            let label = style.name();
            text(ui, style, format!("{label} — Attic 1234"));
            ui.add_space(8.0);
            secondary_text(
                ui,
                TextStyle::BodySmall,
                format!("{:.0} pt", style.type_style().size),
            );
        });
    }
}

fn section_components(ui: &mut egui::Ui) {
    heading(ui, "Components through the crate root");
    ui.horizontal(|ui| {
        attic_kit::button(ui, "Button", attic_kit::ButtonOpts::default());
        attic_kit::icon_button(ui, attic_kit::Symbol::Search, "Search", Default::default());
    });
    ui.horizontal(|ui| {
        attic_kit::cover(ui, None, Some(40.0), attic_kit::CoverShape::BySize);
        attic_kit::artist_cover(ui, None, Some(40.0));
        attic_kit::mosaic(ui, &[], Some(40.0), attic_kit::CoverShape::BySize);
    });
    let mut query = String::new();
    attic_kit::search_field(
        ui,
        &mut query,
        "Search your music",
        attic_kit::SearchLead::Glyph,
    );
    let mut checked = false;
    let mut volume = 0.5;
    ui.horizontal(|ui| {
        attic_kit::switch_value(ui, &mut checked, attic_kit::SwitchOpts::new());
        attic_kit::slider(ui, &mut volume, 0.0..=1.0, attic_kit::SliderOpts::default());
    });
    ui.horizontal(|ui| {
        attic_kit::group_cell(ui, 0, 1, attic_kit::CellOpts::default(), |ui| {
            attic_kit::song_row(
                ui,
                "A song",
                "An artist",
                attic_kit::RowLead::None,
                attic_kit::SongRowOpts::default(),
                |_| {},
            );
        });
    });
    ui.horizontal(|ui| {
        attic_kit::filter_chip(ui, "Albums", false, attic_kit::ChipOpts::default());
        attic_kit::play_button(ui, false, attic_kit::PlaySize::Bar, false, None, true);
        attic_kit::linear_progress(ui, 0.4);
    });
    let mut value = String::new();
    attic_kit::dialog_text_field(ui, &mut value, "Name", attic_kit::FieldOpts::default());
    attic_kit::tile(
        ui,
        "A tile",
        None,
        attic_kit::TileOpts::default(),
        |ui, width| {
            let _ = attic_kit::no_art(ui, Some(width), attic_kit::CoverShape::BySize);
        },
    );
}

fn section_symbols(ui: &mut egui::Ui, gallery: &mut Gallery) {
    heading(ui, "Symbols and the mark");
    if ui.button(format!("Filled: {}", gallery.filled)).clicked() {
        gallery.filled = !gallery.filled;
    }
    egui::Grid::new("gallery_symbols")
        .num_columns(8)
        .spacing([8.0, 8.0])
        .show(ui, |ui| {
            for symbol in attic_kit::Symbol::ALL {
                ui.vertical_centered(|ui| {
                    let job = symbol_job(symbol, 24.0, gallery.filled, scheme(ui).on_surface);
                    ui.add(egui::Label::new(job).selectable(false));
                    secondary_text(ui, TextStyle::LabelSmall, symbol.ligature());
                });
            }
        });
    ui.horizontal(|ui| {
        mark(ui, 32.0, scheme(ui).primary);
        wordmark(ui, "Attic", TextStyle::RootTitle, 32.0);
    });
}

fn section_state(ui: &mut egui::Ui) {
    heading(ui, "State layers and focus");
    ui.horizontal(|ui| {
        for (label, visual, radii) in [
            ("pill", Vec2::new(64.0, 40.0), CornerRadii::same(20.0)),
            ("tile", Vec2::splat(48.0), CornerRadii::same(12.0)),
        ] {
            let boxed = layout_box(ui, visual, false);
            let content = scheme(ui).on_surface;
            state_layer(
                ui,
                &boxed.response,
                LayerShape::Rect(boxed.visual, radii),
                content,
            );
            focus_ring_if_focused(ui, &boxed.response, boxed.visual, radii, false);
            text(ui, TextStyle::BodySmall, label);
            tooltip(&boxed.response, label, None);
        }
    });
    let response = ui.allocate_response(Vec2::new(80.0, 40.0), Sense::click());
    let stroke = egui::Stroke::new(1.0, scheme(ui).outline_variant);
    ui.painter().rect_stroke(
        response.rect,
        egui::CornerRadius::same(8),
        stroke,
        egui::StrokeKind::Middle,
    );
    text(ui, TextStyle::BodySmall, "Outline");
}

fn section_tooltip(ui: &mut egui::Ui) {
    heading(ui, "Tooltips");
    let response = ui.button("Hover me for a tooltip");
    let shortcut = command_shortcut("F");
    tooltip(&response, "A tooltip after 600 ms", Some(&shortcut));
    let truncated = ui.allocate_response(Vec2::new(120.0, 24.0), Sense::hover());
    text_max_lines(
        ui,
        TextStyle::BodyMedium,
        "A very long title that will not fit",
        scheme(ui).on_surface,
        1,
    );
    tooltip(&truncated, "The full, untruncated title", None);
}

fn section_scroll(ui: &mut egui::Ui) {
    heading(ui, "Overlay scrollbar");
    ui.allocate_ui_with_layout(
        Vec2::new(320.0, 160.0),
        egui::Layout::top_down(Align::LEFT),
        |ui| {
            scroll_area(
                ui,
                Id::NULL.with("gallery_scroll"),
                ScrollOpts::default(),
                |ui| {
                    for index in 0..30 {
                        text(ui, TextStyle::BodyMedium, format!("Scrollable row {index}"));
                    }
                },
            );
        },
    );
}

fn section_context_menu(ui: &mut egui::Ui, gallery: &mut Gallery) {
    heading(ui, "Menus");
    let response = ui.button("Open menu under this button");
    if response.clicked() {
        open_menu(
            ui.ctx(),
            Id::NULL.with("gallery_context_menu"),
            MenuAnchor::Under(response.rect, Align::Min),
        );
        gallery.menu_at = Pos2::new(response.rect.min.x, response.rect.max.y);
    }
    let right = ui.button("Right click me");
    if response.clicked() {
        close_menu(ui.ctx());
    }
    if right.secondary_clicked()
        && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
    {
        gallery.menu_at = pointer;
        open_context_menu(ui.ctx(), Id::NULL.with("gallery_context_menu"), pointer);
    }
    secondary_text(
        ui,
        TextStyle::BodySmall,
        format!("Picked: {}", gallery.picked),
    );
}

fn section_popover(ui: &mut egui::Ui, gallery: &mut Gallery) {
    heading(ui, "Pop-over");
    let response = ui.button("Volume");
    if response.clicked() {
        open_popover(ui.ctx(), Id::NULL.with("gallery_popover"), response.rect);
        gallery.popover_anchor = response.rect;
    }
}

fn section_motion(ui: &mut egui::Ui, gallery: &mut Gallery) {
    heading(ui, "Motion tokens");
    if ui.button("Toggle spring target").clicked() {
        gallery.motion_target = if gallery.motion_target > 0.5 {
            0.0
        } else {
            1.0
        };
    }
    let fast = motion::spring(
        ui.ctx(),
        Id::NULL.with("gallery_fast"),
        gallery.motion_target,
        motion::FAST_SPATIAL,
    );
    let effects = motion::spring(
        ui.ctx(),
        Id::NULL.with("gallery_effects"),
        gallery.motion_target,
        motion::FAST_EFFECTS,
    );
    let slow = motion::spring(
        ui.ctx(),
        Id::NULL.with("gallery_slow"),
        gallery.motion_target,
        motion::SLOW_SPATIAL,
    );
    ui.horizontal(|ui| {
        for (name, value) in [
            ("fastSpatial", fast),
            ("fastEffects", effects),
            ("slowSpatial", slow),
        ] {
            ui.vertical(|ui| {
                let size = 8.0 + value.clamp(0.0, 1.2) * 32.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 48.0), Sense::hover());
                let box_rect = Rect::from_center_size(rect.center(), Vec2::splat(size));
                ui.painter().rect_filled(box_rect, 8.0, scheme(ui).primary);
                secondary_text(ui, TextStyle::LabelSmall, name);
            });
        }
    });
    secondary_text(
        ui,
        TextStyle::BodySmall,
        "F2 switches the app scheme; the cover scheme moves on slowEffects.",
    );
}
