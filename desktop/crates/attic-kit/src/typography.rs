//! Port of ui/expressive/Type.kt and ui/VariableFonts.kt.
//!
//! egui selects one static face per font family, so each axis setting used by the Expressive scale
//! is a separate file cut by `desktop/scripts/fonts.py`. One Android sp is one egui point.

use std::{collections::BTreeMap, sync::Arc};

use egui::{
    Color32, FontFamily, FontId, RichText, TextStyle,
    epaint::text::{LayoutJob, TextFormat},
};

/// One static cut of Google Sans Flex, with its axes and embedded bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontAsset {
    /// Key in `FontDefinitions::font_data` and the family name used by the type tokens.
    pub name: &'static str,
    /// Weight axis (`wght`).
    pub weight: u16,
    /// Width axis (`wdth`).
    pub width: u16,
    /// Roundness axis (`ROND`).
    pub round: u16,
    /// Optical size axis (`opsz`).
    pub optical_size: u16,
    /// The subsetted, instanced font file.
    pub bytes: &'static [u8],
}

const fn asset(
    name: &'static str,
    weight: u16,
    width: u16,
    round: u16,
    optical_size: u16,
    bytes: &'static [u8],
) -> FontAsset {
    FontAsset {
        name,
        weight,
        width,
        round,
        optical_size,
        bytes,
    }
}

