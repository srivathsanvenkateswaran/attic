//! Lyrics overlay and Now Playing's Lyrics panel (desktop/DESIGN.md › Screens › Lyrics).
//!
//! The body follows the model: timed lines with the line being sung at the anchor, plain paragraphs,
//! or the download action. `LyricsViewState` holds the scroller's position and the three-second
//! pause after a person scrolls by hand; it holds no playback state.

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonVariant, CornerRadii, CoverShape, EmptyPicture, IconButtonOpts, LayerShape,
    SeekBar, Symbol, TextStyle, TransportLabels, button, cover, empty_state, icon_button,
    measure_text, scheme, seek_bar, seek_times, selectable_text, set_spring, shortcut, spring,
    state_layer, text_colored, text_max_lines, transport,
};
use egui::{
    Align, Color32, CornerRadius, Id, Layout, Mesh, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::{
    model::lyrics::{LyricLineState, LyricLineView, LyricsBody, LyricsModel, LyricsTrack},
    screens::Covers,
};

/// Where the body is drawn: the full-window overlay or Now Playing's end half.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LyricsLayout {
    /// The full-window overlay, with the title strip and a top bar.
    #[default]
    FullWindow,
    /// Now Playing's end half; the shell owns the switch row above it.
    SidePane,
}

/// A wrapped line is measured and drawn with this limit; eight rows cover any lyric line here.
const MAX_LINES: usize = 8;

/// Visual state the shell owns for this screen.
#[derive(Clone, Debug, Default)]
pub struct LyricsViewState {
    /// Full-window overlay or Now Playing's end half.
    pub layout: LyricsLayout,
    offset: f32,
    requested: f32,
    target: f32,
    active: i32,
    track: Option<String>,
    manual_until: f64,
    line_tops: Vec<f32>,
    viewport: f32,
}

/// What a person did in the lyrics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LyricsIntent {
    /// Seek to this many milliseconds into the song.
    Seek(i64),
    /// Read the song's own files, then look up the words.
    Download,
    /// Play or pause the song.
    PlayPause,
    /// Skip to the next song.
    Next,
    /// Go back to the previous song.
    Previous,
    /// Close the overlay.
    Close,
    /// Open the full-window overlay from Now Playing's panel.
    OpenFullWindow,
}

