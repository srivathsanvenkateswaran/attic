//! Text through the kit's scale, never egui's built-in fonts.
//!
//! A `TextStyle` names one row of DESIGN.md's scale. The fifteen roles and their emphasised
//! partners are the entries of [`TYPE_SCALE`]; the kit styles are the copies components make of a
//! role. Text is drawn with a `LayoutJob` carrying the style's font, size, tracking and line box.
//! One line keeps the galley's natural height; a wrapping line uses the style's line height.

use std::collections::HashMap;

use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Color32, FontId, Id, Rect, Response, Role, Ui, Vec2, WidgetInfo};

use crate::foundation::scheme_scope::scheme;
use crate::typography::{TYPE_SCALE, TypeStyle, font_name_for};

const NARROW_CACHE_ID: &str = "attic_kit::narrowing_cache";

/// Every text style a screen or component can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextStyle {
    /// 57/64, weight 400.
    DisplayLarge,
    /// 45/52, weight 400.
    DisplayMedium,
    /// 36/44, weight 400.
    DisplaySmall,
    /// 32/40, weight 400.
    HeadlineLarge,
    /// 28/36, weight 400.
    HeadlineMedium,
    /// 24/32, weight 400.
    HeadlineSmall,
    /// 22/28, weight 400.
    TitleLarge,
    /// 16/24, weight 500.
    TitleMedium,
    /// 14/20, weight 500.
    TitleSmall,
    /// 16/24, weight 400.
    BodyLarge,
    /// 14/20, weight 400.
    BodyMedium,
    /// 12/16, weight 400.
    BodySmall,
    /// 14/20, weight 500.
    LabelLarge,
    /// 12/16, weight 500.
    LabelMedium,
    /// 11/16, weight 500.
    LabelSmall,
    /// The rounded, heavy partner of `DisplayLarge`.
    DisplayLargeEmphasized,
    /// The rounded, heavy partner of `DisplayMedium`.
    DisplayMediumEmphasized,
    /// The rounded, heavy partner of `DisplaySmall`.
    DisplaySmallEmphasized,
    /// The rounded, heavy partner of `HeadlineLarge`.
    HeadlineLargeEmphasized,
    /// The rounded, heavy partner of `HeadlineMedium`.
    HeadlineMediumEmphasized,
    /// The rounded, heavy partner of `HeadlineSmall`.
    HeadlineSmallEmphasized,
    /// The rounded, heavy partner of `TitleLarge`.
    TitleLargeEmphasized,
    /// The rounded, heavy partner of `TitleMedium`.
    TitleMediumEmphasized,
    /// The rounded, heavy partner of `TitleSmall`.
    TitleSmallEmphasized,
    /// The rounded, heavy partner of `BodyLarge`.
    BodyLargeEmphasized,
    /// The rounded, heavy partner of `BodyMedium`.
    BodyMediumEmphasized,
    /// The rounded, heavy partner of `BodySmall`.
    BodySmallEmphasized,
    /// The rounded, heavy partner of `LabelLarge`.
    LabelLargeEmphasized,
    /// The rounded, heavy partner of `LabelMedium`.
    LabelMediumEmphasized,
    /// The rounded, heavy partner of `LabelSmall`.
    LabelSmallEmphasized,
    /// Small buttons and list labels: `labelLarge` at weight 600.
    Button,
    /// Medium buttons: `labelLarge` at 16/24, weight 600.
    ButtonMedium,
    /// Quick actions: `labelMedium` at weight 600.
    QuickAction,
    /// The selected rail label: `labelMedium` at weight 700.
    NavLabelSelected,
    /// Song and collection row titles: `bodyLarge` at 16/22, weight 500.
    RowTitle,
    /// The current song's row title: `bodyLarge` at 16/22, weight 700.
    RowTitleCurrent,
    /// A track number: `labelLarge` with tabular figures.
    RowNumber,
    /// A rank: `labelLarge` at weight 600 with tabular figures.
    RowRank,
    /// Elapsed time and counts: `labelMedium` with tabular figures.
    Figures,
    /// A settings row title: `bodyLarge` at weight 500.
    SettingTitle,
    /// The player bar's title and a dialog's song title.
    SheetHeaderTitle,
    /// Tile titles: `titleSmall` with tracking 0.
    TileTitle,
    /// Now Playing's context line.
    Context,
    /// The hero caption: `titleMedium` at 16/22, weight 600.
    CaptionTitle,
    /// The lyrics bar: `titleMedium` at 16/22, tracking 0.
    CompactTitle,
    /// Detail top bars: `titleLarge` at weight 500.
    BarTitle,
    /// Root top bars before they scroll: `displaySmallEmphasized`, tracking -0.4.
    RootTitle,
    /// Now Playing's song title.
    PlayerTitle,
    /// An album or playlist header.
    CollectionTitle,
    /// An artist header.
    ArtistTitle,
    /// Home's Recap card.
    RecapCardTitle,
    /// The Favourites pill's count.
    FavouritesCount,
    /// Browse tiles without a subtitle.
    BrowseTitle,
    /// A browse tile with a subtitle, 18/24 weight 700.
    BrowseTitleLarge,
    /// Stat tiles.
    StatValue,
    /// The extended FAB's label.
    FabLabel,
    /// A collection header's Play / Pause.
    PlayLabel,
    /// A large lyric line on a card.
    LyricLarge,
    /// The line being sung.
    LyricCurrent,
    /// Lines before and after the current lyric line.
    LyricLine,
}

