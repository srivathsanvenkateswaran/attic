//! Port of DESIGN.md's Play controls and player bar: `PlayControls.kt`, `ExpressivePlayerBar.kt`
//! and `TransitionText.kt`. Every drawing helper here takes plain values, reads the scheme in scope
//! and returns an egui response or a small result struct.

use egui::epaint::{PathShape, PathStroke};
use egui::{
    Align, Align2, Area, Color32, Id, Order, Pos2, Rect, Response, Sense, TextureId, Ui, UiBuilder,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::foundation::focus::{focus_ring_if_focused, keyboard_focus};
use crate::foundation::menu::{close_popover, is_popover_open, open_popover};
use crate::foundation::motion::{
    self, DEFAULT_SPATIAL, FAST_SPATIAL, WAVE_PERIOD_MS, reduce_motion, step_spring,
};
use crate::foundation::scheme_scope::scheme;
use crate::foundation::state::{LayerShape, state_layer};
use crate::foundation::text::{TextStyle, paint_text, text_job, text_width};
use crate::foundation::tooltip::{command_shortcut, shortcut, tooltip};
use crate::shapes::{
    self, CornerRadii, NOW_AMPLITUDE, NOW_STROKE, NOW_WAVELENGTH, SEEK_AMPLITUDE, SEEK_WAVELENGTH,
    advance_phase,
};
use crate::{Elevation, Symbol};

/// Where the next song's mark sits, with the key of the song it belongs to.
///
/// A mark for a different song is ignored by [`transition_mark_fraction`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransitionMark<'a> {
    /// The library key the mark was planned for.
    pub song_key: &'a str,
    /// Where the next song starts coming in, in milliseconds into this song.
    pub at_ms: i64,
}

/// The fraction of a song at which a planned transition starts, or `None` when it cannot be used.
///
/// Port of `playback/TransitionSession.kt` · `Mark`, as used by `SeekBar`'s `mark`.
pub fn transition_mark_fraction(
    mark: Option<TransitionMark<'_>>,
    current_key: &str,
    duration_ms: i64,
) -> Option<f32> {
    let mark = mark?;
    if mark.song_key != current_key || duration_ms <= 0 || mark.at_ms < 0 {
        return None;
    }
    let fraction = mark.at_ms as f32 / duration_ms as f32;
    (fraction > 0.0 && fraction < 1.0).then_some(fraction)
}

/// The Settings › Playback › Transitions value, from `TransitionText.kt` · `transitionLabel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionMode {
    /// No transition: the next song starts when this one ends.
    Off,
    /// Fade one song into the next over the crossfade length.
    Crossfade,
    /// Start the next song as this one winds down, when the tempos are close.
    Smart,
}

/// The words the four transition helpers are built from, supplied by the app.
#[derive(Clone, Copy, Debug)]
pub struct TransitionText<'a> {
    /// "Off".
    pub off: &'a str,
    /// "Crossfade".
    pub crossfade: &'a str,
    /// "Smart".
    pub smart: &'a str,
    /// What Off does.
    pub off_body: &'a str,
    /// What Crossfade does.
    pub crossfade_body: &'a str,
    /// What Smart does.
    pub smart_body: &'a str,
    /// The album-runs-straight-into-each-other sentence both modes add.
    pub album_body: &'a str,
    /// The note under Crossfade length when Smart is on.
    pub length_smart_body: &'a str,
}

/// The mode's short label, from `TransitionText.kt` · `transitionLabel`.
pub fn transition_label<'a>(mode: TransitionMode, words: &'a TransitionText<'_>) -> &'a str {
    match mode {
        TransitionMode::Off => words.off,
        TransitionMode::Crossfade => words.crossfade,
        TransitionMode::Smart => words.smart,
    }
}

/// The mode's explanation, from `TransitionText.kt` · `transitionBody`.
pub fn transition_body(mode: TransitionMode, words: &TransitionText<'_>) -> String {
    match mode {
        TransitionMode::Off => words.off_body.to_owned(),
        TransitionMode::Crossfade => format!("{} {}", words.crossfade_body, words.album_body),
        TransitionMode::Smart => format!("{} {}", words.smart_body, words.album_body),
    }
}

/// "6 seconds" from a template containing `{n}`, from `crossfadeLengthLabel`.
pub fn crossfade_length_label(seconds: i32, template: &str) -> String {
    template.replace("{n}", &seconds.to_string())
}

/// The note under Crossfade length, from `TransitionText.kt` · `crossfadeLengthBody`.
pub fn crossfade_length_body<'a>(
    mode: TransitionMode,
    words: &'a TransitionText<'_>,
) -> Option<&'a str> {
    (mode == TransitionMode::Smart).then_some(words.length_smart_body)
}

/// Format a duration the way `ui/Components.kt` · `formatDuration` does.
///
/// Minutes are not folded into hours: 75 minutes reads "75:00". Negative input reads "0:00".
pub fn format_duration(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    format!("{}:{:02}", total / 60, total % 60)
}

/// The pointer's fraction across a seek bar, from `SeekBar`'s tap and drag handlers.
///
/// The pointer maps across the whole width even though the handle is inset.
pub fn seek_fraction_from_pointer(x: f32, rect: Rect) -> f32 {
    if rect.width() <= 0.0 || !x.is_finite() {
        return 0.0;
    }
    ((x - rect.min.x) / rect.width()).clamp(0.0, 1.0)
}

/// The handle's centre for a shown fraction, from `SeekBar` and `StoryProgress`.
pub fn handle_x(width: f32, shown: f32) -> f32 {
    10.0 + (width - 20.0) * shown.clamp(0.0, 1.0)
}

/// The wave's amplitude factor: zero when flat, one when travelling.
pub fn wave_amplitude_target(running: bool, motion_is_reduced: bool) -> f32 {
    if running && !motion_is_reduced {
        1.0
    } else {
        0.0
    }
}

/// Advance a play-button morph on `FAST_SPATIAL` and return `(progress, velocity)`.
///
/// Port of `PlayButton`'s width and corner springs. 0 is round and paused, 1 is squared off and
/// playing; the spring may overshoot that end value.
pub fn play_shape_progress(current: f32, velocity: f32, playing: bool, dt: f32) -> (f32, f32) {
    step_spring(
        current,
        velocity,
        if playing { 1.0 } else { 0.0 },
        FAST_SPATIAL,
        dt,
    )
}

/// The four sizes of `PlayButton.kt` · `PlayButton`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaySize {
    /// 36 in a 52 box, for a compact header or the menu-bar pop-over; takes the progress ring.
    Small,
    /// 48 in the player bar.
    Bar,
    /// 56 for a section's play-all or the lyrics bar.
    Large,
    /// 152 by 80 paused and 128 by 80 playing, in Now Playing's transport.
    ExtraLarge,
}

