//! Now Playing (desktop/DESIGN.md, Screens): the full-window player with its queue or lyrics beside
//! it, or a scrolled column in a window taller than it is wide.

use attic_core::strings;
use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, CornerRadii, IconButtonOpts, LayerShape, LyricState,
    MenuAnchor, PlayLabels, PlaySize, SeekBar, SegOpts, TextStyle, ToggleOpts, TransportLabels,
    VolumeLabels, animate_alpha, animate_spatial, button, command_shortcut, from_art,
    heart_button_with_description, icon_button, info_card, key_value, lyric_line,
    narrowing_text_default, paint_text, play_button_with_labels, secondary_text, seek_bar,
    shortcut, state_layer, text_colored, text_max_lines, text_width, toggle_button, tooltip,
    volume_button,
};
use egui::{Align, Align2, Color32, Pos2, Rect, Sense, Ui, UiBuilder, pos2, vec2};

use crate::{
    model::{
        lyrics::LyricsBody,
        now_playing::{ContextKind, NowPlayingModel, NowPlayingPanel, TrackView},
    },
    screens::Covers,
    services::{library::CoverKey, player::RepeatMode},
};

/// What the player did. The shell turns each into an app action after the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    /// Close the overlay.
    Close,
    TogglePlayPause,
    Next,
    Previous,
    /// Seek to this position in milliseconds.
    SeekTo(i64),
    ToggleShuffle,
    /// Off, all, one, off.
    CycleRepeat,
    ToggleLike,
    /// Switch the end half to Up next, or open the queue when there is no end half.
    OpenQueue,
    /// Switch the end half to Lyrics, or open lyrics when there is no end half.
    OpenLyrics,
    /// Open the full-window lyrics overlay over this one.
    OpenLyricsFullScreen,
    OpenEqualiser,
    /// Open the track menu under this anchor.
    OpenMenu(MenuAnchor),
    /// Open this artist.
    GoToArtist(String),
    /// A new level from the volume button's wheel, 0 to 1.
    SetVolume(f32),
    ToggleMute,
    /// The next cover's slice was clicked, skipping to this queue index.
    SkipTo(usize),
}

/// Visual state the shell owns for this screen.
///
/// `volume` and `muted` are shown by the tools row: `NowPlayingModel` does not carry them yet, so
/// the shell feeds the player's values here. `held_seek` keeps a target position on screen until
/// the player reports a different one, so the handle does not jump back after a seek.
#[derive(Clone, Debug, Default)]
pub struct NowPlayingViewState {
    pub volume: f32,
    pub muted: bool,
    held_seek: Option<(i64, i64)>,
}

impl NowPlayingViewState {
    /// View state for a player at full volume.
    #[cfg(test)]
    pub fn new(volume: f32, muted: bool) -> Self {
        Self {
            volume,
            muted,
            held_seek: None,
        }
    }
}

/// Draw the overlay from `model`, returning what the user did. `side` fills the end half's panel;
/// it is never called in a window taller than it is wide.
pub fn show(
    ui: &mut egui::Ui,
    model: &NowPlayingModel,
    covers: &dyn Covers,
    view: &mut NowPlayingViewState,
    side: impl FnOnce(&mut egui::Ui),
) -> Vec<Intent> {
    let Some(track) = model.track.as_ref() else {
        return Vec::new();
    };
    let seed = covers.seed(&track.seed);
    let draw = |ui: &mut egui::Ui| {
        let whole = ui.max_rect();
        ui.painter()
            .rect_filled(whole, 0.0, attic_kit::scheme(ui).surface);
        // The overlay swallows clicks so nothing under it reacts.
        let _ = ui.interact(
            whole,
            ui.scope_id().with("now_playing_overlay"),
            Sense::click(),
        );
        if model.side_by_side {
            draw_wide(ui, model, track, covers, view, side)
        } else {
            draw_column(ui, model, track, covers, view)
        }
    };
    match seed {
        Some(seed) => from_art(ui, seed, draw),
        None => draw(ui),
    }
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

/// The two-halves layout, in points relative to the overlay's top start corner.
struct Wide {
    origin: Pos2,
    width: f32,
    height: f32,
    half: f32,
    side: f32,
    x0: f32,
    start_x: f32,
    end_x: f32,
    cover_y: f32,
    lyric: bool,
    title_y: f32,
    artist_y: f32,
    seek_y: f32,
    times_y: f32,
    transport_y: f32,
    tools_y: f32,
}

impl Wide {
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.origin + vec2(x, y), vec2(w.max(0.0), h.max(0.0)))
    }

    fn cover_slot(&self) -> Rect {
        self.rect(
            self.x0 + attic_kit::space::PLAYER_MARGIN,
            self.cover_y,
            self.side,
            self.side,
        )
    }

    fn slice_slot(&self) -> Rect {
        self.rect(
            self.x0 + attic_kit::space::PLAYER_MARGIN + self.side + 8.0,
            self.cover_y,
            72.0,
            self.side,
        )
    }
}

fn wide_geometry(model: &NowPlayingModel) -> Wide {
    let width = model.layout.width;
    let height = model.layout.height;
    let compact = model.layout.compact();
    let fixed = if compact { 313.0 } else { 393.0 };
    let room = height - attic_kit::space::title_strip() - 64.0 - fixed;
    let fitted = ((room / 8.0).floor() * 8.0)
        .min(440.0)
        .min(width * 0.5 - 128.0)
        .max(0.0);
    let side = if fitted >= 96.0 { fitted } else { 0.0 };
    let column = (side + 80.0).max(320.0) + 48.0;
    let x0 = (width * 0.5 - column) * 0.5;
    let start_x = x0 + attic_kit::space::PLAYER_MARGIN;
    let end_x = x0 + column - attic_kit::space::PLAYER_MARGIN;
    let cover_y = attic_kit::space::title_strip() + 64.0 + if compact { 0.0 } else { 4.0 };
    let cover_bottom = cover_y + side;
    let lyric = !compact && model.panel == NowPlayingPanel::UpNext && model.inline_lyric.is_some();
    let title_y = if lyric {
        cover_bottom + 26.0 + 20.0 + 10.0
    } else {
        cover_bottom + if compact { 16.0 } else { 26.0 }
    };
    let artist_y = title_y + 36.0 + 2.0;
    let seek_y = artist_y + 24.0 + if compact { 8.0 } else { 10.0 };
    let times_y = seek_y + 44.0;
    let transport_y = times_y + 15.0 + if compact { 12.0 } else { 22.0 };
    let tools_y = transport_y + 80.0 + if compact { 12.0 } else { 20.0 };
    Wide {
        origin: pos2(0.0, 0.0),
        width,
        height,
        half: width * 0.5,
        side,
        x0,
        start_x,
        end_x,
        cover_y,
        lyric,
        title_y,
        artist_y,
        seek_y,
        times_y,
        transport_y,
        tools_y,
    }
}

// ---------------------------------------------------------------------------
// The two-halves overlay
// ---------------------------------------------------------------------------