/// Draw the lyrics. Never calls a service.
pub fn show(
    ui: &mut Ui,
    model: &LyricsModel,
    covers: &dyn Covers,
    state: &mut LyricsViewState,
) -> Vec<LyricsIntent> {
    let mut intents = Vec::new();
    let colors = scheme(ui);
    let scroll_id = ui.scope_id().with("lyrics_scroll");
    let frame = ui.available_rect_before_wrap();
    let beside = state.layout == LyricsLayout::FullWindow && frame.width() > frame.height();

    let area = if beside {
        let card = Rect::from_min_max(
            pos2(
                attic_kit::space::PAGE_MARGIN,
                attic_kit::space::title_strip() + 8.0,
            ),
            pos2(attic_kit::space::PAGE_MARGIN + 328.0, frame.max.y - 8.0),
        );
        if let Some(track) = &model.track {
            start_card(ui, covers, card, track, &mut intents);
        }
        Rect::from_min_max(pos2(card.max.x + 8.0, card.min.y), frame.max)
    } else {
        if state.layout == LyricsLayout::FullWindow {
            ui.add_space(attic_kit::space::title_strip());
            top_bar(ui, &mut intents);
        } else {
            side_controls(ui, &mut intents);
        }
        ui.available_rect_before_wrap()
    };
    if area.width() <= 0.0 || area.height() <= 0.0 {
        return intents;
    }
    let column_width = if beside {
        area.width().min(688.0)
    } else {
        (area.width() - 48.0).clamp(1.0, 640.0)
    };
    let column_left = area.min.x + (area.width() - column_width) * 0.5;
    let text_left = column_left + 24.0;
    let text_width = (column_width - 48.0).min(if beside { 640.0 } else { f32::MAX });
    let text_width = text_width.max(1.0);
    let body_rect =
        Rect::from_min_size(pos2(text_left, area.min.y), vec2(text_width, area.height()));

    match &model.body {
        LyricsBody::Synced { lines, active } => {
            let active_index = active_line(lines, *active);
            prepare_scroll(ui, scroll_id, state, model, active_index);
            let mut seek = None;
            let mut body_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            body_ui.spacing_mut().item_spacing = Vec2::ZERO;
            scroll_lines(
                &mut body_ui,
                scroll_id,
                state,
                lines,
                active_index,
                text_width,
                &mut seek,
            );
            ui.advance_cursor_after_rect(Rect::from_min_size(
                area.min,
                vec2(area.width(), area.height()),
            ));
            if let Some(ms) = seek {
                state.manual_until = 0.0;
                let line_top = index_of_time(lines, ms)
                    .and_then(|index| state.line_tops.get(index))
                    .copied()
                    .unwrap_or(0.0);
                state.target = (line_top - state.viewport / 3.0).max(0.0);
                set_spring(ui.ctx(), scroll_id, state.target);
                state.offset = state.target;
                state.requested = state.offset;
                intents.push(LyricsIntent::Seek(ms));
            }
            fade_edges(ui, area, colors.surface);
        }
        LyricsBody::Plain { paragraphs } => {
            let mut body_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            body_ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt(scroll_id.with("plain"))
                .scroll_bar_visibility(
                    egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden,
                )
                .auto_shrink([false, false])
                .show(&mut body_ui, |ui| {
                    ui.add_space(22.0);
                    for paragraph in paragraphs {
                        selectable_text(
                            ui,
                            TextStyle::LyricLine,
                            paragraph.clone(),
                            colors.on_surface,
                            MAX_LINES,
                        );
                        ui.add_space(28.0);
                    }
                    ui.add_space(24.0);
                });
            ui.advance_cursor_after_rect(Rect::from_min_size(
                area.min,
                vec2(area.width(), area.height()),
            ));
            fade_edges(ui, area, colors.surface);
        }
        LyricsBody::Loading => {
            attic_kit::loading_state(ui, scroll_id.with("loading"));
        }
        LyricsBody::Instrumental => {
            no_lyrics(
                ui,
                body_rect,
                strings::LYRICS_INSTRUMENTAL,
                None,
                model,
                &mut intents,
            );
        }
        LyricsBody::None { note } => {
            no_lyrics(ui, body_rect, note, None, model, &mut intents);
        }
        LyricsBody::Error(message) => {
            no_lyrics(
                ui,
                body_rect,
                strings::LYRICS_TITLE,
                Some(message),
                model,
                &mut intents,
            );
        }
    }
    intents
}

/// Full-window bar: close at the start, the screen's title beside it.
fn top_bar(ui: &mut Ui, intents: &mut Vec<LyricsIntent>) {
    let colors = scheme(ui);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        let description = format!("{} {}", strings::LYRICS_CLOSE_CD, shortcut("Escape"));
        if icon_button(
            ui,
            Symbol::KeyboardArrowDown,
            &description,
            IconButtonOpts::default(),
        )
        .clicked()
        {
            intents.push(LyricsIntent::Close);
        }
        ui.add_space(6.0);
        text_colored(
            ui,
            TextStyle::CompactTitle,
            strings::LYRICS_TITLE,
            colors.on_surface,
        );
    });
    ui.add_space(8.0);
}

