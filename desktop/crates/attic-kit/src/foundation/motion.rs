//! Expressive motion: springs the kit can drive from a frame, and the timings screens share.
//!
//! The integrator keeps one position and velocity per `Id` in `ctx.data_mut()`. A frame is split
//! into 4 ms steps, `dt` is clamped to 64 ms, and `request_repaint` is called only while the value
//! is still moving. A new target keeps the current position and velocity, so an interrupted move
//! turns round smoothly. Effects springs are critically damped; spatial springs overshoot.

use egui::{Context, Id};

const REDUCE_MOTION_ID: &str = "attic_kit::reduce_motion";

/// One spring from DESIGN.md's Motion table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    /// Damping ratio `ζ`.
    pub damping: f32,
    /// Stiffness `k`, with mass 1.
    pub stiffness: f32,
    /// Time to settle within 1%, in milliseconds.
    pub settle_ms: f32,
    /// Overshoot in percent, zero for critically damped springs.
    pub overshoot: f32,
    /// The name Android's `ExpressiveMotion` uses.
    pub name: &'static str,
}

/// Corner morphs, the heart's pop, pressed buttons.
pub const FAST_SPATIAL: Spring = Spring {
    damping: 0.6,
    stiffness: 800.0,
    settle_ms: 270.0,
    overshoot: 9.5,
    name: "fastSpatial",
};
/// The player bar, detail slides, the seek wave's amplitude.
pub const DEFAULT_SPATIAL: Spring = Spring {
    damping: 0.8,
    stiffness: 380.0,
    settle_ms: 295.0,
    overshoot: 1.5,
    name: "defaultSpatial",
};
/// Defined for larger moves; no screen uses it yet.
pub const SLOW_SPATIAL: Spring = Spring {
    damping: 0.8,
    stiffness: 200.0,
    settle_ms: 405.0,
    overshoot: 1.5,
    name: "slowSpatial",
};
/// State layers, glyph cross-fades, toggle colours, exits.
pub const FAST_EFFECTS: Spring = Spring {
    damping: 1.0,
    stiffness: 3800.0,
    settle_ms: 110.0,
    overshoot: 0.0,
    name: "fastEffects",
};
/// Most fades: row fills, top bar containers, tooltips.
pub const DEFAULT_EFFECTS: Spring = Spring {
    damping: 1.0,
    stiffness: 1600.0,
    settle_ms: 165.0,
    overshoot: 0.0,
    name: "defaultEffects",
};
/// The cover scheme moving to a new cover.
pub const SLOW_EFFECTS: Spring = Spring {
    damping: 1.0,
    stiffness: 800.0,
    settle_ms: 235.0,
    overshoot: 0.0,
    name: "slowEffects",
};
/// Now Playing, the queue and lyrics rising.
pub const OVERLAY: Spring = Spring {
    damping: 1.0,
    stiffness: 380.0,
    settle_ms: 340.0,
    overshoot: 0.0,
    name: "overlay",
};

/// The pointer resting before a tooltip appears.
pub const TOOLTIP_DELAY_MS: f32 = 600.0;
/// A cover fading in once loaded.
pub const COVER_FADE_MS: f32 = 120.0;
/// The scrollbar's fade after the last scroll or pointer visit.
pub const SCROLLBAR_FADE_MS: f32 = 1200.0;
/// One cycle of the seek and playing waves.
pub const WAVE_PERIOD_MS: f32 = 1000.0;
/// A caret's on and off time.
pub const CARET_MS: f32 = 500.0;
/// A horizontal scroller settling after the last wheel event.
pub const SCROLL_SETTLE_MS: f32 = 150.0;
/// A long player-bar artist line starts scrolling after this long.
pub const MARQUEE_DELAY_MS: f32 = 2500.0;
/// The loading screen holds its indicator back this long.
pub const LOADING_HOLD_MS: f32 = 400.0;
/// A snackbar without an action stays this long.
pub const SNACKBAR_MS: f32 = 4000.0;
/// A snackbar with an action stays this long.
pub const SNACKBAR_ACTION_MS: f32 = 10_000.0;
/// The pointer travel before a drag starts.
pub const DRAG_THRESHOLD: f32 = 4.0;
/// A physical frame longer than this is clamped so a stalled frame cannot jump.
pub const MAX_FRAME_S: f32 = 0.064;
/// The longest integration step.
pub const STEP_S: f32 = 0.004;

