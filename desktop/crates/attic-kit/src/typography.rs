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

/// The nearest shipped cut for a set of card-text axes.
///
/// The Recap cut list in DESIGN.md asks for weight 800, tabular figures and widths down to 50.
/// Those instances are not shipped, so the nearest face is used: the requested optical size,
/// then weight, roundness and width. The returned name is the egui family to load.
pub const fn nearest_cut(weight: u16, width: u16, round: u16, optical_size: u16) -> &'static str {
    let opsz = [optical_size, 45, 36, 28, 22, 16, 14, 12];
    let weights = [weight, 700, 600, 500, 400];
    let rounds = [round, 100, 0];
    let widths = [width, 100, 75, 50];
    let mut a = 0;
    while a < opsz.len() {
        let mut b = 0;
        while b < weights.len() {
            let mut c = 0;
            while c < rounds.len() {
                let mut d = 0;
                while d < widths.len() {
                    if let Some(name) = font_name_for(weights[b], widths[d], rounds[c], opsz[a]) {
                        return name;
                    }
                    d += 1;
                }
                c += 1;
            }
            b += 1;
        }
        a += 1;
    }
    TYPE_SCALE.body_medium.font
}

/// `cardText` from `ExpressiveRecapCards.kt`: a style at card axes, before the canvas scales it.
///
/// `tracking` is in em, as in the Kotlin helper. Dynamic card text (a dial's labels) builds its
/// style here; fixed roles use [`RecapStyle`].
pub const fn recap_text(
    size: f32,
    line: f32,
    weight: u16,
    width: u16,
    round: u16,
    tracking: f32,
) -> TypeStyle {
    let optical_size = optical_size_for(size);
    TypeStyle {
        name: "cardText",
        font: nearest_cut(weight, width, round, optical_size),
        size,
        line_height: line,
        letter_spacing: tracking * size,
        weight,
        width,
        round,
        optical_size,
    }
}

/// The named card and Recap-page text roles from DESIGN.md's Recap sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecapStyle {
    /// `card_text(18, 24, 600, round = false)`.
    CardLabel,
    /// `card_text(16, 23, 500, round = false)`.
    CardBody,
    /// The period pill at the card's foot.
    CardFooterPeriod,
    /// "Attic" beside the mark.
    CardFooterName,
    /// Intro's headline.
    CardIntroHeadline,
    /// Intro's body line.
    CardIntroBody,
    /// One digit in Intro's grid.
    CardIntroDigit,
    /// Minutes' closing line.
    CardMinutesDetail,
    /// "minutes" under the figure.
    CardMinutesUnit,
    /// The large Minutes figure.
    CardMinutesFigure,
    /// A ranked song or artist's rank.
    CardRank,
    /// A play-count figure in the sunny badge.
    CardBadgeFigure,
    /// "plays" in the sunny badge.
    CardBadgeWord,
    /// The Top song card's title.
    CardTopSongTitle,
    /// The Top song card's artist.
    CardTopSongArtist,
    /// The Top songs and Top artists headlines.
    CardListHeadline,
    /// The first row's title in a ranked list.
    CardListFirstTitle,
    /// A later row's title in a ranked list.
    CardListTitle,
    /// A ranked row's artist or minutes line.
    CardListSubtitle,
    /// A ranked row's play count.
    CardPlayCount,
    /// The word under a play count.
    CardPlayCountWord,
    /// The Top artist card's name.
    CardTopArtistName,
    /// The first name on the Top artists card.
    CardTopArtistsName,
    /// The minutes on the Top artists card.
    CardTopArtistsMinutes,
    /// Percent figures in the languages treemap, largest first.
    CardLanguagesPercent1,
    CardLanguagesPercent2,
    CardLanguagesPercent3,
    CardLanguagesPercent4,
    CardLanguagesPercent5,
    /// Language names in the treemap, largest first.
    CardLanguagesName1,
    CardLanguagesName2,
    CardLanguagesName3,
    CardLanguagesName4,
    CardLanguagesName5,
    /// The listening clock's headline.
    CardClockHeadline,
    /// The Highlights headline.
    CardHighlightsHeadline,
    /// A Highlights figure.
    CardHighlightsFigure,
    /// A Highlights line.
    CardHighlightsLine,
    /// The Summary headline.
    CardSummaryHeadline,
    /// A small label on the Summary card.
    CardSummaryLabel,
    /// A title on the Summary card.
    CardSummaryTitle,
    /// The Summary card's Minutes figure.
    CardSummaryMinutes,
    /// The Summary card's "Mostly in" name.
    CardSummaryMostlyIn,
    /// The page's wide Minutes tile.
    PageMinutesStat,
}