/// Every cut the scale needs. `desktop/scripts/fonts.py` writes the same table.
pub const FONTS: [FontAsset; 54] = [
    asset(
        "gsf-w400-wd50-r0-o12",
        400,
        50,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o12.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o14",
        400,
        50,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o14.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o16",
        400,
        50,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o16.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o22",
        400,
        50,
        0,
        22,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o22.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o28",
        400,
        50,
        0,
        28,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o28.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o36",
        400,
        50,
        0,
        36,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o36.ttf"),
    ),
    asset(
        "gsf-w400-wd50-r0-o45",
        400,
        50,
        0,
        45,
        include_bytes!("../assets/fonts/gsf-w400-wd50-r0-o45.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o12",
        400,
        75,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o12.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o14",
        400,
        75,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o14.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o16",
        400,
        75,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o16.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o22",
        400,
        75,
        0,
        22,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o22.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o28",
        400,
        75,
        0,
        28,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o28.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o36",
        400,
        75,
        0,
        36,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o36.ttf"),
    ),
    asset(
        "gsf-w400-wd75-r0-o45",
        400,
        75,
        0,
        45,
        include_bytes!("../assets/fonts/gsf-w400-wd75-r0-o45.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o12",
        400,
        100,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o12.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o14",
        400,
        100,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o14.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o16",
        400,
        100,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o16.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o22",
        400,
        100,
        0,
        22,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o22.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o28",
        400,
        100,
        0,
        28,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o28.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o36",
        400,
        100,
        0,
        36,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o36.ttf"),
    ),
    asset(
        "gsf-w400-wd100-r0-o45",
        400,
        100,
        0,
        45,
        include_bytes!("../assets/fonts/gsf-w400-wd100-r0-o45.ttf"),
    ),
    asset(
        "gsf-w500-wd50-r0-o12",
        500,
        50,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w500-wd50-r0-o12.ttf"),
    ),
    asset(
        "gsf-w500-wd50-r0-o14",
        500,
        50,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w500-wd50-r0-o14.ttf"),
    ),
    asset(
        "gsf-w500-wd50-r0-o16",
        500,
        50,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w500-wd50-r0-o16.ttf"),
    ),
    asset(
        "gsf-w500-wd75-r0-o12",
        500,
        75,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w500-wd75-r0-o12.ttf"),
    ),
    asset(
        "gsf-w500-wd75-r0-o14",
        500,
        75,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w500-wd75-r0-o14.ttf"),
    ),
    asset(
        "gsf-w500-wd75-r0-o16",
        500,
        75,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w500-wd75-r0-o16.ttf"),
    ),
    asset(
        "gsf-w500-wd100-r0-o12",
        500,
        100,
        0,
        12,
        include_bytes!("../assets/fonts/gsf-w500-wd100-r0-o12.ttf"),
    ),
    asset(
        "gsf-w500-wd100-r0-o14",
        500,
        100,
        0,
        14,
        include_bytes!("../assets/fonts/gsf-w500-wd100-r0-o14.ttf"),
    ),
    asset(
        "gsf-w500-wd100-r0-o16",
        500,
        100,
        0,
        16,
        include_bytes!("../assets/fonts/gsf-w500-wd100-r0-o16.ttf"),
    ),
    asset(
        "gsf-w600-wd50-r100-o12",
        600,
        50,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w600-wd50-r100-o12.ttf"),
    ),
    asset(
        "gsf-w600-wd50-r100-o14",
        600,
        50,
        100,
        14,
        include_bytes!("../assets/fonts/gsf-w600-wd50-r100-o14.ttf"),
    ),
    asset(
        "gsf-w600-wd50-r100-o16",
        600,
        50,
        100,
        16,
        include_bytes!("../assets/fonts/gsf-w600-wd50-r100-o16.ttf"),
    ),
    asset(
        "gsf-w600-wd75-r100-o12",
        600,
        75,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w600-wd75-r100-o12.ttf"),
    ),
    asset(
        "gsf-w600-wd75-r100-o14",
        600,
        75,
        100,
        14,
        include_bytes!("../assets/fonts/gsf-w600-wd75-r100-o14.ttf"),
    ),
    asset(
        "gsf-w600-wd75-r100-o16",
        600,
        75,
        100,
        16,
        include_bytes!("../assets/fonts/gsf-w600-wd75-r100-o16.ttf"),
    ),
    asset(
        "gsf-w600-wd100-r100-o12",
        600,
        100,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w600-wd100-r100-o12.ttf"),
    ),
    asset(
        "gsf-w600-wd100-r100-o14",
        600,
        100,
        100,
        14,
        include_bytes!("../assets/fonts/gsf-w600-wd100-r100-o14.ttf"),
    ),
    asset(
        "gsf-w600-wd100-r100-o16",
        600,
        100,
        100,
        16,
        include_bytes!("../assets/fonts/gsf-w600-wd100-r100-o16.ttf"),
    ),
    asset(
        "gsf-w700-wd50-r100-o12",
        700,
        50,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w700-wd50-r100-o12.ttf"),
    ),
    asset(
        "gsf-w700-wd50-r100-o22",
        700,
        50,
        100,
        22,
        include_bytes!("../assets/fonts/gsf-w700-wd50-r100-o22.ttf"),
    ),
    asset(
        "gsf-w700-wd50-r100-o28",
        700,
        50,
        100,
        28,
        include_bytes!("../assets/fonts/gsf-w700-wd50-r100-o28.ttf"),
    ),
    asset(
        "gsf-w700-wd50-r100-o36",
        700,
        50,
        100,
        36,
        include_bytes!("../assets/fonts/gsf-w700-wd50-r100-o36.ttf"),
    ),
    asset(
        "gsf-w700-wd50-r100-o45",
        700,
        50,
        100,
        45,
        include_bytes!("../assets/fonts/gsf-w700-wd50-r100-o45.ttf"),
    ),
    asset(
        "gsf-w700-wd75-r100-o12",
        700,
        75,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w700-wd75-r100-o12.ttf"),
    ),
    asset(
        "gsf-w700-wd75-r100-o22",
        700,
        75,
        100,
        22,
        include_bytes!("../assets/fonts/gsf-w700-wd75-r100-o22.ttf"),
    ),
    asset(
        "gsf-w700-wd75-r100-o28",
        700,
        75,
        100,
        28,
        include_bytes!("../assets/fonts/gsf-w700-wd75-r100-o28.ttf"),
    ),
    asset(
        "gsf-w700-wd75-r100-o36",
        700,
        75,
        100,
        36,
        include_bytes!("../assets/fonts/gsf-w700-wd75-r100-o36.ttf"),
    ),
    asset(
        "gsf-w700-wd75-r100-o45",
        700,
        75,
        100,
        45,
        include_bytes!("../assets/fonts/gsf-w700-wd75-r100-o45.ttf"),
    ),
    asset(
        "gsf-w700-wd100-r100-o12",
        700,
        100,
        100,
        12,
        include_bytes!("../assets/fonts/gsf-w700-wd100-r100-o12.ttf"),
    ),
    asset(
        "gsf-w700-wd100-r100-o22",
        700,
        100,
        100,
        22,
        include_bytes!("../assets/fonts/gsf-w700-wd100-r100-o22.ttf"),
    ),
    asset(
        "gsf-w700-wd100-r100-o28",
        700,
        100,
        100,
        28,
        include_bytes!("../assets/fonts/gsf-w700-wd100-r100-o28.ttf"),
    ),
    asset(
        "gsf-w700-wd100-r100-o36",
        700,
        100,
        100,
        36,
        include_bytes!("../assets/fonts/gsf-w700-wd100-r100-o36.ttf"),
    ),
    asset(
        "gsf-w700-wd100-r100-o45",
        700,
        100,
        100,
        45,
        include_bytes!("../assets/fonts/gsf-w700-wd100-r100-o45.ttf"),
    ),
];

/// The script's axis table, for tests that compare the files with the source of truth.
pub const MANIFEST: &str = include_str!("../assets/fonts/instances.tsv");

/// `GoogleSansFlex.opticalSizeFor` from Type.kt.
pub const fn optical_size_for(font_size: f32) -> u16 {
    if font_size <= 12.0 {
        12
    } else if font_size <= 14.0 {
        14
    } else if font_size <= 18.0 {
        16
    } else if font_size <= 24.0 {
        22
    } else if font_size <= 30.0 {
        28
    } else if font_size <= 40.0 {
        36
    } else {
        45
    }
}

/// Find the cut file for a set of axes, if the scale uses that combination.
pub const fn font_name_for(
    weight: u16,
    width: u16,
    round: u16,
    optical_size: u16,
) -> Option<&'static str> {
    let mut i = 0;
    while i < FONTS.len() {
        let font = FONTS[i];
        if font.weight == weight
            && font.width == width
            && font.round == round
            && font.optical_size == optical_size
        {
            return Some(font.name);
        }
        i += 1;
    }
    None
}

/// One text style: its size, line box, tracking and the static font face it uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeStyle {
    /// The role's name in Type.kt, e.g. `titleMediumEmphasized`.
    pub name: &'static str,
    /// The cut font family name.
    pub font: &'static str,
    /// Font size in points (one Android sp).
    pub size: f32,
    /// Line height in points.
    pub line_height: f32,
    /// Extra spacing between letters, in points.
    pub letter_spacing: f32,
    /// Weight axis value.
    pub weight: u16,
    /// Width axis value.
    pub width: u16,
    /// Roundness axis value, 0 or 100.
    pub round: u16,
    /// Optical size axis value.
    pub optical_size: u16,
}

