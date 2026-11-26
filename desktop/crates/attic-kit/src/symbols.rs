//! Port of ui/expressive/Symbols.kt.
//!
//! Material Symbols Rounded is bundled as one variable font with FILL, weight and optical size
//! axes. egui 0.37 applies variation coordinates per text run, so the filled and outlined families
//! share the same file with different `FontTweak::coords`.

use std::sync::Arc;

use egui::{
    Align, Color32, FontFamily, FontId, Response, Ui,
    epaint::text::{LayoutJob, TextFormat, VariationCoords},
};

macro_rules! symbols {
    ($(($variant:ident, $ligature:literal, $codepoint:expr)),* $(,)?) => {
        /// A glyph in the bundled Material Symbols Rounded subset.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Symbol {
            $(#[doc = concat!("The `", $ligature, "` glyph.")] $variant),*
        }

        impl Symbol {
            /// Every glyph in the font, in the order of Symbols.kt.
            pub const ALL: [Symbol; [$(stringify!($variant)),*].len()] = [$(Self::$variant),*];

            /// The name the design mock writes in `<span class="ms">`.
            pub const fn ligature(self) -> &'static str {
                match self { $(Self::$variant => $ligature),* }
            }

            /// The private-use codepoint the font maps this glyph to.
            pub const fn codepoint(self) -> u32 {
                match self { $(Self::$variant => $codepoint),* }
            }

            /// The glyph as a one-character string, safe to hand to egui.
            pub fn glyph(self) -> String {
                char::from_u32(self.codepoint()).unwrap_or(char::REPLACEMENT_CHARACTER).to_string()
            }

            /// The symbol a mock names, e.g. `queue_music`.
            pub fn named(ligature: &str) -> Option<Self> {
                match ligature {
                    $($ligature => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

symbols! {
    (Add, "add", 0xE145),
    (AirplanemodeActive, "airplanemode_active", 0xE53D),
    (Alarm, "alarm", 0xE855),
    (Album, "album", 0xE019),
    (ArrowBack, "arrow_back", 0xE5C4),
    (ArrowForward, "arrow_forward", 0xE5C8),
    (Autoplay, "autoplay", 0xF6B5),
    (Backspace, "backspace", 0xE14A),
    (Bedtime, "bedtime", 0xF159),
    (Bluetooth, "bluetooth", 0xE1A7),
    (CalendarMonth, "calendar_month", 0xEBCC),
    (Call, "call", 0xF0D4),
    (ChatBubble, "chat_bubble", 0xE0CB),
    (Check, "check", 0xE668),
    (ChevronRight, "chevron_right", 0xE5CC),
    (ClearAll, "clear_all", 0xE0B8),
    (Close, "close", 0xE5CD),
    (Delete, "delete", 0xE92E),
    (DoNotDisturbOn, "do_not_disturb_on", 0xF08F),
    (Download, "download", 0xF090),
    (DragHandle, "drag_handle", 0xE25D),
    (Edit, "edit", 0xF097),
    (EditNote, "edit_note", 0xE745),
    (Equalizer, "equalizer", 0xE01D),
    (Error, "error", 0xF8B6),
    (ExpandLess, "expand_less", 0xE5CE),
    (ExpandMore, "expand_more", 0xE5CF),
    (Favorite, "favorite", 0xE87E),
    (FileOpen, "file_open", 0xEAF3),
    (FileSave, "file_save", 0xF17F),
    (FlashlightOn, "flashlight_on", 0xF00B),
    (Folder, "folder", 0xE2C7),
    (FolderOpen, "folder_open", 0xE2C8),
    (GraphicEq, "graphic_eq", 0xE1B8),
    (GridView, "grid_view", 0xE9B0),
    (Home, "home", 0xE9B2),
    (Image, "image", 0xE3F4),
    (Info, "info", 0xE88E),
    (IosShare, "ios_share", 0xE6B8),
    (KeyboardArrowDown, "keyboard_arrow_down", 0xE313),
    (KeyboardArrowUp, "keyboard_arrow_up", 0xE316),
    (Language, "language", 0xEA07),
    (LibraryMusic, "library_music", 0xE030),
    (LightMode, "light_mode", 0xE518),
    (LocalFireDepartment, "local_fire_department", 0xEF55),
    (Lock, "lock", 0xE899),
    (Lyrics, "lyrics", 0xEC0B),
    (Map, "map", 0xE55B),
    (Mic, "mic", 0xE31D),
    (MoreVert, "more_vert", 0xE5D4),
    (MusicNote, "music_note", 0xE405),
    (MusicOff, "music_off", 0xE440),
    (NewReleases, "new_releases", 0xEF76),
    (NightsStay, "nights_stay", 0xF174),
    (Notifications, "notifications", 0xE7F5),
    (OpenInFull, "open_in_full", 0xF1CE),
    (OpenInNew, "open_in_new", 0xE89E),
    (Palette, "palette", 0xE40A),
    (PartlyCloudyDay, "partly_cloudy_day", 0xF172),
    (Pause, "pause", 0xE034),
    (Person, "person", 0xF0D3),
    (PhotoCamera, "photo_camera", 0xE412),
    (PlayArrow, "play_arrow", 0xE037),
    (PlaylistAdd, "playlist_add", 0xE03B),
    (PlaylistPlay, "playlist_play", 0xE05F),
    (QueueMusic, "queue_music", 0xE03D),
    (Refresh, "refresh", 0xE5D5),
    (Repeat, "repeat", 0xE040),
    (RepeatOne, "repeat_one", 0xE041),
    (Schedule, "schedule", 0xEFD6),
    (ScreenRotation, "screen_rotation", 0xF2D5),
    (Search, "search", 0xEF7A),
    (SearchOff, "search_off", 0xEA76),
    (Sensors, "sensors", 0xE51E),
    (Settings, "settings", 0xE8B8),
    (Share, "share", 0xE80D),
    (Shift, "shift", 0xE5F2),
    (Shuffle, "shuffle", 0xE043),
    (ShuffleOn, "shuffle_on", 0xE9E1),
    (SkipNext, "skip_next", 0xE044),
    (SkipPrevious, "skip_previous", 0xE045),
    (Smartphone, "smartphone", 0xE7BA),
    (Sort, "sort", 0xE164),
    (SwapVert, "swap_vert", 0xE8D5),
    (Today, "today", 0xE8DF),
    (TransitionFade, "transition_fade", 0xF50C),
    (UnfoldMore, "unfold_more", 0xE5D7),
    (ViewList, "view_list", 0xE8EF),
    (VolumeUp, "volume_up", 0xE050),
    (WbSunny, "wb_sunny", 0xE430),
    (WbTwilight, "wb_twilight", 0xE1C6),
    (Wifi, "wifi", 0xE63E),
}

/// The family name for the outlined symbol face.
pub const OUTLINED_FAMILY: &str = "Material Symbols Rounded Outlined";
/// The family name for the filled symbol face.
pub const FILLED_FAMILY: &str = "Material Symbols Rounded Filled";

/// `opticalSizeFor` from Symbols.kt: 20 below 24dp, 24 below 40dp, then 40.
pub const fn optical_size_for(size: f32) -> u16 {
    if size < 24.0 {
        20
    } else if size < 40.0 {
        24
    } else {
        40
    }
}

/// The family that draws a symbol in its selected or transport state.
pub fn family(filled: bool) -> FontFamily {
    FontFamily::Name(Arc::from(if filled {
        FILLED_FAMILY
    } else {
        OUTLINED_FAMILY
    }))
}

/// Axis values for one icon. `FILL` is 1 for the selected state and transport glyphs.
pub fn coords(filled: bool, weight: u16, optical_size: u16) -> VariationCoords {
    VariationCoords::new([
        ("FILL", if filled { 1.0 } else { 0.0 }),
        ("wght", weight as f32),
        ("opsz", optical_size as f32),
    ])
}

/// A text format that centres one glyph in a square of `size` points.
pub fn text_format(filled: bool, size: f32, color: Color32, weight: u16) -> TextFormat {
    TextFormat {
        font_id: FontId::new(size, family(filled)),
        line_height: Some(size),
        valign: Align::Center,
        color,
        coords: coords(filled, weight, optical_size_for(size)),
        ..Default::default()
    }
}

/// A single-glyph layout job for a symbol.
pub fn layout_job(
    symbol: Symbol,
    filled: bool,
    size: f32,
    color: Color32,
    weight: u16,
) -> LayoutJob {
    LayoutJob::single_section(symbol.glyph(), text_format(filled, size, color, weight))
}

/// Draw a Material symbol in a `size` by `size` square, tinted `color`.
///
/// Pass a description only when the icon stands alone; inside a button, describe the button.
pub fn icon(ui: &mut Ui, symbol: Symbol, filled: bool, size: f32, color: Color32) -> Response {
    ui.add(egui::Label::new(layout_job(symbol, filled, size, color, 400)).selectable(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kotlin_symbol_resolves() {
        let names = [
            "add",
            "airplanemode_active",
            "alarm",
            "album",
            "arrow_back",
            "arrow_forward",
            "autoplay",
            "backspace",
            "bedtime",
            "bluetooth",
            "calendar_month",
            "call",
            "chat_bubble",
            "check",
            "chevron_right",
            "clear_all",
            "close",
            "delete",
            "do_not_disturb_on",
            "download",
            "drag_handle",
            "edit",
            "edit_note",
            "equalizer",
            "error",
            "expand_less",
            "expand_more",
            "favorite",
            "file_open",
            "file_save",
            "flashlight_on",
            "folder",
            "folder_open",
            "graphic_eq",
            "grid_view",
            "home",
            "image",
            "info",
            "ios_share",
            "keyboard_arrow_down",
            "keyboard_arrow_up",
            "language",
            "library_music",
            "light_mode",
            "local_fire_department",
            "lock",
            "lyrics",
            "map",
            "mic",
            "more_vert",
            "music_note",
            "music_off",
            "new_releases",
            "nights_stay",
            "notifications",
            "open_in_full",
            "open_in_new",
            "palette",
            "partly_cloudy_day",
            "pause",
            "person",
            "photo_camera",
            "play_arrow",
            "playlist_add",
            "playlist_play",
            "queue_music",
            "refresh",
            "repeat",
            "repeat_one",
            "schedule",
            "screen_rotation",
            "search",
            "search_off",
            "sensors",
            "settings",
            "share",
            "shift",
            "shuffle",
            "shuffle_on",
            "skip_next",
            "skip_previous",
            "smartphone",
            "sort",
            "swap_vert",
            "today",
            "transition_fade",
            "unfold_more",
            "view_list",
            "volume_up",
            "wb_sunny",
            "wb_twilight",
            "wifi",
        ];
        assert_eq!(names.len(), Symbol::ALL.len());
        for name in names {
            let symbol = Symbol::named(name).unwrap_or_else(|| panic!("{name} is missing"));
            assert_eq!(symbol.ligature(), name);
            assert!(symbol.codepoint() >= 0xE000, "{name} is not private use");
            assert_eq!(symbol.glyph().chars().count(), 1);
        }
        assert_eq!(Symbol::named("not_a_symbol"), None);
        assert_eq!(Symbol::PlayArrow.codepoint(), 0xE037);
        assert_eq!(Symbol::Wifi.ligature(), "wifi");
    }

    #[test]
    fn symbol_font_is_the_shipped_variable_font() {
        let bytes = include_bytes!("../assets/fonts/material_symbols_rounded.ttf");
        let face = ttf_parser::Face::parse(bytes, 0).expect("symbol font parses");
        for symbol in Symbol::ALL {
            assert!(
                face.glyph_index(char::from_u32(symbol.codepoint()).unwrap())
                    .is_some(),
                "{} missing",
                symbol.ligature()
            );
        }
    }

    #[test]
    fn optical_sizes_match_kotlin() {
        for (size, opsz) in [(18.0, 20), (23.9, 20), (24.0, 24), (39.9, 24), (40.0, 40)] {
            assert_eq!(optical_size_for(size), opsz, "size {size}");
        }
    }
}
