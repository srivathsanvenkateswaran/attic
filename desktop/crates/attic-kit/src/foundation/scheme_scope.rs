//! The scheme in scope, the app scheme and the animated cover scheme.
//!
//! A scheme is a `Copy` struct in egui's data map. [`set_app_scheme`] stores the app-wide scheme and
//! also hands its colours to egui's own visuals. [`with_scheme`] pushes a scheme for the duration
//! of a subtree, so a cover-scheme player bar or overlay can draw with its own roles while the rest
//! of the window keeps the app scheme.

use std::num::NonZeroU64;

use egui::{Color32, Context, Id, Ui};

use crate::color::{Hct, Scheme};
use crate::foundation::motion;
use crate::theme::{self, VisualColors};

const APP_ID: &str = "attic_kit::app_scheme";
const STACK_ID: &str = "attic_kit::scheme_stack";
const COVER_ID: &str = "attic_kit::cover_scheme";

fn app_id() -> Id {
    Id::NULL.with(APP_ID)
}

fn stack_id() -> Id {
    Id::NULL.with(STACK_ID)
}

/// Whether a scheme is dark, read from the tone of its surface.
///
/// Both the fixed app scheme and a scheme from cover art keep a surface tone far from the middle,
/// so this is stable across a scheme animation.
pub fn scheme_is_dark(scheme: &Scheme) -> bool {
    Hct::from_color(scheme.surface).tone < 50.0
}

/// Store the app scheme and apply it to egui's own widgets. Call when the theme changes.
pub fn set_app_scheme(ctx: &Context, scheme: &Scheme) {
    ctx.data_mut(|data| data.insert_temp(app_id(), *scheme));
    let dark = scheme_is_dark(scheme);
    theme::set_scheme(
        ctx,
        &VisualColors {
            dark_mode: dark,
            surface: scheme.surface,
            surface_container: scheme.surface_container,
            surface_container_high: scheme.surface_container_high,
            on_surface: scheme.on_surface,
            on_surface_variant: scheme.on_surface_variant,
            outline_variant: scheme.outline_variant,
            primary: scheme.primary,
            on_primary: scheme.on_primary,
            primary_container: scheme.primary_container,
            on_primary_container: scheme.on_primary_container,
            error: scheme.error,
            on_error: scheme.on_error,
            warning: scheme.error,
            cursor: scheme.primary,
        },
    );
    ctx.request_repaint();
}

/// The app scheme, or the fixed light scheme before the app chooses one.
pub fn app_scheme(ctx: &Context) -> Scheme {
    ctx.data(|data| data.get_temp::<Scheme>(app_id()))
        .unwrap_or_else(|| Scheme::app(false))
}

/// The scheme in scope on a context: the innermost pushed scheme, else the app scheme.
pub fn scheme_ctx(ctx: &Context) -> Scheme {
    ctx.data(|data| {
        data.get_temp::<Vec<Scheme>>(stack_id())
            .and_then(|stack| stack.last().copied())
    })
    .unwrap_or_else(|| app_scheme(ctx))
}

/// The scheme in scope for this `Ui`: the innermost pushed scheme, else the app scheme.
pub fn scheme(ui: &Ui) -> Scheme {
    scheme_ctx(ui.ctx())
}