impl PlaySize {
    fn measures(self) -> (Vec2, f32, f32) {
        match self {
            Self::Small => (vec2(36.0, 36.0), 11.0, 22.0),
            Self::Bar => (vec2(48.0, 48.0), 16.0, 28.0),
            Self::Large => (vec2(56.0, 56.0), 18.0, 32.0),
            Self::ExtraLarge => (vec2(152.0, 80.0), 28.0, 44.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Morph {
    value: f32,
    velocity: f32,
    last: f64,
}

fn morph_at(ctx: &egui::Context, id: Id, target: f32, spec: motion::Spring) -> f32 {
    let now = ctx.input(|input| input.time);
    let mut state = ctx
        .data(|data| data.get_temp::<Morph>(id))
        .unwrap_or(Morph {
            value: target,
            velocity: 0.0,
            last: now,
        });
    if spec.overshoot > 0.0 && reduce_motion(ctx) {
        state.value = target;
        state.velocity = 0.0;
    }
    let dt = ((now - state.last) as f32).clamp(0.0, motion::MAX_FRAME_S);
    (state.value, state.velocity) = step_spring(state.value, state.velocity, target, spec, dt);
    state.last = now;
    ctx.data_mut(|data| data.insert_temp(id, state));
    if state.value != target || state.velocity != 0.0 {
        ctx.request_repaint();
    }
    state.value
}

fn paint_wave(painter: &egui::Painter, wave: shapes::Wave, color: Color32) {
    let points = wave.points();
    if points.len() < 2 || wave.stroke <= 0.0 {
        return;
    }
    wave.paint(painter, color);
    let radius = wave.stroke * 0.5;
    painter.circle_filled(points[0], radius, color);
    painter.circle_filled(points[points.len() - 1], radius, color);
}

fn line_round(painter: &egui::Painter, from: Pos2, to: Pos2, width: f32, color: Color32) {
    if width <= 0.0 || (from - to).length() <= 0.01 {
        return;
    }
    painter.add(PathShape::line(
        vec![from, to],
        PathStroke::new(width, color),
    ));
    painter.circle_filled(from, width * 0.5, color);
    painter.circle_filled(to, width * 0.5, color);
}

fn tinted(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (f32::from(color.a()) * alpha.clamp(0.0, 1.0)).round() as u8,
    )
}

fn glyph(ui: &Ui, symbol: Symbol, size: f32, filled: bool, color: Color32, center: Pos2) {
    let painter = ui.painter();
    let galley = painter.layout_job(crate::symbol_job(symbol, size, filled, color));
    painter.galley(
        center - vec2(galley.rect.width(), galley.rect.height()) * 0.5,
        galley,
        color,
    );
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_deg: f32,
    sweep: f32,
    color: Color32,
) {
    if radius <= 0.0 || sweep <= 0.5 {
        return;
    }
    let segments = (sweep / 3.0).ceil() as usize;
    let points: Vec<Pos2> = (0..=segments)
        .map(|index| {
            let angle = (start_deg + sweep * index as f32 / segments as f32).to_radians();
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(PathShape::line(points.clone(), PathStroke::new(3.0, color)));
    painter.circle_filled(points[0], 1.5, color);
    painter.circle_filled(points[points.len() - 1], 1.5, color);
}

/// The two tooltip words a play control needs.
#[derive(Clone, Copy, Debug)]
pub struct PlayLabels<'a> {
    /// "Play".
    pub play: &'a str,
    /// "Pause".
    pub pause: &'a str,
}

/// `PlayButton` with caller-supplied strings, from `PlayControls.kt` · `PlayButton`.
///
/// Round while paused, squared off while playing. The width and corner move on `FAST_SPATIAL`,
/// the two glyphs cross-fade on `FAST_EFFECTS`. `progress` draws the ring of the Small size;
/// disabled controls take no input and show no tooltip.
pub fn play_button_with_labels(
    ui: &mut Ui,
    playing: bool,
    size: PlaySize,
    tonal: bool,
    progress: Option<f32>,
    enabled: bool,
    labels: &PlayLabels<'_>,
) -> Response {
    let (visual_size, playing_corner, glyph_size) = size.measures();
    let box_size = if size == PlaySize::Small {
        Vec2::splat(52.0)
    } else {
        visual_size
    };
    let outer = ui.allocate_response(box_size, Sense::click());
    let center = outer.rect.center();
    let colors = scheme(ui);
    let container = if tonal {
        colors.secondary_container
    } else {
        colors.primary
    };
    let content = if tonal {
        colors.on_secondary_container
    } else {
        colors.on_primary
    };
    let (container, content) = if enabled {
        (container, content)
    } else {
        (
            tinted(
                colors.on_surface,
                crate::foundation::state::DISABLED_CONTAINER_ALPHA,
            ),
            tinted(colors.on_surface, crate::foundation::state::DISABLED_ALPHA),
        )
    };
    let id = outer.id;
    let ctx = ui.ctx();
    if let Some(progress) = progress.filter(|_| size == PlaySize::Small) {
        let radius = 23.5;
        let sweep = progress.clamp(0.0, 1.0) * 360.0;
        draw_arc(ui.painter(), center, radius, -90.0, sweep, colors.primary);
        let off_start = if sweep > 0.5 {
            -90.0 + sweep + 14.0
        } else {
            -76.0
        };
        draw_arc(
            ui.painter(),
            center,
            radius,
            off_start,
            256.0 - off_start,
            colors.outline_variant,
        );
    }
    let t = morph_at(
        ctx,
        id.with("shape"),
        if playing { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let crossfade = morph_at(
        ctx,
        id.with("glyph"),
        if playing { 1.0 } else { 0.0 },
        motion::FAST_EFFECTS,
    );
    let idle_width = visual_size.x;
    let active_width = if size == PlaySize::ExtraLarge {
        128.0
    } else {
        idle_width
    };
    let width = idle_width + (active_width - idle_width) * t;
    let height = visual_size.y;
    let idle_corner = height * 0.5;
    let corner = idle_corner + (playing_corner - idle_corner) * t;
    let radii = CornerRadii::same(corner);
    let visual = Rect::from_center_size(center, vec2(width, height));
    let outline = shapes::rounded_rect_outline(visual, radii);
    shapes::paint_shape(ui.painter(), &outline, container, PathStroke::NONE);
    if enabled {
        state_layer(ui, &outer, LayerShape::Outline(outline.clone()), content);
    }
    focus_ring_if_focused(ui, &outer, visual, radii, false);

    let glyph_center = center;
    glyph(
        ui,
        Symbol::PlayArrow,
        glyph_size,
        true,
        tinted(content, 1.0 - crossfade.clamp(0.0, 1.0)),
        glyph_center,
    );
    glyph(
        ui,
        Symbol::Pause,
        glyph_size,
        true,
        tinted(content, crossfade.clamp(0.0, 1.0)),
        glyph_center,
    );

    if enabled {
        tooltip(
            &outer,
            if playing { labels.pause } else { labels.play },
            Some("Space"),
        );
    }
    outer
}

/// `PlayButton` from `PlayControls.kt`, with the kit's built-in English tooltip words.
///
/// Screens that take their strings from `attic_core::strings` should call
/// [`play_button_with_labels`] instead.
pub fn play_button(
    ui: &mut Ui,
    playing: bool,
    size: PlaySize,
    tonal: bool,
    progress: Option<f32>,
    enabled: bool,
) -> Response {
    play_button_with_labels(
        ui,
        playing,
        size,
        tonal,
        progress,
        enabled,
        &PlayLabels {
            play: "Play",
            pause: "Pause",
        },
    )
}

/// The labels a [`transport`] needs, supplied by the app from its strings.
#[derive(Clone, Copy, Debug)]
pub struct TransportLabels<'a> {
    /// "Previous".
    pub previous: &'a str,
    /// "Next".
    pub next: &'a str,
    /// "Play".
    pub play: &'a str,
    /// "Pause".
    pub pause: &'a str,
}

fn skip_button_impl(
    ui: &mut Ui,
    symbol: Symbol,
    label: &str,
    shortcut_label: Option<&str>,
    enabled: bool,
) -> Response {
    let colors = scheme(ui);
    let outer = ui.allocate_response(vec2(76.0, 80.0), Sense::click());
    let radii = shapes::CornerRadii::same(shapes::pill_radius(outer.rect));
    let outline = shapes::rounded_rect_outline(outer.rect, radii);
    let container = if enabled {
        colors.secondary_container
    } else {
        tinted(
            colors.on_surface,
            crate::foundation::state::DISABLED_CONTAINER_ALPHA,
        )
    };
    let content = if enabled {
        colors.on_secondary_container
    } else {
        tinted(colors.on_surface, crate::foundation::state::DISABLED_ALPHA)
    };
    shapes::paint_shape(ui.painter(), &outline, container, PathStroke::NONE);
    if enabled {
        state_layer(ui, &outer, LayerShape::Outline(outline), content);
    }
    focus_ring_if_focused(ui, &outer, outer.rect, radii, false);
    glyph(ui, symbol, 36.0, true, content, outer.rect.center());
    if enabled {
        tooltip(&outer, label, shortcut_label);
    }
    outer
}

/// `SkipButton` from `PlayControls.kt`: a 76 by 80 tonal pill with a 36 filled glyph.
pub fn skip_button(ui: &mut Ui, symbol: Symbol, label: &str) -> Response {
    skip_button_impl(ui, symbol, label, None, true)
}

/// What [`transport`] reports. True means pressed this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransportResponse {
    /// The previous button was pressed.
    pub previous: bool,
    /// The play/pause button was pressed.
    pub play_pause: bool,
    /// The next button was pressed.
    pub next: bool,
}

impl TransportResponse {
    /// Whether any of the three controls was pressed.
    pub fn any_clicked(self) -> bool {
        self.previous || self.play_pause || self.next
    }
}

/// `Transport` from `PlayControls.kt`: previous, the wide play control and next, 8 apart.
///
/// 320 wide while paused and 296 while playing, centred in the width it is given.
pub fn transport(ui: &mut Ui, playing: bool, labels: &TransportLabels<'_>) -> TransportResponse {
    let morph = morph_at(
        ui.ctx(),
        ui.scope_id().with("transport_shape"),
        if playing { 1.0 } else { 0.0 },
        FAST_SPATIAL,
    );
    let visual_width = 152.0 - 24.0 * morph;
    let width = 320.0 - 24.0 * morph;
    let available = ui.available_width();
    let start = ui.cursor().min.x + (available - width).max(0.0) * 0.5;
    let y = ui.cursor().min.y;
    let previous_rect = Rect::from_min_size(pos2(start, y), vec2(76.0, 80.0));
    let visual_start = start + 84.0;
    let play_rect = Rect::from_center_size(
        pos2(visual_start + visual_width * 0.5, y + 40.0),
        vec2(152.0, 80.0),
    );
    let next_rect =
        Rect::from_min_size(pos2(visual_start + visual_width + 8.0, y), vec2(76.0, 80.0));
    ui.allocate_space(vec2(width, 80.0));
    let mut result = TransportResponse::default();
    let previous_shortcut = command_shortcut("←");
    let previous = ui
        .scope_builder(UiBuilder::new().max_rect(previous_rect), |ui| {
            skip_button_impl(
                ui,
                Symbol::SkipPrevious,
                labels.previous,
                Some(&previous_shortcut),
                true,
            )
        })
        .inner;
    result.previous = previous.clicked();

    let play = ui
        .scope_builder(UiBuilder::new().max_rect(play_rect), |ui| {
            play_button_with_labels(
                ui,
                playing,
                PlaySize::ExtraLarge,
                false,
                None,
                true,
                &PlayLabels {
                    play: labels.play,
                    pause: labels.pause,
                },
            )
        })
        .inner;
    result.play_pause = play.clicked();

    let next_shortcut = command_shortcut("→");
    let next = ui
        .scope_builder(UiBuilder::new().max_rect(next_rect), |ui| {
            skip_button_impl(
                ui,
                Symbol::SkipNext,
                labels.next,
                Some(&next_shortcut),
                true,
            )
        })
        .inner;
    result.next = next.clicked();
    result
}

/// What a seek returns: the fraction under the pointer while scrubbing, and the final seek.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeekResponse {
    /// Some while a press is held, for every frame the elapsed time should follow the pointer.
    pub scrub: Option<f32>,
    /// Some on release, including a click, with the fraction to seek to.
    pub seek: Option<f32>,
}

impl SeekResponse {
    /// Whether a seek was requested this frame.
    pub fn is_some(self) -> bool {
        self.seek.is_some()
    }
}

/// The plain values of `SeekBar` in `PlayControls.kt`.
#[derive(Clone, Copy, Debug)]
pub struct SeekBar<'a> {
    /// The played fraction, 0 to 1.
    pub progress: f32,
    /// Whether the wave travels.
    pub playing: bool,
    /// The song's length in milliseconds, for the hover time and arrow-key steps.
    pub duration_ms: i64,
    /// A smart-transition mark, as a fraction of the song.
    pub mark: Option<f32>,
    /// The accessible name, e.g. "Seek in Lights Over the Water".
    pub label: &'a str,
}

#[derive(Clone, Copy, Debug, Default)]
struct DragState {
    active: bool,
    fraction: f32,
}

fn seek_tooltip(ui: &Ui, id: Id, rect: Rect, fraction: f32, duration_ms: i64) {
    let pos = ui.input(|input| input.pointer.latest_pos());
    let Some(pos) = pos else {
        return;
    };
    let colors = scheme(ui);
    let job = text_job(
        TextStyle::Figures,
        format_duration((fraction * duration_ms.max(0) as f32) as i64),
        colors.inverse_on_surface,
        f32::INFINITY,
        1,
        Align::LEFT,
    );
    let measuring = ui.painter();
    let galley = measuring.layout_job(job.clone());
    let size = vec2(galley.rect.width() + 16.0, galley.rect.height() + 8.0);
    let at = pos2(
        (pos.x - size.x * 0.5).clamp(rect.min.x, ui.ctx().viewport_rect().max.x - size.x),
        rect.min.y - 8.0 - size.y,
    );
    let tip_rect = Rect::from_min_size(at, size);
    Area::new(id.with("seek_tip"))
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(at)
        .show(ui.ctx(), |ui| {
            crate::paint_elevation(
                ui.painter(),
                tip_rect,
                egui::CornerRadius::same(4),
                Elevation::Level2,
            );
            ui.painter().rect_filled(
                tip_rect,
                egui::CornerRadius::same(4),
                colors.inverse_surface,
            );
            paint_text(
                ui,
                Rect::from_min_size(at + vec2(8.0, 4.0), galley.rect.size()),
                job,
                Align2::LEFT_CENTER,
                None,
            );
        });
}

fn seek_interaction(
    ui: &Ui,
    spec_id: Id,
    rect: Rect,
    progress: f32,
    duration_ms: i64,
    label: &str,
) -> (Response, SeekResponse) {
    let ctx = ui.ctx();
    let id = spec_id.with("seek");
    let response = ui.interact(rect, id, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::slider(true, f64::from(progress.clamp(0.0, 1.0)), label));
    let mut drag = ctx
        .data(|data| data.get_temp::<DragState>(id))
        .unwrap_or_default();
    let pointer = ui.input(|input| {
        let pointer = &input.pointer;
        (
            pointer.latest_pos(),
            pointer.primary_down(),
            pointer.primary_pressed(),
            pointer.primary_released(),
            input.key_pressed(egui::Key::Escape),
        )
    });
    let (position, down, pressed, released, escaped) = pointer;

    if escaped && drag.active {
        drag.active = false;
        drag.fraction = progress.clamp(0.0, 1.0);
    }
    if pressed && position.is_some_and(|point| rect.contains(point)) {
        drag.active = true;
        drag.fraction = position
            .map(|point| seek_fraction_from_pointer(point.x, rect))
            .unwrap_or(0.0);
    }
    let mut result = SeekResponse::default();
    if drag.active {
        result.scrub = Some(drag.fraction);
        if let Some(point) = position {
            drag.fraction = seek_fraction_from_pointer(point.x, rect);
            result.scrub = Some(drag.fraction);
        }
        if released || !down {
            result.seek = Some(drag.fraction);
            drag.active = false;
        }
    }
    if response.has_focus() && keyboard_focus(ctx) {
        let step = if duration_ms > 0 {
            5_000.0 / duration_ms as f32
        } else {
            0.05
        };
        let shown = result.scrub.unwrap_or(progress.clamp(0.0, 1.0));
        if ui.input(|input| input.key_pressed(egui::Key::ArrowLeft)) {
            result.seek = Some((shown - step).clamp(0.0, 1.0));
        } else if ui.input(|input| input.key_pressed(egui::Key::ArrowRight)) {
            result.seek = Some((shown + step).clamp(0.0, 1.0));
        } else if ui.input(|input| input.key_pressed(egui::Key::Home)) {
            result.seek = Some(0.0);
        }
    }
    ctx.data_mut(|data| data.insert_temp(id, drag));
    (response, result)
}

#[derive(Clone, Copy, Debug)]
struct WaveClock {
    phase: f32,
    last: f64,
}

fn wave_phase(ui: &Ui, id: Id, running: bool) -> f32 {
    let ctx = ui.ctx();
    let now = ctx.input(|input| input.time);
    let mut clock = ctx
        .data(|data| data.get_temp::<WaveClock>(id))
        .unwrap_or(WaveClock {
            phase: 0.0,
            last: now,
        });
    if running && !reduce_motion(ctx) {
        let elapsed_ms = ((now - clock.last) * 1000.0).max(0.0) as f32;
        if elapsed_ms > 0.0 {
            clock.phase = advance_phase(clock.phase, elapsed_ms, WAVE_PERIOD_MS);
            ctx.request_repaint();
        }
    }
    clock.last = now;
    ctx.data_mut(|data| data.insert_temp(id, clock));
    clock.phase
}

fn wave_amplitude(ui: &Ui, id: Id, running: bool) -> f32 {
    motion::spring(
        ui.ctx(),
        id,
        wave_amplitude_target(running, reduce_motion(ui.ctx())),
        DEFAULT_SPATIAL,
    )
    .clamp(0.0, 1.0)
}

fn draw_seek_line(
    ui: &Ui,
    rect: Rect,
    shown: f32,
    amplitude: f32,
    phase: f32,
    mark: Option<f32>,
    stops: &[f32],
) {
    let painter = ui.painter();
    let colors = scheme(ui);
    let width = rect.width();
    let cy = rect.center().y;
    let shown = shown.clamp(0.0, 1.0);
    let thumb = handle_x(width, shown);
    paint_wave(
        painter,
        shapes::Wave {
            start_x: rect.min.x + 2.0,
            end_x: rect.min.x + thumb - 8.0,
            center_y: cy,
            wavelength: SEEK_WAVELENGTH,
            amplitude: SEEK_AMPLITUDE * amplitude,
            phase,
            stroke: 4.0,
        },
        colors.primary,
    );
    let off_start = rect.min.x + thumb + 8.0;
    line_round(
        painter,
        pos2(off_start, cy),
        pos2(rect.max.x - 2.0, cy),
        4.0,
        colors.outline_variant,
    );
    if let Some(mark) = mark.filter(|mark| (0.0..=1.0).contains(mark)) {
        let mark_x = rect.min.x + handle_x(width, mark);
        if mark_x > rect.min.x + thumb + 10.0 {
            painter.circle_filled(pos2(mark_x, cy), 2.0, colors.on_surface_variant);
        }
    }
    for &stop in stops {
        if (0.0..=1.0).contains(&stop) {
            let x = rect.min.x + width * stop;
            if x > off_start + 2.0 {
                painter.circle_filled(pos2(x, cy), 2.0, colors.on_surface_variant);
            }
        }
    }
    painter.rect_filled(
        Rect::from_center_size(pos2(rect.min.x + thumb, cy), vec2(4.0, 28.0)),
        egui::CornerRadius::same(2),
        colors.primary,
    );
}

/// `SeekBar` from `PlayControls.kt`: 44 tall, wave behind the handle, drag and click to seek.
///
/// A press scrubs at once, a release seeks, arrows step 5 seconds and Home seeks to the start.
/// The hover tooltip shows the time under the pointer without the usual delay.
pub fn seek_bar(ui: &mut Ui, spec: SeekBar<'_>) -> SeekResponse {
    let rect = ui
        .allocate_response(vec2(ui.available_width(), 44.0), Sense::hover())
        .rect;
    let shown = spec.progress.clamp(0.0, 1.0);
    let id = ui.scope_id().with("seek_bar");
    let (response, result) = seek_interaction(ui, id, rect, shown, spec.duration_ms, spec.label);
    let scrubbing = result.scrub.is_some();
    let shown = result.scrub.unwrap_or(shown);
    let running = spec.playing && !scrubbing;
    let amplitude = wave_amplitude(ui, id.with("wave"), running);
    let phase = wave_phase(ui, id.with("wave"), running);
    state_layer(
        ui,
        &response,
        LayerShape::Rect(rect, CornerRadii::same(shapes::EXTRA_SMALL)),
        scheme(ui).on_surface_variant,
    );
    focus_ring_if_focused(
        ui,
        &response,
        rect,
        CornerRadii::same(shapes::EXTRA_SMALL),
        false,
    );
    draw_seek_line(ui, rect, shown, amplitude, phase, spec.mark, &[]);
    if response.hovered() || scrubbing {
        seek_tooltip(
            ui,
            id,
            rect,
            result.scrub.unwrap_or_else(|| {
                ui.input(|input| {
                    input
                        .pointer
                        .latest_pos()
                        .map(|point| seek_fraction_from_pointer(point.x, rect))
                        .unwrap_or(shown)
                })
            }),
            spec.duration_ms,
        );
    }
    result
}

/// `SeekTimes` from `PlayControls.kt`: elapsed and total in figures, in a 15 tall row.
pub fn seek_times(ui: &mut Ui, elapsed: &str, total: &str) -> Response {
    let rect = ui
        .allocate_response(vec2(ui.available_width(), 15.0), Sense::hover())
        .rect;
    let color = scheme(ui).on_surface_variant;
    let painter = ui.painter();
    let elapsed_job = text_job(
        TextStyle::Figures,
        elapsed,
        color,
        rect.width(),
        1,
        Align::LEFT,
    );
    let total_job = text_job(
        TextStyle::Figures,
        total,
        color,
        rect.width(),
        1,
        Align::LEFT,
    );
    let total_width = painter.layout_job(total_job.clone()).rect.width();
    for (job, x) in [
        (elapsed_job, rect.min.x),
        (total_job, rect.max.x - total_width),
    ] {
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(x, rect.center().y - galley.rect.height() * 0.5),
            galley,
            color,
        );
    }
    rect_response(ui, rect)
}

fn rect_response(ui: &Ui, rect: Rect) -> Response {
    ui.interact(rect, ui.scope_id().with("static"), Sense::hover())
}

/// The plain values for a seekable `wavy_linear_progress`.
#[derive(Clone, Copy, Debug)]
pub struct SeekSpec<'a> {
    /// The length of the song, for arrow steps and the tooltip.
    pub duration_ms: i64,
    /// The accessible name.
    pub label: &'a str,
}