impl TextStyle {
    /// Every style, in scale order followed by the kit's copies.
    pub const ALL: [TextStyle; 60] = [
        TextStyle::DisplayLarge,
        TextStyle::DisplayMedium,
        TextStyle::DisplaySmall,
        TextStyle::HeadlineLarge,
        TextStyle::HeadlineMedium,
        TextStyle::HeadlineSmall,
        TextStyle::TitleLarge,
        TextStyle::TitleMedium,
        TextStyle::TitleSmall,
        TextStyle::BodyLarge,
        TextStyle::BodyMedium,
        TextStyle::BodySmall,
        TextStyle::LabelLarge,
        TextStyle::LabelMedium,
        TextStyle::LabelSmall,
        TextStyle::DisplayLargeEmphasized,
        TextStyle::DisplayMediumEmphasized,
        TextStyle::DisplaySmallEmphasized,
        TextStyle::HeadlineLargeEmphasized,
        TextStyle::HeadlineMediumEmphasized,
        TextStyle::HeadlineSmallEmphasized,
        TextStyle::TitleLargeEmphasized,
        TextStyle::TitleMediumEmphasized,
        TextStyle::TitleSmallEmphasized,
        TextStyle::BodyLargeEmphasized,
        TextStyle::BodyMediumEmphasized,
        TextStyle::BodySmallEmphasized,
        TextStyle::LabelLargeEmphasized,
        TextStyle::LabelMediumEmphasized,
        TextStyle::LabelSmallEmphasized,
        TextStyle::Button,
        TextStyle::ButtonMedium,
        TextStyle::QuickAction,
        TextStyle::NavLabelSelected,
        TextStyle::RowTitle,
        TextStyle::RowTitleCurrent,
        TextStyle::RowNumber,
        TextStyle::RowRank,
        TextStyle::Figures,
        TextStyle::SettingTitle,
        TextStyle::SheetHeaderTitle,
        TextStyle::TileTitle,
        TextStyle::Context,
        TextStyle::CaptionTitle,
        TextStyle::CompactTitle,
        TextStyle::BarTitle,
        TextStyle::RootTitle,
        TextStyle::PlayerTitle,
        TextStyle::CollectionTitle,
        TextStyle::ArtistTitle,
        TextStyle::RecapCardTitle,
        TextStyle::FavouritesCount,
        TextStyle::BrowseTitle,
        TextStyle::BrowseTitleLarge,
        TextStyle::StatValue,
        TextStyle::FabLabel,
        TextStyle::PlayLabel,
        TextStyle::LyricLarge,
        TextStyle::LyricCurrent,
        TextStyle::LyricLine,
    ];

