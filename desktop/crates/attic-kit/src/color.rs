//! Port of `ui/expressive/Hct.kt`, `ArtScheme.kt` and `FromArt.kt`: HCT maths, the fixed app scheme
//! and the scheme a player surface takes from a cover.

use egui::Color32;

mod hct;

pub use hct::{Hct, contrast_ratio};

/// Every colour role of the Expressive style, as opaque sRGB colours.
///
/// `background`, `on_background`, `surface_variant` and `surface_tint` are the Material aliases:
/// they follow `surface`, `on_surface`, `surface_container_highest` and `primary`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheme {
    /// The one filled action, the selected segment, the play control.
    pub primary: Color32,
    /// Ink on `primary`.
    pub on_primary: Color32,
    /// Filled buttons and the Recap card.
    pub primary_container: Color32,
    /// Ink on `primary_container`.
    pub on_primary_container: Color32,
    /// `primary` from the opposite theme, used on inverse surfaces.
    pub inverse_primary: Color32,
    /// Selected chips, the playing row, skip buttons.
    pub secondary: Color32,
    /// Ink on `secondary`.
    pub on_secondary: Color32,
    /// The navigation indicator, tonal buttons, empty-state art.
    pub secondary_container: Color32,
    /// Ink on `secondary_container`.
    pub on_secondary_container: Color32,
    /// Favourites and the quieter accents.
    pub tertiary: Color32,
    /// Ink on `tertiary`.
    pub on_tertiary: Color32,
    /// The Favourites container, light in both themes.
    pub tertiary_container: Color32,
    /// Ink on `tertiary_container`.
    pub on_tertiary_container: Color32,
    /// Alias of `surface`.
    pub background: Color32,
    /// Alias of `on_surface`.
    pub on_background: Color32,
    /// Screens.
    pub surface: Color32,
    /// Text and icons on surfaces.
    pub on_surface: Color32,
    /// Alias of `surface_container_highest`.
    pub surface_variant: Color32,
    /// Second lines, standard icon buttons, trailing glyphs.
    pub on_surface_variant: Color32,
    /// Alias of `primary`.
    pub surface_tint: Color32,
    /// A sheet over a dark surface.
    pub surface_dim: Color32,
    /// A raised surface in the dark theme.
    pub surface_bright: Color32,
    /// The bottom of the surface stack.
    pub surface_container_lowest: Color32,
    /// Bottom sheets.
    pub surface_container_low: Color32,
    /// Group cells, menus, info cards.
    pub surface_container: Color32,
    /// Pills, the search field, the mini player.
    pub surface_container_high: Color32,
    /// A lifted row, unselected segments.
    pub surface_container_highest: Color32,
    /// The sheet handle, lyric lines still to come.
    pub outline: Color32,
    /// Outlined button borders, dividers.
    pub outline_variant: Color32,
    /// The snackbar.
    pub inverse_surface: Color32,
    /// Ink on `inverse_surface`.
    pub inverse_on_surface: Color32,
    /// Destructive actions.
    pub error: Color32,
    /// Ink on `error`.
    pub on_error: Color32,
    /// What a swipe to remove uncovers.
    pub error_container: Color32,
    /// Ink on `error_container`.
    pub on_error_container: Color32,
    /// Behind sheets and dialogs.
    pub scrim: Color32,
}