#[derive(Clone, Copy, Debug)]
struct SpringState {
    x: f32,
    v: f32,
    last: f64,
}

fn reduce_id() -> Id {
    Id::NULL.with(REDUCE_MOTION_ID)
}

/// Set the OS "reduce motion" flag. Spatial springs then snap to their target; fades still run.
pub fn set_reduce_motion(ctx: &Context, reduce: bool) {
    ctx.data_mut(|data| data.insert_temp(reduce_id(), reduce));
    if reduce {
        ctx.request_repaint();
    }
}

/// Whether spatial springs are replaced by their end value.
pub fn reduce_motion(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(reduce_id()))
        .unwrap_or(false)
}

/// The current value of a spring without stepping it.
pub fn spring_value(ctx: &Context, id: Id) -> f32 {
    ctx.data(|data| {
        data.get_temp::<SpringState>(id)
            .map_or(0.0, |state| state.x)
    })
}

/// Place a spring at `value` with no velocity, so the next move starts from there.
pub fn set_spring(ctx: &Context, id: Id, value: f32) {
    let now = ctx.input(|input| input.time);
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            SpringState {
                x: value,
                v: 0.0,
                last: now,
            },
        );
    });
    ctx.request_repaint();
}

/// Step a spring towards `target` for this frame and return its value.
pub fn spring(ctx: &Context, id: Id, target: f32, spec: Spring) -> f32 {
    let now = ctx.input(|input| input.time);
    let state = ctx.data(|data| data.get_temp::<SpringState>(id));
    let mut state = state.unwrap_or(SpringState {
        x: target,
        v: 0.0,
        last: now,
    });
    if spec.overshoot > 0.0 && reduce_motion(ctx) {
        state.x = target;
        state.v = 0.0;
    }
    let dt = ((now - state.last) as f32).clamp(0.0, MAX_FRAME_S);
    let steps = (dt / STEP_S).ceil() as usize;
    if steps > 0 {
        let h = dt / steps as f32;
        for _ in 0..steps {
            let acceleration = -spec.stiffness * (state.x - target)
                - 2.0 * spec.damping * spec.stiffness.sqrt() * state.v;
            state.v += acceleration * h;
            state.x += state.v * h;
        }
    }
    if (state.x - target).abs() < 0.001 && state.v.abs() < 0.01 {
        state.x = target;
        state.v = 0.0;
    }
    state.last = now;
    ctx.data_mut(|data| data.insert_temp(id, state));
    if state.x != target || state.v != 0.0 {
        ctx.request_repaint();
    }
    state.x
}

/// Drive any value with a named spring.
pub fn animate(ctx: &Context, id: Id, target: f32, spec: Spring) -> f32 {
    spring(ctx, id, target, spec)
}

/// Drive a size, position or corner with a spatial spring.
pub fn animate_spatial(ctx: &Context, id: Id, target: f32) -> f32 {
    spring(ctx, id, target, DEFAULT_SPATIAL)
}

/// Drive a colour or alpha with an effects spring.
pub fn animate_effects(ctx: &Context, id: Id, target: f32) -> f32 {
    spring(ctx, id, target, DEFAULT_EFFECTS)
}

/// Drive an alpha from 0 to 1, as a fade in or out.
pub fn animate_alpha(ctx: &Context, id: Id, visible: bool) -> f32 {
    spring(ctx, id, if visible { 1.0 } else { 0.0 }, DEFAULT_EFFECTS)
}