    /// The Kotlin role name this style names, e.g. `bodyMedium`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::DisplayLarge => "displayLarge",
            Self::DisplayMedium => "displayMedium",
            Self::DisplaySmall => "displaySmall",
            Self::HeadlineLarge => "headlineLarge",
            Self::HeadlineMedium => "headlineMedium",
            Self::HeadlineSmall => "headlineSmall",
            Self::TitleLarge => "titleLarge",
            Self::TitleMedium => "titleMedium",
            Self::TitleSmall => "titleSmall",
            Self::BodyLarge => "bodyLarge",
            Self::BodyMedium => "bodyMedium",
            Self::BodySmall => "bodySmall",
            Self::LabelLarge => "labelLarge",
            Self::LabelMedium => "labelMedium",
            Self::LabelSmall => "labelSmall",
            Self::DisplayLargeEmphasized => "displayLargeEmphasized",
            Self::DisplayMediumEmphasized => "displayMediumEmphasized",
            Self::DisplaySmallEmphasized => "displaySmallEmphasized",
            Self::HeadlineLargeEmphasized => "headlineLargeEmphasized",
            Self::HeadlineMediumEmphasized => "headlineMediumEmphasized",
            Self::HeadlineSmallEmphasized => "headlineSmallEmphasized",
            Self::TitleLargeEmphasized => "titleLargeEmphasized",
            Self::TitleMediumEmphasized => "titleMediumEmphasized",
            Self::TitleSmallEmphasized => "titleSmallEmphasized",
            Self::BodyLargeEmphasized => "bodyLargeEmphasized",
            Self::BodyMediumEmphasized => "bodyMediumEmphasized",
            Self::BodySmallEmphasized => "bodySmallEmphasized",
            Self::LabelLargeEmphasized => "labelLargeEmphasized",
            Self::LabelMediumEmphasized => "labelMediumEmphasized",
            Self::LabelSmallEmphasized => "labelSmallEmphasized",
            Self::Button => "button",
            Self::ButtonMedium => "buttonMedium",
            Self::QuickAction => "quickAction",
            Self::NavLabelSelected => "navLabelSelected",
            Self::RowTitle => "rowTitle",
            Self::RowTitleCurrent => "rowTitleCurrent",
            Self::RowNumber => "rowNumber",
            Self::RowRank => "rowRank",
            Self::Figures => "figures",
            Self::SettingTitle => "settingTitle",
            Self::SheetHeaderTitle => "sheetHeaderTitle",
            Self::TileTitle => "tileTitle",
            Self::Context => "context",
            Self::CaptionTitle => "captionTitle",
            Self::CompactTitle => "compactTitle",
            Self::BarTitle => "barTitle",
            Self::RootTitle => "rootTitle",
            Self::PlayerTitle => "playerTitle",
            Self::CollectionTitle => "collectionTitle",
            Self::ArtistTitle => "artistTitle",
            Self::RecapCardTitle => "recapCardTitle",
            Self::FavouritesCount => "favouritesCount",
            Self::BrowseTitle => "browseTitle",
            Self::BrowseTitleLarge => "browseTitleLarge",
            Self::StatValue => "statValue",
            Self::FabLabel => "fabLabel",
            Self::PlayLabel => "playLabel",
            Self::LyricLarge => "lyricLarge",
            Self::LyricCurrent => "lyricCurrent",
            Self::LyricLine => "lyricLine",
        }
    }

    /// A style by its Kotlin role name, e.g. `rowTitle`.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.name() == name)
    }

    /// This style's emphasised partner, looked up in the cut type scale.
    pub fn emphasized(self) -> Option<Self> {
        Self::named(&format!("{}Emphasized", self.name()))
    }

    /// The same style on the width axis, for narrowing text.
    pub fn narrowed(self, width: u16) -> TypeStyle {
        let style = self.type_style();
        style.narrowed(width).unwrap_or(style)
    }

    /// The static face and metrics for this style.
    pub fn type_style(self) -> TypeStyle {
        if let Some(style) = TYPE_SCALE.named(self.name()) {
            return style;
        }
        let (size, line, weight, tracking, round, optical_size) = match self {
            Self::Button => (14, 20, 600, 0.0, 0, 14),
            Self::ButtonMedium => (16, 24, 600, 0.0, 0, 14),
            Self::QuickAction => (12, 16, 600, 0.0, 0, 12),
            Self::NavLabelSelected => (12, 16, 700, 0.0, 0, 12),
            Self::RowTitle => (16, 22, 500, 0.0, 0, 16),
            Self::RowTitleCurrent => (16, 22, 700, 0.0, 0, 16),
            Self::RowNumber => (14, 20, 500, 0.0, 0, 14),
            Self::RowRank => (14, 20, 600, 0.0, 0, 14),
            Self::Figures => (12, 16, 500, 0.0, 0, 12),
            Self::SettingTitle => (16, 24, 500, 0.0, 0, 16),
            Self::SheetHeaderTitle => (16, 22, 600, 0.0, 0, 16),
            Self::TileTitle => (14, 20, 500, 0.0, 0, 14),
            Self::Context => (14, 20, 600, 0.0, 0, 14),
            Self::CaptionTitle => (16, 22, 600, 0.1, 0, 16),
            Self::CompactTitle => (16, 22, 600, 0.0, 0, 16),
            Self::BarTitle => (22, 28, 500, 0.0, 0, 22),
            Self::RootTitle => (36, 44, 700, -0.4, 100, 36),
            Self::PlayerTitle => (32, 40, 700, -0.3, 100, 36),
            Self::CollectionTitle => (32, 36, 700, -0.4, 100, 36),
            Self::ArtistTitle => (45, 48, 700, -0.8, 100, 45),
            Self::RecapCardTitle => (24, 28, 700, -0.2, 100, 22),
            Self::FavouritesCount => (22, 24, 700, 0.0, 100, 22),
            Self::BrowseTitle => (16, 20, 600, 0.0, 0, 16),
            Self::BrowseTitleLarge => (18, 24, 700, 0.0, 100, 16),
            Self::StatValue => (28, 36, 700, -0.3, 100, 28),
            Self::FabLabel => (16, 24, 600, 0.1, 0, 16),
            Self::PlayLabel => (16, 24, 600, 0.0, 0, 16),
            Self::LyricLarge => (28, 36, 700, 0.0, 100, 22),
            Self::LyricCurrent => (34, 40, 700, -0.3, 100, 36),
            Self::LyricLine => (24, 32, 500, 0.0, 0, 22),
            _ => return TYPE_SCALE.body_medium,
        };
        TypeStyle {
            name: self.name(),
            font: resolve_font(weight, round, optical_size),
            size: size as f32,
            line_height: line as f32,
            letter_spacing: tracking,
            weight,
            width: 100,
            round,
            optical_size,
        }
    }
}