impl Scheme {
    /// The app scheme. Android takes it from the wallpaper; the desktop app has no wallpaper colour,
    /// so it uses the fixed scheme from the iOS port until the design spec replaces it.
    pub fn app(dark: bool) -> Self {
        if dark {
            Self {
                primary: hex(0xB7CAFF),
                on_primary: hex(0x00143B),
                primary_container: hex(0x7A90C8),
                on_primary_container: hex(0x000000),
                inverse_primary: hex(0x2A4174),
                secondary: hex(0xC4CAE1),
                on_secondary: hex(0x0F1626),
                secondary_container: hex(0x8A90A5),
                on_secondary_container: hex(0x000000),
                tertiary: hex(0xE4BFE2),
                on_tertiary: hex(0x240D26),
                // The dark scheme takes the fixed tertiary roles, so Favourites stays light on mauve.
                tertiary_container: hex(0x8A6A89),
                on_tertiary_container: hex(0xFFFFFF),
                error: hex(0xF2B8B5),
                on_error: hex(0x601410),
                error_container: hex(0x8C1D18),
                on_error_container: hex(0xF9DEDC),
                surface: hex(0x121318),
                on_surface: hex(0xFCFAFF),
                surface_variant: hex(0x33343A),
                on_surface_variant: hex(0xC9CAD4),
                surface_dim: hex(0x121318),
                surface_bright: hex(0x38393F),
                surface_container_lowest: hex(0x0C0E13),
                surface_container_low: hex(0x1A1B20),
                surface_container: hex(0x1E1F25),
                surface_container_high: hex(0x282A2F),
                surface_container_highest: hex(0x33343A),
                outline: hex(0xA1A2AC),
                outline_variant: hex(0x81838C),
                inverse_surface: hex(0xFAF8FF),
                inverse_on_surface: hex(0x1A1B20),
                scrim: hex(0x000000),
                background: hex(0x121318),
                on_background: hex(0xFCFAFF),
                surface_tint: hex(0xB7CAFF),
            }
        } else {
            Self {
                primary: hex(0x2A4174),
                on_primary: hex(0xFFFFFF),
                primary_container: hex(0x5E73A9),
                on_primary_container: hex(0xFFFFFF),
                inverse_primary: hex(0xB7CAFF),
                secondary: hex(0x3C4255),
                on_secondary: hex(0xFFFFFF),
                secondary_container: hex(0x6E7488),
                on_secondary_container: hex(0xFFFFFF),
                tertiary: hex(0x553A55),
                on_tertiary: hex(0xFFFFFF),
                tertiary_container: hex(0x8A6A89),
                on_tertiary_container: hex(0xFFFFFF),
                error: hex(0xB3261E),
                on_error: hex(0xFFFFFF),
                error_container: hex(0xF9DEDC),
                on_error_container: hex(0x410E0B),
                surface: hex(0xFAF8FF),
                on_surface: hex(0x1A1B20),
                surface_variant: hex(0xE2E2E9),
                on_surface_variant: hex(0x40434B),
                surface_dim: hex(0xDAD9E0),
                surface_bright: hex(0xFAF8FF),
                surface_container_lowest: hex(0xFFFFFF),
                surface_container_low: hex(0xF4F3FA),
                surface_container: hex(0xEEEDF4),
                surface_container_high: hex(0xE8E7EF),
                surface_container_highest: hex(0xE2E2E9),
                outline: hex(0x5D5F67),
                outline_variant: hex(0x797A83),
                inverse_surface: hex(0x121318),
                inverse_on_surface: hex(0xFCFAFF),
                scrim: hex(0x000000),
                background: hex(0xFAF8FF),
                on_background: hex(0x1A1B20),
                surface_tint: hex(0x2A4174),
            }
        }
    }

    /// The scheme a player surface takes from a cover. Only the seed's HCT hue is read: each role
    /// keeps a fixed tone and chroma, so a dull cover and a loud one give the same contrast. Primary,
    /// secondary and the neutrals take the cover's hue; tertiary takes the hue turned 60°, as
    /// Material's tonal-spot scheme does. The error roles and `scrim` stay on the app scheme.
    pub fn from_seed(seed: Color32, dark: bool) -> Self {
        let hue = Hct::from_color(seed).hue;
        let mut scheme = Self::app(dark);
        let roles: &[ArtRole] = if dark { DARK_ROLES } else { LIGHT_ROLES };
        for role in roles {
            let role_hue = if role.tertiary {
                (hue + TERTIARY_ROTATION) % 360.0
            } else {
                hue
            };
            let color = Hct {
                hue: role_hue,
                chroma: role.chroma,
                tone: role.tone,
            }
            .to_color();
            (role.set)(&mut scheme, color);
        }
        scheme.background = scheme.surface;
        scheme.on_background = scheme.on_surface;
        scheme.surface_variant = scheme.surface_container_highest;
        scheme.surface_tint = scheme.primary;
        scheme
    }