/// `WavyLinearProgress` from `PlayControls.kt`: 10 tall, with a travelling active wave.
///
/// With `seek` the hit area grows to 24 tall and the line takes a click, a drag, a hover tooltip
/// and the arrow keys like `seek_bar`; otherwise it is a read-only progress line.
pub fn wavy_linear_progress(
    ui: &mut Ui,
    progress: f32,
    running: bool,
    seek: Option<SeekSpec<'_>>,
) -> Option<SeekResponse> {
    let rect = ui
        .allocate_response(vec2(ui.available_width(), 10.0), Sense::hover())
        .rect;
    let line = rect;
    // The seek hit area grows to 24 tall around the line, not below it.
    let hit = if seek.is_some() {
        rect.expand2(vec2(0.0, 7.0))
    } else {
        rect
    };
    let colors = scheme(ui);
    let p = progress.clamp(0.0, 1.0);
    let cy = line.center().y;
    let id = ui.scope_id().with("wavy_progress");
    let mut result = None;
    if let Some(spec) = seek {
        let (response, seek_result) =
            seek_interaction(ui, id, hit, p, spec.duration_ms, spec.label);
        let shown = seek_result.scrub.unwrap_or(p);
        result = Some(seek_result);
        let scrubbing = seek_result.scrub.is_some();
        let active_wave = running && !scrubbing;
        let amplitude = wave_amplitude(ui, id.with("wave"), active_wave);
        let phase = wave_phase(ui, id.with("wave"), active_wave);
        let handle =
            response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
        let handle_x = (rect.width() * shown).clamp(2.0, rect.width() - 2.0);
        let wave_end = if handle {
            rect.min.x + handle_x - 6.0
        } else {
            rect.min.x + rect.width() * shown - 1.2
        };
        paint_wave(
            ui.painter(),
            shapes::Wave {
                start_x: rect.min.x + 1.2,
                end_x: wave_end,
                center_y: cy,
                wavelength: NOW_WAVELENGTH,
                amplitude: NOW_AMPLITUDE * amplitude,
                phase,
                stroke: NOW_STROKE,
            },
            colors.primary,
        );
        let track_start = if shown > 0.0 {
            rect.min.x + rect.width() * shown + 4.0
        } else {
            rect.min.x
        };
        let from = if handle {
            (rect.min.x + handle_x + 6.0).max(track_start + 2.0)
        } else {
            track_start + 2.0
        };
        line_round(
            ui.painter(),
            pos2(from, cy),
            pos2(rect.max.x - 2.0, cy),
            4.0,
            colors.secondary_container,
        );
        if handle {
            painter_handle(ui, rect.min.x + handle_x, cy);
        }
        state_layer(
            ui,
            &response,
            LayerShape::Rect(hit, CornerRadii::same(shapes::EXTRA_SMALL)),
            colors.on_surface_variant,
        );
        focus_ring_if_focused(
            ui,
            &response,
            hit,
            CornerRadii::same(shapes::EXTRA_SMALL),
            false,
        );
        if response.hovered() || scrubbing {
            seek_tooltip(ui, id, hit, shown, spec.duration_ms);
        }
    } else {
        let amplitude = wave_amplitude(ui, id.with("wave"), running);
        let phase = wave_phase(ui, id.with("wave"), running);
        paint_wave(
            ui.painter(),
            shapes::Wave {
                start_x: rect.min.x + 1.2,
                end_x: rect.min.x + rect.width() * p - 1.2,
                center_y: cy,
                wavelength: NOW_WAVELENGTH,
                amplitude: NOW_AMPLITUDE * amplitude,
                phase,
                stroke: NOW_STROKE,
            },
            colors.primary,
        );
        let track_start = if p > 0.0 {
            rect.min.x + rect.width() * p + 4.0
        } else {
            rect.min.x
        };
        line_round(
            ui.painter(),
            pos2(track_start + 2.0, cy),
            pos2(rect.max.x - 2.0, cy),
            4.0,
            colors.secondary_container,
        );
    }
    ui.painter()
        .circle_filled(pos2(rect.max.x - 2.0, cy), 2.0, colors.primary);
    result
}

