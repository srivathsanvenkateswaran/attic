//! Port of ui/expressive/ExpressiveTheme.kt: font installation and egui style basics.
//!
//! Colours are deliberately not set here. [`set_scheme`] takes plain `Color32` values so the
//! colour module can feed a scheme in without this crate depending on it.

use std::sync::Arc;

use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontTweak, Margin, Stroke, Vec2,
    epaint::text::VariationCoords,
};

use crate::{symbols, typography};

/// The macOS faces appended to every family when the files exist.
///
/// Tamil and Devanagari use the Sangam faces, Japanese and Simplified Chinese use Hiragino Sans,
/// Korean uses Apple SD Gothic Neo, arrows and music notes use Apple Symbols, and emoji use Apple
/// Color Emoji. Apple Color Emoji stores its glyphs as bitmaps; egui paints them in colour only
/// with epaint's `color_fonts` feature.
#[cfg(target_os = "macos")]
pub const MACOS_FALLBACKS: &[(&str, &str, u32)] = &[
    (
        "attic-tamil",
        "/System/Library/Fonts/Supplemental/Tamil Sangam MN.ttc",
        0,
    ),
    (
        "attic-devanagari",
        "/System/Library/Fonts/Supplemental/Devanagari Sangam MN.ttc",
        0,
    ),
    (
        "attic-cjk",
        "/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc",
        0,
    ),
    (
        "attic-korean",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        0,
    ),
    (
        "attic-symbols",
        "/System/Library/Fonts/Apple Symbols.ttf",
        0,
    ),
    (
        "attic-emoji",
        "/System/Library/Fonts/Apple Color Emoji.ttc",
        0,
    ),
];

/// Plain colour roles that egui's `Visuals` can use directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisualColors {
    /// Whether the caller's scheme is dark.
    pub dark_mode: bool,
    /// Window and panel background.
    pub surface: Color32,
    /// Group and control background.
    pub surface_container: Color32,
    /// Hovered control and text field background.
    pub surface_container_high: Color32,
    /// Primary text and icons.
    pub on_surface: Color32,
    /// Secondary text and icons.
    pub on_surface_variant: Color32,
    /// Hairline borders.
    pub outline_variant: Color32,
    /// The filled action and selected control.
    pub primary: Color32,
    /// Ink on the filled action.
    pub on_primary: Color32,
    /// Container for a selected control or text selection.
    pub primary_container: Color32,
    /// Ink on the primary container.
    pub on_primary_container: Color32,
    /// Destructive text.
    pub error: Color32,
    /// Ink on an error container, passed through for callers that draw one.
    pub on_error: Color32,
    /// Warning text.
    pub warning: Color32,
    /// Text cursor and IME caret.
    pub cursor: Color32,
}

impl VisualColors {
    /// Colour roles for a dark scheme, with transparent placeholders until a scheme is supplied.
    pub const fn empty_dark() -> Self {
        let none = Color32::TRANSPARENT;
        Self {
            dark_mode: true,
            surface: none,
            surface_container: none,
            surface_container_high: none,
            on_surface: none,
            on_surface_variant: none,
            outline_variant: none,
            primary: none,
            on_primary: none,
            primary_container: none,
            on_primary_container: none,
            error: none,
            on_error: none,
            warning: none,
            cursor: none,
        }
    }
}

/// Apply colour roles to both egui themes. The kit's colours never leave this hook.
pub fn set_scheme(ctx: &egui::Context, colors: &VisualColors) {
    ctx.all_styles_mut(move |style| {
        let visuals = &mut style.visuals;
        visuals.dark_mode = colors.dark_mode;
        visuals.override_text_color = Some(colors.on_surface);
        visuals.weak_text_color = Some(colors.on_surface_variant);
        visuals.window_fill = colors.surface;
        visuals.panel_fill = colors.surface;
        visuals.window_stroke = Stroke::new(1.0, colors.outline_variant);
        visuals.extreme_bg_color = colors.surface_container_high;
        visuals.text_edit_bg_color = Some(colors.surface_container_high);
        visuals.selection.bg_fill = colors.primary_container;
        visuals.selection.stroke = Stroke::new(1.0, colors.on_primary_container);
        visuals.warn_fg_color = colors.warning;
        visuals.error_fg_color = colors.error;
        visuals.text_cursor.stroke = Stroke::new(2.0, colors.cursor);

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = colors.surface_container;
        widgets.noninteractive.weak_bg_fill = colors.surface_container;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, colors.outline_variant);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, colors.on_surface_variant);
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.open,
        ] {
            widget.weak_bg_fill = colors.surface_container_high;
            widget.bg_fill = colors.surface_container_high;
            widget.bg_stroke = Stroke::new(1.0, colors.outline_variant);
            widget.fg_stroke = Stroke::new(1.0, colors.on_surface);
        }
        widgets.active.weak_bg_fill = colors.primary_container;
        widgets.active.bg_fill = colors.primary_container;
        widgets.active.bg_stroke = Stroke::new(1.0, colors.primary);
        widgets.active.fg_stroke = Stroke::new(1.0, colors.on_primary_container);
        let _ = colors.on_error; // reserved for destructive text on the error container
    });
}

