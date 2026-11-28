//! the Menu-bar mini player popover (desktop/DESIGN.md, Screens).
//!
//! The pop-over reads one `MiniPlayer` model and asks `Covers` for art and a seed colour. Every
//! colour comes from the app scheme or, while a song with art is queued, from that cover's scheme.
//! It returns what was clicked; the shell raises the window, opens the route or changes playback.

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, CornerRadii, CoverShape, IconButtonOpts,
    IconButtonVariant, LayerShape, PlayLabels, PlaySize, Symbol, TextStyle, button, cover,
    from_art, heart_button, icon_button, linear_progress, mark, scheme, secondary_text, space,
    state_layer, text_colored, text_width, tooltip,
};
use egui::{Id, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::model::shell::{MiniAlbum, MiniPlayer};
use crate::screens::Covers;

const PANEL_WIDTH: f32 = 320.0;
const PANEL_HEIGHT: f32 = 273.0;
const EMPTY_PANEL_HEIGHT: f32 = 208.0;
const PAD: f32 = 16.0;
const ALBUM_COUNT: usize = 5;

/// The pop-over is a fixed 320 × 273. A harness can hand `show` a smaller rect, so the right edge
/// comes from the design width and a shorter rect loses the height from the two lower gaps.
fn inner_right(panel: Rect) -> f32 {
    panel.min.x + PANEL_WIDTH - PAD
}

fn shortfall(panel: Rect) -> f32 {
    (PANEL_HEIGHT - panel.height()).max(0.0)
}

fn album_side() -> f32 {
    (PANEL_WIDTH - 2.0 * PAD - (ALBUM_COUNT - 1) as f32 * space::CHIP_GAP) / ALBUM_COUNT as f32
}

fn open_y(panel: Rect, with_albums: bool) -> f32 {
    if with_albums {
        PANEL_HEIGHT - PAD - 40.0 - shortfall(panel)
    } else {
        EMPTY_PANEL_HEIGHT - PAD - 40.0
    }
}

fn album_y(panel: Rect) -> f32 {
    PANEL_HEIGHT - PAD - 40.0 - 12.0 - album_side() - shortfall(panel) * 0.5
}

/// What a person did in the mini player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MiniPlayerIntent {
    /// Toggle play and pause.
    PlayPause,
    /// Play the next song.
    Next,
    /// Play the previous song, or restart the current one.
    Previous,
    /// The heart was pressed; the bool is the like state to apply.
    Like(bool),
    /// Open the main window on Now Playing.
    NowPlaying,
    /// Open the main window on this album.
    OpenAlbum(String),
    /// Bring the main window forward as it was.
    OpenAttic,
}

/// Draws the pop-over into its small viewport. `ui` is expected to be `320 × 273`, or `320 × 208`
/// when the library has no albums.
pub fn show(ui: &mut Ui, model: &MiniPlayer, covers: &dyn Covers) -> Vec<MiniPlayerIntent> {
    let mut intents = Vec::new();
    let seed = model.cover.as_ref().and_then(|key| covers.seed(key));
    let panel = ui.max_rect();
    let mut draw = |ui: &mut Ui| {
        let colors = scheme(ui);
        ui.painter().rect_filled(
            panel,
            CornerRadii::same(attic_kit::shapes::EXTRA_LARGE).to_egui(),
            colors.surface_container_high,
        );
        header(ui, panel, model, covers, &mut intents);
        controls(ui, panel, model, &mut intents);
        progress(ui, panel, model);
        if !model.albums.is_empty() {
            albums(ui, panel, model, covers, &mut intents);
        }
        open_button(ui, panel, model, &mut intents);
    };
    match seed {
        Some(seed) => from_art(ui, seed, draw),
        None => draw(ui),
    }
    intents
}