fn draw_wide(
    ui: &mut egui::Ui,
    model: &NowPlayingModel,
    track: &TrackView,
    covers: &dyn Covers,
    view: &mut NowPlayingViewState,
    side: impl FnOnce(&mut egui::Ui),
) -> Vec<Intent> {
    let mut g = wide_geometry(model);
    g.origin = ui.max_rect().min;
    let mut intents = Vec::new();

    intents.extend(header(
        ui,
        model,
        track,
        g.rect(0.0, attic_kit::space::title_strip(), g.half, 64.0),
    ));
    intents.extend(pager(ui, model, covers, &g));
    intents.extend(title_block(
        ui,
        model,
        track,
        &g,
        g.start_x,
        g.end_x - g.start_x,
        g.lyric,
    ));
    intents.extend(seek_section(
        ui,
        model,
        track,
        view,
        g.rect(g.start_x, g.seek_y, g.end_x - g.start_x, 44.0),
    ));
    in_rect(
        ui,
        g.rect(g.start_x, g.times_y, g.end_x - g.start_x, 15.0),
        |ui| {
            attic_kit::seek_times(ui, &elapsed_text(model, view), &model.length);
        },
    );
    // The transport is centred on the player column, not on the window. At 1280 x 800 the column
    // runs x 84..556, so its middle is 320, while the window's middle is 640.
    let column_mid = (g.start_x + g.end_x) * 0.5;
    intents.extend(draw_transport(
        ui,
        model,
        g.rect(column_mid - 160.0, g.transport_y, 320.0, 80.0),
    ));
    intents.extend(tools(
        ui,
        model,
        view,
        g.rect(g.start_x, g.tools_y, g.end_x - g.start_x, 56.0),
    ));

    // The end half: the switch, the optional full-screen button, then the panel.
    let switch = g.rect(
        g.half,
        attic_kit::space::title_strip(),
        g.width - 8.0 - g.half,
        64.0,
    );
    let options = [strings::PLAYER_PANEL_UP_NEXT, strings::LYRICS_TITLE];
    let selected = if model.panel == NowPlayingPanel::Lyrics {
        1
    } else {
        0
    };
    let picked = in_rect(ui, switch, |ui| {
        attic_kit::connected_button_group(
            ui,
            &options,
            selected,
            SegOpts {
                max_width: Some(320.0),
                ..SegOpts::default()
            },
        )
    });
    match picked {
        Some(0) => intents.push(Intent::OpenQueue),
        Some(1) => intents.push(Intent::OpenLyrics),
        _ => {}
    }
    if model.panel == NowPlayingPanel::Lyrics {
        let rect = g.rect(g.width - 72.0, 36.0, 48.0, 48.0);
        let response = in_rect(ui, rect, |ui| {
            icon_button(
                ui,
                attic_kit::Symbol::OpenInFull,
                strings::LYRICS_OPEN_FULL_SCREEN_CD,
                IconButtonOpts::default(),
            )
        });
        if response.clicked() {
            intents.push(Intent::OpenLyricsFullScreen);
        }
    }
    let panel = g.rect(g.half, 92.0, g.width - 8.0 - g.half, g.height - 92.0);
    in_rect(ui, panel, side);

    intents
}

/// Scope `add` to `rect`, clipping anything drawn outside it.
fn in_rect<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        add(ui)
    })
    .inner
}

fn context_symbol(kind: ContextKind) -> Option<attic_kit::Symbol> {
    match kind {
        ContextKind::Album => Some(attic_kit::Symbol::Album),
        ContextKind::Artist => Some(attic_kit::Symbol::Person),
        ContextKind::Folder => Some(attic_kit::Symbol::Folder),
        ContextKind::Playlist => Some(attic_kit::Symbol::PlaylistPlay),
        ContextKind::Favourites => Some(attic_kit::Symbol::Favorite),
        ContextKind::Radio => Some(attic_kit::Symbol::Sensors),
        ContextKind::Other => None,
    }
}

/// Close, "Playing from" over the context, the equaliser pill and the menu button.
fn header(ui: &mut Ui, model: &NowPlayingModel, track: &TrackView, rect: Rect) -> Vec<Intent> {
    let mut intents = Vec::new();
    let colors = attic_kit::scheme(ui);
    let x = rect.min.x;
    let y = rect.min.y;

    let close = in_rect(
        ui,
        Rect::from_min_size(pos2(x + 8.0, y + 8.0), vec2(48.0, 48.0)),
        |ui| {
            icon_button(
                ui,
                attic_kit::Symbol::KeyboardArrowDown,
                strings::NOW_PLAYING_CLOSE_CD,
                IconButtonOpts::default(),
            )
        },
    );
    if close.clicked() {
        intents.push(Intent::Close);
    }
    tooltip(&close, strings::NOW_PLAYING_CLOSE_CD, Some("Esc"));

    let menu_rect = Rect::from_min_size(pos2(rect.max.x - 8.0 - 48.0, y + 8.0), vec2(48.0, 48.0));
    let pill_width = model.equaliser.map_or(0.0, |eq| {
        10.0 + 18.0 + 6.0 + text_width(ui, TextStyle::LabelMedium, eq.label) + 12.0
    });
    let context_start = x + 8.0 + 48.0 + 4.0;
    let context_end = menu_rect.min.x
        - 4.0
        - if pill_width > 0.0 {
            pill_width + 4.0
        } else {
            0.0
        };

    in_rect(
        ui,
        Rect::from_min_max(pos2(context_start, y + 10.0), pos2(context_end, y + 26.0)),
        |ui| {
            secondary_text(
                ui,
                TextStyle::LabelMedium,
                strings::NOW_PLAYING_PLAYING_FROM,
            );
        },
    );
    let label_rect = Rect::from_min_max(pos2(context_start, y + 30.0), pos2(context_end, y + 50.0));
    let mut label_x = label_rect.min.x;
    if let Some(symbol) = context_symbol(model.context.kind) {
        in_rect(
            ui,
            Rect::from_min_size(pos2(label_x, label_rect.min.y + 1.0), vec2(18.0, 18.0)),
            |ui| {
                symbol_glyph(
                    ui,
                    symbol,
                    18.0,
                    model.context.kind == ContextKind::Favourites,
                );
            },
        );
        label_x += 18.0 + 6.0;
    }
    let label = in_rect(
        ui,
        Rect::from_min_max(
            pos2(label_x, label_rect.min.y),
            pos2(context_end, label_rect.max.y),
        ),
        |ui| {
            text_colored(
                ui,
                TextStyle::Context,
                model.context.label.clone(),
                colors.on_surface,
            )
        },
    );
    tooltip(&label, &model.context.label, None);

    if let Some(eq) = model.equaliser {
        let pill = Rect::from_min_size(
            pos2(menu_rect.min.x - 4.0 - pill_width, y + 16.0),
            vec2(pill_width, 32.0),
        );
        let response = ui.interact(pill, ui.scope_id().with("eq_pill"), Sense::click());
        let outline = attic_kit::shapes::rounded_rect_outline(
            pill,
            CornerRadii::same(attic_kit::shapes::pill_radius(pill)),
        );
        attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.surface_container_high);
        state_layer(
            ui,
            &response,
            LayerShape::Outline(outline),
            colors.on_surface,
        );
        in_rect(
            ui,
            Rect::from_min_max(
                pos2(pill.min.x + 10.0, pill.min.y),
                pos2(pill.max.x - 12.0, pill.max.y),
            ),
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.horizontal(|ui| {
                        symbol_glyph(ui, attic_kit::Symbol::Equalizer, 18.0, false);
                        ui.add_space(6.0);
                        secondary_text(ui, TextStyle::LabelMedium, eq.label);
                    });
                });
            },
        );
        tooltip(&response, eq.description, Some(&shortcut("Shift+E")));
        if response.clicked() {
            intents.push(Intent::OpenEqualiser);
        }
    }

    let more = in_rect(ui, menu_rect, |ui| {
        icon_button(
            ui,
            attic_kit::Symbol::MoreVert,
            &strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&track.title]),
            IconButtonOpts::default(),
        )
    });
    tooltip(
        &more,
        &strings::fmt(strings::MORE_OPTIONS_FOR_CD, &[&track.title]),
        None,
    );
    if more.clicked() {
        intents.push(Intent::OpenMenu(MenuAnchor::Under(menu_rect, Align::Max)));
    }
    intents
}