impl RecapStyle {
    /// Every named Recap style, in the order they appear on the cards and page.
    pub const ALL: [Self; 44] = [
        Self::CardLabel,
        Self::CardBody,
        Self::CardFooterPeriod,
        Self::CardFooterName,
        Self::CardIntroHeadline,
        Self::CardIntroBody,
        Self::CardIntroDigit,
        Self::CardMinutesDetail,
        Self::CardMinutesUnit,
        Self::CardMinutesFigure,
        Self::CardRank,
        Self::CardBadgeFigure,
        Self::CardBadgeWord,
        Self::CardTopSongTitle,
        Self::CardTopSongArtist,
        Self::CardListHeadline,
        Self::CardListFirstTitle,
        Self::CardListTitle,
        Self::CardListSubtitle,
        Self::CardPlayCount,
        Self::CardPlayCountWord,
        Self::CardTopArtistName,
        Self::CardTopArtistsName,
        Self::CardTopArtistsMinutes,
        Self::CardLanguagesPercent1,
        Self::CardLanguagesPercent2,
        Self::CardLanguagesPercent3,
        Self::CardLanguagesPercent4,
        Self::CardLanguagesPercent5,
        Self::CardLanguagesName1,
        Self::CardLanguagesName2,
        Self::CardLanguagesName3,
        Self::CardLanguagesName4,
        Self::CardLanguagesName5,
        Self::CardClockHeadline,
        Self::CardHighlightsHeadline,
        Self::CardHighlightsFigure,
        Self::CardHighlightsLine,
        Self::CardSummaryHeadline,
        Self::CardSummaryLabel,
        Self::CardSummaryTitle,
        Self::CardSummaryMinutes,
        Self::CardSummaryMostlyIn,
        Self::PageMinutesStat,
    ];