fn painter_handle(ui: &Ui, x: f32, cy: f32) {
    ui.painter().rect_filled(
        Rect::from_center_size(pos2(x, cy), vec2(4.0, 16.0)),
        egui::CornerRadius::same(2),
        scheme(ui).primary,
    );
}

/// `StoryProgress` from `PlayControls.kt`: the seek bar's drawing, with dots for future stops.
pub fn story_progress(ui: &mut Ui, progress: f32, stops: &[f32], running: bool) -> Response {
    let rect = ui
        .allocate_response(vec2(ui.available_width(), 44.0), Sense::hover())
        .rect;
    let id = ui.scope_id().with("story_progress");
    let amplitude = wave_amplitude(ui, id.with("wave"), running);
    let phase = wave_phase(ui, id.with("wave"), running);
    draw_seek_line(ui, rect, progress, amplitude, phase, None, stops);
    rect_response(ui, rect)
}

/// `NowPlayingWave` from `PlayControls.kt`: a 20 by 10 travelling wave over a row's cover.
pub fn now_playing_wave(ui: &mut Ui, playing: bool, color: Option<Color32>) -> Response {
    let rect = ui.allocate_response(vec2(20.0, 10.0), Sense::hover()).rect;
    let id = ui.scope_id().with("now_wave");
    let amplitude = wave_amplitude(ui, id.with("wave"), playing);
    let phase = wave_phase(ui, id.with("wave"), playing);
    paint_wave(
        ui.painter(),
        shapes::Wave {
            start_x: rect.min.x + NOW_STROKE * 0.5,
            end_x: rect.max.x - NOW_STROKE * 0.5,
            center_y: rect.center().y,
            wavelength: NOW_WAVELENGTH,
            amplitude: NOW_AMPLITUDE * amplitude,
            phase,
            stroke: NOW_STROKE,
        },
        color.unwrap_or_else(|| scheme(ui).primary),
    );
    rect_response(ui, rect)
}

/// The loading indicator's default size, in points.
pub const LOADER_SIZE: f32 = 48.0;