/// The nearest cut face for a set of axes.
///
/// Google Sans Flex was cut for the roles in `TYPE_SCALE`; a few kit copies ask for a weight or
/// roundness the cuts do not have (600 at roundness 0, for instance). Those take the closest cut
/// rather than falling back to egui's font.
fn resolve_font(weight: u16, round: u16, optical_size: u16) -> &'static str {
    for candidate_round in [round, 100, 0] {
        if let Some(name) = font_name_for(weight, 100, candidate_round, optical_size) {
            return name;
        }
    }
    for candidate_weight in [400, 500, 600, 700] {
        for candidate_round in [round, 100, 0] {
            if let Some(name) = font_name_for(candidate_weight, 100, candidate_round, optical_size)
            {
                return name;
            }
        }
    }
    TYPE_SCALE.body_medium.font
}

/// Build a `LayoutJob` for one text run.
///
/// `max_lines` of 1 truncates with an ellipsis at `max_width`. A larger value wraps at that width
/// and sets the style's line height; `usize::MAX` leaves the text unwrapped.
pub fn text_job(
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
    max_width: f32,
    max_lines: usize,
    align: Align,
) -> LayoutJob {
    let style = style.type_style();
    let mut format = TextFormat {
        font_id: style.font_id(),
        extra_letter_spacing: style.letter_spacing,
        color,
        ..Default::default()
    };
    if max_lines != 1 {
        format.line_height = Some(style.line_height);
    }
    let mut job = LayoutJob::single_section(text.into(), format);
    job.wrap.max_width = if max_lines == usize::MAX {
        f32::INFINITY
    } else if max_width.is_finite() && max_width > 0.0 {
        max_width
    } else {
        f32::INFINITY
    };
    job.wrap.max_rows = if job.wrap.max_width.is_infinite() {
        usize::MAX
    } else {
        max_lines.max(1)
    };
    job.wrap.overflow_character = Some('…');
    job.wrap.break_anywhere = max_lines == 1;
    job.halign = align;
    job
}

/// Draw one line of text in the scheme's `on_surface`, truncated with an ellipsis.
pub fn text(ui: &mut Ui, style: TextStyle, text: impl Into<String>) -> Response {
    let color = scheme(ui).on_surface;
    text_aligned(ui, style, text, color, Align::LEFT, 1)
}

/// Draw one line of text in the scheme's `on_surface_variant`.
pub fn secondary_text(ui: &mut Ui, style: TextStyle, text: impl Into<String>) -> Response {
    let color = scheme(ui).on_surface_variant;
    text_aligned(ui, style, text, color, Align::LEFT, 1)
}

/// Draw one line of text in an explicit colour, truncated with an ellipsis.
pub fn text_colored(
    ui: &mut Ui,
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
) -> Response {
    text_aligned(ui, style, text, color, Align::LEFT, 1)
}

/// Draw text in an explicit colour, wrapping up to `max_lines` and ending in an ellipsis.
pub fn text_max_lines(
    ui: &mut Ui,
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
    max_lines: usize,
) -> Response {
    text_aligned(ui, style, text, color, Align::LEFT, max_lines)
}

/// Draw text with an explicit colour, alignment and line limit.
pub fn text_aligned(
    ui: &mut Ui,
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
    align: Align,
    max_lines: usize,
) -> Response {
    let job = text_job(style, text, color, ui.available_width(), max_lines, align);
    ui.add(egui::Label::new(job).selectable(false))
}

/// Paint a laid-out job at an exact position without moving the caller's cursor.
///
/// `ui.put` gives its child egui's centred-and-justified layout, so a job meant to start at the
/// left of its slot comes out centred; `put` also moves the caller's cursor. Components own both
/// the slot and the cursor, so they paint the galley here instead. The alignment is applied to
/// the laid-out galley, which matters when the job's own `halign` is not the alignment wanted.
///
/// Pass `widget` when the text belongs to a control that already owns `rect`: the label is then
/// registered on that response, so AccessKit and `get_by_label` still find the control. Plain
/// text gets a hover-only response and a `Label` widget info of its own.
pub fn paint_text(
    ui: &Ui,
    rect: Rect,
    job: LayoutJob,
    align: Align2,
    widget: Option<(&Response, Role)>,
) -> Response {
    let galley = ui.painter().layout_job(job);
    let spare = rect.size() - galley.rect.size();
    let pos = rect.min
        + egui::vec2(
            -galley.rect.min.x + spare.x * align.x().to_factor(),
            -galley.rect.min.y + spare.y * align.y().to_factor(),
        );
    ui.painter().galley(pos, galley.clone(), Color32::WHITE);
    match widget {
        Some((response, role)) => {
            let response = response.clone();
            response.widget_info(|| WidgetInfo::labeled(role, ui.is_enabled(), galley.text()));
            response
        }
        None => {
            // Decorative text must not take a hit area: a hover-only widget on top of a button
            // would swallow its click. The caller's own response carries the accessibility info.
            ui.response()
        }
    }
}