impl TypeStyle {
    /// The egui font family for this style.
    pub fn font_family(&self) -> FontFamily {
        FontFamily::Name(Arc::from(self.font))
    }

    /// The egui font id for this style.
    pub fn font_id(&self) -> FontId {
        FontId::new(self.size, self.font_family())
    }

    /// Rich text with this style's family, size, tracking and line height.
    pub fn rich_text(&self, text: impl Into<String>) -> RichText {
        RichText::new(text)
            .font(self.font_id())
            .line_height(Some(self.line_height))
            .extra_letter_spacing(self.letter_spacing)
    }

    /// A text format that carries the style into a [`LayoutJob`].
    pub fn text_format(&self, color: Color32) -> TextFormat {
        TextFormat {
            font_id: self.font_id(),
            extra_letter_spacing: self.letter_spacing,
            line_height: Some(self.line_height),
            color,
            ..Default::default()
        }
    }

    /// A single-section layout job with the style's line height and tracking.
    pub fn layout_job(&self, text: impl Into<String>, color: Color32) -> LayoutJob {
        LayoutJob::single_section(text.into(), self.text_format(color))
    }

    /// The emphasised partner of this role, as the kit defines it.
    ///
    /// Returns `None` for a style with no emphasised partner in the scale.
    pub fn emphasized(&self) -> Option<TypeStyle> {
        TYPE_SCALE.named(&format!("{}Emphasized", self.name))
    }

    /// This style on the width axis, for `NarrowingText`.
    ///
    /// Returns `None` when no static cut exists at that width.
    pub fn narrowed(&self, width: u16) -> Option<TypeStyle> {
        let font = font_name_for(self.weight, width, self.round, self.optical_size)?;
        Some(TypeStyle {
            font,
            width,
            ..*self
        })
    }
}

const fn style(
    name: &'static str,
    size: u16,
    line: u16,
    weight: u16,
    tracking: f32,
    round: u16,
) -> TypeStyle {
    let optical_size = optical_size_for(size as f32);
    let font = match font_name_for(weight, 100, round, optical_size) {
        Some(name) => name,
        None => "",
    };
    TypeStyle {
        name,
        font,
        size: size as f32,
        line_height: line as f32,
        letter_spacing: tracking,
        weight,
        width: 100,
        round,
        optical_size,
    }
}