    /// Blends every role towards `other` at progress `t`, clamped to 0..=1. Each channel is
    /// interpolated in sRGB, the same space Compose's colour animation uses. A pure function: callers
    /// drive the progress from a clock or an easing curve.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            primary: lerp_color(self.primary, other.primary, t),
            on_primary: lerp_color(self.on_primary, other.on_primary, t),
            primary_container: lerp_color(self.primary_container, other.primary_container, t),
            on_primary_container: lerp_color(
                self.on_primary_container,
                other.on_primary_container,
                t,
            ),
            inverse_primary: lerp_color(self.inverse_primary, other.inverse_primary, t),
            secondary: lerp_color(self.secondary, other.secondary, t),
            on_secondary: lerp_color(self.on_secondary, other.on_secondary, t),
            secondary_container: lerp_color(self.secondary_container, other.secondary_container, t),
            on_secondary_container: lerp_color(
                self.on_secondary_container,
                other.on_secondary_container,
                t,
            ),
            tertiary: lerp_color(self.tertiary, other.tertiary, t),
            on_tertiary: lerp_color(self.on_tertiary, other.on_tertiary, t),
            tertiary_container: lerp_color(self.tertiary_container, other.tertiary_container, t),
            on_tertiary_container: lerp_color(
                self.on_tertiary_container,
                other.on_tertiary_container,
                t,
            ),
            background: lerp_color(self.background, other.background, t),
            on_background: lerp_color(self.on_background, other.on_background, t),
            surface: lerp_color(self.surface, other.surface, t),
            on_surface: lerp_color(self.on_surface, other.on_surface, t),
            surface_variant: lerp_color(self.surface_variant, other.surface_variant, t),
            on_surface_variant: lerp_color(self.on_surface_variant, other.on_surface_variant, t),
            surface_tint: lerp_color(self.surface_tint, other.surface_tint, t),
            surface_dim: lerp_color(self.surface_dim, other.surface_dim, t),
            surface_bright: lerp_color(self.surface_bright, other.surface_bright, t),
            surface_container_lowest: lerp_color(
                self.surface_container_lowest,
                other.surface_container_lowest,
                t,
            ),
            surface_container_low: lerp_color(
                self.surface_container_low,
                other.surface_container_low,
                t,
            ),
            surface_container: lerp_color(self.surface_container, other.surface_container, t),
            surface_container_high: lerp_color(
                self.surface_container_high,
                other.surface_container_high,
                t,
            ),
            surface_container_highest: lerp_color(
                self.surface_container_highest,
                other.surface_container_highest,
                t,
            ),
            outline: lerp_color(self.outline, other.outline, t),
            outline_variant: lerp_color(self.outline_variant, other.outline_variant, t),
            inverse_surface: lerp_color(self.inverse_surface, other.inverse_surface, t),
            inverse_on_surface: lerp_color(self.inverse_on_surface, other.inverse_on_surface, t),
            error: lerp_color(self.error, other.error, t),
            on_error: lerp_color(self.on_error, other.on_error, t),
            error_container: lerp_color(self.error_container, other.error_container, t),
            on_error_container: lerp_color(self.on_error_container, other.on_error_container, t),
            scrim: lerp_color(self.scrim, other.scrim, t),
        }
    }

    /// Animates every role towards `other` at progress `t`. An alias of [`Scheme::lerp`] for callers
    /// driving an effects spring; the spring itself is not part of this pure function.
    pub fn animate(&self, other: &Self, t: f32) -> Self {
        self.lerp(other, t)
    }
}

fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb(
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    )
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| -> u8 {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        255,
    )
}

/// The seed for a cover's RGBA8 pixels, or `None` if there are no visible pixels. The average of the
/// pixels is enough because the scheme reads only its hue. Alpha is straight, not premultiplied;
/// transparent pixels do not contribute.
pub fn seed_from_pixels(pixels: &[u8], width: usize, height: usize) -> Option<Color32> {
    let count = width.checked_mul(height)?.checked_mul(4)?;
    if count == 0 || pixels.len() != count {
        return None;
    }
    let [mut r, mut g, mut b] = [0_u64; 3];
    let mut alpha = 0_u64;
    for pixel in pixels.chunks_exact(4) {
        let a = u64::from(pixel[3]);
        if a == 0 {
            continue;
        }
        r += u64::from(pixel[0]) * a;
        g += u64::from(pixel[1]) * a;
        b += u64::from(pixel[2]) * a;
        alpha += a;
    }
    if alpha == 0 {
        return None;
    }
    let channel = |sum: u64| (sum / alpha) as u8;
    Some(Color32::from_rgb(channel(r), channel(g), channel(b)))
}

const TERTIARY_ROTATION: f64 = 60.0;

/// A role's place in a tonal palette: its tone, chroma and whether it turns the hue 60°.
struct ArtRole {
    set: fn(&mut Scheme, Color32),
    tone: f64,
    chroma: f64,
    tertiary: bool,
}

