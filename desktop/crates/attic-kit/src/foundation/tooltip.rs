//! Tooltips and platform shortcut labels.
//!
//! A tooltip appears after the pointer has rested on a component for 600 ms, or 600 ms after it
//! took keyboard focus. It fades in on `DEFAULT_EFFECTS` and goes as soon as the pointer leaves, a
//! button is pressed or a key is typed. It never takes the pointer.

use std::time::Duration;

use egui::{Align, Align2, Area, Color32, Event, Order, Pos2, Rect, Response, Vec2};

use crate::foundation::elevation::Elevation;
use crate::foundation::focus::keyboard_focus;
use crate::foundation::motion::TOOLTIP_DELAY_MS;
use crate::foundation::text::{TextStyle, paint_text, text_job};
use crate::space::Os;

#[derive(Clone, Copy, Debug, Default)]
struct TipState {
    /// Input time when the pointer or keyboard focus began resting, in seconds.
    since: Option<f64>,
}

/// The tooltip delay rule, as a pure function of two times in milliseconds.
pub fn tooltip_visible(rest_ms: f32, delay_ms: f32) -> bool {
    rest_ms >= delay_ms
}

/// Where a tooltip's top-left corner goes: 8 below the visual and centred, above it when there is
/// no room below, and always 8 inside the window.
pub fn tooltip_position(anchor: Rect, size: Vec2, window: Rect) -> Pos2 {
    let mut pos = Pos2::new(anchor.center().x - size.x * 0.5, anchor.max.y + 8.0);
    if pos.y + size.y > window.max.y - 8.0 {
        pos.y = anchor.min.y - 8.0 - size.y;
    }
    pos.x = pos.x.clamp(window.min.x + 8.0, window.max.x - 8.0 - size.x);
    pos.y = pos.y.clamp(window.min.y + 8.0, window.max.y - 8.0 - size.y);
    pos
}

/// The modifier prefix for a command shortcut: `⌘` on macOS, `Ctrl+` elsewhere.
pub fn platform_modifier() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    }
}

/// A platform shortcut label, e.g. `⌘F` on macOS and `Ctrl+F` elsewhere.
pub fn command_shortcut(key: &str) -> String {
    shortcut(key)
}

/// [`command_shortcut`], under a shorter name for menu items and status updates.
pub fn shortcut(key: &str) -> String {
    shortcut_for(key, Os::current())
}

/// Formats an accelerator — muda's `CmdOrCtrl+…` spelling or the app's `shift+P` — for `os`.
/// Modifiers come out as Ctrl, Shift, Alt, the system's main modifier, then the key.
pub fn shortcut_for(raw: &str, os: Os) -> String {
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut primary = false;
    let mut key = None;
    for token in raw.split('+') {
        let trimmed = token.trim();
        let name = trimmed.to_ascii_lowercase();
        match name.as_str() {
            "cmdorctrl" | "cmd" | "command" | "mod" => primary = true,
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" | "option" => alt = true,
            "" => {}
            _ => key = Some(trimmed),
        }
    }
    let key = key.map(named_key).unwrap_or("+");
    // App shortcuts written without a modifier ("S", "shift+P") imply ⌘/Ctrl. Keys that name
    // themselves, like F11 and Escape, stand alone.
    if !ctrl && !primary && !is_bare_key(key) {
        primary = true;
    }
    let mut label = String::new();
    match os {
        Os::Macos => {
            if ctrl {
                label.push('⌃');
            }
            if shift {
                label.push('⇧');
            }
            if alt {
                label.push('⌥');
            }
            if primary {
                label.push('⌘');
            }
            label.push_str(key);
        }
        Os::Windows | Os::Linux => {
            if ctrl || primary {
                label.push_str("Ctrl+");
            }
            if shift {
                label.push_str("Shift+");
            }
            if alt {
                label.push_str("Alt+");
            }
            label.push_str(key);
        }
    }
    label
}

fn named_key(key: &str) -> &str {
    match key.to_ascii_lowercase().as_str() {
        "right" => "→",
        "left" => "←",
        "up" => "↑",
        "down" => "↓",
        "-" => "−",
        "plus" => "+",
        _ => key,
    }
}

fn is_bare_key(key: &str) -> bool {
    matches!(
        key.to_ascii_lowercase().as_str(),
        "escape" | "space" | "enter" | "tab" | "delete" | "backspace" | "home" | "end"
    ) || (key.len() > 1
        && key.to_ascii_lowercase().starts_with('f')
        && key[1..].chars().all(|ch| ch.is_ascii_digit()))
}