/// The 360 start pane's card: close, cover, title, seek bar and transport.
fn start_card(
    ui: &mut Ui,
    covers: &dyn Covers,
    card: Rect,
    track: &LyricsTrack,
    intents: &mut Vec<LyricsIntent>,
) {
    let colors = scheme(ui);
    ui.painter().rect_filled(
        card,
        CornerRadius::same(attic_kit::shapes::EXTRA_LARGE as u8),
        colors.surface_container,
    );
    let inner = Rect::from_min_max(card.min + vec2(16.0, 16.0), card.max - vec2(16.0, 16.0));
    let mut card_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    card_ui.spacing_mut().item_spacing = Vec2::ZERO;

    let close_rect = Rect::from_min_size(inner.min, vec2(48.0, 48.0));
    let mut close_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(close_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    let description = format!("{} {}", strings::LYRICS_CLOSE_CD, shortcut("Escape"));
    if icon_button(
        &mut close_ui,
        Symbol::KeyboardArrowDown,
        &description,
        IconButtonOpts::default(),
    )
    .clicked()
    {
        intents.push(LyricsIntent::Close);
    }
    card_ui.advance_cursor_after_rect(close_rect);
    card_ui.add_space(4.0);

    // The title strip, the card's padding and everything below the cover add up to 359 points.
    let side = (card.height() - 359.0)
        .clamp(96.0, 296.0)
        .min(inner.width());
    card_ui.add_space(((inner.width() - side) * 0.5).max(0.0));
    let art = covers.texture(&track.cover, side);
    let cover_top = card_ui.cursor().min.y;
    cover(&mut card_ui, art, Some(side), CoverShape::BySize);
    // The kit's no-art glyph places a label inside the cover; put() leaves the cursor at the
    // glyph's bottom. The card's next part starts at the cover's bottom.
    card_ui.advance_cursor_after_rect(Rect::from_min_size(
        pos2(inner.min.x, cover_top),
        vec2(inner.width(), side),
    ));
    card_ui.add_space(16.0);
    text_max_lines(
        &mut card_ui,
        TextStyle::TitleLargeEmphasized,
        track.title.clone(),
        colors.on_surface,
        1,
    );
    text_max_lines(
        &mut card_ui,
        TextStyle::BodyLarge,
        track.artist.clone(),
        colors.on_surface_variant,
        1,
    );
    card_ui.add_space(8.0);

    let progress = if track.duration_ms > 0 {
        track.position_ms as f32 / track.duration_ms as f32
    } else {
        0.0
    };
    let label = strings::fmt(strings::NOW_PLAYING_SEEK_CD, &[&track.title]);
    let seek = seek_bar(
        &mut card_ui,
        SeekBar {
            progress,
            playing: track.playing,
            duration_ms: track.duration_ms,
            mark: None,
            label: &label,
        },
    );
    if let Some(fraction) = seek.seek {
        let ms = (fraction * track.duration_ms.max(0) as f32).round() as i64;
        intents.push(LyricsIntent::Seek(ms));
    }
    seek_times(&mut card_ui, &track.elapsed, &track.total);
    card_ui.add_space(16.0);

    let labels = TransportLabels {
        previous: strings::PREVIOUS,
        next: strings::NEXT,
        play: strings::PLAY,
        pause: strings::PAUSE,
    };
    let pressed = transport(&mut card_ui, track.playing, &labels);
    if pressed.previous {
        intents.push(LyricsIntent::Previous);
    }
    if pressed.play_pause {
        intents.push(LyricsIntent::PlayPause);
    }
    if pressed.next {
        intents.push(LyricsIntent::Next);
    }
    ui.advance_cursor_after_rect(card);
}

/// Now Playing's panel has no bar; the full-window button sits at its end.
fn side_controls(ui: &mut Ui, intents: &mut Vec<LyricsIntent>) {
    let full = ui.available_rect_before_wrap();
    let row = Rect::from_min_size(full.min, vec2(full.width(), 48.0));
    let mut controls = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(Layout::right_to_left(Align::Center)),
    );
    controls.spacing_mut().item_spacing = Vec2::ZERO;
    if icon_button(
        &mut controls,
        Symbol::OpenInFull,
        strings::LYRICS_OPEN_FULL_SCREEN_CD,
        IconButtonOpts::default(),
    )
    .clicked()
    {
        intents.push(LyricsIntent::OpenFullWindow);
    }
    ui.advance_cursor_after_rect(row);
}

fn active_line(lines: &[LyricLineView], reported: i32) -> Option<usize> {
    usize::try_from(reported)
        .ok()
        .filter(|index| index < &lines.len())
}

fn index_of_time(lines: &[LyricLineView], time_ms: i64) -> Option<usize> {
    lines.iter().position(|line| line.time_ms == time_ms)
}

