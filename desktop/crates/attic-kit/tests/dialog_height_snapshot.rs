//! A tall dialog in a small window, rendered for design review and checked against the window.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use attic_kit::components::surfaces::{DialogHead, DialogOpts, dialog, dialog_layout};
use attic_kit::{Scheme, TextStyle, install, set_app_scheme, text};
use egui::{Id, Rect, vec2};

fn shots_dir() -> PathBuf {
    std::env::var_os("ATTIC_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/attic-shots"))
}

#[test]
fn a_dialog_with_forty_rows_stays_inside_960_by_640() {
    let scheme = Scheme::app(false);
    let geometry = Arc::new(Mutex::new(None));
    let captured = geometry.clone();
    let mut harness = egui_kittest::Harness::builder()
        .with_size(vec2(960.0, 640.0))
        .with_pixels_per_point(2.0)
        .with_max_steps(240)
        .wgpu()
        .with_context_setup(move |ctx| {
            install(ctx);
            set_app_scheme(ctx, &scheme);
        })
        .build_ui(move |ui| {
            let fill = attic_kit::scheme(ui).surface;
            ui.painter().rect_filled(ui.max_rect(), 0.0, fill);
            let opts = DialogOpts {
                width: 400.0,
                body: Some("Pick a playlist"),
                content_height: Some(40.0 * 56.0),
                ..DialogOpts::default()
            };
            let head = DialogHead::Title("Add to playlist");
            *captured.lock().expect("geometry lock") = Some(dialog_layout(ui, &opts, &head));
            dialog(
                ui,
                Id::NULL.with("forty row dialog"),
                opts,
                head,
                |ui| {
                    for index in 0..40 {
                        text(ui, TextStyle::BodyLarge, format!("Playlist {index}"));
                    }
                },
                |_| {},
            );
        });
    harness.run_steps(30);

    let (surface, content): (Rect, Rect) = *geometry
        .lock()
        .expect("geometry lock")
        .as_ref()
        .expect("dialog drew");
    assert!(surface.min.y >= 48.0 - 1.0, "{surface:?}");
    assert!(surface.max.y <= 640.0 - 48.0 + 1.0, "{surface:?}");
    assert!(content.height() < 40.0 * 56.0, "{content:?}");
    assert!(
        content.max.y <= surface.max.y - 24.0 - 40.0 + 1.0,
        "{content:?}"
    );

    let path = shots_dir().join("dialog-forty-rows-960x640-light.png");
    match harness.render() {
        Ok(image) => {
            std::fs::create_dir_all(shots_dir()).expect("shot directory");
            image.save(&path).expect("save shot");
        }
        Err(message) => eprintln!("no GPU for dialog screenshots here: {message}"),
    }
}
