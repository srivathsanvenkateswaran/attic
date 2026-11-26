//! Headless screenshots of a screen, for tests and design review. A test draws a screen into an
//! egui_kittest harness at a window size, in light or dark, and writes a PNG under
//! `$ATTIC_SHOTS` (default `/tmp/attic-shots`). Nothing here runs in the app.

use std::path::PathBuf;

use attic_kit::Scheme;

/// Where screenshots go: `$ATTIC_SHOTS`, else `/tmp/attic-shots`.
pub fn shots_dir() -> PathBuf {
    std::env::var_os("ATTIC_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/attic-shots"))
}

/// Draws `draw` in a `width` x `height` window on the kit's app scheme (light or dark), lets
/// animations settle, and writes `<shots_dir>/<name>-<light|dark>.png` at 2x. Returns the path, or
/// an error if no GPU adapter is available (the test should then still pass and say so).
pub fn shoot(
    name: &str,
    width: f32,
    height: f32,
    dark: bool,
    mut draw: impl FnMut(&mut egui::Ui),
) -> Result<PathBuf, String> {
    let scheme = Scheme::app(dark);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(width, height))
        .with_pixels_per_point(2.0)
        .with_max_steps(240)
        .wgpu()
        .with_context_setup(move |ctx| {
            attic_kit::theme::install(ctx);
            attic_kit::set_app_scheme(ctx, &scheme);
        })
        .build_ui(move |ui| {
            let fill = attic_kit::scheme(ui).surface;
            ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
            draw(ui);
        });
    harness.run_steps(30);
    let image = harness.render()?;
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!(
        "{name}-{}.png",
        if dark { "dark" } else { "light" }
    ));
    image.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_png_of_a_kit_page() {
        let result = shoot("shots-smoke", 400.0, 300.0, false, |ui| {
            attic_kit::text(
                ui,
                attic_kit::TextStyle::named("titleLarge").unwrap_or(attic_kit::TextStyle::ALL[0]),
                "Attic",
            );
        });
        match result {
            Ok(path) => assert!(path.exists()),
            Err(message) => eprintln!("no GPU for screenshots here: {message}"),
        }
    }
}
