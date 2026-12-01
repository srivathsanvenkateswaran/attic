//! Play controls, the player bar and the transition indicators, drawn headlessly in a small window.
//!
//! Run with `cargo run -p attic-kit --example components_play_controls`. D toggles light and dark.

use std::time::Instant;

use attic_kit::color::Scheme;
use attic_kit::components::play_controls::{
    PlayLabels, PlaySize, PlayerBar, PlayerBarLabels, PlayerBarResponse, SeekBar, SeekSpec,
    TransitionMode, TransitionText, TransportLabels, crossfade_length_body, crossfade_length_label,
    format_duration, loading_indicator, now_playing_wave, play_button, play_button_with_labels,
    player_bar, seek_bar, seek_times, skip_button, story_progress, transition_body,
    transition_label, wavy_linear_progress,
};
use attic_kit::components::surfaces::linear_progress;
use attic_kit::{
    CornerRadii, LayerShape, Symbol, TextStyle, focus_ring_if_focused, from_art, install, scheme,
    secondary_text, set_app_scheme, state_layer, text, text_job, update_focus_mode,
};
use egui::{Align, ColorImage, Sense, TextureId, TextureOptions, Ui};

struct Demo {
    dark: bool,
    playing: bool,
    liked: bool,
    muted: bool,
    volume: f32,
    position_ms: i64,
    mode: TransitionMode,
    texture: Option<TextureId>,
    seed: Option<egui::Color32>,
    last: Instant,
    last_action: String,
}

const DURATION_MS: i64 = 213_000;

fn cover_image() -> (ColorImage, egui::Color32) {
    let width = 96;
    let height = 96;
    let mut rgba = Vec::with_capacity(width * height * 4);
    let mut colors = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let r = (40 + x * 2) as u8;
            let g = (30 + y) as u8;
            let b = (120 - x / 2) as u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
            colors.push(egui::Color32::from_rgb(r, g, b));
        }
    }
    let seed =
        attic_kit::cover_seed(&rgba, width, height).unwrap_or(egui::Color32::from_rgb(124, 49, 29));
    (ColorImage::new([width, height], colors), seed)
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Attic play controls",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([1120.0, 900.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            install(&cc.egui_ctx);
            set_app_scheme(&cc.egui_ctx, &Scheme::app(false));
            let (image, seed) = cover_image();
            let texture = cc
                .egui_ctx
                .load_texture("demo cover", image, TextureOptions::LINEAR);
            Ok(Box::new(Demo {
                dark: false,
                playing: true,
                liked: false,
                muted: false,
                volume: 0.64,
                position_ms: 42_000,
                mode: TransitionMode::Smart,
                texture: Some(texture.id()),
                seed: Some(seed),
                last: Instant::now(),
                last_action: "nothing yet".to_owned(),
            }))
        }),
    )
}

impl eframe::App for Demo {
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let now = Instant::now();
        let elapsed = now.duration_since(self.last).as_millis() as i64;
        self.last = now;
        if self.playing {
            self.position_ms = (self.position_ms + elapsed) % DURATION_MS;
        }
        if ctx.input(|input| input.key_pressed(egui::Key::D)) {
            self.dark = !self.dark;
            set_app_scheme(&ctx, &Scheme::app(self.dark));
        }
        update_focus_mode(&ctx);
        ctx.request_repaint_after(std::time::Duration::from_millis(30));