/// Decide where the active line should sit before this frame's scroll.
fn prepare_scroll(
    ui: &Ui,
    id: Id,
    state: &mut LyricsViewState,
    model: &LyricsModel,
    active: Option<usize>,
) {
    let now = ui.input(|input| input.time);
    let changed_track = state.track.as_deref() != model.track_key.as_deref();
    if changed_track {
        state.track = model.track_key.clone();
        state.offset = 0.0;
        state.requested = 0.0;
        state.target = 0.0;
        state.active = -1;
        state.line_tops.clear();
        state.manual_until = 0.0;
        set_spring(ui.ctx(), id, 0.0);
    }
    if active.is_some_and(|index| index as i32 != state.active) {
        let index = active.expect("checked above");
        state.active = index as i32;
        let top = state.line_tops.get(index).copied().unwrap_or(0.0);
        let target = (top - state.viewport / 3.0).max(0.0);
        state.target = target;
        let off_screen = top < state.offset || top > state.offset + state.viewport;
        if now >= state.manual_until {
            if off_screen || changed_track {
                set_spring(ui.ctx(), id, target);
                state.offset = target;
            }
            state.requested = state.offset;
        }
    }
}

/// The synced lines in a scroller, with the kit's bar and our own auto-scroll.
fn scroll_lines(
    ui: &mut Ui,
    id: Id,
    state: &mut LyricsViewState,
    lines: &[LyricLineView],
    active: Option<usize>,
    width: f32,
    seek: &mut Option<i64>,
) {
    let content_height = lines
        .iter()
        .enumerate()
        .map(|(index, line)| line_height(ui, line, Some(index) == active, width))
        .sum::<f32>()
        + 22.0
        + state.viewport * 0.5;
    let output = egui::ScrollArea::vertical()
        .id_salt(id)
        .vertical_scroll_offset(state.offset)
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_height(content_height.max(1.0));
            ui.add_space(22.0);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let content_top = ui.max_rect().top();
            while state.line_tops.len() < lines.len() {
                state.line_tops.push(0.0);
            }
            for (index, line) in lines.iter().enumerate() {
                state.line_tops[index] = ui.cursor().min.y - content_top;
                if synced_line(ui, line, Some(index) == active, width).clicked() {
                    *seek = Some(line.time_ms);
                }
            }
            // Half a viewport below the last line so it can reach the anchor.
            ui.add_space((state.viewport * 0.5).max(0.0));
        });
    let offset = output.state.clamped_offset().y.max(0.0);
    let now = ui.input(|input| input.time);
    if (offset - state.requested).abs() > 1.0 {
        state.manual_until = now + 3.0;
        set_spring(ui.ctx(), id, offset);
        state.offset = offset;
    } else if now >= state.manual_until && state.target != state.offset {
        state.offset = spring(ui.ctx(), id, state.target, attic_kit::DEFAULT_SPATIAL);
    } else {
        state.offset = offset;
    }
    state.requested = offset;
    state.viewport = output.inner_rect.height();
}

fn line_height(ui: &Ui, line: &LyricLineView, current: bool, width: f32) -> f32 {
    let style = if current {
        TextStyle::LyricCurrent
    } else {
        TextStyle::LyricLine
    };
    measure_text(ui, style, &line.display, width, MAX_LINES).y + if current { 20.0 } else { 14.0 }
}