/// Draw a subtree on another scheme. The scheme is pushed for the whole call, including every
/// nested `Ui` the closure makes, and popped on return.
pub fn with_scheme<R>(ui: &mut Ui, scheme: &Scheme, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    ctx.data_mut(|data| {
        let mut stack = data.get_temp::<Vec<Scheme>>(stack_id()).unwrap_or_default();
        stack.push(*scheme);
        data.insert_temp(stack_id(), stack);
    });
    let result = add(ui);
    ctx.data_mut(|data| {
        if let Some(mut stack) = data.get_temp::<Vec<Scheme>>(stack_id()) {
            stack.pop();
            data.insert_temp(stack_id(), stack);
        }
    });
    result
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CoverAnimation {
    seed: Color32,
    dark: bool,
    from: Scheme,
    to: Scheme,
}

fn cover_scheme(seed: Color32, dark: bool, app: &Scheme) -> Scheme {
    let mut scheme = Scheme::from_seed(seed, dark);
    // The cover scheme takes the app's error roles and scrim, as ArtScheme.kt does.
    scheme.error = app.error;
    scheme.on_error = app.on_error;
    scheme.error_container = app.error_container;
    scheme.on_error_container = app.on_error_container;
    scheme.scrim = app.scrim;
    scheme
}

/// Draw a subtree on the scheme a cover seed produces.
///
/// A new seed starts a `SLOW_EFFECTS` move: the scheme currently on screen becomes the starting
/// point and every role moves to the new value with [`Scheme::lerp`]. The same seed keeps the
/// settled scheme, so a repaint does not restart the move.
pub fn from_art<R>(ui: &mut Ui, seed: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with(COVER_ID);
    from_art_with_id(ui, id, seed, add)
}

/// [`from_art`] with an explicit id, for a window that holds more than one cover surface.
pub fn from_art_with_id<R>(
    ui: &mut Ui,
    id: Id,
    seed: Color32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let ctx = ui.ctx();
    let dark = scheme_is_dark(&scheme(ui));
    let app = app_scheme(ctx);
    let target = cover_scheme(seed, dark, &app);
    let state = ctx.data(|data| data.get_temp::<CoverAnimation>(id));
    let changed = state.is_none_or(|step| step.seed != seed || step.dark != dark);
    let step = if changed {
        let from = state.map_or(target, |step| {
            step.from.lerp(&step.to, motion::spring_value(ctx, id))
        });
        motion::set_spring(ctx, id, 0.0);
        CoverAnimation {
            seed,
            dark,
            from,
            to: target,
        }
    } else {
        state.unwrap_or(CoverAnimation {
            seed,
            dark,
            from: target,
            to: target,
        })
    };
    ctx.data_mut(|data| data.insert_temp(id, step));
    let fraction = motion::spring(ctx, id, 1.0, motion::SLOW_EFFECTS);
    let current = step.from.lerp(&step.to, fraction);
    with_scheme(ui, &current, add)
}

/// The seed of an RGBA cover, or `None` when the image has no visible colour.
///
/// A box filter reduces the image to 32 by 32. Pixels with saturation under 0.15 or lightness
/// outside 0.10 to 0.90 are dropped; the rest fill 36 hue buckets, weighted by saturation. The
/// seed is the mean RGB of the heaviest bucket, or the mean of all pixels when none passed.
pub fn cover_seed(rgba: &[u8], width: usize, height: usize) -> Option<Color32> {
    let needed = width.checked_mul(height)?.checked_mul(4)?;
    if width == 0 || height == 0 || rgba.len() != needed {
        return None;
    }
    let pixels = box_downsample(rgba, width, height, 32, 32);
    let mut buckets = [[0_f32; 4]; 36];
    let mut total = [0_u64; 3];
    let mut count = 0_u64;
    for [r, g, b] in &pixels {
        total[0] += u64::from(*r);
        total[1] += u64::from(*g);
        total[2] += u64::from(*b);
        count += 1;
        let (hue, saturation, lightness) = rgb_to_hsl(*r, *g, *b);
        if saturation < 0.15 || !(0.10..=0.90).contains(&lightness) {
            continue;
        }
        let bucket = ((hue / 10.0).floor() as usize).clamp(0, 35);
        let weight = saturation;
        buckets[bucket][0] += f32::from(*r) * weight;
        buckets[bucket][1] += f32::from(*g) * weight;
        buckets[bucket][2] += f32::from(*b) * weight;
        buckets[bucket][3] += weight;
    }
    if count == 0 {
        return None;
    }
    let mean_all = || {
        Color32::from_rgb(
            (total[0] / count) as u8,
            (total[1] / count) as u8,
            (total[2] / count) as u8,
        )
    };
    let heaviest = buckets
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[3].total_cmp(&b[3]))
        .filter(|(_, bucket)| bucket[3] > 0.0);
    match heaviest {
        Some((_, bucket)) if bucket[3] > 0.0 => {
            let channel =
                |index: usize| (bucket[index] / bucket[3]).round().clamp(0.0, 255.0) as u8;
            Some(Color32::from_rgb(channel(0), channel(1), channel(2)))
        }
        _ => Some(mean_all()),
    }
}