/// The cover and the two title lines. Both parts open Now Playing, but they do not overlap the
/// controls below them.
fn header(
    ui: &mut Ui,
    panel: Rect,
    model: &MiniPlayer,
    covers: &dyn Covers,
    intents: &mut Vec<MiniPlayerIntent>,
) {
    let colors = scheme(ui);
    let top = panel.min;
    let art_rect = Rect::from_min_size(top + vec2(PAD, PAD), Vec2::splat(96.0));
    let art = model
        .cover
        .as_ref()
        .and_then(|key| covers.texture(key, 96.0));
    at(ui, art_rect, |ui| cover_slot(ui, art, 44.0, 20));
    if art_rect_clicked(ui, art_rect, ui.scope_id().with("mini_art")) {
        intents.push(MiniPlayerIntent::NowPlaying);
    }

    let titles = Rect::from_min_max(
        top + vec2(PAD + 112.0, PAD),
        pos2(inner_right(panel), top.y + PAD + 44.0),
    );
    at(ui, titles, |ui| {
        ui.scope_builder(
            UiBuilder::new().max_rect(Rect::from_min_max(
                titles.min,
                pos2(titles.max.x, titles.min.y + 22.0),
            )),
            |ui| {
                text_colored(
                    ui,
                    TextStyle::SheetHeaderTitle,
                    &model.title,
                    colors.on_surface,
                )
            },
        );
        ui.scope_builder(
            UiBuilder::new().max_rect(Rect::from_min_max(
                pos2(titles.min.x, titles.min.y + 24.0),
                titles.max,
            )),
            |ui| secondary_text(ui, TextStyle::BodyMedium, &model.artist),
        );
    });
    let response = ui.interact(titles, ui.scope_id().with("mini_titles"), Sense::click());
    state_layer(
        ui,
        &response,
        LayerShape::Rect(titles, CornerRadii::same(attic_kit::shapes::SMALL)),
        colors.on_surface,
    );
    tooltip(&response, &model.title, None);
    if response.clicked() {
        intents.push(MiniPlayerIntent::NowPlaying);
    }
}

fn art_rect_clicked(ui: &mut Ui, rect: Rect, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    let colors = scheme(ui);
    state_layer(
        ui,
        &response,
        LayerShape::Rect(rect, CornerRadii::same(attic_kit::shapes::LARGE_INCREASED)),
        colors.on_surface,
    );
    response.clicked()
}

/// The widget's transport: two tonal circles, the play control and the heart.
fn controls(ui: &mut Ui, panel: Rect, model: &MiniPlayer, intents: &mut Vec<MiniPlayerIntent>) {
    let top = panel.min;
    let right = inner_right(panel);
    let queued = model.current_key.is_some();
    // The transport starts at the title's x. The heart ends at the right inset; the 4 point gap
    // between them is the one DESIGN.md draws for a 320 point pop-over.
    let previous_x = PAD + 112.0;
    at(
        ui,
        Rect::from_min_size(top + vec2(previous_x, 68.0), Vec2::splat(40.0)),
        |ui| {
            let previous = icon_button(
                ui,
                Symbol::SkipPrevious,
                strings::WIDGET_PREVIOUS,
                IconButtonOpts {
                    variant: IconButtonVariant::Tonal,
                    filled: true,
                    icon_size: 20.0,
                    enabled: queued,
                    ..IconButtonOpts::default()
                },
            );
            if previous.clicked() {
                intents.push(MiniPlayerIntent::Previous);
            }
        },
    );
    at(
        ui,
        Rect::from_min_size(top + vec2(previous_x + 40.0, 62.0), Vec2::splat(52.0)),
        |ui| {
            let play = attic_kit::play_button_with_labels(
                ui,
                model.playing,
                PlaySize::Small,
                false,
                None,
                queued,
                &PlayLabels {
                    play: strings::PLAY,
                    pause: strings::PAUSE,
                },
            );
            if queued && play.clicked() {
                intents.push(MiniPlayerIntent::PlayPause);
            }
        },
    );
    at(
        ui,
        Rect::from_min_size(top + vec2(previous_x + 92.0, 68.0), Vec2::splat(40.0)),
        |ui| {
            let next = icon_button(
                ui,
                Symbol::SkipNext,
                strings::WIDGET_NEXT,
                IconButtonOpts {
                    variant: IconButtonVariant::Tonal,
                    filled: true,
                    icon_size: 20.0,
                    enabled: queued,
                    ..IconButtonOpts::default()
                },
            );
            if next.clicked() {
                intents.push(MiniPlayerIntent::Next);
            }
        },
    );
    if model.can_like {
        at(
            ui,
            Rect::from_min_max(pos2(right - 40.0, top.y + 68.0), pos2(right, top.y + 108.0)),
            |ui| {
                let heart = heart_button(ui, model.liked, true);
                if heart.clicked() {
                    intents.push(MiniPlayerIntent::Like(!model.liked));
                }
            },
        );
    }
}