#[derive(Clone, Copy, Debug)]
struct LoaderStart {
    start: f64,
}

/// `LoadingIndicator` from `PlayControls.kt`: one shape morphing through seven while it turns.
///
/// `contained` adds a `primaryContainer` circle and draws the shape in `onPrimaryContainer`.
pub fn loading_indicator(ui: &mut Ui, contained: bool, size: f32) -> Response {
    let rect = ui.allocate_response(vec2(size, size), Sense::hover()).rect;
    let ctx = ui.ctx();
    let id = ui.scope_id().with("loading_start");
    let now = ctx.input(|input| input.time);
    let mut state = ctx
        .data(|data| data.get_temp::<LoaderStart>(id))
        .unwrap_or(LoaderStart { start: now });
    if state.start > now {
        state.start = now;
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    let elapsed_ms = ((now - state.start) * 1000.0).max(0.0) as f32;
    let colors = scheme(ui);
    let painter = ui.painter();
    if contained {
        painter.circle_filled(rect.center(), size * 0.5, colors.primary_container);
    }
    let active = shapes::loader_box(rect, contained);
    let outline = if reduce_motion(ctx) {
        shapes::COOKIE.outline(active, elapsed_ms / 1000.0 * 1.6)
    } else {
        shapes::loader_outline(elapsed_ms, active)
    };
    let fill = if contained {
        colors.on_primary_container
    } else {
        colors.primary
    };
    shapes::paint_shape(painter, &outline, fill, PathStroke::new(1.0, fill));
    let response = rect_response(ui, rect);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Image, true, "Loading"));
    ctx.request_repaint();
    response
}

/// The labels for [`volume_button`] and [`volume_popover`].
#[derive(Clone, Copy, Debug)]
pub struct VolumeLabels<'a> {
    /// "Volume".
    pub volume: &'a str,
    /// "Volume, muted".
    pub muted: &'a str,
    /// A template with `{percent}`, e.g. "Volume, {percent}%".
    pub percent: &'a str,
    /// "Mute".
    pub mute: &'a str,
    /// "Unmute".
    pub unmute: &'a str,
}

impl VolumeLabels<'_> {
    fn percent_text(&self, volume: f32) -> String {
        self.percent
            .replace("{percent}", &(volume * 100.0).round().to_string())
    }
}

/// What [`volume_button`] reports.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumeResponse {
    /// The button was pressed this frame.
    pub clicked: bool,
    /// A new level from a wheel over the button; any change unmutes.
    pub level: Option<f32>,
}

fn wheel_level_change(unit_is_line: bool, delta_y: f32) -> f32 {
    if unit_is_line {
        -delta_y * 0.05
    } else {
        -delta_y * 0.0025
    }
}

/// The player bar's volume button: `volume_up` in a 48 slot, with a slash when muted.
///
/// A wheel over the button changes the level by 5% per notch, or 1% per 4 points on a trackpad.
pub fn volume_button(
    ui: &mut Ui,
    volume: f32,
    muted: bool,
    labels: &VolumeLabels<'_>,
) -> VolumeResponse {
    let rect = ui.allocate_response(Vec2::splat(48.0), Sense::click()).rect;
    volume_button_at(ui, rect, volume, muted, labels)
}

fn volume_button_at(
    ui: &mut Ui,
    rect: Rect,
    volume: f32,
    muted: bool,
    labels: &VolumeLabels<'_>,
) -> VolumeResponse {
    let colors = scheme(ui);
    let outer = ui.interact(rect, ui.scope_id().with("volume_button"), Sense::click());
    let visual = Rect::from_center_size(outer.rect.center(), Vec2::splat(40.0));
    let radii = CornerRadii::same(20.0);
    let content = if muted {
        tinted(
            colors.on_surface_variant,
            crate::foundation::state::DISABLED_ALPHA,
        )
    } else {
        colors.on_surface_variant
    };
    let outline = shapes::pill_outline(visual);
    shapes::paint_shape(
        ui.painter(),
        &outline,
        Color32::TRANSPARENT,
        PathStroke::NONE,
    );
    state_layer(
        ui,
        &outer,
        LayerShape::Outline(outline),
        colors.on_surface_variant,
    );
    focus_ring_if_focused(ui, &outer, visual, radii, false);
    glyph(ui, Symbol::VolumeUp, 24.0, false, content, visual.center());
    if muted || volume <= 0.0 {
        let center = visual.center();
        line_round(
            ui.painter(),
            center + vec2(-10.0, -10.0),
            center + vec2(10.0, 10.0),
            2.0,
            colors.on_surface_variant,
        );
    }
    let mut result = VolumeResponse {
        clicked: outer.clicked(),
        level: None,
    };
    let wheel = ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    source,
                    ..
                } if *source != egui::MouseWheelSource::Momentum => {
                    Some((*unit == egui::MouseWheelUnit::Line, delta.y))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    if outer.hovered() {
        let change: f32 = wheel
            .into_iter()
            .map(|(line, delta)| wheel_level_change(line, delta))
            .sum();
        if change != 0.0 {
            result.level = Some((volume + change).clamp(0.0, 1.0));
        }
    }
    let text = if muted || volume <= 0.0 {
        labels.muted.to_owned()
    } else {
        labels.percent_text(volume)
    };
    tooltip(&outer, &text, None);
    result
}

/// What [`volume_popover`] reports.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VolumePopoverResponse {
    /// A new level from the slider; any change unmutes.
    pub level: Option<f32>,
    /// The mute button was pressed.
    pub toggle_mute: bool,
}

/// The desktop volume pop-over: 48 by 160, fully round ends, centred above the button.
///
/// The slider maps `v` to `handle_y = 22 + 76 × (1 − v)`, with a 4 point track and a 28 by 4
/// handle. It closes on a click outside, Esc, or a second click on the button.
pub fn volume_popover(
    ui: &mut Ui,
    id: Id,
    anchor: Rect,
    bar_top: f32,
    volume: f32,
    muted: bool,
    labels: &VolumeLabels<'_>,
) -> VolumePopoverResponse {
    if !is_popover_open(ui.ctx(), id) {
        return VolumePopoverResponse::default();
    }
    let colors = scheme(ui);
    let window = ui.ctx().viewport_rect();
    let size = vec2(48.0, 160.0);
    let x = anchor.center().x - size.x * 0.5;
    let y = bar_top - 8.0 - size.y;
    let rect = Rect::from_min_size(
        pos2(
            x.clamp(window.min.x + 8.0, window.max.x - 8.0 - size.x),
            y.max(window.min.y + 8.0),
        ),
        size,
    );
    let input = ui.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input
                .pointer
                .primary_pressed()
                .then(|| input.pointer.latest_pos().unwrap_or(Pos2::ZERO)),
        )
    });
    if input.0
        || input
            .1
            .is_some_and(|point| !rect.contains(point) && !anchor.contains(point))
    {
        close_popover(ui.ctx());
        return VolumePopoverResponse::default();
    }
    let mut result = VolumePopoverResponse::default();
    let shown = if muted { 0.0 } else { volume.clamp(0.0, 1.0) };
    let handle_y = rect.min.y + 22.0 + 76.0 * (1.0 - shown);
    let alpha = motion::animate_alpha(ui.ctx(), id.with("volume_alpha"), true);
    let slider_id = id.with("volume_slider");
    let slider_rect = Rect::from_min_size(rect.min, vec2(48.0, 112.0));
    let mute_rect = Rect::from_min_size(rect.min + vec2(4.0, 116.0), vec2(40.0, 40.0));
    let mute_shortcut = shortcut(if cfg!(target_os = "macos") {
        "alt+↓"
    } else {
        "shift+M"
    });
    Area::new(id.with("volume_area"))
        .order(Order::Foreground)
        .interactable(true)
        .fixed_pos(rect.min)
        .default_size(size)
        .show(ui.ctx(), |ui| {
            // The pop-over is painted above the bar, outside its clip rect. Its controls must be
            // registered on the Area's own layer or the pointer never reaches them.
            let slider = ui.interact(slider_rect, slider_id, Sense::click_and_drag());
            let pointer = ui.input(|input| {
                (
                    input.pointer.latest_pos(),
                    input.pointer.primary_down(),
                    input.pointer.primary_pressed(),
                    input.pointer.primary_released(),
                )
            });
            let (position, down, pressed, released) = pointer;
            let from_pointer = |point: Pos2| {
                (1.0 - (point.y - rect.min.y - 12.0) / 96.0)
                    .clamp(0.0, 1.0)
                    .mul_add(100.0, 0.5)
                    .floor()
                    / 100.0
            };
            if ((pressed && position.is_some_and(|point| slider_rect.contains(point)))
                || (down && slider.dragged()))
                && let Some(point) = position
            {
                result.level = Some(from_pointer(point));
            }
            if released
                && !down
                && result.level.is_none()
                && slider.clicked()
                && let Some(point) = position
            {
                result.level = Some(from_pointer(point));
            }
            if slider.has_focus() {
                let step = |key| ui.input(|input| input.key_pressed(key));
                if step(egui::Key::ArrowUp) {
                    result.level = Some((shown + 0.05).min(1.0));
                } else if step(egui::Key::ArrowDown) {
                    result.level = Some((shown - 0.05).max(0.0));
                }
            }
            let mute = ui.interact(mute_rect, id.with("mute"), Sense::click());
            if mute.clicked() {
                result.toggle_mute = true;
            }
            let background = tinted(colors.surface_container_high, alpha);
            let corners = egui::CornerRadius::same(24);
            crate::paint_elevation(ui.painter(), rect, corners, Elevation::Level2);
            ui.painter().rect_filled(rect, corners, background);
            let painter = ui.painter();
            let cy = handle_y;
            let below_start = cy + 8.0;
            line_round(
                painter,
                pos2(rect.min.x + 24.0, below_start),
                pos2(rect.min.x + 24.0, rect.min.y + 106.0),
                4.0,
                colors.primary,
            );
            line_round(
                painter,
                pos2(rect.min.x + 24.0, rect.min.y + 14.0),
                pos2(rect.min.x + 24.0, cy - 8.0),
                4.0,
                colors.outline_variant,
            );
            painter.rect_filled(
                Rect::from_min_size(pos2(rect.min.x + 10.0, cy - 2.0), vec2(28.0, 4.0)),
                egui::CornerRadius::same(2),
                colors.primary,
            );
            let visual = Rect::from_center_size(mute_rect.center(), Vec2::splat(40.0));
            state_layer(
                ui,
                &mute,
                LayerShape::Outline(shapes::pill_outline(visual)),
                colors.on_surface_variant,
            );
            focus_ring_if_focused(ui, &mute, visual, CornerRadii::same(20.0), false);
            glyph(
                ui,
                Symbol::VolumeUp,
                24.0,
                false,
                colors.on_surface_variant,
                visual.center(),
            );
            if muted {
                line_round(
                    painter,
                    visual.center() + vec2(-10.0, -10.0),
                    visual.center() + vec2(10.0, 10.0),
                    2.0,
                    colors.on_surface_variant,
                );
            }
            tooltip(
                &mute,
                if muted { labels.unmute } else { labels.mute },
                Some(&mute_shortcut),
            );
            if slider.hovered() {
                let text = labels.percent_text(shown);
                let job = text_job(
                    TextStyle::Figures,
                    text,
                    colors.inverse_on_surface,
                    f32::INFINITY,
                    1,
                    Align::LEFT,
                );
                let galley = painter.layout_job(job.clone());
                let tip = Rect::from_min_size(
                    pos2(rect.min.x - galley.rect.width() - 12.0, rect.min.y + 8.0),
                    galley.rect.size() + vec2(8.0, 4.0),
                );
                painter.rect_filled(tip, egui::CornerRadius::same(4), colors.inverse_surface);
                painter.galley(tip.min + vec2(4.0, 2.0), galley, colors.inverse_on_surface);
            }
        });
    result
}