        let seed = self
            .seed
            .unwrap_or_else(|| egui::Color32::from_rgb(124, 49, 29));
        let progress = self.position_ms as f32 / DURATION_MS as f32;
        egui::CentralPanel::default().show(root, |ui| {
            ui.add_space(8.0);
            text(ui, TextStyle::TitleLarge, "Play controls");
            ui.add_space(8.0);
            secondary_text(ui, TextStyle::BodySmall, "D toggles light and dark");

            ui.add_space(12.0);
            text(ui, TextStyle::TitleMedium, "Play buttons");
            ui.horizontal(|ui| {
                let labels = PlayLabels {
                    play: "Play",
                    pause: "Pause",
                };
                let small = play_button_with_labels(
                    ui,
                    self.playing,
                    PlaySize::Small,
                    false,
                    Some(progress),
                    true,
                    &labels,
                );
                if small.clicked() {
                    self.playing = !self.playing;
                }
                let bar = play_button(ui, false, PlaySize::Bar, false, None, true);
                if bar.clicked() {
                    self.last_action = "bar play pressed".to_owned();
                }
                let large = play_button(ui, true, PlaySize::Large, true, None, true);
                if large.clicked() {
                    self.last_action = "large play pressed".to_owned();
                }
                let extra = play_button(ui, self.playing, PlaySize::ExtraLarge, false, None, true);
                if extra.clicked() {
                    self.playing = !self.playing;
                }
                let disabled = play_button(ui, false, PlaySize::Bar, false, None, false);
                secondary_text(
                    ui,
                    TextStyle::BodySmall,
                    format!("disabled: {:?}", disabled.rect),
                );
            });

            ui.add_space(12.0);
            text(ui, TextStyle::TitleMedium, "Skip buttons and transport");
            ui.horizontal(|ui| {
                if skip_button(ui, Symbol::SkipPrevious, "Previous").clicked() {
                    self.last_action = "previous".to_owned();
                }
                if skip_button(ui, Symbol::SkipNext, "Next").clicked() {
                    self.last_action = "next".to_owned();
                }
            });
            let transport = attic_kit::components::play_controls::transport(
                ui,
                self.playing,
                &TransportLabels {
                    previous: "Previous",
                    next: "Next",
                    play: "Play",
                    pause: "Pause",
                },
            );
            if transport.play_pause {
                self.playing = !self.playing;
            }
            if transport.previous {
                self.last_action = "previous".to_owned();
            }
            if transport.next {
                self.last_action = "next".to_owned();
            }

            ui.add_space(12.0);
            text(ui, TextStyle::TitleMedium, "Seek bar, times and progress");
            let seek = seek_bar(
                ui,
                SeekBar {
                    progress,
                    playing: self.playing,
                    duration_ms: DURATION_MS,
                    mark: self.mark(),
                    label: "Seek in Paper Lanterns",
                },
            );
            if let Some(position) = seek.seek {
                self.position_ms = (position * DURATION_MS as f32) as i64;
                self.last_action = format!("seek to {}", format_duration(self.position_ms));
            }
            seek_times(
                ui,
                &format_duration(self.position_ms),
                &format_duration(DURATION_MS),
            );
            ui.add_space(8.0);
            linear_progress(ui, progress);
            ui.add_space(8.0);
            let spec = SeekSpec {
                duration_ms: DURATION_MS,
                label: "Seek in Paper Lanterns",
            };
            if let Some(seek) = wavy_linear_progress(ui, progress, self.playing, Some(spec))
                && let Some(position) = seek.seek
            {
                self.position_ms = (position * DURATION_MS as f32) as i64;
            }
            ui.add_space(8.0);
            story_progress(ui, 0.4, &[0.55, 0.8], true);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                now_playing_wave(ui, self.playing, None);
                loading_indicator(ui, false, 48.0);
                loading_indicator(ui, true, 48.0);
            });

            ui.add_space(12.0);
            text(ui, TextStyle::TitleMedium, "Transition indicators");
            let words = self.transition_words();
            ui.horizontal(|ui| {
                for mode in [
                    TransitionMode::Off,
                    TransitionMode::Crossfade,
                    TransitionMode::Smart,
                ] {
                    if mode_button(ui, transition_label(mode, &words), self.mode == mode) {
                        self.mode = mode;
                    }
                }
            });
            text(
                ui,
                TextStyle::BodyMedium,
                transition_label(self.mode, &words),
            );
            secondary_text(ui, TextStyle::BodySmall, transition_body(self.mode, &words));
            secondary_text(
                ui,
                TextStyle::BodySmall,
                crossfade_length_label(6, "{n} seconds"),
            );
            if let Some(body) = crossfade_length_body(self.mode, &words) {
                secondary_text(ui, TextStyle::BodySmall, body);
            }