/// The elapsed time, a read-only progress line and the length.
fn progress(ui: &mut Ui, panel: Rect, model: &MiniPlayer) {
    let colors = scheme(ui);
    let top = panel.min;
    let right = inner_right(panel);
    let y = 124.0;
    let elapsed_width = text_width(ui, TextStyle::Figures, &model.elapsed);
    let length_width = text_width(ui, TextStyle::Figures, &model.length);
    let gap = space::CHIP_GAP;
    let line_width = (right - (top.x + PAD) - elapsed_width - length_width - 2.0 * gap).max(0.0);
    let elapsed = Rect::from_min_size(top + vec2(PAD, y), vec2(elapsed_width, 16.0));
    let line = Rect::from_min_size(
        top + vec2(PAD + elapsed_width + gap, y),
        vec2(line_width, 16.0),
    );
    let length = Rect::from_min_size(
        pos2(right - length_width, top.y + y),
        vec2(length_width, 16.0),
    );
    at(ui, elapsed, |ui| {
        text_colored(
            ui,
            TextStyle::Figures,
            &model.elapsed,
            colors.on_surface_variant,
        );
    });
    at(ui, line, |ui| {
        linear_progress(ui, fraction(&model.elapsed, &model.length));
    });
    at(ui, length, |ui| {
        text_colored(
            ui,
            TextStyle::Figures,
            &model.length,
            colors.on_surface_variant,
        );
    });
}

/// The fraction from the model's `m:ss` strings. The model carries no millisecond fields.
fn fraction(elapsed: &str, length: &str) -> f32 {
    match (seconds(elapsed), seconds(length)) {
        (Some(played), Some(total)) if total > 0.0 => (played / total).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

fn seconds(text: &str) -> Option<f32> {
    let mut parts = text.split(':');
    let minutes: f32 = parts.next()?.parse().ok()?;
    let seconds: f32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(minutes * 60.0 + seconds)
}

/// Five square album shortcuts, or empty placeholders.
fn albums(
    ui: &mut Ui,
    panel: Rect,
    model: &MiniPlayer,
    covers: &dyn Covers,
    intents: &mut Vec<MiniPlayerIntent>,
) {
    let top = panel.min;
    let side = album_side();
    let y = album_y(panel);
    for index in 0..ALBUM_COUNT {
        let x = PAD + index as f32 * (side + space::CHIP_GAP);
        let rect = Rect::from_min_size(top + vec2(x, y), Vec2::splat(side));
        at(ui, rect, |ui| {
            album_slot(ui, model.albums.get(index), index, covers, intents);
        });
    }
}

fn album_slot(
    ui: &mut Ui,
    album: Option<&MiniAlbum>,
    index: usize,
    covers: &dyn Covers,
    intents: &mut Vec<MiniPlayerIntent>,
) {
    let rect = ui.available_rect_before_wrap();
    let colors = scheme(ui);
    match album {
        Some(album) => {
            let art = covers.texture(&album.cover, rect.width());
            cover_slot(ui, art, 24.0, 12);
            let response = ui.interact(
                rect,
                ui.scope_id().with("mini_album").with(index),
                Sense::click(),
            );
            state_layer(
                ui,
                &response,
                LayerShape::Rect(rect, CornerRadii::same(attic_kit::shapes::MEDIUM)),
                colors.on_surface,
            );
            tooltip(&response, &album.name, None);
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, album.accessible_name)
            });
            if response.clicked() {
                intents.push(MiniPlayerIntent::OpenAlbum(album.key.clone()));
            }
        }
        None => {
            ui.painter().rect_filled(
                rect,
                CornerRadii::same(attic_kit::shapes::MEDIUM).to_egui(),
                colors.secondary_container,
            );
            at(ui, rect, |ui| {
                centred_mark(ui, 24.0, colors.on_secondary_container)
            });
        }
    }
}