/// One clickable timed line: the kit's lyric text over a state layer on the line's rect.
fn synced_line(ui: &mut Ui, line: &LyricLineView, current: bool, width: f32) -> egui::Response {
    let colors = scheme(ui);
    let height = line_height(ui, line, current, width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let grown = Rect::from_min_max(
        pos2(rect.min.x - 8.0, rect.min.y),
        pos2(rect.max.x + 8.0, rect.max.y),
    );
    let corners = CornerRadii::same(8.0);
    state_layer(
        ui,
        &response,
        LayerShape::Rect(grown, corners),
        colors.on_surface,
    );
    attic_kit::focus_ring_if_focused(ui, &response, grown, corners, false);

    let (style, color) = match (current, line.state) {
        (true, _) => (TextStyle::LyricCurrent, colors.primary),
        (false, LyricLineState::Sung) => (TextStyle::LyricLine, colors.outline),
        (false, _) => (TextStyle::LyricLine, colors.on_surface_variant),
    };
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    if current {
        child.add_space(4.0);
    }
    text_max_lines(&mut child, style, line.display.clone(), color, MAX_LINES);
    response
}

/// The empty states: words missing, instrumental, or a failed lookup.
fn no_lyrics(
    ui: &mut Ui,
    rect: Rect,
    note: &str,
    body: Option<&str>,
    model: &LyricsModel,
    intents: &mut Vec<LyricsIntent>,
) {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing = Vec2::ZERO;
    child.add_space(72.0);
    empty_state(
        &mut child,
        note,
        body,
        EmptyPicture::Clover(Symbol::Lyrics),
        Some(|ui: &mut Ui| {
            if model.download.downloading {
                attic_kit::loading_indicator(ui, false, 40.0);
            } else {
                let variant = if model.download.retry {
                    ButtonVariant::Outlined
                } else {
                    ButtonVariant::Filled
                };
                let opts = ButtonOpts {
                    variant,
                    leading: Some(if model.download.retry {
                        Symbol::Refresh
                    } else {
                        Symbol::Download
                    }),
                    leading_filled: false,
                    enabled: model.download.can_download && !model.download.downloading,
                    ..ButtonOpts::default()
                };
                if button(ui, model.download.label, opts).clicked() {
                    intents.push(LyricsIntent::Download);
                }
            }
        }),
    );
    ui.advance_cursor_after_rect(Rect::from_min_size(
        rect.min,
        vec2(rect.width(), rect.height()),
    ));
}

/// Two gradient quads, as DESIGN.md's drawing notes ask for.
fn fade_edges(ui: &Ui, rect: Rect, surface: Color32) {
    let [r, g, b, _] = surface.to_srgba_unmultiplied();
    let opaque = Color32::from_rgba_unmultiplied(r, g, b, 255);
    let clear = Color32::from_rgba_unmultiplied(r, g, b, 0);
    let painter = ui.painter_at(rect);
    let edges = [
        (
            Rect::from_min_max(
                pos2(rect.min.x, rect.min.y),
                pos2(rect.max.x, rect.min.y + 24.0),
            ),
            clear,
            opaque,
        ),
        (
            Rect::from_min_max(
                pos2(rect.min.x, rect.max.y - 24.0),
                pos2(rect.max.x, rect.max.y),
            ),
            opaque,
            clear,
        ),
    ];
    for (quad, top, bottom) in edges {
        let mut mesh = Mesh::default();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: quad.min,
            uv: egui::epaint::WHITE_UV,
            color: top,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: quad.right_top(),
            uv: egui::epaint::WHITE_UV,
            color: top,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: quad.left_bottom(),
            uv: egui::epaint::WHITE_UV,
            color: bottom,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: quad.max,
            uv: egui::epaint::WHITE_UV,
            color: bottom,
        });
        mesh.indices.extend_from_slice(&[0, 1, 2, 2, 1, 3]);
        painter.add(mesh);
    }
}

#[cfg(test)]
mod tests {
    use attic_core::{lrc::LyricLine as LrcLine, strings};
    use egui_kittest::Harness;

    use super::*;
    use crate::{
        model::lyrics::{DownloadAction, LyricLineView, LyricsBody, LyricsTrack},
        screens::{NoCovers, shots::shoot},
        services::library::CoverKey,
    };

    struct Rig {
        intents: Vec<LyricsIntent>,
        view: LyricsViewState,
    }

    fn line(time_ms: i64, text: &str, state: LyricLineState) -> LyricLineView {
        LyricLineView {
            time_ms,
            text: text.to_owned(),
            display: if text.trim().is_empty() {
                strings::LYRIC_BLANK_LINE.to_owned()
            } else {
                text.to_owned()
            },
            state,
        }
    }

    fn track() -> LyricsTrack {
        LyricsTrack {
            key: "night_bus".to_owned(),
            title: "Lights Over the Water".to_owned(),
            artist: "Mira Okafal".to_owned(),
            cover: CoverKey::Track("night_bus".to_owned()),
            seed: CoverKey::Track("night_bus".to_owned()),
            position_ms: 78_000,
            duration_ms: 232_000,
            elapsed: "1:18".to_owned(),
            total: "3:52".to_owned(),
            playing: true,
        }
    }