/// Windows faces appended to every family when the files exist. Nirmala covers Tamil and
/// Devanagari; the two CJK paths cover Japanese and Simplified Chinese; Segoe UI Emoji is a colour
/// bitmap font, which epaint only paints with its `color_fonts` feature (off in this workspace).
#[cfg(target_os = "windows")]
const WINDOWS_FALLBACKS: &[(&str, &[&str])] = &[
    ("attic-devanagari", &["Nirmala.ttc", "Nirmala.ttf"]),
    ("attic-cjk", &["YuGothR.ttc", "meiryo.ttc"]),
    ("attic-cjk-zh", &["msyh.ttc"]),
    ("attic-korean", &["malgun.ttf"]),
    ("attic-symbols", &["seguisym.ttf"]),
    ("attic-emoji", &["seguiemj.ttf"]),
];

/// Map the listed files that exist. The mapping lives for the process lifetime; FontData only
/// reads from it.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn load_fallbacks(
    entries: &[(&'static str, std::path::PathBuf, u32)],
) -> Vec<(&'static str, FontData)> {
    use memmap2::MmapOptions;
    use std::fs::File;

    let mut loaded = Vec::new();
    for &(name, ref path, index) in entries {
        let Ok(file) = File::open(path) else {
            log::debug!(
                "system fallback {name} is not installed at {}",
                path.display()
            );
            continue;
        };
        let Ok(mapping) = (unsafe { MmapOptions::new().map(&file) }) else {
            log::debug!("could not map system fallback {name}");
            continue;
        };
        loaded.push((name, FontData::from_blob(Arc::new(mapping), index)));
    }
    loaded
}

#[cfg(target_os = "macos")]
fn system_fonts() -> Vec<(&'static str, FontData)> {
    let entries: Vec<_> = MACOS_FALLBACKS
        .iter()
        .map(|&(name, path, index)| (name, std::path::PathBuf::from(path), index))
        .collect();
    load_fallbacks(&entries)
}

#[cfg(target_os = "windows")]
fn system_fonts() -> Vec<(&'static str, FontData)> {
    let Some(windir) = std::env::var_os("WINDIR") else {
        log::debug!("WINDIR is not set; no Windows font fallbacks");
        return Vec::new();
    };
    let fonts_dir = std::path::PathBuf::from(windir).join("Fonts");
    let mut entries = Vec::new();
    for &(name, files) in WINDOWS_FALLBACKS {
        for file in files {
            let path = fonts_dir.join(file);
            if path.is_file() {
                entries.push((name, path, 0));
                break;
            }
        }
    }
    load_fallbacks(&entries)
}

/// eframe 0.37 has `system_fonts` in its default features and the workspace does not turn defaults
/// off, so `SystemFontProvider` already asks DirectWrite on Windows and fontconfig on Linux for
/// missing scripts. Without that feature eframe installs a warning-only provider, and these fixed
/// paths would be needed. macOS uses CoreText with bitmap emoji epaint cannot paint today.
#[cfg(target_os = "linux")]
fn system_fonts() -> Vec<(&'static str, FontData)> {
    Vec::new()
}

/// Install the kit's fonts, text styles and style basics on the context. Call once at start-up.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let system = system_fonts();
    let fallback_names: Vec<String> = system.iter().map(|(name, _)| (*name).to_owned()).collect();
    for (name, data) in system {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    }

    let built_ins: Vec<String> = FontDefinitions::builtin_font_names()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();

    let chain = |own: &str| -> Vec<String> {
        let mut names = vec![own.to_owned()];
        names.extend(fallback_names.iter().cloned());
        names.extend(built_ins.iter().cloned());
        names
    };

    for asset in typography::FONTS {
        fonts.font_data.insert(
            asset.name.to_owned(),
            Arc::new(FontData::from_static(asset.bytes)),
        );
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(asset.name)), chain(asset.name));
    }

    // One shared variable font, two settings of FILL. egui applies the axis values in the tweak
    // and, for each icon's optical size, in its TextFormat.
    for (name, fill) in [
        (symbols::OUTLINED_FAMILY, 0.0),
        (symbols::FILLED_FAMILY, 1.0),
    ] {
        let data = FontData::from_static(include_bytes!(
            "../assets/fonts/material_symbols_rounded.ttf"
        ))
        .tweak(FontTweak {
            coords: VariationCoords::new([("FILL", fill), ("wght", 400.0)]),
            ..Default::default()
        });
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        fonts
            .families
            .insert(FontFamily::Name(Arc::from(name)), chain(name));
    }

    if let Some(proportional) = fonts.families.get_mut(&FontFamily::Proportional) {
        proportional.insert(0, typography::TYPE_SCALE.body_medium.font.to_owned());
    }

    ctx.set_fonts(fonts);

    let styles = typography::text_styles();
    ctx.all_styles_mut(move |style| {
        style.text_styles = styles.clone();
        let spacing = &mut style.spacing;
        spacing.item_spacing = Vec2::splat(8.0);
        spacing.window_margin = Margin::same(16);
        spacing.menu_margin = Margin::same(8);
        spacing.button_padding = Vec2::new(16.0, 8.0);
        spacing.interact_size = Vec2::splat(48.0);
        spacing.icon_width = 18.0;
        spacing.icon_width_inner = 12.0;
        spacing.icon_spacing = 8.0;
        spacing.extra_text_line_spacing = 2.0;
        spacing.scroll = egui::style::ScrollStyle::thin();
        spacing.scroll.bar_width = 8.0;
        spacing.scroll.floating_allocated_width = 4.0;

        let cursor = &mut style.visuals.text_cursor;
        cursor.preview = false;
        cursor.blink = true;
        cursor.on_duration = 0.5;
        cursor.off_duration = 0.5;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::TextStyle;

    #[test]
    fn install_registers_every_family_and_style() {
        let ctx = egui::Context::default();
        install(&ctx);
        let output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.drop_without_applying_deltas();
        let families = ctx.fonts(|fonts| fonts.families());
        for asset in typography::FONTS {
            assert!(
                families.contains(&FontFamily::Name(Arc::from(asset.name))),
                "{} missing",
                asset.name
            );
        }
        assert!(families.contains(&FontFamily::Name(Arc::from(symbols::FILLED_FAMILY))));
        assert!(families.contains(&FontFamily::Name(Arc::from(symbols::OUTLINED_FAMILY))));
        let style = ctx.style_of(egui::Theme::Dark);
        assert_eq!(style.spacing.interact_size, Vec2::splat(48.0));
        assert_eq!(style.spacing.window_margin, Margin::same(16));
        assert_eq!(
            style.text_styles[&TextStyle::Body],
            typography::TYPE_SCALE.body_medium.font_id()
        );
        for role in typography::TYPE_SCALE.all() {
            let name = TextStyle::Name(Arc::from(role.name));
            assert_eq!(style.text_styles[&name], role.font_id(), "{}", role.name);
        }
    }

    #[test]
    fn scheme_maps_plain_colours_to_egui() {
        let ctx = egui::Context::default();
        install(&ctx);
        let colors = VisualColors {
            dark_mode: true,
            surface: Color32::from_rgb(16, 16, 20),
            surface_container: Color32::from_rgb(30, 30, 36),
            surface_container_high: Color32::from_rgb(40, 40, 48),
            on_surface: Color32::from_rgb(240, 240, 240),
            on_surface_variant: Color32::from_rgb(190, 190, 196),
            outline_variant: Color32::from_rgb(80, 80, 88),
            primary: Color32::from_rgb(160, 190, 255),
            on_primary: Color32::BLACK,
            primary_container: Color32::from_rgb(50, 65, 100),
            on_primary_container: Color32::from_rgb(220, 230, 255),
            error: Color32::RED,
            on_error: Color32::WHITE,
            warning: Color32::YELLOW,
            cursor: Color32::GREEN,
        };
        set_scheme(&ctx, &colors);
        assert_eq!(
            ctx.style_of(egui::Theme::Dark).visuals.panel_fill,
            colors.surface
        );
        assert_eq!(
            ctx.style_of(egui::Theme::Dark).visuals.override_text_color,
            Some(colors.on_surface)
        );
        assert_eq!(
            ctx.style_of(egui::Theme::Dark)
                .visuals
                .widgets
                .active
                .bg_fill,
            colors.primary_container
        );
        assert_eq!(
            ctx.style_of(egui::Theme::Dark)
                .visuals
                .text_cursor
                .stroke
                .color,
            colors.cursor
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_fallback_names_cover_the_scripts() {
        let names: Vec<&str> = MACOS_FALLBACKS.iter().map(|(name, _, _)| *name).collect();
        assert!(names.contains(&"attic-tamil"));
        assert!(names.contains(&"attic-devanagari"));
        assert!(names.contains(&"attic-cjk"));
        assert!(names.contains(&"attic-emoji"));
    }
}