macro_rules! role {
    ($field:ident, $tone:expr, $chroma:expr) => {
        ArtRole {
            set: |scheme, color| scheme.$field = color,
            tone: $tone,
            chroma: $chroma,
            tertiary: false,
        }
    };
    ($field:ident, $tone:expr, $chroma:expr, tertiary) => {
        ArtRole {
            set: |scheme, color| scheme.$field = color,
            tone: $tone,
            chroma: $chroma,
            tertiary: true,
        }
    };
}

/// Every role the kit defines, per theme. Tone and chroma come from the kit's original OKLCH values:
/// each role keeps that lightness and chroma, converted to HCT tone and chroma, so contrast does not
/// depend on the cover. The CSS also mixes in a tenth of the tint's own tone and chroma; that is left
/// out for the same reason.
const DARK_ROLES: &[ArtRole] = &[
    role!(primary, 83.8, 34.6),
    role!(on_primary, 14.2, 25.0),
    role!(primary_container, 32.7, 33.8),
    role!(on_primary_container, 91.9, 18.1),
    role!(inverse_primary, 39.7, 42.1),
    role!(secondary, 81.4, 20.5),
    role!(on_secondary, 15.3, 17.6),
    role!(secondary_container, 25.8, 23.1),
    role!(on_secondary_container, 89.6, 16.7),
    role!(tertiary, 91.9, 21.0, tertiary),
    role!(on_tertiary, 28.1, 32.2, tertiary),
    role!(tertiary_container, 88.4, 26.1, tertiary),
    role!(on_tertiary_container, 23.4, 32.2, tertiary),
    role!(surface, 5.7, 13.6),
    role!(surface_dim, 5.7, 13.6),
    role!(surface_bright, 25.8, 17.6),
    role!(surface_container_lowest, 2.5, 11.4),
    role!(surface_container_low, 8.9, 15.2),
    role!(surface_container, 12.4, 16.8),
    role!(surface_container_high, 15.9, 18.3),
    role!(surface_container_highest, 20.0, 19.5),
    role!(on_surface, 93.0, 9.2),
    role!(inverse_surface, 93.0, 9.2),
    role!(inverse_on_surface, 18.8, 13.7),
    role!(on_surface_variant, 79.1, 15.0),
    role!(outline, 58.2, 15.3),
    role!(outline_variant, 30.4, 17.5),
];