/// Show a tooltip for `response`, or nothing until the pointer or keyboard has rested.
pub fn tooltip(response: &Response, text: &str, shortcut: Option<&str>) {
    let ctx = response.ctx.clone();
    let id = response.id.with("tooltip");
    let now = ctx.input(|input| input.time);
    let active = response.hovered() || (response.has_focus() && keyboard_focus(&ctx));
    let interrupted = ctx.input(|input| {
        input.pointer.delta().length() > 0.1
            || input.pointer.primary_clicked()
            || input
                .events
                .iter()
                .any(|event| matches!(event, Event::Key { pressed: true, .. }))
    });
    let mut state = ctx
        .data(|data| data.get_temp::<TipState>(id))
        .unwrap_or_default();
    state.since = if active && !interrupted {
        Some(state.since.unwrap_or(now))
    } else {
        None
    };
    ctx.data_mut(|data| data.insert_temp(id, state));
    let Some(since) = state.since else {
        return;
    };
    let rest_ms = ((now - since) * 1000.0).max(0.0) as f32;
    if !tooltip_visible(rest_ms, TOOLTIP_DELAY_MS) {
        ctx.request_repaint_after(Duration::from_secs_f32(
            (TOOLTIP_DELAY_MS - rest_ms).max(0.0) / 1000.0,
        ));
        return;
    }

    let colors = crate::foundation::scheme_scope::scheme_ctx(&ctx);
    let text_color = colors.inverse_on_surface;
    let label = text_job(
        TextStyle::BodySmall,
        text,
        text_color,
        320.0,
        usize::MAX,
        Align::LEFT,
    );
    let measuring = egui::Painter::new(ctx.clone(), response.layer_id, response.rect);
    let galley = measuring.layout_job(label.clone());
    let mut width = galley.rect.width() + 16.0;
    let shortcut_job = shortcut.map(|key| {
        text_job(
            TextStyle::BodySmall,
            key,
            Color32::from_rgba_unmultiplied(
                text_color.r(),
                text_color.g(),
                text_color.b(),
                (f32::from(text_color.a()) * 0.7).round() as u8,
            ),
            f32::INFINITY,
            1,
            Align::LEFT,
        )
    });
    if let Some(job) = &shortcut_job {
        width += measuring.layout_job(job.clone()).rect.width() + 8.0;
    }
    width = width.min(320.0);
    let height = galley.rect.height() + 8.0;
    let size = Vec2::new(width, height);
    let pos = tooltip_position(response.rect, size, ctx.viewport_rect());

    let area_id = id.with("area");
    Area::new(area_id)
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(pos)
        .show(&ctx, |ui| {
            let rect = Rect::from_min_size(pos, size);
            let corners = egui::CornerRadius::same(4);
            crate::foundation::elevation::paint_elevation(
                ui.painter(),
                rect,
                corners,
                Elevation::Level2,
            );
            ui.painter()
                .rect_filled(rect, corners, colors.inverse_surface);
            let text_rect = Rect::from_min_size(
                pos + Vec2::new(8.0, 4.0),
                Vec2::new(width - 16.0, height - 8.0),
            );
            paint_text(ui, text_rect, label, Align2::LEFT_CENTER, None);
            if let Some(job) = shortcut_job {
                let sw = ui.painter().layout_job(job.clone()).rect.width();
                let srect = Rect::from_min_size(
                    pos2_right(text_rect, sw, width),
                    Vec2::new(sw, height - 8.0),
                );
                paint_text(ui, srect, job, Align2::LEFT_CENTER, None);
            }
        });
}

fn pos2_right(text_rect: Rect, width: f32, _total: f32) -> Pos2 {
    Pos2::new(text_rect.max.x - width, text_rect.min.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_delay_is_a_pure_function_of_time() {
        assert!(!tooltip_visible(599.0, TOOLTIP_DELAY_MS));
        assert!(tooltip_visible(600.0, TOOLTIP_DELAY_MS));
        assert!(tooltip_visible(1_000.0, TOOLTIP_DELAY_MS));
        assert_eq!(TOOLTIP_DELAY_MS, 600.0);
    }

    #[test]
    fn tooltip_is_centred_below_and_flips_above() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let anchor = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(40.0, 40.0));
        let size = Vec2::new(100.0, 30.0);
        assert_eq!(
            tooltip_position(anchor, size, window),
            Pos2::new(70.0, 148.0)
        );
        let low = Rect::from_min_size(Pos2::new(100.0, 760.0), Vec2::new(40.0, 40.0));
        assert_eq!(tooltip_position(low, size, window), Pos2::new(70.0, 722.0));
    }

    #[test]
    fn tooltip_stays_eight_points_inside_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0));
        let anchor = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(10.0, 10.0));
        let pos = tooltip_position(anchor, Vec2::new(100.0, 30.0), window);
        assert!(pos.x >= 8.0 && pos.x + 100.0 <= window.max.x - 8.0);
        assert!(pos.y >= 8.0 && pos.y + 30.0 <= window.max.y - 8.0);
    }

    #[test]
    fn shortcuts_use_the_platform_modifier() {
        let expected = if cfg!(target_os = "macos") {
            "⌘F"
        } else {
            "Ctrl+F"
        };
        assert_eq!(command_shortcut("F"), expected);
        assert_eq!(
            platform_modifier(),
            if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Ctrl+"
            }
        );
    }

    #[test]
    fn accelerator_labels_are_built_for_each_platform() {
        let cases = [
            ("CmdOrCtrl+R", "⌘R", "Ctrl+R"),
            ("Shift+CmdOrCtrl+Z", "⇧⌘Z", "Ctrl+Shift+Z"),
            ("Alt+CmdOrCtrl+Down", "⌥⌘↓", "Ctrl+Alt+↓"),
            ("Shift+CmdOrCtrl+M", "⇧⌘M", "Ctrl+Shift+M"),
            ("Shift+CmdOrCtrl+Right", "⇧⌘→", "Ctrl+Shift+→"),
            ("Ctrl+CmdOrCtrl+F", "⌃⌘F", "Ctrl+F"),
            ("CmdOrCtrl++", "⌘+", "Ctrl++"),
            ("CmdOrCtrl+-", "⌘−", "Ctrl+−"),
            ("F11", "F11", "F11"),
            ("alt+↓", "⌥⌘↓", "Ctrl+Alt+↓"),
        ];
        for (raw, mac, other) in cases {
            assert_eq!(shortcut_for(raw, Os::Macos), mac, "{raw}");
            assert_eq!(shortcut_for(raw, Os::Windows), other, "{raw}");
            assert_eq!(shortcut_for(raw, Os::Linux), other, "{raw}");
        }
    }
}