/// The plain values of `ExpressivePlayerBar` · `ExpressivePlayerBar`.
#[derive(Clone, Copy, Debug)]
pub struct PlayerBar<'a> {
    /// The square cover texture, already centre-cropped by the app.
    pub art: Option<TextureId>,
    /// The song's title.
    pub title: &'a str,
    /// The song's artist.
    pub artist: &'a str,
    /// Whether the song is playing.
    pub playing: bool,
    /// The current position, in milliseconds.
    pub position_ms: i64,
    /// The song's length, in milliseconds.
    pub duration_ms: i64,
    /// Whether the song is liked.
    pub liked: bool,
    /// The volume, 0 to 1.
    pub volume: f32,
    /// Whether the volume is muted.
    pub muted: bool,
}

/// The strings the player bar needs, supplied by the app from `attic_core::strings`.
#[derive(Clone, Copy, Debug)]
pub struct PlayerBarLabels<'a> {
    /// "Previous".
    pub previous: &'a str,
    /// "Next".
    pub next: &'a str,
    /// "Play".
    pub play: &'a str,
    /// "Pause".
    pub pause: &'a str,
    /// "Open Now Playing".
    pub open: &'a str,
    /// "Add to favourites".
    pub favourite_add: &'a str,
    /// "Remove from favourites".
    pub favourite_remove: &'a str,
    /// "Open queue".
    pub queue: &'a str,
    /// "Open lyrics".
    pub lyrics: &'a str,
    /// "Seek in {title}".
    pub seek: &'a str,
    /// "Volume".
    pub volume: &'a str,
    /// "Volume, muted".
    pub volume_muted: &'a str,
    /// "Volume, {percent}%".
    pub volume_percent: &'a str,
    /// "Mute".
    pub mute: &'a str,
    /// "Unmute".
    pub unmute: &'a str,
}

/// Which control the player bar was used with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerBarResponse {
    /// The start group was clicked: open Now Playing.
    pub open: bool,
    /// Previous was clicked.
    pub previous: bool,
    /// Play or pause was clicked.
    pub play_pause: bool,
    /// Next was clicked.
    pub next: bool,
    /// The progress line was clicked or dragged.
    pub seek: Option<f32>,
    /// The heart was clicked.
    pub like: bool,
    /// The queue button was clicked.
    pub queue: bool,
    /// The lyrics button was clicked.
    pub lyrics: bool,
    /// A new volume level; any change unmutes.
    pub volume: Option<f32>,
    /// The mute button was clicked.
    pub toggle_mute: bool,
}

impl PlayerBarResponse {
    /// Whether any control was used this frame.
    pub fn any_clicked(self) -> bool {
        self.open
            || self.previous
            || self.play_pause
            || self.next
            || self.seek.is_some()
            || self.like
            || self.queue
            || self.lyrics
            || self.volume.is_some()
            || self.toggle_mute
    }
}

#[derive(Clone, Debug)]
struct Marquee {
    key: String,
    since: f64,
    passes: u32,
}

fn marquee_artist(ui: &Ui, rect: Rect, text: &str, key: &str, color: Color32) {
    let job = text_job(
        TextStyle::BodyMedium,
        text,
        color,
        f32::INFINITY,
        usize::MAX,
        Align::LEFT,
    );
    let galley = ui.painter().layout_job(job.clone());
    let width = galley.rect.width();
    if width <= rect.width() || reduce_motion(ui.ctx()) {
        ui.painter_at(rect).galley(rect.min, galley, color);
        return;
    }
    let ctx = ui.ctx();
    let id = ui.scope_id().with("marquee");
    let now = ctx.input(|input| input.time);
    let mut state = ctx
        .data(|data| data.get_temp::<Marquee>(id))
        .unwrap_or(Marquee {
            key: String::new(),
            since: now,
            passes: 0,
        });
    if state.key != key {
        state = Marquee {
            key: key.to_owned(),
            since: now,
            passes: 0,
        };
    }
    let gap = rect.width() / 3.0;
    let cycle = width + gap;
    let elapsed = now - state.since - motion::MARQUEE_DELAY_MS as f64 / 1000.0;
    let offset = if elapsed > 0.0 && state.passes < 3 {
        let travelled = elapsed as f32 * 30.0;
        let passes = (travelled / cycle) as u32;
        if passes != state.passes {
            state.passes = passes;
            state.since += (passes as f64 * cycle as f64) / 30.0;
        }
        if state.passes < 3 {
            ctx.request_repaint();
            travelled % cycle
        } else {
            0.0
        }
    } else {
        0.0
    };
    ctx.data_mut(|data| data.insert_temp(id, state));
    let painter = ui.painter_at(rect);
    painter.galley(rect.min - vec2(offset, 0.0), galley.clone(), color);
    painter.galley(rect.min + vec2(cycle - offset, 0.0), galley, color);
}

struct BarIcon<'a> {
    rect: Rect,
    size: f32,
    symbol: Symbol,
    filled: bool,
    color: Color32,
    label: &'a str,
    shortcut: Option<&'a str>,
}

fn bar_icon_button(ui: &mut Ui, icon: BarIcon<'_>) -> bool {
    let response = ui.interact(
        icon.rect,
        ui.scope_id().with(icon.label).with("button"),
        Sense::click(),
    );
    let visual = Rect::from_center_size(icon.rect.center(), vec2(icon.size, icon.size));
    let radii = CornerRadii::same(icon.size * 0.5);
    let outline = shapes::rounded_rect_outline(visual, radii);
    state_layer(ui, &response, LayerShape::Outline(outline), icon.color);
    focus_ring_if_focused(ui, &response, visual, radii, false);
    glyph(
        ui,
        icon.symbol,
        icon.size * 0.6,
        icon.filled,
        icon.color,
        visual.center(),
    );
    tooltip(&response, icon.label, icon.shortcut);
    response.clicked()
}

fn bar_play(ui: &mut Ui, rect: Rect, playing: bool, labels: &PlayLabels<'_>) -> bool {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        play_button_with_labels(ui, playing, PlaySize::Bar, false, None, true, labels).clicked()
    })
    .inner
}