            ui.add_space(12.0);
            text(ui, TextStyle::TitleMedium, "Player bar on the cover scheme");
            let response: PlayerBarResponse = from_art(ui, seed, |ui| {
                player_bar(ui, 1050.0, self.track(), &self.player_labels())
            });
            self.apply_bar(response);

            ui.add_space(8.0);
            secondary_text(ui, TextStyle::BodySmall, &self.last_action);
        });
    }
}

impl Demo {
    fn mark(&self) -> Option<f32> {
        if self.mode == TransitionMode::Smart {
            Some(0.78)
        } else {
            None
        }
    }

    fn transition_words(&self) -> TransitionText<'static> {
        TransitionText {
            off: "Off",
            crossfade: "Crossfade",
            smart: "Smart",
            off_body: "The next song starts when this one ends.",
            crossfade_body: "Fades each song into the next over the crossfade length.",
            smart_body: "Starts the next song as this one winds down, skips silence and lines up the beats.",
            album_body: "Songs from one album played in order still run straight into each other.",
            length_smart_body: "Smart uses this for songs that aren't analysed yet.",
        }
    }

    fn track(&self) -> PlayerBar<'_> {
        PlayerBar {
            art: self.texture,
            title: "Paper Lanterns",
            artist: "The Long Way Round and the Short Way Home",
            playing: self.playing,
            position_ms: self.position_ms,
            duration_ms: DURATION_MS,
            liked: self.liked,
            volume: self.volume,
            muted: self.muted,
        }
    }

    fn player_labels(&self) -> PlayerBarLabels<'static> {
        PlayerBarLabels {
            previous: "Previous",
            next: "Next",
            play: "Play",
            pause: "Pause",
            open: "Open Now Playing",
            favourite_add: "Add to favourites",
            favourite_remove: "Remove from favourites",
            queue: "Open queue",
            lyrics: "Open lyrics",
            seek: "Seek in {title}",
            volume: "Volume",
            volume_muted: "Volume, muted",
            volume_percent: "Volume, {percent}%",
            mute: "Mute",
            unmute: "Unmute",
        }
    }

    fn apply_bar(&mut self, response: PlayerBarResponse) {
        if response.play_pause {
            self.playing = !self.playing;
        }
        if response.previous {
            self.position_ms = 0;
        }
        if response.next {
            self.position_ms = DURATION_MS - 1;
        }
        if response.like {
            self.liked = !self.liked;
        }
        if response.toggle_mute {
            self.muted = !self.muted;
        }
        if let Some(position) = response.seek {
            self.position_ms = (position * DURATION_MS as f32) as i64;
        }
        if let Some(volume) = response.volume {
            self.volume = volume;
            self.muted = false;
        }
        if response.open {
            self.last_action = "open Now Playing".to_owned();
        }
        if response.queue {
            self.last_action = "open queue".to_owned();
        }
        if response.lyrics {
            self.last_action = "open lyrics".to_owned();
        }
    }
}

fn mode_button(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let response = ui.allocate_response(egui::vec2(110.0, 40.0), Sense::click());
    let colors = scheme(ui);
    let corners = CornerRadii::same(20.0);
    state_layer(
        ui,
        &response,
        LayerShape::Rect(response.rect, corners),
        if selected {
            colors.on_primary
        } else {
            colors.on_surface_variant
        },
    );
    focus_ring_if_focused(ui, &response, response.rect, corners, false);
    let job = text_job(
        TextStyle::LabelLarge,
        label,
        if selected {
            colors.primary
        } else {
            colors.on_surface_variant
        },
        110.0,
        1,
        Align::Center,
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        response.rect.center() - galley.rect.size() * 0.5,
        galley,
        colors.on_surface,
    );
    response.clicked()
}