    fn synced() -> LyricsModel {
        LyricsModel {
            track: Some(track()),
            track_key: Some("night_bus".to_owned()),
            body: LyricsBody::Synced {
                lines: vec![
                    line(
                        1_000,
                        "the stairs still creak the way you climbed them",
                        LyricLineState::Sung,
                    ),
                    line(
                        5_000,
                        "I kept the window open in the rain",
                        LyricLineState::Sung,
                    ),
                    line(
                        9_000,
                        "in case the night forgot to bring you",
                        LyricLineState::Sung,
                    ),
                    line(13_000, "", LyricLineState::Sung),
                    line(
                        17_000,
                        "paper lanterns over the water",
                        LyricLineState::Sung,
                    ),
                    line(
                        21_000,
                        "carry what we couldn't say",
                        LyricLineState::Current,
                    ),
                    line(
                        25_000,
                        "let them drift until the morning",
                        LyricLineState::Upcoming,
                    ),
                    line(
                        29_000,
                        "let them burn the long way",
                        LyricLineState::Upcoming,
                    ),
                    line(33_000, "", LyricLineState::Upcoming),
                    line(
                        37_000,
                        "I counted boats along the harbour",
                        LyricLineState::Upcoming,
                    ),
                    line(
                        41_000,
                        "named the lights that didn't move",
                        LyricLineState::Upcoming,
                    ),
                    line(
                        45_000,
                        "one for every year you've been gone",
                        LyricLineState::Upcoming,
                    ),
                    line(
                        49_000,
                        "one for the way back home to you",
                        LyricLineState::Upcoming,
                    ),
                ],
                active: 5,
            },
            active_line: 5,
            checked: true,
            downloading: false,
            has_lyrics: true,
            download: DownloadAction {
                label: strings::LYRICS_DOWNLOAD,
                can_download: true,
                retry: false,
                downloading: false,
            },
            source_label: strings::SETTINGS_LYRICS_PRIVACY,
        }
    }

    fn plain() -> LyricsModel {
        let mut model = synced();
        model.body = LyricsBody::Plain {
            paragraphs: vec![
                "A quiet verse about the harbour".to_owned(),
                "Another verse about the road".to_owned(),
            ],
        };
        model
    }

    fn empty(note: &'static str, retry: bool) -> LyricsModel {
        let mut model = synced();
        model.body = LyricsBody::None { note };
        model.has_lyrics = false;
        model.download.retry = retry;
        model
    }