const LIGHT_ROLES: &[ArtRole] = &[
    role!(primary, 38.5, 43.6),
    role!(on_primary, 98.8, 4.5),
    role!(primary_container, 84.9, 28.4),
    role!(on_primary_container, 22.3, 35.0),
    role!(inverse_primary, 83.8, 34.6),
    role!(secondary, 37.4, 23.0),
    role!(on_secondary, 98.8, 4.5),
    role!(secondary_container, 87.8, 18.6),
    role!(on_secondary_container, 24.6, 23.1),
    role!(tertiary, 35.0, 35.5, tertiary),
    role!(on_tertiary, 98.8, 4.5, tertiary),
    role!(tertiary_container, 88.4, 26.1, tertiary),
    role!(on_tertiary_container, 23.4, 32.2, tertiary),
    role!(surface, 96.3, 8.5),
    role!(surface_dim, 87.2, 13.0),
    role!(surface_bright, 96.3, 8.5),
    role!(surface_container_lowest, 99.4, 3.6),
    role!(surface_container_low, 94.2, 10.2),
    role!(surface_container, 92.2, 12.2),
    role!(surface_container_high, 90.1, 13.7),
    role!(surface_container_highest, 87.8, 15.3),
    role!(on_surface, 9.5, 13.7),
    role!(inverse_surface, 14.2, 13.7),
    role!(inverse_on_surface, 94.2, 9.2),
    role!(on_surface_variant, 30.4, 17.5),
    role!(outline, 51.3, 17.3),
    role!(outline_variant, 79.1, 16.9),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Seeds around the hue circle at the strengths coverTint produces, plus greys, white, black and
    /// loud primaries.
    fn seeds() -> Vec<Color32> {
        let mut seeds: Vec<Color32> = (0..360)
            .step_by(10)
            .flat_map(|hue| {
                [0.15_f32, 0.4, 0.62]
                    .into_iter()
                    .flat_map(move |saturation| {
                        [0.2_f32, 0.3]
                            .into_iter()
                            .map(move |lightness| hsl(hue as f32, saturation, lightness))
                    })
            })
            .collect();
        seeds.extend(
            [
                0xFF333333, 0xFF000000, 0xFFFFFFFF, 0xFFFF0000, 0xFF00FF00, 0xFF0000FF, 0xFFFFFF00,
            ]
            .map(hex),
        );
        seeds
    }

    /// Pairs of (content role, container role) that carry text, for the contrast tests.
    const TEXT_PAIRS: &[(&str, &str)] = &[
        ("onPrimary", "primary"),
        ("onPrimaryContainer", "primaryContainer"),
        ("onSecondary", "secondary"),
        ("onSecondaryContainer", "secondaryContainer"),
        ("onTertiary", "tertiary"),
        ("onTertiaryContainer", "tertiaryContainer"),
        ("onSurface", "surface"),
        ("onSurface", "surfaceContainerLowest"),
        ("onSurface", "surfaceContainerLow"),
        ("onSurface", "surfaceContainer"),
        ("onSurface", "surfaceContainerHigh"),
        ("onSurface", "surfaceContainerHighest"),
        ("onSurface", "surfaceBright"),
        ("onSurfaceVariant", "surface"),
        ("onSurfaceVariant", "surfaceContainer"),
        ("onSurfaceVariant", "surfaceContainerHigh"),
        ("onSurfaceVariant", "surfaceContainerHighest"),
        ("inverseOnSurface", "inverseSurface"),
        ("primary", "surface"),
        ("primary", "surfaceContainer"),
        ("primary", "surfaceContainerHigh"),
        ("onSurface", "secondaryContainer"),
    ];

    #[test]
    fn text_roles_reach_aa_contrast_on_their_containers() {
        for dark in [true, false] {
            for seed in seeds() {
                let scheme = Scheme::from_seed(seed, dark);
                for &(content, container) in TEXT_PAIRS {
                    let ratio = contrast_ratio(role(&scheme, content), role(&scheme, container));
                    assert!(
                        ratio >= 4.5,
                        "{content} on {container} is {ratio:.2}:1 for seed {seed:?}, dark={dark}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_role_lands_on_its_tone() {
        for dark in [true, false] {
            let table = if dark {
                kotlin_dark_roles()
            } else {
                kotlin_light_roles()
            };
            for seed in seeds() {
                let scheme = Scheme::from_seed(seed, dark);
                for (name, tone, _, _) in &table {
                    let actual = Hct::from_color(role(&scheme, name)).tone;
                    assert!(
                        (tone - actual).abs() <= 0.6,
                        "{name} tone for {seed:?}: expected {tone}, got {actual}"
                    );
                }
            }
        }
    }

    #[test]
    fn primary_follows_the_cover_hue_and_tertiary_turns_sixty_degrees() {
        let seed = hsl(30.0, 0.62, 0.25);
        let seed_hue = Hct::from_color(seed).hue;
        let scheme = Scheme::from_seed(seed, true);
        let primary_hue = Hct::from_color(scheme.primary_container).hue;
        let tertiary_hue = Hct::from_color(scheme.on_tertiary_container).hue;
        assert!(
            hue_distance(primary_hue, seed_hue) < 6.0,
            "primary hue {primary_hue} vs seed {seed_hue}"
        );
        assert!(
            hue_distance(tertiary_hue, seed_hue + 60.0) < 8.0,
            "tertiary hue {tertiary_hue} vs seed {seed_hue}"
        );
    }

    #[test]
    fn hct_round_trips_srgb_colours() {
        for color in [
            hex(0xFF3F6FD8),
            hex(0xFFB8552E),
            hex(0xFF3F8F6B),
            hex(0xFF8A3A0E),
            hex(0xFF777777),
        ] {
            let back = Hct::from_color(color).to_color();
            let [a, b, c, _] = color.to_array();
            let [x, y, z, _] = back.to_array();
            assert!(
                a.abs_diff(x) <= 2 && b.abs_diff(y) <= 2 && c.abs_diff(z) <= 2,
                "{color:?} came back as {back:?}"
            );
        }
    }

    #[test]
    fn hct_round_trips_a_grid_within_one_step() {
        let steps = [0_u8, 32, 64, 96, 128, 160, 192, 224, 255];
        for &r in &steps {
            for &g in &steps {
                for &b in &steps {
                    let color = Color32::from_rgb(r, g, b);
                    let back = Hct::from_color(color).to_color();
                    assert!(
                        r.abs_diff(back.r()) <= 1
                            && g.abs_diff(back.g()) <= 1
                            && b.abs_diff(back.b()) <= 1,
                        "{color:?} came back as {back:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn hct_matches_material_color_utilities_for_the_primaries() {
        // The CAM16 values material-color-utilities' own tests expect for pure red, green and blue.
        let expected = [
            (0xFFFF0000, (27.408, 113.357, 53.233)),
            (0xFF00FF00, (142.139, 108.410, 87.737)),
            (0xFF0000FF, (282.788, 87.230, 32.302)),
        ];
        for (argb, (hue, chroma, tone)) in expected {
            let hct = Hct::from_argb(argb);
            assert!((hue - hct.hue).abs() < 0.01, "hue {hue} vs {}", hct.hue);
            assert!(
                (chroma - hct.chroma).abs() < 0.01,
                "chroma {chroma} vs {}",
                hct.chroma
            );
            assert!(
                (tone - hct.tone).abs() < 0.01,
                "tone {tone} vs {}",
                hct.tone
            );
        }
    }

    #[test]
    fn the_scheme_builds_for_both_themes() {
        let seed = hsl(200.0, 0.5, 0.25);
        let dark = Scheme::from_seed(seed, true);
        let light = Scheme::from_seed(seed, false);
        assert_ne!(dark.surface, light.surface);
        assert_eq!(dark.surface, dark.background);
        assert_eq!(light.surface_variant, light.surface_container_highest);
        assert_eq!(dark.surface_tint, dark.primary);
    }

    #[test]
    fn the_app_scheme_matches_the_fixed_table() {
        let light = Scheme::app(false);
        let dark = Scheme::app(true);
        assert_eq!(light.primary, hex(0x2A4174));
        assert_eq!(light.tertiary_container, hex(0x8A6A89));
        assert_eq!(dark.primary, hex(0xB7CAFF));
        assert_eq!(dark.scrim, hex(0x000000));
        assert_eq!(dark.tertiary_container, light.tertiary_container);
        assert_eq!(light.on_primary, hex(0xFFFFFF));
        assert_eq!(dark.on_error, hex(0x601410));
    }

    #[test]
    fn seed_from_pixels_averages_visible_pixels() {
        let pixels = [10, 20, 30, 255, 30, 40, 50, 255, 100, 100, 100, 0];
        let seed = seed_from_pixels(&pixels, 3, 1).unwrap();
        assert_eq!(seed, hex(0x141E28));
        assert_eq!(seed_from_pixels(&[0, 0, 0, 0], 1, 1), None);
        assert_eq!(seed_from_pixels(&pixels, 2, 2), None);
        assert_eq!(seed_from_pixels(&pixels, 0, 1), None);
    }

    #[test]
    fn lerp_moves_every_role_between_schemes() {
        let from = Scheme::app(false);
        let to = Scheme::app(true);
        assert_eq!(from.lerp(&to, 0.0), from);
        assert_eq!(from.lerp(&to, 1.0), to);
        assert_eq!(from.animate(&to, 2.0), to);
        assert_eq!(from.animate(&to, -1.0), from);
        let mid = from.lerp(&to, 0.5);
        assert!(mid != from && mid != to);
        assert_eq!(mid.scrim, hex(0x000000));
    }

    fn hue_distance(a: f64, b: f64) -> f64 {
        let d = ((a - b) % 360.0 + 360.0) % 360.0;
        d.min(360.0 - d)
    }

    fn role(scheme: &Scheme, name: &str) -> Color32 {
        match name {
            "primary" => scheme.primary,
            "onPrimary" => scheme.on_primary,
            "primaryContainer" => scheme.primary_container,
            "onPrimaryContainer" => scheme.on_primary_container,
            "inversePrimary" => scheme.inverse_primary,
            "secondary" => scheme.secondary,
            "onSecondary" => scheme.on_secondary,
            "secondaryContainer" => scheme.secondary_container,
            "onSecondaryContainer" => scheme.on_secondary_container,
            "tertiary" => scheme.tertiary,
            "onTertiary" => scheme.on_tertiary,
            "tertiaryContainer" => scheme.tertiary_container,
            "onTertiaryContainer" => scheme.on_tertiary_container,
            "surface" => scheme.surface,
            "surfaceDim" => scheme.surface_dim,
            "surfaceBright" => scheme.surface_bright,
            "surfaceContainerLowest" => scheme.surface_container_lowest,
            "surfaceContainerLow" => scheme.surface_container_low,
            "surfaceContainer" => scheme.surface_container,
            "surfaceContainerHigh" => scheme.surface_container_high,
            "surfaceContainerHighest" => scheme.surface_container_highest,
            "onSurface" => scheme.on_surface,
            "inverseSurface" => scheme.inverse_surface,
            "inverseOnSurface" => scheme.inverse_on_surface,
            "onSurfaceVariant" => scheme.on_surface_variant,
            "outline" => scheme.outline,
            "outlineVariant" => scheme.outline_variant,
            _ => panic!("unknown role {name}"),
        }
    }

    type KotlinRoles = Vec<(&'static str, f64, f64, bool)>;

    fn kotlin_dark_roles() -> KotlinRoles {
        vec![
            ("primary", 83.8, 34.6, false),
            ("onPrimary", 14.2, 25.0, false),
            ("primaryContainer", 32.7, 33.8, false),
            ("onPrimaryContainer", 91.9, 18.1, false),
            ("inversePrimary", 39.7, 42.1, false),
            ("secondary", 81.4, 20.5, false),
            ("onSecondary", 15.3, 17.6, false),
            ("secondaryContainer", 25.8, 23.1, false),
            ("onSecondaryContainer", 89.6, 16.7, false),
            ("tertiary", 91.9, 21.0, true),
            ("onTertiary", 28.1, 32.2, true),
            ("tertiaryContainer", 88.4, 26.1, true),
            ("onTertiaryContainer", 23.4, 32.2, true),
            ("surface", 5.7, 13.6, false),
            ("surfaceDim", 5.7, 13.6, false),
            ("surfaceBright", 25.8, 17.6, false),
            ("surfaceContainerLowest", 2.5, 11.4, false),
            ("surfaceContainerLow", 8.9, 15.2, false),
            ("surfaceContainer", 12.4, 16.8, false),
            ("surfaceContainerHigh", 15.9, 18.3, false),
            ("surfaceContainerHighest", 20.0, 19.5, false),
            ("onSurface", 93.0, 9.2, false),
            ("inverseSurface", 93.0, 9.2, false),
            ("inverseOnSurface", 18.8, 13.7, false),
            ("onSurfaceVariant", 79.1, 15.0, false),
            ("outline", 58.2, 15.3, false),
            ("outlineVariant", 30.4, 17.5, false),
        ]
    }

    fn kotlin_light_roles() -> KotlinRoles {
        vec![
            ("primary", 38.5, 43.6, false),
            ("onPrimary", 98.8, 4.5, false),
            ("primaryContainer", 84.9, 28.4, false),
            ("onPrimaryContainer", 22.3, 35.0, false),
            ("inversePrimary", 83.8, 34.6, false),
            ("secondary", 37.4, 23.0, false),
            ("onSecondary", 98.8, 4.5, false),
            ("secondaryContainer", 87.8, 18.6, false),
            ("onSecondaryContainer", 24.6, 23.1, false),
            ("tertiary", 35.0, 35.5, true),
            ("onTertiary", 98.8, 4.5, true),
            ("tertiaryContainer", 88.4, 26.1, true),
            ("onTertiaryContainer", 23.4, 32.2, true),
            ("surface", 96.3, 8.5, false),
            ("surfaceDim", 87.2, 13.0, false),
            ("surfaceBright", 96.3, 8.5, false),
            ("surfaceContainerLowest", 99.4, 3.6, false),
            ("surfaceContainerLow", 94.2, 10.2, false),
            ("surfaceContainer", 92.2, 12.2, false),
            ("surfaceContainerHigh", 90.1, 13.7, false),
            ("surfaceContainerHighest", 87.8, 15.3, false),
            ("onSurface", 9.5, 13.7, false),
            ("inverseSurface", 14.2, 13.7, false),
            ("inverseOnSurface", 94.2, 9.2, false),
            ("onSurfaceVariant", 30.4, 17.5, false),
            ("outline", 51.3, 17.3, false),
            ("outlineVariant", 79.1, 16.9, false),
        ]
    }

    fn hsl(h: f32, s: f32, l: f32) -> Color32 {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = l - c / 2.0;
        let (r, g, b) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };
        let ch = |v: f32| (((v + m) * 255.0) as i32).clamp(0, 255) as u8;
        Color32::from_rgb(ch(r), ch(g), ch(b))
    }
}