/// Draw selectable text in a kit style, for licences and the About window's version line.
pub fn selectable_text(
    ui: &mut Ui,
    style: TextStyle,
    text: impl Into<String>,
    color: Color32,
    max_lines: usize,
) -> Response {
    let job = text_job(
        style,
        text,
        color,
        ui.available_width(),
        max_lines,
        Align::LEFT,
    );
    ui.add(egui::Label::new(job).selectable(true))
}

/// Measure a text job at an explicit width and line limit.
pub fn measure_text(
    ui: &Ui,
    style: TextStyle,
    text: &str,
    max_width: f32,
    max_lines: usize,
) -> Vec2 {
    let job = text_job(
        style,
        text,
        Color32::WHITE,
        max_width,
        max_lines,
        Align::LEFT,
    );
    ui.painter().layout_job(job).rect.size()
}

/// The natural width of one line, without wrapping or elision.
pub fn text_width(ui: &Ui, style: TextStyle, text: &str) -> f32 {
    measure_text(ui, style, text, f32::INFINITY, usize::MAX).x
}

/// Whether one line fits in `max_width`.
pub fn text_fits(ui: &Ui, style: TextStyle, text: &str, max_width: f32) -> bool {
    text_width(ui, style, text) <= max_width
}

fn narrow_cache_id() -> Id {
    Id::NULL.with(NARROW_CACHE_ID)
}

/// NarrowingText from `Type.kt`.
///
/// Lay out at width 100; if the text does not fit, try 75, then 50; use the first that fits. When
/// none fits, cut the width-50 face with an ellipsis. The chosen width is cached by text, style,
/// width and line count. `widths` can be overridden, as Recap does with 82, 66 and 50.
pub fn narrowing_text(
    ui: &mut Ui,
    text: &str,
    style: TextStyle,
    color: Color32,
    max_width: f32,
    max_lines: usize,
    widths: &[u16],
) -> Response {
    let default_widths = [100, 75, 50];
    let widths = if widths.is_empty() {
        &default_widths
    } else {
        widths
    };
    let key = (
        text.to_owned(),
        style,
        ordered_float(max_width),
        max_lines,
        widths.to_vec(),
    );
    let cached = ui.ctx().data(|data| {
        data.get_temp::<HashMap<(String, TextStyle, u32, usize, Vec<u16>), u16>>(narrow_cache_id())
            .and_then(|map| map.get(&key).copied())
    });
    let chosen = cached.unwrap_or_else(|| {
        let mut chosen = *widths.last().unwrap_or(&100);
        for &width in widths {
            let narrowed = style.narrowed(width);
            let mut format = narrowed.text_format(color);
            if max_lines == 1 {
                format.line_height = None;
            }
            let mut job = LayoutJob::single_section(text.to_owned(), format);
            job.wrap.max_width = max_width;
            job.wrap.max_rows = max_lines.max(1);
            job.wrap.break_anywhere = max_lines == 1;
            job.wrap.overflow_character = Some('…');
            let galley = ui.painter().layout_job(job);
            if !galley.elided {
                chosen = width;
                break;
            }
        }
        ui.ctx().data_mut(|data| {
            let mut map = data
                .get_temp::<HashMap<(String, TextStyle, u32, usize, Vec<u16>), u16>>(
                    narrow_cache_id(),
                )
                .unwrap_or_default();
            map.insert(key.clone(), chosen);
            data.insert_temp(narrow_cache_id(), map);
        });
        chosen
    });
    let narrowed = style.narrowed(chosen);
    let mut format = narrowed.text_format(color);
    if max_lines == 1 {
        format.line_height = None;
    }
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = max_lines.max(1);
    job.wrap.break_anywhere = max_lines == 1;
    job.wrap.overflow_character = Some('…');
    ui.add(egui::Label::new(job).selectable(false))
}

/// NarrowingText with the width instances the scale uses by default.
pub fn narrowing_text_default(
    ui: &mut Ui,
    text: &str,
    style: TextStyle,
    color: Color32,
    max_width: f32,
    max_lines: usize,
) -> Response {
    narrowing_text(ui, text, style, color, max_width, max_lines, &[100, 75, 50])
}