    fn new_harness(
        model: &LyricsModel,
        layout: LyricsLayout,
        size: (f32, f32),
    ) -> Harness<'_, Rig> {
        let model = model.clone();
        Harness::builder()
            .with_size(vec2(size.0, size.1))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui_state(
                move |ui, rig: &mut Rig| {
                    rig.intents
                        .extend(show(ui, &model, &NoCovers, &mut rig.view));
                },
                Rig {
                    intents: Vec::new(),
                    view: LyricsViewState {
                        layout,
                        ..LyricsViewState::default()
                    },
                },
            )
    }

    fn settle(harness: &mut Harness<'_, Rig>) {
        harness.run_steps(20);
    }

    /// The click points in these tests are written for the macOS title strip. Move them with the
    /// strip so they land on the same controls when a test runs as Linux or Windows.
    fn strip_shift() -> f32 {
        attic_kit::space::title_strip() - attic_kit::space::TITLE_STRIP
    }

    #[test]
    fn draws_every_body_state_without_panicking() {
        let models = [
            synced(),
            plain(),
            empty(strings::LYRICS_NOT_FOUND, true),
            empty(strings::DESKTOP_LYRICS_NOT_DOWNLOADED, false),
            LyricsModel {
                body: LyricsBody::Instrumental,
                ..synced()
            },
            LyricsModel {
                body: LyricsBody::Loading,
                ..synced()
            },
            LyricsModel {
                body: LyricsBody::Error("lookup failed".to_owned()),
                ..synced()
            },
        ];
        for model in models {
            let mut harness = new_harness(&model, LyricsLayout::FullWindow, (1280.0, 800.0));
            settle(&mut harness);
            assert!(harness.state().intents.is_empty());
            let mut harness = new_harness(&model, LyricsLayout::SidePane, (584.0, 708.0));
            settle(&mut harness);
        }
    }

    #[test]
    fn clicking_a_line_seeks_to_its_time() {
        let model = synced();
        let mut harness = new_harness(&model, LyricsLayout::SidePane, (584.0, 708.0));
        settle(&mut harness);
        click_at(&harness, pos2(200.0, 232.0));
        settle(&mut harness);
        assert!(harness.state().intents.contains(&LyricsIntent::Seek(9_000)));
    }

    fn click_at(harness: &Harness<'_, Rig>, at: egui::Pos2) {
        harness.hover_at(at);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    #[test]
    fn the_start_card_sends_transport_and_seek_intents() {
        let model = synced();
        attic_kit::space::for_each_title_strip_for_tests(|| {
            let mut harness = new_harness(&model, LyricsLayout::FullWindow, (1280.0, 800.0));
            settle(&mut harness);
            let shift = strip_shift();
            click_at(&harness, pos2(188.0, 591.0 + shift));
            settle(&mut harness);
            assert!(harness.state().intents.contains(&LyricsIntent::PlayPause));
            click_at(&harness, pos2(298.0, 591.0 + shift));
            settle(&mut harness);
            assert!(harness.state().intents.contains(&LyricsIntent::Next));
            click_at(&harness, pos2(64.0, 591.0 + shift));
            settle(&mut harness);
            assert!(harness.state().intents.contains(&LyricsIntent::Previous));
            click_at(&harness, pos2(150.0, 498.0 + shift));
            settle(&mut harness);
            assert!(
                harness
                    .state()
                    .intents
                    .iter()
                    .any(|intent| matches!(intent, LyricsIntent::Seek(_))),
                "intents: {:?}",
                harness.state().intents
            );
        });
    }

    #[test]
    fn empty_state_downloads_and_buttons_close_and_expand() {
        let model = empty(strings::DESKTOP_LYRICS_NOT_DOWNLOADED, false);
        attic_kit::space::for_each_title_strip_for_tests(|| {
            let mut harness = new_harness(&model, LyricsLayout::FullWindow, (1280.0, 800.0));
            settle(&mut harness);
            let shift = strip_shift();
            click_at(&harness, pos2(64.0, 76.0 + shift));
            settle(&mut harness);
            assert!(
                harness.state().intents.contains(&LyricsIntent::Close),
                "intents: {:?}",
                harness.state().intents
            );
            click_at(&harness, pos2(832.0, 384.0 + shift));
            settle(&mut harness);
            assert!(
                harness.state().intents.contains(&LyricsIntent::Download),
                "intents: {:?}",
                harness.state().intents
            );

            let mut harness = new_harness(&model, LyricsLayout::SidePane, (584.0, 708.0));
            settle(&mut harness);
            click_at(&harness, pos2(560.0, 24.0));
            settle(&mut harness);
            assert!(
                harness
                    .state()
                    .intents
                    .contains(&LyricsIntent::OpenFullWindow)
            );
        });
    }

    fn shoot_lyrics(name: &str, width: f32, height: f32, dark: bool, layout: LyricsLayout) {
        let model = synced();
        let mut view = LyricsViewState {
            layout,
            ..LyricsViewState::default()
        };
        let result = shoot(name, width, height, dark, |ui| {
            attic_kit::from_art(ui, attic_kit::scheme(ui).primary, |ui| {
                show(ui, &model, &NoCovers, &mut view);
            });
        });
        match result {
            Ok(path) => eprintln!("lyrics shot: {}", path.display()),
            Err(message) => eprintln!("no GPU for lyrics screenshots here: {message}"),
        }
    }

    #[test]
    fn screenshots() {
        shoot_lyrics(
            "lyrics-overlay",
            1280.0,
            800.0,
            false,
            LyricsLayout::FullWindow,
        );
        shoot_lyrics(
            "lyrics-overlay",
            1280.0,
            800.0,
            true,
            LyricsLayout::FullWindow,
        );
        shoot_lyrics(
            "lyrics-overlay-960",
            960.0,
            640.0,
            false,
            LyricsLayout::FullWindow,
        );
        shoot_lyrics("lyrics-pane", 584.0, 800.0, false, LyricsLayout::SidePane);
    }

    #[test]
    fn model_lines_keep_their_seek_point() {
        let first = LrcLine {
            time_ms: 2_000,
            text: "an invented line".to_owned(),
        };
        assert_eq!(first.time_ms, 2_000);
        assert_eq!(index_of_time(&synced_lines(), 9_000), Some(2));
    }

    fn synced_lines() -> Vec<LyricLineView> {
        match synced().body {
            LyricsBody::Synced { lines, .. } => lines,
            _ => Vec::new(),
        }
    }
}