    /// This role's Kotlin-ish name, for the style's `name` field.
    pub const fn name(self) -> &'static str {
        match self {
            Self::CardLabel => "cardLabel",
            Self::CardBody => "cardBody",
            Self::CardFooterPeriod => "cardFooterPeriod",
            Self::CardFooterName => "cardFooterName",
            Self::CardIntroHeadline => "cardIntroHeadline",
            Self::CardIntroBody => "cardIntroBody",
            Self::CardIntroDigit => "cardIntroDigit",
            Self::CardMinutesDetail => "cardMinutesDetail",
            Self::CardMinutesUnit => "cardMinutesUnit",
            Self::CardMinutesFigure => "cardMinutesFigure",
            Self::CardRank => "cardRank",
            Self::CardBadgeFigure => "cardBadgeFigure",
            Self::CardBadgeWord => "cardBadgeWord",
            Self::CardTopSongTitle => "cardTopSongTitle",
            Self::CardTopSongArtist => "cardTopSongArtist",
            Self::CardListHeadline => "cardListHeadline",
            Self::CardListFirstTitle => "cardListFirstTitle",
            Self::CardListTitle => "cardListTitle",
            Self::CardListSubtitle => "cardListSubtitle",
            Self::CardPlayCount => "cardPlayCount",
            Self::CardPlayCountWord => "cardPlayCountWord",
            Self::CardTopArtistName => "cardTopArtistName",
            Self::CardTopArtistsName => "cardTopArtistsName",
            Self::CardTopArtistsMinutes => "cardTopArtistsMinutes",
            Self::CardLanguagesPercent1 => "cardLanguagesPercent1",
            Self::CardLanguagesPercent2 => "cardLanguagesPercent2",
            Self::CardLanguagesPercent3 => "cardLanguagesPercent3",
            Self::CardLanguagesPercent4 => "cardLanguagesPercent4",
            Self::CardLanguagesPercent5 => "cardLanguagesPercent5",
            Self::CardLanguagesName1 => "cardLanguagesName1",
            Self::CardLanguagesName2 => "cardLanguagesName2",
            Self::CardLanguagesName3 => "cardLanguagesName3",
            Self::CardLanguagesName4 => "cardLanguagesName4",
            Self::CardLanguagesName5 => "cardLanguagesName5",
            Self::CardClockHeadline => "cardClockHeadline",
            Self::CardHighlightsHeadline => "cardHighlightsHeadline",
            Self::CardHighlightsFigure => "cardHighlightsFigure",
            Self::CardHighlightsLine => "cardHighlightsLine",
            Self::CardSummaryHeadline => "cardSummaryHeadline",
            Self::CardSummaryLabel => "cardSummaryLabel",
            Self::CardSummaryTitle => "cardSummaryTitle",
            Self::CardSummaryMinutes => "cardSummaryMinutes",
            Self::CardSummaryMostlyIn => "cardSummaryMostlyIn",
            Self::PageMinutesStat => "pageMinutesStat",
        }
    }

    /// The face and metrics for this role.
    pub const fn type_style(self) -> TypeStyle {
        let axes = match self {
            Self::CardLabel => (18.0, 24.0, 600, 100, 0, 0.0),
            Self::CardBody => (16.0, 23.0, 500, 100, 0, 0.0),
            Self::CardFooterPeriod => (13.0, 16.0, 600, 100, 0, 0.0),
            Self::CardFooterName => (16.0, 20.0, 700, 100, 100, 0.0),
            Self::CardIntroHeadline => (54.0, 52.0, 800, 100, 100, -0.02),
            Self::CardIntroBody => (17.0, 24.0, 500, 100, 0, 0.0),
            Self::CardIntroDigit => (104.0, 104.0, 800, 100, 100, 0.0),
            Self::CardMinutesDetail => (18.0, 26.0, 500, 100, 0, 0.0),
            Self::CardMinutesUnit => (49.0, 52.0, 800, 100, 100, 0.0),
            Self::CardMinutesFigure => (156.0, 128.0, 800, 50, 100, -0.01),
            Self::CardRank => (22.0, 22.0, 800, 100, 100, 0.0),
            Self::CardBadgeFigure => (36.0, 34.0, 800, 100, 100, 0.0),
            Self::CardBadgeWord => (13.0, 16.0, 700, 100, 100, 0.0),
            Self::CardTopSongTitle => (34.0, 36.0, 800, 100, 100, -0.02),
            Self::CardTopSongArtist => (15.0, 20.0, 500, 100, 0, 0.0),
            Self::CardListHeadline => (36.0, 38.0, 800, 100, 100, -0.02),
            Self::CardListFirstTitle => (20.0, 23.0, 800, 100, 100, 0.0),
            Self::CardListTitle => (16.0, 21.0, 700, 100, 0, 0.0),
            Self::CardListSubtitle => (13.0, 17.0, 500, 100, 0, 0.0),
            Self::CardPlayCount => (19.0, 20.0, 800, 100, 0, 0.0),
            Self::CardPlayCountWord => (10.0, 12.0, 600, 100, 0, 0.0),
            Self::CardTopArtistName => (52.0, 60.0, 800, 100, 100, -0.02),
            Self::CardTopArtistsName => (24.0, 28.0, 800, 100, 100, 0.0),
            Self::CardTopArtistsMinutes => (14.0, 20.0, 500, 100, 0, 0.0),
            Self::CardLanguagesPercent1 => (68.0, 66.0, 800, 50, 100, 0.0),
            Self::CardLanguagesPercent2 => (60.0, 56.0, 800, 72, 100, 0.0),
            Self::CardLanguagesPercent3 => (44.0, 42.0, 800, 72, 100, 0.0),
            Self::CardLanguagesPercent4 => (24.0, 26.0, 800, 72, 100, 0.0),
            Self::CardLanguagesPercent5 => (24.0, 26.0, 800, 72, 100, 0.0),
            Self::CardLanguagesName1 => (28.0, 34.0, 800, 100, 100, 0.0),
            Self::CardLanguagesName2 => (20.0, 26.0, 700, 100, 100, 0.0),
            Self::CardLanguagesName3 => (16.0, 22.0, 700, 100, 100, 0.0),
            Self::CardLanguagesName4 => (12.0, 16.0, 600, 100, 100, 0.0),
            Self::CardLanguagesName5 => (10.5, 16.0, 600, 50, 100, 0.0),
            Self::CardClockHeadline => (56.0, 58.0, 800, 100, 100, -0.02),
            Self::CardHighlightsHeadline => (48.0, 48.0, 800, 100, 100, -0.02),
            Self::CardHighlightsFigure => (40.0, 42.0, 800, 80, 100, 0.0),
            Self::CardHighlightsLine => (14.0, 19.0, 500, 100, 0, 0.0),
            Self::CardSummaryHeadline => (33.0, 38.0, 800, 100, 100, -0.02),
            Self::CardSummaryLabel => (13.0, 16.0, 600, 100, 0, 0.0),
            Self::CardSummaryTitle => (19.0, 24.0, 800, 100, 100, 0.0),
            Self::CardSummaryMinutes => (56.0, 58.0, 800, 66, 100, 0.0),
            Self::CardSummaryMostlyIn => (30.0, 34.0, 800, 100, 100, 0.0),
            Self::PageMinutesStat => (57.0, 60.0, 800, 88, 100, -0.0175),
        };
        let (size, line, weight, width, round, tracking) = axes;
        let mut style = recap_text(size, line, weight, width, round, tracking);
        style.name = self.name();
        style
    }
}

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
    fn every_recap_style_resolves_to_a_shipped_cut() {
        let mut names = std::collections::BTreeSet::new();
        for role in RecapStyle::ALL {
            let style = role.type_style();
            assert!(
                names.insert(style.name),
                "duplicate style name {}",
                style.name
            );
            assert!(
                FONTS.iter().any(|font| font.name == style.font),
                "{} has no cut font {}",
                role.name(),
                style.font
            );
            assert_eq!(style.optical_size, optical_size_for(style.size));
        }
    }

    #[test]
    fn recap_substitutions_use_the_nearest_shipped_cut() {
        // DESIGN.md asks for weight 800, which has no shipped instance; the heavy card roles
        // take the weight-700 rounded cut at the same optical size.
        let digit = RecapStyle::CardIntroDigit.type_style();
        assert_eq!(digit.weight, 800);
        assert_eq!(digit.font, "gsf-w700-wd100-r100-o45");
        // Narrow widths take the nearest of 50, 75 and 100.
        let percent = RecapStyle::CardLanguagesPercent1.type_style();
        assert_eq!(percent.width, 50);
        assert_eq!(percent.font, "gsf-w700-wd50-r100-o45");
        let highlights = RecapStyle::CardHighlightsFigure.type_style();
        assert_eq!(highlights.width, 80);
        assert_eq!(highlights.font, "gsf-w700-wd100-r100-o36");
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