/// Integrate a spring at fixed steps, used by the unit tests and available to callers that keep
/// their own value outside egui's data map.
pub fn step_spring(x: f32, v: f32, target: f32, spec: Spring, dt: f32) -> (f32, f32) {
    let dt = dt.clamp(0.0, MAX_FRAME_S);
    let steps = (dt / STEP_S).ceil() as usize;
    let mut x = x;
    let mut v = v;
    if steps > 0 {
        let h = dt / steps as f32;
        for _ in 0..steps {
            let acceleration =
                -spec.stiffness * (x - target) - 2.0 * spec.damping * spec.stiffness.sqrt() * v;
            v += acceleration * h;
            x += v * h;
        }
    }
    if (x - target).abs() < 0.001 && v.abs() < 0.01 {
        (target, 0.0)
    } else {
        (x, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_tokens_match_the_motion_table() {
        for (spec, damping, stiffness, settle, overshoot) in [
            (FAST_SPATIAL, 0.6, 800.0, 270.0, 9.5),
            (DEFAULT_SPATIAL, 0.8, 380.0, 295.0, 1.5),
            (SLOW_SPATIAL, 0.8, 200.0, 405.0, 1.5),
            (FAST_EFFECTS, 1.0, 3800.0, 110.0, 0.0),
            (DEFAULT_EFFECTS, 1.0, 1600.0, 165.0, 0.0),
            (SLOW_EFFECTS, 1.0, 800.0, 235.0, 0.0),
            (OVERLAY, 1.0, 380.0, 340.0, 0.0),
        ] {
            assert_eq!(spec.damping, damping, "{}", spec.name);
            assert_eq!(spec.stiffness, stiffness, "{}", spec.name);
            assert_eq!(spec.settle_ms, settle, "{}", spec.name);
            assert_eq!(spec.overshoot, overshoot, "{}", spec.name);
        }
    }

    #[test]
    fn spatial_springs_overshoot_and_effects_do_not() {
        let mut x = 0.0;
        let mut v = 0.0;
        let mut peak: f32 = 0.0;
        for _ in 0..120 {
            (x, v) = step_spring(x, v, 1.0, FAST_SPATIAL, 1.0 / 60.0);
            peak = peak.max(x);
        }
        assert!(peak > 1.05 && peak < 1.12, "peak {peak}");
        assert_eq!(x, 1.0);
        assert_eq!(v, 0.0);
        let mut x = 0.0;
        let mut v = 0.0;
        for _ in 0..120 {
            (x, v) = step_spring(x, v, 1.0, FAST_EFFECTS, 1.0 / 60.0);
            assert!(x <= 1.0, "effects spring overshot to {x}");
        }
        assert_eq!(x, 1.0);
    }

    #[test]
    fn a_long_frame_is_clamped_and_an_interrupted_move_keeps_velocity() {
        let (x1, v1) = step_spring(0.0, 0.0, 1.0, DEFAULT_SPATIAL, 5.0);
        let (x2, v2) = step_spring(0.0, 0.0, 1.0, DEFAULT_SPATIAL, MAX_FRAME_S);
        assert_eq!(x1, x2);
        assert_eq!(v1, v2);
        let (x, v) = step_spring(0.4, 0.2, 0.0, DEFAULT_SPATIAL, 0.02);
        assert!(x != 0.4 && v != 0.2);
    }

    #[test]
    fn spring_state_lives_in_egui_data_and_rests() {
        let ctx = Context::default();
        let id = Id::NULL.with("test spring");
        set_spring(&ctx, id, 0.0);
        ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(spring_value(&ctx, id), 0.0);
        })
        .drop_without_applying_deltas();
        set_reduce_motion(&ctx, true);
        // With reduce motion a spatial spring snaps to its end value on this frame.
        ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(spring(&ctx, id, 1.0, FAST_SPATIAL), 1.0);
        })
        .drop_without_applying_deltas();
        assert_eq!(spring_value(&ctx, id), 1.0);
    }
}
