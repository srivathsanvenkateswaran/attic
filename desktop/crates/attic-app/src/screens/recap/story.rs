//! The Recap story: one card at a time on a timer, in a phone-sized frame over a scrim.

use attic_kit::shapes::fast_out_slow_in;
use attic_kit::{
    ButtonOpts, ButtonSize, ButtonVariant, DEFAULT_SPATIAL, IconButtonOpts, Symbol, TextStyle,
    animate, button, from_art, icon_button, scheme, scheme_is_dark, space, story_progress,
    text_job,
};
use egui::{
    Align, Color32, Key, PointerButton, Pos2, Rect, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};

use super::cards::{card_seed, draw_card};
use crate::model::recap::{CardContent, StoryModel};
use crate::screens::Covers;

/// What a person did in the story.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryIntent {
    /// Esc or the close button.
    Close,
    /// Right half of the card, the sliver or →.
    Next,
    /// Left half of the card or ←.
    Previous,
    /// Write the current card to a PNG.
    Save,
    /// Copy the current card's PNG.
    Copy,
}

/// Only visual state, owned by the shell and passed back each frame.
#[derive(Debug, Clone)]
pub struct StoryViewState {
    /// How long the current card has been on screen.
    pub elapsed_ms: f32,
    /// True while Space or a long pointer press holds the card.
    pub held: bool,
    /// A message the shell wants shown in the story.
    pub message: Option<String>,
    /// True while a save or copy is in progress: the timer waits and requests are ignored.
    pub busy: bool,
    pointer_down_at: Option<f64>,
    pointer_down_pos: Option<Pos2>,
    suppress_click: bool,
    last_time: Option<f64>,
}

impl Default for StoryViewState {
    fn default() -> Self {
        Self {
            elapsed_ms: 0.0,
            held: false,
            message: None,
            busy: false,
            pointer_down_at: None,
            pointer_down_pos: None,
            suppress_click: false,
            last_time: None,
        }
    }
}

impl StoryViewState {
    /// Start a card at the beginning of its time.
    pub fn reset(&mut self) {
        self.elapsed_ms = 0.0;
        self.pointer_down_at = None;
        self.pointer_down_pos = None;
        self.suppress_click = false;
    }
}

fn advance(model: &StoryModel, state: &mut StoryViewState, intents: &mut Vec<StoryIntent>) {
    if model.index + 1 < model.pages.len() {
        intents.push(StoryIntent::Next);
        state.reset();
    } else {
        intents.push(StoryIntent::Close);
    }
}

fn previous(model: &StoryModel, state: &mut StoryViewState, intents: &mut Vec<StoryIntent>) {
    if model.index > 0 {
        intents.push(StoryIntent::Previous);
        state.reset();
    }
}

/// Text in a kit style at an exact rect. Galleys are painted at the computed position so the
/// text starts where the layout says, not in the centre of a `ui.put` child layout.
fn put(
    ui: &mut Ui,
    rect: Rect,
    style: TextStyle,
    text: &str,
    color: Color32,
    max_lines: usize,
    center: bool,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let job = text_job(style, text, color, rect.width(), max_lines, Align::LEFT);
    let galley = ui.painter().layout_job(job);
    let y = if center {
        rect.center().y - galley.rect.height() * 0.5
    } else {
        rect.min.y
    };
    ui.painter().galley(pos2(rect.min.x, y), galley, color);
}

/// The phone frame: as tall as the window allows below the title strip. The overlay `Area` shrinks
/// to what its contents allocate, so the frame comes from the viewport, not the area's last size.
fn frame_rect(ui: &Ui) -> Rect {
    let full = ui.ctx().viewport_rect();
    let height = (full.height() - space::title_strip()).max(0.0);
    let width = height * 411.0 / 914.0;
    Rect::from_center_size(
        pos2(
            full.center().x,
            full.min.y + space::title_strip() + height * 0.5,
        ),
        vec2(width, height),
    )
}