/// The Expressive type scale: fifteen roles and their emphasised partners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale {
    pub display_large: TypeStyle,
    pub display_medium: TypeStyle,
    pub display_small: TypeStyle,
    pub headline_large: TypeStyle,
    pub headline_medium: TypeStyle,
    pub headline_small: TypeStyle,
    pub title_large: TypeStyle,
    pub title_medium: TypeStyle,
    pub title_small: TypeStyle,
    pub body_large: TypeStyle,
    pub body_medium: TypeStyle,
    pub body_small: TypeStyle,
    pub label_large: TypeStyle,
    pub label_medium: TypeStyle,
    pub label_small: TypeStyle,
    pub display_large_emphasized: TypeStyle,
    pub display_medium_emphasized: TypeStyle,
    pub display_small_emphasized: TypeStyle,
    pub headline_large_emphasized: TypeStyle,
    pub headline_medium_emphasized: TypeStyle,
    pub headline_small_emphasized: TypeStyle,
    pub title_large_emphasized: TypeStyle,
    pub title_medium_emphasized: TypeStyle,
    pub title_small_emphasized: TypeStyle,
    pub body_large_emphasized: TypeStyle,
    pub body_medium_emphasized: TypeStyle,
    pub body_small_emphasized: TypeStyle,
    pub label_large_emphasized: TypeStyle,
    pub label_medium_emphasized: TypeStyle,
    pub label_small_emphasized: TypeStyle,
}

impl TypeScale {
    /// Every style, in the order `allStyles()` uses in the Android kit.
    pub const fn all(&self) -> [TypeStyle; 30] {
        [
            self.body_large,
            self.body_medium,
            self.title_medium,
            self.label_large,
            self.title_small,
            self.label_medium,
            self.body_small,
            self.label_small,
            self.title_large,
            self.headline_small,
            self.headline_medium,
            self.headline_large,
            self.display_small,
            self.display_medium,
            self.display_large,
            self.title_medium_emphasized,
            self.body_large_emphasized,
            self.body_medium_emphasized,
            self.label_large_emphasized,
            self.title_small_emphasized,
            self.label_medium_emphasized,
            self.body_small_emphasized,
            self.label_small_emphasized,
            self.title_large_emphasized,
            self.headline_small_emphasized,
            self.headline_medium_emphasized,
            self.headline_large_emphasized,
            self.display_small_emphasized,
            self.display_medium_emphasized,
            self.display_large_emphasized,
        ]
    }

    /// A style by its Kotlin role name, e.g. `bodyMedium`.
    pub fn named(&self, name: &str) -> Option<TypeStyle> {
        self.all().into_iter().find(|style| style.name == name)
    }
}

/// The Expressive type scale.
pub const TYPE_SCALE: TypeScale = TypeScale {
    display_large: style("displayLarge", 57, 64, 400, -0.25, 0),
    display_medium: style("displayMedium", 45, 52, 400, -0.5, 0),
    display_small: style("displaySmall", 36, 44, 400, -0.3, 0),
    headline_large: style("headlineLarge", 32, 40, 400, 0.0, 0),
    headline_medium: style("headlineMedium", 28, 36, 400, 0.0, 0),
    headline_small: style("headlineSmall", 24, 32, 400, 0.0, 0),
    title_large: style("titleLarge", 22, 28, 400, 0.0, 0),
    title_medium: style("titleMedium", 16, 24, 500, 0.1, 0),
    title_small: style("titleSmall", 14, 20, 500, 0.1, 0),
    body_large: style("bodyLarge", 16, 24, 400, 0.0, 0),
    body_medium: style("bodyMedium", 14, 20, 400, 0.0, 0),
    body_small: style("bodySmall", 12, 16, 400, 0.0, 0),
    label_large: style("labelLarge", 14, 20, 500, 0.0, 0),
    label_medium: style("labelMedium", 12, 16, 500, 0.0, 0),
    label_small: style("labelSmall", 11, 16, 500, 0.0, 0),
    display_large_emphasized: style("displayLargeEmphasized", 57, 64, 700, -0.25, 100),
    display_medium_emphasized: style("displayMediumEmphasized", 45, 52, 700, -0.5, 100),
    display_small_emphasized: style("displaySmallEmphasized", 36, 44, 700, -0.3, 100),
    headline_large_emphasized: style("headlineLargeEmphasized", 32, 40, 700, 0.0, 100),
    headline_medium_emphasized: style("headlineMediumEmphasized", 28, 36, 700, 0.0, 100),
    headline_small_emphasized: style("headlineSmallEmphasized", 24, 32, 700, 0.0, 100),
    title_large_emphasized: style("titleLargeEmphasized", 22, 28, 700, 0.0, 100),
    title_medium_emphasized: style("titleMediumEmphasized", 16, 24, 600, 0.1, 100),
    title_small_emphasized: style("titleSmallEmphasized", 14, 20, 600, 0.1, 100),
    body_large_emphasized: style("bodyLargeEmphasized", 16, 24, 600, 0.0, 100),
    body_medium_emphasized: style("bodyMediumEmphasized", 14, 20, 600, 0.0, 100),
    body_small_emphasized: style("bodySmallEmphasized", 12, 16, 700, 0.0, 100),
    label_large_emphasized: style("labelLargeEmphasized", 14, 20, 600, 0.0, 100),
    label_medium_emphasized: style("labelMediumEmphasized", 12, 16, 600, 0.0, 100),
    label_small_emphasized: style("labelSmallEmphasized", 11, 16, 700, 0.0, 100),
};