/// FitText from `ExpressiveRecapCards.kt`: one line, no ellipsis, scaled down to fit.
pub fn fit_text(
    ui: &mut Ui,
    text: &str,
    style: TextStyle,
    color: Color32,
    max_width: f32,
) -> Response {
    let natural = style.type_style();
    let width = text_width(ui, style, text);
    let scale = if width > max_width && width > 0.0 && max_width > 0.0 {
        max_width / width
    } else {
        1.0
    };
    let mut scaled = natural;
    scaled.size *= scale;
    scaled.line_height *= scale;
    let format = TextFormat {
        font_id: FontId::new(scaled.size, scaled.font_family()),
        line_height: Some(scaled.line_height),
        extra_letter_spacing: scaled.letter_spacing,
        color,
        ..Default::default()
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = f32::INFINITY;
    ui.add(egui::Label::new(job).selectable(false))
}

fn ordered_float(value: f32) -> u32 {
    if value.is_finite() {
        value.to_bits()
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn every_named_style_maps_to_a_cut_face() {
        // style, Kotlin name, size, line, weight, tracking, round, optical size
        let expected = [
            (
                TextStyle::DisplayLarge,
                "displayLarge",
                57,
                64,
                400,
                -0.25,
                0,
                45,
            ),
            (
                TextStyle::DisplayMedium,
                "displayMedium",
                45,
                52,
                400,
                -0.5,
                0,
                45,
            ),
            (
                TextStyle::DisplaySmall,
                "displaySmall",
                36,
                44,
                400,
                -0.3,
                0,
                36,
            ),
            (
                TextStyle::HeadlineLarge,
                "headlineLarge",
                32,
                40,
                400,
                0.0,
                0,
                36,
            ),
            (
                TextStyle::HeadlineMedium,
                "headlineMedium",
                28,
                36,
                400,
                0.0,
                0,
                28,
            ),
            (
                TextStyle::HeadlineSmall,
                "headlineSmall",
                24,
                32,
                400,
                0.0,
                0,
                22,
            ),
            (TextStyle::TitleLarge, "titleLarge", 22, 28, 400, 0.0, 0, 22),
            (
                TextStyle::TitleMedium,
                "titleMedium",
                16,
                24,
                500,
                0.1,
                0,
                16,
            ),
            (TextStyle::TitleSmall, "titleSmall", 14, 20, 500, 0.1, 0, 14),
            (TextStyle::BodyLarge, "bodyLarge", 16, 24, 400, 0.0, 0, 16),
            (TextStyle::BodyMedium, "bodyMedium", 14, 20, 400, 0.0, 0, 14),
            (TextStyle::BodySmall, "bodySmall", 12, 16, 400, 0.0, 0, 12),
            (TextStyle::LabelLarge, "labelLarge", 14, 20, 500, 0.0, 0, 14),
            (
                TextStyle::LabelMedium,
                "labelMedium",
                12,
                16,
                500,
                0.0,
                0,
                12,
            ),
            (TextStyle::LabelSmall, "labelSmall", 11, 16, 500, 0.0, 0, 12),
            (
                TextStyle::DisplayLargeEmphasized,
                "displayLargeEmphasized",
                57,
                64,
                700,
                -0.25,
                100,
                45,
            ),
            (
                TextStyle::DisplayMediumEmphasized,
                "displayMediumEmphasized",
                45,
                52,
                700,
                -0.5,
                100,
                45,
            ),
            (
                TextStyle::DisplaySmallEmphasized,
                "displaySmallEmphasized",
                36,
                44,
                700,
                -0.3,
                100,
                36,
            ),
            (
                TextStyle::HeadlineLargeEmphasized,
                "headlineLargeEmphasized",
                32,
                40,
                700,
                0.0,
                100,
                36,
            ),
            (
                TextStyle::HeadlineMediumEmphasized,
                "headlineMediumEmphasized",
                28,
                36,
                700,
                0.0,
                100,
                28,
            ),
            (
                TextStyle::HeadlineSmallEmphasized,
                "headlineSmallEmphasized",
                24,
                32,
                700,
                0.0,
                100,
                22,
            ),
            (
                TextStyle::TitleLargeEmphasized,
                "titleLargeEmphasized",
                22,
                28,
                700,
                0.0,
                100,
                22,
            ),
            (
                TextStyle::TitleMediumEmphasized,
                "titleMediumEmphasized",
                16,
                24,
                600,
                0.1,
                100,
                16,
            ),
            (
                TextStyle::TitleSmallEmphasized,
                "titleSmallEmphasized",
                14,
                20,
                600,
                0.1,
                100,
                14,
            ),
            (
                TextStyle::BodyLargeEmphasized,
                "bodyLargeEmphasized",
                16,
                24,
                600,
                0.0,
                100,
                16,
            ),
            (
                TextStyle::BodyMediumEmphasized,
                "bodyMediumEmphasized",
                14,
                20,
                600,
                0.0,
                100,
                14,
            ),
            (
                TextStyle::BodySmallEmphasized,
                "bodySmallEmphasized",
                12,
                16,
                700,
                0.0,
                100,
                12,
            ),
            (
                TextStyle::LabelLargeEmphasized,
                "labelLargeEmphasized",
                14,
                20,
                600,
                0.0,
                100,
                14,
            ),
            (
                TextStyle::LabelMediumEmphasized,
                "labelMediumEmphasized",
                12,
                16,
                600,
                0.0,
                100,
                12,
            ),
            (
                TextStyle::LabelSmallEmphasized,
                "labelSmallEmphasized",
                11,
                16,
                700,
                0.0,
                100,
                12,
            ),
            (TextStyle::Button, "button", 14, 20, 600, 0.0, 0, 14),
            (
                TextStyle::ButtonMedium,
                "buttonMedium",
                16,
                24,
                600,
                0.0,
                0,
                14,
            ),
            (
                TextStyle::QuickAction,
                "quickAction",
                12,
                16,
                600,
                0.0,
                0,
                12,
            ),
            (
                TextStyle::NavLabelSelected,
                "navLabelSelected",
                12,
                16,
                700,
                0.0,
                0,
                12,
            ),
            (TextStyle::RowTitle, "rowTitle", 16, 22, 500, 0.0, 0, 16),
            (
                TextStyle::RowTitleCurrent,
                "rowTitleCurrent",
                16,
                22,
                700,
                0.0,
                0,
                16,
            ),
            (TextStyle::RowNumber, "rowNumber", 14, 20, 500, 0.0, 0, 14),
            (TextStyle::RowRank, "rowRank", 14, 20, 600, 0.0, 0, 14),
            (TextStyle::Figures, "figures", 12, 16, 500, 0.0, 0, 12),
            (
                TextStyle::SettingTitle,
                "settingTitle",
                16,
                24,
                500,
                0.0,
                0,
                16,
            ),
            (
                TextStyle::SheetHeaderTitle,
                "sheetHeaderTitle",
                16,
                22,
                600,
                0.0,
                0,
                16,
            ),
            (TextStyle::TileTitle, "tileTitle", 14, 20, 500, 0.0, 0, 14),
            (TextStyle::Context, "context", 14, 20, 600, 0.0, 0, 14),
            (
                TextStyle::CaptionTitle,
                "captionTitle",
                16,
                22,
                600,
                0.1,
                0,
                16,
            ),
            (
                TextStyle::CompactTitle,
                "compactTitle",
                16,
                22,
                600,
                0.0,
                0,
                16,
            ),
            (TextStyle::BarTitle, "barTitle", 22, 28, 500, 0.0, 0, 22),
            (
                TextStyle::RootTitle,
                "rootTitle",
                36,
                44,
                700,
                -0.4,
                100,
                36,
            ),
            (
                TextStyle::PlayerTitle,
                "playerTitle",
                32,
                40,
                700,
                -0.3,
                100,
                36,
            ),
            (
                TextStyle::CollectionTitle,
                "collectionTitle",
                32,
                36,
                700,
                -0.4,
                100,
                36,
            ),
            (
                TextStyle::ArtistTitle,
                "artistTitle",
                45,
                48,
                700,
                -0.8,
                100,
                45,
            ),
            (
                TextStyle::RecapCardTitle,
                "recapCardTitle",
                24,
                28,
                700,
                -0.2,
                100,
                22,
            ),
            (
                TextStyle::FavouritesCount,
                "favouritesCount",
                22,
                24,
                700,
                0.0,
                100,
                22,
            ),
            (
                TextStyle::BrowseTitle,
                "browseTitle",
                16,
                20,
                600,
                0.0,
                0,
                16,
            ),
            (
                TextStyle::BrowseTitleLarge,
                "browseTitleLarge",
                18,
                24,
                700,
                0.0,
                100,
                16,
            ),
            (
                TextStyle::StatValue,
                "statValue",
                28,
                36,
                700,
                -0.3,
                100,
                28,
            ),
            (TextStyle::FabLabel, "fabLabel", 16, 24, 600, 0.1, 0, 16),
            (TextStyle::PlayLabel, "playLabel", 16, 24, 600, 0.0, 0, 16),
            (
                TextStyle::LyricLarge,
                "lyricLarge",
                28,
                36,
                700,
                0.0,
                100,
                22,
            ),
            (
                TextStyle::LyricCurrent,
                "lyricCurrent",
                34,
                40,
                700,
                -0.3,
                100,
                36,
            ),
            (TextStyle::LyricLine, "lyricLine", 24, 32, 500, 0.0, 0, 22),
        ];
        assert_eq!(expected.len(), TextStyle::ALL.len());
        for (style, name, size, line, weight, tracking, round, optical_size) in expected {
            assert_eq!(style.name(), name);
            assert_eq!(TextStyle::named(name), Some(style), "lookup {name}");
            let resolved = style.type_style();
            assert_eq!(resolved.name, name);
            assert_eq!(resolved.size, size as f32, "{name} size");
            assert_eq!(resolved.line_height, line as f32, "{name} line");
            assert_eq!(resolved.weight, weight, "{name} weight");
            assert_eq!(resolved.letter_spacing, tracking, "{name} tracking");
            assert_eq!(resolved.round, round, "{name} round");
            assert_eq!(resolved.optical_size, optical_size, "{name} optical size");
            assert!(!resolved.font.is_empty(), "{name} has no face");
        }
    }

    #[test]
    fn emphasised_partners_and_widths_resolve() {
        assert_eq!(
            TextStyle::BodyLarge.emphasized(),
            Some(TextStyle::BodyLargeEmphasized)
        );
        assert_eq!(TextStyle::Button.emphasized(), None);
        assert!(TextStyle::PlayerTitle.narrowed(75).font.contains("wd75"));
        assert!(TextStyle::PlayerTitle.narrowed(50).font.contains("wd50"));
    }

    #[test]
    fn painted_text_starts_where_told_without_moving_the_cursor() {
        let job = |align| {
            text_job(
                TextStyle::BodyMedium,
                "Start here",
                Color32::WHITE,
                200.0,
                1,
                align,
            )
        };
        let ctx = egui::Context::default();
        crate::install(&ctx);
        let mut before = egui::Pos2::ZERO;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(egui::pos2(40.0, 10.0), vec2(200.0, 40.0));
            before = ui.cursor().min;
            paint_text(ui, rect, job(Align::LEFT), Align2::LEFT_CENTER, None);
            assert_eq!(ui.cursor().min, before, "paint_text moved the cursor");
        });
        let ink = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(text) => {
                    Some(text.galley.rect.translate(text.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("the job was painted");
        assert_eq!(ink.min.x, 40.0);
        assert!((ink.center().y - 30.0).abs() < 1.0, "ink at {ink:?}");
        output.drop_without_applying_deltas();

        // A centred job still starts at the left edge when the caller asks for LEFT.
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_text(
                ui,
                Rect::from_min_size(egui::pos2(40.0, 10.0), vec2(200.0, 40.0)),
                job(Align::Center),
                Align2::LEFT_CENTER,
                None,
            );
        });
        let ink = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(text) => {
                    Some(text.galley.rect.translate(text.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("the centred job was painted");
        assert_eq!(ink.min.x, 40.0, "a centred job painted at {ink:?}");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn plain_painted_text_does_not_take_a_click() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        let clicked = Arc::new(AtomicBool::new(false));
        let seen = clicked.clone();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 200.0))
            .with_context_setup(crate::install)
            .build_ui(move |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(120.0, 32.0), egui::Sense::click());
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Click"));
                if response.clicked() {
                    seen.store(true, Ordering::SeqCst);
                }
                paint_text(
                    ui,
                    rect,
                    text_job(
                        TextStyle::Button,
                        "Click",
                        Color32::WHITE,
                        120.0,
                        1,
                        Align::Center,
                    ),
                    Align2::CENTER_CENTER,
                    None,
                );
            });
        harness.run_ok();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: egui::pos2(60.0, 16.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_ok();
        }
        assert!(
            clicked.load(Ordering::SeqCst),
            "the label swallowed the click"
        );
    }

    #[test]
    fn painted_text_registers_its_label_on_the_widget_that_owns_it() {
        use egui_kittest::kittest::{NodeT, Queryable};

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 200.0))
            .with_context_setup(crate::install)
            .build_ui(|ui| {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(120.0, 32.0), egui::Sense::click());
                let job = text_job(
                    TextStyle::Button,
                    "Cancel",
                    Color32::WHITE,
                    120.0,
                    1,
                    Align::Center,
                );
                paint_text(
                    ui,
                    rect,
                    job,
                    Align2::CENTER_CENTER,
                    Some((&response, Role::Button)),
                );
            });
        harness.run_ok();
        let button = harness.get_by_label("Cancel");
        assert_eq!(button.accesskit_node().role(), Role::Button);
    }

    #[test]
    fn one_line_uses_the_galley_height_and_wrapping_uses_the_style_line() {
        let one = text_job(
            TextStyle::BodyLarge,
            "hello",
            Color32::WHITE,
            100.0,
            1,
            Align::LEFT,
        );
        assert!(one.sections[0].format.line_height.is_none());
        assert_eq!(one.wrap.max_rows, 1);
        assert_eq!(one.wrap.overflow_character, Some('…'));
        let two = text_job(
            TextStyle::BodyLarge,
            "hello",
            Color32::WHITE,
            100.0,
            2,
            Align::Center,
        );
        assert_eq!(two.sections[0].format.line_height, Some(24.0));
        assert_eq!(two.wrap.max_rows, 2);
        assert_eq!(two.halign, Align::Center);
        let free = text_job(
            TextStyle::BodyLarge,
            "hello",
            Color32::WHITE,
            100.0,
            usize::MAX,
            Align::LEFT,
        );
        assert!(free.wrap.max_width.is_infinite());
        assert_eq!(free.wrap.max_rows, usize::MAX);
    }
}