/// The minutes figure while it counts up. The share image passes `None` and gets the total.
fn shown_figure(content: &CardContent, elapsed_ms: f32) -> Option<String> {
    let CardContent::Minutes(minutes) = content else {
        return None;
    };
    let total: i64 = minutes
        .figure
        .chars()
        .filter(|ch| ch.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    let t = (elapsed_ms / 1600.0).clamp(0.0, 1.0);
    let value = (total as f32 * fast_out_slow_in(t)).round() as i64;
    let grouped = value.to_string();
    let mut out = String::with_capacity(grouped.len() + grouped.len() / 3);
    for (at, ch) in grouped.chars().enumerate() {
        if at > 0 && (grouped.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    Some(out)
}

/// Draw the story overlay. The shell owns `state`; it resets `elapsed_ms` when the model's card
/// changes from outside the story.
pub fn show_story(
    ui: &mut Ui,
    model: &StoryModel,
    covers: &dyn Covers,
    state: &mut StoryViewState,
) -> Vec<StoryIntent> {
    let mut intents = Vec::new();
    let frame = frame_rect(ui);
    // Keep the overlay area at window height; the cards are placed by rect and do not grow it.
    ui.allocate_space(Vec2::new(
        0.0,
        (ui.ctx().viewport_rect().height() - space::title_strip()).max(0.0),
    ));
    let Some(page) = model.current() else {
        return intents;
    };
    let seed = card_seed(&page.content, covers);
    let period = model.period_label.clone();

    let input = |ui: &Ui| {
        ui.input(|i| {
            (
                i.time,
                i.key_down(Key::Space),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowLeft),
                i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::S),
                i.modifiers.command && i.key_pressed(Key::C),
            )
        })
    };
    let (now, space_held, escape, right, left, save_key, copy_key) = input(ui);
    let dt_ms = state
        .last_time
        .map(|last| ((now - last).max(0.0) * 1000.0) as f32)
        .unwrap_or(0.0);
    state.last_time = Some(now);
    if escape {
        intents.push(StoryIntent::Close);
    }
    if save_key && !state.busy {
        intents.push(StoryIntent::Save);
    }
    if copy_key && !state.busy {
        intents.push(StoryIntent::Copy);
    }

    from_art(ui, seed, |ui| {
        let colors = scheme(ui);
        let ground = if scheme_is_dark(&colors) {
            colors.surface_container_lowest
        } else {
            colors.surface_container
        };
        ui.painter()
            .rect_filled(ui.ctx().viewport_rect(), 0.0, ground);

        let mut body = ui.new_child(UiBuilder::new().max_rect(frame));
        body.spacing_mut().item_spacing = Vec2::ZERO;
        let colors = scheme(&body);

        // Close, title over the period, and the position.
        let bar_rect = Rect::from_min_size(frame.min, vec2(frame.width(), 64.0));
        let mut bar = body.new_child(UiBuilder::new().max_rect(bar_rect));
        bar.spacing_mut().item_spacing = Vec2::ZERO;
        if icon_button(
            &mut bar,
            Symbol::Close,
            &model.close_label,
            IconButtonOpts {
                dense: true,
                ..Default::default()
            },
        )
        .clicked()
        {
            intents.push(StoryIntent::Close);
        }
        let text_start = bar_rect.min.x + 56.0;
        put(
            &mut body,
            Rect::from_min_size(
                pos2(text_start, bar_rect.min.y + 12.0),
                vec2(frame.width() - 160.0, 16.0),
            ),
            TextStyle::LabelMedium,
            &model.title,
            colors.on_surface_variant,
            1,
            false,
        );
        put(
            &mut body,
            Rect::from_min_size(
                pos2(text_start, bar_rect.min.y + 30.0),
                vec2(frame.width() - 160.0, 20.0),
            ),
            TextStyle::TitleSmall,
            &period,
            colors.on_surface,
            1,
            false,
        );
        put(
            &mut body,
            Rect::from_min_size(
                pos2(frame.max.x - 16.0 - 60.0, bar_rect.min.y + 22.0),
                vec2(60.0, 20.0),
            ),
            TextStyle::LabelLarge,
            &model.position,
            colors.on_surface_variant,
            1,
            false,
        );

        let row_w = frame.width() - 48.0;
        let button_size = if row_w >= 280.0 {
            ButtonSize::Medium
        } else {
            ButtonSize::Small
        };
        let button_h = if row_w >= 280.0 { 56.0 } else { 40.0 };
        let message_room = if button_h == 40.0 { 72.0 } else { 80.0 };
        let area_top = frame.min.y + 64.0 + 6.0;
        let area_h =
            (frame.height() - 64.0 - 6.0 - 8.0 - 44.0 - 8.0 - button_h - 8.0 - message_room)
                .max(0.0);
        let card_w = (frame.width() - 88.0).min(area_h * 9.0 / 16.0).max(0.0);
        let card_h = card_w * 16.0 / 9.0;
        let row_w_total = card_w + 8.0 + 40.0;
        let card_center = pos2(
            frame.center().x - row_w_total * 0.5 + card_w * 0.5,
            area_top + area_h * 0.5,
        );

        // Pointer hold: a press that lasts 300 ms pauses the card and does not count as a tap.
        let pointer = ui.input(|i| {
            (
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.hover_pos(),
            )
        });
        let provisional = Rect::from_center_size(card_center, vec2(card_w, card_h));
        if pointer.0
            && state.pointer_down_at.is_none()
            && pointer.1.is_some_and(|at| provisional.contains(at))
        {
            state.pointer_down_at = Some(now);
            state.pointer_down_pos = pointer.1;
            state.suppress_click = false;
        }
        let held_pointer = state
            .pointer_down_at
            .is_some_and(|start| now - start >= 0.3);
        if !pointer.0 && state.pointer_down_at.is_some() {
            state.suppress_click = held_pointer;
            state.pointer_down_at = None;
            state.pointer_down_pos = None;
        }
        state.held = space_held || held_pointer;

        if !state.held && !state.busy {
            state.elapsed_ms += dt_ms;
            if state.elapsed_ms >= model.card_ms as f32 {
                if model.index + 1 < model.pages.len() {
                    state.elapsed_ms = 0.0;
                    intents.push(StoryIntent::Next);
                } else {
                    state.elapsed_ms = model.card_ms as f32;
                }
            }
        }
        if right {
            advance(model, state, &mut intents);
        }
        if left {
            previous(model, state, &mut intents);
        }

        let hold_t = animate(
            ui.ctx(),
            ui.scope_id().with("attic_recap_story_hold"),
            f32::from(state.held),
            DEFAULT_SPATIAL,
        )
        .clamp(0.0, 1.0);
        let scale = 1.0 - 0.07 * hold_t;
        let radius = (1.0 - hold_t) * (28.0 * card_w / 360.0) + hold_t * 40.0;
        let card_rect = Rect::from_center_size(card_center, vec2(card_w * scale, card_h * scale));
        let card_response = ui.interact(
            card_rect,
            ui.scope_id().with("attic_recap_story_card"),
            Sense::click(),
        );
        let figure = shown_figure(&page.content.content, state.elapsed_ms);
        let mut card_ui = ui.new_child(UiBuilder::new().max_rect(card_rect));
        card_ui.spacing_mut().item_spacing = Vec2::ZERO;
        draw_card(
            &mut card_ui,
            &page.content,
            covers,
            card_rect,
            attic_kit::CornerRadii::same(radius),
            figure.as_deref(),
        );
        if card_response.clicked() && !state.suppress_click {
            let at = state
                .pointer_down_pos
                .unwrap_or_else(|| card_response.rect.center());
            if at.x < card_rect.center().x {
                previous(model, state, &mut intents);
            } else {
                advance(model, state, &mut intents);
            }
        }

        let sliver_rect = Rect::from_min_size(
            pos2(card_center.x + card_w * 0.5 + 8.0, card_rect.min.y),
            vec2(40.0, card_h * (1.0 - 0.07 * hold_t)),
        );
        let sliver_response = ui.interact(
            sliver_rect,
            ui.scope_id().with("attic_recap_story_sliver"),
            Sense::click(),
        );
        ui.scope_builder(UiBuilder::new().max_rect(sliver_rect), |ui| {
            ui.set_clip_rect(sliver_rect);
            if let Some(next) = model.pages.get(model.index + 1) {
                let full = Rect::from_min_size(
                    pos2(sliver_rect.min.x, card_rect.min.y),
                    vec2(card_w, card_h),
                );
                draw_card(
                    ui,
                    &next.content,
                    covers,
                    full,
                    attic_kit::CornerRadii::same(28.0 * card_w / 360.0),
                    None,
                );
            }
        });
        if sliver_response.clicked() && !state.suppress_click {
            advance(model, state, &mut intents);
        }

        let progress_rect = Rect::from_min_size(
            pos2(frame.min.x + 24.0, sliver_rect.max.y + 8.0),
            vec2(row_w, 44.0),
        );
        let count = model.pages.len().max(1);
        let stops: Vec<f32> = (1..count).map(|i| i as f32 / count as f32).collect();
        let fraction = ((model.index as f32 + state.elapsed_ms / model.card_ms.max(1) as f32)
            / count as f32)
            .clamp(0.0, 1.0);
        ui.scope_builder(UiBuilder::new().max_rect(progress_rect), |ui| {
            story_progress(ui, fraction, &stops, !state.held);
        });

        let buttons_top = progress_rect.max.y + 8.0;
        let gap = 8.0;
        let each = (row_w - gap) * 0.5;
        let glyphs = row_w >= 344.0;
        let save_rect =
            Rect::from_min_size(pos2(frame.min.x + 24.0, buttons_top), vec2(each, button_h));
        let copy_rect = Rect::from_min_size(
            pos2(save_rect.max.x + gap, buttons_top),
            vec2(each, button_h),
        );
        let save = |ui: &mut Ui| {
            button(
                ui,
                &model.save_label,
                ButtonOpts {
                    variant: ButtonVariant::Tonal,
                    size: button_size,
                    leading: glyphs.then_some(Symbol::Download),
                    leading_filled: false,
                    fill_width: true,
                    ..Default::default()
                },
            )
        };
        ui.scope_builder(UiBuilder::new().max_rect(save_rect), |ui| {
            if save(ui).clicked() && !state.busy {
                intents.push(StoryIntent::Save);
            }
        });
        ui.scope_builder(UiBuilder::new().max_rect(copy_rect), |ui| {
            if button(
                ui,
                &model.copy_label,
                ButtonOpts {
                    size: button_size,
                    leading: glyphs.then_some(Symbol::IosShare),
                    leading_filled: false,
                    fill_width: true,
                    ..Default::default()
                },
            )
            .clicked()
                && !state.busy
            {
                intents.push(StoryIntent::Copy);
            }
        });

        if let Some(message) = &state.message {
            let rect = Rect::from_center_size(
                pos2(frame.center().x, frame.max.y - 24.0),
                vec2((frame.width() - 48.0).min(400.0), 40.0),
            );
            ui.painter().rect_filled(rect, 20.0, colors.inverse_surface);
            put(
                ui,
                rect,
                TextStyle::BodyMedium,
                message,
                colors.inverse_on_surface,
                1,
                true,
            );
        }
    });

    intents
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::NoCovers;
    use crate::screens::recap::test_data;

    fn ctx() -> egui::Context {
        let context = egui::Context::default();
        attic_kit::theme::install(&context);
        context
    }

    fn key(key: Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    fn run(
        context: &egui::Context,
        model: &StoryModel,
        state: &mut StoryViewState,
        events: Vec<egui::Event>,
        time: f64,
        size: Vec2,
    ) -> Vec<StoryIntent> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            time: Some(time),
            ..Default::default()
        };
        let mut intents = Vec::new();
        context
            .run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    intents.extend(show_story(ui, model, &NoCovers, state));
                });
            })
            .drop_without_applying_deltas();
        intents
    }

    #[test]
    fn draws_the_story_at_both_sizes_without_panicking() {
        let context = ctx();
        let model = test_data::story();
        for size in [vec2(1280.0, 800.0), vec2(960.0, 640.0)] {
            let mut state = StoryViewState::default();
            assert!(run(&context, &model, &mut state, Vec::new(), 0.0, size).is_empty());
        }
    }

    #[test]
    fn arrows_and_escape_advance_step_back_and_close() {
        let context = ctx();
        let mut model = test_data::story();
        model.index = 2;
        let mut state = StoryViewState::default();
        let size = vec2(1280.0, 800.0);

        assert!(
            run(
                &context,
                &model,
                &mut state,
                vec![key(Key::ArrowRight, true, egui::Modifiers::NONE)],
                0.0,
                size
            )
            .contains(&StoryIntent::Next)
        );
        assert!(
            run(
                &context,
                &model,
                &mut state,
                vec![key(Key::ArrowLeft, true, egui::Modifiers::NONE)],
                0.1,
                size
            )
            .contains(&StoryIntent::Previous)
        );
        assert!(
            run(
                &context,
                &model,
                &mut state,
                vec![key(Key::Escape, true, egui::Modifiers::NONE)],
                0.2,
                size
            )
            .contains(&StoryIntent::Close)
        );

        model.index = model.pages.len().saturating_sub(1);
        assert!(
            run(
                &context,
                &model,
                &mut state,
                vec![key(Key::ArrowRight, true, egui::Modifiers::NONE)],
                0.3,
                size
            )
            .contains(&StoryIntent::Close)
        );
    }

    #[test]
    fn holding_space_pauses_the_timer() {
        let context = ctx();
        let model = test_data::story();
        let mut state = StoryViewState::default();
        let size = vec2(1280.0, 800.0);

        run(&context, &model, &mut state, Vec::new(), 0.0, size);
        run(&context, &model, &mut state, Vec::new(), 0.02, size);
        assert!(state.elapsed_ms > 0.0, "timer did not start");

        run(
            &context,
            &model,
            &mut state,
            vec![key(Key::Space, true, egui::Modifiers::NONE)],
            0.03,
            size,
        );
        assert!(state.held);
        let held_at = state.elapsed_ms;
        let intents = run(&context, &model, &mut state, Vec::new(), 1.0, size);
        assert_eq!(held_at, state.elapsed_ms, "timer advanced while held");
        assert!(intents.is_empty(), "a held card did not advance");

        run(
            &context,
            &model,
            &mut state,
            vec![key(Key::Space, false, egui::Modifiers::NONE)],
            1.01,
            size,
        );
        run(&context, &model, &mut state, Vec::new(), 1.05, size);
        assert!(!state.held);
        assert!(state.elapsed_ms > held_at, "timer did not resume");
    }

    #[test]
    fn save_and_copy_keys_report_only_when_idle() {
        let context = ctx();
        let model = test_data::story();
        let mut state = StoryViewState::default();
        let size = vec2(1280.0, 800.0);
        let command = egui::Modifiers {
            command: true,
            ..Default::default()
        };
        let shift_command = egui::Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };

        run(
            &context,
            &model,
            &mut state,
            vec![egui::Event::ModifiersChanged(shift_command)],
            -0.1,
            size,
        );
        let mut seen = run(
            &context,
            &model,
            &mut state,
            vec![key(Key::S, true, shift_command)],
            0.0,
            size,
        );
        run(
            &context,
            &model,
            &mut state,
            vec![key(Key::S, false, shift_command)],
            0.01,
            size,
        );
        run(
            &context,
            &model,
            &mut state,
            vec![egui::Event::ModifiersChanged(command)],
            0.02,
            size,
        );
        seen.extend(run(
            &context,
            &model,
            &mut state,
            vec![key(Key::C, true, command)],
            0.03,
            size,
        ));
        assert!(seen.contains(&StoryIntent::Save), "intents: {seen:?}");
        assert!(seen.contains(&StoryIntent::Copy), "intents: {seen:?}");

        run(
            &context,
            &model,
            &mut state,
            vec![key(Key::C, false, command)],
            0.04,
            size,
        );
        state.busy = true;
        let intents = run(
            &context,
            &model,
            &mut state,
            vec![key(Key::C, true, command)],
            0.05,
            size,
        );
        assert!(intents.is_empty(), "a busy story accepted another request");
    }
}
