//! Repaint policy: idle costs no frames, playback ticks four times a second, and anything on a
//! timer (a snackbar) asks for exactly the next frame it needs.

use std::time::{Duration, Instant};

use super::AtticApp;

const PLAYBACK_TICK: Duration = Duration::from_millis(250);

/// Schedules the next repaint. Service events call `ctx.request_repaint()` immediately elsewhere.
pub fn tick(app: &mut AtticApp, ctx: &egui::Context) {
    let playing = app.services.player.state().playing;
    if playing && app.last_progress_repaint.elapsed() >= PLAYBACK_TICK {
        app.last_progress_repaint = Instant::now();
        ctx.request_repaint_after(PLAYBACK_TICK);
    }
    if !app.router.snackbars.is_empty() {
        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_tick_is_a_quarter_second() {
        assert_eq!(PLAYBACK_TICK, Duration::from_millis(250));
    }
}