fn box_downsample(
    rgba: &[u8],
    width: usize,
    height: usize,
    out_w: usize,
    out_h: usize,
) -> Vec<[u8; 3]> {
    let mut out = Vec::with_capacity(out_w * out_h);
    for oy in 0..out_h {
        let y0 = oy * height / out_h;
        let y1 = ((oy + 1) * height / out_h).max(y0 + 1);
        for ox in 0..out_w {
            let x0 = ox * width / out_w;
            let x1 = ((ox + 1) * width / out_w).max(x0 + 1);
            let [mut r, mut g, mut b] = [0_u64; 3];
            let mut n = 0_u64;
            for y in y0..y1.min(height) {
                for x in x0..x1.min(width) {
                    let pixel = &rgba[(y * width + x) * 4..][..4];
                    if pixel[3] == 0 {
                        continue;
                    }
                    r += u64::from(pixel[0]);
                    g += u64::from(pixel[1]);
                    b += u64::from(pixel[2]);
                    n += 1;
                }
            }
            if let Some(n) = NonZeroU64::new(n) {
                let n = n.get();
                out.push([(r / n) as u8, (g / n) as u8, (b / n) as u8]);
            }
        }
    }
    out
}

/// Hue in degrees, saturation and lightness in 0..=1, as the seed rule uses them.
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let [r, g, b] = [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    ];
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = 0.5 * (max + min);
    let delta = max - min;
    if delta <= 0.0 {
        return (0.0, 0.0, lightness);
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (hue, saturation, lightness)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheme_round_trips_through_egui_data() {
        let ctx = Context::default();
        set_app_scheme(&ctx, &Scheme::app(true));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(scheme(ui), Scheme::app(true));
            let cover = Scheme::from_seed(Color32::from_rgb(120, 60, 30), true);
            with_scheme(ui, &cover, |ui| {
                assert_eq!(scheme(ui), cover);
                with_scheme(ui, &Scheme::app(false), |ui| {
                    assert_eq!(scheme(ui), Scheme::app(false));
                });
                assert_eq!(scheme(ui), cover);
            });
            assert_eq!(scheme(ui), Scheme::app(true));
        })
        .drop_without_applying_deltas();
        assert_eq!(app_scheme(&ctx), Scheme::app(true));
        assert_eq!(
            ctx.style_of(egui::Theme::Dark).visuals.panel_fill,
            Scheme::app(true).surface
        );
    }

    #[test]
    fn scheme_darkness_follows_the_surface_tone() {
        assert!(!scheme_is_dark(&Scheme::app(false)));
        assert!(scheme_is_dark(&Scheme::app(true)));
        assert!(scheme_is_dark(&Scheme::from_seed(
            Color32::from_rgb(20, 80, 120),
            true
        )));
        assert!(!scheme_is_dark(&Scheme::from_seed(
            Color32::from_rgb(20, 80, 120),
            false
        )));
    }

    #[test]
    fn cover_seed_uses_the_heaviest_hue_bucket() {
        // A flat red cover: the red bucket wins and its mean is red.
        let mut pixels = Vec::new();
        for _ in 0..4 {
            pixels.extend_from_slice(&[220, 30, 30, 255]);
        }
        assert_eq!(
            cover_seed(&pixels, 4, 1),
            Some(Color32::from_rgb(220, 30, 30))
        );
        // Grey has no saturation, so the mean of all pixels is the seed.
        let grey = [128, 128, 128, 255, 64, 64, 64, 255];
        assert_eq!(cover_seed(&grey, 2, 1), Some(Color32::from_rgb(96, 96, 96)));
        assert_eq!(cover_seed(&[], 0, 0), None);
        assert_eq!(cover_seed(&[1, 2, 3], 1, 1), None);
        assert_eq!(cover_seed(&[0, 0, 0, 0], 1, 1), None);
    }

    #[test]
    fn hue_conversion_places_the_primaries() {
        let (red, _, _) = rgb_to_hsl(255, 0, 0);
        let (green, _, _) = rgb_to_hsl(0, 255, 0);
        let (blue, _, _) = rgb_to_hsl(0, 0, 255);
        assert!(red.abs() < 0.01 || (red - 360.0).abs() < 0.01);
        assert!((green - 120.0).abs() < 0.01);
        assert!((blue - 240.0).abs() < 0.01);
    }
}