/// Draw a kit symbol centred vertically in the square the caller allocated.
fn symbol_glyph(ui: &mut Ui, symbol: attic_kit::Symbol, size: f32, filled: bool) {
    let colors = attic_kit::scheme(ui);
    let area = ui.max_rect();
    let rect = Rect::from_center_size(
        pos2(area.min.x + size * 0.5, area.center().y),
        vec2(size, size),
    );
    paint_text(
        ui,
        rect,
        attic_kit::symbol_job(symbol, size, filled, colors.primary),
        Align2::CENTER_CENTER,
        None,
    );
}

/// The cover and its next-song slice.
fn pager(ui: &mut Ui, model: &NowPlayingModel, covers: &dyn Covers, g: &Wide) -> Vec<Intent> {
    let mut intents = Vec::new();
    if g.side <= 0.0 {
        return intents;
    }
    let playing = animate_spatial(
        ui.ctx(),
        ui.scope_id().with("cover_playing"),
        if model.is_playing { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let scale = (0.86 + 0.14 * playing).min(1.0);
    let corner = attic_kit::shapes::EXTRA_EXTRA_LARGE * 0.86
        + (attic_kit::shapes::cover_radius(g.side) - attic_kit::shapes::EXTRA_EXTRA_LARGE * 0.86)
            * playing;
    let slot = g.cover_slot();
    let cover_rect = Rect::from_center_size(slot.center(), vec2(g.side * scale, g.side * scale));
    let key = model
        .track
        .as_ref()
        .map(|track| track.cover.clone())
        .unwrap_or(CoverKey::Track(String::new()));
    paint_cover(ui, covers, &key, cover_rect, corner);

    if let Some(next) = &model.next {
        let slice_slot = g.slice_slot();
        let slice = Rect::from_center_size(
            pos2(slice_slot.center().x, slot.center().y),
            vec2(72.0, g.side * scale),
        );
        let full = Rect::from_center_size(slice.center(), vec2(g.side * scale, g.side * scale));
        let slice_corner = attic_kit::shapes::LARGE_INCREASED;
        paint_slice(ui, covers, &next.cover, slice, full, slice_corner);
        let response = ui.interact(slice, ui.scope_id().with("next_slice"), Sense::click());
        let outline =
            attic_kit::shapes::rounded_rect_outline(slice, CornerRadii::same(slice_corner));
        state_layer(
            ui,
            &response,
            LayerShape::Outline(outline),
            attic_kit::scheme(ui).on_surface,
        );
        tooltip(&response, strings::NEXT, Some(&command_shortcut("→")));
        if response.clicked() {
            if let Some(index) = model.skip_to_index {
                intents.push(Intent::SkipTo(index));
            } else {
                intents.push(Intent::Next);
            }
        }
    }
    intents
}

/// A square cover, painted with the kit's ground, note and texture helpers.
fn paint_cover(ui: &mut Ui, covers: &dyn Covers, key: &CoverKey, rect: Rect, corner: f32) {
    let colors = attic_kit::scheme(ui);
    let outline = attic_kit::shapes::rounded_rect_outline(rect, CornerRadii::same(corner));
    attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.surface_container_highest);
    let note = rect.width() * 0.46;
    paint_text(
        ui,
        Rect::from_center_size(rect.center(), vec2(note, note)),
        attic_kit::symbol_job(
            attic_kit::Symbol::MusicNote,
            note,
            false,
            colors.on_surface_variant,
        ),
        Align2::CENTER_CENTER,
        None,
    );
    if let Some(texture) = covers.texture(key, rect.width()) {
        attic_kit::shapes::paint_texture(
            ui.painter(),
            texture,
            &outline,
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// The middle slice of the next cover, cut out of the square it would fill.
fn paint_slice(
    ui: &mut Ui,
    covers: &dyn Covers,
    key: &CoverKey,
    slice: Rect,
    full: Rect,
    corner: f32,
) {
    let colors = attic_kit::scheme(ui);
    let outline = attic_kit::shapes::rounded_rect_outline(slice, CornerRadii::same(corner));
    attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.surface_container_highest);
    let note = full.width() * 0.46;
    let glyph = Rect::from_center_size(full.center(), vec2(note, note));
    ui.scope_builder(UiBuilder::new().max_rect(slice), |ui| {
        ui.set_clip_rect(slice);
        paint_text(
            ui,
            glyph,
            attic_kit::symbol_job(
                attic_kit::Symbol::MusicNote,
                note,
                false,
                colors.on_surface_variant,
            ),
            Align2::CENTER_CENTER,
            None,
        );
    });
    if let Some(texture) = covers.texture(key, full.width()) {
        attic_kit::shapes::paint_texture(
            ui.painter(),
            texture,
            &outline,
            full,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// The sung line, the title and the artist link.
fn title_block(
    ui: &mut Ui,
    model: &NowPlayingModel,
    track: &TrackView,
    g: &Wide,
    x: f32,
    width: f32,
    lyric: bool,
) -> Vec<Intent> {
    let mut intents = Vec::new();
    let colors = attic_kit::scheme(ui);
    if let (true, Some(line)) = (lyric, model.inline_lyric.as_deref()) {
        let rect = g.rect(x, g.title_y - 30.0, width, 20.0);
        if !line.is_empty() {
            in_rect(ui, rect, |ui| {
                symbol_glyph(ui, attic_kit::Symbol::Lyrics, 18.0, false);
                ui.add_space(8.0);
                text_colored(ui, TextStyle::Context, line, colors.primary);
            });
        }
    }
    in_rect(ui, g.rect(x, g.title_y, width, 36.0), |ui| {
        narrowing_text_default(
            ui,
            &track.title,
            TextStyle::PlayerTitle,
            colors.on_surface,
            width,
            1,
        );
    });
    let artist_rect = Rect::from_min_size(
        pos2(g.origin.x + x, g.origin.y + g.artist_y),
        vec2(width, 24.0),
    );
    let artist = ui.interact(
        artist_rect,
        ui.scope_id().with("artist_link"),
        Sense::click(),
    );
    in_rect(ui, artist_rect, |ui| {
        text_colored(
            ui,
            TextStyle::BodyLarge,
            track.artist.clone(),
            colors.on_surface_variant,
        )
    });
    if let (true, Some(key)) = (model.menu.go_to_artist, model.artist_link.as_deref()) {
        if artist.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let underline = Rect::from_min_size(
                artist_rect.min,
                vec2(
                    text_width(ui, TextStyle::BodyLarge, &track.artist).min(width),
                    24.0,
                ),
            );
            ui.painter().line_segment(
                [
                    pos2(underline.min.x, underline.max.y - 1.0),
                    pos2(underline.max.x, underline.max.y - 1.0),
                ],
                egui::Stroke::new(1.0, colors.on_surface_variant),
            );
        }
        if artist.clicked() {
            intents.push(Intent::GoToArtist(key.to_owned()));
        }
    }
    intents
}

fn elapsed_text(model: &NowPlayingModel, view: &NowPlayingViewState) -> String {
    match view.held_seek {
        Some((from, target)) if model.position_ms == from => attic_kit::format_duration(target),
        _ => model.elapsed.clone(),
    }
}

fn shown_position(model: &NowPlayingModel, view: &NowPlayingViewState) -> i64 {
    match view.held_seek {
        Some((from, target)) if model.position_ms == from => target,
        _ => model.position_ms,
    }
}

/// The wavy seek bar, its transition dot and the two times.
fn seek_section(
    ui: &mut Ui,
    model: &NowPlayingModel,
    track: &TrackView,
    view: &mut NowPlayingViewState,
    rect: Rect,
) -> Vec<Intent> {
    let mut intents = Vec::new();
    let duration = model.duration_ms.max(1);
    let position = shown_position(model, view);
    let progress = (position as f32 / duration as f32).clamp(0.0, 1.0);
    let label = strings::fmt(strings::NOW_PLAYING_SEEK_CD, &[&track.title]);
    let response = in_rect(ui, rect, |ui| {
        seek_bar(
            ui,
            SeekBar {
                progress,
                playing: model.is_playing,
                duration_ms: duration,
                mark: model.transition.as_ref().map(|mark| mark.fraction),
                label: &label,
            },
        )
    });
    if let Some(fraction) = response.scrub {
        // The elapsed label follows a scrub through the shared view state's model position.
        let target = (fraction * duration as f32) as i64;
        view.held_seek = Some((model.position_ms, target));
    }
    if let Some(fraction) = response.seek {
        let target = (fraction * duration as f32) as i64;
        view.held_seek = Some((model.position_ms, target));
        intents.push(Intent::SeekTo(target));
    }
    intents
}

fn draw_transport(ui: &mut Ui, model: &NowPlayingModel, rect: Rect) -> Vec<Intent> {
    let labels = TransportLabels {
        previous: strings::PREVIOUS,
        next: strings::NEXT,
        play: strings::PLAY,
        pause: strings::PAUSE,
    };
    let response = in_rect(ui, rect, |ui| {
        attic_kit::transport(ui, model.is_playing, &labels)
    });
    let mut intents = Vec::new();
    if response.previous {
        intents.push(Intent::Previous);
    }
    if response.play_pause {
        intents.push(Intent::TogglePlayPause);
    }
    if response.next {
        intents.push(Intent::Next);
    }
    intents
}

/// Shuffle, repeat, like, queue and volume on one container.
fn tools(
    ui: &mut Ui,
    model: &NowPlayingModel,
    view: &mut NowPlayingViewState,
    rect: Rect,
) -> Vec<Intent> {
    let mut intents = Vec::new();
    let colors = attic_kit::scheme(ui);
    let outline = attic_kit::shapes::rounded_rect_outline(
        rect,
        CornerRadii::same(attic_kit::shapes::pill_radius(rect)),
    );
    attic_kit::shapes::paint_filled(ui.painter(), &outline, colors.surface_container);

    let inner = rect.width() - 24.0;
    let step = (inner - 48.0) / 4.0;
    let row_y = rect.center().y - 24.0;
    let rect_at = |index: usize| {
        Rect::from_min_size(
            pos2(rect.min.x + 12.0 + step * index as f32, row_y),
            vec2(48.0, 48.0),
        )
    };

    let shuffle_desc = if model.shuffle {
        strings::NOW_PLAYING_SHUFFLE_OFF_CD
    } else {
        strings::NOW_PLAYING_SHUFFLE_ON_CD
    };
    let shuffle = in_rect(ui, rect_at(0), |ui| {
        toggle_button(
            ui,
            if model.shuffle {
                attic_kit::Symbol::ShuffleOn
            } else {
                attic_kit::Symbol::Shuffle
            },
            model.shuffle,
            &format!("{} {}", shuffle_desc, shortcut("S")),
            ToggleOpts::default(),
        )
    });
    if shuffle.clicked() {
        intents.push(Intent::ToggleShuffle);
    }

    let (repeat_symbol, repeat_desc) = match model.repeat {
        RepeatMode::One => (attic_kit::Symbol::RepeatOne, strings::DESKTOP_REPEAT_ONE_CD),
        RepeatMode::All => (attic_kit::Symbol::Repeat, strings::DESKTOP_REPEAT_ALL_CD),
        RepeatMode::Off => (attic_kit::Symbol::Repeat, strings::DESKTOP_REPEAT_OFF_CD),
    };
    let repeat = in_rect(ui, rect_at(1), |ui| {
        toggle_button(
            ui,
            repeat_symbol,
            model.repeat != RepeatMode::Off,
            &format!("{} {}", repeat_desc, shortcut("R")),
            ToggleOpts::default(),
        )
    });
    if repeat.clicked() {
        intents.push(Intent::CycleRepeat);
    }

    let like_desc = strings::fmt(
        if model.liked {
            strings::FAVOURITE_REMOVE
        } else {
            strings::FAVOURITE_ADD
        },
        &[],
    );
    let like = in_rect(ui, rect_at(2), |ui| {
        heart_button_with_description(
            ui,
            model.liked,
            model.tools.like_enabled,
            &format!("{} {}", like_desc, shortcut("L")),
        )
    });
    if like.clicked() && model.tools.like_enabled {
        intents.push(Intent::ToggleLike);
    }

    let queue = in_rect(ui, rect_at(3), |ui| {
        icon_button(
            ui,
            attic_kit::Symbol::QueueMusic,
            &format!("{} {}", strings::PLAYER_PANEL_UP_NEXT, shortcut("Shift+U")),
            IconButtonOpts::default(),
        )
    });
    if queue.clicked() {
        intents.push(Intent::OpenQueue);
    }

    let volume_percent = strings::fmt(strings::DESKTOP_VOLUME_CD, &[&"{percent}"]);
    let volume_labels = VolumeLabels {
        volume: strings::DESKTOP_MENU_VOLUME_UP,
        muted: strings::DESKTOP_VOLUME_MUTED_CD,
        percent: &volume_percent,
        mute: strings::DESKTOP_MUTE,
        unmute: strings::DESKTOP_UNMUTE,
    };
    let volume = in_rect(ui, rect_at(4), |ui| {
        volume_button(ui, view.volume, view.muted, &volume_labels)
    });
    if volume.clicked {
        intents.push(Intent::ToggleMute);
    }
    if let Some(level) = volume.level {
        view.volume = level;
        view.muted = false;
        intents.push(Intent::SetVolume(level));
    }
    intents
}

// ---------------------------------------------------------------------------
// The column fallback
// ---------------------------------------------------------------------------

/// A role colour at the compact header's fade alpha.
fn faded(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// The bar that slides down once the page's title has scrolled out of view.
///
/// The kit has no compact player header, so this one is local to the screen and uses only kit
/// colours, shapes, symbols, text and play controls.
fn compact_header(
    ui: &mut Ui,
    model: &NowPlayingModel,
    track: &TrackView,
    rect: Rect,
    alpha: f32,
) -> Vec<Intent> {
    let colors = attic_kit::scheme(ui);
    let outline = attic_kit::shapes::rounded_rect_outline(
        rect,
        CornerRadii {
            nw: 0.0,
            ne: 0.0,
            sw: attic_kit::shapes::EXTRA_LARGE,
            se: attic_kit::shapes::EXTRA_LARGE,
        },
    );
    attic_kit::shapes::paint_filled(
        ui.painter(),
        &outline,
        faded(colors.surface_container_high, alpha),
    );

    let column = Rect::from_center_size(rect.center(), vec2(576.0, rect.height()));
    let row = Rect::from_min_size(
        pos2(column.min.x + 24.0, rect.min.y),
        vec2(column.width() - 34.0, rect.height()),
    );
    let play_rect =
        Rect::from_center_size(pos2(row.max.x - 26.0, rect.center().y), vec2(52.0, 52.0));
    let heart_rect = Rect::from_center_size(
        pos2(play_rect.min.x - 6.0 - 48.0, rect.center().y),
        vec2(48.0, 48.0),
    );
    let text_right = heart_rect.min.x - 6.0;

    if alpha > 0.001 {
        in_rect(
            ui,
            Rect::from_min_max(
                pos2(row.min.x, rect.min.y + 12.0),
                pos2(text_right, rect.center().y - 1.0),
            ),
            |ui| {
                text_max_lines(
                    ui,
                    TextStyle::CompactTitle,
                    track.title.clone(),
                    faded(colors.on_surface, alpha),
                    1,
                );
            },
        );
        in_rect(
            ui,
            Rect::from_min_max(
                pos2(row.min.x, rect.center().y + 1.0),
                pos2(text_right, rect.max.y - 12.0),
            ),
            |ui| {
                text_max_lines(
                    ui,
                    TextStyle::BodySmall,
                    track.artist.clone(),
                    faded(colors.on_surface_variant, alpha),
                    1,
                );
            },
        );
    }

    let labels = PlayLabels {
        play: strings::PLAY,
        pause: strings::PAUSE,
    };
    let play = in_rect(ui, play_rect, |ui| {
        play_button_with_labels(
            ui,
            model.is_playing,
            PlaySize::Small,
            false,
            Some((model.position_ms as f32 / model.duration_ms.max(1) as f32).clamp(0.0, 1.0)),
            true,
            &labels,
        )
    });
    let like_desc = attic_kit::heart_description(model.liked, Some(&shortcut("L")));
    let like = in_rect(ui, heart_rect, |ui| {
        heart_button_with_description(ui, model.liked, model.tools.like_enabled, &like_desc)
    });
    let mut intents = Vec::new();
    if play.clicked() {
        intents.push(Intent::TogglePlayPause);
    }
    if like.clicked() && model.tools.like_enabled {
        intents.push(Intent::ToggleLike);
    }
    intents
}

fn draw_column(
    ui: &mut egui::Ui,
    model: &NowPlayingModel,
    track: &TrackView,
    covers: &dyn Covers,
    view: &mut NowPlayingViewState,
) -> Vec<Intent> {
    let cover_side = (576.0_f32 - 88.0).clamp(160.0, 480.0);
    let cover_y = 64.0 + 4.0;
    let title_y = cover_y + cover_side + 26.0;
    let artist_y = title_y + 36.0 + 2.0;
    let seek_y = artist_y + 24.0 + 10.0;
    let times_y = seek_y + 44.0;
    let transport_y = times_y + 15.0 + 22.0;
    let tools_y = transport_y + 80.0 + 20.0;
    let content_height = tools_y + 56.0 + 28.0 + 620.0;

    let mut intents = Vec::new();
    let scroll = attic_kit::scroll_area(
        ui,
        ui.scope_id().with("now_playing_column"),
        Default::default(),
        |ui| {
            let area = ui.available_rect_before_wrap();
            ui.allocate_space(vec2(area.width(), content_height));
            let origin = pos2(
                area.min.x + (area.width() - 576.0).max(0.0) * 0.5,
                area.min.y,
            );
            let rect = |x: f32, y: f32, w: f32, h: f32| {
                Rect::from_min_size(origin + vec2(x, y), vec2(w.max(0.0), h.max(0.0)))
            };
            intents.extend(header(ui, model, track, rect(0.0, 0.0, 576.0, 64.0)));

            if cover_side > 0.0 {
                let colors = attic_kit::scheme(ui);
                let playing = animate_spatial(
                    ui.ctx(),
                    ui.scope_id().with("cover_playing_column"),
                    if model.is_playing { 1.0 } else { 0.0 },
                )
                .clamp(0.0, 1.0);
                let scale = (0.86 + 0.14 * playing).min(1.0);
                let slot = rect(20.0, cover_y, cover_side, cover_side);
                let cover = Rect::from_center_size(
                    slot.center(),
                    vec2(cover_side * scale, cover_side * scale),
                );
                paint_cover(
                    ui,
                    covers,
                    &track.cover,
                    cover,
                    attic_kit::shapes::cover_radius(cover_side),
                );
                if let Some(next) = &model.next {
                    let slice = rect(20.0 + cover_side + 8.0, cover_y, 40.0, cover_side);
                    let full = Rect::from_center_size(slice.center(), vec2(cover_side, cover_side));
                    paint_slice(
                        ui,
                        covers,
                        &next.cover,
                        slice,
                        full,
                        attic_kit::shapes::LARGE_INCREASED,
                    );
                    let response =
                        ui.interact(slice, ui.scope_id().with("column_slice"), Sense::click());
                    state_layer(
                        ui,
                        &response,
                        LayerShape::Rect(
                            slice,
                            CornerRadii::same(attic_kit::shapes::LARGE_INCREASED),
                        ),
                        colors.on_surface,
                    );
                    tooltip(&response, strings::NEXT, Some(&command_shortcut("→")));
                    if let (true, Some(index)) = (response.clicked(), model.skip_to_index) {
                        intents.push(Intent::SkipTo(index));
                    }
                }
            }

            intents.extend(title_block(
                ui,
                model,
                track,
                &Wide {
                    origin,
                    width: 576.0,
                    height: model.layout.height,
                    half: 288.0,
                    side: cover_side,
                    x0: 0.0,
                    start_x: 20.0,
                    end_x: 556.0,
                    cover_y,
                    lyric: model.inline_lyric.is_some(),
                    title_y,
                    artist_y,
                    seek_y,
                    times_y,
                    transport_y,
                    tools_y,
                },
                20.0,
                536.0,
                model.inline_lyric.is_some(),
            ));
            intents.extend(seek_section(
                ui,
                model,
                track,
                view,
                rect(20.0, seek_y, 536.0, 44.0),
            ));
            in_rect(ui, rect(20.0, times_y, 536.0, 15.0), |ui| {
                attic_kit::seek_times(ui, &elapsed_text(model, view), &model.length);
            });
            intents.extend(draw_transport(
                ui,
                model,
                rect(20.0, transport_y, 536.0, 80.0),
            ));
            intents.extend(tools(ui, model, view, rect(20.0, tools_y, 536.0, 56.0)));

            let card_y = tools_y + 56.0 + 28.0;
            in_rect(ui, rect(20.0, card_y, 536.0, 210.0), |ui| {
                info_card(
                    ui,
                    Some(strings::LYRICS_TITLE),
                    Some(attic_kit::Symbol::Lyrics),
                    |ui| {
                        match &model.lyrics.body {
                            LyricsBody::Synced { lines, active } => {
                                let start = usize::try_from(*active).unwrap_or(0).min(lines.len());
                                for line in lines.iter().skip(start).take(4) {
                                    lyric_line(ui, &line.display, LyricState::Plain, true, Some(2));
                                }
                            }
                            LyricsBody::Plain { paragraphs } => {
                                for paragraph in paragraphs.iter().take(2) {
                                    lyric_line(ui, paragraph, LyricState::Plain, false, Some(3));
                                }
                            }
                            LyricsBody::None { note } => {
                                secondary_text(ui, TextStyle::BodyMedium, *note);
                            }
                            LyricsBody::Instrumental => {
                                secondary_text(
                                    ui,
                                    TextStyle::BodyMedium,
                                    strings::LYRICS_INSTRUMENTAL,
                                );
                            }
                            LyricsBody::Loading | LyricsBody::Error(_) => {
                                secondary_text(
                                    ui,
                                    TextStyle::BodyMedium,
                                    strings::LYRICS_NOT_FOUND,
                                );
                            }
                        }
                        if matches!(
                            model.lyrics.body,
                            LyricsBody::Synced { .. } | LyricsBody::Plain { .. }
                        ) {
                            ui.add_space(6.0);
                            let open = button(
                                ui,
                                strings::LYRICS_OPEN,
                                ButtonOpts {
                                    variant: ButtonVariant::Tonal,
                                    size: ButtonSize::Small,
                                    trailing: Some(attic_kit::Symbol::OpenInFull),
                                    ..ButtonOpts::default()
                                },
                            );
                            if open.clicked() {
                                intents.push(Intent::OpenLyricsFullScreen);
                            }
                        }
                    },
                );
            });
            if let Some(artist) = &model.artist_card {
                let artist_y = card_y + 210.0 + 12.0;
                let response = in_rect(ui, rect(20.0, artist_y, 536.0, 150.0), |ui| {
                    let colors = attic_kit::scheme(ui);
                    let fill = colors.surface_container;
                    let ground = Rect::from_min_size(ui.max_rect().min, ui.max_rect().size());
                    let outline = attic_kit::shapes::rounded_rect_outline(
                        ground,
                        CornerRadii::same(attic_kit::shapes::EXTRA_LARGE),
                    );
                    attic_kit::shapes::paint_filled(ui.painter(), &outline, fill);
                    ui.add_space(20.0);
                    if let Some(art) = artist
                        .cover
                        .as_ref()
                        .and_then(|key| covers.texture(key, 88.0))
                    {
                        attic_kit::artist_cover(ui, Some(art), Some(88.0));
                    } else {
                        attic_kit::artist_cover(ui, None, Some(88.0));
                    }
                    ui.add_space(16.0);
                    secondary_text(
                        ui,
                        TextStyle::LabelMedium,
                        strings::NOW_PLAYING_ABOUT_ARTIST,
                    );
                    text_colored(
                        ui,
                        TextStyle::TitleLargeEmphasized,
                        artist.name.clone(),
                        colors.on_surface,
                    );
                    secondary_text(ui, TextStyle::BodyMedium, artist.song_count.clone());
                    ui.interact(ground, ui.scope_id().with("artist_card"), Sense::click())
                });
                if response.clicked() {
                    intents.push(Intent::GoToArtist(artist.key.clone()));
                }
            }
            if let Some(credits) = &model.credits {
                in_rect(ui, rect(20.0, card_y + 384.0, 536.0, 210.0), |ui| {
                    info_card(ui, Some(strings::NOW_PLAYING_CREDITS), None, |ui| {
                        key_value(ui, strings::NOW_PLAYING_PERFORMED_BY, &credits.performed_by);
                        if let Some(value) = credits.composer.as_deref() {
                            key_value(ui, strings::NOW_PLAYING_COMPOSER, value);
                        }
                        if let Some(value) = credits.album.as_deref() {
                            key_value(ui, strings::NOW_PLAYING_ALBUM, value);
                        }
                        if let Some(value) = credits.year.as_deref() {
                            key_value(ui, strings::NOW_PLAYING_YEAR, value);
                        }
                        if let Some(value) = credits.genre.as_deref() {
                            key_value(ui, strings::NOW_PLAYING_GENRE, value);
                        }
                    });
                });
            }
        },
    );
    let scrolled = scroll.offset;
    let alpha = animate_alpha(
        ui.ctx(),
        ui.scope_id().with("now_playing_compact_header"),
        scrolled > title_y - 72.0,
    );
    if alpha > 0.001 {
        let whole = ui.max_rect();
        intents.extend(compact_header(
            ui,
            model,
            track,
            Rect::from_min_size(whole.min, vec2(whole.width(), 72.0)),
            alpha,
        ));
    }
    intents
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use attic_core::sleep_timer::SleepChoice;
    use attic_kit::Scheme;
    use egui::Pos2;

    use super::*;
    use crate::{
        model::{
            lyrics::{
                DownloadAction, LyricLineState, LyricLineView, LyricsBody, LyricsModel,
                SOURCE_LABEL,
            },
            now_playing::{
                ContextInfo, Credits, NowPlayingMenu, SleepTimerState, ToolsRow,
                TransitionIndicator, WindowLayout,
            },
        },
        screens::{NoCovers, shots},
    };

    fn lyrics_model() -> LyricsModel {
        LyricsModel {
            track: None,
            track_key: Some("song-1".into()),
            body: LyricsBody::Synced {
                lines: vec![
                    LyricLineView {
                        time_ms: 8_000,
                        text: "the porch light is on".into(),
                        display: "the porch light is on".into(),
                        state: LyricLineState::Current,
                    },
                    LyricLineView {
                        time_ms: 16_000,
                        text: "the moths write on glass".into(),
                        display: "the moths write on glass".into(),
                        state: LyricLineState::Upcoming,
                    },
                ],
                active: 0,
            },
            active_line: 0,
            checked: true,
            downloading: false,
            has_lyrics: true,
            download: DownloadAction {
                label: strings::LYRICS_DOWNLOAD,
                can_download: false,
                retry: false,
                downloading: false,
            },
            source_label: SOURCE_LABEL,
        }
    }

    fn model(
        layout: WindowLayout,
        panel: NowPlayingPanel,
        playing: bool,
        external: bool,
    ) -> NowPlayingModel {
        let track = TrackView {
            key: "song-1".into(),
            title: "Paper Lanterns".into(),
            artist: "Mira Okafor".into(),
            album: Some("Lanterns".into()),
            album_key: Some("album-1".into()),
            folder: None,
            artist_keys: vec!["artist-1".into()],
            cover: CoverKey::Track("song-1".into()),
            seed: CoverKey::Track("song-1".into()),
            external,
        };
        NowPlayingModel {
            track: Some(track),
            is_playing: playing,
            position_ms: 78_000,
            duration_ms: 232_000,
            elapsed: "1:18".into(),
            length: "3:52".into(),
            context: ContextInfo {
                name: Some("Lanterns".into()),
                label: "Lanterns".into(),
                kind: ContextKind::Album,
            },
            shuffle: false,
            repeat: RepeatMode::Off,
            liked: true,
            artist_link: Some("artist-1".into()),
            artist_card: Some(crate::model::now_playing::ArtistCard {
                key: "artist-1".into(),
                name: "Mira Okafor".into(),
                cover: None,
                song_count: "12 songs in your library".into(),
            }),
            credits: Some(Credits {
                performed_by: "Mira Okafor".into(),
                composer: Some("Ada Komla".into()),
                album: Some("Lanterns".into()),
                year: Some("2026".into()),
                genre: Some("Fusion".into()),
            }),
            equaliser: None,
            transition: Some(TransitionIndicator {
                at_ms: 200_000,
                fraction: 200_000.0 / 232_000.0,
                in_progress: false,
                smart: true,
                to_key: "song-2".into(),
                to_title: "Porch Light".into(),
            }),
            sleep_timer: SleepTimerState {
                choice: SleepChoice::Off,
                label: strings::SLEEP_TIMER_OFF,
                summary: None,
                set: false,
            },
            radio_on: false,
            smart_shuffle_on: false,
            current_smart_pick: false,
            external,
            next: Some(crate::model::now_playing::NextPreview {
                key: "song-2".into(),
                title: "Porch Light".into(),
                cover: CoverKey::Track("song-2".into()),
            }),
            skip_to_index: Some(1),
            tools: ToolsRow {
                shuffle: false,
                repeat: RepeatMode::Off,
                liked: true,
                like_enabled: !external,
                queue_enabled: true,
            },
            menu: NowPlayingMenu {
                sleep_timer: true,
                equaliser: !external,
                track_items: !external,
                like: !external,
                go_to_album: true,
                go_to_artist: true,
                share: !external,
            },
            side_by_side: layout.side_by_side(),
            inline_lyric: if layout.side_by_side()
                && !layout.compact()
                && panel == NowPlayingPanel::UpNext
            {
                Some("the porch light is on".into())
            } else {
                None
            },
            layout,
            panel,
            lyrics: lyrics_model(),
        }
    }

    fn click(harness: &mut egui_kittest::Harness<'_>, at: Pos2) {
        harness.hover_at(at);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.run_steps(2);
    }

    /// The click points in these tests are written for the macOS title strip. Move them with the
    /// strip so they land on the same controls when a test runs as Linux or Windows.
    fn strip_shift() -> f32 {
        attic_kit::space::title_strip() - attic_kit::space::TITLE_STRIP
    }

    #[test]
    fn clicks_on_play_next_and_the_seek_bar_return_their_intents() {
        let m = model(
            WindowLayout::new(1280.0, 800.0),
            NowPlayingPanel::UpNext,
            true,
            false,
        );
        attic_kit::space::for_each_title_strip_for_tests(|| {
            let intents = RefCell::new(Vec::new());
            // The harness gives the root Ui a small margin. Work in its coordinates so the clicks
            // land on the same points DESIGN.md names for the real window.
            let origin = Cell::new(Pos2::ZERO);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1280.0, 800.0))
                .with_accessibility_check(false)
                .with_context_setup({
                    let scheme = Scheme::app(false);
                    move |ctx| {
                        attic_kit::theme::install(ctx);
                        attic_kit::set_app_scheme(ctx, &scheme);
                    }
                })
                .build_ui(|ui| {
                    origin.set(ui.max_rect().min);
                    let mut view = NowPlayingViewState::new(1.0, false);
                    let produced = show(ui, &m, &NoCovers, &mut view, |_| {});
                    intents.borrow_mut().extend(produced);
                });
            harness.run_steps(4);

            let g = wide_geometry(&m);
            let at = |x, y| origin.get() + vec2(x, y);
            click(&mut harness, at(320.0, g.transport_y + 40.0));
            assert!(intents.borrow().contains(&Intent::TogglePlayPause));
            intents.borrow_mut().clear();

            click(&mut harness, at(442.0, g.transport_y + 40.0));
            assert!(intents.borrow().contains(&Intent::Next));
            intents.borrow_mut().clear();

            click(&mut harness, at(300.0, g.seek_y + 22.0));
            let seeks: Vec<i64> = intents
                .borrow()
                .iter()
                .filter_map(|intent| match intent {
                    Intent::SeekTo(ms) => Some(*ms),
                    _ => None,
                })
                .collect();
            assert_eq!(
                seeks.len(),
                1,
                "one seek is expected: {:?}",
                intents.borrow()
            );
            let seek_rect = Rect::from_min_size(
                origin.get() + vec2(g.start_x, g.seek_y),
                vec2(g.end_x - g.start_x, 44.0),
            );
            let expected =
                (attic_kit::seek_fraction_from_pointer(origin.get().x + 300.0, seek_rect)
                    * 232_000.0) as i64;
            assert_eq!(seeks[0], expected);
        });
    }

    #[test]
    fn the_other_controls_return_their_intents() {
        let m = model(
            WindowLayout::new(1280.0, 800.0),
            NowPlayingPanel::UpNext,
            true,
            false,
        );
        attic_kit::space::for_each_title_strip_for_tests(|| {
            let intents = RefCell::new(Vec::new());
            let origin = Cell::new(Pos2::ZERO);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1280.0, 800.0))
                .with_accessibility_check(false)
                .with_context_setup(attic_kit::theme::install)
                .build_ui(|ui| {
                    origin.set(ui.max_rect().min);
                    let mut view = NowPlayingViewState::new(0.7, false);
                    intents
                        .borrow_mut()
                        .extend(show(ui, &m, &NoCovers, &mut view, |_| {}));
                });
            harness.run_steps(4);
            let g = wide_geometry(&m);
            let at = |x, y| origin.get() + vec2(x, y);
            let header_y = attic_kit::space::title_strip() + 32.0;
            let tools_y = g.tools_y + 28.0;

            for (x, y) in [
                (32.0, header_y),                   // close
                (120.0, tools_y),                   // shuffle
                (220.0, tools_y),                   // repeat
                (320.0, tools_y),                   // heart
                (420.0, tools_y),                   // up next
                (520.0, tools_y),                   // volume (mute)
                (896.0, header_y),                  // Lyrics in the switch
                (608.0, header_y),                  // more options
                (120.0, g.artist_y + 12.0),         // artist link
                (520.0, g.cover_slot().center().y), // the next cover's slice
            ] {
                click(&mut harness, at(x, y));
            }
            let got = intents.borrow();
            for expected in [
                Intent::Close,
                Intent::ToggleShuffle,
                Intent::CycleRepeat,
                Intent::ToggleLike,
                Intent::OpenQueue,
                Intent::ToggleMute,
                Intent::OpenLyrics,
                Intent::SkipTo(1),
                Intent::GoToArtist("artist-1".into()),
            ] {
                assert!(got.contains(&expected), "missing {expected:?} in {got:?}");
            }
            let menu = got
                .iter()
                .any(|intent| matches!(intent, Intent::OpenMenu(_)));
            assert!(menu, "the menu button should produce an anchor: {got:?}");
        });
    }

    #[test]
    fn the_compact_header_returns_play_and_like() {
        let m = model(
            WindowLayout::new(960.0, 1000.0),
            NowPlayingPanel::UpNext,
            false,
            false,
        );
        let intents = RefCell::new(Vec::new());
        let origin = Cell::new(Pos2::ZERO);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(960.0, 1000.0))
            .with_accessibility_check(false)
            .with_context_setup(attic_kit::theme::install)
            .build_ui(|ui| {
                origin.set(ui.max_rect().min);
                let rect = Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), 72.0));
                intents.borrow_mut().extend(compact_header(
                    ui,
                    &m,
                    m.track.as_ref().expect("a current song"),
                    rect,
                    1.0,
                ));
            });
        harness.run_steps(4);
        let at = |x, y| origin.get() + vec2(x, y);
        let column_left = (960.0 - 576.0) * 0.5;
        let play_mid = column_left + 576.0 - 10.0 - 26.0;
        click(&mut harness, at(play_mid, 36.0));
        click(&mut harness, at(play_mid - 26.0 - 6.0 - 48.0, 36.0));
        let got = intents.borrow();
        assert!(got.contains(&Intent::TogglePlayPause), "intents: {got:?}");
        assert!(got.contains(&Intent::ToggleLike), "intents: {got:?}");
    }

    #[test]
    fn every_layout_draws_without_panicking() {
        for (w, h, panel, playing, external) in [
            (1280.0, 800.0, NowPlayingPanel::UpNext, true, false),
            (1280.0, 800.0, NowPlayingPanel::Lyrics, false, false),
            (960.0, 640.0, NowPlayingPanel::UpNext, true, false),
            (1600.0, 1000.0, NowPlayingPanel::UpNext, true, false),
            (960.0, 1100.0, NowPlayingPanel::UpNext, false, false),
            (1280.0, 800.0, NowPlayingPanel::UpNext, true, true),
        ] {
            let m = model(WindowLayout::new(w, h), panel, playing, external);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(w, h))
                .with_accessibility_check(false)
                .with_context_setup(attic_kit::theme::install)
                .build_ui(|ui| {
                    let mut view = NowPlayingViewState::new(1.0, false);
                    let _ = show(ui, &m, &NoCovers, &mut view, |_| {});
                });
            harness.run_ok();
        }
    }

    fn queue_stand_in(ui: &mut egui::Ui) {
        attic_kit::list_label(ui, strings::QUEUE_NOW_PLAYING);
        attic_kit::song_row(
            ui,
            "Paper Lanterns",
            "Mira Okafor",
            attic_kit::RowLead::Cover(None),
            attic_kit::SongRowOpts {
                current: true,
                playing: true,
                ..Default::default()
            },
            |_| {},
        );
        attic_kit::list_label(ui, strings::PLAYER_PANEL_UP_NEXT);
        for title in ["Porch Light", "Moth Letters", "Second Bus Home"] {
            attic_kit::song_row(
                ui,
                title,
                "Mira Okafor",
                attic_kit::RowLead::Cover(None),
                attic_kit::SongRowOpts::default(),
                |_| {},
            );
        }
    }

    fn lyrics_stand_in(ui: &mut egui::Ui) {
        attic_kit::lyric_line(
            ui,
            "the porch light is on",
            LyricState::Current,
            false,
            None,
        );
        attic_kit::lyric_line(
            ui,
            "the moths write on glass",
            LyricState::Upcoming,
            false,
            None,
        );
        attic_kit::lyric_line(
            ui,
            "every bus that turns the corner",
            LyricState::Upcoming,
            false,
            None,
        );
    }

    struct ShotCase {
        w: f32,
        h: f32,
        panel: NowPlayingPanel,
        playing: bool,
        external: bool,
        name: &'static str,
        side: fn(&mut egui::Ui),
    }

    #[test]
    fn screenshots_of_the_player_states() {
        let cases = [
            ShotCase {
                w: 1280.0,
                h: 800.0,
                panel: NowPlayingPanel::UpNext,
                playing: true,
                external: false,
                name: "now-playing-queue",
                side: queue_stand_in,
            },
            ShotCase {
                w: 1280.0,
                h: 800.0,
                panel: NowPlayingPanel::Lyrics,
                playing: false,
                external: false,
                name: "now-playing-lyrics",
                side: lyrics_stand_in,
            },
            ShotCase {
                w: 960.0,
                h: 640.0,
                panel: NowPlayingPanel::UpNext,
                playing: true,
                external: false,
                name: "now-playing-960",
                side: queue_stand_in,
            },
            ShotCase {
                w: 1600.0,
                h: 1000.0,
                panel: NowPlayingPanel::UpNext,
                playing: true,
                external: false,
                name: "now-playing-1600",
                side: queue_stand_in,
            },
            ShotCase {
                w: 960.0,
                h: 1100.0,
                panel: NowPlayingPanel::UpNext,
                playing: false,
                external: false,
                name: "now-playing-column",
                side: |_| {},
            },
            ShotCase {
                w: 1280.0,
                h: 800.0,
                panel: NowPlayingPanel::UpNext,
                playing: true,
                external: true,
                name: "now-playing-external",
                side: queue_stand_in,
            },
        ];
        for case in cases {
            let m = model(
                WindowLayout::new(case.w, case.h),
                case.panel,
                case.playing,
                case.external,
            );
            for dark in [false, true] {
                let result = shots::shoot(case.name, case.w, case.h, dark, |ui| {
                    let mut view = NowPlayingViewState::new(0.7, false);
                    let _ = show(ui, &m, &NoCovers, &mut view, case.side);
                });
                match result {
                    Ok(path) => assert!(path.exists()),
                    Err(message) => eprintln!("no GPU for screenshots here: {message}"),
                }
            }
        }
    }

    #[test]
    fn transitions_and_states_use_the_models_words() {
        let m = model(
            WindowLayout::new(1600.0, 1000.0),
            NowPlayingPanel::UpNext,
            true,
            false,
        );
        attic_kit::space::for_each_title_strip_for_tests(|| {
            let shift = strip_shift();
            let g = wide_geometry(&m);
            assert_eq!(g.side, 440.0);
            assert_eq!(g.cover_slot().min.x, 140.0);
            assert_eq!(g.cover_slot().min.y, 96.0 + shift);
            assert_eq!(g.tools_y, 845.0 + shift);
            let short = wide_geometry(&model(
                WindowLayout::new(960.0, 640.0),
                NowPlayingPanel::UpNext,
                true,
                false,
            ));
            // With no strip the cover has 28 more points of room, rounded down to 24 on its
            // eight-point grid, so the compact side grows from 232 to 256.
            let room = 640.0 - attic_kit::space::title_strip() - 64.0 - 313.0;
            let fitted = ((room / 8.0).floor() * 8.0).min(440.0).min(352.0);
            assert_eq!(short.side, fitted);
            assert_eq!(
                short.tools_y,
                attic_kit::space::title_strip() + short.side + 313.0
            );
            let mut view = NowPlayingViewState::new(1.0, false);
            view.held_seek = Some((78_000, 100_000));
            assert_eq!(shown_position(&m, &view), 100_000);
            assert_eq!(elapsed_text(&m, &view), "1:40");
            let mut moved = m.clone();
            moved.position_ms = 78_100;
            assert_eq!(shown_position(&moved, &view), 78_100);
        });
    }
}