/// `ExpressivePlayerBar` from `ExpressivePlayerBar.kt`: the 80 tall bar at the bottom of the
/// content area. Draw it inside `with_scheme` or `from_art` of the current song's cover.
pub fn player_bar(
    ui: &mut Ui,
    width: f32,
    track: PlayerBar<'_>,
    labels: &PlayerBarLabels<'_>,
) -> PlayerBarResponse {
    let rect = ui
        .allocate_response(vec2(width, crate::space::PLAYER_BAR), Sense::hover())
        .rect;
    let colors = scheme(ui);
    let top = CornerRadii {
        nw: shapes::EXTRA_LARGE,
        ne: shapes::EXTRA_LARGE,
        sw: 0.0,
        se: 0.0,
    };
    let outline = shapes::rounded_rect_outline(rect, top);
    shapes::paint_shape(
        ui.painter(),
        &outline,
        colors.surface_container,
        PathStroke::NONE,
    );
    let mut result = PlayerBarResponse::default();

    let controls = (width * 0.36 / 8.0)
        .round()
        .mul_add(8.0, 0.0)
        .clamp(320.0, 480.0);
    let side = (width - 64.0 - controls) * 0.5;
    let start = Rect::from_min_size(
        pos2(rect.min.x + 16.0, rect.min.y + 12.0),
        vec2(side.max(0.0), 56.0),
    );
    let start_response = ui.interact(start, ui.scope_id().with("start"), Sense::click());
    state_layer(
        ui,
        &start_response,
        LayerShape::Rect(start, CornerRadii::same(shapes::LARGE)),
        colors.on_surface,
    );
    focus_ring_if_focused(
        ui,
        &start_response,
        start,
        CornerRadii::same(shapes::LARGE),
        false,
    );
    let cover = Rect::from_min_size(start.min, Vec2::splat(56.0));
    match track.art {
        Some(texture) => shapes::paint_texture(
            ui.painter(),
            texture,
            &shapes::rounded_rect_outline(cover, CornerRadii::same(shapes::LARGE)),
            cover,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        ),
        None => {
            ui.painter().rect_filled(
                cover,
                CornerRadii::same(shapes::LARGE).to_egui(),
                colors.surface_container_highest,
            );
        }
    }
    let text_x = cover.max.x + 12.0;
    let title_width = (start.max.x - text_x).clamp(0.0, 320.0);
    if title_width > 0.0 {
        let title_job = text_job(
            TextStyle::SheetHeaderTitle,
            track.title,
            colors.on_surface,
            title_width,
            1,
            Align::LEFT,
        );
        let title_galley = ui.painter().layout_job(title_job);
        ui.painter().galley(
            pos2(text_x, start.min.y + 6.0),
            title_galley,
            colors.on_surface,
        );
        let artist_rect =
            Rect::from_min_size(pos2(text_x, start.min.y + 31.0), vec2(title_width, 20.0));
        marquee_artist(
            ui,
            artist_rect,
            track.artist,
            track.title,
            colors.on_surface_variant,
        );
    }
    let title_tip = if title_width > 0.0
        && title_width < text_width(ui, TextStyle::SheetHeaderTitle, track.title)
    {
        track.title
    } else {
        ""
    };
    let open_shortcut = shortcut("shift+P");
    tooltip(
        &start_response,
        title_tip,
        (!title_tip.is_empty()).then_some(open_shortcut.as_str()),
    );
    if start_response.clicked() {
        result.open = true;
    }

    let centre = Rect::from_min_size(
        pos2(rect.min.x + 32.0 + side, rect.min.y + 8.0),
        vec2(controls, 64.0),
    );
    let previous_rect = Rect::from_min_size(
        pos2(centre.center().x - 80.0, centre.min.y),
        Vec2::splat(48.0),
    );
    let play_rect = Rect::from_min_size(
        pos2(centre.center().x - 24.0, centre.min.y),
        Vec2::splat(48.0),
    );
    let next_rect = Rect::from_min_size(
        pos2(centre.center().x + 32.0, centre.min.y),
        Vec2::splat(48.0),
    );
    let previous_label = format!("{} {}", labels.previous, shortcut("←"));
    if bar_icon_button(
        ui,
        BarIcon {
            rect: previous_rect,
            size: 40.0,
            symbol: Symbol::SkipPrevious,
            filled: true,
            color: colors.on_surface_variant,
            label: &previous_label,
            shortcut: None,
        },
    ) {
        result.previous = true;
    }
    if bar_play(
        ui,
        play_rect,
        track.playing,
        &PlayLabels {
            play: labels.play,
            pause: labels.pause,
        },
    ) {
        result.play_pause = true;
    }
    let next_label = format!("{} {}", labels.next, shortcut("→"));
    if bar_icon_button(
        ui,
        BarIcon {
            rect: next_rect,
            size: 40.0,
            symbol: Symbol::SkipNext,
            filled: true,
            color: colors.on_surface_variant,
            label: &next_label,
            shortcut: None,
        },
    ) {
        result.next = true;
    }

    let elapsed = format_duration(track.position_ms);
    let total = format_duration(track.duration_ms);
    let figures = TextStyle::Figures;
    let elapsed_width = text_width(ui, figures, &elapsed);
    let total_width = text_width(ui, figures, &total);
    let figures_top = centre.min.y + 48.0;
    let elapsed_rect =
        Rect::from_min_size(pos2(centre.min.x, figures_top), vec2(elapsed_width, 16.0));
    let total_rect = Rect::from_min_size(
        pos2(centre.max.x - total_width, figures_top),
        vec2(total_width, 16.0),
    );
    let painter = ui.painter();
    for (value, slot) in [(&elapsed, elapsed_rect), (&total, total_rect)] {
        let job = text_job(
            figures,
            value,
            colors.on_surface_variant,
            slot.width(),
            1,
            Align::LEFT,
        );
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(slot.min.x, slot.center().y - galley.rect.height() * 0.5),
            galley,
            colors.on_surface_variant,
        );
    }
    let line_rect = Rect::from_min_max(
        pos2(elapsed_rect.max.x + 12.0, figures_top + 3.0),
        pos2(total_rect.min.x - 12.0, figures_top + 13.0),
    );
    let seek_text = labels.seek.replace("{title}", track.title);
    let seek = SeekSpec {
        duration_ms: track.duration_ms,
        label: &seek_text,
    };
    let progress = ui.scope_builder(UiBuilder::new().max_rect(line_rect), |ui| {
        wavy_linear_progress(
            ui,
            if track.duration_ms > 0 {
                track.position_ms as f32 / track.duration_ms as f32
            } else {
                0.0
            },
            track.playing,
            Some(seek),
        )
    });
    if let Some(progress) = progress.inner {
        result.seek = progress.seek;
    }
    let slots = [
        pos2(rect.max.x - 16.0 - 24.0, 0.0),
        pos2(rect.max.x - 16.0 - 72.0, 0.0),
        pos2(rect.max.x - 16.0 - 120.0, 0.0),
        pos2(rect.max.x - 16.0 - 168.0, 0.0),
    ];
    // The slots run from the end edge: volume, heart, queue, lyrics (DESIGN.md › Player bar).
    let volume_rect = Rect::from_center_size(pos2(slots[0].x, rect.center().y), Vec2::splat(48.0));
    let volume_labels = VolumeLabels {
        volume: labels.volume,
        muted: labels.volume_muted,
        percent: labels.volume_percent,
        mute: labels.mute,
        unmute: labels.unmute,
    };
    let volume = volume_button_at(ui, volume_rect, track.volume, track.muted, &volume_labels);
    result.volume = volume.level;
    if volume.clicked {
        let id = ui.scope_id().with("volume_popover");
        if is_popover_open(ui.ctx(), id) {
            close_popover(ui.ctx());
        } else {
            open_popover(ui.ctx(), id, volume_rect);
        }
    }
    let heart_rect = Rect::from_center_size(pos2(slots[3].x, rect.center().y), Vec2::splat(48.0));
    let heart_color = if track.liked {
        colors.primary
    } else {
        colors.on_surface_variant
    };
    let heart_label = format!(
        "{} {}",
        if track.liked {
            labels.favourite_remove
        } else {
            labels.favourite_add
        },
        shortcut("L")
    );
    if bar_icon_button(
        ui,
        BarIcon {
            rect: heart_rect,
            size: 40.0,
            symbol: Symbol::Favorite,
            filled: track.liked,
            color: heart_color,
            label: &heart_label,
            shortcut: None,
        },
    ) {
        result.like = true;
    }
    let queue_label = format!("{} {}", labels.queue, shortcut("shift+U"));
    if bar_icon_button(
        ui,
        BarIcon {
            rect: Rect::from_center_size(pos2(slots[2].x, rect.center().y), Vec2::splat(48.0)),
            size: 40.0,
            symbol: Symbol::QueueMusic,
            filled: false,
            color: colors.on_surface_variant,
            label: &queue_label,
            shortcut: None,
        },
    ) {
        result.queue = true;
    }
    let lyrics_label = format!("{} {}", labels.lyrics, shortcut("shift+L"));
    if bar_icon_button(
        ui,
        BarIcon {
            rect: Rect::from_center_size(pos2(slots[1].x, rect.center().y), Vec2::splat(48.0)),
            size: 40.0,
            symbol: Symbol::Lyrics,
            filled: false,
            color: colors.on_surface_variant,
            label: &lyrics_label,
            shortcut: None,
        },
    ) {
        result.lyrics = true;
    }
    let popover = volume_popover(
        ui,
        ui.scope_id().with("volume_popover"),
        volume_rect,
        rect.min.y,
        track.volume,
        track.muted,
        &volume_labels,
    );
    result.volume = popover.level.or(result.volume);
    result.toggle_mute = popover.toggle_mute;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Scheme;
    use crate::foundation::scheme_scope::set_app_scheme;

    fn frame(ctx: &egui::Context, input: egui::RawInput, add: impl FnMut(&mut Ui)) {
        ctx.run_ui(input, add).drop_without_applying_deltas();
    }

    #[test]
    fn durations_use_android_minutes_without_hours() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(-5_000), "0:00");
        assert_eq!(format_duration(999), "0:00");
        assert_eq!(format_duration(1_000), "0:01");
        assert_eq!(format_duration(65_400), "1:05");
        assert_eq!(format_duration(4_500_000), "75:00");
    }

    #[test]
    fn pointer_and_handle_mappings_follow_the_spec() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 44.0));
        assert_eq!(seek_fraction_from_pointer(0.0, rect), 0.0);
        assert_eq!(seek_fraction_from_pointer(100.0, rect), 0.5);
        assert_eq!(seek_fraction_from_pointer(300.0, rect), 1.0);
        assert_eq!(seek_fraction_from_pointer(-10.0, rect), 0.0);
        assert_eq!(handle_x(200.0, 0.0), 10.0);
        assert_eq!(handle_x(200.0, 1.0), 190.0);
        assert_eq!(handle_x(200.0, 0.5), 100.0);
    }

    #[test]
    fn wave_amplitude_is_flat_when_paused_or_reduced() {
        assert_eq!(wave_amplitude_target(true, false), 1.0);
        assert_eq!(wave_amplitude_target(false, false), 0.0);
        assert_eq!(wave_amplitude_target(true, true), 0.0);
    }

    #[test]
    fn play_shape_overshoots_then_settles() {
        let mut x = 0.0;
        let mut v = 0.0;
        let mut peak = 0.0_f32;
        for _ in 0..60 {
            (x, v) = play_shape_progress(x, v, true, 1.0 / 60.0);
            peak = peak.max(x);
        }
        assert!(peak > 1.05 && peak < 1.12, "peak {peak}");
        assert_eq!(x, 1.0);
        (x, v) = play_shape_progress(x, v, false, 1.0 / 60.0);
        assert!(x < 1.0 && v < 0.0);
    }

    #[test]
    fn transition_words_and_mark_follow_the_spec() {
        let words = TransitionText {
            off: "Off",
            crossfade: "Crossfade",
            smart: "Smart",
            off_body: "The next song starts when this one ends.",
            crossfade_body: "Fades each song into the next over the crossfade length.",
            smart_body: "Starts the next song as this one winds down.",
            album_body: "Songs from one album played in order still run straight into each other.",
            length_smart_body: "Smart uses this for songs that aren't analysed yet.",
        };
        assert_eq!(transition_label(TransitionMode::Smart, &words), "Smart");
        assert_eq!(transition_body(TransitionMode::Off, &words), words.off_body);
        assert_eq!(
            transition_body(TransitionMode::Crossfade, &words),
            format!("{} {}", words.crossfade_body, words.album_body)
        );
        assert_eq!(crossfade_length_label(6, "{n} seconds"), "6 seconds");
        assert_eq!(
            crossfade_length_body(TransitionMode::Smart, &words),
            Some(words.length_smart_body)
        );
        assert_eq!(crossfade_length_body(TransitionMode::Off, &words), None);
        let mark = TransitionMark {
            song_key: "a",
            at_ms: 15_000,
        };
        assert_eq!(transition_mark_fraction(Some(mark), "a", 30_000), Some(0.5));
        assert_eq!(transition_mark_fraction(Some(mark), "b", 30_000), None);
        assert_eq!(transition_mark_fraction(Some(mark), "a", 10_000), None);
    }

    #[test]
    fn controls_have_the_spec_sizes_in_a_headless_frame() {
        let ctx = egui::Context::default();
        set_app_scheme(&ctx, &Scheme::app(false));
        frame(&ctx, egui::RawInput::default(), |ui| {
            let bar = play_button(ui, false, PlaySize::Bar, false, None, true);
            assert_eq!(bar.rect.size(), Vec2::splat(48.0));
            let small = play_button(ui, false, PlaySize::Small, false, None, true);
            assert_eq!(small.rect.size(), Vec2::splat(52.0));
            let large = play_button(ui, false, PlaySize::Large, false, None, true);
            assert_eq!(large.rect.size(), Vec2::splat(56.0));
            let extra = play_button(ui, false, PlaySize::ExtraLarge, false, None, true);
            assert_eq!(extra.rect.size(), vec2(152.0, 80.0));
            let skip = skip_button(ui, Symbol::SkipNext, "Next");
            assert_eq!(skip.rect.size(), vec2(76.0, 80.0));
            let seek = seek_bar(
                ui,
                SeekBar {
                    progress: 0.25,
                    playing: false,
                    duration_ms: 100_000,
                    mark: None,
                    label: "Seek",
                },
            );
            assert_eq!(seek, SeekResponse::default());
            let times = seek_times(ui, "0:00", "1:00");
            assert_eq!(times.rect.height(), 15.0);
            let progress = crate::components::surfaces::linear_progress(ui, 0.5);
            assert_eq!(progress.rect.height(), 4.0);
            let wavy = wavy_linear_progress(ui, 0.5, false, None);
            assert!(wavy.is_none());
            let story = story_progress(ui, 0.5, &[0.75], false);
            assert_eq!(story.rect.height(), 44.0);
            let wave = now_playing_wave(ui, false, None);
            assert_eq!(wave.rect.size(), vec2(20.0, 10.0));
            let loader = loading_indicator(ui, false, 48.0);
            assert_eq!(loader.rect.size(), Vec2::splat(48.0));
        });
    }

    fn click_input(pos: Pos2, screen: Rect) -> egui::RawInput {
        use egui::Event;
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        }
    }

    fn release_input(pos: Pos2, screen: Rect) -> egui::RawInput {
        use egui::Event;
        egui::RawInput {
            screen_rect: Some(screen),
            events: vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn the_seek_hit_area_stays_centred_on_the_progress_line() {
        let ctx = egui::Context::default();
        set_app_scheme(&ctx, &Scheme::app(false));
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
        let line = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 10.0));
        let spec = SeekSpec {
            duration_ms: 200_000,
            label: "Seek",
        };
        let draw = |ui: &mut Ui| {
            ui.scope_builder(UiBuilder::new().max_rect(line), |ui| {
                wavy_linear_progress(ui, 0.5, false, Some(spec))
            })
            .inner
        };
        // Nine points above the line is outside its ten-point visual but inside the 24-point hit area.
        let at = pos2(200.0, 96.0);
        frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(at)],
                ..Default::default()
            },
            |ui| {
                let _ = draw(ui);
            },
        );
        frame(&ctx, click_input(at, screen), |ui| {
            assert_eq!(draw(ui).and_then(|response| response.scrub), Some(0.5));
        });
        let mut sought = None;
        frame(&ctx, release_input(at, screen), |ui| {
            sought = draw(ui).and_then(|response| response.seek);
        });
        assert_eq!(sought, Some(0.5));
    }

    #[test]
    fn clicking_play_and_the_seek_bar_returns_the_control_and_position() {
        let ctx = egui::Context::default();
        set_app_scheme(&ctx, &Scheme::app(false));
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
        let mut played = false;
        frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(pos2(24.0, 24.0))],
                ..Default::default()
            },
            |ui| {
                let _ = play_button(ui, false, PlaySize::Bar, false, None, true);
            },
        );
        frame(&ctx, click_input(pos2(24.0, 24.0), screen), |ui| {
            let response = play_button(ui, false, PlaySize::Bar, false, None, true);
            assert_eq!(
                response.rect,
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(48.0))
            );
        });
        frame(&ctx, release_input(pos2(24.0, 24.0), screen), |ui| {
            played = play_button(ui, false, PlaySize::Bar, false, None, true).clicked();
        });
        assert!(played);

        let spec = SeekBar {
            progress: 0.1,
            playing: false,
            duration_ms: 200_000,
            mark: None,
            label: "Seek",
        };
        frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(pos2(500.0, 22.0))],
                ..Default::default()
            },
            |ui| {
                let _ = seek_bar(ui, spec);
            },
        );
        frame(&ctx, click_input(pos2(500.0, 22.0), screen), |ui| {
            let response = seek_bar(ui, spec);
            assert_eq!(response.scrub, Some(0.5));
        });
        let mut sought = None;
        frame(&ctx, release_input(pos2(500.0, 22.0), screen), |ui| {
            sought = seek_bar(ui, spec).seek;
        });
        assert_eq!(sought, Some(0.5));
    }
}