fn open_button(ui: &mut Ui, panel: Rect, model: &MiniPlayer, intents: &mut Vec<MiniPlayerIntent>) {
    let top = panel.min;
    let y = open_y(panel, !model.albums.is_empty());
    let rect = Rect::from_min_size(top + vec2(PAD, y), vec2(PANEL_WIDTH - 2.0 * PAD, 40.0));
    at(ui, rect, |ui| {
        let open = button(
            ui,
            model.open_label,
            ButtonOpts {
                variant: ButtonVariant::Tonal,
                size: ButtonSize::Small,
                fill_width: true,
                ..ButtonOpts::default()
            },
        );
        if open.clicked() {
            intents.push(MiniPlayerIntent::OpenAttic);
        }
    });
}

/// A cover, or the square with the Attic mark when the song or album has no art.
fn cover_slot(ui: &mut Ui, art: Option<egui::TextureId>, mark_size: f32, radius: u8) {
    let rect = ui.available_rect_before_wrap();
    match art {
        Some(art) => {
            cover(ui, Some(art), None, CoverShape::Rounded(radius));
        }
        None => {
            let colors = scheme(ui);
            ui.painter().rect_filled(
                rect,
                CornerRadii::same(radius as f32).to_egui(),
                colors.secondary_container,
            );
            at(ui, rect, |ui| {
                centred_mark(ui, mark_size, colors.on_secondary_container)
            });
        }
    }
}

fn centred_mark(ui: &mut Ui, size: f32, tint: egui::Color32) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(ui.max_rect())
            .layout(egui::Layout::centered_and_justified(
                egui::Direction::TopDown,
            )),
        |ui| mark(ui, size, tint),
    );
}