/// egui's built-in text styles and a named style for each Expressive role.
pub fn text_styles() -> BTreeMap<TextStyle, FontId> {
    let mut styles = BTreeMap::new();
    styles.insert(TextStyle::Small, TYPE_SCALE.body_small.font_id());
    styles.insert(TextStyle::Body, TYPE_SCALE.body_medium.font_id());
    styles.insert(TextStyle::Button, TYPE_SCALE.label_large.font_id());
    styles.insert(TextStyle::Heading, TYPE_SCALE.title_large.font_id());
    styles.insert(
        TextStyle::Monospace,
        FontId::new(14.0, FontFamily::Monospace),
    );
    for role in TYPE_SCALE.all() {
        styles.insert(TextStyle::Name(Arc::from(role.name)), role.font_id());
    }
    styles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_role_matches_type_kt() {
        // name, size, line, weight, tracking, round, optical size
        let expected = [
            ("displayLarge", 57, 64, 400, -0.25, 0, 45),
            ("displayMedium", 45, 52, 400, -0.5, 0, 45),
            ("displaySmall", 36, 44, 400, -0.3, 0, 36),
            ("headlineLarge", 32, 40, 400, 0.0, 0, 36),
            ("headlineMedium", 28, 36, 400, 0.0, 0, 28),
            ("headlineSmall", 24, 32, 400, 0.0, 0, 22),
            ("titleLarge", 22, 28, 400, 0.0, 0, 22),
            ("titleMedium", 16, 24, 500, 0.1, 0, 16),
            ("titleSmall", 14, 20, 500, 0.1, 0, 14),
            ("bodyLarge", 16, 24, 400, 0.0, 0, 16),
            ("bodyMedium", 14, 20, 400, 0.0, 0, 14),
            ("bodySmall", 12, 16, 400, 0.0, 0, 12),
            ("labelLarge", 14, 20, 500, 0.0, 0, 14),
            ("labelMedium", 12, 16, 500, 0.0, 0, 12),
            ("labelSmall", 11, 16, 500, 0.0, 0, 12),
            ("displayLargeEmphasized", 57, 64, 700, -0.25, 100, 45),
            ("displayMediumEmphasized", 45, 52, 700, -0.5, 100, 45),
            ("displaySmallEmphasized", 36, 44, 700, -0.3, 100, 36),
            ("headlineLargeEmphasized", 32, 40, 700, 0.0, 100, 36),
            ("headlineMediumEmphasized", 28, 36, 700, 0.0, 100, 28),
            ("headlineSmallEmphasized", 24, 32, 700, 0.0, 100, 22),
            ("titleLargeEmphasized", 22, 28, 700, 0.0, 100, 22),
            ("titleMediumEmphasized", 16, 24, 600, 0.1, 100, 16),
            ("titleSmallEmphasized", 14, 20, 600, 0.1, 100, 14),
            ("bodyLargeEmphasized", 16, 24, 600, 0.0, 100, 16),
            ("bodyMediumEmphasized", 14, 20, 600, 0.0, 100, 14),
            ("bodySmallEmphasized", 12, 16, 700, 0.0, 100, 12),
            ("labelLargeEmphasized", 14, 20, 600, 0.0, 100, 14),
            ("labelMediumEmphasized", 12, 16, 600, 0.0, 100, 12),
            ("labelSmallEmphasized", 11, 16, 700, 0.0, 100, 12),
        ];
        assert_eq!(TYPE_SCALE.all().len(), expected.len());
        for (name, size, line, weight, tracking, round, opsz) in expected {
            let role = TYPE_SCALE
                .named(name)
                .unwrap_or_else(|| panic!("missing role {name}"));
            assert_eq!(role.size, size as f32, "{name} size");
            assert_eq!(role.line_height, line as f32, "{name} line height");
            assert_eq!(role.weight, weight, "{name} weight");
            assert_eq!(role.letter_spacing, tracking, "{name} tracking");
            assert_eq!(role.round, round, "{name} round");
            assert_eq!(role.optical_size, opsz, "{name} optical size");
            assert!(!role.font.is_empty(), "{name} has no cut font");
        }
    }

    #[test]
    fn optical_sizes_match_the_kotlin_thresholds() {
        for (size, opsz) in [
            (11.0, 12),
            (12.0, 12),
            (13.0, 14),
            (14.0, 14),
            (18.0, 16),
            (19.0, 22),
            (24.0, 22),
            (30.0, 28),
            (40.0, 36),
            (41.0, 45),
        ] {
            assert_eq!(optical_size_for(size), opsz, "size {size}");
        }
    }

    #[test]
    fn every_cut_font_parses_and_names_its_axes() {
        for font in FONTS {
            let face = ttf_parser::Face::parse(font.bytes, 0)
                .unwrap_or_else(|err| panic!("{} does not parse: {err}", font.name));
            assert!(!font.bytes.is_empty());
            assert!(
                face.raw_face()
                    .table(ttf_parser::Tag::from_bytes(b"fvar"))
                    .is_none(),
                "{} is still variable",
                font.name
            );
            let postscript = face
                .names()
                .into_iter()
                .filter(|name| name.name_id == 6)
                .filter_map(|name| name.to_string())
                .any(|name| name == font.name);
            assert!(postscript, "{} has no matching PostScript name", font.name);
        }
    }

    #[test]
    fn cut_axes_match_the_script_manifest() {
        let mut rows = MANIFEST.lines();
        assert_eq!(rows.next(), Some("name\twght\twdth\tROND\topsz\tbytes"));
        let mut count = 0;
        for row in rows {
            let fields: Vec<&str> = row.split('\t').collect();
            assert_eq!(fields.len(), 6, "bad manifest row {row:?}");
            let font = FONTS
                .iter()
                .find(|font| font.name == fields[0])
                .unwrap_or_else(|| panic!("manifest has unknown cut {}", fields[0]));
            assert_eq!(font.weight.to_string(), fields[1]);
            assert_eq!(font.width.to_string(), fields[2]);
            assert_eq!(font.round.to_string(), fields[3]);
            assert_eq!(font.optical_size.to_string(), fields[4]);
            assert_eq!(
                font.bytes.len().to_string(),
                fields[5],
                "{} size changed",
                font.name
            );
            count += 1;
        }
        assert_eq!(count, FONTS.len());
    }

    #[test]
    fn helpers_resolve_roles_and_widths() {
        assert_eq!(
            TYPE_SCALE.title_medium.emphasized(),
            Some(TYPE_SCALE.title_medium_emphasized)
        );
        assert_eq!(
            TYPE_SCALE.body_small.emphasized(),
            Some(TYPE_SCALE.body_small_emphasized)
        );
        assert_eq!(
            TYPE_SCALE.label_small.narrowed(75).map(|style| style.font),
            Some("gsf-w500-wd75-r0-o12")
        );
        assert_eq!(
            TYPE_SCALE
                .display_large
                .narrowed(50)
                .map(|style| style.font),
            Some("gsf-w400-wd50-r0-o45")
        );
        assert_eq!(TYPE_SCALE.headline_small.narrowed(82), None);
        let styles = text_styles();
        assert_eq!(styles[&TextStyle::Body], TYPE_SCALE.body_medium.font_id());
        assert_eq!(
            styles[&TextStyle::Name("displayLarge".into())],
            TYPE_SCALE.display_large.font_id()
        );
    }
}