/// A child with an exact rect, so every part keeps the pop-over's absolute layout.
fn at(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use attic_core::models::Library;
    use attic_kit::Scheme;
    use egui::{Event, PointerButton, Pos2, RawInput};

    use super::*;
    use crate::model::shell::{MiniAlbum, build_mini_player};
    use crate::screens::NoCovers;
    use crate::screens::shots::shoot;
    use crate::services::home::Feed;
    use crate::services::player::{PlayerState, RepeatMode};
    use crate::services::user_data::UserDataSnapshot;

    fn run(ctx: &egui::Context, input: RawInput, draw: impl FnMut(&mut Ui)) {
        let mut output = ctx.run_ui(input, draw);
        output.textures_delta.clear();
    }

    fn frame(mut draw: impl FnMut(&mut Ui)) {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        run(
            &ctx,
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(PANEL_WIDTH, PANEL_HEIGHT),
                )),
                ..RawInput::default()
            },
            |ui| {
                let fill = scheme(ui).surface_container_high;
                ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
                draw(ui);
            },
        );
    }

    fn click(at: Pos2, model: &MiniPlayer) -> Vec<MiniPlayerIntent> {
        let ctx = egui::Context::default();
        attic_kit::install(&ctx);
        attic_kit::set_app_scheme(&ctx, &Scheme::app(false));
        let input = |events: Vec<Event>| RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(PANEL_WIDTH, PANEL_HEIGHT),
            )),
            events,
            ..RawInput::default()
        };
        run(&ctx, input(vec![Event::PointerMoved(at)]), |ui| {
            let _ = show(ui, model, &NoCovers);
        });
        run(
            &ctx,
            input(vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ]),
            |ui| {
                let _ = show(ui, model, &NoCovers);
            },
        );
        let mut intents = Vec::new();
        run(
            &ctx,
            input(vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }]),
            |ui| intents = show(ui, model, &NoCovers),
        );
        intents
    }

    fn player() -> PlayerState {
        PlayerState {
            keys: vec!["Music/Hindi/Song.mp3".to_owned()],
            current_index: Some(0),
            current_key: Some("Music/Hindi/Song.mp3".to_owned()),
            next_key: None,
            playing: true,
            position_ms: 65_400,
            duration_ms: 180_000,
            repeat: RepeatMode::Off,
            ..PlayerState::default()
        }
    }

    fn mini() -> MiniPlayer {
        let albums = (0..5)
            .map(|index| MiniAlbum {
                key: format!("album-{index}"),
                name: format!("Album {index}"),
                cover: crate::services::library::CoverKey::Album(format!("album-{index}")),
                accessible_name: strings::WIDGET_ALBUM,
            })
            .collect();
        MiniPlayer {
            title: "Paper Lanterns".to_owned(),
            artist: "Mira Okafor".to_owned(),
            cover: None,
            current_key: Some("Music/Hindi/Song.mp3".to_owned()),
            playing: true,
            liked: false,
            can_like: true,
            elapsed: "1:05".to_owned(),
            length: "3:00".to_owned(),
            albums,
            open_label: strings::DESKTOP_MINI_OPEN,
        }
    }

    fn empty_mini() -> MiniPlayer {
        let library = Library::default();
        build_mini_player(
            &PlayerState::default(),
            &library,
            &UserDataSnapshot::default(),
            &Feed::default(),
        )
    }

    #[test]
    fn every_transport_and_navigation_intent_is_reported() {
        let model = mini();
        frame(|ui| {
            let intents = show(ui, &model, &NoCovers);
            assert!(intents.is_empty());
        });
        assert_eq!(
            vec![MiniPlayerIntent::PlayPause],
            click(pos2(194.0, 88.0), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::Previous],
            click(pos2(144.0, 88.0), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::Next],
            click(pos2(240.0, 88.0), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::Like(true)],
            click(pos2(284.0, 88.0), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::OpenAlbum("album-0".to_owned())],
            click(pos2(41.6, 179.6), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::OpenAttic],
            click(pos2(160.0, 237.0), &model)
        );
        assert_eq!(
            vec![MiniPlayerIntent::NowPlaying],
            click(pos2(64.0, 64.0), &model)
        );
    }

    #[test]
    fn nothing_queued_disables_the_transport_but_keeps_the_shortcuts() {
        let model = empty_mini();
        frame(|ui| {
            let intents = show(ui, &model, &NoCovers);
            assert!(intents.is_empty());
        });
        assert!(click(pos2(194.0, 88.0), &model).is_empty());
        assert_eq!(
            vec![MiniPlayerIntent::OpenAttic],
            click(pos2(160.0, 172.0), &model)
        );
    }

    #[test]
    fn the_progress_fraction_comes_from_the_time_strings() {
        assert!((fraction("1:30", "3:00") - 0.5).abs() < f32::EPSILON);
        assert_eq!(0.0, fraction("1:05", "0:00"));
        assert_eq!(0.0, fraction("bad", "3:00"));
    }

    #[test]
    fn screenshots_of_the_popover() {
        let model = mini();
        for (name, dark) in [("mini-player", false), ("mini-player", true)] {
            match shoot(name, PANEL_WIDTH, PANEL_HEIGHT, dark, |ui| {
                let _ = show(ui, &model, &NoCovers);
            }) {
                Ok(path) => assert!(path.exists()),
                Err(message) => eprintln!("no GPU for screenshots here: {message}"),
            }
        }
        let empty = empty_mini();
        match shoot(
            "mini-player-empty",
            PANEL_WIDTH,
            PANEL_HEIGHT,
            false,
            |ui| {
                let _ = show(ui, &empty, &NoCovers);
            },
        ) {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }
}
