# Attic Desktop: design

Attic Desktop is a port of the Android app's Expressive style (Attic 1.3.0) to macOS, then Windows and
Linux, written in Rust with egui/eframe 0.37. This page maps every Expressive token to the desktop kit
and says how each component and screen is laid out, drawn and operated with a mouse and a keyboard.
The Android kit (`app/src/main/java/app/attic/player/ui/expressive/`, `docs/design-system/`) is the
source. Desktop is built on the tablet's expanded layout
([docs/design/2026-11-25-tablet/SPEC.md](../docs/design/2026-11-25-tablet/SPEC.md)): a navigation rail,
a player bar along the bottom, list and detail, two-pane collections, Now Playing beside its queue or
lyrics. Where this page and the Android kit disagree on a number, this page is right for desktop and
the difference is listed under [Differences from Android](#differences-from-android).

The frames are in [`design/Attic Desktop.figcraft`](../design/README.md) (Light and Dark, at
1280 × 800, 960 × 640 and, for Home, Library and Now Playing, 1600 × 1000), with PNG exports in
`design/exports/desktop/`. This page is written so that a screen can be built from the text alone.

All sizes are logical points. One Android dp is one point; egui's `pixels_per_point` does the rest.
Only Expressive is ported. Comfort and the style picker do not exist on desktop.

Contents: [rules](#rules) · [window](#window) · [colour](#colour) · [type](#type) · [shapes](#shapes) ·
[spacing](#spacing) · [elevation](#elevation) · [motion](#motion) · [icons](#icons) ·
[app structure](#app-structure) · [input](#input) · [menu bar](#the-menu-bar) ·
[components](#components) · [screens](#screens) · [copy](#copy) · [accessibility](#accessibility) ·
[differences from Android](#differences-from-android)

## Rules

- Screens live in `desktop/crates/attic-app/src/screens/` and draw only with
  `desktop/crates/attic-kit`. A screen never writes a colour, a font, a corner radius, a spring or a
  spacing number that has a token. If the kit lacks something, add it to the kit.
- Kit components take plain values (`&str`, `Option<TextureId>`, `f32`, kit enums) and return an
  `egui::Response` or a small result struct. They never read app state, a store or a singleton.
- One view model per screen, in `attic-app/src/model/`, mirroring Android's `ui/model/` file for file
  (`HomeModel`, `LibraryModel`, `NowPlayingModel`...). A screen function takes `&Model` and pushes
  `Action`s; it never reaches into the core, store, library, lyrics, audio, analysis or radio crates.
- Every colour comes from the `Scheme` in scope (`attic_kit::scheme(ui)`), by role. Never use
  `ui.visuals()` colours, `Color32::GRAY` or a hex in a screen.
- Every text goes through `attic_kit::text(ui, TextStyle::…)`. Never use `egui::TextStyle` or
  `ui.label` with egui's default fonts.
- Every icon is `attic_kit::symbol(Symbol::…)`, a glyph of the Material Symbols Rounded font.
- egui's own widgets (`Button`, `Slider`, `ScrollArea` bars, `Window`, `menu`) are not used as they
  come: the kit draws its own with `ui.allocate_response` and the painter. `ScrollArea` is used for
  scrolling with its bar hidden, and the kit draws the scrollbar.
- No blur anywhere. Expressive separates surfaces by tone. Scrims are flat colour.
- Nothing blocks the UI thread: scanning, cover decoding, cover colours, lyrics lookups and analysis
  run on worker threads and hand results to the models; a frame only reads.
- User-facing strings are `attic_core::strings` constants, generated from Android's
  `res/values/strings.xml` plus [the new desktop strings](#new-strings). No literal in a screen.
- Never write the name of another company's product in code, strings or docs.

## Window

One main window. It opens at 1280 × 800, cannot be made smaller than 960 × 640, and remembers its
size, position and full-screen state between runs. The About window and the menu-bar mini player are
separate small viewports.

| Frame size | Stands for | Content area (window minus the 96 rail) |
|---|---|---|
| 1280 × 800 | the default window | 1184 wide |
| 960 × 640 | the minimum window | 864 wide |
| 1600 × 1000 | a large window | 1504 wide |

```
┌──────────────────────────────────────────────────────────────┐
│ title strip, 28 tall, surface (traffic lights at the start)  │
├──────┬───────────────────────────────────────────────────────┤
│ rail │ content area: a destination or a detail screen        │
│ 96   │   top bar 72 (root) or 64 (detail), then the page     │
│      │                                                       │
│      ├───────────────────────────────────────────────────────┤
│      │ player bar, 80 tall, only while a song is queued      │
└──────┴───────────────────────────────────────────────────────┘
```

### The title strip

- macOS: the window has a transparent title bar with full-size content
  (`ViewportBuilder::with_fullsize_content_view(true)`, `with_titlebar_transparent(true)`,
  `with_title_shown(false)`). The top 28 points of the window are the **title strip**: nothing but the
  traffic lights is drawn in it, it takes the colour of whatever is under it (`surface` over the shell,
  the cover scheme's `surface` over Now Playing), and it is the drag region. Dragging it moves the
  window (`ViewportCommand::StartDrag`); a double click zooms it (`ViewportCommand::Maximized`). The
  traffic lights occupy about x 8 to 60, centred on y 14; keep x 0 to 76 of the strip empty.
- The strip takes the place of the tablet's 24 dp status bar: every bar starts at y 28.
- Empty parts of a top bar (not its title, not its buttons) also drag the window.
- Full screen (⌃⌘F): the traffic lights hide and the strip stays as empty space, so nothing moves.
- Windows and Linux: the system title bar is used and the strip is not drawn; every y on this page
  is 28 less there.

### Breakpoints

The window is never narrower than 960, so it is always the tablet spec's expanded class and the rail
and the player bar are always used. The remaining rules read the content area or a pane, never the
window class.

| Rule | Condition | Otherwise |
|---|---|---|
| Library is list and detail | content area ≥ 1000 and window wider than tall (1280, 1600) | the list alone, in columns, opening items as their own screens (960) |
| A collection is two panes | its pane ≥ 760 | one column with the header as a row (pane 600 to 759); the phone layout under 600 |
| Collection start pane | 360 when its pane ≥ 1000 | 320 |
| Song and collection rows | columns at least 360 wide, each column its own group, filled top to bottom | one column |
| Tile grids | cells at least 160 wide, 12 between columns and 16 between rows; Search's browse tiles at least 180 wide, 8 between them | |
| Readable column | settings, queue, licences, Recap, reorder mode: centred, at most 720 | |
| Short window | window height under 840 (800, 640): Home's carousel is 200 tall around 260 items; Now Playing leaves out the line being sung | 280 around 360; the line is shown |
| Now Playing, lyrics side by side | window wider than tall | the phone layout in a centred 576 column |

`columns(available, min_cell, gap) = max(1, floor((available + gap) / (min_cell + gap)))`, as
`ui/adaptive/AdaptiveLayout.kt` · `adaptiveColumns`.

The page margin is 24. A scrolling page pads its end by 24, plus the player bar's 80 while a song is
queued, because the page scrolls under the bar's rounded top corners.

## Colour

### The app scheme

Android takes the app scheme from the wallpaper. Desktop has no such colour, so the app scheme is
fixed: the blue scheme the store screenshots and the iOS app are drawn in (seed `#2A4174`, the
scheme's light primary). `Scheme::app(dark)` returns it.

| Role | Light | Dark |
|---|---|---|
| `primary` | `#2A4174` | `#B7CAFF` |
| `on_primary` | `#FFFFFF` | `#00143B` |
| `primary_container` | `#5E73A9` | `#7A90C8` |
| `on_primary_container` | `#FFFFFF` | `#000000` |
| `inverse_primary` | `#B7CAFF` | `#2A4174` |
| `secondary` | `#3C4255` | `#C4CAE1` |
| `on_secondary` | `#FFFFFF` | `#0F1626` |
| `secondary_container` | `#6E7488` | `#8A90A5` |
| `on_secondary_container` | `#FFFFFF` | `#000000` |
| `tertiary` | `#553A55` | `#E4BFE2` |
| `on_tertiary` | `#FFFFFF` | `#240D26` |
| `tertiary_container` | `#8A6A89` | `#8A6A89` |
| `on_tertiary_container` | `#FFFFFF` | `#FFFFFF` |
| `error` | `#B3261E` | `#F2B8B5` |
| `on_error` | `#FFFFFF` | `#601410` |
| `error_container` | `#F9DEDC` | `#8C1D18` |
| `on_error_container` | `#410E0B` | `#F9DEDC` |
| `surface` | `#FAF8FF` | `#121318` |
| `on_surface` | `#1A1B20` | `#FCFAFF` |
| `on_surface_variant` | `#40434B` | `#C9CAD4` |
| `surface_dim` | `#DAD9E0` | `#121318` |
| `surface_bright` | `#FAF8FF` | `#38393F` |
| `surface_container_lowest` | `#FFFFFF` | `#0C0E13` |
| `surface_container_low` | `#F4F3FA` | `#1A1B20` |
| `surface_container` | `#EEEDF4` | `#1E1F25` |
| `surface_container_high` | `#E8E7EF` | `#282A2F` |
| `surface_container_highest` | `#E2E2E9` | `#33343A` |
| `outline` | `#5D5F67` | `#A1A2AC` |
| `outline_variant` | `#797A83` | `#81838C` |
| `inverse_surface` | `#121318` | `#FAF8FF` |
| `inverse_on_surface` | `#FCFAFF` | `#1A1B20` |
| `scrim` | `#000000` | `#000000` |

The tertiary container is the same in both themes, as on Android, where dark takes the fixed
tertiary roles so the Favourites heart stays light on mauve. The Rust field names are the Material
role names in snake case; this page writes them in Android's camel case (`surfaceContainerHigh`) when
quoting the Android kit.

Theme (Settings › Appearance) is System, Dark or Light, in Android's order. System follows the OS
appearance and changes while the app runs. A new install starts on System (Android starts on Dark).

### What each role is for

| Role | Used for |
|---|---|
| `surface` | The window: the title strip, the rail, every page |
| `surfaceContainerLow` | Nothing on desktop (it was the bottom sheet) |
| `surfaceContainer` | Group cells, the player bar (cover scheme), a scrolled top bar, menus, info cards |
| `surfaceContainerHigh` | Pills, the search field, dialogs, pop-overs |
| `surfaceContainerHighest` | A row being dragged, a cover with no art, unselected segments on a group cell, group cells and fields inside a dialog |
| `primary` / `onPrimary` | The one filled action on a screen, toggles that are on, the selected segment, the play control, the progress wave and handle |
| `primaryContainer` / `onPrimaryContainer` | The "New playlist" button, the Recap card on Home, an equaliser scope that is a song's or album's own |
| `secondaryContainer` / `onSecondaryContainer` | The rail's indicator, a selected chip, the playing row, the selected row of the Library list, skip buttons, tonal buttons, empty-state art |
| `tertiaryContainer` / `onTertiaryContainer` | Favourites and nothing else |
| `onSurfaceVariant` | Second lines, standard icon buttons, trailing glyphs, shortcut labels in menus |
| `outline` | Lyric lines already sung |
| `outlineVariant` | Outlined button and chip borders, dividers, the unplayed part of the progress track, the drop target's dashed outline |
| `secondary` | The keyboard focus ring |
| `error` / `errorContainer` | A destructive button or menu item; a missing music folder's badge |
| `inverseSurface` / `inverseOnSurface` | The snackbar, tooltips |
| `scrim` | Behind dialogs, at 32% |

### Colour from the cover

`Scheme::from_art(seed: Color32, dark: bool, app: &Scheme)` builds every role from a cover's colour.
It is a Rust port of `ArtScheme.kt` and `Hct.kt` (put both in `attic-kit/src/hct.rs` and
`art_scheme.rs`, with the Android unit tests' checks). Only the seed's HCT hue is read. Each role has
a fixed tone (CIE L\*) and chroma (CAM16), so a dull cover and a loud one give the same contrast.
Tertiary uses the hue turned 60°. Chroma drops until the colour fits sRGB; tone is kept. The error
roles and `scrim` come from the app scheme.

| Role | Hue | Dark tone | Dark chroma | Light tone | Light chroma |
|---|---|--:|--:|--:|--:|
| primary | seed | 83.8 | 34.6 | 38.5 | 43.6 |
| onPrimary | seed | 14.2 | 25.0 | 98.8 | 4.5 |
| primaryContainer | seed | 32.7 | 33.8 | 84.9 | 28.4 |
| onPrimaryContainer | seed | 91.9 | 18.1 | 22.3 | 35.0 |
| inversePrimary | seed | 39.7 | 42.1 | 83.8 | 34.6 |
| secondary | seed | 81.4 | 20.5 | 37.4 | 23.0 |
| onSecondary | seed | 15.3 | 17.6 | 98.8 | 4.5 |
| secondaryContainer | seed | 25.8 | 23.1 | 87.8 | 18.6 |
| onSecondaryContainer | seed | 89.6 | 16.7 | 24.6 | 23.1 |
| tertiary | seed + 60° | 91.9 | 21.0 | 35.0 | 35.5 |
| onTertiary | seed + 60° | 28.1 | 32.2 | 98.8 | 4.5 |
| tertiaryContainer | seed + 60° | 88.4 | 26.1 | 88.4 | 26.1 |
| onTertiaryContainer | seed + 60° | 23.4 | 32.2 | 23.4 | 32.2 |
| surface | seed | 5.7 | 13.6 | 96.3 | 8.5 |
| surfaceDim | seed | 5.7 | 13.6 | 87.2 | 13.0 |
| surfaceBright | seed | 25.8 | 17.6 | 96.3 | 8.5 |
| surfaceContainerLowest | seed | 2.5 | 11.4 | 99.4 | 3.6 |
| surfaceContainerLow | seed | 8.9 | 15.2 | 94.2 | 10.2 |
| surfaceContainer | seed | 12.4 | 16.8 | 92.2 | 12.2 |
| surfaceContainerHigh | seed | 15.9 | 18.3 | 90.1 | 13.7 |
| surfaceContainerHighest | seed | 20.0 | 19.5 | 87.8 | 15.3 |
| onSurface | seed | 93.0 | 9.2 | 9.5 | 13.7 |
| inverseSurface | seed | 93.0 | 9.2 | 14.2 | 13.7 |
| inverseOnSurface | seed | 18.8 | 13.7 | 94.2 | 9.2 |
| onSurfaceVariant | seed | 79.1 | 15.0 | 30.4 | 17.5 |
| outline | seed | 58.2 | 15.3 | 51.3 | 17.3 |
| outlineVariant | seed | 30.4 | 17.5 | 79.1 | 16.9 |

Check: seed `#7C311D` (the demo album Paper Lanterns, HCT hue 33.09) gives, in dark, `primary`
`#FFC3B4`, `secondaryContainer` `#5A3328`, `surface` `#200E09`, `surfaceContainer` `#331A13`; in light,
`primary` `#93432E`, `surface` `#FFF2EF`, `surfaceContainer` `#FFE3DC`; each within one step per channel.

**The seed.** Android asks its Palette library for the cover's vibrant swatch, then the muted one,
then the dominant one. Desktop has no such library, and only the hue reaches the scheme, so
`attic_kit::cover_seed(rgba, w, h) -> Option<Color32>` does this, off the UI thread, once per cover,
cached by the song's library key:

1. Scale the cover to 32 × 32 with a box filter.
2. For each pixel take HSL. Drop pixels with saturation under 0.15 or lightness outside 0.10 to 0.90.
3. Put the rest in 36 hue buckets of 10°, each pixel weighted by its saturation.
4. The seed is the mean RGB of the pixels in the heaviest bucket. If no pixel passed step 2, the seed
   is the mean RGB of all pixels. A song with no cover has no seed and keeps the scheme around it.

**Where it is used.** Exactly where Android uses `FromArt`: the player bar, Now Playing, the queue,
full-window lyrics, the header card of an album, artist, playlist, folder, genre or mood, browse tiles
and mood tiles, the menu-bar mini player, and any dialog, menu or snackbar opened over Now Playing,
the queue or lyrics. The list beside a header stays on the app scheme. Recap cards use
`from_art(seed, dark = true)` in both themes.

**In code.** `attic_kit::with_scheme(ui, scheme, |ui| …)` sets the scheme for its content;
`attic_kit::from_art(ui, seed, |ui| …)` is the same from a seed, and follows light and dark. When
the seed changes every role moves to its new value on `slow_effects` (below): keep the previous and
the target scheme and one spring value from 0 to 1 per surface, and mix each role in linear sRGB.

### State layers

A state layer is the content colour of the component at a fixed alpha, drawn over its container and
clipped to its shape.

| State | Alpha | Also |
|---|--:|---|
| Hovered | 8% | |
| Focused (keyboard) | 10% | the focus ring: 2 pt in `secondary`, 2 pt outside the shape, same corner style |
| Pressed | 10% | |
| Dragged | 16% | Elevation level 3 |
| Disabled | none | content in `onSurface` at 38%; a filled or tonal container becomes `onSurface` at 12%; an icon button or toggle keeps its container and dims only the glyph |

The layer fades in and out on `fast_effects`. There is no ripple. The focus ring shows only after a
key press moved focus (egui: `response.has_focus()` and the last input was the keyboard), never after
a click.

## Type

### The font files

Android ships one variable font, Google Sans Flex, with weight 300 to 800, width 50 to 100, roundness
(`ROND`) 0 to 100 and optical size 12 to 48. egui cannot set font axes, so the kit loads **static
instances** cut from `app/src/main/res/font/google_sans_flex.ttf` with fontTools
(`fontTools.varLib.instancer`), one per combination of axes the type scale uses, and names each as an
egui font family. `desktop/tools/cut_fonts.py` writes them to
`desktop/crates/attic-kit/assets/fonts/`; the files are committed.

File and family name: `gsf-w<wght>-r<ROND>-o<opsz>-x<wdth>[-tnum]`, for example
`gsf-w500-r0-o16-x100.ttf`. A `-tnum` instance has the `tnum` feature frozen in, because egui cannot
turn an OpenType feature on: the font's `tnum` lookups are single substitutions (33 glyphs: the
digits and the figures' punctuation), so the script points each of those characters' `cmap` entries
at the substitute glyph. An instance is about 67 KB, so the 50 below come to about 3.4 MB.

```python
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
font = instancer.instantiateVariableFont(TTFont(src), {"wght": 500, "ROND": 0, "opsz": 16, "wdth": 100})
```

The 34 instances the interface needs:

| wght | ROND | opsz | wdth | tnum | Styles that use it |
|--:|--:|--:|--:|---|---|
| 400 | 0 | 12 | 100 | | bodySmall |
| 400 | 0 | 14 | 100 | | bodyMedium |
| 400 | 0 | 16 | 100 | | bodyLarge |
| 400 | 0 | 22 | 100 | | headlineSmall, titleLarge |
| 400 | 0 | 28 | 100 | | headlineMedium |
| 400 | 0 | 36 | 100 | | displaySmall, headlineLarge |
| 400 | 0 | 45 | 100 | | displayLarge, displayMedium |
| 500 | 0 | 12 | 100 | | labelMedium, labelSmall |
| 500 | 0 | 12 | 100 | yes | figures |
| 500 | 0 | 14 | 100 | | titleSmall, labelLarge, tileTitle |
| 500 | 0 | 14 | 100 | yes | rowNumber |
| 500 | 0 | 16 | 100 | | titleMedium, rowTitle, settingTitle |
| 500 | 0 | 22 | 100 | | barTitle, lyricLine |
| 600 | 0 | 12 | 100 | | quickAction |
| 600 | 0 | 14 | 100 | | button, buttonMedium, context |
| 600 | 0 | 14 | 100 | yes | rowRank |
| 500 | 0 | 14 | 86 | | an unselected segment of Recap's four-period switch (`labelLarge` at width 86) |
| 600 | 0 | 14 | 86 | | the selected segment of that switch (`button` at width 86) |
| 600 | 0 | 16 | 100 | | sheetHeaderTitle, captionTitle, compactTitle, browseTitle, fabLabel, playLabel |
| 600 | 100 | 12 | 100 | | labelMediumEmphasized |
| 600 | 100 | 14 | 100 | | titleSmallEmphasized, bodyMediumEmphasized, labelLargeEmphasized |
| 600 | 100 | 16 | 100 | | titleMediumEmphasized, bodyLargeEmphasized |
| 700 | 0 | 12 | 100 | | navLabelSelected |
| 700 | 0 | 16 | 100 | | rowTitleCurrent |
| 700 | 100 | 12 | 100 | | bodySmallEmphasized, labelSmallEmphasized |
| 700 | 100 | 16 | 100 | | browseTitleLarge |
| 700 | 100 | 16 | 75 | | browseTitleLarge narrowed to 75 (Search's folder tile, the mood tile) |
| 700 | 100 | 16 | 50 | | browseTitleLarge narrowed to 50 |
| 700 | 100 | 22 | 100 | | headlineSmallEmphasized, titleLargeEmphasized, recapCardTitle, favouritesCount, lyricLarge |
| 700 | 100 | 28 | 100 | | headlineMediumEmphasized, statValue |
| 700 | 100 | 36 | 100 | | displaySmallEmphasized, headlineLargeEmphasized, rootTitle, playerTitle, collectionTitle, lyricCurrent |
| 700 | 100 | 36 | 75 | | playerTitle and collectionTitle narrowed to 75 |
| 700 | 100 | 36 | 50 | | playerTitle narrowed to 50 |
| 700 | 100 | 45 | 100 | | displayLargeEmphasized, displayMediumEmphasized, artistTitle |

Recap's cards and page set type at sizes of their own (`cardText` in `ExpressiveRecapCards.kt`) and
need 16 more:

| wght | ROND | opsz | wdth | tnum | Recap text |
|--:|--:|--:|--:|---|---|
| 700 | 100 | 14 | 100 | | "plays" in the badge |
| 700 | 100 | 28 | 100 | yes | the page's stat figures and streak |
| 800 | 0 | 12 | 100 | | the dial's busiest hour, on the page |
| 800 | 0 | 14 | 100 | | the dial's busiest hour, on the card |
| 800 | 0 | 22 | 100 | yes | a row's play count |
| 800 | 100 | 22 | 100 | | ranks, the first song's title, the first artist, the summary's names |
| 800 | 100 | 22 | 72 | | the fourth language's share |
| 800 | 100 | 28 | 100 | | the first language's name, "Mostly in" |
| 800 | 100 | 36 | 100 | | song, list and summary headlines, the badge figure |
| 800 | 100 | 36 | 80 | | a highlight's figure |
| 800 | 100 | 45 | 100 | | intro headline and digits, "minutes", the listener type, the highlights headline |
| 800 | 100 | 45 | 88 | yes | the page's minutes |
| 800 | 100 | 45 | 82 | | the top artist's name |
| 800 | 100 | 45 | 72 | | the second and third languages' shares |
| 800 | 100 | 45 | 66 | | the summary's minutes |
| 800 | 100 | 45 | 50 | | the minutes figure, the first language's share |

Fallback for scripts the font lacks (Tamil, Devanagari, CJK...): add the system UI font after each
family (`FontDefinitions::families[..].push(system)`), loaded from the OS at start
(`font-kit` or the platform crate), so titles in any script draw. Never bundle a fallback font.

Optical size follows `GoogleSansFlex.opticalSizeFor` in `Type.kt`: 12 up to 12 pt, 14 up to 14, 16 up
to 18, 22 up to 24, 28 up to 30, 36 up to 40 and 45 above.

### The scale

`attic_kit::TextStyle` has one variant per row, in snake case (`TextStyle::TitleLarge`,
`TextStyle::BodyLargeEmphasized`, `TextStyle::RowTitle`). Each resolves to a family (above), a size, a
line height and a tracking, all in points. Build text with `LayoutJob` and
`TextFormat { font_id, line_height: Some(line), extra_letter_spacing: tracking, color, .. }`.

| Style | Size/line | Weight | Tracking | Optical size | Round |
|---|---|--:|--:|--:|---|
| `displayLarge` | 57/64 | 400 | -0.25 | 45 | no |
| `displayMedium` | 45/52 | 400 | -0.5 | 45 | no |
| `displaySmall` | 36/44 | 400 | -0.3 | 36 | no |
| `headlineLarge` | 32/40 | 400 | 0 | 36 | no |
| `headlineMedium` | 28/36 | 400 | 0 | 28 | no |
| `headlineSmall` | 24/32 | 400 | 0 | 22 | no |
| `titleLarge` | 22/28 | 400 | 0 | 22 | no |
| `titleMedium` | 16/24 | 500 | 0.1 | 16 | no |
| `titleSmall` | 14/20 | 500 | 0.1 | 14 | no |
| `bodyLarge` | 16/24 | 400 | 0 | 16 | no |
| `bodyMedium` | 14/20 | 400 | 0 | 14 | no |
| `bodySmall` | 12/16 | 400 | 0 | 12 | no |
| `labelLarge` | 14/20 | 500 | 0 | 14 | no |
| `labelMedium` | 12/16 | 500 | 0 | 12 | no |
| `labelSmall` | 11/16 | 500 | 0 | 12 | no |

Each style has an emphasised partner, heavier and fully rounded (`ROND` 100):
`displayLargeEmphasized` and so on. Display, headline and title-large partners are weight 700.
`titleMediumEmphasized`, `titleSmallEmphasized`, `bodyLargeEmphasized`, `bodyMediumEmphasized`,
`labelLargeEmphasized` and `labelMediumEmphasized` are 600. `bodySmallEmphasized` and
`labelSmallEmphasized` are 700. Size, line height, tracking and optical size are the plain style's.

The kit styles are the copies the Android code makes of a role beside a component. They are styles
of their own on desktop, so a screen never builds one by hand:

| Style | Size/line | Weight | Tracking | Opt. size | Round | Android expression | Used for |
|---|---|--:|--:|--:|---|---|---|
| `button` | 14/20 | 600 | 0 | 14 | no | `labelLarge`, SemiBold | small buttons, split button, instant mix pill, settings section, list label, the selected segment |
| `buttonMedium` | 16/24 | 600 | 0 | 14 | no | `labelLarge` at 16/24, SemiBold | medium buttons |
| `quickAction` | 12/16 | 600 | 0 | 12 | no | `labelMedium`, SemiBold | (Android's track-menu quick actions; unused on desktop) |
| `navLabelSelected` | 12/16 | 700 | 0 | 12 | no | `labelMedium`, Bold | the selected rail label |
| `rowTitle` | 16/22 | 500 | 0 | 16 | no | `bodyLarge`, Medium, line 22 | song and collection row titles |
| `rowTitleCurrent` | 16/22 | 700 | 0 | 16 | no | `bodyLarge`, Bold, line 22 | the current song's row title |
| `rowNumber` | 14/20 | 500 | 0 | 14 | no, tnum | `labelLarge`, tnum | a track number leading a row |
| `rowRank` | 14/20 | 600 | 0 | 14 | no, tnum | `labelLarge`, SemiBold, tnum | a rank leading a row |
| `figures` | 12/16 | 500 | 0 | 12 | no, tnum | `labelMedium`, tnum | elapsed and total time, a row's count |
| `settingTitle` | 16/24 | 500 | 0 | 16 | no | `bodyLarge`, Medium | settings row titles |
| `sheetHeaderTitle` | 16/22 | 600 | 0 | 16 | no | `bodyLarge`, SemiBold, line 22 | the player bar's title, a dialog header's song title |
| `tileTitle` | 14/20 | 500 | 0 | 14 | no | `titleSmall`, tracking 0 | tile titles |
| `context` | 14/20 | 600 | 0 | 14 | no | `titleSmall`, SemiBold, tracking 0 | Now Playing's "Playing from" context, the line sung under the title |
| `captionTitle` | 16/22 | 600 | 0.1 | 16 | no | `titleMedium`, SemiBold, line 22 | the hero caption |
| `compactTitle` | 16/22 | 600 | 0 | 16 | no | `titleMedium`, SemiBold, line 22, tracking 0 | the lyrics bar |
| `barTitle` | 22/28 | 500 | 0 | 22 | no | `titleLarge`, Medium | detail top bars |
| `rootTitle` | 36/44 | 700 | -0.4 | 36 | yes | `displaySmallEmphasized`, tracking -0.4 | root top bars before they scroll, the Settings title |
| `playerTitle` | 32/40 | 700 | -0.3 | 36 | yes | `headlineLargeEmphasized`, tracking -0.3 | Now Playing's song title (narrows to 75, then 50) |
| `collectionTitle` | 32/36 | 700 | -0.4 | 36 | yes | `headlineLargeEmphasized`, line 36, tracking -0.4 | an album or playlist header (narrows to 75) |
| `artistTitle` | 45/48 | 700 | -0.8 | 45 | yes | `displayMediumEmphasized`, line 48, tracking -0.8 | an artist header |
| `recapCardTitle` | 24/28 | 700 | -0.2 | 22 | yes | `headlineSmallEmphasized`, line 28, tracking -0.2 | Home's Recap card |
| `favouritesCount` | 22/24 | 700 | 0 | 22 | yes | `titleLargeEmphasized`, line 24 | the Favourites pill's count |
| `browseTitle` | 16/20 | 600 | 0 | 16 | no | `titleMedium`, SemiBold, line 20, tracking 0 | browse tiles |
| `browseTitleLarge` | 18/24 | 700 | 0 | 16 | yes | `titleMediumEmphasized` at 18/24, Bold | a browse tile with a subtitle |
| `statValue` | 28/36 | 700 | -0.3 | 28 | yes | `headlineMediumEmphasized`, tracking -0.3 | stat tiles |
| `fabLabel` | 16/24 | 600 | 0.1 | 16 | no | `titleMedium`, SemiBold | the extended FAB |
| `playLabel` | 16/24 | 600 | 0 | 16 | no | `bodyLarge`, SemiBold | a collection header's Play / Pause |
| `lyricLarge` | 28/36 | 700 | 0 | 22 | yes | `titleLargeEmphasized` at 28/36 | a large lyric line on a card |
| `lyricCurrent` | 34/40 | 700 | -0.3 | 36 | yes | 34/40, weight 700 | the line being sung on the lyrics screen |
| `lyricLine` | 24/32 | 500 | 0 | 22 | no | `headlineSmall`, Medium | lines before and after it, plain lyrics |

Rules for setting text:

- **One line.** Compose draws a single line at the font's natural height and applies the style's line
  height only between wrapped lines. Do the same: a one-line text takes the galley's own height and is
  centred vertically in its row; a wrapping text sets `line_height`.
- **Narrowing.** `attic_kit::narrowing_text(text, TextStyle::PlayerTitle, max_width)` lays the title
  out at width 100; if it is wider than `max_width` it tries the 75 instance, then the 50 instance,
  then truncates the 50 instance with an ellipsis (`NarrowingText` in `Type.kt`).
- **Truncation.** One line with an ellipsis unless a section says otherwise
  (`LayoutJob::wrap.max_rows = 1`, `overflow_character = Some('…')`).
- **Secondary text** is `onSurfaceVariant`.
- **Text is not selectable**, except a licence's text, the About window's version line, and lyrics in
  the plain (unsynced) view.

## Shapes

| Token (`attic_kit::radius`) | Value | Used for |
|---|--:|---|
| `EXTRA_SMALL` | 4 | The inner corners of a group's rows, tooltips |
| `SMALL` | 8 | Covers up to 48, chips, the snackbar |
| `MEDIUM` | 12 | Covers up to 64, a 40 pt toggle or button that is on |
| `LARGE` | 16 | Covers up to 128, FABs, menus, pop-overs, a 56 pt toggle or button that is on |
| `LARGE_INCREASED` | 20 | The outer corners of a group, a row being dragged, covers up to 180 |
| `EXTRA_LARGE` | 28 | Covers above 180, dialogs, info cards, the player bar's top corners, the wide play control while playing |
| `EXTRA_LARGE_INCREASED` | 32 | A collection's header card |
| `EXTRA_EXTRA_LARGE` | 48 | A collection's play button while idle (28 while it plays); Now Playing's paused cover |
| `GROUP_GAP` | 2 | The gap between rows of a group |
| `GROUP_SPACING` | 12 | The space between two groups |

- Buttons, bars, pills and chips' containers that the table does not name are fully round: radius is
  half the height.
- `cover_radius(size)`: 8 up to 48, 12 up to 64, 16 up to 128, 20 up to 180, 28 above.
- `group_corners(index, count)`: 20 on the group's outer corners, 4 inside.
- `on_corner(height)` ("squared off means on"): 11 up to a 36 control, 12 up to 40, 16 up to 56, 28 above.
- An artist is the nine-lobed cookie, never a circle. "Nothing here yet" is the four-leaf clover.
  Recap's play-count badge is the sunny shape. The outlines and how egui fills them are under
  [Components](#components).
- egui's `CornerRadius` holds whole points (`u8`) per corner, which every token above fits. A radius
  that animates (a corner morph) is rounded to the nearest point each frame.

## Spacing

Spacing is written in each component, as on Android. These values have names in
`attic_kit::space` because more than one screen reads them:

| Name | Value | What |
|---|--:|---|
| `PAGE_MARGIN` | 24 | A page's side margin in the content area |
| `COMPONENT_MARGIN` | 16 | The margin the phone components carry; a page adds 8 to reach 24 |
| `PLAYER_MARGIN` | 24 | Now Playing's side margin |
| `GROUP_GAP` / `GROUP_SPACING` | 2 / 12 | Between rows of a group; between two groups |
| `SHELF_GAP` | 12 | Between tiles on a shelf, between grid columns |
| `GRID_ROW_GAP` | 16 | Between rows of a tile grid (Android's value from three columns up; desktop never has fewer) |
| `CHIP_GAP` | 8 | Between chips, between buttons in a button group |
| `SEGMENT_GAP` | 2 | Between connected segments |
| `DOCK_CLEARANCE` | 24 | Under a page's last item |
| `RAIL` | 96 | The rail's width |
| `TITLE_STRIP` | 28 | The title strip's height (0 on Windows and Linux) |
| `PLAYER_BAR` | 80 | The player bar's height |
| `ROOT_BAR` / `DETAIL_BAR` | 72 / 64 | Top bar heights |
| `READABLE` | 720 | The widest column of text, rows or settings |
| `LIST_PANE` | 400 | The Library's list pane |
| `ROW_MIN` / `TILE_MIN` / `BROWSE_MIN` | 360 / 160 / 180 | Minimum column and cell widths |

Row and section measures (64 song row, 72 collection row, the 28/12 section header, the 20/8 list
label, the 64 settings row) are in each component's entry.

## Elevation

Surfaces are separated by tone, not shadow. These pieces cast one, drawn with `epaint::Shadow` under
the shape (two shadows each, as Material's levels are pairs):

| Level | Shadows (offset y, blur, spread, colour) | Used for |
|---|---|---|
| `Elevation::Level2` | 1, 2, 0, black 30% and 2, 6, 2, black 15% | Menus, pop-overs, tooltips |
| `Elevation::Level3` | 1, 3, 0, black 30% and 4, 8, 3, black 15% | A row being dragged, the FAB and extended FAB, the snackbar, dialogs |

A dialog also sits on the scrim. Nothing else has a shadow, and no surface changes colour by elevation.

## Motion

Expressive moves on springs. Spatial springs (position, size, shape) overshoot; effects springs
(colour, alpha) do not. egui has no spring, so the kit has one:
`attic_kit::motion::spring(ui.ctx(), id, target, Spring::FAST_SPATIAL) -> f32` keeps a position and a
velocity per `Id` in `ctx.data_mut()`, steps them each frame, and calls `ctx.request_repaint()` until
the value rests.

| Spring | Damping ratio ζ | Stiffness k | Within 1% after | Overshoot | Used for |
|---|--:|--:|--:|--:|---|
| `FAST_SPATIAL` | 0.6 | 800 | 270 ms | 9.5% | Corner morphs (play control, toggles, segments, a lifted row), the heart's pop, a pressed button widening |
| `DEFAULT_SPATIAL` | 0.8 | 380 | 295 ms | 1.5% | Moves across the window: the player bar sliding in, a detail screen's slide, the seek wave's amplitude |
| `SLOW_SPATIAL` | 0.8 | 200 | 405 ms | 1.5% | Defined for larger moves; no screen uses it yet |
| `FAST_EFFECTS` | 1 | 3800 | 110 ms | none | State layers, the play glyph's cross-fade, toggle colours, exits |
| `DEFAULT_EFFECTS` | 1 | 1600 | 165 ms | none | Most fades: a top bar taking its container colour, row fills, the hero caption, tooltips |
| `SLOW_EFFECTS` | 1 | 800 | 235 ms | none | The cover scheme moving to a new cover |
| `OVERLAY` | 1 | 380 | 340 ms | none | Now Playing, the queue and lyrics rising |

The step, with mass 1, for a frame of `dt` seconds (split a long frame into steps of at most 4 ms;
clamp `dt` to 64 ms so a stalled frame does not jump):

```
a  = -k * (x - target) - 2 * ζ * sqrt(k) * v
v += a * dt
x += v * dt
at rest when |x - target| < 0.001 and |v| < 0.01; then x = target, v = 0
```

Animate a normalised value (0 to 1, or a length in points) and map it to the property. A new target
keeps the current position and velocity, so an interrupted move turns round smoothly.

Other motion:

| What moves | Spec |
|---|---|
| A tab root appearing (Home, Search, Library, Settings) | Fades in on `DEFAULT_EFFECTS` while growing from 92% on `DEFAULT_SPATIAL` about the content area's centre; the old one fades out on `FAST_EFFECTS`. Draw the destination in its own layer and use `ctx.set_transform_layer` for the scale; if that proves costly, keep the fades and drop the scale |
| A detail screen appearing | Slides in a tenth of the content area's width from the end on `DEFAULT_SPATIAL` while fading in on `DEFAULT_EFFECTS`; back reverses it |
| Now Playing, the queue, lyrics | Rise from the window's bottom edge on `OVERLAY` (no overshoot, so no gap opens under them); closing reverses it |
| The player bar | Slides up 80 on `DEFAULT_SPATIAL` and fades in on `DEFAULT_EFFECTS` when the first song is queued |
| A dialog | Scrim fades on `DEFAULT_EFFECTS`; the dialog fades in on `DEFAULT_EFFECTS` while growing from 92% on `DEFAULT_SPATIAL` |
| A menu, a pop-over | Fades in on `FAST_EFFECTS` while growing from 92% towards its anchor corner on `FAST_SPATIAL`; closes on `FAST_EFFECTS` with no scale |
| A tooltip | Appears 600 ms after the pointer rests, fades on `DEFAULT_EFFECTS`; leaves at once |
| The snackbar | Fades in on `DEFAULT_EFFECTS` while rising 16; fades out on `FAST_EFFECTS`; stays 4 s (10 s with an action) |
| The seek wave and the playing wave | One cycle every 1000 ms while playing; flat when paused |
| The loading indicator | Morphs to the next shape every 650 ms, the morph taking the first 70% of each step |
| A long artist line in the player bar | Starts scrolling after 2500 ms |
| A loading screen's indicator | Held back 400 ms, so a fast load shows nothing |
| A cover fading in once loaded | 120 ms, linear |
| Recap's figures counting up | 1600 ms, fast-out-slow-in (`cubic-bezier(0.4, 0, 0.2, 1)`) |
| Window resize | Nothing animates; the layout is recomputed each frame |

While anything animates the app repaints every frame; otherwise it repaints only on input and on
playback ticks (once a second for the times, every frame only while a wave is on screen and playing).
With the OS "reduce motion" setting on, spatial springs are replaced by their end value and only
fades remain; the waves stay flat.

## Icons

Icons are the Material Symbols Rounded glyphs Android bundles
(`app/src/main/res/font/material_symbols_rounded.ttf`: 90 glyphs, axes FILL 0 to 1, weight 300 to
700, optical size 20 to 48), cut into six static instances at weight 400 the same way as the text
font: FILL 0 and FILL 1, each at optical size 20, 24 and 40. Families `sym-f0-o24` and so on.

`attic_kit::symbol(ui, Symbol::QueueMusic, size, filled, tint)` draws one glyph by codepoint, centred
in a `size` square. `Symbol` is the enum in `Symbols.kt`, with the same names and codepoints. Sizes
used are 18, 20, 24 (the default), 28, 32, 36 and 40. The instance is optical size 20 below 24 pt,
24 below 40 pt and 40 from there. Filled is the selected state and the transport glyphs.

The glyphs: add, airplanemode_active, alarm, album, arrow_back, arrow_forward, autoplay, backspace,
bedtime, bluetooth, calendar_month, call, chat_bubble, check, chevron_right, clear_all, close, delete,
do_not_disturb_on, download, drag_handle, edit, edit_note, equalizer, error, expand_less, expand_more,
favorite, file_open, file_save, flashlight_on, folder, folder_open, graphic_eq, grid_view, home,
image, info, ios_share, keyboard_arrow_down, keyboard_arrow_up, language, library_music, light_mode,
local_fire_department, lock, lyrics, map, mic, more_vert, music_note, music_off, new_releases,
nights_stay, notifications, open_in_full, open_in_new, palette, partly_cloudy_day, pause, person,
photo_camera, play_arrow, playlist_add, playlist_play, queue_music, refresh, repeat, repeat_one,
schedule, screen_rotation, search, search_off, sensors, settings, share, shift, shuffle, shuffle_on,
skip_next, skip_previous, smartphone, sort, swap_vert, today, transition_fade, unfold_more, view_list,
volume_up, wb_sunny, wb_twilight, wifi.

Desktop uses only these, so the two apps keep one font. Where desktop needs a meaning the set
lacks, this page names the glyph that stands in: a muted volume is `volume_up` with a slash the
painter draws over it, "Copy file" is `ios_share` and "Copy image" is `image`. A glyph added later
goes into the Android subset first, as the `Symbol` enum's doc says.

The mark is `attic_kit::mark(ui, size, tint)`: the Headroom mark, one even-odd path, 36 wide by 51.5
tall (`Mark.kt` · `AtticMarkVector`), drawn `size` tall in the tint. Tessellate it once into a mesh
(`lyon` or a hand-made triangulation, cached) because it has holes. `wordmark` is the mark at 32 in
`primary`, 10, then "Attic" in `rootTitle`.

The app icon (the Dock, the taskbar, the About window) is the Android launcher icon's art: the
cabinet `#F5EDDD` with the cone and tweeter `#2A211C` on the terracotta ground `#C6533A`, on the
platform's icon shape. The menu-bar status item is the mark alone as a template image, 18 tall.

## App structure

```
attic-app
└─ Shell                               scheme: Scheme::app(dark)
   ├─ title strip                      28, drag region (macOS)
   ├─ rail                             96 wide, full height under the strip
   ├─ content area                     one navigation stack per tab; the selected one is drawn
   │    └─ top bar, page               pages scroll under the player bar
   ├─ player bar                       80, bottom of the content area, from_art(seed)
   ├─ overlay: Now Playing | Queue | Lyrics      full window, from_art(seed)
   ├─ overlay: Recap story             full window scrim, the story centred
   ├─ snackbar                         above the bar, or near the bottom edge over an overlay
   ├─ dialog (one at a time)           scrim, centred
   ├─ menu or pop-over (one at a time) anchored
   └─ tooltip
```

Later items draw over earlier ones. Each is an `egui::Area` on its own layer in this order, so input
goes to the topmost.

### Navigation

- Four destinations: Home, Search, Library and Settings. The shell keeps one stack per destination,
  so each keeps its place and scroll position. Clicking the selected destination pops its stack to
  the root, and at the root scrolls the page to the top. A destination's root has no back button.
- Detail screens push onto the current stack: Album, Artist, Playlist, Folder, Favourites, Genre,
  Mood, Recap, and Settings' own pages. A detail screen has a `detail_app_bar` with a back button
  (`arrow_back`, tooltip "Back" (`back`)). Back is also ⌘[, the mouse's back button, and a two-finger
  swipe right on a trackpad where the OS reports it as back.
- When the Library shows list and detail, the detail pane is not a pushed screen and has no back
  button.
- Settings opens from its rail item, from the app menu and with ⌘,; the menu item and ⌘, do what
  clicking the rail item does. Its pages (Equaliser, Moods and interests, Open-source licences) push
  onto the Settings stack, so the Settings item stays selected while they show. Opening the
  licences from the Help menu or the About window switches to Settings and pushes them there. A
  link into Settings from another page ("Library settings" on an empty library, Song radio at the
  end of the first run) opens Settings at its root. The root top bars carry no Settings button.

### The rail

Ports `ExpressiveRail.kt` · `ExpressiveNavigationRail`. 96 wide, from under the title strip to the
window's bottom edge, on `surface`, no divider.

```
x 0..96
y 28        end of the title strip
y 48..80    the mark, 32 tall, centred (x 37..59), primary
y 108       first item (28 under the mark; its pill sits 6 into it)
            item: 96 wide, 63 tall: 6, pill 56 × 32 centred, 4, label 15, 6
            items 0 apart (the 6 + 6 inside them makes 12 between a label and the next pill)
…
y H-127..H-64 the Settings item, the same 96 × 63 item, its bottom 8 above the indicator's slot
y H-56..H-16  the analysis indicator, 40 × 40, centred, only while analysis runs or is paused
```

- Items under the mark: Home (`home`), Search (`search`), Library (`library_music`), labels "Home"
  (`tab_home`), "Search" (`tab_search`), "Library" (`tab_library`). At the foot: Settings
  (`settings`), label "Settings" (`settings`). Settings keeps its place whether or not the indicator
  shows. In a window too short for both groups, the 8 point gaps hold and the foot moves down.
- Unselected: icon 24 in `onSurfaceVariant`, label `labelMedium` in `onSurfaceVariant`.
- Selected: the pill filled `secondaryContainer`, the icon filled, in `onSecondaryContainer`; label
  `navLabelSelected` in `onSurface`. The pill's colour and the label's weight change on
  `FAST_EFFECTS`; the pill does not change size.
- Hover, focus and press draw their state layer on the pill (56 × 32, fully round), in `onSurface`
  (unselected) or `onSecondaryContainer` (selected). The focus ring goes round the pill.
- The whole 96 × 63 item is the hit area. ⌘1, ⌘2, ⌘3 select Home, Search and Library, and ⌘, selects
  Settings. With focus in the rail, up and down move between items in the order Home, Search,
  Library, Settings, and Enter or Space selects.
- Clicking the mark does nothing on macOS. On Windows and Linux it opens the application menu (see
  [the menu bar](#the-menu-bar)).
- The analysis indicator is described under Analysis progress in [Screens](#screens).

### The content area

x 96 to the window's end edge, y 28 to the bottom edge. A top bar comes first (72 for a tab root, 64
for a detail screen), then the page, which scrolls. The player bar covers the bottom 80 of the area
while a song is queued; pages pad their end by 24 plus those 80.

### The player bar

Ports `ExpressivePlayerBar.kt` · `ExpressivePlayerBar`. 80 tall at the bottom of the content area,
on the cover scheme's `surfaceContainer`, top corners 28, bottom corners square. Start: a 56 cover,
title over artist. Centre (36% of the bar, 320 to 480): previous, a 48 play control, next, over the
elapsed time, the wavy progress and the length. End: heart, queue, lyrics, volume. Its full
description is under Player bar in [Screens](#screens).

### Overlays

- **Now Playing** covers the whole window, the rail and the player bar included, on the cover
  scheme's `surface`. It opens from the player bar's cover or titles and with ⇧⌘P; Esc, its close
  button and ⇧⌘P close it. The title strip stays above it for dragging the window.
- **Queue** and **Lyrics** are overlays of the same kind. From the player bar's buttons they open
  directly (⇧⌘U, ⇧⌘L); from Now Playing they show in its end half, and its full-window button opens
  the lyrics overlay over it. Esc closes the topmost.
- **Recap's story** is a full-window scrim with the story centred at a phone's proportions.

### What Android's sheets become

| Android | Desktop |
|---|---|
| A bottom sheet that lists actions: the track menu, Now Playing's menu, a tile's menu | A **menu**: under its overflow button, or at the pointer on a right click |
| A bottom sheet with content or controls: playlist picker, add songs, language, share, sleep timer, equaliser | A **dialog**: centred, at most 560 wide (400 for a short form, 720 for the equaliser) |
| An alert dialog: new playlist, rename, delete, restore | A **dialog**, 400 wide |
| A dropdown menu: sort, Transitions | A **menu** under its row or button |
| A full-screen overlay: Now Playing, queue, lyrics | A full-window **overlay** |
| A system picker: choose a backup file, save a backup | The system file dialog (`rfd`) |
| The Android share sheet | Dialog rows: save, copy, reveal in the file manager |
| The media notification, the lock screen | The system's Now Playing and media keys |
| The home-screen widget | The menu-bar mini player |
| The analysis notification | The indicator at the rail's foot |
| The snackbar | The snackbar, centred in the content area |

Only one dialog and one menu are open at a time. A dialog traps keyboard focus: Tab cycles inside
it, Esc and a click on the scrim cancel, Enter triggers the confirm button unless a multi-line field
has focus. Initial focus is the first text field, or else the confirm button. A menu takes arrow
keys, Enter, Esc, and a letter key jumps to the next item starting with it. A dialog or menu opened
over Now Playing, the queue or lyrics is drawn on the cover's scheme.

## Input

### Pointer

- Hover, focus, pressed and disabled are the [state layers](#state-layers). Every component entry
  says which shape the layer takes.
- The cursor is the arrow over buttons, rows, tiles, chips and menus. It is the pointing hand only
  over a text link (an artist's name in a header, a link in About, a licence's URL), the I-beam in a
  text field or selectable text, grab over a drag handle and grabbing while dragging, and the
  horizontal resize cursor nowhere (panes are not resizable).
- A click acts on release inside the component. A single click on a song row plays it, as a tap does
  on Android; double click is not used.
- **Right click** opens, at the pointer, the menu a row's overflow button or an Android long press
  opens: on a song row, a song tile and an instant mix pill. Albums, artists and playlists have no
  such menu on Android and none on desktop. A right click elsewhere does nothing.
- Every icon-only button has a **tooltip**: its Android content description, then its shortcut where
  one exists ("Next ⌘→"). Truncated one-line titles show their full text in a tooltip.
- **Scrolling**: wheel and trackpad, with the system's momentum. Shelves and the carousel scroll
  sideways with a horizontal wheel or trackpad gesture, with shift + wheel, and with the hover
  buttons at their edges. The kit's overlay scrollbar shows while scrolling or while the pointer is
  within 16 of the edge, and can be dragged.
- **Drag** needs 4 points of movement before it starts, so a click on a draggable row still plays it.

### Keyboard

Focus order follows the tablet spec: the rail, the content area (top bar, then the page top to
bottom, start to end), the player bar. Tab and ⇧Tab move through every control. Inside a list or a
grid the arrow keys move between rows or tiles, Home and End jump to the first and last, Page Up and
Page Down scroll a page. Enter activates the focused row or button; Space does too, except on a song
row, where Space is play/pause. The context-menu key and ⇧F10 open the focused row's menu.

On Windows and Linux Ctrl replaces ⌘ and Alt replaces ⌥.

| Shortcut | Action |
|---|---|
| Space | Play or pause (not while a text field has focus) |
| ⌘→ / ⌘← | Next / previous |
| ⇧⌘→ / ⇧⌘← | Seek forward / back 10 seconds |
| ⌘↑ / ⌘↓ | Volume up / down by 5% |
| ⌥⌘↓ | Mute |
| ⌘S | Shuffle on or off |
| ⌘R | Repeat: off, all, one |
| ⌘L | Add the current song to Favourites, or remove it |
| ⌘1 / ⌘2 / ⌘3 | Home / Search / Library |
| ⌘F | Search: go to Search and focus the field |
| ⌘, | Settings |
| ⌘O | Add music folder… |
| ⌥⌘R | Rescan library |
| ⌘N | New playlist… |
| ⌘[ | Back |
| ⇧⌘P | Now Playing, open or close |
| ⇧⌘U | Up next (the queue) |
| ⇧⌘L | Lyrics |
| ⇧⌘E | Equaliser… |
| ⇧⌘T | Sleep timer… |
| Esc | Close the topmost menu, dialog or overlay; in the search field, clear the text, then leave the field |
| Delete or ⌫ | Remove the focused row from the queue, or from a playlist in reorder mode |
| ⌥↑ / ⌥↓ | Move the focused row up or down in the queue or in reorder mode |
| ⌘+ / ⌘− / ⌘0 | Zoom the interface in or out (80% to 200%), or back to 100% |
| ⌃⌘F | Full screen |
| ⌘W | Close the window (macOS: the app and playback keep running; Windows and Linux: quit) |
| ⌘Q | Quit |

The media keys and the system's Now Playing controls do what Space, ⌘→ and ⌘← do, whether or not
the window has focus.

### Drag and drop

- **Folders dropped on the window** are added as music folders and scanned. **Audio files dropped on
  the window** play at once as a queue of their own, in the order given, the way Android opens a file
  from another app. The overlay drawn during the drag is under Dropping files in [Screens](#screens).
- **Rows drag to reorder** in the queue and in a playlist's reorder mode, by the handle or by the row
  itself. The row lifts (all four corners 20, Elevation level 3, the dragged state layer) and the
  others make room on `DEFAULT_SPATIAL`. The list scrolls when the pointer is within 48 of its top or
  bottom edge.
- Nothing else is a drag source in this version: songs are not dragged onto playlists or out of the
  window.

## The menu bar

On macOS the app has a native menu bar (the `muda` crate). Items that do not apply are disabled, not
hidden. Checked items show a tick.

| Menu | Items |
|---|---|
| **Attic** | About Attic · — · Settings… ⌘, · — · Services · — · Hide Attic ⌘H · Hide Others ⌥⌘H · Show All · — · Quit Attic ⌘Q |
| **File** | Add Music Folder… ⌘O · Rescan Library ⌥⌘R · — · New Playlist… ⌘N · — · Back Up… · Restore… · — · Close Window ⌘W |
| **Edit** | Undo ⌘Z · Redo ⇧⌘Z · — · Cut ⌘X · Copy ⌘C · Paste ⌘V · Select All ⌘A · — · Find ⌘F (text fields only, except Find) |
| **Playback** | Play / Pause Space · Next ⌘→ · Previous ⌘← · — · Seek Forward ⇧⌘→ · Seek Back ⇧⌘← · — · Shuffle ⌘S (checked while on) · Repeat ▸ Off, All, One (the current one checked; ⌘R steps) · — · Add to Favourites / Remove from Favourites ⌘L · — · Volume Up ⌘↑ · Volume Down ⌘↓ · Mute ⌥⌘↓ · — · Equaliser… ⇧⌘E · Sleep Timer… ⇧⌘T |
| **View** | Home ⌘1 · Search ⌘2 · Library ⌘3 · — · Now Playing ⇧⌘P · Up Next ⇧⌘U · Lyrics ⇧⌘L · — · Recap · — · Actual Size ⌘0 · Zoom In ⌘+ · Zoom Out ⌘− · — · Enter Full Screen ⌃⌘F |
| **Window** | Minimise ⌘M · Zoom · — · Attic · Bring All to Front |
| **Help** | Attic Help (opens the website) · Privacy Policy · Open-Source Licences · Report an Issue |

- The Playback items that need a song (everything but Equaliser… and Sleep Timer…) are disabled while
  nothing is queued. "Play / Pause" reads "Play" or "Pause" for the current state.
- "Recap" is disabled until the Recap has something to show, as its card on Home is hidden then.
- "Back Up…" and "Restore…" do what the rows in Settings › Backup and restore do.
- Closing the window on macOS leaves the app and the music running; the Dock icon or
  "Attic" in the Window menu opens it again.
- Windows and Linux have no menu bar. The same commands are a `menu` opened by clicking the mark at
  the top of the rail: Settings, Add music folder…, Rescan library, New playlist…, Back up…,
  Restore…, Recap, About Attic, Quit, each with its Ctrl shortcut. Playback and View commands are
  reachable from the window itself and from their shortcuts.

Menu titles and items are strings like any other; their ids are in [New strings](#new-strings).

## Components

The kit, `desktop/crates/attic-kit`. Each entry names the Android composable it ports. Tokens are the ones above, by name.

The kit is `desktop/crates/attic-kit`. This chapter ports every composable of the Android Expressive
kit in `Cover.kt`, `Shapes.kt`, `Buttons.kt`, `Lists.kt`, `Navigation.kt`, `Tiles.kt`, `Surfaces.kt`,
`Mark.kt`, `Symbols.kt`, `Type.kt`, `ExpressiveRail.kt`, `ExpressiveAdaptive.kt`, and the settings rows
in `ExpressiveSettings.kt` and `ExpressiveLicences.kt` (all under
`app/src/main/java/app/attic/player/ui/expressive/`), and adds the pieces only a desktop needs.

Described elsewhere: the play controls of `PlayControls.kt` (`play_button`, `skip_button`,
`transport`, `seek_bar`, `seek_times`, `story_progress`, `wavy_linear_progress`, `loading_indicator`,
`now_playing_wave`), the player bar, the equaliser's band graph, Recap's cards, the mood tile and
mood picks card (`ExpressiveMoods.kt`), and the collection header.

### Reading an entry

- **Signatures.** Every component is a function `attic_kit::name(ui: &mut egui::Ui, …)`; the `ui`
  argument is left out of the sketches. It returns `egui::Response` unless a result type is named: a
  click is `response.clicked()`, a right click `response.secondary_clicked()`. Options with defaults
  are an `…Opts` struct with `Default`. A slot is `impl FnOnce(&mut Ui)`. Art is
  `Option<egui::TextureId>`: a square texture the app has already centre-cropped when decoding
  (Android's `ContentScale.Crop`); `None` is "no art".
- **Text styles** are the kit's `TextStyle` names from [Type](#the-scale), with the Android expression
  in brackets where the style is a copy: `rowTitle` (`bodyLarge`, weight 500, line 22).
- **Springs** are the [Motion](#motion) tokens. `FAST_SPATIAL` is Android's
  `ExpressiveMotion.fastSpatial()`, and so on.
- **The layout box.** Where Android wraps a control in a 48 dp touch target
  (`minimumInteractiveComponentSize`: icon buttons, toggles, the heart, chips), desktop keeps the
  same 48 layout box, so every padding and position below is Android's. The visual keeps its size
  (40, 32) centred in the box, the state layer and focus ring follow the visual, and the pointer hit
  area is the box. Two boxes never overlap, because they are laid out side by side. `dense: true` on
  an icon button drops the box (layout equals the visual) for places that say so.
- **States.** Every clickable component has the [state layers](#state-layers): hovered 8%, focused
  10% with the focus ring, pressed 10%, all in the content colour named in its entry, drawn over the
  container in the shape named "layer". There is no ripple. Disabled: a component with a container
  (a filled or tonal button, FAB, selected chip, segment) draws the container in `onSurface` at 12%
  and its content in `onSurface` at 38%, which is what Material's `Button` draws on Android; a
  component with no container (standard icon button, heart, row, menu item) draws its own content
  colour at 38%; an outlined or text `button` draws its label in `onSurface` at 38%, as Material's
  does. A disabled component takes no hover, focus or press and shows no tooltip.
- **Touch to desktop.** A long press (`onLongClick`) is a right click, the context-menu key or ⇧F10
  on the focused component. A swipe has a replacement named in its entry. Haptics are dropped.
- **Tooltips.** Every icon-only button shows its Android content description as a
  [tooltip](#desktop-only-components). A one-line text that was cut with an ellipsis shows its full
  text as the tooltip of the row or tile that holds it.
- **Rounded clips.** egui clips to axis-aligned rectangles only. Where Android clips content to a
  rounded shape (`Modifier.clip`), draw each fill, picture and state layer with that shape's own
  corner radii instead. A focus ring on a component that fills its clip (a row in a group cell, a
  menu item, a carousel item) is drawn inside: a 2 pt `secondary` stroke inset 2 from the edge, with
  the shape's radii less 2.

### Shape outlines

Ports `Shapes.kt` · `ExpressiveShapes`, `CoverShape`, `RadialShape`, `CookieShape`, `CloverShape`,
`SunnyShape`, `PuffShape`, `BurstShape`, `LoaderShapes`. The radius tokens are in [Shapes](#shapes).

| Rust | Ports | Returns |
|---|---|---|
| `cover_radius(size: f32) -> u8` | `ExpressiveShapes.coverRadius`, `CoverShape` | 8 for `size` ≤ 48, 12 for ≤ 64, 16 for ≤ 128, 20 for ≤ 180, 28 above. `size` is the shorter side of the rect |
| `group_corners(index: usize, count: usize) -> CornerRadius` | `ExpressiveShapes.groupItemShape` | `nw = ne = 20` when `index == 0`, else 4; `sw = se = 20` when `index == count - 1`, else 4. A single row has all four at 20 |
| `on_corner(height: f32) -> u8` | `ExpressiveShapes.onCorner` | 11 for `height` ≤ 36, 12 for ≤ 40, 16 for ≤ 56, 28 above |
| `PILL` | `ExpressiveShapes.Pill` | half the shorter side |

#### Radial shapes

`RadialShape` holds 180 radii, one per angle step around the centre:
`struct RadialShape { radii: [f32; 180] }`. Sample `i` is at angle `2π·i/180` radians. Angle 0 points
right (+x) and angles grow clockwise on screen, because y grows downwards. A radius is in half-box
units: the outline point for sample `i` in a rect with centre `(cx, cy)` and half-size `(hx, hy)`,
turned by `rotation` radians, is

```
a = 2π·i/180 + rotation
x = cx + cos(a) · radii[i] · hx
y = cy + sin(a) · radii[i] · hy
```

(`RadialShape.path`). Consecutive points are joined by straight lines and the path is closed. A
radius of 1 touches the box's edge on an axis; a radius up to √2 is still inside the box on a
diagonal. `rotation` is 0 for every use in this chapter; the loading indicator turns its shape.

The named shapes (cookie, clover, sunny, puff, burst) are not functions of angle. Each is a list of
polygon points in percent of the box, resampled once at start-up by `RadialShape::from_polygon(points: &str)`, which follows
`RadialShape.fromPolygon` line by line:

1. Read every number followed by `%` in order (`(-?[0-9.]+)%`) and map it with `v / 50 - 1`, so 0%
   is -1, 50% is 0 and 100% is 1. Pair them as `(x, y)`.
2. For each point: `angle = atan2(y, x)`, plus `2π` if negative; `radius = sqrt(x² + y²)`. Sort the
   `(angle, radius)` pairs by angle.
3. For each `i` in `0..180`, with `angle = 2π·i/180`: `after` is the index of the first pair whose
   angle is ≥ `angle`, or 0 if there is none; `before = (after - 1 + n) % n`;
   `span = ((a1 - a0) + 2π) % 2π`; `into = ((angle - a0) + 2π) % 2π`;
   `radii[i] = r0` if `span == 0`, else `r0 + (r1 - r0) · (into / span)`, where `(a0, r0)` and
   `(a1, r1)` are the pairs at `before` and `after`.

Use `f32` throughout, as the Kotlin does. The radii are not rescaled afterwards: the polygon already
fills its box.

| Rust const | Ports (`Shapes.kt`) | Points | Used for | Check (4 decimals) |
|---|---|--:|---|---|
| `COOKIE` | `CookieShape`, lines 158 to 171 | 120 | An artist, at every size. Nine lobes | `r[0]` 0.9540, `r[7]` 0.9066, `r[45]` 0.8840, `r[135]` 1.0000; min 0.8840, max 1.0000 |
| `CLOVER` | `CloverShape`, lines 177 to 188 | 96 | The empty library's picture. Four lobes on the diagonals | `r[0]` 0.9120, `r[10]` 1.0450, `r[22]` 1.2320, `r[45]` 0.9120; max 1.2320 |
| `SUNNY` | `SunnyShape`, lines 194 to 209 | 144 | Recap's play-count badge. Eight shallow lobes | `r[0]` 1.0000, `r[7]` 0.9158, `r[10]` 0.9344, `r[22]` 0.9162; min 0.9158 |
| `PUFF` | `PuffShape`, lines 215 to 230 | 144 | A digit shape on Recap's intro card. A soft square inset 6.5% | `r[0]` 0.8700, `r[7]` 0.8989, `r[10]` 0.9237, `r[22]` 1.0000 |
| `BURST` | `BurstShape`, lines 233 to 244 | 96 | The loading indicator's first shape. Eight points | `r[0]` 1.0000, `r[7]` 0.8638, `r[10]` 0.8092, `r[22]` 0.9973; min 0.8024 |

Copy the point strings from `Shapes.kt` into `attic-kit/src/shapes.rs` unchanged, and keep the
check column as a unit test.

`RadialShape::of(f: impl Fn(f64) -> f64)` (`RadialShape.of`) makes a shape from a function of angle:
`raw[i] = f(2π·i/180)` in `f64`, then `radii[i] = (raw[i] / max(raw)) as f32`, so the widest sample
is exactly 1. `RadialShape::lerp(from, to, t)` blends two shapes radius by radius:
`from[i] + (to[i] - from[i]) · t`. The loading indicator (its own entry is with the play controls)
morphs through `LOADER_SHAPES`, in this order (`LoaderShapes`):

| # | Shape | Definition |
|--:|---|---|
| 1 | burst | `BURST` |
| 2 | cookie | `COOKIE` |
| 3 | pentagon | `of(rounded_polygon(5, 0.35))` |
| 4 | pill | `of(pill)` |
| 5 | sunny | `of(lobed(8, 0.10))`, not the `SUNNY` polygon |
| 6 | four-leaf | `of(lobed(4, 0.22))`, not the `CLOVER` polygon |
| 7 | oval | `of(a → 1 / sqrt(cos(a)² + (sin(a) / 0.82)²))` |

```
lobed(lobes, depth)(a) = 1 - depth · (1 - cos(lobes · a)) / 2

rounded_polygon(sides, softness)(a):
    sector  = 2π / sides
    local   = ((a + π/2) mod sector + sector) mod sector - sector / 2
    polygon = cos(sector / 2) / cos(local)
    polygon · (1 - softness) + softness · cos(sector / 2) · 1.08

pill(a):                                  a stadium, set on the diagonal
    t = a - π/4;  x = cos(t);  y = sin(t);  half = 0.62;  straight = 1 - half
    low = 0;  high = 2
    repeat 30 times:
        r  = (low + high) / 2
        px = |x · r|;  py = |y · r|;  dx = max(px - straight, 0)
        inside = if px ≤ straight { py ≤ half } else { dx² + py² ≤ half² }
        if inside { low = r } else { high = r }
    low
```

`mod` is the remainder with the sign of the dividend (Kotlin's and Rust's `%`), which is why
`rounded_polygon` adds `sector` and takes it again.

**Filling a radial shape in egui.** egui fills convex paths only, and these outlines are concave.
They are star-shaped about the centre, so `radial_mesh(shape: &RadialShape, rect: Rect, rotation:
f32, fill: RadialFill) -> epaint::Mesh` builds a triangle fan, with
`enum RadialFill { Color(Color32), Texture(TextureId) }`:

- `p[i]` are the 180 outline points from the formula above. `n[i]` is the unit normal at `p[i]`:
  the perpendicular of `p[i+1] - p[i-1]` (indices wrap) that points away from the centre.
- Feather `f = 0.5 / pixels_per_point`. `inner[i] = p[i] - n[i]·f`, `outer[i] = p[i] + n[i]·f`: a
  ring one physical pixel wide across the true outline, as egui feathers its own shapes.
- Vertices, 361 in all: the centre; the 180 `inner` points; the 180 `outer` points. Centre and
  `inner` take the fill colour (white for a texture); `outer` takes `Color32::TRANSPARENT`.
- Indices: for each `i` with `j = (i + 1) % 180`, the fan triangle `(centre, inner[i], inner[j])`
  and the ring's two triangles `(inner[i], outer[i], outer[j])` and `(inner[i], outer[j], inner[j])`.
- UVs: for `Texture`, `uv = ((x - rect.left) / rect.width, (y - rect.top) / rect.height)` for every
  vertex and `mesh.texture_id` is the cover; for `Color`, every UV is `epaint::WHITE_UV`.

Paint it with `Shape::mesh`. The 180 unit points per shape are computed once; the mesh is rebuilt
when the rect or `pixels_per_point` changes. A state layer over a radial shape is the same mesh in
the layer colour. A focus ring round one is `Shape::closed_line` through `p[i] + n[i]·3` with a 2 pt
`secondary` stroke.

### Icons and the mark

| Rust | Ports | Spec |
|---|---|---|
| `symbol(symbol: Symbol, size: f32, filled: bool, tint: Color32)` | `Symbols.kt` · `SymbolIcon`, `Symbol` | One glyph of Material Symbols Rounded, by codepoint, at weight 400, in a `size` × `size` box. Font size equals `size`. The family is one of the six static instances in [Icons](#icons): FILL 1 when `filled`, optical size 20 for `size` < 24, 24 for `size` < 40, 40 from there (`opticalSizeFor`). Default size 24. `Symbol` has the Android enum's names and codepoints, and `Symbol::named("queue_music")`. Not interactive; no tooltip unless the caller adds one |
| `mark(size: f32, tint: Color32)` | `Mark.kt` · `AtticMarkIcon`, `AtticMarkVector` | The Headroom mark, `size` tall and `size · 36 / 51.5` wide (about 0.7), in one colour |
| `wordmark(text: &str, style: TextStyle, mark_size: f32)` | `Mark.kt` · `AtticWordmark` | `mark` at `mark_size` (default 32) in `primary`, 10, then the text on one line, centred vertically. No Android screen calls it, and desktop's Home bar has no mark (the rail carries it) |

Drawing notes:

- **A glyph.** Android centres the glyph in its box with `lineHeight = 1.em` and trims both edges.
  In egui, lay the single character out with `FontId::new(size, family)` and paint its galley so
  that the em box, not the font's ascent-to-descent box, is centred in the `size` square. Set each
  symbol family's `FontTweak::y_offset_factor` once so this holds, and keep a test that renders
  `Symbol::Add` at 24 and finds the ink's centre within half a pixel of the box's centre.
- **The mark** is one even-odd path in a 36 × 51.5 box (the SVG's bounding box, x 35.2 to 71.2 and
  y 27 to 78.5, moved to the origin). Its contours:

  | Contour | Geometry | Even-odd result |
  |---|---|---|
  | Cabinet | polygon (0, 51.5), (0, 20.78), (36, 0), (36, 51.5) | filled |
  | Woofer | circle, centre (18, 33.5), radius 12 | a hole |
  | Dust cap | circle, centre (18, 33.5), radius 4.8 | filled again inside the woofer |
  | Tweeter | circle, centre (25.8, 15), radius 3.8 | a hole |

  Scale by `size / 51.5`. Tessellate with `lyon` (`FillRule::EvenOdd`, tolerance 0.05 px) and add a
  one-pixel feather strip along every contour as for a radial shape; cache the mesh per size in
  physical pixels and tint it per draw.

### Type helpers

| Rust | Ports | Spec |
|---|---|---|
| `narrowing_text(text: &str, style: TextStyle, color: Color32, max_width: f32, max_lines: usize)` | `Type.kt` · `NarrowingText` | Lays the text out at width 100. If it overflows `max_lines` (default 1) within `max_width`, tries the style's width-75 instance, then width-50; the first that fits is used; if none fits, the width-50 instance is cut with an ellipsis. The choice is cached by (text, style, `max_width`, `max_lines`). `widths` can be overridden (Recap passes 82, 66, 50) |
| `fit_text(text: &str, style: TextStyle, color: Color32, max_width: f32)` | `ExpressiveRecapCards.kt` · `FitText` (not in `Type.kt`) | One line, never wrapped. Measure at the style's size; if the width `w` is over `max_width`, scale font size and line height by `max_width / w`. No ellipsis |
| `TextStyle::emphasized()` | `Type.kt` · `TextStyle.emphasized` | The style's emphasised partner: `ROND` 100 and weight 700 unless a weight is given. On desktop this is a lookup of the partner style, because each is its own font instance |
| `TextStyle::narrowed(width)` | `Type.kt` · `TextStyle.narrowed` | The same style on the width axis (100, 75, 50, or the widths Recap uses). A lookup of a cut instance |

Tabular figures (`fontFeatureSettings = "tnum"`) are the `-tnum` instances: `rowNumber`, `rowRank`,
`figures`.

### Covers

Ports `Cover.kt`. A cover is a square: `size: Some(s)` gives an `s` × `s` rect, `None` fills the
width it is given and takes the same height. None of these is interactive; the row or tile around
them is.

| Rust | Ports | Spec |
|---|---|---|
| `cover(art: Option<TextureId>, size: Option<f32>, shape: CoverShape)` | `Cover` | Ground `surfaceContainerHighest` in the shape. On it the no-art glyph: `music_note`, outlined, `0.46 ×` the cover's width, `onSurfaceVariant`, centred. Over both, the picture, filling the square. `enum CoverShape { BySize, Square, Circle, Cookie, Rounded(u8) }`; `BySize` (the default) is a rounded rect with `cover_radius` of the measured side |
| `artist_cover(art, size)` | `ArtistCover` | `cover` with `CoverShape::Cookie`. Never a circle |
| `mosaic(arts: &[TextureId], size, shape)` | `Mosaic` | With four or more textures: the first four in a 2 × 2 grid with no gap, in reading order (index `row · 2 + column`), each quarter exactly half the side. With fewer: `cover(arts.first(), …)`. Pass covers from different albums (`mosaicIds` in `ui/Components.kt`) |
| `favourites_art(size, shape)` | `FavouritesArt` | Ground `tertiaryContainer`; `favorite`, filled, `0.5 ×` the width, `onTertiaryContainer`, centred. The one use of the tertiary container besides the Favourites pill |
| `no_art(size, shape)` | `NoArt` | The ground and glyph of `cover(None, …)` |

Drawing notes:

- **Rounded rect.** `egui::Image::from_texture((id, vec2(s, s))).corner_radius(cover_radius(s))`,
  UV `0..1`. The ground is `painter.rect_filled(rect, radius, surface_container_highest)`.
  `Circle` is radius `s / 2`; `Square` is 0.
- **Cookie.** `radial_mesh(&COOKIE, rect, 0.0, Texture(id))` over
  `radial_mesh(&COOKIE, rect, 0.0, Color(surface_container_highest))`; the glyph between them.
- **Mosaic.** Four images, each given the shape's radius on its one outer corner and 0 on the other
  three: top-left `CornerRadius { nw: r, ne: 0, sw: 0, se: 0 }`, top-right `ne`, bottom-left `sw`,
  bottom-right `se`. In `Cookie` the mosaic is not used on Android and is not supported.
- **Fade in.** A picture appears over the ground in 120 ms, linear (`AtticApp.kt` ·
  `crossfade(120)`). The kit keeps the time each `TextureId` was first painted, in
  `ctx.data_mut()`; a texture first painted at `t0` is drawn with alpha `min(1, (now - t0) / 0.12)`
  and requests repaints until 1. A texture that has been painted before, on any screen, is drawn at
  full alpha at once, as a cover from Coil's memory cache is. When `art` changes from one texture to
  another the new one fades over the ground, not over the old picture.

### Buttons

Ports `Buttons.kt`.

| Rust | Ports | Spec |
|---|---|---|
| `button(text: &str, opts: ButtonOpts)` | `ExpressiveButton`, `ButtonVariant`, `ButtonSize` | See [Button](#button) |
| `icon_button(symbol: Symbol, description: &str, opts: IconButtonOpts)` | `ExpressiveIconButton`, `IconButtonVariant`, `IconButtonWidth` | See [Icon button](#icon-button) |
| `toggle_button(symbol: Symbol, checked: bool, description: &str, opts: ToggleOpts)` | `ExpressiveToggleButton` | See [Toggle button](#toggle-button) |
| `heart_button(favourite: bool, enabled: bool)` | `HeartButton` | A 40 circle in a 48 box, no container. `favorite` at 24: outlined in the standard icon tint while off, filled in `primary` while on. When `favourite` changes (not on first draw) the glyph's scale snaps to 0.8 and returns to 1 on `FAST_SPATIAL`. Layer: the 40 circle, in the glyph's colour. Tooltip "Add to favourites" (`favourite_add`) or "Remove from favourites" (`favourite_remove`), with ⌘L after it where the heart is the current song's |
| `button_group(fill: bool, spacing: f32, add: impl FnOnce(&mut ButtonGroup))` | `ButtonGroup`, `ButtonGroupScope.groupItem` | See [Button group](#button-group) |
| `fab(symbol: Symbol, description: &str, primary: bool)` | `ExpressiveFab` | 56 × 56, corners 16, `Elevation::Level3`. Container `primaryContainer`, glyph 24 in `onPrimaryContainer`; with `primary`, `primary` and `onPrimary`. Layer: the container shape, in the glyph's colour. Tooltip: the description. No Android screen calls it |
| `extended_fab(text: &str, symbol: Symbol, expanded: bool)` | `ExpressiveExtendedFab` | 56 tall, corners 16, `primaryContainer`, `Elevation::Level3`. Expanded: 16, the glyph at 24, 12, the label in `fabLabel` (`titleMedium`, weight 600) on one line, 20; at least 80 wide. Not expanded: 56 wide, the glyph centred, the label gone. Content `onPrimaryContainer`. The width moves on `DEFAULT_SPATIAL` and the label's alpha on `FAST_EFFECTS` (Material uses its own tweens). Layer: the container. Tooltip while collapsed: the text |
| `split_button(text: &str, menu_description: &str, leading: Option<Symbol>) -> SplitResponse` | `SplitButton` | Two halves 40 tall, 2 apart, both `secondaryContainer` with `onSecondaryContainer` content. Action half: corners 20 at the start, 4 at the end; padding 16 start, 12 end; an optional 20 glyph (outlined) and 8; the label in `button` (`labelLarge`, weight 600), one line. Menu half: corners 4 at the start, 20 at the end; padding 10 start, 12 end; `keyboard_arrow_down` at 20; 42 wide. `SplitResponse { action: Response, menu: Response }`. Each half has its own layer and focus ring in its own shape. The menu half's tooltip is `menu_description`; its menu opens under the whole button, start-aligned |
| `floating_toolbar(vibrant: bool, floating: bool, height: f32, add: impl FnOnce(&mut Ui))` | `FloatingToolbar` | A pill `height` tall (default 64), 8 padding at each end, its children centred vertically with equal space around each. Container `surfaceContainerHigh`, content `onSurfaceVariant`; `vibrant`: `primaryContainer`, `onPrimaryContainer`. `floating` adds `Elevation::Level3`. Standard icon buttons inside take the toolbar's content colour (`with_icon_tint`). No screen uses it |
| `with_icon_tint(tint: Color32, add: impl FnOnce(&mut Ui))` | `LocalStandardIconTint` | Sets the glyph colour of standard icon buttons, off toggles and the off heart inside it. Outside any, it is `onSurfaceVariant` |

#### Button

`ButtonOpts { variant: Filled | Tonal | Outlined | Text, size: Small | Medium, leading:
Option<Symbol>, leading_filled: bool (default true), trailing: Option<Symbol>, squared: bool,
enabled: bool, content_color: Option<Color32>, fill_width: bool }`.

| | Small | Medium |
|---|--:|--:|
| Height | 40 | 56 |
| Side padding (filled, tonal, outlined) | 16 | 24 |
| Side padding (text variant, either size) | 12 | 12 |
| Padding on a side that has a glyph | 4 less | 4 less |
| Glyph | 20 | 24 |
| Between glyph and label | 8 | 8 |
| Label | `button` (`labelLarge`, weight 600) | `buttonMedium` (`labelLarge` at 16/24, weight 600) |
| Corner at rest | 20 | 28 |
| Corner when `squared` | 12 | 16 |
| Minimum width | 58 | 58 |

The leading glyph is filled unless `leading_filled` is false; the trailing glyph is outlined. The
label is one line. `fill_width` stretches the button and centres its content.

| Variant | Container | Content | Border |
|---|---|---|---|
| `Filled` | `primary` | `onPrimary` | |
| `Tonal` | `secondaryContainer` | `onSecondaryContainer` | |
| `Outlined` | none | `onSurfaceVariant` | 1 pt `outlineVariant`, inside the shape |
| `Text` | none | `primary`, or `content_color` (`error` for "Delete playlist") | |

- The corner moves between its rest and `squared` values on `FAST_SPATIAL` ("squared off means on":
  a collection's Play button while it reads Pause). Nothing else animates.
- Layer: the button's rounded rect, in the content colour. Focus ring 2 outside it, same corner.
- Disabled: `Filled` and `Tonal` take the container rule above; `Outlined` keeps its border and
  draws content in `onSurface` at 38%; `Text` draws content in `onSurface` at 38%.
- Enter or Space on the focused button clicks it.

#### Icon button

`IconButtonOpts { variant: Standard | Filled | Tonal | Outlined, medium: bool, width: Narrow |
Default | Wide, filled: bool, enabled: bool, tint: Option<Color32>, icon_size: f32 (default 24),
dense: bool }`.

| Visual (width × height) | Narrow | Default | Wide |
|---|--:|--:|--:|
| regular | 32 × 40 | 40 × 40 | 52 × 40 |
| `medium` | 48 × 56 | 56 × 56 | 72 × 56 |

The layout box is the visual grown to at least 48 on each axis (48 × 48, 52 × 48, 56 × 56,
72 × 56), the visual centred in it. Fully round.

| Variant | Container | Glyph |
|---|---|---|
| `Standard` | none | the standard icon tint (`onSurfaceVariant`, or the enclosing `with_icon_tint`) |
| `Filled` | `primary` | `onPrimary` |
| `Tonal` | `secondaryContainer` | `onSecondaryContainer` |
| `Outlined` | none, 1 pt `outlineVariant` border | `onSurfaceVariant` |

`tint` replaces the glyph colour in any variant. `filled` draws the filled glyph. Layer: the visual
pill, in the glyph colour. Tooltip: `description`, with the shortcut where the screen gives one.
Disabled: `Filled` and `Tonal` take the container rule; the others draw the glyph at 38%.

#### Toggle button

`ToggleOpts { medium: bool, width: Narrow | Default | Wide, tonal_when_off: bool, enabled: bool }`.
Sizes and layout box as the icon button.

| | Off | Off with `tonal_when_off` | On |
|---|---|---|---|
| Container | `primary` at alpha 0 | `secondaryContainer` | `primary` |
| Glyph | standard icon tint, outlined | `onSecondaryContainer`, outlined | `onPrimary`, filled |
| Corner (all four) | half the height: 20, or 28 `medium` | the same | `on_corner(height)`: 12, or 16 `medium` |

- The corner moves on `FAST_SPATIAL`; container and glyph colour move on `FAST_EFFECTS`. The glyph
  swaps between outlined and filled at once.
- Layer: the current rounded rect, in the current glyph colour. The focus ring follows the corner.
- The response's `clicked()` means "toggle"; the caller owns the state. Tooltip: `description`.
  Space or Enter toggles.

#### Button group

`button_group(fill, spacing, |g| { g.item(weight, |ui| button(…)); … })`. A row of buttons
`spacing` apart (default 8), centred vertically, that react to each other.

- Each item has a factor that goes to 1.15 while it is pressed and back to 1 on release, on
  `FAST_SPATIAL`. On desktop "pressed" is the primary mouse button held down on the item
  (`response.is_pointer_button_down_on()`), or Space or Enter held on it while focused.
- `fill: true`: the group spans its width and item `i` gets `weight_i · factor_i` as its share of
  the width left after the gaps, so the pressed item widens and its neighbours narrow.
- `fill: false`: each item is `round(natural_width · factor)` wide, never wider than the row; the
  row grows and the items after it move.
- The button inside fills its item's width.

### Lists

Ports `Lists.kt`. Every list sits in a group: cells 2 apart, the group's outer corners 20 and its
inner corners 4. The 2 pt gap is the only separator; there are no dividers.

| Rust | Ports | Spec |
|---|---|---|
| `group_cell(index: usize, count: usize, opts: CellOpts, add: impl FnOnce(&mut Ui))` | `Modifier.groupCell` | One cell: 16 in from each side (`CellOpts.margin`), 2 below the cell above (0 for the first), filled with the cell colour with `group_corners(index, count)` |
| `group_cell_color() -> Color32`, `with_group_cell_color(color, add)` | `groupCellColor`, `LocalGroupCellColor` | `surfaceContainer`. A `dialog` sets `surfaceContainerHighest` for the groups inside it (Android's sheet sets `surfaceContainerHigh` on `surfaceContainerLow`; see Open questions) |
| `list_group(count: usize, cell: impl FnMut(&mut Ui, usize))` | `ListGroup` | `count` cells top to bottom, full width. Two groups in a row are 12 apart |
| `group_items(items: &[T], row_height: f32, cell: impl FnMut(&mut Ui, usize, &T))` | `groupItems` | The same for a long list inside a vertical `ScrollArea`. Rows have one height (64 for song rows, 72 for collection rows, because their text is one line each), so row `i` starts at `i · (row_height + 2)`; only the rows that cross the viewport are laid out |
| `liftable_cell(index, count, lifted: bool, add)` | `Modifier.liftableCell` | A cell that can be picked up. At rest it is `group_cell`. While `lifted`: all four corners 20 and `Elevation::Level3` under it, drawn above its neighbours and not clipped by the group. Top and bottom radii move on `FAST_SPATIAL` |
| `song_row(title: &str, subtitle: &str, lead: RowLead, opts: SongRowOpts, trailing: impl FnOnce(&mut Ui))` | `SongRow`, `RowLead` | See [Song row](#song-row) |
| `row_more_button(title: &str)` | `RowMoreButton` | A standard `icon_button` with `more_vert`. Tooltip "More options for %1$s" (`more_options_for_cd`) with the title. Its menu opens under it, end-aligned |
| `row_drag_handle(title: &str)` | `RowDragHandle` | A 48 × 48 box with `drag_handle` at 24 in `onSurfaceVariant`. `Sense::drag()`; cursor grab, grabbing while held. Tooltip "Drag %1$s to reorder" (`drag_to_reorder_cd`). Layer: a 40 circle |
| `row_add_toggle(title: &str, added: bool)` | `RowAddToggle` | A `toggle_button`: `add` while not added, `check` and checked once added. Tooltip "Add %1$s" (`add_songs_add_cd`) or "Remove %1$s" (`add_songs_remove_cd`) |
| `row_count(text: &str)` | `RowCount` | A figure at the end of a row ("187 plays"): `figures` (`labelMedium`, tabular) in `onSurfaceVariant`, one line, 12 after it |
| `row_smart_pick_mark()` | `RowSmartPickMark` | `sensors` at 20 in `primary`, before the drag handle of a queue row smart shuffle added. Tooltip "Added by smart shuffle" (`queue_smart_pick_cd`) |
| `row_remove_button(title: &str)` | replaces `SwipeToRemove` | Desktop only. A standard `icon_button` with `close`, drawn before the drag handle while the row is hovered or focused (its space is kept while hidden, so nothing moves). Tooltip "Remove" (`queue_remove`) |
| `collection_row(title: &str, subtitle: &str, opts: CollectionRowOpts, lead: impl FnOnce(&mut Ui), trailing: Option<impl FnOnce(&mut Ui)>)` | `CollectionRow` | See [Collection row](#collection-row) |

Not ported: `SwipeToQueueCell` and `SongRow(onSwipeToQueue)` (swipe towards the end to queue), whose
replacement is "Add to queue" (`menu_add_to_queue`) in the row's menu; `SwipeToRemove` (swipe either
way to remove from the queue), whose replacements are `row_remove_button`, Delete or ⌫ on the
focused row, and "Remove" (`queue_remove`) in the row's menu.

#### Song row

`enum RowLead { Cover(Option<TextureId>), Number(u32), RankedCover(u32, Option<TextureId>),
RankedArtist(u32, Option<TextureId>), None }`.
`SongRowOpts { current: bool, playing: bool, lifted: bool, clickable: bool, has_menu: bool }`.

```
| 12 | lead | 12 | title            | 12 | trailing | 4 |      64 minimum, 8 above and below
               | subtitle         |
```

- Lead `Cover`: `cover(art, 48)` (radius 8). `Number`: a box 28 wide with the number centred in
  `rowNumber` (`labelLarge`, tabular), `onSurfaceVariant`. `RankedCover`: the rank in a box 18 wide,
  centred, in `rowRank` (`labelLarge`, weight 600, tabular), `onSurfaceVariant`, then 12, then the
  cover. `RankedArtist`: the rank, 12, `artist_cover(art, 48)`. `None`: the text starts at 12.
- Title: `rowTitle` (`bodyLarge`, weight 500, line 22), `onSurface`, one line, ellipsis. Subtitle:
  `bodyMedium`, `onSurfaceVariant`, one line, ellipsis; an empty subtitle is left out and the title
  is centred alone.
- The text column takes the width between lead and trailing. The trailing slot holds a
  `row_more_button`, `row_drag_handle`, `row_add_toggle`, `row_count`, or several of them in a row.
- `current`: the row fills with `secondaryContainer`; the title is `rowTitleCurrent` (weight 700);
  title and subtitle are `onSecondaryContainer` (Android keeps the title `onSurface`; on the fixed
  scheme that is 3.7:1 in light and 3.1:1 in dark, so desktop follows the iOS port). A `Cover` or
  `RankedCover` lead gets `secondaryContainer` at 80% over the cover, in the cover's shape, with
  `now_playing_wave(playing)` centred on it; a `Number` lead shows the wave in place of the number.
  The wave is drawn in `onSecondaryContainer` here: `primary` on that fill is 2.1:1 in light and
  2.0:1 in dark. `RankedArtist` shows no
  wave.
- `lifted` (the row being dragged): fill `surfaceContainerHighest`, the dragged state layer (16%
  `onSurface`), corners 20; use it with `liftable_cell`, which carries the shadow.
- The fill (none, `secondaryContainer`, `surfaceContainerHighest`) cross-fades on
  `DEFAULT_EFFECTS`. The row's own corner goes from 0 to 20 on `FAST_SPATIAL` when lifted.
- Layer: the whole cell, with the cell's corners, in `onSurface` (`onSecondaryContainer` when
  current). Focus ring: inside the cell.
- Click plays the song (the caller's action). With `has_menu`, a right click, the context-menu key
  or ⇧F10 reports `secondary_clicked()` and the caller opens the same menu as the overflow button at
  the pointer (at the row's start edge, under the row, from the keyboard). The trailing controls are
  added after the row's own response, so they take their own clicks.
- A row with `clickable: false` and no menu has no states and is not a focus stop.

#### Collection row

`CollectionRowOpts { selected: bool, clickable: bool, has_menu: bool }`. A 72 minimum row with the
song row's padding and gaps: 12, a 56 × 56 lead box with the lead centred (a `cover`, `mosaic`,
`artist_cover` or `favourites_art` at 56), 12, title over subtitle, the trailing slot or 8 of space,
4.

- Title `rowTitle`, `onSurface`; subtitle `bodyMedium`, `onSurfaceVariant`; one line each.
- `selected` (the row open beside the Library's list): fill `secondaryContainer`, title and
  subtitle `onSecondaryContainer` (Android: title `onSurface`, subtitle `onSecondaryContainer`). The
  fill is not animated.
- `clickable: false` leaves the row inert, for a list whose only action is a button in `trailing`
  (the equaliser's albums).
- Layer, focus ring, right click: as the song row.

### Navigation components

Ports `Navigation.kt` and `ExpressiveRail.kt`.

| Rust | Ports | Spec |
|---|---|---|
| `navigation_rail(items: &[NavItem], foot_items: usize, selected: usize, foot: impl FnOnce(&mut Ui)) -> Option<usize>` | `ExpressiveRail.kt` · `ExpressiveNavigationRail`, `RailItem` | 96 wide on `surface`. `NavItem { label: &str, symbol: Symbol }`. The last `foot_items` items sit at the rail's foot, 8 above the `foot` slot; the rest stack under the mark. Indexes follow `items` in both groups. Returns the item clicked. Its layout, states and keys are in [The rail](#the-rail); `foot` is the slot 16 above the window's bottom edge for the analysis indicator. Android's numbers, for reference: mark 32 in `primary` 20 under the status bar; 34 to the first pill; pill 56 × 32, `secondaryContainer` when selected (colour on `FAST_EFFECTS`), glyph 24, filled and `onSecondaryContainer` when selected, else `onSurfaceVariant`; 4; label `labelMedium` (weight 700 when selected, else 500), `onSurface` when selected on Android; 12 between items; each item 96 wide |
| not ported | `Navigation.kt` · `ExpressiveNavigationBar` | The bottom navigation bar. The window is never narrower than 960, so the rail is always used |
| `scrolled_fraction(offset: f32) -> f32` | `LazyListState.scrolledFraction` | `clamp(offset / 48, 0, 1)`, where `offset` is how far the page has scrolled from its top. Android measures 120 physical pixels, which is 48 dp on the tablet the layouts were drawn for |
| `root_app_bar(title: &str, scrolled: f32, actions: impl FnOnce(&mut Ui))` | `RootAppBar` | See [Root top bar](#root-top-bar) |
| `detail_app_bar(title: &str, surface: AppBarSurface, back: bool, actions: impl FnOnce(&mut Ui)) -> BarResponse` | `DetailAppBar`, `AppBarSurface`, `OverArtScrim` | See [Detail top bar](#detail-top-bar) |
| `search_field(query: &mut String, placeholder: &str, lead: SearchLead) -> SearchResponse` | `SearchField` | See [Search field](#search-field) |
| `filter_chip(label: &str, selected: bool, opts: ChipOpts)` | `ExpressiveFilterChip` | See [Filter chip](#filter-chip) |
| `chip_row(add: impl FnOnce(&mut Ui))` | `ChipRow` | Chips in a row 8 apart, 16 at each side, 48 tall (the chips' layout box). It does not scroll |
| `connected_button_group(options: &[&str], selected: usize, opts: SegOpts) -> Option<usize>` | `ConnectedButtonGroup` | See [Connected button group](#connected-button-group) |
| `section_header(title: &str, overline: Option<&str>, trailing: Option<impl FnOnce(&mut Ui)>)` | `SectionHeader` | 16 at the sides, 28 above, 12 below. The title in `titleLargeEmphasized`, `onSurface`. An overline above it in `bodyMedium`, `onSurfaceVariant`, with 2 between. A trailing control sits 8 after the text, its bottom on the title's bottom. Not interactive |
| `list_label(text: &str)` | `ListLabel` | A small heading directly above a group ("Up next, 9 songs"): `button` (`labelLarge`, weight 600) in `onSurfaceVariant`; 32 at the sides, 20 above, 8 below |

#### Root top bar

A tab root's bar: one row, the title at the start and the actions at the end, settings last.

```
f           = spring(DEFAULT_EFFECTS) towards `scrolled`        0 at the top, 1 once scrolled
row height  = 72 + (64 - 72) · f
font size   = 36 + (22 - 36) · f
line height = 44 + (28 - 44) · f
tracking    = -0.4 · (1 - f)
font        = gsf-w700-r100-o36-x100 at every f (Android keeps the 36 pt optical size as it shrinks)
container   = surfaceContainer when scrolled > 0.5, otherwise clear; its alpha moves on DEFAULT_EFFECTS
```

- At `f = 0` the title is `rootTitle` (`displaySmallEmphasized`, tracking -0.4); at `f = 1` it has
  `titleLargeEmphasized`'s size and line. `onSurface`, one line, ellipsis.
- `f` follows `scrolled` through the spring; it is not `scrolled` itself.
- Padding: 24 before the title (Android's 16 plus the wide `titleInset` of 8), 8 after the actions.
  Actions are `icon_button`s in their 48 boxes, so the last glyph's visual ends 12 from the content
  area's edge. Home's mark (`titleLeading`) is not drawn: the rail carries the mark.
- The bar starts at y 28, under the title strip, and spans the content area. Its container colour
  also fills the title strip above it, from x 96 to the window's end edge, as Android runs it under
  the status bar. The rail's part of the strip stays `surface`.
- The title is not interactive. The bar's empty space drags the window and zooms it on a double
  click, as the title strip does.

#### Detail top bar

64 tall, starting at y 28, spanning the content area or its pane.

```
| 12 | back 48 | 4 | title … | 4 | actions (48 each) | 12 |
```

- Side padding 12 (Android's 4 plus the wide `contentInset` of 8). Back: a standard `icon_button`
  with `arrow_back`, tooltip "Back" (`back`) with ⌘[. `back: false` leaves the button out (the
  detail pane beside the Library's list); the title then starts 16 from the bar's edge.
- Title: `barTitle` (`titleLarge`, weight 500), `onSurface`, one line, ellipsis, 4 at each side.
- `BarResponse { back: bool }`. Actions are whatever the slot adds.
- `AppBarSurface::Plain`: clear. `Scrolled`: `surfaceContainer`, which also fills the title strip
  above the bar's own width. `OverArt`: clear, the title not drawn, and each of the back button and
  the actions row on a scrim: `surface` at 62%, fully round, the size of what it holds (48 × 48
  behind the back button; 48 tall and as wide as the actions behind them), with `onSurface` glyphs.
  The container's alpha moves on `DEFAULT_EFFECTS` between surfaces.
- Empty space drags the window.

#### Search field

`enum SearchLead { Glyph, Back }`. `SearchResponse { response: Response, changed: bool, submitted:
bool, back: bool, cleared: bool }`.

- A pill 56 tall on `surfaceContainerHigh`, as wide as it is given (Search caps it at 720).
- `Glyph`: 16, `search` at 24 in `onSurface`, 12, the text. `Back` (Android's docked search view):
  4, a standard `icon_button` with `arrow_back` tinted `onSurface` ("Back", `back`), 4, the text.
- Text: `bodyLarge`, `onSurface`, one line, scrolling sideways inside its box when longer.
  Placeholder, shown whenever the text is empty, focused or not: `bodyLarge` in `onSurfaceVariant`,
  "Search your music" (`search_placeholder`), one line.
- End: with text, a standard `icon_button` with `close` tinted `onSurfaceVariant`, tooltip "Clear
  search" (`search_clear_cd`), which empties the text and keeps focus; without text, 12 of space.
  Then 4.
- Caret: 2 pt wide, `primary`, 500 ms on and 500 ms off. Selection: `primary` at 40% behind the
  text. I-beam cursor over the text box; a click anywhere on the pill outside the buttons focuses
  the text.
- Keys: Enter sets `submitted`; Esc clears the text if there is any, else gives up focus; ⌘F from
  anywhere focuses it and selects all. Text editing keys are egui's. A right click opens the
  [text menu](#desktop-only-components).
- Layer: the pill, `onSurface`, on hover only. Focus: the focus ring round the pill whenever the
  field has focus, however it got it; no 10% layer under text.
- egui: `TextEdit::singleline(query).frame(false).hint_text(…)` with the kit's font, inside a
  hand-painted pill; set `visuals.selection.bg_fill` and `visuals.text_cursor` for the scope.

#### Filter chip

`ChipOpts { selected_container: Option<Color32>, selected_content: Option<Color32>, enabled: bool,
trailing: Option<Symbol> }`. A filter that can be switched off again.

- 32 tall, corners 8, in a layout box 48 tall. Label `labelLarge`, one line.
- Off: no container, a 1 pt `outlineVariant` border inside the shape, label `onSurfaceVariant`, 16
  at each side.
- On: container `secondaryContainer` (or `selected_container`), no border, `check` at 18 then the
  label, both `onSecondaryContainer` (or `selected_content`): 8, tick, 8, label, 16.
- `trailing` adds an 18 glyph 8 after the label with 8 after it (the equaliser's saved presets).
- Selecting does not animate, as on Android; the chip's width changes with the tick at once. The
  equaliser cross-fades the two colours it passes in on `DEFAULT_EFFECTS` when it is switched on or
  off.
- Layer: the 32 tall rounded rect, in the label's colour. Disabled: off, label `onSurface` 38% and
  border `onSurface` 12%; on, the container rule.

#### Connected button group

`SegOpts { unselected: Option<Color32>, label_width: u8 (default 100), selected_weight: f32
(default 1.15), max_width: Option<f32> }`. A one-of-N switch that always has one selected: Home's
filter, Recap's period, Settings' theme, Now Playing's panel switch.

- A row as wide as it is given, 16 at each side and 4 above and below; segments 40 tall and 2 apart.
- Segment `i` takes `weight_i` of the width left after the gaps: `selected_weight` when selected,
  1 otherwise, moving on `FAST_SPATIAL`.
- Corners, per segment, moving on `FAST_SPATIAL`: `nw` and `sw` are 20 when the segment is selected
  or first, else 8; `ne` and `se` are 20 when it is selected or last, else 8. So the group's ends
  are round, inner corners are 8, and the selected segment is fully round wherever it is.
- Selected: container `primary`, content `onPrimary`, `check` at 18 then 6 then the label in
  `button` (`labelLarge`, weight 600). Others: container `unselected` (default
  `surfaceContainerHigh`; pass `surfaceContainerHighest` on a group cell), content
  `onSurfaceVariant`, label `labelLarge` (weight 500). Container and content move on
  `FAST_EFFECTS`. The tick appears at once. Content is centred; the label is one line with an
  ellipsis, set at width `label_width` (Recap's four periods pass 86 with `selected_weight` 1.3).
- Layer: the segment's current rounded rect, in its content colour. Focus ring round the focused
  segment, drawn above its neighbours.
- One Tab stop. Left and right move the selection and the focus together; clicking a segment
  selects it. Returns the newly selected index.
- Home caps the group at 512 including its margins (`max_width`).

### Tiles

Ports `Tiles.kt`.

| Rust | Ports | Spec |
|---|---|---|
| `tile(title: &str, subtitle: Option<&str>, opts: TileOpts, art: impl FnOnce(&mut Ui, f32))` | `Tile` | See [Tile](#tile) |
| `shelf(id: Id, ground: Color32, add: impl FnOnce(&mut Ui))` | `Shelf`, `Modifier.bleed` | See [Shelf](#shelf) |
| `tile_grid(items: &[T], columns: usize, tile: impl FnMut(&mut Ui, &T))` | `TileGrid` | `columns` equal cells per row, 12 between columns, 16 at each side; 16 between rows when `columns` ≥ 3 and 20 with two. A short last row leaves its cells empty. Not virtualised |
| `favourites_pill(count: &str, unit: &str, description: &str, height: f32)` | `FavouritesPill` | 64 wide, `height` tall (default 200; Home passes the carousel's height plus 48), corners 32, `tertiaryContainer`. `favorite`, filled, at 28, 18 from the top. At the bottom, 16 up: the count in `favouritesCount` (`titleLargeEmphasized`, line 24) over the unit in `labelSmall`, centred. All `onTertiaryContainer`. Layer: the pill, `onTertiaryContainer`. Tooltip: `description` |
| `hero_carousel(id: Id, count: usize, opts: HeroOpts, leading: Option<impl FnOnce(&mut Ui)>, item: impl FnMut(usize) -> HeroArt, caption: impl FnOnce(&mut Ui, usize)) -> Option<usize>` | `HeroCarousel` | See [Hero carousel](#hero-carousel) |
| `hero_caption(title: &str, subtitle: &str)` | `HeroCaption` | The title in `captionTitle` (`titleMedium`, weight 600, line 22), `onSurface`, over the subtitle in `bodySmall`, `onSurfaceVariant`; one line each, ellipsis |
| `instant_mix_pill(title: &str, art: Option<TextureId>, now: bool, fill_width: bool)` | `InstantMixPill` | A pill 56 tall: 8, `cover(art, 40, Circle)` with an 8 pt dot of the pill's own colour at its centre (a disc), 10, the title in `button` (`labelLarge`, weight 600) on one line, 20. Container `surfaceContainerHigh`, title `onSurface`; `now` (the seed of the radio that is playing): `secondaryContainer`, title `onSecondaryContainer` (Android: `onSurface`). It hugs its content, or fills its cell with `fill_width`, where the title takes an ellipsis. Layer: the pill, in the title's colour. Click starts the mix; right click opens the track menu |
| `instant_mixes(items: &[T], rows: usize, pill: impl FnMut(&mut Ui, &T))` | `InstantMixes` | `per_row = ceil(len / rows)`; the items in chunks of `per_row`, one chunk per row; rows 8 apart, pills 8 apart, 16 at each side; all rows scroll sideways together as a `shelf` does. Desktop's Home lays the pills in three equal columns instead |
| `recap_card(title: &str, body: &str, art: impl FnOnce(&mut Ui, f32))` | `RecapCard` | Full width less 16 at each side, 16 above. Corners 28, `primaryContainer`. Padding 24 start, 20 end, 20 above and below. The title in `recapCardTitle` (`headlineSmallEmphasized`, line 28, tracking -0.2), 6, the body in `bodyMedium`, both `onPrimaryContainer`, wrapping; 16; the art at 72 (a `mosaic`), centred vertically. Layer: the card, `onPrimaryContainer` |
| `spotlight(overline: &str, title: &str, art: Option<TextureId>, content: impl FnOnce(&mut Ui)) -> Response` | `Spotlight` | A block on `surfaceContainer` with corners 28, 16 from each side and 28 from what is above, 16 padding above and below. Head: 16, `artist_cover(art, 56)`, 12, the overline in `labelMedium` `onSurfaceVariant` over the title in `titleLargeEmphasized` (one line, ellipsis), `arrow_forward` at 24 in `onSurfaceVariant` centred in a 48 box, 8; 16 under the head. Then `content` (a `shelf` with `ground: surface_container`). The response is the head's: the whole head is one target, the arrow is decoration and has no tooltip. Layer: the head's rect, corners 28 on top and 0 below, `onSurface` |
| `browse_tile(title: &str, subtitle: Option<&str>, seed: Option<Color32>, art: impl FnOnce(&mut Ui, f32))` | `BrowseTile` | Drawn inside `from_art(seed)`. As wide as its cell; 72 tall, or 88 with a subtitle; corners 20; `secondaryContainer`. Padding 16 start, 8 end (12 with a subtitle). Without a subtitle: the title in `browseTitle` (`titleMedium`, weight 600, line 20, tracking 0), up to two lines, ellipsis. With one (Search's folder tile): the title through `narrowing_text` in `browseTitleLarge` (`titleMediumEmphasized` at 18/24, weight 700), one line, then 2, then the subtitle in `labelMedium`, `onSurfaceVariant`, one line. Titles are `onSecondaryContainer`. Then 8 and the art at 56 (64 with a subtitle), centred vertically. Layer: the tile, `onSecondaryContainer` |
| `stat_tile(value: &str, label: &str, accent: bool)` | `StatTile` | Corners 20, padding 16. The value in `statValue` (`headlineMediumEmphasized`, tracking -0.3), one line, over the label in `bodySmall`. On `surfaceContainer` with `onSurface` and `onSurfaceVariant`; `accent`: `primaryContainer`, both `onPrimaryContainer`. Not interactive. No Android screen calls it |

#### Tile

`TileOpts { width: Option<f32> (default Some(148)), artist: bool, now: bool, playing: bool,
title_lines: usize (default 1), has_menu: bool }`.

- A column `width` wide (`None` fills the cell): the art drawn at the column's width (the closure
  gets the width; pass a `cover`, `mosaic`, `favourites_art` or `artist_cover` with `size: None`),
  8, the title, the subtitle.
- Title: `tileTitle` (`titleSmall`, tracking 0), `onSurface`, `title_lines` lines, ellipsis.
  Subtitle: `bodySmall`, `onSurfaceVariant`, one line, ellipsis.
- `artist`: the column's content is centred and the title is centre-aligned.
- `now`: `now_playing_wave(playing)` and 6 before the title, and the title in `primary`.
- Android draws no indication on a tile. Desktop: the layer covers the art only, in the art's shape
  (the cookie mesh for an artist), in `onSurface`; the focus ring goes round the art.
- Click opens; with `has_menu`, right click opens the menu Android opens on a long press.

#### Shelf

One row of tiles that runs off the end edge.

- A horizontal scroller. Its viewport runs from 8 inside the content area's start edge to the
  content area's end edge (Android: the page's 8 of extra margin at the start, and
  `Modifier.bleed(end = 8.dp)` through the end margin). Its content has 16 at each end and 12
  between tiles, so the first tile starts on the 24 page margin and the last can scroll to 16 from
  the window's edge.
- Scrolling: a horizontal wheel or trackpad gesture over it; shift + wheel; dragging its content
  (after 4 pt, so a click still opens a tile); and the [scroll buttons](#desktop-only-components). A
  vertical wheel without shift scrolls the page, not the shelf. No scrollbar.
- Edge fade: while content is hidden beyond an edge, the 24 pt of the viewport next to that edge
  fade to `ground` (the colour behind the shelf: `surface`, or `surface_container` inside a
  `spotlight`). Paint a gradient mesh over the content, `ground` at the edge to `ground` at alpha 0
  24 in; its strength is `min(1, hidden / 24)`, so it grows in as scrolling starts.
- Keyboard: left and right move focus between tiles and the shelf scrolls to keep the focused tile
  fully inside, 24 from the nearer edge.
- egui: `ScrollArea::horizontal()` with its bar hidden and drag enabled as a scroll source; keep the
  offset by `id`.

#### Hero carousel

Home's carousel: Material's multi-browse carousel. Items are all `height` tall and change width as
they pass through large, medium and small slots; they are 8 apart with corners 28.
`HeroOpts { height: f32, preferred_item_width: f32 }`; `enum HeroArt { Cover(Option<TextureId>),
Mosaic([TextureId; 4]) }`. Returns the index of a clicked item.

```
| 24 | leading (the Favourites pill, 64) | 8 | carousel, W wide, to the content area's end edge |
                                              | caption, preferred_item_width wide            |
```

Android's 16 start padding plus the page's 8 gives the 24; the row bleeds through the end margin, so
`W = content area width - 96` when the pill leads. `height` and `preferred_item_width` are 200 and
260 in a window under 840 tall, 280 and 360 otherwise. The caption sits under the carousel, 10 down
and 4 in from each side of a box `preferred_item_width` wide.

**Sizes.** `hero_arrangement(W, P, count) -> (L, n_l, M, n_m, S, n_s)` follows Material
(`multiBrowseKeylineList` and `Arrangement.findLowestCostArrangement`, with `HeroCarousel`'s 8 of
spacing and a small item of 40 to 56):

```
target_l = min(P, W);  target_s = clamp(target_l / 3, 40, 56);  target_m = (target_l + target_s) / 2
small_counts  = [1]            ([0] if W < 80)
medium_counts = [1, 0]
min_large = max(1, floor((W - target_s · max(small_counts)) / target_l))
max_large = ceil(W / target_l)
large_counts = max_large, max_large - 1, …, min_large

priority = 1;  best = none
for n_l in large_counts, for n_m in medium_counts, for n_s in small_counts:
    a = fit(priority, n_l, n_m, n_s)
    if best is none or cost(a) < cost(best): best = a;  if cost(best) == 0: stop
    priority += 1

fit(priority, n_l, n_m, n_s):
    space = W - (n_l + n_m + n_s - 1) · 8
    s = target_s
    delta = space - (target_l · n_l + target_m · n_m + s · n_s)
    if n_s > 0 and delta > 0: s += min(delta / n_s, 56 - s)
    if n_s > 0 and delta < 0: s += max(delta / n_s, 40 - s)
    if n_s == 0: s = 0
    l = (space - (n_s + n_m / 2) · s) / (n_l + n_m / 2)
    m = (l + s) / 2
    if n_m > 0 and l != target_l:                       let the medium item flex by 10%
        adjust = (target_l - l) · n_l
        give   = min(|adjust|, m · 0.1 · n_m)
        if adjust > 0: m -= give / n_m;  l += give / n_l
        else:          m += give / n_m;  l -= give / n_l
    return (priority, l, n_l, m, n_m, s, n_s)

cost(a) = infinity if the sizes are out of order (need l > m > s when all three are present,
          l > s when there is no medium), else |target_l - a.l| · a.priority
```

If the best arrangement has more slots than there are items (`n_l + n_m + n_s > count`), take one
slot away per surplus item (the small one first; a medium one only while more than one remains) and
search again with those small and medium counts fixed.

| Window | W | height, P | Large | Medium | Small |
|---|--:|---|---|---|---|
| 960 × 640 | 768 | 200, 260 | 2 × 260 | 168 | 56 |
| 1280 × 800 | 1088 | 200, 260 | 4 × 254 | none | 40 |
| 1600 × 1000 | 1408 | 280, 360 | 3 × 362.06 | 233.83 | 56 |

The same function gives the tablet frames' values in `design/build/expressive/tablet.py`
(`HERO_ARRANGEMENTS`): 960 with 260 is 3 × 252.8, 129.6, 40; 1248 with 360 is 3 × 336.46, 166.63, 40 (the script rounds these to 336.5 and 166.5);
528 with 360 is 1 × 318.4, 153.6, 40. Keep those as a unit test.

**Positions.** The carousel has a scroll offset `s` from 0 to
`s_max = max(0, count · L + (count - 1) · 8 - W)`, and `pitch = L + 8`. A keyline is
`(size, m, u)`: a slot's width, the x of its centre on screen, and the x its centre would have if
every slot were large. A keyline list is laid out from its slots in order, with an anchor slot of
size 10 before the first and after the last:

```
layout(slots, first_large_left):
    m: slots are placed left to right, 8 apart, so that the first large slot's left edge is at
       first_large_left; m is each slot's centre
    u: u = m for the first large slot; each slot to its right is `pitch` further, each to its left
       `pitch` less
```

| List | Slots | `first_large_left` |
|---|---|---|
| `K0` (start) | anchor, large × n_l, medium × n_m, small × n_s, anchor | 0 |
| `K1` | anchor, small, large × n_l, medium, anchor | S + 8 |
| `K2` (end) | anchor, small, medium, large × n_l, anchor | S + 8 + M + 8 |

With no medium slot there is no `K2`; with no small slot either, only `K0`. The lists are blended
over the last stretch of the scroll, so the carousel ends with its large items against the end edge:

```
shift_1 = S + 8;  shift_2 = M + 8 (0 without a medium);  shift = shift_1 + shift_2
start = max(0, s_max - shift)
if s ≤ start or shift == 0:  K = K0
else:
    t  = (s - start) / (s_max - start);  p1 = shift_1 / shift
    K  = if t ≤ p1 { lerp(K0, K1, t / p1) } else { lerp(K1, K2, (t - p1) / (1 - p1)) }
```

`lerp` blends two lists slot by slot, by index: `size`, `m` and `u` each. Then for item `i`:

```
u_i = i · pitch + L / 2 - s
before = the last keyline of K with u ≤ u_i (or the first);  after = the first with u ≥ u_i (or the last)
t = 1 if before is after, else (u_i - before.u) / (after.u - before.u)
width  = before.size + (after.size - before.size) · t
centre = before.m    + (after.m    - before.m)    · t
mask   = Rect centred on (centre, height / 2), width × height, corner radius min(28, width / 2)
```

Skip an item whose mask ends before 0 or starts after `W`. An item past the last keyline on either
side is not drawn. An item leaving at the start shrinks against the start edge (large towards the
10 pt anchor at x -13) while the next slides in 8 behind it.

**The picture.** Each item's picture is a square of side `max(L, height)` centred on the mask's
centre, and the mask shows the part it covers (`Modifier.coverSlot` and `maskClip`). Draw the mask
as one `RectShape` filled with the texture, with UV
`((mask.min - picture.min) / side, (mask.max - picture.min) / side)`, over a
`surfaceContainerHighest` ground with the no-art glyph. A `Mosaic` is four such rects, one per
quarter of the picture square, each the intersection of the mask with its quarter, with the mask's
radius only on the corners that are the mask's own.

**Caption.** `current = clamp(round(s / pitch), 0, count - 1)`: the start-most large item. The
caption shows `caption(ui, current)`; when `current` changes the old caption fades out and the new
one in on `DEFAULT_EFFECTS`. The other large items have no caption, as on Android; on desktop each
item's tooltip is its name.

**Scrolling on desktop.**

- Rest positions are `min(k · pitch, s_max)` for whole `k` (Material snaps one item at a time).
- A horizontal wheel or trackpad gesture over the carousel, or shift + wheel, moves `s` by the
  delta. 150 ms after the last such event `s` settles to the nearest rest position on
  `DEFAULT_SPATIAL`.
- Dragging the items moves `s` with the pointer once it has moved 4 pt; on release `s` settles to
  the nearest rest position, or the next one in the drag's direction when released faster than
  400 pt/s. A press released without dragging is a click on the item under it.
- The [scroll buttons](#desktop-only-components) move one rest position per click.
- Keyboard: one Tab stop per carousel; left and right move focus between items, and focusing item
  `i` sends `s` to `min(i · pitch, s_max)`. Enter opens the focused item.
- Layer: the item's mask, `onSurface`. Focus ring: inside the mask. Android draws no indication.

### Surfaces

Ports `Surfaces.kt`, with `SheetSubtitle` from `ExpressiveSheets.kt`, `SetIconRow` and its text
helpers from `ExpressiveSettings.kt`, and `LargeTitlePage` and `LargeTitle` from
`ExpressiveLicences.kt`.

#### Sheets become dialogs and menus

`ExpressiveSheet` (Material's modal bottom sheet on `surfaceContainerLow`, top corners 28) and
`SheetHandle` (32 × 4 in `outline`) are not ported. A sheet that only lists actions is a `menu`; a
sheet with content or controls is a `dialog` ([What Android's sheets become](#what-androids-sheets-become)).
The sheet's parts are kept as dialog content:

| Rust | Ports | Spec |
|---|---|---|
| `sheet_header(title: &str, subtitle: &str, art: impl FnOnce(&mut Ui, f32))` | `SheetHeader` | A dialog's head about one song: the art at 56, 16, the title in `sheetHeaderTitle` (`bodyLarge`, weight 600, line 22) over the subtitle in `bodyMedium` `onSurfaceVariant`, one line each. 24 at the sides, 12 below. Android's 4 above becomes the dialog's 24 |
| `sheet_title(text: &str)` | `SheetTitle` | `headlineSmallEmphasized`, `onSurface`; 24 at the sides, 12 below. It is the dialog's own title style |
| `sheet_subtitle(text: &str, max_lines: usize)` | `ExpressiveSheets.kt` · `SheetSubtitle` | The line under a title, pulled 10 up towards it: `bodyMedium`, `onSurfaceVariant`, `max_lines` (default 1), ellipsis; 24 at the sides, 16 below |
| `sheet_divider()` | `SheetDivider` | 1 pt `outlineVariant`, 24 from each side, 8 above and below |
| `sheet_row(symbol: Symbol, label: &str, opts: SheetRowOpts)` | `SheetRow` | 56 minimum, 24 at the sides: the glyph at 24 in `onSurfaceVariant` (`filled` in opts), 16, the label in `bodyLarge`, `onSurface`, filling the rest. `selected` (the current choice in a picker): glyph and label `primary`, the label at weight 600 (the `playLabel` instance). Layer: the full row, edge to edge of the dialog, square, in the label's colour. Focus ring inside |

#### Dialog

`dialog(id: Id, opts: DialogOpts, head: DialogHead, content: impl FnOnce(&mut Ui), buttons:
impl FnOnce(&mut Ui)) -> DialogResponse`. Ports `ExpressiveDialog` (Material's `AlertDialog`).
`DialogOpts { width: f32 (400 for an alert or short form, 560 otherwise, 720 for the equaliser),
body: Option<&str> }`; `enum DialogHead { Title(&str), Song { … }, None }`;
`DialogResponse { dismissed: bool, confirmed: bool }`.

```
┌──────────────────────────────────────────┐  surfaceContainerHigh, corners 28, Elevation::Level3
│ 24                                       │
│ head: title (headlineSmallEmphasized)    │  24 at the sides
│ 16                                       │
│ body (bodyMedium, onSurfaceVariant)      │  24 at the sides; 16 under it when content follows
│ content                                  │  full width; scrolls when the dialog is at its limit
│ 24                                       │
│                    [ Cancel ] [ Create ] │  text buttons, 8 apart, end-aligned, 24 from the edges
│ 24                                       │
└──────────────────────────────────────────┘
```

- Centred in the window over the [scrim](#desktop-only-components). Width `opts.width`, never more
  than the window less 48 at each side. Height hugs its content up to the window's height less 96;
  beyond that the content region scrolls with the overlay scrollbar while head and buttons stay.
- `content` gets the dialog's full width. `sheet_row`, `sheet_header` and `sheet_divider` carry
  their own 24; a `list_group` its 16; wrap a form (a text field, a paragraph) in
  `dialog_body(add)`, which adds 24 at each side.
- Buttons are `button`s with `variant: Text`; dismiss first, confirm last; a destructive confirm
  passes `content_color: error`. A dialog with no buttons (a pick-and-close list) ends 24 under its
  last row.
- Esc and a click on the scrim set `dismissed`. Enter sets `confirmed` unless a multi-line field has
  focus. Tab cycles inside the dialog. Initial focus: the first text field, else the confirm button.
- It sets `with_group_cell_color(surface_container_highest)` for its content. Opened over Now
  Playing, the queue or lyrics, it is drawn inside `from_art`.
- Android's dialog has no shadow and Material's own scrim; its 24 padding, 16 under the title and
  24 above the buttons are kept.
- egui: `egui::Modal::new(id).backdrop_color(scrim at 32%).frame(Frame { fill, corner_radius: 28,
  shadow, inner_margin: 0 })`, with the paddings laid out by hand. Motion is in [Motion](#motion).

#### Dialog text field

`dialog_text_field(value: &mut String, label: &str, opts: FieldOpts) -> FieldResponse`. Ports both
`DialogTextField` overloads (Material's `OutlinedTextField`). `FieldOpts { error: Option<&str>,
select_all_on_open: bool, caret_at_end: bool }`; `FieldResponse { response, changed, submitted }`.

- 8 of space, then a box 56 tall, as wide as it is given, corners 4, no fill.
- Border, drawn inside the shape: 1 pt `outline` at rest; 2 pt `primary` while focused; `error`
  (same widths) while `error` is set.
- Text: `bodyLarge`, `onSurface`, one line, 16 from each side, centred vertically.
- Label, at rest (empty and not focused): `bodyLarge`, `onSurfaceVariant`, where the text would be.
  Floated (focused, or not empty): `bodySmall`, centred on the top border line, starting 16 from
  the side, with the border left out from 12 to 4 past the label's end; `primary` while focused,
  `onSurfaceVariant` otherwise, `error` while `error` is set. Position and size move on
  `DEFAULT_SPATIAL` and colour on `FAST_EFFECTS` (Material: a 150 ms tween).
- Error line: `bodySmall` in `error`, 4 under the box, 16 from the side.
- Caret 2 pt `primary` (`error` in an error state), 500 ms on and off. Selection `primary` at 40%.
  I-beam cursor. `caret_at_end` opens a prefilled field with the caret after the text (renaming a
  preset).
- Enter sets `submitted` (Android's keyboard "done"). Android's sentence capitalisation is a hint to
  the on-screen keyboard and has no desktop counterpart. A right click opens the [text menu](#desktop-only-components).
- The 2 pt `primary` border is the focus indication; there is no `secondary` ring and no state
  layer.

#### Menu

`menu(id: Id, anchor: MenuAnchor, add: impl FnOnce(&mut Menu)) -> MenuResponse`. Ports
`ExpressiveMenu` and `ExpressiveMenuItem` (Material's `DropdownMenu`).
`enum MenuAnchor { Under(Rect, Align), AtPointer(Pos2) }`. `Menu` has `item(MenuItem) -> bool`,
`divider()`. `MenuItem { symbol: Option<Symbol>, label: &str, danger: bool, checked: Option<bool>,
shortcut: Option<&str>, enabled: bool }`.

- Container `surfaceContainer`, corners 16, `Elevation::Level2`, 8 of padding on all four sides.
  Inner width from 180 to 280 (so 196 to 296 outside), hugging the widest item.
- Item: 40 tall (Android: 48), the inner width wide: 12, a 24 leading slot, 12, the label in
  `labelLarge` on one line, then at least 24 of space, then the shortcut in `labelMedium`
  `onSurfaceVariant` where the item has one, then a `check` at 24 in `primary` with 12 before it
  when `checked == Some(true)`, then 12.
- The leading slot holds the glyph in `onSurfaceVariant`. `symbol: None` keeps the slot empty, so a
  menu of choices ticks only the current one with `symbol: Some(Check)` (Library's sort,
  Transitions, Crossfade length). `checked: Some(true)` (an on/off item such as smart shuffle) fills
  the glyph and draws it in `primary`. `danger`: label and glyph in `error`.
- Divider: 1 pt `outlineVariant` across the inner width, 8 above and below.
- Layer: the item's rect with corners 4, in the label's colour: 8% under the pointer, 10% on the
  keyboard's item, no ring. A disabled item is at 38% and is skipped by the arrow keys.
- `Under(rect, align)`: 4 under the anchor's visual, its start edges aligned (`Align::Min`) or its
  end edges (`Align::Max`, for an overflow button at a row's end). If it does not fit below, it
  opens 4 above; it is then moved to stay 8 inside the window. `AtPointer` is the
  [context menu](#desktop-only-components).
- Taller than the window less 16: the items scroll inside it.
- Android's `offset` argument is not ported: the menu sits 4 under its anchor's visual, which is where
  the equaliser's chip menu ends up with its `DpOffset(0, -4)` from a 48 dp box.
- Up and down move the highlight (wrapping), Home and End jump, Enter or Space picks, a letter
  jumps to the next item starting with it, Esc or a click outside closes. Picking an item closes
  the menu. `MenuResponse { closed: bool }`.
- egui: `egui::Popup` with a custom `Frame`, or an `Area` on the menu layer; items are painted by
  the kit.

#### Snackbar

`snackbar(text: &str, action: Option<&str>) -> Option<Response>`. Ports `ExpressiveSnackbar` and
`StaticSnackbar` (Material's `Snackbar`).

- `inverseSurface`, corners 8, `Elevation::Level3`. 16 at each side. The text in `bodyMedium`,
  `inverseOnSurface`, up to two lines, ellipsis. 48 tall with one line (14 above and below the
  text), 68 with two.
- Width hugs the text between 288 and 560. Centred in the content area, its bottom 16 above the
  player bar (16 above the window's bottom edge when no song is queued), or 24 above the window's
  bottom edge and centred in the window while an overlay is open. It draws above overlays.
- Over Now Playing, the queue or lyrics it is drawn inside `from_art`, so it takes the cover
  scheme's inverse roles.
- Android shows text only (`showSnackbar(message)`), for 4 seconds. An `action` is a text button in
  `inversePrimary`, `button` style, 8 after the text; Android has none and no desktop screen needs
  one yet.
- Not focusable. The text is announced to assistive technology when it appears.

#### Empty state

`empty_state(title: &str, body: Option<&str>, picture: EmptyPicture, action: Option<impl
FnOnce(&mut Ui)>)`. Ports `EmptyState`. `enum EmptyPicture { None, Symbol(Symbol), Mark, Clover(Symbol) }`.

- Full width, 32 at the sides, 48 above and below, everything centred.
- Picture: a 112 square with corners 36 on `secondaryContainer` holding the glyph at 48, or the
  mark at 56, in `onSecondaryContainer`. `Clover`: a 128 box filled with
  `radial_mesh(&CLOVER, …, Color(secondary_container))` and the same glyph (the empty library).
  `None`: no picture and no gap.
- 24, the title in `headlineSmallEmphasized`, `onSurface`, centre-aligned; 8, the body in
  `bodyMedium`, `onSurfaceVariant`, centre-aligned (left out when `None`: "Nothing up next"); 24,
  the action.

#### Settings rows

| Rust | Ports | Spec |
|---|---|---|
| `settings_section(title: &str)` | `SettingsSection` | `button` (`labelLarge`, weight 600) in `primary`; 32 at the sides, 24 above, 8 below |
| `set_row(title: &str, summary: Option<&str>, leading: Option<Symbol>, trailing: Option<impl FnOnce(&mut Ui)>, clickable: bool)` | `SetRow` | 64 minimum; 16 at the sides, 12 above and below, 16 between parts, centred vertically. An optional glyph at 24 in `onSurfaceVariant`; the title in `settingTitle` (`bodyLarge`, weight 500) over the summary in `bodyMedium` `onSurfaceVariant`, both wrapping; the trailing control. Put it in a group cell. Layer (when clickable): the cell, `onSurface`; focus ring inside |
| `set_switch_row(title, checked: bool, summary, leading)` | `SetSwitchRow` | A `set_row` ending in a `switch` that takes no input itself: the whole row toggles, on click or Space |
| `set_radio_row(title, selected: bool, summary)` | `SetRadioRow` | A `set_row` ending in a `radio`; the whole row selects. Up and down move between the rows of a set |
| `set_note(text: &str, extra: impl FnOnce(&mut Ui))` | `SetNote` | A paragraph in a group cell: `bodyMedium`, `onSurfaceVariant`, 16 padding all round, with room under it for progress, a status line and a text button |
| `set_note_status(text: &str)` | `SetNoteStatus` | `bodySmall`, `onSurfaceVariant`, 6 above |
| `set_icon_row(icon: SetIcon, opts: SetIconOpts, trailing: Option<impl FnOnce(&mut Ui)>, content: impl FnOnce(&mut Ui))` | `ExpressiveSettings.kt` · `SetIconRow` (both overloads) | Settings' own row. 64 minimum; 16 at the sides, 12 above and below, 16 between parts. A 40 circle on `secondaryContainer` holding the glyph at 20 in `onSecondaryContainer` (`SetIcon::Symbol`) or whatever `SetIcon::Custom` draws; the content column; the trailing control. Parts are top-aligned, or centred with `opts.center` (a one-line row). A trailing `switch` sits 4 down so it centres on the circle; a trailing `chevron_right` is 20, `onSurfaceVariant`, 10 down. `opts.clickable` gives the cell layer and inside ring, as `set_row` |
| `row_title(text)`, `supporting_text(text)`, `status(text)` | `RowTitle`, `SupportingText`, `Status` | The lines inside a `set_icon_row`: `settingTitle` in `onSurface`; `bodyMedium` in `onSurfaceVariant`; `bodySmall` in `onSurfaceVariant`. All wrap. A status that reports a running job is `bodySmall` in `primary` with 8 above; a failure is `bodySmall` in `error` with 8 above. Progress inside a row has 14 above and 6 below; a button inside has 14 above |
| `large_title_page(title: &str, scroll_offset: f32, back: bool, content: impl FnOnce(&mut Ui)) -> BarResponse` | `ExpressiveLicences.kt` · `LargeTitlePage` | A page under Settings whose large title collapses into the bar (Settings itself, licences, the equaliser page). A `detail_app_bar` over the page. `collapsed = scroll_offset > 44`. Collapsed: the bar shows the title and is `AppBarSurface::Scrolled`; otherwise the bar's title is empty and it is `Plain`. The switch is not eased beyond the bar's own colour fade |
| `large_title(text: &str, bottom: f32)` | `ExpressiveLicences.kt` · `LargeTitle` | The first item of that page: `rootTitle` (`displaySmallEmphasized`, tracking -0.4), `onSurface`, wrapping; 16 at the sides, 8 above, `bottom` below (default 24) |
| `readable_padding(content_width: f32) -> f32` | `ExpressiveLicences.kt` · `readablePadding` | The side inset for such a page's list: `readable_inset(content_width)` below |

#### Switch and radio

`switch(checked: bool, opts: SwitchOpts)`. Ports `ExpressiveSwitch` (Material's `Switch` with a
glyph in the thumb), drawn by the kit:

| Part | Off | On |
|---|---|---|
| Track, 52 × 32, fully round | `surfaceContainerHighest`, with a 2 pt `outline` border inside | `primary`, no border |
| Thumb, a circle, centre y 16 | centre x 16, `outline` | centre x 36, `onPrimary` |
| Thumb diameter | 24 | 24 |
| Glyph in the thumb, 16 | `close` in `surfaceContainerHighest` | `check` in `primary` |
| State layer, a 40 circle on the thumb | `onSurface` | `primary` |

- The thumb is 28 across while pressed. Material's bare 16 thumb is never drawn, because the kit's
  switch always carries a glyph.
- Android's tick is `onPrimaryContainer`; on the fixed scheme that is white on a white thumb in
  light and black on near-black in dark, so desktop draws it in `primary`.
- Thumb position and size move on `FAST_SPATIAL`; track, border, thumb and glyph colours on
  `FAST_EFFECTS`; the glyph swaps at once.
- Disabled, off: track `surfaceContainerHighest` at 12%, border `onSurface` at 12%, thumb
  `onSurface` at 38%, glyph `surfaceContainerHighest` at 38%. Disabled, on: track `onSurface` at
  12%, thumb `surface`, glyph `onSurface` at 38%.
- Standalone it is a 52 × 32 visual in a box 48 tall; click, or Space, toggles; the focus ring goes
  round the track. In a `set_switch_row` it is decoration and the row has the states.

`radio(selected: bool, opts: RadioOpts)`. Ports `ExpressiveRadio` (Material's `RadioButton`):

- A ring 20 across: a circle of radius 9 stroked 2 pt. Selected: a filled dot of radius 5 at its
  centre. `primary` when selected, `onSurfaceVariant` when not; `onSurface` at 38% when disabled.
- The dot's radius moves between 0 and 5 on `FAST_SPATIAL`; the colour on `FAST_EFFECTS`.
- 24 × 24 with its 2 of padding. Standalone, in a 48 box with a 40 circle state layer in its own
  colour; in a `set_radio_row` it is decoration.

#### Cards and lyric lines

| Rust | Ports | Spec |
|---|---|---|
| `info_card(title: Option<&str>, symbol: Option<Symbol>, content: impl FnOnce(&mut Ui))` | `InfoCard` | Full width, corners 28, `surfaceContainer`, 20 padding. An optional heading: the glyph at 20, 8, the title in `button` (`labelLarge`, weight 600), both `onSurfaceVariant`, 14 above the content. Not interactive itself |
| `key_value(label: &str, value: &str)` | `KeyValue` | The label in `labelMedium` `onSurfaceVariant` over the value in `bodyLarge` `onSurface`, wrapping; 8 above and below (Credits: "Performed by" over "Mira Okafor") |
| `lyric_line(text: &str, state: LyricState, large: bool, max_lines: Option<usize>)` | `LyricLine`, `LyricState` | A line of lyrics on a card: `titleLargeEmphasized` with 10 below, or `lyricLarge` (28/36) with 16 below when `large`. `Sung`: `onSurfaceVariant`. `Current` and `Plain` (unsynced text): `onSurface`. `Upcoming`: `outline`. Wraps; `max_lines` ends in an ellipsis. The lyrics overlay's own lines are with that screen |

#### Plain progress

`LinearProgress` and `CircularProgress` are in `PlayControls.kt` but are Material's own indicators,
not play controls; they are here so nothing falls between chapters.

| Rust | Ports | Spec |
|---|---|---|
| `linear_progress(fraction: f32)` | `PlayControls.kt` · `LinearProgress` | Full width, 4 tall. The active part from the start to `fraction` in `primary`, round ends; a 4 gap; the track to the end in `secondaryContainer`, round ends; a 4 pt `primary` stop dot at the track's end. At 0 the track starts at the start edge |
| `circular_progress(fraction: Option<f32>, small: bool)` | `PlayControls.kt` · `CircularProgress` | 40 across, or 24 `small`; a 4 pt stroke with round caps. With a fraction: an arc from 12 o'clock clockwise in `primary`, a 4 gap at each end, the rest of the circle in `secondaryContainer`. Without: an arc in `primary` that turns once every 1333 ms while its sweep goes between 10% and 75% of the circle and back; this is desktop's own drawing, not a copy of Material's indeterminate animation |

### Layout helpers

Ports `ExpressiveAdaptive.kt`. The window is always wide, so `isWideWindow()` and
`WindowLayout.wide` are not ported, and `WideExtraMargin` (8) is already added into the paddings
quoted in this chapter where a component says so.

| Rust | Ports | Spec |
|---|---|---|
| `row_columns(pane: f32) -> usize` | `rowColumns` | `columns(pane - 48, 360, 12)`: 2 at a content area of 864, 3 at 1184, 3 at 1504 |
| `tile_columns(pane: f32) -> usize` | `tileColumns` | `columns(pane - 48, 160, 12)`: 4 at 864, 6 at 1184, 8 at 1504 |
| `column_group_items(items: &[T], columns: usize, row_height: f32, cell: impl FnMut(&mut Ui, usize, &T))` | `columnGroupItems` | With one column or one item it is `group_items`. Otherwise `per_column = ceil(len / columns)`; column `c` holds items `c · per_column ..` up to `per_column` of them, top to bottom, and is its own group (`group_corners(line, count_in_column)`). A line of the list is one cell from each column. Columns share the width equally; cells are 16 from the list's edges and 12 apart (Android: 10 of row padding plus a 6 margin on each cell). A column that has run out leaves its place empty. Lines are virtualised as in `group_items` |
| `bleed(start: f32, end: f32, add)` | `Modifier.bleed` | Lays its content out `start` wider at the start and `end` wider at the end than the space it is given, without changing the space it takes. Shelves use `end = 8`; the detail beside the Library's list uses `start = 8` |
| `cover_slot(slot: Rect) -> Rect` | `Modifier.coverSlot` | The square of side `max(slot.width, slot.height)` centred on the slot: what a cover is drawn in so it covers a slot that is wider than tall |
| `fade_edges(rect: Rect, ground: Color32, edge: f32)` | `Modifier.fadeEdges` | Fades a scrolling column out over `edge` (default 24) at its top and bottom, so a line cut by the edge does not show whole: Now Playing's queue and lyrics panel, the lyrics overlay. Android masks the content's alpha; egui paints two gradient meshes over it, `ground` to `ground` at alpha 0, so the caller passes the colour behind the list |
| `trim_top(amount: f32, add)` | `Modifier.trimTop` | Lays its content out `amount` higher and takes that much less height: a section header that opens a pane beside a header card passes 16 |
| `readable_inset(content_width: f32) -> f32` | `WindowLayout.readableInset`, `centredInsetDp` | `max(8, (content_width - 752) / 2)`: the inset at each side that keeps a page's column at most 720 wide, its rows' own 16 margins extra. 56 at 864, 216 at 1184, 376 at 1504. The page still scrolls from anywhere across the content area |

### Desktop-only components

| Rust | Spec |
|---|---|
| `tooltip(response: &Response, text: &str, shortcut: Option<&str>)` | Container `inverseSurface`, corners 4, `Elevation::Level2`, padding 8 at the sides and 4 above and below. The text in `bodySmall`, `inverseOnSurface`; a shortcut follows 8 after it in `bodySmall`, `inverseOnSurface` at 70%. One line up to 320 wide, then it wraps. Shown after the pointer has rested on the component for 600 ms, or 600 ms after it took keyboard focus; fades in on `DEFAULT_EFFECTS`; goes at once when the pointer leaves, a button is pressed or a key is typed. Placed 8 under the component's visual, centred on it; above it when there is no room below; moved to stay 8 inside the window. Never takes the pointer. Shortcuts are written "⌘F" on macOS and "Ctrl+F" on Windows and Linux |
| `scroll_area(id: Id, opts: ScrollOpts, add) -> ScrollOutput` and its scrollbar | A vertical `egui::ScrollArea` with egui's bar hidden and the kit's overlay bar painted over the content. No track is drawn. Thumb: 8 wide, fully round, `onSurface` at 30%, 50% while hovered or dragged; 2 from the area's end edge; its length is the track's length times `viewport / content`, at least 32; it travels between 2 below the area's top and 2 above its bottom (`opts.bottom_inset` lifts the bottom, 80 while the player bar covers the page). Shown while the content scrolls and while the pointer is within 16 of the end edge; fades out on `DEFAULT_EFFECTS` 1200 ms after the last scroll or after the pointer leaves that strip. Dragging the thumb scrolls in proportion; a click in the strip above or below it scrolls one viewport that way. Not drawn when the content fits. `ScrollOutput { offset: f32, content_height: f32 }` feeds `scrolled_fraction` |
| `focus_ring(rect: Rect, corners: CornerRadius)` and `focus_ring_inside(…)` | The keyboard focus ring: a 2 pt stroke in `secondary` whose inner edge is 2 outside the shape, with each corner radius 2 larger (`rect.expand(2.0)`, `StrokeKind::Outside`). The inside form is inset 2 with each radius 2 smaller. Shown only when the component has focus and focus last moved by the keyboard: the kit keeps one flag, set by Tab, ⇧Tab or an arrow key that moves focus and cleared by any pointer press. Text fields are the exception (see their entries). It is not animated |
| `context_menu(id: Id, at: Pos2, add)` | `menu` with `MenuAnchor::AtPointer`: its top-start corner on the pointer. If it would cross the window's end edge it opens to the start of the pointer instead; if it would cross the bottom edge it opens upwards; in every case it ends 8 inside the window. Opened by a right click, the context-menu key or ⇧F10; from the keyboard it opens under the focused component's start edge. The row or tile it belongs to keeps its hover layer while the menu is open |
| `text_menu(response: &Response, …)` | The context menu of `search_field` and `dialog_text_field`: "Cut" ⌘X, "Copy" ⌘C, "Paste" ⌘V, a divider, "Select all" ⌘A, each a `MenuItem` with `symbol: None`. Cut and Copy are disabled without a selection, Paste without text on the clipboard. Strings are in New strings |
| `scroll_buttons(…)` (inside `shelf`, `instant_mixes`, `hero_carousel`) | A previous and a next button at the scroller's edges. Each is a 40 circle on `surfaceContainerHigh` with `Elevation::Level2`, holding `arrow_back` or `arrow_forward` at 24 in `onSurface`. Centre x 28 inside the viewport's start edge and 28 inside its end edge; centre y on the middle of the art row (a shelf: the tile width over 2 from its top; the carousel: half its height). The previous button exists only while there is content hidden before the start, the next only while there is some after the end, and both only while the pointer is over the scroller; they fade on `FAST_EFFECTS`. A click scrolls a shelf by its viewport width less one tile and its gap, to a tile boundary, on `DEFAULT_SPATIAL`; the carousel by one rest position. Layer: the circle, `onSurface`. Tooltips "Scroll back" and "Scroll forward" (New strings). Not Tab stops: the keyboard scrolls by moving focus |
| `title_strip()` | macOS only. The top 28 of the window, full width, nothing drawn in it (it shows the colour under it). `Sense::click_and_drag()`: a drag sends `ViewportCommand::StartDrag`, a double click toggles `ViewportCommand::Maximized`. x 0 to 76 is the traffic lights' and stays empty. On Windows and Linux it is zero tall and the system title bar is used |
| `popover(id: Id, anchor: Rect, add) -> PopoverResponse` | A small anchored surface for one control (the player bar's volume slider): `surfaceContainerHigh`, corners 16, `Elevation::Level2`, 16 padding. 8 from its anchor, above it when the anchor is in the bottom half of the window and under it otherwise, centred on it, kept 8 inside the window. Esc, a click outside or a second click on its anchor closes it. Motion as a menu's |
| `scrim()` (inside `dialog`) | `scrim` (black) at 32% over the whole window, the title strip included, fading on `DEFAULT_EFFECTS`. It takes every click outside the dialog; a click on it dismisses. The top 28 still drags the window instead of dismissing. No blur |
| `drop_target_outline(rect: Rect)` | The outline of the area that will take a drop: a rounded rect inset 16 from `rect`, corners 28, a 2 pt dashed stroke in `outlineVariant` (dashes 8, gaps 6), filled with `primary` at 8%. Build the outline as a polyline (four edges and four eight-segment arcs) and paint it with `Shape::dashed_line`. The overlay around it is in Dropping files |

## Screens

Positions are window coordinates on macOS at the frame size named: x from the window's start edge, y from its top; the title strip ends at y 28 and the rail at x 96. On Windows and Linux every y is 28 less. "With the bar" means while a song is queued, when the player bar covers the bottom 80 of the content area.

`W` is the content area's width: 864, 1184 or 1504 at the three frame
sizes.

### First run

Ports `ui/expressive/ExpressiveOnboarding.kt` · `ExpressiveOnboarding` (model
`ui/model/OnboardingModel.kt` · `OnboardingState`, `OnboardingActions`, steps in
`data/Onboarding.kt` · `OnboardingStep`; desktop `OnboardingModel`, `attic_app::screens::onboarding`).

Shown once, in place of the shell, before the app: no rail, no player bar, the window on `surface`.
Android's steps are Welcome, Look, Access, Library. Desktop has no permission to ask for and one
style, so its steps are **Welcome, Add your music, Theme, Library**. The scan of a folder starts the
moment the folder is added, so it usually ends while Theme is on screen.

It is shown when the profile has no saved "first run finished" flag, no music folders and no user
data (favourites, playlists, plays). A profile that already has any of those skips it, as Android's
`OnboardingGate` does for an earlier install. Quitting part-way starts again at Welcome next time;
folders already added are still listed on step 2.

#### The frame, every step

A column at most 560 wide and at most 720 tall, centred in the window under the title strip.

| Frame | Column x | Column y | Bar row | Content | Button |
|---|---|---|---|---|---|
| 1280 × 800 | 360..920 | 54..774 | 54..118 | 118..686 | 694..750 |
| 960 × 640 | 200..760 | 28..640 | 28..92 | 92..552 | 560..616 |
| 1600 × 1000 | 520..1080 | 154..874 | 154..218 | 218..786 | 794..850 |

```
┌──────────────────────────── 560 ────────────────────────────┐
│ ←                                              ▬▬ ● ● ●     │  bar row, 64
├─────────────────────────────────────────────────────────────┤
│ step content, scrolls if it has to, 24 of padding at its end │
│                                                              │
├─────────────────────────────────────────────────────────────┤
│ [                    Continue                     ]          │  8, button 56, 24
└─────────────────────────────────────────────────────────────┘
```

- **Bar row**, 64 tall, 4 at the sides. Start: `icon_button(arrow_back)`, tooltip "Back" (`back`),
  on every step but Welcome, where a 48 space keeps the row's height. End, 16 from the column's end:
  the step pips.
- **Step pips** (`StepPips`): four pills 8 tall, 6 apart. The current step's is 24 wide, the others
  8. Steps up to and including the current one are `primary`, later ones `surfaceContainerHighest`.
  Width moves on `FAST_SPATIAL`, colour on `DEFAULT_EFFECTS`. Accessible name "Step 2 of 4"
  (`onboarding_step`). Not clickable.
- **Content**: the column's width, no side padding of its own. Text sits 24 from the column's sides,
  pictures and groups 16. It scrolls vertically inside its box when a step is taller (the folder
  list on step 2).
- **Bottom button**: one filled medium `button` (56 tall), the column's width less 16 at each side
  (528), 8 above it and 24 below. Its label and action change by step (below). Enter presses it
  from anywhere in the step.
- **Moving between steps** (`AnimatedContent`): the new step slides in from a tenth of the column's
  width (56) on `DEFAULT_SPATIAL`, from the end going forward and from the start going back, while
  fading in on `DEFAULT_EFFECTS`; the old one fades out on `FAST_EFFECTS`. The bar row and the
  button do not move; the button's label cross-fades.
- Headline style (`Headline`): `headlineLargeEmphasized`, tracking −0.3 (the kit's `playerTitle`),
  `onSurface`, start-aligned, wraps. Body style (`Body`): `bodyLarge`, `onSurfaceVariant`, 14 under
  the headline, wraps.

#### Step 1: Welcome

```
y 118  ┌──────────────── 528 × 300, surfaceContainer, corners 28 ────────────────┐
       │        ╭──────╮    ✤ clover 108, folder                                 │
       │        │ arch │                                                          │
       │        │ mark │    ⬭ pill 108 × 80, aeroplane                           │
       │        ╰──────╯                                                          │
y 418  └──────────────────────────────────────────────────────────────────────────┘
y 450  Welcome to Attic
y 504  Attic plays the music files on this computer. There's no account, and
       everything works offline.
```

- The picture (`WelcomeArt`): a card 16 from the column's sides, 300 tall (240 when the window is
  under 720 tall), `surfaceContainer`, corners 28. Centred in it, a 284 × 216 box holding three
  shapes:
  - an arch at x 0, y 16, 164 × 200, `primaryContainer`, top corners 82, bottom corners 28, with
    the mark 72 tall in `onPrimaryContainer`, centred, 7 below the arch's centre;
  - a clover at x 176, y 0, 108 × 108, `secondaryContainer`, with `folder` at 36 in
    `onSecondaryContainer`;
  - a pill at x 176, y 136, 108 × 80, fully round, `surfaceContainerHighest`, with
    `airplanemode_active` at 36 in `onSurfaceVariant`.
- 32 under the card: headline "Welcome to Attic" (`onboarding_welcome_title`).
- Body: "Attic plays the music files on this computer. There's no account, and everything works
  offline." (`desktop_onboarding_welcome_body`, for `onboarding_welcome_body`, which says "this phone").
- Button: "Get started" (`onboarding_get_started`). Goes to step 2.

#### Step 2: Add your music

Replaces Android's Access step (`AccessStep`). At least one folder is needed to go on, as audio
access is on Android.

- 8 under the bar row: headline "Let Attic find your music" (`onboarding_access_title`).
- Body: "Choose the folders that hold your music. Attic plays the files where they are and never
  moves, copies or uploads them." (`desktop_onboarding_folders_body`).
- 24 under the body, **with no folder yet**: a card 16 from the column's sides, `surfaceContainer`,
  corners 28, padding 24, its content centred: a 56 circle in `secondaryContainer` holding
  `folder_open` at 28 in `onSecondaryContainer`; 12; "Or drop folders anywhere on this window."
  (`desktop_onboarding_folders_drop`) in `bodyMedium` `onSurfaceVariant`. The card is 136 tall. It
  is not a button.
- 24 under the body, **with folders**: a list group (cells `surfaceContainer`, 16 from the column's
  sides), one cell per folder in the order added. A cell is the folder cell of Settings › Library,
  so the two lists read alike: `set_icon_row(Symbol::Folder)` with
  - `row_title`: the folder's name (the last part of its path), one line;
  - `supporting_text`: its path, one line, ellipsis in the middle, the home directory written "~"
    ("~/Music/Hindi"); the whole path is the cell's tooltip;
  - `status`: "Finding your songs…" (`onboarding_scanning`) while it is being scanned, then its
    song count, "248 songs" (`song_count`);
  - trailing: `icon_button(close)`, tooltip "Remove Hindi" (`desktop_folder_remove_cd`). Here it
    removes at once, without Settings' dialog: nothing depends on the folder yet. Removing a folder
    stops its scan and takes its songs out again.
  - A folder that cannot be reached or read is drawn as Settings draws a missing one (the
    `errorContainer` circle, the "Missing" badge, the status line in `error`) and does not count
    towards Continue.

  12 under the group, 16 from the column's start: a small tonal `button` "Add another folder"
  (`desktop_folders_add_another`) with a leading `add`. 12 under it, 24 from the start, the drop
  line again in `bodyMedium` `onSurfaceVariant`.
- Button: with no usable folder, "Choose folders" (`desktop_folders_choose`), which opens the
  folder picker. With one or more, "Continue" (`onboarding_continue`).
- The folder picker is the one "Add music folder…" opens in Settings: the system's
  (`rfd::FileDialog::pick_folders`), several folders at a time, titled "Add music folder"
  (`desktop_folder_picker_title`). It opens in the user's Music folder. ⌘O opens it too. Cancelling
  changes nothing.
- Folders dropped on the window are added the same way; the overlay shown during the drag is the
  one under [Dropping files on the window](#dropping-files-on-the-window). Audio files dropped
  during the first run are ignored.
- A folder that is already listed, or lies inside a listed one, is not added, as in Settings:
  snackbar "Hindi is already in your library" (`desktop_folder_already_added`). The "Added" snackbars
  are not shown in the first run; the new cell is the confirmation. A snackbar in the first run is
  centred in the window, 16 above the bottom button.

#### Step 3: Theme

Android's Look step (`LookStep`) without the two style cards.

- 8 under the bar row: headline "Pick your look" (`onboarding_look_title`).
- Body: "You can change it any time in Settings." (`onboarding_look_body`).
- A settings section label "Theme" (`onboarding_theme`): `button` style in `primary`, 32 from the
  column's start, 24 above, 8 below.
- `connected_button_group` of three, 16 from the column's sides (528 wide, segments 40 tall), on
  `surface` with unselected segments `surfaceContainerHigh`: "Match system"
  (`desktop_settings_theme_system`, for `settings_theme_system`, which says "Match phone"), "Dark"
  (`settings_theme_dark`), "Light" (`settings_theme_light`), in that order, as Settings lists them.
  "Match system" is selected at first: it is the default on desktop (Android's is Dark).
  "Match system" follows the OS setting while the app runs.
- A choice applies to the whole window at once, the first run included.
- Button: "Continue" (`onboarding_continue`).

#### Step 4: Library

Ports `LibraryStep` (state `LibraryScan`). The button is "Start listening" (`onboarding_start`) in
every state and is never disabled: it ends the first run and opens Home, where an unfinished scan
carries on (see [Scanning progress](#scanning-progress)).

- **Scanning** (any folder still being scanned): the [scan block](#the-scan-block), its top 48
  under the bar row.
- **Found songs**:
  - 8 under the bar row: headline "Found 1,197 songs" (`onboarding_found`, a plural, the number
    grouped).
  - Section label "Optional" (`onboarding_optional`), 32 above, 8 below.
  - A list group:
    1. `set_switch_row`: leading `lyrics`, title "Download lyrics for all songs"
       (`settings_lyrics_download_all`), summary "Downloading sends each song's title, artist, album
       and length to lrclib.net. Your music files are never sent." (`settings_lyrics_privacy`). Off
       until turned on. If it is on when the first run ends, the download starts then.
    2. A note (`set_note`, 16 padding): "Radio analyses your songs while Attic is open and this
       computer is plugged in. It all happens on this computer." (`desktop_onboarding_radio_note`,
       for `onboarding_radio_note`; the rule is under [Analysis progress](#analysis-progress)) in `bodyMedium`
       `onSurfaceVariant`; 8 under it and 12 further out towards the start, a small text `button`
       "Song radio settings" (`onboarding_radio_settings`) with a leading `graphic_eq`. It ends the
       first run and opens Settings at Song radio.
- **Found none** (every scan finished, no songs): the
  [folders with no music](#empty-states) state, its "Add music folder…" button going back to step 2.
- The scanning state gives way to one of the other two with a cross-fade on `DEFAULT_EFFECTS`.

#### States and interaction

- Focus order: back, the step's controls top to bottom, the bottom button. Step 2: each row's remove
  button, "Add another folder". Step 3: the three segments (left and right move, Enter selects).
  Step 4: the switch row, "Song radio settings".
- Enter presses the bottom button unless a control that takes Enter has focus. ⌘[ is back. Esc does
  nothing. The other shortcuts and the menu bar's playback and view items are disabled until the
  first run ends; ⌘O, ⌘Q, ⌘W and full screen work.
- The window can be resized; only the column's position changes. At 960 × 640 the Welcome picture is
  240 tall so the body ends above the button.

#### Android strings reused

| Id | Text | Where |
|---|---|---|
| `back` | Back | bar row |
| `onboarding_step` | Step %1$d of %2$d | pips |
| `onboarding_welcome_title` | Welcome to Attic | step 1 |
| `onboarding_get_started` | Get started | step 1 |
| `onboarding_access_title` | Let Attic find your music | step 2 |
| `onboarding_continue` | Continue | steps 2 and 3 |
| `song_count` | %1$s song / %1$s songs | step 2 rows |
| `onboarding_look_title` | Pick your look | step 3 |
| `onboarding_look_body` | You can change it any time in Settings. | step 3 |
| `onboarding_theme` | Theme | step 3 |
| `settings_theme_dark`, `settings_theme_light` | Dark, Light | step 3 |
| `onboarding_scanning` | Finding your songs… | step 4 |
| `onboarding_found` | Found %1$s song / Found %1$s songs | step 4 |
| `onboarding_optional` | Optional | step 4 |
| `settings_lyrics_download_all`, `settings_lyrics_privacy` | as above | step 4 |
| `onboarding_radio_settings` | Song radio settings | step 4 |
| `onboarding_start` | Start listening | step 4 |

Not used on desktop: `onboarding_welcome_body`, `onboarding_access_audio`,
`onboarding_access_audio_body`, `onboarding_access_notifications`,
`onboarding_access_notifications_body`, `onboarding_access_allow`, `onboarding_access_allowed`,
`onboarding_access_off`, `onboarding_empty_hint`, `onboarding_radio_note`, `settings_theme_system`,
`settings_style`, `settings_style_expressive`, `settings_style_comfort`, and the `permission_*`
strings.

### Scanning progress

Ports `ui/expressive/ExpressiveStates.kt` · `ExpressiveLoading` with `ui/Components.kt` ·
`rememberLoadingIndicatorShown` (root state `ui/model/RootModel.kt` · `RootState.Loading`; desktop
`RootModel`, and a `ScanProgress` in the shell's model).

Android reads its library from the system's media index in well under a second and shows nothing
during a rescan. Desktop reads tags from files, which for a large library takes minutes, so it
reports progress. The scanner hands the UI one value:

| `ScanProgress` field | Meaning |
|---|---|
| `folders_done`, `folders_total` | Music folders finished and in this scan |
| `files_found` | Audio files listed so far |
| `songs_added` | Songs read into the library by this scan that were not in it before |
| `fraction: Option<f32>` | Files read over files found, once every folder has been listed; `None` before that |

| Situation | What shows |
|---|---|
| Launch, the saved library still loading | The window on `surface` with no shell. After 400 ms, a `loading_indicator` (48, the shape in `primary`) centred in the window. This is `ExpressiveLoading` as it is |
| No library yet and a scan running (the first run ended early, or the first folder was just added) | The shell. Home draws its top bar and, in place of its page, the [scan block](#the-scan-block) centred in the content area under the bar; Search draws it under its field. The Library shows what it has, as its part says |
| A library exists and a scan runs (a new folder, "Rescan library", any scan the app starts by itself) | The pages stay as they are, showing the library as it stood. The [scan indicator](#the-scan-indicator) shows at the rail's foot. When the scan ends the pages change in place and keep their scroll positions |

When a scan the person started ends (⌘O, a drop, "Rescan library" in Settings or with ⌥⌘R, "Try
again"), a snackbar says what changed. A scan the app started itself ends silently, as Android's
does.

| Result | Snackbar |
|---|---|
| Songs added only | "Added 248 songs" (`desktop_scan_done_added` over `song_count`) |
| Songs removed only | "Removed 12 songs" (`desktop_scan_done_removed` over `song_count`) |
| Both | "Added 248 songs and removed 12 songs" (`desktop_scan_done_both`) |
| Neither | "No new songs found" (`desktop_scan_done_none`) |

A folder added from outside the first run confirms at once with Settings › Library's snackbar
("Added Late Night" (`desktop_folder_added`)), then scans; the result snackbar follows when the scan
ends. "Rescan library" while a scan is running does nothing. Settings › Library shows the same scan
on its own rows.

#### The scan block

Used by step 4 of the first run and by the pages while there is no library yet. A column at most 560
wide, its content centred:

```
              ◉            loading_indicator, contained, 72
                           24
     Finding your songs…   titleLarge, onSurface
                           24
 ┌─────────┐┌─────────┐┌─────────┐
 │ 2 of 3  ││ 1,284   ││ 1,197   │   three stat tiles, 8 apart
 │ Folders ││ Files…  ││ Songs…  │
 └─────────┘└─────────┘└─────────┘
                           16
 ∿∿∿∿∿∿∿∿∿∿∿━━━━━━━━━━━━━━━━━━━━━ •   wavy progress, once the fraction is known
```

- `loading_indicator(contained, 72)`: a 72 circle in `primaryContainer` with the morphing shape 30
  across in `onPrimaryContainer`. Like every loading indicator it is held back 400 ms.
- "Finding your songs…" (`onboarding_scanning`).
- Three `stat_tile`s in a row 16 from the column's sides, equal widths (170.67 in a 560 column):
  `surfaceContainer`, corners 20, padding 16, the value in `statValue` with tabular figures over the
  label in `bodySmall` `onSurfaceVariant`. Values and labels: "2 of 3"
  (`desktop_scan_folders_value`) over "Folders" (`desktop_scan_stat_folders`); the files found,
  grouped, over "Files found" (`desktop_scan_stat_files`); the songs added, grouped, over "Songs
  added" (`desktop_scan_stat_songs`). Figures change without animation.
- `wavy_linear_progress` (10 tall, the tiles' width) showing `fraction`, drawn only while it is
  `Some`. Its room is kept while it is not drawn, so nothing moves when it appears.
- In the content area the block is centred both ways in the space between the top bar (on Search,
  the field) and the player bar or the window's bottom edge. Its centre is at x 688 in the 1280
  frame, x 528 at 960 and x 848 at 1600; nothing else changes with the window. It takes no focus.

#### The scan indicator

At the rail's foot, centred in the rail (x 28..68), 40 × 40, drawn as the analysis indicator's
sibling ([Analysis progress](#analysis-progress)). With the analysis indicator showing it sits 8 above it
(y H−104..H−64); otherwise it takes that indicator's place (y H−56..H−16).

- `circular_progress` (40; `primary` on a `secondaryContainer` track): indeterminate while
  `fraction` is `None`, then determinate. `folder_open` at 20 in `onSurfaceVariant` in its centre.
- It appears once a scan has run for 400 ms and fades in and out on `DEFAULT_EFFECTS`.
- It is a button: hover, focus and pressed layers on the 40 circle, a 48 hit area. Tooltip
  "Scanning your music folders" (`desktop_scan_tooltip`), then on a second line "1,197 songs added"
  (`desktop_scan_tooltip_count`).
- Click, Enter or Space opens a pop-over placed like the analysis one: 320 wide, hugging its
  content, `surfaceContainer`, corners 16, the menu's shadow, padding 16; its start edge 16 from the
  window's start edge and its bottom edge 8 above the indicator. Inside: "Finding your songs…"
  (`onboarding_scanning`) in `titleMediumEmphasized`; 12; three rows 32 tall, each a label in
  `bodyMedium` `onSurfaceVariant` and its value at the end in `labelLarge` with tabular figures
  ("Folders" and "2 of 3", "Files found" and "1,284", "Songs added" and "1,197", the strings of the
  scan block); 12; the `wavy_linear_progress` (288 wide) once the fraction is known. It has no
  button. It updates while open and closes on Esc, a click outside, a second click on the indicator,
  or the scan ending.
- In the rail's Tab order it comes after the four destinations and before the analysis indicator.

### Empty states

Ports `ui/expressive/Surfaces.kt` · `EmptyState`, Home's use of it in `ExpressiveHome.kt`, and
`ui/expressive/ExpressiveStates.kt` · `ExpressivePermission`, `GateArt` (root state
`RootState.NeedsAccess`). Desktop: `attic_kit::empty_state`, chosen by `HomeModel`.

Android has one empty library ("No songs on this phone") and one permission screen. Desktop has
music folders instead, so an empty library has more than one cause, and each cause has its own way
out.

#### The component

The kit's `empty_state(title, body, picture, action)`, as it is: everything centred, 48 above and
below; the picture; 24; the title in `headlineSmallEmphasized`; 8; the body in `bodyMedium`
`onSurfaceVariant`; 24; the action. The library's states use it this way:

- **Width.** The screen gives it a box at most 544 wide, centred in the content area, so with the
  component's own 32 at the sides the text is at most 480 wide. Android gives it the full width; on
  a window this wide the body would run as one long line.
- **Action.** The action closure draws a row of small buttons, 8 apart, centred.
- **Picture.** `EmptyPicture` gains two variants for these states, beside the kit's `Symbol` and
  `Clover`:

| Picture | Shape | Fill | Glyph |
|---|---|---|---|
| `Clover(symbol)` (kit) | the four-leaf clover, 128 | `secondaryContainer` | 48, `onSecondaryContainer` |
| `Symbol(symbol)` (kit) | a 112 square, corners 36 | `secondaryContainer` | 48, `onSecondaryContainer` |
| `Gone(symbol)` (new) | a 112 square, corners 16 | `surfaceContainerHighest` | 48, `onSurfaceVariant`: the placeholder of [a missing collection](#a-missing-collection) |
| `Refused(symbol)` (new) | the clover, 128 | `surfaceContainerHighest` | 48, `error`: the refused clover of `GateArt` |

#### The states

| State | When | Picture | Title | Body | Actions |
|---|---|---|---|---|---|
| No music folders | the list of music folders is empty | `Clover(folder_open)` | "No music folders yet" (`desktop_empty_no_folders_title`) | "Add the folders that hold your music, or drop them on this window." (`desktop_empty_no_folders_body`) | filled "Add music folder…" (`desktop_settings_folders_add`), leading `add`; opens the folder picker, as ⌘O |
| Folders with no music | every folder was scanned and the library has no songs | `Clover(music_off)` | "No songs in your music folders" (`desktop_empty_no_songs_title`) | "Copy music files into one of your music folders, then rescan the library." (`desktop_empty_no_songs_body`) | tonal "Rescan library" (`desktop_settings_folders_rescan`), leading `refresh`; text "Add music folder…" (`desktop_settings_folders_add`) |
| A folder missing | the library has no songs and at least one folder's path does not exist (a drive that is not connected, a folder renamed or deleted) | `Gone(folder_open)` | one folder: "Can't find Hindi" (`desktop_empty_folder_missing_title`); several: "3 music folders can't be found" (`desktop_empty_folders_missing_title`, a plural) | "It may be on a drive that isn't connected. Its songs come back when the folder does." (`desktop_empty_folder_missing_body`) | tonal "Try again" (`desktop_try_again`), leading `refresh`; text "Library settings" (`desktop_empty_library_settings`), which opens Settings at Library |
| A folder that can't be read | the library has no songs and a folder exists but the system refuses to list it | `Refused(lock)` | "Attic can't read Downloads" (`desktop_empty_folder_denied_title`) | macOS: "Allow Attic to use this folder in System Settings, under Privacy & Security, Files and Folders. Then try again." (`desktop_empty_folder_denied_body_macos`). Windows and Linux: "Check that your account is allowed to read this folder, then try again." (`desktop_empty_folder_denied_body`) | macOS: filled "Open Privacy settings" (`desktop_open_privacy_settings`) with a trailing `open_in_new`, which opens `x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders`; then text "Try again" (`desktop_try_again`). Windows and Linux: tonal "Try again" alone |

- The last row is the desktop replacement for `ExpressivePermission`: the same refused picture
  (grey clover, glyph in `error`), one sentence saying what to turn on, and a button with
  `open_in_new` that leaves the app for the system's settings, as "Open app permissions" does. The
  not-yet-asked half of that screen has no desktop form, because nothing is asked before a folder is
  chosen.
- Settings › Library marks both of the last two with its one "Missing" badge. Home tells them apart
  because the way out differs: plug the drive in, or grant access.
- When more than one applies, the order is: can't be read, missing, no music.
- "Try again" and "Rescan library" start a scan; the state gives way to the scan block while it
  runs.
- Where they show: on Home, under the top bar with no filter, the block's top 64 under the bar
  (`Modifier.padding(top = 64.dp)`), so the picture starts at y 212. On Search, under the search
  field in place of Browse, the block's top at the field's bottom edge (picture from y 204). The Library has
  no empty state of its own.
- The block is centred on the content area: its centre is at x 688 in the 1280 frame, x 528 at 960
  and x 848 at 1600. Its width and its y do not change with the window. At 960 × 640 with the bar,
  the actions of the tallest state (a two-line title and a two-line body) end by y 540, above the bar
  at y 560.
- Songs under a folder that is missing or can't be read leave the library until it is back. Their
  favourites, plays and playlist places are kept by key, as Android keeps them for files that
  disappear.

#### A folder problem while there is still music

When the library has songs and a folder is missing or can't be read, Home's All filter shows a card
as its first item, 12 under the filter and 12 above the carousel. It is drawn like the
[mood picks card](#moods): at most 720 wide from x 120, `surfaceContainerHigh`, corners 28, padding
20 (16 at the bottom).

- Title in `titleLarge` weight 500: the state's title from the table above.
- 4; body in `bodyLarge` `onSurfaceVariant`: the state's body.
- 16; a row 8 apart: the state's first action as a small filled `button`, its second as a small
  text `button`.
- `icon_button(close)` in the card's top end corner, 8 from its edges, tooltip "Close" (`close`).
  It hides the card until the set of problem folders changes or the app starts again.
- The card goes when a scan finds every folder readable.

#### States owned elsewhere

| Where | State |
|---|---|
| Search with no matches | [Search](#search), "No results" |
| A genre or mood that has gone | [Genre page](#genre-page), [Mood page](#mood-page) |
| Favourites, a playlist, a missing album, artist or playlist | the collections part |
| The queue with nothing up next | the queue part |

### Home

Ports `ui/expressive/ExpressiveHome.kt` · `ExpressiveHome` (model `ui/model/HomeModel.kt` ·
`HomeState`, `HomeActions`; desktop `HomeModel`, `attic_app::screens::home`), with the tablet rules
in `homeWide`, `wideRecapAndMixes` and `MixGrid`, and the mood pieces in
`ui/expressive/ExpressiveMoods.kt` · `MoodTile`, `MoodPicksCard`.

The first destination: a filter, then, under All, the places you were last, the year's Recap,
radio starting points, ready-made mixes and shelves built from your listening. Another filter
gives its one kind of content the page as a grid.

#### Layout at 1280 × 800 (content area x 96..1280, W 1184)

```
y 28   Attic                                                                        ⚙
y 104  [✓ All ][ Albums ][ Artists ][ Folders ]                    x 120..600
y 160  ┌──┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌────────┐ ┌┐
       │♥ │ │  254   │ │  254   │ │  254   │ │  254   │ ││ 40       covers 200 tall
       │  │ │        │ │        │ │        │ │        │ ││
y 360  │  │ └────────┘ └────────┘ └────────┘ └────────┘ └┘
y 370  │42│ Paper Lanterns
y 392  └──┘ Mira Okafor, 2025                                      (the pill ends at y 408)
y 424  ┌──────────────────────────┐    Instant mixes                       y 436
       │ Your 2026 so far    ▦▦   │    (◉ Porch Light )(◉ Platform Ettu)(◉ Patang     )  y 476
       │ 18,420 minutes. See…     │    (◉ Glasshouse  )(◉ Azulejo      )(◉ Drift Mode )  y 540
y 660  └──────────────────────────┘    (◉ Kettle On   )(◉ Marea Lenta  )(◉ Room Tone  )  y 604
       x 120..576                      x 616..1256, pills 208 wide
y 688  Songs you play, grouped by sound
y 710  Mixes
y 750  ▦ ▦ ▦ ▦ ▦            tiles 148 wide                 (player bar from y 720 with the bar)
```

**Top bar.** `root_app_bar("Attic" (`app_name`), scrolled)`, y 28..100. The title starts at x 120 in
`rootTitle`, with no mark before it (the rail carries the mark). It has no actions: Settings is in
the rail.

**The page** is one vertical list under the bar. Its components carry a 16 margin and the page adds
8, so content runs from x 120 to x 1256. It pads its end by 24 (104 with the bar).

1. **Filter.** `connected_button_group`, y 100..148 (segments y 104..144), x 120..600: at most 480
   wide whatever the window. Segments "All" (`home_filter_all`), "Albums" (`home_filter_albums`),
   "Artists" (`home_filter_artists`), "Folders" (`home_filter_folders`), 2 apart, the selected one
   15% wider with a tick. It is the list's first item and scrolls away with it.
2. **Carousel** (All only), 12 under the filter: see [the carousel](#the-carousel).
3. **Recap and Instant mixes** (All only), a row starting at y 408: see
   [Recap and Instant mixes](#recap-and-instant-mixes).
4. **The sections** (All only), in the order of [the table](#sections-under-all).

Under Albums, Artists or Folders, items 2 to 4 are replaced by [one grid](#the-filters-grids).

#### The carousel

Ports `Places`. The kit's `hero_carousel` with a `favourites_pill` leading it and a `hero_caption`
under it; slot sizes, scrolling, the picture's crop and the caption's rule are under
[Hero carousel](#hero-carousel). Shown whenever the library has songs.

- **Favourites pill**, x 120..184, y 160..408: `favourites_pill`, as tall as the covers and their
  caption (`height` = the carousel's 200 + 48). The count is the number of favourites still in the
  library, grouped; the unit "songs" (`home_favourites_unit`, "song" for one). It shows 0 too.
  Tooltip "Favourites" (`favourites`). A click pushes Favourites.
- **Covers**, 8 after the pill, from x 192 to the content area's end edge at x 1280, y 160..360:
  `HeroOpts { height: 200, preferred_item_width: 260 }`, because the window is under 840 tall.
  - Items: up to five places, from `HomeState.shortcuts` without Favourites: the album or folder of
    each recently played song (the album when it has more than one song, else the folder), then the
    albums with most songs until there are five.
  - An album is `HeroArt::Cover`, a folder `HeroArt::Mosaic` of covers from four different albums
    (its first cover alone with fewer).
  - At this size the carousel is 1088 wide and its slots are four of 254 and one of 40
    (x 192..446, 454..708, 716..970, 978..1232, 1240..1280).
  - A click on a cover pushes its album or folder playlist. Its tooltip is the album's or folder's
    name.
- **Caption**: text from x 196, y 370..408, in a box 260 wide. An album: its name over "Mira
  Okafor, 2025" (`home_hero_album_subtitle`), or the artist alone when the year is not known. A
  folder: its name over "24 songs" (`song_count`).
- With no place to show (a library with no album and no folder), the pill stands alone, 200 tall,
  at x 120.

#### Recap and Instant mixes

Ports `wideRecapAndMixes`, `Recap`, `RecapCard`, `MixGrid`, `InstantMixPill`.

- **Recap card.** Shown when `HomeState.wrapped` is set: the listening log has at least one play
  and this year's Recap has loaded and is not empty. The kit's `recap_card` with a 72 mosaic of
  the year's top songs' covers. Title: "Your 2026 so far" (`home_recap_title_so_far`), or from 24
  December "Your 2026 Recap" (`home_recap_title_year`). Body: "18,420 minutes. See your top songs
  and cards to share." (`home_recap_body`, the minutes grouped). A click pushes Recap.
- **Instant mixes.** Shown when `HomeState.speedDial` is not empty: up to nine songs, the same all
  day (up to four of your most played and favourite songs, then unplayed songs that sound like what
  you play, one per album and two per artist at most). A `section_header` "Instant mixes"
  (`home_instant_mixes`) and under it the pills in three equal columns, 8 apart, rows 8 apart,
  filled row by row.
  - A pill is the kit's `instant_mix_pill(title, art, now, fill_width: true)`: 56 tall, the song's
    cover as a disc, its title on one line with an ellipsis (and the full title as a tooltip when
    cut).
  - `now` is set on the pill whose song started the radio that is playing.
  - A click starts radio from that song: it plays at once and radio fills the queue behind it, under
    "Radio · Porch Light" (`context_radio`).
- **Side by side** when both show and W is 1000 or more. The row starts at y 408. The card is 16
  under the row's top, from x 120, `card` wide, where
  `card = min(480, round((W − 48) × 0.4 / 8) × 8)`: 456 at this size (x 120..576). The mixes'
  column starts 40 after the card: its header's title at x 616, y 436..464, the pills from y 476,
  x 616..1256, each 208 wide. The card's bottom edge is level with the last row of pills (y 660
  with nine mixes, 236 tall); if the card's own content is taller than that, the row is as tall as
  the card needs.
- **Stacked** when W is under 1000 (the 960 frame): the card across the page (x 120..936), 16 under
  the carousel, then the header and the pills across the page.
- With only one of the two, that one takes the page's width (the card from x 120 to 1256; the pills
  in three columns of 373.33).

#### Sections under All

Each section is a `section_header` (title in `titleLargeEmphasized`, an overline in `bodyMedium`
`onSurfaceVariant` 2 above it where the table gives one; 28 above, 12 below, from x 120) and its
body. A section whose condition fails leaves no gap.

| # | Header | Shown when | Body |
|--:|---|---|---|
| 1 | "Mixes" (`home_mixes`), overline "Songs you play, grouped by sound" (`home_mixes_overline`) | `tasteMixes` is not empty: three to five mixes, rebuilt each day once there is enough listening to group; a mix with fewer than four songs still in the library is dropped | Shelf of tiles 148 wide: a mosaic, the mix's name on up to two lines ("Mix: Mira Okafor, Kavya Raman and more" (`home_mix_name_two`), "Mix: Mira Okafor and more" (`home_mix_name_one`), or "Mix 3" (`home_mix_name_numbered`)), "25 songs" (`song_count`). A click plays the mix from its first song in its own order, under its name |
| 2 | "Moods" (`home_moods`), overline "Your songs, sorted by how they feel" (`home_moods_overline`) | `moods` is not empty: today's mix for each mood you picked, in your order, or for every mood when none is picked; a mood needs at least 8 songs | The [mood picks card](#moods) when `askForMoods`, then a shelf of [mood tiles](#moods) |
| 3 | "Recently played" (`home_recently_played`) | `recentTracks` is not empty (the last 12 songs played) | Shelf of song tiles |
| 4 | "On repeat" (`home_on_repeat`) | at least 4 songs: the most played in the last 30 days, up to 20 | Shelf of song tiles |
| 5 | "Haven't heard in a while" (`home_not_lately`) | at least 4 songs: favourites and often-played songs with no play in 60 days or more, up to 20 | Shelf of song tiles |
| 6 | "Newly added" (`home_newly_added`) | at least 4 songs: files that arrived in the last 30 days, newest first, up to 20 | Shelf of song tiles |
| 7 | "Start listening" (`home_start_listening`), overline "Picked at random from your songs" (`home_start_listening_overline`) | `startListening` is not empty: four songs picked at random, picked again after a rescan | Song rows in two columns: see below |
| 8 | "Your folders" (`home_your_folders`) | the library has folder playlists | Shelf of tiles 148 wide: mosaic, the folder's name, "24 songs" (`song_count`). A click pushes the folder playlist |
| 9 | "Albums" (`home_albums`) | the library has albums | Shelf of the 14 albums with most songs, tiles 148 wide: cover, name, artist. A click pushes the album |
| 10 | none: the "More from" block | `spotlight` is set: the artist with most songs who has at least two albums | See below |
| 11 | "Top artists" (`home_top_artists`) | the library has artists | Shelf of the 14 artists with most songs, tiles 112 wide: cookie cover, the name centred under it, no subtitle. A click pushes the artist |

- **Shelf**: the kit's `shelf`: one row of tiles 12 apart, the first at x 120, running on through
  the end margin to the content area's end edge. A shelf that fits does not scroll.
- **Song tile** (`songShelf`): `tile` 112 wide: the song's cover, 8, the title in `tileTitle`, the
  artist in `bodySmall` `onSurfaceVariant`. The song that is playing has its title in `primary`
  with the playing wave (20 × 10) and 6 before it. A click plays the shelf from that song, under
  "Recently played" (`context_recently_played`), "On repeat", "Haven't heard in a while" or "Newly
  added" (the section's own title).
- **Start listening**: two columns, each its own list group, filled top to bottom (songs 1 and 2,
  then 3 and 4), 12 apart, from x 120 to x 1256: 562 wide each at this size. `song_row`s with a 48
  cover, title, artist and a `row_more_button`. A click plays the four from that song, under "Start
  listening" (`context_start_listening`).
- **More from**: the kit's `spotlight`, at most 720 wide from x 120, 28 under the section before
  it.
  - Head: the artist's cookie cover, the overline "More from" (`home_more_from`), the artist's
    name. A click anywhere on the head pushes the artist.
  - Its shelf (inside the block; it does not run to the window's edge): the artist's albums as
    tiles 120 wide: cover, name, the year or "Album" (`home_album_no_year`). A click pushes the
    album.

#### Moods

- **Mood tile** (`MoodTile`): 200 × 108, corners 20, on the `secondaryContainer` of
  `from_art(seed)` for the mix's first song's cover. Padding 16 at the start, 12 on the other sides.
  At the start, a column as tall as the tile's inside: at its top the mood's name ("Chill"
  (`mood_chill`), "Happy", "Energetic", "Focus", "Party", "Melancholy", "Romantic") in
  `browseTitleLarge` with `narrowing_text`, then "25 songs" (`song_count`) in `labelMedium` weight
  500; at its foot the mood's line ("Slow and easy" (`mood_chill_body`) and so on) in `bodySmall`,
  one line with an ellipsis. All three `onSecondaryContainer` of that scheme. At the end, top
  aligned: a 56 mosaic with corners 12. A click pushes the [mood page](#mood-page).
- **Mood picks card** (`MoodPicksCard`), shown while `askForMoods`: there are mood tiles, nothing
  has been picked in Moods and interests, and the card has not been dismissed. At most 720 wide
  from x 120, 12 above the shelf, `surfaceContainerHigh`, corners 28, padding 20 (16 at the bottom).
  "What do you like to listen to?" (`home_moods_prompt_title`) in `titleLarge` weight 500; 4;
  "Pick moods, genres and languages, and the Moods shelf follows them."
  (`home_moods_prompt_body`) in `bodyLarge` `onSurfaceVariant`; 16; a small filled `button`
  "Choose" (`home_moods_prompt_choose`), which pushes Moods and interests (the Settings part), and 8
  after it a small text `button` "Not now" (`home_moods_prompt_dismiss`), which hides the card for
  good.

#### The filters' grids

Ports `FilterGrid`. 16 under the filter, a `tile_grid` across the page (x 120..1256) in
`columns(W − 48, 160, 12)` columns, 12 between columns and 16 between rows, tiles filling their
cell.

| Filter | Tiles | 1280 | 960 | 1600 |
|---|---|---|---|---|
| Albums | the 14 albums with most songs: cover, name, artist | 6 columns of 179.33 | 4 of 195 | 8 of 171.5 |
| Artists | the 14 artists with most songs: cookie cover, name centred | the same | | |
| Folders | every folder playlist: mosaic, name, "24 songs" (`song_count`) | the same | | |

#### At 960 × 640 (content area x 96..960, W 864)

```
y 28   Attic                                                       ⚙
y 104  [✓ All ][ Albums ][ Artists ][ Folders ]        x 120..600
y 160  ┌──┐ ┌─────────┐ ┌─────────┐ ┌──────┐ ┌─┐
       │♥ │ │   260   │ │   260   │ │ 168  │ │ │ 56    covers 200 tall
y 360  │42│ └─────────┘ └─────────┘ └──────┘ └─┘
y 408  └──┘ Paper Lanterns / Mira Okafor, 2025
y 424  ┌──────────────────────────────────────────────────────────┐
       │ Your 2026 so far                                    ▦▦   │   x 120..936
y 518  └──────────────────────────────────────────────────────────┘
y 546  Instant mixes
y 586  (◉ Porch Light     )(◉ Platform Ettu   )(◉ Patang          )   pills 266.67 wide
                                                        (player bar from y 560 with the bar)
```

- The top bar, the filter and the pill are as at 1280; the settings slot ends at x 952.
- Carousel x 192..960: slots 260, 260, 168 and 56 (x 192..452, 460..720, 728..896, 904..960); the
  fifth place is reached by scrolling.
- Recap and Instant mixes are stacked (W under 1000): beside a 328 card the pills would be 144
  wide, which leaves 66 for a title.
- Start listening: two columns of 402 (x 120..522, 534..936).
- "More from": 720 wide (x 120..840). The mood picks card and a folder problem card: 720.
- Grids: 4 columns of 195.

#### At 1600 × 1000 (content area x 96..1600, W 1504)

```
y 28   Attic                                                                                    ⚙
y 104  [✓ All ][ Albums ][ Artists ][ Folders ]        x 120..600
y 160  ┌──┐ ┌────────────┐ ┌────────────┐ ┌────────────┐ ┌────────┐ ┌─┐
       │♥ │ │    362     │ │    362     │ │    362     │ │  234   │ │ │ 56    covers 280 tall
y 440  │  │ └────────────┘ └────────────┘ └────────────┘ └────────┘ └─┘
y 450  │42│ Paper Lanterns
y 488  └──┘ Mira Okafor, 2025
y 504  ┌───────────────────────────┐   Instant mixes                                  y 516
       │ Your 2026 so far     ▦▦   │   (◉ Porch Light    )(◉ Platform Ettu  )(◉ Patang         )  y 556
y 740  └───────────────────────────┘   …three rows, pills 306.67 wide, x 640..1576
       x 120..600
```

- The window is 840 tall or more, so the carousel is 280 tall around a preferred width of 360
  (`HeroOpts { height: 280, preferred_item_width: 360 }`). The pill is 328 tall (y 160..488). The
  carousel is 1408 wide: three slots of 362.06, one of 233.83 and one of 56 (starting at x 192,
  562.06, 932.12, 1302.18 and 1544.01). The caption box is 360 wide.
- Recap card 480 wide (x 120..600, its cap), y 504..740 with nine mixes. Mixes' header at x 640,
  pills x 640..1576.
- Start listening: two columns of 722 (x 120..842, 854..1576).
- "More from" and the cards stay 720 wide. Shelves show more tiles.
- Grids: 8 columns of 171.5.
- The settings slot ends at x 1592.

#### States

- **No library yet, scanning**: the top bar, then the [scan block](#the-scan-block). No filter.
- **Empty**: the top bar (never scrolled), no filter, one of the [empty states](#empty-states).
- **A folder problem with music present**: the [card](#a-folder-problem-while-there-is-still-music)
  first under All.
- **Filter**: remembered while the app runs; All at launch.
- **Playing**: the playing song's tile on a song shelf and its row under Start listening take the
  current state; an instant mix pill takes `secondaryContainer` while its radio plays. Nothing else
  on Home marks what is playing.
- **Recap still loading**: the card is absent and the mixes take the page's width; when it loads,
  the row re-forms without animation.

#### Interaction

- **Scroll**: the page scrolls vertically under the pointer; the top bar stays. Over the first 48
  of scroll the bar shrinks from 72 to 64 and its title from `rootTitle` to `titleLargeEmphasized`
  (weight 700, tracking to 0); past half of that it takes `surfaceContainer`, which also fills the
  title strip above the content area, fading on `DEFAULT_EFFECTS`. The filter is not sticky.
- **Shelves and the carousel** move sideways as the kit says ([Shelf](#shelf),
  [Hero carousel](#hero-carousel)): a horizontal wheel or trackpad gesture, shift + wheel, a drag,
  and the kit's `scroll_buttons` while the pointer is over them. A vertical wheel over a shelf
  scrolls the page.
- **Hover, focus, pressed**: each kit component draws its own layer (a tile's art, a carousel
  slot, the Favourites pill, the Recap card, a pill, the "More from" head). The pieces this section
  owns: a mood tile takes the layer in the `onSecondaryContainer` of its own scheme, over the
  whole tile; the mood picks card and a folder problem card take none themselves, only their
  buttons do.
- **Right click**: on an instant mix pill, a song tile or a Start listening row, the
  [song menu](#song-menu) for that song; the row's more button opens the same menu. Android's
  swipe to queue on a Start listening row is not ported: "Add to queue" is in the menu. Covers in
  the carousel, the Favourites pill, the Recap card, mix, mood, album, artist and folder tiles have
  no menu, as on Android.
- **Keyboard**: focus order is the settings button, the filter, then the page top to bottom and
  start to end: the pill, the carousel, the Recap card, the mixes, each section. A shelf, the
  filter, the carousel and the grid of pills are one Tab stop each, with the arrow keys moving
  inside and bringing the focused item into view. Enter activates; on the filter it selects the
  focused segment. The menu key or ⇧F10 opens the song menu where a right click would.
- **Clicking Home in the rail** while Home is showing scrolls the page to the top.
- **Drops**: only the window-wide ones (folders, audio files).

#### Drawing notes for egui

- Nothing on Home is drawn outside the kit except the mood tile and the two cards, which are plain
  rounded rects with text and a `mosaic`.
- A mood tile is drawn inside `from_art(seed)`, like a `browse_tile`. Its name uses the narrow font
  instances through `narrowing_text`.
- The page is a virtual list of rows of known heights (the filter, the carousel, the Recap row, a
  header, a shelf, a line of Start listening cells, a grid row), so only what is on screen is laid
  out. Each shelf keeps its own horizontal offset by id.
- The Recap row's height is the taller of the mixes' column and the card's own content plus 16;
  work both out before drawing either.

### Search

Ports `ui/expressive/ExpressiveSearch.kt` · `ExpressiveSearch`, `Browse`, `tonalTiles`, `Results`
(model `ui/model/SearchModel.kt` · `SearchState`, `SearchResults`, `BrowseTile`, `SearchActions`;
desktop `SearchModel`, `attic_app::screens::search`), with the field `Navigation.kt` · `SearchField`
and the tile `Tiles.kt` · `BrowseTile`.

A field over the whole library. With no text the page is Browse: folders, moods and genres as
tonal tiles, and the biggest albums. With text it is the matches: what you open first, then the
songs you play.

#### Layout at 1280 × 800

```
y 28   Search                                                                       ⚙
y 100  (🔍 Search your music                                  )      x 120..840, 56 tall
y 184  Browse
y 224  ┌English    ▦┐┌Tamil      ▦┐┌Hindi      ▦┐┌Español    ▦┐┌Late Night ▦┐     88 tall
       └24 songs────┘└16 songs───┘└13 songs───┘└5 songs────┘└11 songs───┘
       Moods
       ┌Chill      ▦┐┌Happy      ▦┐ …
       Genres
       ┌Indie      ▦┐ …
       Albums
       ▢ ▢ ▢ ▢ ▢ ▢ ▢ ▢     tiles 120 wide
```

**Top bar.** `root_app_bar("Search" (`search_title`), scrolled)`, y 28..100, title at x 120, with no
actions: Settings is in the rail.

**The field**, directly under the bar: the kit's `search_field(query, "Search your music"
(`search_placeholder`), SearchLead::Glyph)`, x 120..840 (at most 720 wide), y 100..156. It does not
scroll with the page. `SearchLead::Back`, Android's docked form, is never used on desktop. Its
clear button's tooltip is "Clear search" (`search_clear_cd`).

**Browse**, while the text is empty or only spaces. One vertical list from under the field, content
x 120..1256, end padding 24 (104 with the bar):

1. `section_header` "Browse" (`search_browse`): title at x 120, y 184..212.
2. **Folder tiles**: every folder playlist, in the library's order, as `browse_tile`s in
   `columns(W − 48, 180, 8)` columns (6 here, each 182.67 wide), 8 between columns and rows, from
   y 224.
3. When any mood has a mix today: a small label "Moods" (`search_moods`) in `button` style,
   `onSurfaceVariant`, at x 124, 20 above and 8 below; then a tile for each mood with a mix, in the
   moods' fixed order (Chill, Happy, Energetic, Focus, Party, Melancholy, Romantic), picked or not.
4. When there are genres: the small label "Genres" (`search_genres`); then a tile for every genre,
   the one with most songs first. A genre is listed once it has 5 songs.
5. When there are albums: the small label "Albums" (`home_albums`); then a shelf of the eight
   albums with most songs, tiles 120 wide (cover, name, artist), running to the content area's end
   edge like Home's shelves.

A `browse_tile` here is the large one: 88 tall, corners 20, on the `secondaryContainer` of
`from_art(seed)` for its first song's cover; 16 at the start, 12 at the end. The name in
`browseTitleLarge` with `narrowing_text`, `onSecondaryContainer`; 2 under it "24 songs"
(`song_count`) in `labelMedium` weight 500, `onSurfaceVariant` of that scheme; 8; a 64 mosaic with
corners 16 at the end (the kit's `browse_tile` with a subtitle). A click pushes the folder playlist,
the [mood page](#mood-page) or the [genre page](#genre-page).

**Results**, while the text has anything but spaces. The list starts 12 under the field. Matching
ignores case and accents, and names that start with the text rank first.

1. **What you open**, as `collection_row`s (72 tall, a 56 lead) in `columns(W − 48, 360, 12)`
   columns (3 here, each 370.67 wide: x 120..490.67, 502.67..873.33, 885.33..1256), 12 apart, each
   column its own list group, filled top to bottom. In this order:

   | Kind | At most | Lead | Subtitle | A click pushes |
   |---|--:|---|---|---|
   | Artists | 5 | cookie cover | "Artist" (`search_result_artist`) | the artist |
   | Albums | 10 | cover | "Album, Mira Okafor" (`search_result_album`) | the album |
   | Folder playlists | all | mosaic | "Playlist" (`search_result_playlist`) | the folder playlist |
   | Moods | 3 | mosaic of the mix | "Mood" (`search_result_mood`) | the mood page |
   | Genres | 3 | mosaic | "Genre" (`search_result_genre`) | the genre page |

2. When songs match: a `list_label` "Songs" (`library_filter_songs`), at x 136, 20 above and 8
   below; then every matching song as a `song_row` (48 cover, title, artist, `row_more_button`) in
   the same columns. A click plays the matching songs from that one, under "Search results"
   (`context_search_results`).

A single row (one collection, or one song) takes the first column's width, not the page's.

#### At 960 × 640 and 1600 × 1000

| | 960 × 640 (W 864) | 1280 × 800 (W 1184) | 1600 × 1000 (W 1504) |
|---|---|---|---|
| Field | x 120..840 | x 120..840 | x 120..840 |
| Browse tiles | 4 columns of 198 | 6 of 182.67 | 7 of 201.14 |
| Result columns | 2 of 402 | 3 of 370.67 | 3 of 477.33 |
| Settings slot ends at | x 952 | x 1272 | x 1592 |

Nothing else changes; the album shelf shows more tiles.

#### States

- **No results** (`results.isEmpty`): under the field, `empty_state` with the square art and
  `search_off`: "No results for “lantrens”" (`search_no_results_title`), "Check the spelling, or try
  fewer words." (`search_no_results_body`). No action.
- **Empty library, or no library yet**: the [empty state](#empty-states) or the
  [scan block](#the-scan-block) under the field in place of Browse.
- **Playing**: the current song's row in the results takes the kit's current row.
- **Recent searches**: the model keeps none and neither does desktop. The text is kept while the
  app runs, so coming back to Search shows the same results.
- Results are worked out again on every change of the text, off the UI thread; the list keeps its
  last results until the new ones arrive, so typing never blanks it.

#### Interaction

- ⌘F from anywhere selects Search, focuses the field and selects its text. ⌘2 and the rail select
  Search without moving focus to the field. A click in the field focuses it.
- Esc in the field: with text, clears it (Browse returns); with none, leaves the field. The clear
  button clears and keeps focus.
- Enter (the field's `submitted`) or the down arrow in the field moves focus to the first result,
  or the first Browse tile. Up from the first row returns to the field.
- Focus order: settings, the field, its clear button, then the page; arrows as on Home.
- Scroll: the page scrolls under the pointer; the bar shrinks and takes `surfaceContainer` as on
  Home; the field stays under it on `surface`.
- Right click on a song row: the [song menu](#song-menu). "Add to queue" there stands in for
  Android's swipe. Collection rows and Browse tiles have no menu.
- Hover, focus and pressed layers are the kit components' own.
- Drops: only the window-wide ones.

### Genre page

Ports `ui/expressive/ExpressiveCollections.kt` · `ExpressiveGenre`, opened by
`ui/CollectionScreens.kt` · `GenreScreen` (model `ui/model/CollectionModels.kt` · `GenreState`,
`GenreActions`; the genres come from `data/Genres.kt`). Desktop: `GenreModel`,
`attic_app::screens::genre`, filling the frame of
[Collections: the shared layout](#collections-the-shared-layout).

Every song of one genre, gathered from across the library. It opens from a Browse tile or a search
result and is pushed on the Search stack. It is always its own screen in two panes, never beside
the Library's list.

What the shared frame is given:

| Part | Genre |
|---|---|
| Seed | the first song's cover |
| Art | a mosaic of covers from four different albums (one cover with fewer) |
| Title | the genre's name, in the spelling most of its songs use |
| Byline | none |
| Meta lines | "Genre, from tags and analysis" (`genre_subtitle`); "42 songs, 2 hr 38 min" (`songs_and_duration` over `song_count` and `duration_hours_minutes` or `duration_minutes`) |
| Buttons on the card | Play, Shuffle, **Radio** |
| Bar actions (end pane, own screen) | **Add to playlist** |

- **Radio** takes add to playlist's place on the card: `icon_button`, tonal, medium (56 × 56),
  symbol `sensors`, tooltip "Start radio from Indie" (`collection_radio_cd`).
  - It finds the middle of the genre's sound from its analysed songs, plays the song nearest to it
    as a new queue under "Radio · Indie" (`context_radio`), and radio keeps choosing songs near
    that middle.
  - With none of its songs analysed yet it changes nothing and shows the snackbar "Radio can start
    from this genre once its songs are analysed" (`message_genre_radio_unanalysed`).
- **Add to playlist** moves to the bar above the songs: `icon_button(playlist_add)`, tooltip "Add
  Indie to a playlist" (`collection_add_to_playlist_cd`), ending 12 before the pane's end. It opens
  the Add to playlist dialog for every song of the genre.
- Play and Shuffle are the frame's: Play starts the genre from its first song unshuffled under the
  genre's name, or pauses and resumes it; Shuffle starts it shuffled.

**End pane**, under the bar:

1. When the genre has albums: `section_header` "Albums" (`artist_albums`), then a `tile_grid` of
   them (cover, name, the album's artist), in the frame's tile columns. An album is listed when at
   least two of its songs are in the genre and they are at least half of the album; the album with
   most songs in the genre comes first, ties by name. A click pushes the album.
2. Then `section_header` "Songs" (`library_filter_songs`). With no albums there is no header and
   the songs start 8 under the bar.
3. Every song of the genre, in the library's order, as the frame's song rows (48 cover, title,
   artist, more button), in the frame's row columns. A genre has at least 5 songs and no upper
   limit. A click plays the genre from that song.

| | 960 × 640 | 1280 × 800 | 1600 × 1000 |
|---|---|---|---|
| Start pane, card, cover | 320, 280, 248 (less on this short window, by cover-to-fit) | 360, 320, 288 | 360, 320, 288 |
| Album tiles | 3 columns of 162.67 | 4 of 189 | 6 of 175.33 |
| Song rows | 1 column of 512 | 2 of 390 | 3 of 362.67 |

States:

- **Genres not built yet** (`loading`: the list of genres is still being worked out, as it is
  right after launch): the page is `surface` with its bar and back button and nothing else. After
  400 ms a `loading_indicator` (48) is centred in the content area. Android draws nothing at all
  here, not even back.
- **Gone** (the genre no longer has 5 songs): [a missing collection](#a-missing-collection) with
  the glyph `queue_music`, the title "This genre is gone" (`collection_genre_gone`) and its usual
  body and Back button.
- **Playing**: the frame's (Play reads Pause and squares off, the current row is marked).

Interaction is the frame's. Right click on a song row opens the [song menu](#song-menu); album
tiles have no menu.

### Mood page

Ports `ui/expressive/ExpressiveMoods.kt` · `ExpressiveMood`, opened by `ui/MoodScreens.kt` ·
`MoodScreen` (model `ui/model/MoodModels.kt` · `MoodState`, `MoodActions`, `MoodTile`; the mixes
come from `home/MoodMixes.kt`). Desktop: `MoodModel`, `attic_app::screens::mood`, in the same
shared frame.

One mood's mix for today: the songs whose sound fits the mood, weighted by what you picked in
Moods and interests and what you play. It opens from a mood tile on Home, a Browse tile or a search
result, pushed on that destination's stack. Always its own screen in two panes.

| Part | Mood |
|---|---|
| Seed | the mix's first song's cover |
| Art | a mosaic of the mix's covers from different albums |
| Title | the mood's name: "Chill" (`mood_chill`), "Happy" (`mood_happy`), "Energetic" (`mood_energetic`), "Focus" (`mood_focus`), "Party" (`mood_party`), "Melancholy" (`mood_melancholy`), "Romantic" (`mood_romantic`) |
| Byline | none |
| Meta lines | "Mood mix · 25 songs, 1 hr 38 min" (`mood_kind` over `songs_and_duration`); "Picked from how your songs sound and what you play. New each day." (`mood_note`), which wraps to two lines in the card |
| Buttons on the card | Play, Shuffle, **Mood radio** |
| Bar actions | none: there is no add to playlist, because the mix is new each day |

- **Play** plays the mix from its first song in its own order, under "Chill mood mix"
  (`mood_context`), or pauses and resumes it. **Shuffle** plays it shuffled. A click on a row plays
  the mix from that song. In each case radio is told the mood, so when the mix ends Autoplay
  carries on with songs of that mood.
- **Mood radio**: `icon_button`, tonal, medium, symbol `sensors`, tooltip "Mood radio"
  (`mood_radio`).
  - It plays the fitting song nearest the middle of today's mix as a new queue under "Radio ·
    Chill" (`context_radio`), and radio then picks only songs that fit the mood.
  - Before songs have mood scores it changes nothing and shows the snackbar "Mood radio can start
    once songs have been analysed" (`message_mood_radio_unanalysed`).
- **End pane**: the back bar, 8, then the mix's songs in play order as the frame's song rows. A mix
  has 8 to 25 songs. No section headers, no albums.
- Changing what the mixes follow is done in Moods and interests (the Settings part); this page has
  no link to it.

| | 960 × 640 | 1280 × 800 | 1600 × 1000 |
|---|---|---|---|
| Start pane, card, cover | 320, 280, and the cover cover-to-fit leaves: the note's second line adds 20 to `rest`, so about 224 with the bar when Play takes its own row | 360, 320, 288 | 360, 320, 288 |
| Song rows | 1 column of 512 | 2 of 390 | 3 of 362.67 |

States:

- **Mixes not built yet** (`loading`: opened from Search right after launch): the bar with back,
  and after 400 ms the centred `loading_indicator`, as on the genre page. The model asks for the
  mixes to be built.
- **No mix today** (fewer than 8 songs fit, or songs are not analysed yet):
  [a missing collection](#a-missing-collection) with the glyph `queue_music`, the title "This mood
  has no mix today" (`mood_gone`), the body "Not enough of your songs fit this mood today. Mixes
  are made again each day and as more songs are analysed." (`desktop_mood_gone_body`) and the Back
  button.
- **Playing**: the frame's. The mix counts as playing while the queue's context is "Chill mood mix".

Interaction is the frame's. Right click on a song row opens the [song menu](#song-menu).

### Library

Ports `ui/expressive/ExpressiveLibrary.kt` · `ExpressiveLibrary` and `ui/LibraryPanes.kt` ·
`LibraryListDetail`, chosen in `ui/LibraryScreen.kt` · `LibraryScreen` (model
`ui/model/LibraryModel.kt` · `LibraryState`, `LibraryActions`; desktop `LibraryModel`,
`attic_app::screens::library`).

Everything in the library by kind: Favourites, playlists and folder playlists, artists, albums, and
under one filter every song. At 1280 and 1600 the list sits in a 400 pane with the item it opened
beside it; at 960 the list has the whole content area and items open as their own screens.

#### Parts, in every layout

**Top bar.** `root_app_bar("Library" (`library_title`), scrolled)`, 72 tall, 64 once scrolled, title
24 from the pane's start in `rootTitle` ("the pane" is the list pane, or the content area when the
list is alone). Its actions sit in 48 × 48 slots, the last ending 8 before the pane's end:

| Slot | Component | Tooltip | Does |
|---|---|---|---|
| 1 | `icon_button`, symbol `search` | "Search your library ⌘F" (`library_search_cd`) | Selects the Search destination and focuses its field |
| 2 | `toggle_button`, symbol `grid_view`, checked while the grid shows | off: "Show as grid" (`library_show_grid_cd`); on: "Show as list" (`library_show_list_cd`) | `toggleGrid`. Off: round, no container, glyph `onSurfaceVariant`. On: `primary` fill, corners 12, glyph filled in `onPrimary`. Under the Songs filter it is disabled (glyph at 38%) and drawn off, whatever `grid` holds |

**Filter chips.** A `chip_row` under the bar: a band 60 tall (the chips' 48 row, then 12), chips 32
tall and centred in the row, the first 24 from the pane's start, 8 apart. The `filter_chip`s, in
this order, from `LibraryFilter`:

| Chip | String | `LibraryFilter` | Lists |
|---|---|---|---|
| Playlists | `library_filter_playlists` | `Playlists` | Favourites, then playlists (newest created first), then folder playlists (by name) |
| Albums | `library_filter_albums` | `Albums` | Every album, the ones holding recently played songs first, the rest in library order |
| Artists | `library_filter_artists` | `Artists` | Every artist, in the same "recents" order |
| Songs | `library_filter_songs` | `Downloaded` | Every song, in the chosen sort |

There is no Folders chip: folder playlists are listed with the playlists. A chip that is on is
`secondaryContainer` with an 18 `check` before its label, both `onSecondaryContainer`, no border; off
it has a 1 pt `outlineVariant` border and an `onSurfaceVariant` label (`labelLarge`). Clicking a chip
turns it on and the others off; clicking the one that is on clears the filter (`toggleFilter`). With
no filter the list is every kind in sections (below). The four chips need 372 with one of them on,
which is why the list pane is 400; if a translation makes them wider the row scrolls sideways.

**Bar and chips when scrolled.** `scrolled` is the list's (or grid's) offset from its top over the
first 48 pt, 0 to 1 (Android reads 120 px, which is 48 dp on the tablet). As it rises the title
shrinks from `rootTitle` to `titleLargeEmphasized` and the bar from 72 to 64. Past 0.5 the bar and
the chip band both take `surfaceContainer` on `DEFAULT_EFFECTS`; the fill covers the title strip
above the bar too, as it runs under the status bar on Android. The bar and the chips never scroll
away.

**Rows (list view).** `collection_row`s in groups (`group_items`): 72 tall, 12 before a 56 lead, 12,
title in `rowTitle` over subtitle in `bodyMedium` `onSurfaceVariant`, 12 after. No trailing control.

| Kind | Lead (56) | Title | Subtitle |
|---|---|---|---|
| Favourites | `favourites_art` | "Favourites" (`favourites`) | "Playlist, 42 songs" (`library_playlist_subtitle`), counting only liked songs whose files are in the library |
| Playlist | `mosaic` of its songs' covers, one per album | its name | `library_playlist_subtitle`, counting only songs in the library |
| Folder playlist | `mosaic` | the folder's name | `library_playlist_subtitle` |
| Artist | `artist_cover` (the cookie) of the artist's first song | name | "Artist" (`library_artist_subtitle`) |
| Album | `cover` of its first song | name | "Album, Mira Okafor" (`library_album_subtitle`) |

Counts are formatted with digit grouping ("1,204").

With no filter the list has these sections. A section's label is a `list_label` (`button` style,
`onSurfaceVariant`, 20 above, 8 below, 16 in from the rows' start edge):

1. No label: Favourites, playlists, folder playlists.
2. "Artists" (`library_filter_artists`): the first 40 artists in recents order (`TOP_ARTISTS`).
3. "Albums" (`library_filter_albums`): every album.

Sections with nothing in them are left out. Under Playlists, Albums or Artists the list is that one
group with no label.

**Grid view.** The same sections as `tile`s in cells at least 160 wide: side margins 24, 12 between
columns, 16 between rows. A tile is the lead's art filling the cell's width as a square, 8, the title
in `tileTitle` on one line, the subtitle in `bodySmall` `onSurfaceVariant` on one line; an artist's
tile is the cookie with both lines centred. Section labels span the grid: `button` style in
`onSurfaceVariant`, 4 from the start, 4 above (the 16 row gap follows). The grid does not apply to
the Songs filter.

**Songs filter.** One page across the whole content area, in every layout:

1. "Shuffle all songs" (`library_shuffle_all_cd`): `button`, filled, medium (56 tall), leading
   `shuffle`, as wide as the page less the 24 margins, 4 under the chip band. Plays every song
   shuffled, as "All songs" (`context_all_songs`).
2. A row 12 under it, 8 above the songs: the count "68 songs" (`song_count`) in `button` style
   `onSurfaceVariant`, 40 from the content area's start; at the end, 24 from the edge, the sort
   `split_button` (40 tall): its action half reads the current sort with a leading `sort` glyph, its
   menu half is `keyboard_arrow_down` with the tooltip "Sort songs by" (`library_sort_menu_cd`).
3. Every song as `song_row(lead: Cover)` with the artist as subtitle and a `row_more_button`, in
   columns at least 360 wide, each column its own group, filled top to bottom
   (`column_group_items`). A click plays all songs from that one, in the list's order, as "All songs".

**Sorting.** Only the Songs filter sorts. `SongSort`:

| Sort | String | Order |
|---|---|---|
| Title | `library_sort_title` | the library's own order (by title) |
| Artist | `library_sort_artist` | artist name, case ignored; a stable sort, so title order within an artist |
| Recently added | `library_sort_recently_added` | the date added, newest first |

Clicking the action half steps Title, Artist, Recently added, Title (`cycleSort`). The menu half
opens a `menu` under the button, its end edge on the button's end edge, with the sorts as
`menu_item`s; the current one has a leading `check`, the others keep the symbol's space
(`setSort`). Albums and artists are always in recents order and have no sort control. The filter,
the sort and the grid toggle start at none, Title and list each time the app starts.

**New playlist.** `extended_fab("New playlist" (`playlist_picker_new`), symbol `add`)`:
`primaryContainer`, 56 tall, corners 16, Elevation level 3, the glyph 16 from its start, 12, the
label in `fabLabel`, 20 after. It sits at the bottom end of the list pane, 12 above the player bar
(12 above the window's bottom edge with no bar), and is shown only with no filter or the Playlists
filter; it scales and fades in and out on `FAST_SPATIAL` and `FAST_EFFECTS` when that changes. While
`scrolled` is 0.5 or more it shrinks to a 56 × 56 button holding the glyph, and then has the tooltip
"New playlist ⌘N". While it is shown the list pads its end by 72 more. It opens the
[playlist name dialog](#playlist-name-dialog) titled "Name this playlist"
(`dialog_name_playlist_title`). File › New Playlist… (⌘N) opens the same dialog from any screen.

#### 1280 × 800: list and detail

Content area 1184, so the list pane is x 96 to 496 and the detail pane x 496 to 1280 (784).

```
x 96                        496                                            1280
y 28  ┌─ list pane 400 ────────┬─ detail pane 784 ─────────────────────────────┐
      │ Library       ⌕ ▦ ⚙  │ ┌ card 296 ─────┐                              │
y 100 │ [Playlists][✓ Albums]… │ │ cover 264     │  1  Lights Over the Water ⋮ │
y 160 │ ▣ Paper Lanterns       │ │               │  2  Porch Light           ⋮ │
      │   Album, Mira Okafor   │ │ Paper Lanterns│  3  Moth Letters          ⋮ │
      │ ▣ Iravu Rail           │ │ ◍ Mira Okafor │  …                          │
      │ ▣ Weather Report       │ │ ▶ Play  ⤮  ⊕ │  8 songs, 30 min            │
      │ …                      │ └───────────────┘                              │
y 720 ├────────────────────────┴───────────────────────────────────────────────┤
      │ player bar 80                                                           │
y 800 └─────────────────────────────────────────────────────────────────────────┘
```

List pane:

- Bar y 28 to 100: title at x 120; action slots x 344 to 392, 392 to 440, 440 to 488.
- Chip band y 100 to 160: chips at y 108 to 140, the first at x 120.
- The list starts at y 160 and scrolls under the player bar. One column: cells x 120 to 480 (360
  wide). The pane has no end margin of its own; the 16 the cells carry is the gap to the detail.
- Grid view in the pane: two columns of 170 (x 120 to 290 and 302 to 472).
- The button's end edge is at x 480, its bottom at y 708 with the bar, 788 without.

Selection:

- The list always has one item open. On arrival, and after a filter change, it is the item last open
  under that filter in this run of the app, or else the first item in the list (Favourites with no
  filter or under Playlists). If the open item leaves the list (a playlist deleted, an album gone
  after a rescan), the first item opens.
- Clicking a row or tile opens it in the detail pane. Nothing is pushed and there is no back button.
- The open row: `secondaryContainer` fill inside its group cell, with its title and its subtitle in
  `onSecondaryContainer`, as the playing song's row has them (the kit's decision, for contrast on
  the fixed scheme). Its hover and focus layers are `onSecondaryContainer`.
- The open tile in grid view sits on a `secondaryContainer` bed that reaches 6 past the tile on every
  side, corners 24; its title and subtitle are `onSecondaryContainer`.
- The detail is built fresh for each item, so its scroll position and reorder mode do not carry over.
- The Songs filter has nothing to open: the detail pane goes and the list takes all 1184, in three
  columns of 370.67 (x 120, 502.67, 885.33). The top bar and chip band then span the content area,
  actions ending at x 1272.
- If a filter lists nothing (Albums or Artists in an empty library), the list takes the whole width
  too, and is empty.

Detail pane: the collection screen for the open item ([Collections](#collections-the-shared-layout))
told that it is beside the list (`detail = true`). At 784 it is two panes: header card x 504 to 800,
its top at y 36; songs in one column, cells x 824 to 1256, the first at y 36. Anything opened from
inside the detail (an album's artist, an artist's album) is pushed over the whole content area as
its own screen with a back button.

#### 960 × 640: the list alone

Content area 864, under 1000, so there is no detail pane.

- Bar x 96 to 960: title at x 120, action slots ending at x 952. Chips from x 120.
- Rows in two columns of 402 (x 120 to 522, 534 to 936), each section's rows split across them: the
  first `ceil(n / 2)` in the first column. Each column is its own group, with its own outer corners.
  A section label spans both. A section with one item is one cell across the full 816
  (`columnGroupItems` falls back to a plain group for a single item).
- Grid view: four columns of 195.
- Songs filter: two columns of 402.
- The button's end edge is at x 936, its bottom at y 548 with the bar, 628 without.
- Clicking an item pushes its collection screen (pane 864: two panes, start pane 320).
- Resizing across the breakpoint (window 1096 wide) keeps the filter, the sort, the grid toggle and
  the list's scroll position. Going narrower drops the detail pane and pushes nothing; going wider
  opens the remembered or first item.

#### 1600 × 1000: list and detail

Content area 1504. The list pane is as at 1280. The detail pane is x 496 to 1600 (1104), which is
1000 or more, so its start pane is 360: header card x 504 to 840 (cover 304), songs in one column,
cells x 864 to 1576 (712 wide; a second column would need 732). An artist's albums take four columns
of 169. Under the Songs filter: three columns of 477.33.

#### States

- **No songs.** The Library has no empty state of its own on Android and none here: with no filter
  it lists Favourites ("Playlist, 0 songs") and any playlists; Albums and Artists are empty lists;
  Songs is the shuffle button (which does nothing), "0 songs" and the sort button. The empty library
  is explained on Home.
- **Scanning.** The list shows the library as it stands and changes when the scan finishes.
- **Playing.** Under Songs the current song's row is the kit's current row (`secondaryContainer`,
  `rowTitleCurrent`, the wave over its cover; title, second line and wave in
  `onSecondaryContainer`). Collection rows do not mark what is playing.

#### Interaction

- Focus order: bar actions, chips, rows or tiles, the New playlist button, then the detail pane
  (header buttons, then its list). Up and down move through rows across sections; in the grid the four
  arrows move by cell. Enter opens the focused row (in list and detail, selects it; focus stays in the
  list). Left and right move between chips; Enter or Space toggles one.
- Right click: on a song row, the [song menu](#song-menu). On a collection row or tile, nothing:
  Android has no menu for an album, artist or playlist in the Library.
- Scroll: each pane scrolls by itself under the pointer. The list pane's bar and chips stay.
- Swipe to queue on a song row is not ported; "Add to queue" is in the song menu.
- Drops: only the window-wide ones (folders, audio files).

### Collections: the shared layout

Ports `ui/expressive/ExpressiveCollections.kt` · `CollectionFrame`, `HeaderParts`, `CollectionBar`,
`HeaderTitle`, `songRows`, `AlbumShelf`, and `ui/expressive/ExpressiveCollectionPanes.kt` ·
`CollectionPanes`, `TwoPanes`, `HeaderRowColumn`, `HeaderActions`, `PlayFirstRow`, with
`ui/adaptive/CoverToFit.kt` · `CoverToFit`. The screens are chosen in `ui/CollectionScreens.kt`
(models in `ui/model/CollectionModels.kt`; the play controls are `PlayControlsState` and
`PlayControlsActions`, built by `playControls`). Desktop: `attic_app::screens::collection` holds
the frame; `album`, `artist`, `playlist`, `folder` and `favourites` fill it in.

An album, artist, playlist, folder playlist and Favourites share one frame: a header card on the
cover's scheme, and the songs on the app scheme. Genre and mood pages (another part of this
document) reuse the frame, with radio in place of add to playlist.

A collection lays itself out for the pane it is given: the content area as its own screen, or the
Library's detail pane.

| Pane | Layout | Where it happens |
|---|---|---|
| 760 or wider | Two panes | Every collection as its own screen (the content area is never under 864); the detail pane when the window is 1256 or wider |
| 600 to 759 | One column, the header as a row | Only the Library's detail pane, in windows 1096 to 1255 wide |
| under 600 | The phone's stacked layout | Never on desktop |

#### Two panes

`start` is 360 when the pane is 1000 or wider, else 320. `lead` is 24 as the collection's own screen
and 8 beside the Library's list. `H` is the pane's height (the window's less the title strip).

```
own screen at 1280 × 800 (pane x 96..1280)

x 96  120            440 456 464                                   1256 1280
y 28   ┌──────────────┐   ←                                         ⋮  (bar, 64)
y 36   │ ┌──────────┐ │
       │ │ cover    │ │  y 100 ┌───────────────────┐ ┌───────────────────┐
       │ │ 288      │ │        │ 1 Lights Over t… ⋮│ │ 5 Salt in the R… ⋮│
       │ └──────────┘ │        │ 2 Porch Light    ⋮│ │ 6 Paper Lanterns ⋮│
       │ Paper Lanterns        │ 3 Moth Letters   ⋮│ │ 7 Small Hours, … ⋮│
       │ ◍ Mira Okafor│        │ 4 Second Bus Ho… ⋮│ │ 8 Coming Back S… ⋮│
       │ Album • 2025 │        └───────────────────┘ └───────────────────┘
       │ 8 songs, 30 min         8 songs, 30 min
       │ [▶ Play   ][⤮][⊕]│
       └──────────────┘
```

**Start pane** (`start` wide, full height). The card is inset `lead` from the pane's start, 16
from the start pane's end, 8 under the title strip, and ends at least 8 above the player bar (8
above the window's bottom edge with no bar). So the card is `start − lead − 16` wide: 320 or 280 as
its own screen, 336 or 296 beside the list.

- The card: `from_art(seed)`'s `surfaceContainer`, corners 32, padding 16, as tall as its content,
  top-aligned. No shadow. It does not scroll with the songs.
- Inside, top to bottom: the cover; 16; the texts; 16; the buttons.
- **Cover**: a square as wide as the card's inside (288, 248, 304 or 264), `cover_radius` by size.
  It is the collection's art: `cover`, `artist_cover`, `mosaic` or `favourites_art`.
- **Cover to fit** (`CoverToFit`): the cover shrinks when the window is too short for it. Lay the
  texts and buttons out first and call their height with the two 16 gaps `rest`. Then
  `cover = clamp(H − 8 − below − 32 − rest, 120, card inside width)`, where `below` is 88 with the
  bar and 8 without. A cover narrower than the card is centred. If even 120 does not fit, the card
  keeps the 120 cover and scrolls inside its pane. Example: an album with a one-line title has
  `rest` of about 214 (278 when Play takes its own row). At 1280 × 800 the cover is always the full
  288. At 960 × 640 the 280 card leaves Play 120, less than "Pause" needs, so Play is on its own
  row and, with the bar, the cover is 206.
- **Texts**, start-aligned, the card's inside width:
  - The title in `collectionTitle` (`artistTitle` for an artist), `onSurface`: one line at width
    100 if it fits, else the 75 instance, wrapping to at most three lines and then an ellipsis
    (`HeaderTitle`).
  - The byline, when the kind has one (an album), 10 under the title.
  - Each meta line in `bodyMedium` `onSurfaceVariant`, 6 above it.
- **Buttons** (`HeaderActions`), 8 apart, all 56 tall:
  - Play: `button`, filled, medium, leading `play_arrow` (filled), label "Play" (`play`). While this
    collection is what is playing: `pause` and "Pause" (`pause`), and the button squares off to
    corners 16 on `FAST_SPATIAL`.
  - Shuffle: `toggle_button`, medium (56 × 56), symbol `shuffle`, tonal while off
    (`secondaryContainer`, `onSecondaryContainer`); on, `primary` with corners 16 and the glyph
    filled. Tooltip "Shuffle Paper Lanterns" (`collection_shuffle_cd`).
  - Add: `icon_button`, tonal, medium (56 × 56), symbol `playlist_add`. Tooltip "Add Paper Lanterns
    to a playlist" (`collection_add_to_playlist_cd`).
  - Beside the Library's list, a playlist's or Favourites' menu button (`more_vert`, in a 48 slot)
    comes last.
  - Play takes the width the others leave. If that is less than Play needs for the wider of "Play"
    and "Pause", Play takes the full width on a row of its own and the others sit under it, 8 below,
    from the start (`PlayFirstRow`).
- **Empty collection** (`controls.enabled` false): each button is drawn at 38% and does nothing.

**End pane** (the rest of the width). Its group cells run from 8 after the start pane to 24 before
the pane's end, so 24 separates the card from the rows.

- As its own screen: a `detail_app_bar` 64 tall with no title and a transparent ground. Back
  (`arrow_back`, tooltip "Back ⌘[" (`back`)) is in a 48 slot starting 12 before the cells' start
  edge, so its glyph lines up with the rows; the kind's actions end 12 before the pane's end. The
  list starts under the bar; each kind says what its first item is.
- Beside the Library's list: no bar. The list starts 8 under the title strip, level with the card.
- The list scrolls under the player bar and pads its end by 24 (104 with the bar).
- Song rows sit in columns at least 360 wide, 12 apart, each its own group, filled top to bottom:
  `columns(pane − start − 32, 360, 12)`. Tile grids take `columns(pane − start − 32, 160, 12)`.
  A list of one song is one row across the full width.

| Where | Pane | `start` | Card / cover | Row columns | Tile columns |
|---|--:|--:|---|---|---|
| Own screen, 960 × 640 | 864 | 320 | 280 / 248 | 1 of 512 | 3 of 162.67 |
| Own screen, 1280 × 800 | 1184 | 360 | 320 / 288 | 2 of 390 | 4 of 189 |
| Own screen, 1600 × 1000 | 1504 | 360 | 320 / 288 | 3 of 362.67 | 6 of 175.33 |
| Library detail, 1280 × 800 | 784 | 320 | 296 / 264 | 1 of 432 | 2 of 210 |
| Library detail, 1600 × 1000 | 1104 | 360 | 336 / 304 | 1 of 712 | 4 of 169 |

Own screen x positions: card from x 120; back's slot at x 452 (start 360) or 412 (start 320);
cells from x 464 or 424 to 24 before the window's end edge.

#### Header as a row (pane 600 to 759)

Only beside the Library's list. One scrolling column, its cells running from 8 after the pane's
start to 24 before its end; no bar.

- The header is the list's first item, 8 under the title strip: a card on the cover scheme's
  `surfaceContainer`, corners 32, padding 16, as wide as the cells. Inside, a 200 cover, 20, then a
  column 200 tall with the texts at its top and the buttons at its bottom.
- The buttons are one row from the start: Play (as wide as its content), shuffle, add, 8 apart. A
  playlist's or Favourites' menu button is at the row's end.
- 4 under the card, then the kind's list with its 12 gap (so 16 between the card and the first row).
  One column of rows; tiles in `columns(pane − 32, 160, 12)` columns (3 up to a 707 pane, then 4).

#### The bar when scrolled

On a phone the bar takes the header's colour, the collection's name and a play button once the title
has scrolled under it (`CollectionBar`). Neither desktop layout does this: in two panes the header
never leaves view, so the bar stays transparent with back and the kind's actions and never shows a
title or a play control; beside the Library's list there is no bar. Do not port `CollectionBar`'s
collapsed state.

#### Play controls

From `playControls`. "This collection is playing" means the queue's context has this collection's
name and the current song is one of its songs, or one smart shuffle added.

| Control | Does |
|---|---|
| Play | If this collection is playing, pauses or resumes. Otherwise plays it from its first song, unshuffled |
| Shuffle | Always starts the collection again, shuffled. It is drawn on while shuffle is on and this collection is playing; clicking it then reshuffles and restarts, it does not turn shuffle off |
| Add | Opens the [Add to playlist dialog](#add-to-playlist-dialog) for every song in the collection |

#### Song rows

`song_row` with the artist as subtitle and a `row_more_button` (tooltip "More options for Porch
Light" (`more_options_for_cd`)). The current song takes the kit's current row. A click plays the
collection from that song, under the collection's name. A right click, or the more button, opens the
[song menu](#song-menu). Swipe to queue is not ported.

#### Interaction

Focus order: back and the bar's actions, the card (byline, Play, shuffle, add, menu), then the list.
Up and down move through the rows of a column; left and right move between columns. Space is play
or pause as everywhere; Enter on a row plays it. The list scrolls under the pointer, and so does
the card when it is taller than its pane. Drops: the window-wide ones only.

### Album

Ports `ExpressiveAlbum` (model `AlbumState`, `AlbumActions`).

- Art: `cover` of the album's first song; the seed is that cover's.
- Title: the album's name.
- Byline: a 28 `artist_cover`, 8, the artist's name in `sheetHeaderTitle`. When the artist is in the
  library the name is `primary`, the byline is a link that opens the artist (pointing-hand cursor,
  a fully round state layer over cookie and name) and can take focus; otherwise the name is
  `onSurface` and it is inert. The cookie shows the artist's first song, or this album's when the
  artist is not known.
- Meta: "Album • 2025" (`album_kind_year` over `album_kind_album`; `album_kind_single` "Single" for
  an album of one song; the kind alone when the year is unknown), then "8 songs, 30 min"
  (`songs_and_duration` over `song_count` and `duration_minutes`, or `duration_hours_minutes`
  "1 hr 13 min" from 60 minutes; minutes are rounded down).
- Bar actions: none.
- List: the gap (8 as its own screen, none beside the Library's list, 12 in the header-row layout);
  the songs as `song_row(lead: Number)`; then the summary line again in `bodyMedium` weight 500,
  `onSurfaceVariant`, 14 under the last row, 16 in from the cells' start edge.
- The number is the tag's track number without its disc part (`n % 1000`), or the row's position
  when the tag has none. It is `rowNumber` in `onSurfaceVariant`, centred in a 28 slot; on the
  current song the wave takes its place. In two columns the numbers run down the first column, then
  the second.

### Artist

Ports `ExpressiveArtist` (model `ArtistState`, `ArtistActions`).

- Art: `artist_cover` (the cookie) of the artist's first song, at the card's cover size.
- Title: the name in `artistTitle`. No byline.
- Meta: "14 songs, 54 min" (`songs_and_duration`).
- Bar actions: none.
- List:
  1. `section_header("Top songs" (`artist_top_songs`))`, with 12 above it in two panes instead of the
     usual 28. Up to five rows (`POPULAR_COUNT`) as `song_row(lead: RankedCover)`: the rank 1 to 5 in
     `rowRank`, `onSurfaceVariant`, centred in an 18 slot, 12, a 48 cover. The five are the artist's
     songs you played most recently; with no history they are the first five in library order, so
     the section shows whenever the artist has songs.
  2. `section_header("Albums" (`artist_albums`))`, when the artist has albums: a `tile_grid` in the
     tile columns of the table above, 12 between columns, 16 between rows (20 when there are only
     two columns). Each `tile` is the album's cover, its name and "2025 • Album"
     (`artist_album_year_kind`; "Single" for one song; the kind alone without a year). A click
     pushes the album.
  3. `section_header("All songs" (`artist_all_songs`))`, when the artist has more than five songs:
     the rest as `song_row(lead: Cover)`.
- A click on any row plays the artist's songs in this order (top songs, then the rest) from that
  row, under the artist's name.

### Playlist

Ports `ExpressivePlaylist` and `ReorderPlaylist` (model `PlaylistState`, `PlaylistActions`); the
dialogs around it are opened from `ui/CollectionScreens.kt` · `PlaylistScreen`.

- Art: `mosaic` of the songs' covers, one per album: four in a 2 × 2 grid when there are four or
  more, else the first, else the no-art placeholder. The seed is the first song's cover.
- Title: the playlist's name. No byline. Meta: "25 songs, 1 hr 34 min".
- Bar action: `icon_button` `more_vert`, tooltip "Playlist options" (`collection_options_cd`). It
  opens a `menu` under it:

| Item | Symbol | Shown | Does |
|---|---|---|---|
| "Smart shuffle" (`collection_smart_shuffle`) | `shuffle_on` | when the playlist has songs | Toggles [smart shuffle](#smart-shuffle). While on: the glyph filled in `primary` and a trailing `check` in `primary` |
| "Rename" (`playlist_rename`) | `edit` | always | Opens the [playlist name dialog](#playlist-name-dialog) titled "Rename playlist" |
| "Delete playlist" (`playlist_delete`) | `delete` | always | Glyph and label in `error`. Opens the [delete dialog](#delete-playlist-dialog) |

- List: a tools row, then the songs.
  - Tools row, starting at the cells' start edge, 12 under it, and 12 above it only in the
    header-row layout: "Add songs" (`playlist_add_songs_cd`), a small `button` (40 tall), tonal,
    leading `add`, filled instead while the playlist is empty; 8; "Reorder songs"
    (`playlist_reorder_cd`), small, outlined, leading `swap_vert`, disabled with fewer than two
    songs.
  - Songs as `song_row(lead: Cover)`, in the layout's columns. Their song menu also offers "Remove
    from this playlist".
- **Empty**: under the tools row, `empty_state("Add songs to this playlist"
  (`playlist_empty_title`), "Click the plus above to add songs from your library."
  (`desktop_playlist_empty_body`))` with no picture. The header's buttons are disabled.
- "Add songs" opens the [Add songs dialog](#add-songs-dialog).

#### Reorder mode

"Reorder songs" replaces the playlist's whole pane (the content area, or the Library's detail pane)
with a bar and one list.

- Bar, 64 tall, on the cover scheme's `surfaceContainer`, across the pane, the fill covering the
  title strip above it: `icon_button` `close` (tooltip "Close" (`close`)) in a 48 slot 4 from the
  start; 8; "Reorder songs" in `barTitle`; at the end, 12 from the edge, a filled `icon_button`
  52 × 40 with `check` (tooltip "Done reordering" (`playlist_reorder_done_cd`)). Both leave the mode.
- List: a centred column at most 720 wide for the rows, never less than 24 from the pane's edges.
  First a `list_label` "Long drive, 25 songs" (`add_songs_subtitle` over the name and
  `song_count`), then one group of `song_row(lead: Cover)` ending in a `row_drag_handle`
  (`drag_handle` in `onSurfaceVariant`, in a 48 slot, tooltip "Drag Iravu Rail to reorder"
  (`drag_to_reorder_cd`), grab cursor).
- Dragging a row by its handle or by the row lifts it: `surfaceContainerHighest`, all four corners
  20, Elevation level 3. The other rows make room as it passes. The order is saved when it is
  dropped (`reorder`), once per drag.
- Keyboard: ⌥↑ and ⌥↓ move the focused row one place and save at once; focus follows the row.
  Delete or ⌫ removes the focused row from the playlist (the song menu's "Remove from this
  playlist"), and focus moves to the row that took its place. Esc leaves the mode.
- A click on a row does nothing (the model's `play` is off in this mode). A right click still opens
  the song menu. There is no more button and the current song is still marked.
- One column always, whatever the width.

#### Smart shuffle

A playlist or Favourites played shuffled, with about one song in three chosen by radio from the rest
of the library to fit it (`playback/SmartShuffle.kt`: after every two of the collection's songs, one
pick; `pickCount = size / 2`, at most 100). The collection itself does not change.

- Turning it on asks radio for the picks off the UI thread, then plays the collection shuffled with
  the picks spread through it. If this collection is already playing, the current song carries on.
- If radio has nothing to add (songs not analysed yet), the snackbar says "Smart shuffle has nothing
  to add yet, so this is a plain shuffle" (`message_smart_shuffle_nothing`) and the collection plays
  with plain shuffle.
- Turning it off takes the picks out of the queue again.
- The item reads as on while this collection is playing and the queue holds picks. The menu closes
  on either choice.

### Folder playlist

Ports `ExpressiveFolder` (model `FolderState`, `FolderActions`). A folder of the library shown as a
playlist that cannot be edited.

- Art: `mosaic`; seed from the first song. Title: the folder's name.
- Meta: "Playlist from a folder on this computer" (`desktop_folder_subtitle`, for Android's
  `folder_subtitle`), then `songs_and_duration`.
- Bar actions: none. No tools row, no menu, no reorder mode, no smart shuffle.
- List: the gap, then the songs as `song_row(lead: Cover)`.

### Favourites

Ports `ExpressiveFavourites` (model `LikedState`, `LikedActions`).

- Art: `favourites_art`: `tertiaryContainer` with a filled `favorite` half the art's width in
  `onTertiaryContainer`. There is no seed, so the card stays on the app scheme's `surfaceContainer`.
- Title: "Favourites" (`favourites`). Meta: `songs_and_duration`.
- Bar action, only when there are songs: `icon_button` `more_vert`, tooltip "Favourites options"
  (`favourites_options_cd`), opening a `menu` with the one "Smart shuffle" item, as on a playlist.
- List: the gap, then the liked songs that are in the library, newest liked first, as
  `song_row(lead: Cover)`. They play as "Favourites" (`context_favourites`).
- **Empty**: `empty_state("Songs you like will appear here" (`favourites_empty_title`), "Click the
  heart on a song to save it." (`desktop_favourites_empty_body`))` with no picture; the header's
  buttons are disabled and there is no menu button.

### A missing collection

Ports `GoneState`. Shown in place of the frame when the album, artist, playlist or folder is no
longer in the library (its music folder was removed, or the playlist was deleted while its screen
was in the back stack). It is not drawn beside the Library's list, where the first item opens
instead.

A `detail_app_bar` with back and no title, then a centred column, 32 from the content area's sides
and 120 under the bar: a 112 placeholder on `surfaceContainerHighest` (corners 16; the cookie for an
artist) holding a 48 glyph in `onSurfaceVariant`; 24; the title in `headlineSmallEmphasized`,
centred; 8; "It may have been removed from this computer." (`desktop_collection_gone_body`) in
`bodyMedium` `onSurfaceVariant`, centred; 24; a small tonal `button` "Back" (`back`) with a leading
`arrow_back`.

| Kind | Glyph | Title |
|---|---|---|
| Album | `album` | "This album is gone" (`collection_album_gone`) |
| Artist | `person` | "This artist is gone" (`collection_artist_gone`) |
| Playlist, folder playlist | `queue_music` | "This playlist is gone" (`collection_playlist_gone`) |

### Song menu

Ports `ui/expressive/ExpressiveSheets.kt` · `ExpressiveTrackMenu`, opened through `ui/Sheets.kt` ·
`TrackMenuSheet` for a `TrackMenuRequest` (`ui/AppRoot.kt`; model `ui/model/SheetModels.kt` ·
`TrackMenuState`, `TrackMenuActions`; desktop `TrackMenuModel`).

Android's sheet becomes a `menu`: at the pointer on a right click on a song row, song tile or
instant mix pill, and under the row's more button (the menu's top end corner on the button's bottom
end corner) or Now Playing's menu button. It flips to stay 8 inside the window. The row it belongs to
keeps its hover layer while the menu is open.

The sheet's song header (cover, title, artist) is left out: the menu is beside its row. The sheet's
three quick actions are ordinary items at the top. Items are 40 tall with a 24 symbol in
`onSurfaceVariant` and a `labelLarge` label; an item with a value shows it at the row's end in
`labelMedium` `onSurfaceVariant` (the slot and style a shortcut has), at least 24 after the label,
truncated. The menu is 196 to 320 wide. Groups are separated by a `menu_divider` (1 pt
`outlineVariant`, 8 above and below, the
menu's inner width).

| # | Item | Symbol | Shown | Does |
|--:|---|---|---|---|
| 1 | "Sleep timer" (`sleep_timer`) | `bedtime`; filled in `primary` while a timer is set | only from Now Playing's menu button | Value: "12 min left" (`sleep_timer_minutes_left`, minutes rounded up), "Less than a minute left" (`sleep_timer_under_a_minute`), "After this song" (`sleep_timer_stops_after_song`), nothing while off; it counts down while the menu is open. Opens the sleep timer dialog |
| 2 | "Equaliser" (`equaliser`) | `equalizer`; `primary` while the equaliser is on | only from Now Playing's menu button | Value: "Off" (`equaliser_off`), the preset's name, "This song · Vocal" (`equaliser_state_song`) or "This album · Vocal" (`equaliser_state_album`). Opens the equaliser dialog |
| | divider | | when 1 and 2 show and anything follows | |
| 3 | "Play next" (`menu_play_next`) | `playlist_play` | library songs | Puts the song after the current one. Snackbar "Playing next" |
| 4 | "Add to queue" (`menu_add_to_queue`) | `queue_music` | library songs | Adds it at the end of the queue. Snackbar "Added to queue" |
| 5 | "Start radio" (`menu_start_radio`) | `sensors` | library songs | Starts radio from the song, replacing the queue |
| | divider | | | |
| 6 | "Add to favourites" (`favourite_add`) or "Remove from favourites" (`favourite_remove`) | `favorite`; filled in `primary` when it is a favourite | library songs | Toggles it. No snackbar |
| 7 | "Add to playlist" (`menu_add_to_playlist`) | `playlist_add` | library songs | Opens the [Add to playlist dialog](#add-to-playlist-dialog) for this song |
| 8 | "Language: Tamil" (`menu_language` over the language's name; "Language: Unknown" when unset) | `language` | library songs | Opens the [song language dialog](#song-language-dialog) |
| 9 | "Remove from this playlist" (`menu_remove_from_playlist`) | `do_not_disturb_on` | the menu was opened from a playlist's own list (`playlistId` set), reorder mode included | Removes the song from that playlist. No snackbar, no confirmation |
| 10 | "Remove from queue" (`desktop_menu_remove_from_queue`) | `do_not_disturb_on` | the menu was opened from an Up next row of the queue | Removes that row from the queue, as Android's swipe does |
| | divider | | when any of 11 to 13 shows | |
| 11 | "Go to album" (`menu_go_to_album`) | `album` | the song's album is in the library | Value: the album's name. Closes any overlay and pushes the album |
| 12 | "Go to artist" (`menu_go_to_artist`) | `person` | one of the song's artists is in the library (the first that is) | Value: that artist's name. Closes any overlay and pushes the artist |
| 13 | "Share" (`menu_share`) | `share` | library songs | Opens the [share dialog](#share-dialog) |

- A song played from a file outside the library (dropped on the window, or opened with Attic)
  has only items 1 and 2, and item 10 in the queue. Where that leaves nothing, the menu does not
  open and the row has no more button.
- Every item closes the menu. Items 1, 2, 7, 8 and 13 open a dialog in its place; closing that
  dialog does not bring the menu back.
- Opened over Now Playing, the queue or lyrics, the menu and the dialogs it opens are drawn on the
  scheme of the menu's song's cover (`from_art` of that song, which in the queue is not always the
  song playing).
- Keyboard: the menu key or ⇧F10 opens it for the focused row, under the row's more button. Up, down,
  Enter, Esc and first letters work as in every `menu`.
- Menus for an album, an artist or a playlist row or tile: Android has none, and desktop adds none.
  A playlist's and Favourites' own menus are on their screens, above.

### Add to playlist dialog

Ports `ExpressivePlaylistPicker` through `ui/Sheets.kt` · `PlaylistPickerSheet` (model
`PlaylistPickerState`, `PlaylistPickerActions`, `PickerPlaylist`; desktop `PlaylistPickerModel`).
Opened by the song menu's "Add to playlist" for one song, and by a collection header's add button
for all of its songs.

`dialog`, 400 wide, centred in the window. At 1280 × 800 it is x 440 to 840; its height follows its
content up to the window's height less 96, and past that the list scrolls. The size is the same at
960 × 640 and 1600 × 1000; only the height limit changes (544, 704, 904).

- 24 padding. "Add to playlist" (`playlist_picker_title`) in `headlineSmallEmphasized`.
- 2 under it, what is being added, in `bodyMedium` `onSurfaceVariant`, one line: the song's title
  for one song, "8 songs" (`song_count`) for several. Then 16.
- A group of one row: a 56 square on `primaryContainer`, corners 12, holding `add` in
  `onPrimaryContainer`; 12; "New playlist" (`playlist_picker_new`) in `rowTitle`. 72 tall.
- 12, when there are playlists. Then one group of the playlists, newest created first, each 72 tall:
  a 56 `mosaic`, 12, the name in `rowTitle` over "25 songs" (`song_count`, every song the playlist
  holds) in `bodyMedium` `onSurfaceVariant`; and a trailing `check` in `primary`, 12 from the end,
  when the playlist already holds every song being added. Folder playlists and Favourites are not
  listed.
- 24, then a text `button` "Cancel" (`cancel`) at the end.
- Group cells span the dialog's inner 352. Here and in every dialog below, a group's cells are
  `surfaceContainerHighest` on the dialog's `surfaceContainerHigh`, 2 apart, with the group's outer
  corners 20 and inner corners 4; a row's own fill (a chosen row) is clipped to its cell.

Interaction:

- Clicking a playlist adds the songs it does not hold yet, closes the dialog and shows the snackbar
  "Added to Long drive" (`message_added_to_playlist`), or "Already in Long drive"
  (`message_already_in_playlist`) when it held them all.
- "New playlist" replaces this dialog with the [playlist name dialog](#playlist-name-dialog) titled
  "New playlist" (`dialog_new_playlist_title`). Create makes the playlist, adds the songs, shows
  "Added to …" and closes; Cancel there comes back to this dialog.
- Focus starts on "New playlist". Up and down move through the rows; Enter activates one. Esc, a
  click on the scrim and Cancel close without adding.

### Playlist name dialog

Ports `ExpressivePlaylistNameDialog` through `ui/Sheets.kt` · `PlaylistNameDialog` (model
`PlaylistNameState`, `PlaylistNameActions`; desktop `PlaylistNameModel`). The same dialog names a
new playlist and renames one:

| Opened by | Title | Confirm | Field starts | On confirm |
|---|---|---|---|---|
| Library's New playlist button, File › New Playlist… (⌘N) | "Name this playlist" (`dialog_name_playlist_title`) | "Create" (`create`) | empty | Creates the playlist and opens it: selected in the list when the Library is on screen as list and detail with no filter or the Playlists filter; otherwise pushed as its own screen on the current destination |
| "New playlist" in the Add to playlist dialog | "New playlist" (`dialog_new_playlist_title`) | "Create" (`create`) | empty | Creates it and adds the songs |
| A playlist's "Rename" | "Rename playlist" (`dialog_rename_playlist_title`) | "Rename" (`rename`) | the current name, all selected | Renames it |

`dialog`, 400 wide and 220 tall, centred (x 440 to 840, y 290 to 510 at 1280 × 800). The same at
every window size.

```
┌──────────────────────────────────────────┐  24 padding
│ Name this playlist                       │  headlineSmallEmphasized, onSurface
│                                          │  16
│ ┌ Playlist name ───────────────────────┐ │  dialog_text_field, 56 tall, 352 wide, 8 above it for the label
│ │ Long drive▏                          │ │
│ └──────────────────────────────────────┘ │  24
│                         Cancel   Create  │  text buttons, 40 tall, 8 apart, at the end
└──────────────────────────────────────────┘
```

- The field (`dialog_text_field`): outlined, corners 4, one line, 16 inside at the sides, text in
  `bodyLarge` `onSurface`. Its label is "Playlist name" (`dialog_playlist_name_label`). The field
  has focus when the dialog opens, so the border is 2 pt `primary` and the label sits on the
  border's top edge in `bodySmall` `primary`. Without focus the border is 1 pt `outline` and the
  label `onSurfaceVariant`; an empty field without focus shows the label inside in `bodyLarge`.
- Buttons: "Cancel" (`cancel`), then the confirm, both text `button`s in `primary`.
- **Validation.** The only rule is that the name is not blank: the confirm button is disabled (label
  at 38%) while the field is empty or only spaces. The name is saved with leading and trailing
  spaces removed. Two playlists may share a name, and there is no length limit, so this dialog
  never shows an error line. (The kit's field has one, a `bodySmall` line in `error` 4 under the
  field with the border and label in `error`; the equaliser's preset dialogs use it.)
- Enter confirms when the confirm button is enabled. Esc, Cancel and a click on the scrim close it
  and drop what was typed.

### Delete playlist dialog

Ports `ExpressiveDeletePlaylistDialog` through `ui/Sheets.kt` · `DeletePlaylistDialog` (model
`DeletePlaylistState`, `DeletePlaylistActions`).

`dialog`, 400 wide, centred, the same at every window size. 24 padding: "Delete Long drive?"
(`dialog_delete_playlist_title`) in `headlineSmallEmphasized`, wrapping; 16; "The playlist goes
away. The songs stay in your library." (`dialog_delete_playlist_body`) in `bodyMedium`
`onSurfaceVariant`; 24; at the end "Cancel" (`cancel`) and "Delete playlist"
(`dialog_delete_playlist_confirm`), text `button`s, the second in `error`.

- Focus starts on Cancel, so Enter does not delete by accident; Tab reaches "Delete playlist".
- Confirming leaves the playlist's screen first (back, when it is its own screen; beside the
  Library's list the first item of the list opens), then deletes the playlist. There is no undo and
  no snackbar.

### Add songs dialog

Ports `ExpressiveAddSongs` through `ui/Sheets.kt` · `AddSongsSheet` (model `AddSongsState`,
`AddSongsActions`; desktop `AddSongsModel`). Opened by a playlist's "Add songs".

`dialog`, 560 wide, centred, as tall as the window less 96 and at most 720: 704 at 1280 × 800
(x 360 to 920, y 48 to 752), 544 at 960 × 640, 720 at 1600 × 1000.

- 24 padding. "Add songs" (`add_songs_title`) in `headlineSmallEmphasized`; 2; "Long drive, 25
  songs" (`add_songs_subtitle` over the playlist's name and `song_count`) in `bodyMedium`
  `onSurfaceVariant`, which counts up and down as songs are toggled; 16.
- `search_field`, 512 wide and 56 tall, placeholder "Find a song" (`add_songs_placeholder`), on
  `surfaceContainerHighest` here so it shows on the dialog. 12.
- The list fills the rest and scrolls: one group, 512 wide, of every song in library order, or of
  those whose title and artist together contain the query (compared after
  `TitleCleaner.searchable`). Each is a `song_row(lead: Cover)` with the artist as subtitle and a
  trailing `row_add_toggle`: off, `add` with no container (tooltip "Add Iravu Rail"
  (`add_songs_add_cd`)); once the song is in the playlist, `check` filled in `onPrimary` on
  `primary` with corners 12 (tooltip "Remove Iravu Rail" (`add_songs_remove_cd`)).
- 16, then a text `button` "Close" (`close`) at the end.

Interaction:

- A click on a row or on its toggle adds the song to the end of the playlist, or removes it if it is
  there. The dialog stays open, the list keeps its place, and no snackbar shows.
- The search field has focus on opening; the list filters on every keystroke. Down from the field
  moves into the list; Enter or Space on a row toggles it. The clear button (`close`, "Clear search"
  (`search_clear_cd`)) shows while there is text.
- Nothing matching leaves the list empty, with no message.
- Esc, Close and a click on the scrim close it.

### Song language dialog

Ports `ExpressiveLanguagePicker` through `ui/Sheets.kt` · `LanguagePickerSheet` (model
`LanguagePickerState`, `LanguagePickerActions`, choices from `data/LanguageLabels.kt` · `CHOICES`).
It corrects the language radio believes a song is in; a choice made here is never overwritten by
the app's own guess.

`dialog`, 400 wide, centred. Its content is 586 tall, which fits at 1280 × 800 and 1600 × 1000; at
960 × 640 the dialog is 544 tall (the window less 96) and the group scrolls between the titles and
the button.

- 24 padding. "Song language" (`language_picker_title`) in `headlineSmallEmphasized`; 2; the song's
  title in `bodyMedium` `onSurfaceVariant`, one line; 16.
- One single-choice group, rows 56 tall, in this order: "Tamil" (`language_tamil`),
  "Hindi" (`language_hindi`), "Telugu" (`language_telugu`), "Malayalam" (`language_malayalam`),
  "Kannada" (`language_kannada`), "English" (`language_english`), "No vocals"
  (`language_no_vocals`). A row is the label 16 from its start in `bodyLarge`, and a `radio` at its
  end.
- The song's language has its row filled `secondaryContainer`, clipped to its cell so it keeps the
  group's corners, its label weight 600 and its radio on. A song whose language is unknown has no
  row chosen.
- 24, then a text `button` "Cancel" (`cancel`) at the end.

Clicking a row saves that language and closes the dialog at once; there is no confirm button and no
snackbar. Focus starts on the chosen row, or the first. Up and down move; Enter or Space chooses.
Esc, Cancel and a click on the scrim change nothing.

### Share dialog

Ports `ui/SongShare.kt` · `SongShare.share`, called by the song menu's "Share", and stands in for
the Android share sheet. `ui/ShareImage.kt` · `ShareImage` is the same idea for a picture; only
Recap's story uses it, and the Recap part of this document opens the picture form of this dialog.

On Android "Share" hands the song's audio file itself to the system share sheet, with its title;
there is no link and no picture of a song. Desktop has no share sheet to hand it to, so the dialog
offers what a person does with a file on a computer.

`dialog`, 400 wide, centred, the same at every window size.

- 24 padding. "Share" (`menu_share`) in `headlineSmallEmphasized`; 16.
- The song: a 56 `cover`, 16, the title in `sheetHeaderTitle` over the artist in `bodyMedium`
  `onSurfaceVariant`, one line each. 16.
- One group of rows, each 56 tall: a 24 glyph in `onSurfaceVariant` centred in a 40 slot 16 from
  the row's start, 16, the label in `bodyLarge`.

| Row | Glyph | Does |
|---|---|---|
| "Show in folder" (`desktop_share_reveal`) | `folder_open` | Opens the system file manager with the file selected, and closes the dialog |
| "Copy file" (`desktop_share_copy_file`) | `ios_share` | Puts the file on the clipboard as a file, so it pastes into a folder, a mail or a chat. Closes the dialog; snackbar "File copied" (`desktop_message_file_copied`) |
| "Save a copy…" (`desktop_share_save_copy`) | `file_save` | Opens the system save dialog with the file's own name; copies the file there off the UI thread. Closes the dialog when the save dialog is confirmed |

- 24, then a text `button` "Cancel" (`cancel`) at the end.
- If the file is no longer on disk, or the action fails, the snackbar says "Couldn't share this
  song" (`message_share_failed`) and the dialog closes.
- Focus starts on the first row. Up and down move; Enter activates.

**A picture** (`share_image(png, name)`, for Recap's "Share" (`story_share`)). The same dialog with
the picture in place of the song (the card at 90 × 160, corners 12, centred) and these rows: "Copy
image" (`desktop_share_copy_image`, glyph `image`; snackbar "Image copied"
(`desktop_message_image_copied`)) and "Save as…" (`desktop_share_save_image`, glyph `file_save`; the
system save dialog, `name.png`, starting in the user's Pictures folder). The picture is the
1080 × 1920 PNG Android writes. Recap's "Save" (`story_save`) does not open this dialog: as on
Android it writes straight to `Pictures/Attic` and the snackbar says "Saved to Pictures/Attic"
(`message_saved_image`) or "Couldn't save the image" (`message_save_failed`).

Drawing notes: reveal is `open -R` on macOS, `explorer /select,` on Windows and the
`org.freedesktop.FileManager1.ShowItems` D-Bus call on Linux, falling back to opening the parent
folder. A file on the clipboard is a file URL on macOS, `CF_HDROP` on Windows and `text/uri-list` on
Linux.

### Snackbar

Ports `ui/expressive/Surfaces.kt` · `ExpressiveSnackbar`, hosted by `ExpressiveWideShell.kt` and fed
by `ui/model/ShellModel.kt` from `AtticApp.messages`. Desktop: `attic_kit::snackbar`, one
`Option<String>` in the shell's model.

- `inverseSurface`, corners 8, Elevation level 3. Text in `bodyMedium` `inverseOnSurface`, 16 at the
  sides. 48 tall for one line; a message that does not fit wraps to two lines (68 tall) and then
  ends in an ellipsis. As wide as its text, at least 288 and at most 560.
- Centred in the content area, 16 above the player bar (16 above the window's bottom edge with no
  bar). While Now Playing, the queue or lyrics is open: centred in the window, 24 above its bottom
  edge, on the playing song's cover scheme (its `inverseSurface` and `inverseOnSurface`). It draws
  above those overlays, as on Android, so a message raised from Now Playing is seen. Over Recap's
  story it is in the same place; Android gives the story a snackbar host of its own, 14 above the
  story's foot, and desktop uses the one snackbar.
- One at a time. A new message replaces the one showing at once. It stays 4 seconds. No message on
  Android has an action button and none is added here. It has no close button and takes no focus; a
  click on it does nothing and does not reach what is under it.
- At 960 × 640 and 1600 × 1000 only the centre moves (x 528 and x 848; x 688 at 1280).

Every message, from a search of the code for `messages.tryEmit`:

| String | Text | Shown when | Desktop |
|---|---|---|---|
| `message_playing_next` | "Playing next" | Song menu, "Play next" | yes |
| `message_added_to_queue` | "Added to queue" | Song menu, "Add to queue" (and Android's swipe to queue) | yes, from the menu |
| `message_added_to_playlist` | "Added to %1$s" | Add to playlist dialog: at least one song was new to the playlist; also after creating a playlist there | yes |
| `message_already_in_playlist` | "Already in %1$s" | Add to playlist dialog: the playlist held every song | yes |
| `message_smart_shuffle_nothing` | "Smart shuffle has nothing to add yet, so this is a plain shuffle" | Smart shuffle turned on and radio had no picks | yes |
| `message_radio_unreadable` | "Radio couldn't read this song" | "Start radio" on a song that cannot be analysed; radio stops | yes |
| `message_radio_partial` | "Radio is using %1$s of %2$s songs until analysis finishes" | Radio starts while some songs are not analysed | yes |
| `message_genre_radio_unanalysed` | "Radio can start from this genre once its songs are analysed" | A genre's radio button, none of its songs analysed | yes |
| `message_mood_radio_unanalysed` | "Mood radio can start once songs have been analysed" | A mood's radio button, before songs have mood scores | yes |
| `message_skipped` | "Skipped %1$s because it can't be played" (`message_skipped_fallback` "a song" when it has no title) | A file fails during playback; it is dropped from the queue and the next plays | yes |
| `message_sleep_timer_set` | "Music will pause in %1$d minutes" | A sleep timer of 15, 30, 45 or 60 minutes chosen | yes |
| `message_sleep_timer_end_of_song` | "Music will pause after this song" | "End of this song" chosen | yes |
| `message_sleep_timer_off` | "Sleep timer off" | "Off" chosen | yes |
| `message_no_lyrics_found` | "No lyrics found for %1$s" | "Download lyrics" for a song found nothing | yes |
| `message_lyrics_offline` | "Connect to the internet to download lyrics" | "Download lyrics" with no connection | yes |
| `message_share_failed` | "Couldn't share this song" | Share failed | yes, from the share dialog |
| `message_open_failed` | "Couldn't open this file" | A file opened from another app cannot be read or is not audio | yes: a file dropped on the window or opened with Attic |
| `message_saved_image` | "Saved to Pictures/Attic" | Recap story, "Save" worked | yes |
| `message_save_failed` | "Couldn't save the image" | Recap story, "Save" failed | yes |
| `backup_saved` | "Backup saved" | Settings, back up to a file, written | yes |
| `backup_save_failed` | "Couldn't save the backup" | Settings, back up to a file, failed | yes |
| `settings_equaliser_failed` | "Couldn't open the equaliser" | The phone's own equaliser panel is missing | no: desktop has no system equaliser panel |
| `car_not_found` | "Couldn't find “%1$s” in your music" | A voice request from a car matched nothing (`PlayerClient` passes the session's error on) | no |
| `desktop_message_file_copied` | "File copied" | Share dialog, "Copy file" | new |
| `desktop_message_image_copied` | "Image copied" | Share dialog for a picture, "Copy image" | new |

Removing a song from a playlist, liking a song, renaming or deleting a playlist, choosing a
language and reordering show no message.

### Player bar

Ports `ui/expressive/ExpressivePlayerBar.kt` · `ExpressivePlayerBar` and `BarPlayButton`, the marquee of
`ExpressiveShell.kt` · `ExpressiveMiniPlayer`, and the bar's place in `ExpressiveWideShell.kt` ·
`PlayerSlot` (model `ui/model/NowPlayingModel.kt` · `MiniPlayerState` / `MiniPlayerActions`; the
overlays it opens are `ui/model/ShellModel.kt` · `ShellActions.openQueue` / `openLyrics`).

The song that is playing, along the bottom of the content area. It is drawn inside
`from_art(seed)` of the current song's cover; a song with no cover leaves it on the app scheme.

#### Layout

```
bar: x 96..W, y H-80..H, surfaceContainer, top corners 28, bottom corners square
│16│ start group (flex) │16│ centre group (controls) │16│ end group (flex) │16│
```

`controls = clamp(round(bar_width × 0.36 / 8) × 8, 320, 480)`. The start and end groups share the
rest equally: `side = (bar_width − 64 − controls) / 2`. x below is from the bar's start edge, y from
its top edge.

| Window | Bar width | Start group | Centre group | End group | Widest title |
|---|--:|---|---|---|--:|
| 1280 × 800 | 1184 | x 16..364 (348) | x 380..804 (424) | x 820..1168 (348) | 280 |
| 960 × 640 | 864 | x 16..256 (240) | x 272..592 (320) | x 608..848 (240) | 172 |
| 1600 × 1000 | 1504 | x 16..496 (480) | x 512..992 (480) | x 1008..1488 (480) | 320 |

**Start group** (y 12..68, 56 tall): `cover` 56 with 16 corners, 12, then a column at most 320 wide,
centred on the cover: the title in `sheetHeaderTitle` (16/22, weight 600; Android: `bodyLarge`,
SemiBold, line 22) in `onSurface`, one line with an ellipsis, over the artist in `bodyMedium` in
`onSurfaceVariant`, one line.

**Centre group** (64 tall, y 8..72), its rows centred on the group's middle:

- y 8..56: previous, play, next, 8 apart, 160 wide in all. Previous and next are standard
  `icon_button`s (40 in a 48 slot) with `skip_previous` and `skip_next`, filled, in
  `onSurfaceVariant`. Play is `play_button` at `PlaySize::Bar` (48, see Play controls).
- y 56..72: the elapsed time, 12, `wavy_linear_progress` filling the row, 12, the length. Both times
  are `figures` in `onSurfaceVariant`, as `m:ss` (`ui/Components.kt` · `formatDuration`: minutes are
  not folded into hours, so a 75-minute file reads "75:00").

**End group**: 48 slots packed at the end edge, each holding a 40 button, centred on y 40. From
the start: `heart_button`, `icon_button(queue_music)`, `icon_button(lyrics)`, the volume button. At
1280 the slots are x 976..1024, 1024..1072, 1072..1120, 1120..1168.

#### The artist line's marquee

The title truncates. An artist line wider than its slot scrolls, as the phone mini player's does
(`basicMarquee(initialDelayMillis = 2500)` with Compose's defaults): it rests for 2500 ms, then moves
towards the start at 30 pt a second with a second copy following one third of the slot's width
behind; a pass ends when the second copy reaches the start. It makes 3 passes, resting 1200 ms
between them, and then stays at rest. It starts over when the song changes and when the pointer
enters the start group. The text is clipped to its slot, with no fade at the edges. With "reduce
motion" on it truncates instead.

#### Parts and their states

| Part | Click | Tooltip | Hover, pressed, focus |
|---|---|---|---|
| Start group (cover and titles, one button) | Opens Now Playing (⇧⌘P) | The full title when it is truncated | State layer in `onSurface` over the whole group, 16 corners; focus ring round the same shape |
| Previous | Restarts the song when it is more than 3 s in, else goes to the song before (Media3 `seekToPrevious`) | "Previous ⌘←" (`previous`) | Layer in `onSurfaceVariant` on the 40 circle |
| Play / pause | Toggles | "Play Space" / "Pause Space" (`play`, `pause`) | Layer in `onPrimary` on the control's shape |
| Next | Next song | "Next ⌘→" (`next`) | As previous |
| Progress line | Seeks (desktop only, see `wavy_linear_progress`) | The time under the pointer | See `wavy_linear_progress` |
| Heart | Adds to or removes from Favourites; pops from 80% to 100% on `FAST_SPATIAL` | "Add to favourites ⌘L" / "Remove from favourites ⌘L" (`favourite_add`, `favourite_remove`) | Layer on the 40 circle; filled and `primary` when on |
| Queue | Opens the Queue overlay | "Open queue ⇧⌘U" (`now_playing_open_queue_cd`) | Layer on the 40 circle |
| Lyrics | Opens the Lyrics overlay | "Open lyrics ⇧⌘L" (`lyrics_open`) | Layer on the 40 circle |
| Volume | Opens the volume pop-over | "Volume, 64%" (`desktop_volume_cd`), or "Volume, muted" (`desktop_volume_muted_cd`) | Layer on the 40 circle; it keeps the pressed layer while the pop-over is open |

Focus order inside the bar: start group, previous, play, next, progress line, heart, queue, lyrics,
volume. A right click on the bar does nothing.

#### Volume

New on desktop. The level is `ShellModel.volume`, 0 to 1, with `muted`; the audio crate turns it into
gain (0 is silence, 1 is the file's own level). The level is saved with the settings; mute is not, so
the app never starts silent. ⌘↑ and ⌘↓ change it by 5%, ⌥⌘↓ mutes. The sleep timer's fade multiplies
this level and does not move the slider.

- **Button**: a standard `icon_button` with `volume_up` in `onSurfaceVariant`. Muted, or at 0, the
  glyph is drawn at 38% with a slash over it: a 2 pt line in `onSurfaceVariant` from (4, 4) to (20, 20)
  of the 24 pt glyph box, over a 5 pt line of the bar's `surfaceContainer` on the same path (see Open
  questions).
- **Scroll wheel over the button** (or over the pop-over): one wheel notch is 5%; a trackpad moves 1%
  for every 4 pt. Up is louder. Any change unmutes. The tooltip shows the new level at once.
- **Pop-over**: 48 wide by 160 tall, fully round ends (corners 24), on the cover scheme's
  `surfaceContainerHigh`, `Elevation::Level2`. It is centred on the button with its bottom edge 8
  above the bar's top edge: x W−64..W−16, y H−248..H−88. It closes on a click outside it, Esc, a
  second click on the button, or when an overlay opens.

```
pop-over, y from its top
y 0..12      padding
y 12..108    slider, track centred on x 24
y 116..156   mute button, 40 × 40, x 4..44
y 156..160   padding
```

- **Slider**: the seek bar's parts turned on end, with no wave. For a level `v`,
  `handle_y = 22 + 76 × (1 − v)`. The handle is a 28 × 4 bar with 2 pt corners in `primary`, x 10..38.
  The part below it is `primary`: a 4 pt line with round caps from `handle_y + 8` to y 106. The part
  above it is `outlineVariant`: from y 14 to `handle_y − 8`. A part with no length is not drawn. The
  hit area is x 0..48, y 0..112, and `v = clamp(1 − (y − 12) / 96, 0, 1)`, rounded to 1%. A click
  jumps and a drag follows, heard at once. While the pointer is on the slider a tooltip at its start
  side shows "64%" (`desktop_volume_percent`). With focus, ↑ and ↓ move 5%.
- **Mute button**: a standard `icon_button` with the same glyph as the bar's button. Click mutes or
  unmutes; tooltips "Mute ⌥⌘↓" (`desktop_mute`) and "Unmute ⌥⌘↓" (`desktop_unmute`). While muted the
  slider is drawn at 0; moving it unmutes and sets the level.

#### States

- **Nothing queued**: the bar is not drawn and pages lose its 80 of end padding. The queue is put
  back at launch without playing, so after the first run the bar shows the last song, paused.
- **Appearing**: slides up 80 on `DEFAULT_SPATIAL` while fading in on `DEFAULT_EFFECTS`; leaves by
  sliding down on `DEFAULT_SPATIAL` while fading on `FAST_EFFECTS`.
- **Paused**: the play control is round and the progress wave lies flat.
- **Song changes**: every role of the bar moves to the new cover's scheme on `SLOW_EFFECTS`.
- **Covered**: while Now Playing, the queue or lyrics is open the bar is under the overlay and takes
  no input.

At 960 × 640 the title column is 172 wide and the centre group is at its 320 minimum. At 1600 × 1000
the centre group is at its 480 maximum and the title column at its 320 maximum.

### Play controls

Ports `ui/expressive/PlayControls.kt` (`PlayButton`, `SkipButton`, `Transport`, `SeekBar`,
`SeekTimes`, `LinearProgress`, `WavyLinearProgress`, `NowPlayingWave`, `LoadingIndicator`,
`rememberWavePhase`, `drawWave`) and `ExpressivePlayerBar.kt` · `BarPlayButton`. These are kit
components in `attic-kit/src/play.rs`; none of them reads a model.

#### The wave

Every wave on this page is the same curve (`drawWave`):

```
y(x) = centre_y + amplitude × sin(2π × ((x − start_x) / wavelength − phase))
```

- `phase` runs from 0 to 1 once every 1000 ms while the wave is running and holds its value when it
  is not (`rememberWavePhase`). A rising phase moves the wave towards the end edge.
- `amplitude` is the component's full amplitude times a factor that goes to 1 while running and to
  0 when not, on `DEFAULT_SPATIAL`, so the wave settles flat instead of snapping.
- Sample x from `start_x` to `end_x` in steps of 1.5 px (the code's step; a step of 1 pt is fine),
  build `Shape::line(points, PathStroke::new(stroke, color))`, and add a filled circle of radius
  `stroke / 2` at the first and the last point for the round caps, since an egui line has butt ends.
  If `end_x ≤ start_x`, draw nothing.

#### `play_button`

`play_button(ui, playing, PlaySize, tonal, progress: Option<f32>, enabled) -> Response`. Round while
paused, squared off while playing.

| `PlaySize` | Paused | Playing | Corner paused → playing | Glyph | Where |
|---|---|---|---|--:|---|
| `Small` | 36 × 36 in a 52 × 52 box | the same | 18 → 11 | 22 | the compact header, the mini player pop-over |
| `Bar` | 48 × 48 | the same | 24 → 16 | 28 | the player bar |
| `Large` | 56 × 56 | the same | 28 → 18 | 32 | a section's play-all, the lyrics bar |
| `ExtraLarge` | 152 × 80 | 128 × 80 | 40 → 28 | 44 | Now Playing's transport |

- Container `primary`, glyph `onPrimary`; `tonal` makes them `secondaryContainer` and
  `onSecondaryContainer`. The glyph is `play_arrow` or `pause`, filled.
- Width and corner move on `FAST_SPATIAL`; the two glyphs cross-fade on `FAST_EFFECTS`. Paint one
  `rect_filled` with the animated `CornerRadius`, rounded to the nearest point.
- Hover, pressed and focus: the state layer in the glyph's colour on the control's current shape.
  Disabled as [State layers](#state-layers) says.
- Tooltip "Play" (`play`) or "Pause" (`pause`), with "Space" after it.
- **Ring** (`Small` with `progress` only; places with no seek bar). Drawn in the 52 box behind the
  control: a circle of radius 23.5 about the box's centre, 3 pt stroke, round caps. Angles run
  clockwise from 3 o'clock. `sweep = clamp(progress, 0, 1) × 360`. If `sweep > 0.5`, the played arc is
  `primary` from −90° over `sweep`. The rest is `outlineVariant` from `off_start` to 256°, where
  `off_start = −90 + sweep + 14` when a played arc was drawn and `−76` when not; it is drawn only
  while `256 − off_start > 0`. That leaves a 14° gap after the played arc and before the top. Build
  each arc as a polyline with a point every 3° and a circle of radius 1.5 at each end.

#### `skip_button` and `transport`

- `skip_button(ui, symbol, label) -> Response`: a 76 × 80 pill (corners 40) on `secondaryContainer`
  with a 36 pt filled glyph in `onSecondaryContainer`. State layer in `onSecondaryContainer` on the
  pill.
- `transport(ui, playing) -> TransportResponse { previous, play_pause, next }`: `skip_button`
  (`skip_previous`, "Previous" (`previous`)), `play_button` at `ExtraLarge`, `skip_button`
  (`skip_next`, "Next" (`next`)), 8 apart, centred in the width it is given. It is 320 wide paused and
  296 playing; as the play control narrows the two skip buttons move in with it. Tooltips carry ⌘←,
  Space and ⌘→.

#### `seek_bar`

`seek_bar(ui, SeekBar { progress, playing, duration_ms, mark: Option<f32>, label }) -> SeekResponse
{ scrub: Option<f32>, seek: Option<f32> }`. It fills the width it is given and is 44 tall. With `w`
the width and x from its start edge, y from its top:

```
track = 4   handle = 4 × 28   gap = 6   cy = 22
handle_x = 10 + (w − 20) × shown          shown = the drag's fraction while dragging, else progress
```

Draw, in this order:

1. **Played part**: the wave in `primary` from x 2 to `handle_x − 8`, centre `cy`, wavelength 32,
   amplitude 3.5, stroke 4, round caps. It runs while `playing` and not dragging; paused or dragged
   it lies flat.
2. **Rest of the track**: a 4 pt line with round caps in `outlineVariant` from `handle_x + 8` to
   `w − 2`, only when `handle_x + 8 < w − 2`.
3. **Smart transition mark**: when `mark` is set, `mark_x = 10 + (w − 20) × mark` (the handle's own
   mapping, so the handle lands on the dot as the transition starts). A filled circle of radius 2 in
   `onSurfaceVariant` at (`mark_x`, `cy`), only while `mark_x > handle_x + 10`. The seek bar has no
   stop dot at its end; that belongs to `wavy_linear_progress`.
4. **Handle**: a 4 × 28 rounded rect with 2 pt corners in `primary`, x `handle_x − 2`, y 8..36.

Pointer and keyboard:

- The fraction under the pointer is `clamp(x / w, 0, 1)` (the code maps the pointer across the whole
  width and the handle across `w − 20`; keep both).
- **Press** starts a scrub at once: the wave flattens, `scrub` returns the fraction every frame so
  the elapsed time can follow, and the handle follows the pointer, also outside the bar's rect.
  **Release** returns `seek` with the last fraction. A click is a press and a release, so it seeks.
  Esc during a scrub cancels it.
- After a seek the screen keeps showing the target until the player reports a position other than
  the one it had when the seek was sent, so the handle does not jump back (`SeekSection` · `held`).
- **Hover**: a tooltip follows the pointer's x, 8 above the bar's rect, with the time under the
  pointer in `figures` (`format_duration(fraction × duration_ms)`). It shows without the usual delay
  and stays through a scrub. The cursor stays the arrow.
- **Focus**: Tab reaches the bar; the ring goes round its 44-tall rect with 4 pt corners. ← and →
  seek 5 s back and forward, Home seeks to the start. ⇧⌘← and ⇧⌘→ still seek 10 s from anywhere.
- Accessible name `label`: "Seek in Lights Over the Water" (`now_playing_seek_cd`); value 0 to 1.

#### `seek_times`

`seek_times(ui, elapsed, total)`: the two times in `figures` in `onSurfaceVariant`, the elapsed one
at the start edge and the length at the end edge, in a row 15 tall directly under the seek bar.

#### `linear_progress` and `wavy_linear_progress`

`linear_progress(ui, progress)`: 4 tall. The done part is a 4 pt line with round caps in `primary`
from 2 to `w × p − 2`; after a 4 pt gap the track is `secondaryContainer` to `w − 2`; a filled circle
of radius 2 in `primary` sits at (`w − 2`, centre), the stop dot.

`wavy_linear_progress(ui, progress, running, seek: Option<SeekSpec>) -> Option<SeekResponse>`, 10 tall,
for a long job that is running and for a song's position where there is no seek bar. With
`p = clamp(progress, 0, 1)` and `cy = 5`:

1. The wave in `primary` from x 1.2 to `w × p − 1.2`: wavelength 10, amplitude 2, stroke 2.4, round
   caps. Flat when not `running`.
2. The track: a 4 pt line with round caps in `secondaryContainer` from `track_start + 2` to `w − 2`,
   where `track_start = w × p + 4` when `p > 0` and 0 when not; only when `track_start < w`.
3. The stop dot: a filled circle of radius 2 in `primary` at (`w − 2`, `cy`), always.

On Android this line never seeks. On desktop the player bar and the lyrics bar pass `seek`, because
a mouse user expects a position line to take a click:

- The hit area is the line's rect grown to 24 tall. Hovered, focused or pressed, a handle is drawn:
  a 4 × 16 bar with 2 pt corners in `primary` at `x = clamp(w × p, 2, w − 2)`, the wave ending 6
  before it and the track starting 6 after it.
- Press, drag, release, the hover tooltip and the arrow keys behave as on `seek_bar`. While
  scrubbing, the wave is flat and the elapsed time beside the line follows the pointer.

#### `now_playing_wave`

`now_playing_wave(ui, playing, color)`: 20 × 10. The wave from x 1.2 to 18.8, centre y 5, wavelength
10, amplitude 2, stroke 2.4, round caps, in `primary` unless a colour is given. Flat when paused. It
sits over the current row's cover (on `secondaryContainer` at 80%) or in place of its track number.

#### `loading_indicator`

`loading_indicator(ui, contained, size = 48)`: one shape that morphs through seven while it turns,
for waits under about five seconds (the library scan, downloading lyrics). With `t` the milliseconds
since it appeared:

```
index  = floor(t / 650)
within = (t mod 650) / 650
morph  = ease(min(within / 0.7, 1))            ease = cubic-bezier(0.4, 0, 0.2, 1)
radii  = lerp(shape[index mod 7], shape[(index + 1) mod 7], morph)      180 radii each
turn   = t / 1000 × 1.6 + index × π/4 + morph × π/4                      radians
point i = centre + (active / 2) × radii[i] × (cos(2π i / 180 + turn), sin(2π i / 180 + turn))
```

`active` is 38, or 30 when `contained`. Fill the outline in `primary`; when `contained`, first fill
a circle of the full size in `primaryContainer` and draw the shape in `onPrimaryContainer`. Each
shape is a radius per angle `a`, scaled so its largest radius is 1 (`Shapes.kt` · `LoaderShapes`):

| # | Shape | Radius at angle `a` |
|--:|---|---|
| 0 | burst | `BurstShape`'s polygon, resampled to 180 radii (`RadialShape.fromPolygon`) |
| 1 | cookie | `CookieShape`'s polygon, resampled the same way |
| 2 | soft pentagon | `s = 2π/5`; `l = ((a + π/2) mod s) − s/2`; `r = 0.65 × cos(s/2) / cos(l) + 0.35 × 1.08 × cos(s/2)` |
| 3 | pill | the distance from the centre to the edge of a stadium (straight half-length 0.38, end radius 0.62) along the direction `a − π/4` |
| 4 | eight lobes | `1 − 0.10 × (1 − cos(8a)) / 2` |
| 5 | four lobes | `1 − 0.22 × (1 − cos(4a)) / 2` |
| 6 | oval | `1 / sqrt(cos²a + (sin a / 0.82)²)` |

The outlines are not convex, so do not use `Shape::convex_polygon`: build an `egui::Mesh` fan from
the centre to the 180 points (every outline is star-shaped about its centre) and stroke the outline
with a 1 px closed line of the same colour to soften the edge. Accessible name "Loading". With
"reduce motion" on it holds shape 1 and only turns.

### Now Playing

Ports `ui/expressive/ExpressiveNowPlayingWide.kt` · `ExpressiveNowPlayingWide` and `Player`,
`ui/expressive/ExpressiveNowPlaying.kt` (`Header`, `EqualiserIndicator`, `CoverPager`, `TitleBlock`,
`InlineLyric`, `SeekSection`, `Tools`, and for the column fallback `NowPlayingPage`, `LyricsCard`,
`ArtistCard`, `CreditsCard`, `CompactHeader`), chosen by `ui/NowPlaying.kt` · `NowPlayingScreen`
(model `ui/model/NowPlayingModel.kt` · `NowPlayingState` / `NowPlayingActions`; the end half also
reads `QueueState` and `LyricsScreenState`).

A full-window overlay on the `surface` of the cover's scheme, light or dark with the app. It covers
the rail and the player bar; the title strip stays above it for the traffic lights and for dragging.
While the window is wider than it is tall, which every frame size is, it is two halves: the player at
the start, the queue or the lyrics at the end. A window taller than wide gets the
[column fallback](#column-fallback).

It rises from the bottom on `OVERLAY` and closes with Esc, ⇧⌘P or its close button. It swallows
every click, so nothing under it reacts. It is drawn only while a song is queued.

#### The player's size rule

`Player` sizes the cover from the height it has. `compact` is a window under 840 tall.

```
fixed  = 313 when compact, 393 when not          everything in the column but the cover
room   = H − TITLE_STRIP − 64 − fixed            64 is the header
side   = min(floor(room / 8) × 8, 440, W/2 − 128);  no cover at all when side < 96
column = max(side + 80, 320) + 48                80 = 8 + the next cover's 72; 320 = the transport paused
x0     = (W/2 − column) / 2                      the column is centred in the start half
```

Everything in the column is inset 24 from `x0` and from `x0 + column`. `fixed` is the sum of the
gaps and heights in the table's y columns; set the title in a 36-tall box, the artist in 24 and the
times in 15 so the sums hold (a single line takes the font's own height on Android, which is what
`CompactFixed` and `RoomyFixed` budget).

| | 1280 × 800 | 960 × 640 | 1600 × 1000 |
|---|---|---|---|
| `compact` | yes | yes | no |
| `side` (cover) | 392 | 232 | 440 |
| `column`, `x0` | 520, 60 | 368, 56 | 568, 116 |
| Header | x 0..640, y 28..92 | x 0..480, y 28..92 | x 0..800, y 28..92 |
| Cover | x 84..476, y 92..484 | x 80..312, y 92..324 | x 140..580, y 96..536 |
| Next cover | x 484..556, y 92..484 | x 320..392, y 92..324 | x 588..660, y 96..536 |
| Line being sung | not shown | not shown | x 140..660, y 562..582 |
| Title | x 84..556, y 500..536 | x 80..400, y 340..376 | x 140..660, y 592..628 |
| Artist | y 538..562 | y 378..402 | y 630..654 |
| Seek bar | x 84..556, y 570..614 | x 80..400, y 410..454 | x 140..660, y 664..708 |
| Times | y 614..629 | y 454..469 | y 708..723 |
| Transport | y 641..721, centred on x 320 | y 481..561, centred on x 240 | y 745..825, centred on x 400 |
| Tools row | x 84..556, y 733..789 | x 80..400, y 573..629 | x 140..660, y 845..901 |
| Room left under it | 11 | 11 | 99 |
| Switch | x 656..976, y 40..80 | x 496..816, y 40..80 | x 816..1136, y 40..80 |
| End half's panel | x 640..1272, y 92..800 | x 480..952, y 92..640 | x 800..1592, y 92..1000 |
| Queue rows | x 656..1256 | x 496..936 | x 816..1576 |
| Lyric lines | x 664..1248 | x 504..928 | x 824..1568 |

- Gaps, compact: cover, 16, title, 2, artist, 8, seek bar, times, 12, transport, 12, tools, 8.
- Gaps, not compact: 4, cover, 26, the sung line's row (20) and 10, title, 2, artist, 10, seek bar,
  times, 22, transport, 20, tools, 24. When the sung line's row is not laid out (see Title block),
  everything from the title down sits 30 higher; the cover does not change size.
- At 960 × 640 the column is as wide as the transport (320), wider than the cover and its
  neighbour (312), so the cover starts at the column's start, in line with the title.
- The column is aligned to the top of the half; spare height is left under the tools row.
- On Windows and Linux `TITLE_STRIP` is 0: the header is y 0..64, the covers are 416, 256 and 440,
  and the rest follows from the gaps.

#### Header

A 64-tall row across the start half, 8 at the sides, 4 between parts:

1. `icon_button(keyboard_arrow_down)`, tooltip "Close player" (`now_playing_close_cd`) with "Esc".
2. A column filling the rest: "Playing from" (`now_playing_playing_from`) in `labelMedium` in
   `onSurfaceVariant`, over a row of the context's glyph (18 pt, `primary`), 6, and the context's name
   in `context` (14/20, weight 600) in `onSurface`, one line with an ellipsis.
3. The equaliser pill, only while it applies (below).
4. `icon_button(more_vert)`, tooltip "More options for Lights Over the Water"
   (`more_options_for_cd`). It opens the menu below with the menu's top end corner at the button's
   bottom end corner.

**The context** (`contextSymbol`, `contextLabel`, `contextKindOf`). The player keeps only a name; the
kind is worked out from it, in this order:

| Kind | When | Glyph | Name shown |
|---|---|---|---|
| none | the name is null | none | "Your library" (`context_your_library`) |
| Radio | the name starts "Radio · " | `sensors` | "Radio · %1$s" (`context_radio`) with what follows " · " |
| Favourites | the name is "Favourites" (or "Liked Songs" from an old saved queue) | `favorite` | "Favourites" (`context_favourites`) |
| Other | "Recently played", "Start listening", "Search results", "All songs", "Your top songs", "On repeat", "Haven't heard in a while", "Newly added" | none | the name |
| Album, Artist, Folder | the name is the song's own album, one of its artists, or its folder | `album`, `person`, `folder` | the name |
| Playlist | the name is one of the playlists | `playlist_play` | the name |
| Album, Artist, Folder | any album, artist or folder in the library has that name | as above | the name |
| Other | anything else | none | the name |

**The equaliser pill** (`EqualiserIndicator`). Shown while the equaliser is on and the song plays
with a setting of its own or its album's (`NowPlayingState.equaliser` is `Song` or `Album`; never for
a file opened from outside the library). A 32-tall pill in a 48-tall slot on `surfaceContainerHigh`,
10 at the start, 12 at the end: `equalizer` at 18 pt in `primary`, 6, "This song"
(`equaliser_indicator_song`) or "This album" (`equaliser_indicator_album`) in `labelMedium` in
`onSurfaceVariant`. It fades in and out on `DEFAULT_EFFECTS` without sliding, and keeps its last
label while fading out. With no such setting nothing is laid out and the context name has the
width. Click opens the [Equaliser](#equaliser) dialog. Tooltip "Equaliser. This song has its own
setting." (`equaliser_indicator_song_cd`) or "Equaliser. This song plays with its album's setting."
(`equaliser_indicator_album_cd`), with "⇧⌘E".

Android has no indicator in the header for the sleep timer or for transitions, and desktop adds
none: the sleep timer's state is in the menu, and a Smart transition is the dot on the seek bar.

**The menu.** Android opens the track menu sheet with two extra rows at its head
(`TrackMenuRequest(fromNowPlaying = true)`, `ExpressiveSheets.kt` · `ExpressiveTrackMenu`). On desktop
it is a `menu` of 40-tall items. A row's second line on Android becomes trailing text in
`labelMedium` in `onSurfaceVariant` at the item's end.

| # | Glyph | Item | Trailing text | Does |
|--:|---|---|---|---|
| 1 | `bedtime`; filled and `primary` while a timer is set | "Sleep timer" (`sleep_timer`) | the timer's summary (see [Sleep timer](#sleep-timer)), updated every second | opens the Sleep timer dialog |
| 2 | `equalizer`; `primary` while the equaliser is on | "Equaliser" (`equaliser`) | "Off" (`equaliser_off`), the default's preset name, "This song · Vocal" (`equaliser_state_song`) or "This album · Vocal" (`equaliser_state_album`) | opens the Equaliser dialog |
| | separator | | | |
| 3 | `sensors` | "Start radio" (`menu_start_radio`) | | starts radio from the song |
| 4 | `playlist_play` | "Play next" (`menu_play_next`) | | snackbar "Playing next" (`message_playing_next`) |
| 5 | `queue_music` | "Add to queue" (`menu_add_to_queue`) | | snackbar "Added to queue" (`message_added_to_queue`) |
| | separator | | | |
| 6 | `favorite`; filled and `primary` when liked | "Add to favourites" (`favourite_add`) / "Remove from favourites" (`favourite_remove`) | | toggles |
| 7 | `playlist_add` | "Add to playlist" (`menu_add_to_playlist`) | | opens the playlist picker dialog |
| 8 | `language` | "Language: Tamil" (`menu_language`) | | opens the language dialog |
| | separator | | | |
| 9 | `album` | "Go to album" (`menu_go_to_album`), when the album is in the library | the album's name | closes the overlays, opens the album |
| 10 | `person` | "Go to artist" (`menu_go_to_artist`), when one of the song's artists is in the library | the artist's name | closes the overlays, opens the artist |
| 11 | `share` | "Share" (`menu_share`), for a song in the library | | opens the share dialog |

Items 3 to 11 are the track menu; if its own section lists them differently, that section wins. A
file opened from outside the library shows items 1 and 2 only. The menu and every dialog it opens
are drawn on the cover's scheme.

#### Cover pager

Android's pager swipes between songs. Desktop has no swipe, and keeps the picture: the song's cover,
and after it, 8 on, a 72-wide slice cut from the middle of the next queue entry's cover. The song
before stays out of sight.

- **Playing**: the cover is `side` square with 28 pt corners. The slice is 72 × `side` with 20 pt
  corners and shows the middle 72 pt of the next cover drawn at `side`.
- **Paused**: every cover steps back to 86% about the centre of its own slot and its corners go
  from 28 to 41.28 (48 × 0.86; 41 in egui), on `FAST_SPATIAL`. At 1280 × 800 the cover is 337.12
  square at x 111.44..448.56, y 119.44..456.56. The slice keeps its x and its 72 width and its 20 pt
  corners, becomes 86% as tall, centred on the cover's middle line, and shows the middle 72 pt of the
  next cover drawn at 86%. The scale never passes 100% while the spring overshoots; the corner uses
  the factor clamped to 0..1.
- **The slice is a button.** Click skips to the next song without changing whether it is playing
  (`NowPlayingActions.skipTo(currentIndex + 1)`). Hover and pressed draw the state layer in
  `onSurface` on the slice; tooltip "Next ⌘→" (`next`). Clicking the cover itself does nothing.
- **When the song changes by one place** (the slice, next, previous, a song ending), the covers
  slide: going forward the slice widens into the full cover as it moves to the main slot, its
  corners going from 20 to 28, while the old cover leaves past the start edge of the pager, clipped
  there; going back the reverse. Use a critically damped spring of stiffness 1500 (the Compose
  pager's default). A change of more than one place swaps the covers with no slide.
- **Last song in the queue**: no slice; the cover stays where it is.
- **No art**: `cover`'s placeholder, `surfaceContainerHighest` with `music_note` at 46% of the
  side in `onSurfaceVariant`, in the same shapes; a slice of it is the same cut. The scheme stays the
  app's.
- The pager clips at 24 in from the column's edges, so nothing shows past the slice.

Drawing: paint each cover as a textured `RectShape` with a `CornerRadius` and a `uv` rect. The main
cover uses the whole texture. The slice uses `u = 0.5 ± 36 / (side × scale)`, `v = 0..1`. During a
slide interpolate the rect, the corner and the `uv` rect together with one fraction.

#### Title block

- **The line being sung** (`InlineLyric`), above the title. Only when all of these hold: the window
  is 840 tall or more, the end half shows Up next (with Lyrics there it would say the same thing
  twice), and the song has synced lyrics. A row 20 tall with 10 under it: `lyrics` at 18 pt in
  `primary`, 8, the line in `context` in `primary`, one line with an ellipsis. Through a blank line
  and before the first line the row is empty but keeps its place, so the title does not jump. A song
  with plain lyrics or none has no row at all.
- **Title**: `narrowing_text` in `playerTitle` (32/40, weight 700, round, tracking −0.3) in
  `onSurface`: full width if it fits on one line, else the 75 instance, else the 50, else the 50 with
  an ellipsis. Tooltip with the full title when truncated.
- **Artist**: `bodyLarge` in `onSurfaceVariant`, one line, 2 under the title. When the song has an
  artist in the library it is a text link: pointing-hand cursor, underlined on hover, and a click
  closes the overlays and opens the song's first artist.

#### Seek bar and times

`seek_bar` across the column's inner width (472, 320 and 520 at the three sizes), then `seek_times`.
While scrubbing, the elapsed time shows the position under the pointer. `mark` is
`transitionAtMs / duration` when the player has planned a Smart transition out of this song (see
[Transition indicators](#transition-indicators)). The position is read from the player on every
painted frame while playing.

#### Transport

`transport`, inset 24 like the rest. Previous restarts the song when it is more than 3 s in.

#### Tools row

A 56-tall pill on `surfaceContainer`, 12 at the sides, its buttons spread from edge to edge
(`Arrangement.SpaceBetween`). From the start:

| Button | Kit | Tooltip | Notes |
|---|---|---|---|
| Shuffle | `toggle_button(shuffle)` | "Turn shuffle on ⌘S" (`now_playing_shuffle_on_cd`) / "Turn shuffle off ⌘S" (`now_playing_shuffle_off_cd`) | On: 12 pt corners, `primary`, the glyph filled in `onPrimary` |
| Repeat | `toggle_button(repeat)`, or `repeat_one` for one | "Repeat off, click to repeat all ⌘R" (`desktop_repeat_off_cd`), "Repeat all, click to repeat one ⌘R" (`desktop_repeat_all_cd`), "Repeat one, click to turn off ⌘R" (`desktop_repeat_one_cd`) | On unless off. Steps off, all, one, off. Android's strings say "tap" |
| Heart | `heart_button` | "Add to favourites ⌘L" / "Remove from favourites ⌘L" | |
| Queue | `icon_button(queue_music)` | "Up next ⇧⌘U" (`player_panel_up_next`) | Two halves: switches the end half to Up next. Column fallback: opens the Queue overlay, tooltip "Open queue ⇧⌘U" (`now_playing_open_queue_cd`) |
| Volume | the player bar's volume button | as on the bar | Desktop only: Now Playing covers the bar. Its pop-over opens 8 above the tools row, centred on the button |

#### The end half

x `W/2` to `W − 8`, on the page, not on a card.

- **Switch row**, y 28..92: `connected_button_group` 320 wide with "Up next"
  (`player_panel_up_next`) and "Lyrics" (`lyrics_title`), its segments 40 tall at y 40..80, starting
  16 into the half. The selected segment is `primary` with a tick; the other is
  `surfaceContainerHigh`. Now Playing opens on Up next. ⇧⌘U and ⇧⌘L pick a panel while Now Playing is
  open, and ← and → move between the segments when the switch has focus.
- **Full-window lyrics button**: only with Lyrics selected, at the row's end: `icon_button(open_in_full)`
  in the slot x W−72..W−24, y 36..84, tooltip "Open lyrics full screen" (`lyrics_open_full_screen_cd`).
  It opens the [Lyrics](#lyrics) overlay over Now Playing; Esc comes back here.
- **Up next**: the [Queue](#queue)'s list, from y 92 to the window's bottom edge, 24 under its last
  row. It has no bar and no close button; closing Now Playing closes it.
- **Lyrics**: the [Lyrics](#lyrics) body (synced, plain, or the download state) from y 92 to the
  bottom edge, with the first line 22 down and its top and bottom 24 faded out.

#### States

- **Paused**: the cover and the slice step back and round (above), the play control widens to 152 and
  goes round, the seek wave lies flat.
- **Radio**: the context reads "Radio · Lights Over the Water" with `sensors`. The queue keeps ten
  songs up next, adding to the end as songs play. Snackbars: "Radio couldn't read this song"
  (`message_radio_unreadable`), "Radio is using %1$s of %2$s songs until analysis finishes"
  (`message_radio_partial`).
- **Autoplay**: when an ordinary queue reaches its last song with repeat off and Autoplay on, radio
  carries on from that song and the context changes to the radio's name.
- **Smart shuffle**: the shuffle toggle is on, and songs it added from outside the collection carry
  the smart-pick mark in the queue. Turning shuffle off takes those songs out of the queue, except
  one that is playing. It is started from a playlist's or Favourites' menu, not here.
- **A song with its own equaliser setting**: the pill in the header.
- **A Smart transition planned**: the dot on the seek bar.
- **No art**: the placeholder cover on the app scheme.
- **A file that cannot be played**: snackbar "Skipped Lights Over the Water because it can't be
  played" (`message_skipped`; "a song" (`message_skipped_fallback`) for a file with no title), the
  file leaves the queue and the next one plays.
- **The queue empties**: Now Playing closes with the player bar.
- **Song changes**: every role moves to the new cover's scheme on `SLOW_EFFECTS`.
- **Snackbar** while Now Playing is open: 24 above the window's bottom edge, centred in the window,
  in the cover scheme's `inverseSurface` and `inverseOnSurface`.

#### Interaction

- Focus order: close, equaliser pill, menu, the slice, artist, seek bar, previous, play, next,
  shuffle, repeat, heart, queue, volume, the switch, the full-window button, then the panel's rows or
  lines.
- Space, ⌘←, ⌘→, ⇧⌘←, ⇧⌘→, ⌘S, ⌘R, ⌘L, ⌘↑, ⌘↓ work as everywhere. ⇧⌘E opens the equaliser and ⇧⌘T
  the sleep timer, on the cover's scheme.
- Android's pull down to close and swipe on the cover do not exist here.
- Dropping audio files on the window plays them, as on the shell.

#### Column fallback

A window taller than it is wide (it is at least 960 wide, so over 960 tall) gets
`ExpressiveNowPlaying` with a column: the phone's page, centred, at most 576 wide, scrolling as one
page.

- Header as above, 576 wide. The cover is `clamp(576 − 88, 160, 480) = 480` square, 20 in from the
  column's start, 4 under the header; the next cover's slice is 40 wide, 8 after it, with 20 pt
  corners. Paused and click behaviour as above.
- Then the title block (26 above, the sung line always allowed), the seek bar (10 above), the
  transport (22 above) and the tools row (20 above, 24 below), each inset 24. The gaps are kept, not
  spread.
- Then the cards, 16 at the sides, 12 apart, 28 under the last:
  - **Lyrics** (`info_card` with `lyrics` and "Lyrics" (`lyrics_title`)): with synced lyrics, four
    lines from the one being sung, the first in `onSurface` and the rest in `outline`, in
    `titleLargeEmphasized`, at most two rows each, 10 apart, "♪" (`lyric_blank_line`) for a blank
    line; with plain lyrics the text, at most four rows; "This song is instrumental."
    (`lyrics_instrumental`); or the note and download action of [No lyrics](#no-lyrics) (the button
    16 under the note, the loading indicator 12 under it). With lyrics, a tonal button "Open lyrics"
    (`lyrics_open`) with `open_in_full` after the label opens the Lyrics overlay.
  - **About the artist**, only when the artist is in the library: `surfaceContainer`, 28 pt corners,
    20 padding, 16 between parts: `artist_cover` 88; "About the artist" (`now_playing_about_artist`)
    in `labelMedium` in `onSurfaceVariant`, the name in `titleLargeEmphasized` (two rows at most),
    "12 songs in your library" (`now_playing_artist_songs`) in `bodyMedium` in `onSurfaceVariant`;
    `arrow_forward`. Click opens the artist.
  - **Credits** (`info_card`, "Credits" (`now_playing_credits`)): label over value pairs, 8 above
    and below each, label in `labelMedium` in `onSurfaceVariant`, value in `bodyLarge`: "Performed by"
    (`now_playing_performed_by`), and "Composer" (`now_playing_composer`), "Album"
    (`now_playing_album`), "Year" (`now_playing_year`), "Genre" (`now_playing_genre`) where the tags
    have them.
- **Compact header**: once the page has scrolled the title out of view, a bar slides down from the
  top on `DEFAULT_SPATIAL`: `surfaceContainerHigh` across the window, 28 pt bottom corners, covering
  the title strip; inside the 576 column a 72-tall row, 24 at the start, 10 at the end, 6 between
  parts: the title in `compactTitle` over the artist in `bodySmall`, `heart_button`, and
  `play_button` at `Small` with its ring showing the position.
- The two-halves layout has none of these cards, on Android's tablet as here.

### Queue

Ports `ui/expressive/ExpressiveQueue.kt` (`ExpressiveQueue`, `QueuePage`, `QueueList`, `QueueBar`),
chosen by `ui/QueueScreen.kt` (model `ui/model/QueueModel.kt` · `QueueState`, `UpNextRow`,
`QueueActions`). `ui/model/QueueAction.kt` · `queueSong` is "Add to queue" for a swipe on a song row
elsewhere; desktop reaches it from the track menu.

The song playing and everything after it, in play order (the shuffled order while shuffle is on). It
is drawn on the cover's scheme, as the end half of Now Playing and as its own full-window overlay
from the player bar's queue button or ⇧⌘U while Now Playing is closed.

#### As a full-window overlay

On `surface`, rising on `OVERLAY`. The bar and the list are one centred column at most 720 wide:
x 280..1000 at 1280, x 120..840 at 960, x 440..1160 at 1600.

- **Bar** (`QueueBar`), y 28..92, inside the column, 8 at the sides, 4 between parts:
  `icon_button(keyboard_arrow_down)`, tooltip "Close queue" (`queue_close_cd`) with "Esc"; then
  "Queue" (`queue_title`) in `titleLargeEmphasized`, over the context's glyph (16 pt, `primary`), 6,
  and its name in `labelMedium` in `onSurfaceVariant`, one line. Glyph and name as in Now Playing's
  header.
- **List**, y 92 to the bottom edge, 40 under its last row. Rows are 16 in from the column's edges:
  x 296..984 at 1280.
- Esc, ⇧⌘U or the close button closes it. With nothing queued, ⇧⌘U still opens it, on the app
  scheme, showing the bar and the empty state.

#### The list

Top to bottom (`QueueList`):

1. `list_label` "Now playing" (`queue_now_playing`): 48 tall.
2. **The song playing**, a group of one row: `song_row` with its cover, `current`, and `playing`
   while it plays: `secondaryContainer`, the title in `rowTitleCurrent`, the wave over the cover.
   Trailing: the smart-pick mark when smart shuffle added it, then `icon_button(more_vert)`
   ("More options for Lights Over the Water" (`more_options_for_cd`)). A click on the row does
   nothing. The button and a right click open the track menu for the song (without the sleep timer
   and equaliser items).
3. **Up next heading**, 48 tall: `list_label` "Up next, 11 songs" (`queue_up_next`; "Up next, 1 song"
   for one), and at its end, 20 in from the list's edge, a text `button` "Clear" (`queue_clear`).
   Clear keeps the song playing and drops everything after it, and stops radio, which would refill
   the list. No confirmation.
4. **The rows**, one group: `song_row` with a 48 cover, title over artist. Trailing, from the row's
   text to its end: the smart-pick mark; the remove button's 40 slot; the drag handle's 48 slot.
   The row ends 4 after the handle.

#### Row parts and actions

- **Click a row**: jumps to that song and plays it (`QueueActions.jumpTo`). Enter does the same on
  the focused row.
- **Smart-pick mark** (`RowSmartPickMark`): `sensors` at 20 pt in `primary`, tooltip "Added by smart
  shuffle" (`queue_smart_pick_cd`). On rows whose song is in `PlayerUiState.smartPicks`.
- **Drag handle** (`RowDragHandle`): `drag_handle` at 24 pt in `onSurfaceVariant` in a 48 slot, grab
  cursor, tooltip "Drag Porch Light to reorder" (`drag_to_reorder_cd`).
- **Reorder**: drag by the handle or by the row after 4 pt of movement. The row lifts: all four
  corners 20, `surfaceContainerHighest`, `Elevation::Level3`, the dragged state layer, the grabbing
  cursor. It follows the pointer vertically inside the list and the others make room on
  `DEFAULT_SPATIAL`. The list scrolls when the pointer is within 48 of its top or bottom edge. While
  a row is held the list keeps the order being dragged even if the queue changes under it. Release
  drops it: `QueueActions.move(from_queue_index, to_up_next_position)`. Esc during the drag puts it
  back. The song playing cannot be moved and nothing can be dropped above it. ⌥↑ and ⌥↓ move the
  focused row one place.
- **Remove**. Android swipes the row either way over an `errorContainer` strip reading "Remove"
  (`queue_remove`). Desktop removes a row in any of these ways, each calling
  `QueueActions.remove(queue_index)` with no confirmation:
  - a standard `icon_button(close)` in the slot before the handle, drawn only while the row is
    hovered or focused (the slot is always laid out, so the title does not shift), tooltip "Remove
    from queue ⌫" (`desktop_queue_remove`);
  - Delete or ⌫ on the focused row, after which focus goes to the row that took its place, or to the
    one before when it was the last;
  - "Remove from queue" (`desktop_queue_remove`) with `delete`, as the first item of the row's
    context menu, above a separator and the track menu's items.
  The row fades out on `FAST_EFFECTS` and the rows below close up on `DEFAULT_SPATIAL`. Removing one
  song from a radio queue tells radio "less like this"; clearing the list stops it.
- **Right click a row**: that menu, at the pointer.
- The same song can be queued twice. A row's identity is its library key plus which occurrence it
  is (`UpNextRow.id`, "key#2"), so focus, hover and drag follow the right copy.

#### States

- **Nothing up next**: in place of the heading and rows, 48 under the playing row, `empty_state`
  with the 128 clover, `queue_music`, and "Nothing up next" (`queue_nothing_up_next`) with no body.
- **Nothing queued at all**: no "Now playing" label and row either; the empty state alone.
- **Paused**: the playing row's wave lies flat.
- **Radio**: new rows appear at the end as songs play, ten up next at most.
- **Song changes**: the first row up next becomes the playing row; rows keep their keys, so nothing
  flashes.

#### Scrolling and keys

The list scrolls; the bar and, in Now Playing, the switch row stay. Arrow keys move focus between
rows, Home and End jump, Enter plays, Delete removes, ⌥↑ and ⌥↓ move. Nothing can be dropped into the
queue from outside the window beyond the shell's rule for audio files.

At 960 × 640 the overlay's column is still 720 and the end-half rows are 440 wide. At 1600 × 1000
the column is 720 and the end-half rows are 760 wide, in one column.

### Lyrics

Ports `ui/expressive/ExpressiveLyrics.kt` (`ExpressiveLyrics`, `LyricsBeside`, `LyricsPage`,
`LyricsBody`, `SyncedLyrics`, `SyncedLine`, `PlainLyrics`, `NoLyrics`, `TopBar`, `BottomBar`,
`PaneSeek`), chosen by `ui/LyricsScreen.kt` (model `ui/model/LyricsModel.kt` · `LyricsState`,
`LyricsActions`, `LyricsScreenState`, `LyricsScreenActions`).

The words of the song that is playing, on the cover's scheme: synced lines that follow playback,
plain text, or the action that downloads them. The body is the same in the full-window overlay and in
Now Playing's end half.

#### Full-window layout

While the window is wider than tall (`LyricsBeside`): a 360 start pane holding one card, and the
lines in the rest. On `surface`, rising on `OVERLAY`; everything starts 8 under the title strip.

```
1280 × 800
x 24..352, y 36..792      the card: surfaceContainer, corners 28, padding 16 (inner x 40..336)
  y 52..100               close, in a 48 slot at the card's start
  y 104..400              cover, 296 square, corners 28
  y 416..444              title
  y 444..468              artist
  y 476..520              seek bar
  y 520..535              times
  y 551..631              transport
x 360..1280, y 36..800    the lines' area, top and bottom 24 faded out
  x 476..1164             the lines' column, 688 wide; text x 500..1140
```

- **Close**: `icon_button(keyboard_arrow_down)`, tooltip "Close lyrics" (`lyrics_close_cd`) with
  "Esc".
- **Cover** (`CoverToFit`): `clamp(H − 359, 96, 296)` square, centred in the card when narrower than
  296, and left out when `H − 359 < 96`. 359 is the title strip, the 8 above and the 8 under the
  card, the card's padding, and the 283 of everything else in the card; measure that rest rather
  than hard-code it if a text style changes.
- **Title** in `titleLargeEmphasized`, one line; **artist** in `bodyLarge` in `onSurfaceVariant`, one
  line; 16 above the title, 8 under the artist.
- **Seek bar and times** as in Now Playing, with no transition mark; 16 under them, `transport`.
  The card's inner width is 296, which is the transport's width while playing. Here the play control
  stays 128 × 80 when paused and only its corner changes, because 152 does not fit; Android squeezes
  the next button to 52 instead.
- If the card's content is taller than the card, the card scrolls.
- **The lines' column** is at most 688 wide (640 of text with 24 at each side), centred in the area
  after the pane.

| | 960 × 640 | 1280 × 800 | 1600 × 1000 |
|---|---|---|---|
| Card | y 36..632 | y 36..792 | y 36..992 |
| Cover | 281, x 47.5..328.5, y 104..385 | 296 | 296 |
| Lines' column | x 360..960 (600) | x 476..1164 | x 636..1324 |
| Text | x 384..936 | x 500..1140 | x 660..1300 |

At 960 × 640 everything under the cover in the card sits 15 higher than at 1280 × 800 and the
transport ends at y 616, 16 above the card's bottom edge.

**A window taller than wide** (`LyricsPage` with a column): the lines in a centred column at most
640 wide between two bars that span the window.

- Top bar: `surfaceContainer`, 28 pt bottom corners, from the window's top edge; a 64 row under the
  title strip, 8 at the start, 16 at the end, 4 between parts: the close button, then the title in
  `compactTitle` over the artist in `bodySmall` in `onSurfaceVariant`.
- Bottom bar: `surfaceContainer`, 28 pt top corners, 88 tall, 24 at the start, 20 at the end, 12
  between parts: the elapsed time, `wavy_linear_progress`, the length (both `figures` in
  `onSurfaceVariant`), then 8 and `play_button` at `Large`. On Android this line only shows the
  position; on desktop it also seeks.
- The lines scroll under both bars: the first line is 22 under the top bar.

#### Synced lines

A scrolling list of `SyncedLine`s, 24 at the sides, the first one 22 down, and half the area's height
of space under the last so the last lines can reach the anchor.

| State | When | Style | Colour | Space above, below |
|---|---|---|---|---|
| Upcoming | after the line being sung | `lyricLine` (24/32, weight 500) | `onSurfaceVariant` | 0, 14 |
| Sung | before it | `lyricLine` | `outline` | 0, 14 |
| Current | the line being sung | `lyricCurrent` (34/40, weight 700, round, tracking −0.3) | `primary` | 4, 20 |

- The line being sung is the last one whose time is at or before the position
  (`LrcParser.lineAt`); none before the first line's time. Check at least five times a second.
- When a line becomes or stops being current, one factor moves between 0 and 1 on `DEFAULT_SPATIAL`
  and drives the size (24 to 34), the line height (32 to 40), the tracking (0 to −0.3), the weight
  (500 to 700, clamped) and the spaces above (0 to 4) and below (14 to 20). The round family takes
  over once the factor passes 0.5. With static font instances, switch from `lyricLine` to
  `lyricCurrent` at 0.5 and animate the size only. The colour moves on `DEFAULT_EFFECTS`.
- A line wraps to as many rows as it needs, start-aligned, across the column. A blank line shows "♪"
  (`lyric_blank_line`).
- **Click a line** seeks to its time. The whole width of the line is the target; hover draws the
  state layer in `onSurface` on the line's rect, grown 8 at each side, with 8 pt corners. The cursor
  stays the arrow. Tab moves through the lines and Enter seeks.
- **Auto-scroll.** The anchor is one third of the way down the lines' area. When the current line
  changes, the list scrolls on `DEFAULT_SPATIAL` so the line's top is at the anchor; if the line is
  off screen (just opened, after a seek), it jumps there with no animation.
- **Manual scrolling pauses it.** After a wheel, trackpad or scrollbar scroll the list stops
  following for 3 s from the last scroll input, then picks up at the next line change. Clicking a
  line seeks and resumes following at once. Android has no pause: it scrolls back at the very next
  line change.
- Example lines for mock data, from the demo library: "I left the porch light on for you", "the moths
  are writing letters on the glass", "every bus that turns the corner".

#### Plain lyrics

Lyrics saved without timing. The text is split into paragraphs at blank lines; each is set in
`lyricLine` in `onSurface`, wrapping, 28 under each, 24 at the sides, the first 22 down, 24 under the
last. Nothing is highlighted and nothing scrolls by itself. The text can be selected and copied.

#### No lyrics

`NoLyrics`: centred in the lines' area, 32 at the sides, starting 120 down.

1. The 128 clover on `secondaryContainer` with `lyrics` at 48 pt in `onSecondaryContainer`.
2. 24, then one sentence in `bodyLarge` in `onSurfaceVariant`, centred:

| State | Sentence | Action |
|---|---|---|
| Never looked up (`checked` false) | "Download once and they stay on this computer." (`desktop_lyrics_not_downloaded`; Android's `lyrics_not_downloaded` says "this phone") | filled `button` "Download lyrics" (`lyrics_download`) with `download` before the label |
| Looked up, nothing found | "No lyrics were found for this song." (`lyrics_not_found`) | outlined `button` "Download lyrics" with `refresh`, a retry |
| Instrumental | "This song is instrumental." (`lyrics_instrumental`) | the outlined retry |
| Downloading | the sentence it had | `loading_indicator` in place of the button |

3. 24, then the action.

"Download lyrics" acts on this one song (`LyricsActions.download`): it reads the song's own files
first, then looks it up on LRCLIB with the title, artist, album and length. Found: the lines replace
this state. Not found: snackbar "No lyrics found for Lights Over the Water"
(`message_no_lyrics_found`) and the retry state. Offline: snackbar "Connect to the internet to
download lyrics" (`message_lyrics_offline`).

**Download all** is not on this screen on Android or here. It is Settings › Lyrics › "Download lyrics
for all songs" (`settings_lyrics_download_all`), specified with Settings, and the sentence that names
the source is that row's "Downloading sends each song's title, artist, album and length to
lrclib.net. Your music files are never sent." (`settings_lyrics_privacy`). The lyrics screen has no
source line.

#### In Now Playing's end half

The same body, across the half: lines x `W/2 + 24` to `W − 32`, the first line 22 under the switch
row, the anchor one third down the panel. No bars and no card; the player in the start half has the
controls. The No lyrics state starts 120 under the switch row.

#### Drawing notes

Android fades the lines out at the area's top and bottom with a destination-in gradient
(`fadeEdges`). egui has no such blend; the area's background is flat `surface`, so paint two
gradient quads over the list, each 24 tall, from `surface` at the edge to `surface` at alpha 0, as a
two-triangle mesh with vertex colours.

### Equaliser

Ports `ui/expressive/ExpressiveEqualiser.kt` (`ExpressiveEqualiserSheet`, `EqualiserTitle`,
`EqualiserScopeCell`, `EqualiserEditor`, `PresetChips`, `PresetChip`, `PresetDialogs`,
`PresetNameDialog`, `EqualiserActions`) and `ui/expressive/BandGraph.kt` · `BandGraph`, chosen by
`ui/EqualiserScreen.kt` · `EqualiserSheet` (model `ui/model/EqualiserModel.kt` ·
`EqualiserSheetState`, `EqualiserEditorState`, `EqualiserBands`, `EqRemoval`).

The equaliser for the song that is playing: a switch, the cell that says which setting the bands
change, the presets and the ten bands, and the buttons that save the curve for this song or its
album. Android shows it as a sheet over Now Playing. On desktop it is a `dialog` 720 wide.

It opens from "Equaliser" in Now Playing's menu, from the header's pill, and with ⇧⌘E. Opened while
Now Playing, the queue or lyrics is up it is on the cover's scheme; opened with ⇧⌘E over the shell it
is on the app scheme. With nothing queued, ⇧⌘E opens the [Equaliser page](#equaliser-page) instead.
It follows the player: when the next song starts it shows that song's setting. Every change is heard
at once and saved; there is nothing to confirm.

#### Layout

```
dialog 720 wide, surfaceContainerHigh, corners 28, padding 24 (inner x 24..696)
y 24..64     title row: "Equaliser", then at the end the switch, 8, the close button
y 76..148    scope cell (72)
y 150..442   editor cell (292): 4, chips row 48, band graph 228 of its 236, 12
y 442..524   actions block (82): 16, buttons 40, 10, caption 16
y 524..548   padding
```

The two cells are one group (outer corners 20, inner 4, 2 apart) and take
`surfaceContainerHighest`, one step above the dialog as the sheet's cells are above the sheet. They
span the inner width with no margin of their own.

- **Title row**: "Equaliser" (`equaliser`) in `headlineSmallEmphasized`; the kit `switch` (a tick in
  the thumb when on, a cross when off); `icon_button(close)` with tooltip "Close" (`close`). A click
  anywhere on the title or the off note toggles the switch, as the sheet's title does.
- **Off note**: while off, "Off. Choose a preset or move a band to turn it on." (`equaliser_off_note`)
  in `bodyMedium` in `onSurfaceVariant`, 2 under the title row with 16 under it, which moves
  everything below it down 26. The dialog is placed for that taller height (574) and keeps its top
  edge, so the switch does not move when the note appears. A song from outside the library has no
  actions block and the dialog is 82 shorter.
- Off, every control still works, and choosing a preset or moving a band turns the equaliser on
  (`EqualiserStore.set`).
- Esc, the close button or a click on the scrim closes it. Enter does nothing here.
- At 960 × 640 the dialog still fits (574 of the 580 the window leaves). If a window is ever shorter
  than the dialog, its content under the title row scrolls.

#### Scope cell

`equaliser_scope_cell(scope, detail)`, at least 72 tall, 16 at the sides, 12 above and below, 16
between the lead and the text. The lead is a 40 square holding a 24 pt glyph.

| Scope | Glyph | Title (`titleLargeEmphasized`) | Detail (`bodyMedium`, one line) |
|---|---|---|---|
| Default | `library_music` | "For all songs" (`equaliser_scope_default`) | "Every song without its own setting" (`equaliser_scope_default_body`) |
| Album | `album`, filled | "For this album" (`equaliser_scope_album`) | the album's name |
| Song | `music_note`, filled | "For this song only" (`equaliser_scope_song`) | the song's title |

- Default: the lead is round (corner 20) on `secondaryContainer` with the glyph in
  `onSecondaryContainer`; the cell keeps the group's colour; title `onSurface`, detail
  `onSurfaceVariant`.
- A song's or album's own: the lead has 12 pt corners on `primary` with the glyph in `onPrimary`;
  the whole cell is `primaryContainer` and both lines are `onPrimaryContainer`.
- The corner moves on `FAST_SPATIAL` and the colours on `DEFAULT_EFFECTS`, only when the scope
  changes, so a save or a removal is seen in place.

#### Preset chips

One row that scrolls sideways, 12 at its ends, chips 8 apart, each 32 tall with 8 pt corners in a
48-tall row. Exactly one is chosen (a radio group).

Order: "Custom" (`equaliser_preset_custom`) and "Save as preset" (`equaliser_save_preset`), only
while the curve matches no preset; then the user's presets, oldest first; then the built-in ones:
"Flat", "Bass boost", "Bass reducer", "Treble boost", "Vocal", "Loudness", "Acoustic", "Electronic",
"Hip-hop", "Classical", "Spoken word" (`equaliser_preset_flat`, `_bass_boost`, `_bass_reducer`,
`_treble_boost`, `_vocal`, `_loudness`, `_acoustic`, `_electronic`, `_hip_hop`, `_classical`,
`_spoken_word`). A curve is a preset when every band is within 0.05 dB of it; built-in ones are
checked first.

| Chip | Looks |
|---|---|
| Not chosen | 1 pt `outlineVariant` border, label in `labelLarge` in `onSurfaceVariant`, 16 at the sides |
| Chosen, equaliser on | filled `primary`, an 18 pt `check` then 8 then the label in `onPrimary`; 8 before the tick, 16 after the label |
| Chosen, equaliser off | the same on `secondaryContainer` in `onSecondaryContainer`, and the whole row at 50% |
| One of the user's, chosen | as chosen, ending in 6, `more_vert` at 18 pt, 6 |
| "Save as preset" | outlined, `add` at 18 pt then 8 then the label, all in `primary` |

- Click a chip: applies that curve at once (the bars ease to it over 200 ms) and turns the
  equaliser on. Clicking the chosen chip does nothing, except while off, when it turns the equaliser
  on. "Custom" does the same.
- Click the chosen chip of the user's, or right click any of the user's: a `menu` 4 under the chip
  with "Rename" (`rename`, `edit`) and "Delete preset" (`equaliser_delete_preset`, `delete`, in
  `error`).
- The row opens with the chosen chip in view and one chip before it for context. When the choice
  changes it scrolls just far enough to show the chosen chip whole; when the choice becomes "Custom"
  it scrolls to the start. The colours cross-fade on `DEFAULT_EFFECTS`.
- The row scrolls with a horizontal wheel or trackpad gesture, with shift + wheel, and with a plain
  wheel while the pointer is over it (the dialog does not scroll). ← and → move the choice.
- The chip transitions (colour and row alpha) fade on `DEFAULT_EFFECTS`.

**Preset dialogs**, 400 wide, over the equaliser dialog:

| Dialog | Title | Content | Buttons |
|---|---|---|---|
| Save | "Save as preset" (`equaliser_save_preset`) | field "Preset name" (`equaliser_preset_name_label`), empty, focused | "Cancel" (`cancel`), "Save" (`save`) |
| Rename | "Rename preset" (`equaliser_rename_preset_title`) | the same field holding the name, cursor at its end | "Cancel", "Rename" (`rename`) |
| Delete | "Delete Late drive?" (`equaliser_delete_preset_title`) | "Songs and albums saved with it keep their sound and show as Custom." (`equaliser_delete_preset_body`) | "Cancel", "Delete preset" (`equaliser_delete_preset`) in `error` |

The confirm button waits for a name that is not blank and that no other preset has, built-in or the
user's, ignoring case and spaces at the ends; a taken name shows "Another preset has this name"
(`equaliser_preset_name_taken`) under the field in `error`. Enter confirms when the name is valid. A
saved preset becomes the chosen chip.

#### Band graph

`band_graph(ui, gains: [f32; 10], on, …) -> Option<(band, gain_db)>`. One canvas, as wide as the
cell and 236 tall, pulled 8 up under the chips row. Frequency always runs low to high from the left.
With `w` the canvas width, x and y from its top left:

```
left = 30   top = 20   plot_w = w − 40   plot_h = 192   zero = 116   per_db = 8   column = plot_w / 10
band i (0..9) is centred on  cx = left + column × (i + 0.5)
bands: 31.25, 62.5, 125, 250, 500, 1000, 2000, 4000, 8000, 16000 Hz;  range −12 to +12 dB
```

In the dialog `w` is 672, so `plot_w` is 632 and a column is 63.2. Draw in this order, with
`strength` 1 while the equaliser is on and 0 while off, moving on `DEFAULT_EFFECTS`:

1. **Tracks**: for each band a 2 pt line with round caps in `outlineVariant` from (`cx`, 20) to
   (`cx`, 212).
2. **The 0 dB line**: a 1 pt line in `outline` from (30, 116) to (`w − 10`, 116).
3. **The response**, only while `strength > 0`: the engine's real response to the ten gains at 96
   frequencies spread evenly on a log scale from 31.25 / √2 Hz to 16000 × √2 Hz
   (`EqualiserBands.response`), without the pre-gain, so a flat curve lies on the line. Point `j` is
   at `x = left + plot_w × j / 95`, `y = zero − clamp(db, −14.5, 14.5) × 8`. Join the points through
   their midpoints (a quadratic through each point to the midpoint of it and the next) and stroke
   the curve 2 pt with round caps and joins in `primary` at alpha `0.8 × strength`. Fill the shape
   between the curve and the 0 dB line in `primary` at alpha `0.16 × strength`.
4. **Bars**, in `outline` mixed towards `primary` by `strength`. For a band at gain `g`, with
   `len = |g| × 8` and `grown` 0, or the press factor on the band being dragged:
   - `len ≥ 3`: `half = 7 + 2 × grown`. A rounded rect `2 × half` wide and `len` tall, from the 0 dB
     line up for a boost and down for a cut, corners `min(half, len / 2)`. Then, when `len > half`, a
     second rect `2 × half` wide and `half` tall against the 0 dB line with 2 pt corners, which
     squares off the end on the line.
   - `len < 3`: a handle, so a band at 0 can be seen and taken: `half = 8 + 2 × grown`, a rect
     `2 × half` wide and 6 tall with 3 pt corners centred on `y = zero − g × 8`.
5. **Axis labels**: "+12", "0", "−12" (a true minus sign) in `labelSmall` with tabular figures, in
   `onSurfaceVariant` at alpha `0.6 + 0.4 × strength`, right-aligned to x 24 and centred on y 20, 116
   and 212.
6. **Frequency labels**: "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k" in
   `labelSmall`, the same colour and alpha, centred on each `cx` in the 16-tall line that starts at
   y 220.
7. **Value bubble**, for the band being dragged, hovered or focused: the text "+4 dB"
   (`equaliser_db`; the figure is signed and rounded to half a decibel: "+4", "−2.5", "0") in
   `labelMedium`, weight 600, tabular. The bubble is `max(58, text + 20)` wide and 26 tall with 13 pt
   corners in `inverseSurface`, its text centred in `inverseOnSurface`. Its x is centred on `cx` and
   kept between 4 and `w − 4 − width`; its bottom edge is 8 above the bar's upper end:
   `y = zero − max(g, 0) × 8 − 8 − 26`. Its alpha is the press factor (drag) or the hover fade.

Motion: the press factor goes to 1 in 100 ms when a drag starts and back in 100 ms when it ends
(linear tweens), widening the bar from 14 to 18. A new curve from the model (a preset, the next
song, a reset) eases every band to its place over 200 ms with fast-out-slow-in; a band under the
pointer mid-drag is not moved by it.

Pointer and keyboard. The band under the pointer is `clamp(floor((x − 30) / column), 0, 9)` for any x
on the canvas.

- **Drag vertically** anywhere in a band's column, after 4 pt of vertical movement: the bar follows
  from where it is, not from where the pointer went down. With `delta = −travel / 8` decibels from
  the starting gain, the band stays put while `|delta| < 0.5` and is then
  `clamp(round(start + delta), −12, 12)`: whole decibels, and a preset's 2.5 does not jump as the
  drag begins. Grab cursor over the plot, grabbing while dragging. The model hears at most one
  change a frame and the last value on release.
- **Click** does nothing. **Double click** sets the band to 0 dB.
- **Scroll wheel over a band**: one notch is 1 dB (up is more), to a whole decibel:
  `clamp(round(g) ± 1, −12, 12)`. A trackpad moves 1 dB for every 16 pt.
- **Hover** shows that band's value bubble, with no widening.
- **Keyboard**: the graph is one Tab stop. ← and → move between bands; ↑ and ↓ change the focused
  band by 1 dB; 0 or Delete sets it to 0 dB. The focus ring goes round the focused band's column
  (x `cx − column/2 .. cx + column/2`, y 20..212, 8 pt corners) and its bubble shows.
- Accessible name per band: "31 Hz" (`equaliser_hz`) or "1 kHz" (`equaliser_khz`), value "+4 dB"
  (`equaliser_db`), a slider from −12 to 12 in steps of 1, with the action "Set to 0 dB"
  (`equaliser_band_reset`).
- Off, the bars lose the accent and the response is hidden; dragging still works and turns it on.

Drawing notes: flatten each quadratic of the response into four segments for `Shape::line`. The area
under it is not convex: build a mesh strip with two vertices per sample, one on the curve and one on
the 0 dB line. Keep the ten gains in the component's state and redraw from them during a drag; do
not rebuild the model per frame. Recompute the response only when a gain changed.

#### Actions block

`EqualiserActions`: 82 tall in every scope, so nothing above it moves when a setting is saved or
removed. A row of 40-tall buttons that share the width, 8 apart, and one caption 10 under it in
`bodySmall` in `onSurfaceVariant`, centred, two rows at most. A pressed button widens by 15% on
`FAST_SPATIAL` and its neighbours narrow.

| The song plays with | Buttons | Caption |
|---|---|---|
| The default | "Save for this song" (`equaliser_save_song`), filled; and, when its album is in the library, "Save for this album" (`equaliser_save_album`), tonal | "Saved settings come back whenever the song plays." (`equaliser_saved_note`), across the width |
| Its album's setting | "Save for this song", filled; "Use default" (`equaliser_use_default`), outlined | "Removes this album's setting" (`equaliser_removes_album`), under the second button only |
| Its own setting, album has none | "Use default", outlined, across the width | "Removes this song's setting" (`equaliser_removes_song`) |
| Its own setting over its album's | "Use album setting" (`equaliser_use_album`), outlined, across the width | "Removes this song's setting" |

- Saving gives the song or album the curve now shown. The dialog stays open, the scope cell changes
  in place, and the bands then edit that setting. If the default was changed on the way to a save,
  the default is put back as it was when the dialog opened, so those changes do not reach every
  other song (`defaultAtOpen`).
- Removing has no confirmation; the scope cell changes back in place.
- The removal button's accessible name is the label and the caption together ("Use default. Removes
  this song's setting").
- A file from outside the library has no block.

### Equaliser page

Ports `ui/expressive/ExpressiveEqualiser.kt` · `ExpressiveEqualiserPage`, `UseEqualiserRow`,
`ownRows`, `OwnSetting`, inside `ExpressiveLicences.kt` · `LargeTitlePage`, chosen by
`ui/EqualiserScreen.kt` · `EqualiserScreen` (model `EqualiserPageState` / `EqualiserPageActions`).

Settings › Playback › Equaliser: the default curve, and every album and song that has a setting of
its own. It is on the app scheme. It opens from the "Equaliser" row in Settings › Playback (whose
second line is "Off" (`equaliser_off`) or the default's preset, with "With their own setting: 4
songs, 2 albums" (`settings_equaliser_own`) under it; that row is specified with Settings).

Layout at 1280 × 800 (content area 1184): a `detail_app_bar` across the content area, then a list in
a centred column whose rows are 720 wide (content x 232..952).

1. **Title**: "Equaliser" (`equaliser`) in `rootTitle`, in line with the rows' start edge, 8 above,
   20 below. Once it has scrolled 44 the bar takes `surfaceContainer` and shows the title in `barTitle`.
2. **Switch**, a group of one: a settings icon row with `equalizer` in its 40 tonal circle, "Use
   equaliser" (`equaliser_use`) in `settingTitle`, and the `switch` at the end. Off, "Off. Choose a
   preset or move a band to turn it on." (`equaliser_off_note`) shows under the title in `bodyMedium`
   in `onSurfaceVariant` and the row's parts align to its top. The whole row toggles.
3. **Default**: `settings_section` "Default" (`equaliser_default`), then a group of two cells on
   `surfaceContainer`: the scope cell in its Default look ("For all songs", "Every song without its
   own setting") and the editor (chips and band graph, as in the dialog, with the same preset
   dialogs). Here `w` is 720, `plot_w` 680 and a column 68.
4. **None yet**, only while no album and no song has its own: `settings_section` "Songs and albums
   with their own setting" (`equaliser_own_none_title`), then a group of one note: "None yet. Open
   Equaliser from the menu on Now Playing and choose “Save for this song”." (`equaliser_own_none`).
5. **Albums**: `settings_section` "Albums with their own setting" (`equaliser_own_albums`), then one
   group of `collection_row`s: a 56 cover, the album over its artist. The row itself does nothing.
6. **Songs**: `settings_section` "Songs with their own setting" (`equaliser_own_songs`), then one
   group of `song_row`s: a 48 cover, the title over the artist. The row itself does nothing.
7. End padding: 24, plus the player bar's 80 while a song is queued.

Trailing on rows 5 and 6 (`OwnSetting`): the preset the setting is, or "Custom", in `figures` in
`onSurfaceVariant`, at most 128 wide with an ellipsis, 12, then `icon_button(close)` with tooltip
"Remove the setting for Paper Lanterns" (`equaliser_own_remove_cd`).

- Both lists are sorted by title, ignoring case. Albums and songs no longer in the library are left
  out.
- **Remove**: no confirmation. The row fades out and the rows below close up on `DEFAULT_SPATIAL`;
  with none left, section 4 takes the place of both lists. Delete on a focused row removes it too.
- Android's last row, "Phone equaliser" (`equaliser_phone`), opens the phone's own equaliser panel.
  A desktop has none, so the row is left out.
- States: off (the row's note, the chips at 50%, grey bars, no response); a custom default ("Custom"
  and "Save as preset" lead the chips).

At 960 × 640 (content 864) the rows are x 72..792; at 1600 × 1000 (content 1504), x 392..1112. The
graph is 720 wide at every size.

### Sleep timer

Ports `ui/expressive/ExpressiveSheets.kt` · `ExpressiveSleepTimerPicker` and the "Sleep timer" row of
`ExpressiveTrackMenu`, `ui/SleepTimerText.kt` (`sleepChoiceLabel`, `sleepTimerSummary`),
`playback/SleepTimer.kt` (`SleepChoice`, `SleepTimer`) and `playback/SleepTimerSession.kt` (model
`ui/model/SheetModels.kt` · `SleepTimerMenuState`, `TrackMenuActions.chooseSleepTimer`).

A dialog that pauses the music after a while. It opens from "Sleep timer" in Now Playing's menu and
with ⇧⌘T, on the cover's scheme when an overlay is open.

Layout: a `dialog` 400 wide.

```
y 24..56     "Sleep timer" (sleep_timer), headlineSmallEmphasized
y 60..80     the summary, bodyMedium, onSurfaceVariant (the line keeps its place while off)
y 96..442    one group of six rows, 56 tall, 2 apart, on surfaceContainerHighest
y 466..506   "Cancel" (cancel), a text button at the end edge
y 506..530   padding
```

| Row | Label | Minutes |
|--:|---|--:|
| 1 | "15 minutes" (`sleep_timer_15`) | 15 |
| 2 | "30 minutes" (`sleep_timer_30`) | 30 |
| 3 | "45 minutes" (`sleep_timer_45`) | 45 |
| 4 | "1 hour" (`sleep_timer_60`) | 60 |
| 5 | "End of this song" (`sleep_timer_end_of_song`) | |
| 6 | "Off" (`sleep_timer_off`) | |

- A row: 16 at the sides, the label in `bodyLarge`, the kit `radio` at the end. The chosen row is
  filled `secondaryContainer` with its label at weight 600 and its radio on. With no timer set, "Off"
  is the chosen row.
- **The summary** (`sleepTimerSummary`), also the menu item's trailing text: nothing while off;
  "After this song" (`sleep_timer_stops_after_song`) for the fifth row; "12 min left"
  (`sleep_timer_minutes_left`), whole minutes rounded up, while a countdown has a minute or more;
  "Less than a minute left" (`sleep_timer_under_a_minute`) under that. It is recomputed every second
  while the dialog or the menu is open.
- **Choosing a row** sets the timer and closes the dialog, with a snackbar: "Music will pause in 30
  minutes" (`message_sleep_timer_set`), "Music will pause after this song"
  (`message_sleep_timer_end_of_song`) or "Sleep timer off" (`message_sleep_timer_off`). Choosing a
  time while one runs starts the count again.
- ↑ and ↓ move between rows, Enter or Space chooses, Esc and "Cancel" leave the timer as it was.

What the timer does, for the playback crate (`SleepTimer.step`):

- A countdown fades the last 10 s: the volume is `remaining / 10 s`, set every 100 ms, on top of the
  user's volume. At 0 the music is paused, not stopped, the volume is put back, and the timer is off.
- "End of this song" fades the song's own last 10 s and lets the player stop at the song's end. No
  crossfade or Smart transition carries past that song. Then the timer is off.
- A countdown that ran out while nothing was playing switches off when playback starts again,
  without pausing what was just started.
- The timer lives in the playback engine, not in the window, so it runs with the window closed.

### Transition indicators

Ports `ui/TransitionText.kt` (`transitionLabel`, `transitionBody`, `crossfadeLengthLabel`,
`crossfadeLengthBody`), the `mark` of `PlayControls.kt` · `SeekBar`, and `playback/TransitionSession.kt`
· `Mark` (model `NowPlayingState.transitionAtMs`, from `PlayerUiState.currentTransitionAtMs`).

What happens between songs is set in Settings › Playback › Transitions (Off, Crossfade, Smart) and
Crossfade length; those rows are specified with Settings and read their words from these helpers:

| Helper | Off | Crossfade | Smart |
|---|---|---|---|
| Label | "Off" (`settings_crossfade_off`) | "Crossfade" (`settings_crossfade`) | "Smart" (`settings_transitions_smart`) |
| Body | "The next song starts when this one ends." (`settings_transitions_off_body`) | "Fades each song into the next over the crossfade length." (`settings_transitions_crossfade_body`), a space, "Songs from one album played in order still run straight into each other." (`settings_crossfade_body`) | "Starts the next song as this one winds down, skips silence and lines up the beats when the tempos are close." (`settings_transitions_smart_body`), a space, then `settings_crossfade_body` |
| Length label | | "6 seconds" (`settings_crossfade_seconds`) | the same |
| Under the length | | nothing | "Smart uses this for songs that aren't analysed yet." (`settings_crossfade_length_smart_body`) |

On the player surfaces:

- **The dot on Now Playing's seek bar.** When the mode is Smart and the engine has planned where the
  next song starts coming in, it publishes that point for the current song
  (`TransitionSession.Mark(song key, at_ms)`). Now Playing draws it as `seek_bar`'s `mark`: a 4 pt
  dot in `onSurfaceVariant` on the unplayed part of the track, at the handle's own mapping, hidden
  once the unplayed part starts within 2 pt of it. A mark for another song is ignored.
- Crossfade has no mark, and Off has none. The player bar's line, the lyrics pane's seek bar and the
  mini player's line never show one.
- There is no pill or glyph in Now Playing's header for transitions, on Android or here.
- With "End of this song" set on the sleep timer no transition is planned, so the dot goes.

### Menu-bar mini player

New on desktop. It stands in for Android's home-screen widget and takes its content from the large
Expressive layout: `widget/PlayerWidget.kt` (`WidgetState`, `recentAlbums`, `build`),
`widget/WidgetColors.kt` · `WidgetColors.expressive`, `res/layout/widget_expressive_large.xml`,
`res/values/widget_styles.xml`, and tokens.md "Widget and window colours". The widget's small and
wide layouts (cover, title and play; cover, titles and the three controls) are not ported: one
pop-over size covers them.

#### The status item

- macOS: a status item in the menu bar showing the Headroom mark as a template image 18 tall, so the
  system tints it. Tooltip and accessible name "Attic mini player" (`desktop_mini_status_cd`).
- **Click** opens or closes the pop-over. **Right click** (and the only click on a Linux tray that
  delivers none) opens a native menu: "Play" (`play`) or "Pause" (`pause`), "Next" (`next`),
  "Previous" (`previous`), a separator, "Show mini player" (`desktop_mini_show`), "Open Attic"
  (`desktop_mini_open`), and the app menu's Quit item.
- Windows and Linux: the same item in the system tray, with the app icon at the tray's size.
- The item is there while the app runs, also with the main window closed.

#### The pop-over

A borderless, transparent, always-on-top viewport holding one rounded surface, 320 wide and 273 tall.

- macOS: centred under the status item, 4 below the menu bar. Windows: above the tray, 8 from the
  taskbar. Linux, or wherever the tray's position is unknown: 8 in from the top end corner of the
  screen's work area. Always kept inside the work area.
- It closes on a click outside it, on Esc, on a second click on the status item, and after "Open
  Attic" or an album shortcut.
- Colours as the widget takes them: `from_art(seed)` of the current song's cover, light or dark with
  the app's theme, container `surfaceContainerHigh`. With no cover, or nothing queued, the app
  scheme.

```
320 wide, corners 28, surfaceContainerHigh, padding 16; x, y from its top left
x 16..112,  y 16..112     cover, 96, corners 20
x 128..304, y 16..38      title, sheetHeaderTitle, onSurface, one line
x 128..304, y 40..60      artist, bodyMedium, onSurfaceVariant, one line
x 128..168, y 68..108     previous: tonal icon_button, skip_previous, filled
x 176..212, y 70..106     play_button, Small (36 in its 52 box), no ring
x 220..260, y 68..108     next: tonal icon_button, skip_next, filled
x 264..304, y 68..108     heart_button
x 16..304,  y 124..140    elapsed, 8, linear_progress, 8, length (figures, onSurfaceVariant)
x 16..304,  y 154..205    five album shortcuts, each 51.2 square, 8 apart, corners 12
x 16..304,  y 217..257    "Open Attic" (desktop_mini_open): tonal button, 40 tall, full width
```

| Part | Click | Tooltip |
|---|---|---|
| Cover, title, artist (one button) | Brings the main window forward with Now Playing open, and closes the pop-over | the full title when truncated |
| Previous, play, next | As in the player bar | "Previous" (`widget_previous`), "Play" / "Pause", "Next" (`widget_next`) |
| Heart | Toggles Favourites | "Add to favourites" / "Remove from favourites" |
| Progress line | Nothing; it shows the position and does not seek | |
| An album shortcut | Brings the main window forward on that album's page, closing any overlay | the album's name; accessible name "Open album" (`widget_album`) |
| "Open Attic" | Brings the main window forward as it was | |

- **Skip buttons** are the widget's: a 40 circle on `secondaryContainer` with the glyph in
  `onSecondaryContainer`. Play is `primary` with `onPrimary`, round while paused and with 11 pt
  corners while playing.
- **Album shortcuts** (`recentAlbums`): the albums of the songs played last, most recent first, with
  no album twice, topped up with the albums that have the most songs, five in all. A shortcut with
  no cover, and a slot with no album, is a `secondaryContainer` square with the mark at 24 in
  `onSecondaryContainer`; an empty slot takes no click. With no albums in the library the row is
  left out and the pop-over is 65 shorter.
- Hover, pressed and focus as the kit's buttons; on a shortcut the state layer is `onSurface` over
  the cover. Tab moves through the parts; Space plays or pauses; the app's playback shortcuts work
  while the pop-over has focus.
- The position is read once a second while the pop-over is open. When the song changes the scheme
  moves on `SLOW_EFFECTS`.

#### States

- **Nothing queued**: the cover slot is the `secondaryContainer` square with the mark at 44 in
  `onSecondaryContainer`; the title is "Attic" (`app_name`) and the artist line "Nothing playing"
  (`desktop_mini_empty`; the widget's "Tap to open" (`widget_empty`) does not suit a pointer);
  previous, play and next are disabled; the heart is not drawn; the times read "0:00" with an empty
  track. The shortcuts and "Open Attic" work.
- **Paused**: the play control is round. The play button starts the queue that was put back at
  launch, as the widget's does after a restart.
- **No cover**: the cover slot as for nothing queued, on the app scheme, with the song's titles.
- **A file from outside the library**: the heart is not drawn.

### System Now Playing and media keys

Mirrors what `playback/PlaybackService.kt` gives Android's media session and notification
(`MediaLibrarySession`, `refreshMediaButtons`, `AtticCommands`), `playback/PlayerClient.kt` ·
`Track.toMediaItem` for the metadata, and `playback/ArtProvider.kt` for the artwork. The surfaces are
macOS's Now Playing (Control Centre, the lock screen, the keyboard's media keys, headphone buttons),
Windows' system media transport controls, and MPRIS on Linux. The playback crate owns this; the
window does not need to be open.

#### What is published

| Field | Value | Notes |
|---|---|---|
| Title | the song's title | a file with no title in its tags or name is "Audio file" (`open_with_untitled`) |
| Artist | the song's artist line | |
| Album | the album's name, when it has one | |
| Track number | where the platform has a field (MPRIS `xesam:trackNumber`) | Android sets it too |
| Duration | the song's length | |
| Position | the elapsed time, with the playback rate (1 playing, 0 paused) | published on play, pause, seek and song change, not every second; MPRIS also emits `Seeked` after a seek |
| Playback state | playing, paused, or stopped when nothing is queued | |
| Artwork | the cover as a 480 × 480 px JPEG at quality 90, the centre square | `ArtProvider`'s size and format. Cut once per song per run into the cache folder and handed over as a file URL; the folder is cleared at the next launch, since a retagged file may have a new cover. No cover: no artwork |
| Identity | "Attic" (`app_name`), with the app icon | MPRIS `Identity` and `DesktopEntry` |

With nothing queued the app publishes no item and the system shows none.

#### Commands handled

| Command | Does |
|---|---|
| Play, pause, play/pause | As Space. Play with the restored queue paused starts it where it stopped; with nothing queued it does nothing |
| Next | As ⌘→ |
| Previous | As ⌘←: restarts the song when more than 3 s in, else the song before |
| Seek to a position | macOS change-playback-position, Windows position change request, MPRIS `SetPosition` |
| Seek by an offset | MPRIS `Seek(offset)` only. macOS's skip-interval commands are not registered: enabling them swaps the system's next and previous buttons for skip buttons |
| Stop | Pauses and keeps the position |
| Shuffle | Published and settable where the platform has it: MPRIS `Shuffle`, Windows `ShuffleEnabled`, macOS change-shuffle-mode. As ⌘S |
| Repeat | MPRIS `LoopStatus` (None, Playlist, Track), Windows `AutoRepeatMode`, macOS change-repeat-mode, for off, all and one |
| Favourite | macOS like command only, active while the song is a favourite, titled "Add to favourites" (`notification_favourite_add`) or "Remove from favourites" (`notification_favourite_remove`). The other two platforms have no such field |
| Volume | MPRIS `Volume` reads and sets the app's volume |
| Raise, Quit | MPRIS: bring the main window forward; quit |

- Android's notification carries two custom actions beside the transport, in its overflow slots:
  shuffle ("Turn shuffle on" (`notification_shuffle_on`) / "Turn shuffle off"
  (`notification_shuffle_off`)) and favourite. The rows above are their desktop form. The sleep timer
  and smart shuffle are session commands on Android for the app's own screens and are not published
  to the system.
- A cross-platform media-controls crate covers the metadata and the transport commands; shuffle,
  repeat and favourite need the platform's own API.
- **Media keys**: the keyboard's play/pause, next and previous keys, and a headset's buttons, arrive
  through these commands whether or not the window has focus.
- **Output device removed**: when the device that is playing goes away (headphones unplugged, a
  wireless headset switched off), playback pauses, as Android pauses when audio becomes noisy.
- Desktop has no audio focus: Attic neither pauses nor lowers its volume when another app plays.

### Settings

Ports `ui/expressive/ExpressiveSettings.kt` · `ExpressiveSettings`, through `ui/SettingsScreen.kt` ·
`SettingsScreen` (model `ui/model/SettingsModel.kt` · `SettingsState`, `SettingsActions`,
`BackupUiState`). View model `SettingsModel`, screen `attic_app::screens::settings`.

A rail destination: the rail and the player bar stay, and the rail's Settings item is selected. It
opens from that item, from ⌘, anywhere, and on macOS from "Settings…" in the app menu. Its root has
no back button. Its sub-pages (Equaliser, Moods and interests, Open-source licences) push onto the
Settings stack and keep their back buttons; coming back from one restores Settings' scroll
position.

#### Settings kit pieces

Ports `ui/expressive/Surfaces.kt` and the row helpers at the foot of `ExpressiveSettings.kt`. The
`list_group` cell they sit in (outer corners 20, inner 4, cells 2 apart, `surfaceContainer`, 16 in from
the column's edges), `connected_button_group`, `menu`, `dialog`, `button`, `icon_button`,
`linear_progress`, `wavy_linear_progress`, `circular_progress` and `switch` belong to the kit section.

| Component (Android) | Spec |
|---|---|
| `settings_section(title)` (`SettingsSection`) | `labelLarge`, weight 600, `primary`. Padding: start 32, end 32, top 24, bottom 8 |
| `set_row(title, summary, leading, trailing)` (`SetRow`) | 64 minimum height; padding 16 at the sides, 12 above and below; 16 between parts; parts centred vertically. Optional leading 24 glyph in `onSurfaceVariant` (no circle). Title `bodyLarge`, weight 500; summary `bodyMedium` in `onSurfaceVariant`, wraps |
| `set_switch_row` (`SetSwitchRow`) | A `set_row` ending in a `switch`; a click anywhere on the row toggles it |
| `set_radio_row` (`SetRadioRow`) | A `set_row` ending in a radio button; a click anywhere on the row selects it |
| `set_note(text) { extra }` (`SetNote`) | Padding 16 all round; the text in `bodyMedium`, `onSurfaceVariant`; `extra` follows under it. `set_note_status(text)`: `bodySmall`, `onSurfaceVariant`, 6 above |
| `set_icon_row(symbol or icon, center, trailing) { content }` (`SetIconRow`) | 64 minimum height; padding 16 at the sides, 12 above and below; 16 between parts. A 40 circle in `secondaryContainer` holding a 20 glyph in `onSecondaryContainer`; the text column takes the rest; an optional trailing control. Parts align to the top; `center` centres a one-line row |
| `row_title(text)` (`RowTitle`) | `bodyLarge`, weight 500, `onSurface` |
| `supporting_text(text)` (`SupportingText`) | `bodyMedium`, `onSurfaceVariant` |
| `status(text)` (`Status`) | `bodySmall`, `onSurfaceVariant` |
| `large_title(text, bottom = 24)` (`LargeTitle`) | `displaySmallEmphasized` with letter spacing −0.4. Padding: start 16, end 16, top 8, then `bottom` |
| `large_title_page(title)` (`LargeTitlePage`) | The detail bar (64) with an empty title on a transparent container; once the list has scrolled more than 44 the bar shows `title` (`titleLarge`, weight 500) and its container animates to `surfaceContainer` on `defaultEffects` |

A row that does something shows hover, focus and pressed layers clipped to its cell's shape. A cell
that only shows text (the saved-lyrics count, the backup note) has none.

#### Layout at 1280 × 800 (content area 1184 × 772)

```
┌ title strip 28 ─────────────────────────────────────────────────────────────────────┐
├──────┬──────────────────────────────────────────────────────────────────────────────┤
│ rail │ (Settings, once scrolled)                       detail bar 64, spans 1184     │
│  96  ├──────────────────────────────────────────────────────────────────────────────┤
│      │◄──── 216 ────►┌──────────── column 752 ─────────────┐◄──── 216 ────►         │
│      │               │ Settings          large title, 16 in │                        │
│      │               │   Appearance      section, 32 in     │                        │
│      │               │ ┌───────────── cell 720 ───────────┐ │                        │
│      │               │ │ ✓ Match system │  Dark  │  Light  │ │                        │
│      │               │ └──────────────────────────────────┘ │                        │
│      │               │   Library                            │                        │
│      │               │ ┌──────────────────────────────────┐ │                        │
│      │               │ │ (▣) English                    ✕ │ │                        │
│      │               │ │     ~/Music/English              │ │                        │
│      │               │ │     24 songs                     │ │                        │
│      │               │ ├──────────────────────────────────┤ │                        │
│      │               │ │ (+) Add music folder…            │ │                        │
│      │               │ ├──────────────────────────────────┤ │                        │
│      │               │ │ (↻) Rescan library               │ │                        │
│      │               │ └──────────────────────────────────┘ │                        │
│      ├──────────────────────────────────────────────────────────────────────────────┤
│      │ player bar 80 (only while a song is queued)                                   │
└──────┴──────────────────────────────────────────────────────────────────────────────┘
```

- **Bar**: `detail_app_bar`, 64 tall, spanning the content area (x 96 to 1280, y 28 to 92). Its
  buttons sit 12 in from the content area's start (the bar's 4 plus the tablet's 8). Title
  "Settings" (`settings_title`) only once collapsed, as `large_title_page` says.
- **List**: one scrolling list under the bar, as wide as the content area so the wheel works anywhere
  over it. Horizontal content padding is `readable_inset` = max(8, (content width − 752) / 2) = 216, so
  the column is x 312 to 1064 and group cells are 720 wide, x 328 to 1048. Section titles start at
  x 344, the large title at x 328, a row's text at x 400 (cell + 16 + 40 + 16).
- **Viewport**: 708 tall with no song queued, 628 with the player bar. Bottom content padding is 24,
  or 104 with the player bar (the bar's 80 plus 24).
- **Top of the list**: "Settings" (`settings_title`) in `displaySmallEmphasized`, letter spacing −0.4,
  padding start 16, end 16, top 8. Then the sections below, each a `settings_section` and one
  `list_group`.

At 960 × 640 (content area 864 × 612): the inset is 56, the column x 152 to 904, cells x 168 to 888,
still 720 wide. The viewport is 548 tall, 468 with the player bar. Nothing reflows. At 1600 × 1000
(content area 1504): the inset is 376, cells x 488 to 1208.

#### Sections and rows

Android's order is Appearance, Playback, Lyrics, Moods, Song radio, Backup, About. Desktop keeps it and
adds Library after Appearance. Android's Settings has no Library section, no sleep timer row and no
gapless, resume or audio-focus rows; see "Rows Android does not have" below.

**1. Appearance** (`settings_appearance`), a group of 1 cell.

| Row | Android | Control | Values, default | Desktop |
|---|---|---|---|---|
| Theme (`ThemeCell`) | A `ConnectedButtonGroup` alone in its cell, no label: "Match phone" (`settings_theme_system`), "Dark" (`settings_theme_dark`), "Light" (`settings_theme_light`) | `connected_button_group`, 12 above and below in the cell, its own 16 at the sides and 4 above and below, segments 40 tall, `unselected_color` = `surfaceContainerHighest` | `ThemeMode` System, Dark, Light, in that order. Default **System** on desktop (Android's is Dark) | First label becomes "Match system" (`desktop_settings_theme_system`); it follows the system's light or dark setting and changes with it while the app runs. Cell height 72, group 688 wide |
| Style (`StyleCell`) | "Style" (`settings_style`) row with the Palette glyph over a group of "Expressive" (`settings_style_expressive`) and "Comfort" (`settings_style_comfort`) | | | **Removed.** Desktop has one style |

**2. Library** ("Library", `library_title`). New on desktop; it takes the place of Android's storage
permission (first run and the `permission_*` strings). Cells, top to bottom:

- **One cell per music folder**, in the order added. `set_icon_row(Symbol.Folder)`, not clickable itself.
  - `row_title`: the folder's name (its last path component), one line, ellipsis.
  - `supporting_text`: its path, one line, ellipsis in the middle; the home directory is written `~`
    on macOS and Linux. The whole path is the cell's tooltip.
  - `status`: plural `song_count` ("24 songs"). While its first scan runs: "Finding your songs…"
    (`onboarding_scanning`).
  - Trailing: `icon_button(Symbol.Close)`, tooltip "Remove %1$s" (`desktop_folder_remove_cd`, the
    folder's name), its centre level with the centre of the 40 circle.
  - **Missing** (the path cannot be reached: an unmounted drive, a deleted or renamed folder, no
    permission): the circle is `errorContainer` with `Symbol.Error` in `onErrorContainer`; a badge
    follows the title after 8: a pill 20 tall, 8 at the sides, `errorContainer`, "Missing"
    (`desktop_folder_missing`) in `labelMedium`, weight 600, `onErrorContainer`; the status line reads
    "Attic can't reach this folder. Its songs are hidden until it is back." (`desktop_folder_missing_body`)
    in `error`. Reachability is checked at launch, on every scan and when the window gains focus. A
    missing folder is never removed for you.
  - Right click: `menu` with "Show in file manager" (`desktop_show_in_file_manager`,
    `Symbol.OpenInNew`; disabled while missing) and "Remove folder" (`desktop_folder_remove_confirm`,
    `Symbol.Delete`, danger).
- **No folders yet**: in place of the folder cells, one `set_note`: "No music folders yet. Add one to
  build your library." (`desktop_settings_folders_empty`).
- **Add folder**: `set_icon_row(Symbol.Add)`, clickable. `row_title` "Add music folder…"
  (`desktop_settings_folders_add`); `supporting_text` "Attic plays the audio files in the folders you
  add and in the folders inside them." (`desktop_settings_folders_add_body`). Opens the system folder
  picker (several folders may be chosen), titled "Add music folder" (`desktop_folder_picker_title`).
  Shortcut ⌘O from anywhere. Each folder chosen is added and scanned at once; snackbar "Added %1$s"
  (`desktop_folder_added`, the name) or plural `desktop_folders_added` ("Added %1$s folders"). A folder
  already in the list, or inside one that is, is not added: snackbar "%1$s is already in your library"
  (`desktop_folder_already_added`).
- **Rescan**: `set_icon_row(Symbol.Refresh)`, clickable. `row_title` "Rescan library"
  (`desktop_settings_folders_rescan`); `supporting_text` "Last scanned %1$s"
  (`desktop_settings_folders_last_scanned`; the date in the locale's medium form with the short time,
  "26 Nov 2026, 14:32"), or "Not scanned yet" (`desktop_settings_folders_never_scanned`). Scans every
  reachable folder again. Shortcut ⌥⌘R from anywhere. While a scan runs: the row is disabled, the
  supporting line reads "Finding your songs…" (`onboarding_scanning`), a `status` line shows plural
  `onboarding_found` ("Found 1,204 songs"), and a small `circular_progress` (24, indeterminate) sits at
  the row's end, centred.

Remove asks first, every time: `dialog`, 400 wide. Title "Remove %1$s from your library?"
(`desktop_folder_remove_title`, the folder's name). Body "This takes %1$s out of your library. The
files stay on this computer, and their favourites, playlists and history come back if you add the
folder again." (`desktop_folder_remove_body`; `%1$s` is plural `song_count`). Buttons, both
`ButtonVariant::Text`: "Cancel" (`cancel`) and "Remove folder" (`desktop_folder_remove_confirm`) in
`error`. Enter confirms; Esc and the scrim cancel. The body's promise holds because a song's user data
is keyed by its library key and rows for songs that are not here are kept (`docs/backup.md`, "Matching
songs").

Android has no other Library setting to keep: `AppSettings` holds no minimum length, folder filter or
exclusion, and the rules in `data/LibraryScope.kt` have no switches.

**3. Playback** (`settings_playback`), a group of 3 cells, or 4 with the length row, in this order.

| Row | Glyph | Lines | Control | Values, default | Desktop |
|---|---|---|---|---|---|
| Volume levelling (`VolumeLevellingRow`) | `VolumeUp` | "Volume levelling" (`settings_volume_levelling`) over `settings_volume_levelling_body` | `switch` at the row's end, 4 from its top; the whole row toggles | On or off. Default **on** | Same |
| Transitions (`TransitionsRow`) | `TransitionFade` | "Transitions" (`settings_transitions`); the current choice as `supporting_text`; what it does as `status` | The row opens a `menu` | "Off" (`settings_crossfade_off`), "Crossfade" (`settings_crossfade`), "Smart" (`settings_transitions_smart`). Default **Off** | Same |
| Crossfade length (`CrossfadeLengthRow`) | `Schedule` | "Crossfade length" (`settings_crossfade_length`); plural `settings_crossfade_seconds` ("6 seconds") as `supporting_text`; for Smart only, `settings_crossfade_length_smart_body` as `status` | The row opens a `menu` | 2, 4, 6, 8, 10, 12 seconds (`TransitionPlanner.lengthChoices`). Default **6**. The row exists only while Transitions is not Off | Same |
| Equaliser (`EqualiserRow`) | `Equalizer` | "Equaliser" (`equaliser`); `supporting_text`: the default's preset name while the equaliser is on, else "Off" (`equaliser_off`); `status`: "With their own setting: %1$s" (`settings_equaliser_own`), absent when no song or album has one | Navigation: opens the **Equaliser page** | | Same; ⇧⌘E also opens the equaliser |

- The Transitions status line: Off is `settings_transitions_off_body`. Crossfade is
  `settings_transitions_crossfade_body`, a space, then `settings_crossfade_body`. Smart is
  `settings_transitions_smart_body`, a space, then `settings_crossfade_body`.
- `%1$s` in `settings_equaliser_own` is plural `song_count`, plural `album_count`, or both joined by
  `settings_equaliser_own_both` ("4 songs, 2 albums").
- Both menus open under their row, the menu's start edge at the row's text column (72 from the cell's
  start), and flip above the row when there is no room below. Items are 40 tall with a 24 leading slot:
  `Symbol.Check` on the current choice, empty on the others; label in `labelLarge`. The current choice
  has focus when the menu opens. Choosing closes the menu and applies at once.
- The length row appears and leaves with the group's corner shapes recomputed; no animation is needed.
- Not in this section on desktop: the Equaliser page's "Phone equaliser" row (`equaliser_phone_section`,
  `equaliser_phone`, `settings_equaliser_body`) opens the phone's system equaliser, which a computer
  does not have. The Equaliser page drops it.

**4. Lyrics** (`settings_lyrics`), a group of 2 cells.

| Row | Glyph | Lines | Control | Desktop |
|---|---|---|---|---|
| Saved lyrics (`SavedLyricsRow`) | `Lyrics` | One paragraph, `bodyMedium` in `onSurfaceVariant`: `settings_lyrics_saved` with the saved count and the song count, both grouped ("112 of 127 songs have lyrics saved…"). The span from the saved count to the word after the total ("112 of 127 songs") is `onSurface`, weight 500 | None | Text becomes "%1$s of %2$s songs have lyrics saved on this computer. Saved lyrics work offline." (`desktop_settings_lyrics_saved`) |
| Download all (`DownloadLyricsRow`) | `Download` | "Download lyrics for all songs" (`settings_lyrics_download_all`) over `settings_lyrics_privacy` | The row starts the download; disabled while it runs | Same |

- **Running**: under the text, `linear_progress(done / total)` with 14 above and 6 below, then `status`
  "Checked %1$s of %2$s, found %3$s" (`settings_lyrics_progress`), all three grouped.
- **Finished with failures**: 8 under the text, in `bodySmall`, `error`: plural `settings_lyrics_failed`
  ("%1$s songs couldn't be checked. Download again to retry them."), or, when the run gave up after 5
  connection failures in a row, `settings_lyrics_gave_up`.
- **Finished clean**: the row returns to its two lines.
- The saved count is of songs in the library with lyrics found. The download first reads lyrics from
  the files, then looks up only songs never checked before.
- Android has no setting for sources or for downloading as you play. Lyrics come from a `.lrc` file
  beside the song, then the song's tags, then LRCLIB; the Lyrics section gives that order.

**5. Moods** (`settings_moods`), a group of 1 cell.

| Row | Glyph | Lines | Control | Desktop |
|---|---|---|---|---|
| Moods and interests (`InterestsRow`) | `PartlyCloudyDay` | "Moods and interests" (`settings_interests`) over the summary | Navigation: opens **Moods and interests**. Trailing `Symbol.ChevronRight`, 20, `onSurfaceVariant`, 10 from the row's top | Same |

The summary joins, with " · ": the picked moods' names in the order picked, joined by ", "; plural
`settings_interests_genres` ("3 genres"); the picked languages' names joined by ", ". Parts with nothing
picked are left out: "Chill, Focus · 3 genres · Tamil, English". With nothing picked at all: "Nothing
picked yet" (`settings_interests_none`).

**6. Song radio** (`settings_song_radio`), a group of 2 cells.

| Row | Glyph | Lines | Control | Values, default | Desktop |
|---|---|---|---|---|---|
| Autoplay (`AutoplayRow`) | `Autoplay` | "Autoplay" (`settings_autoplay`) over `settings_autoplay_body` | `switch`, 4 from the row's top; the whole row toggles | Default **on** | Same |
| Song analysis (`AnalysisRow`) | `GraphicEq` | `settings_radio_privacy`; a progress line; a status line; a tonal button | Button only | | The `analysis_row` under "Analysis progress" below: new wording, and Pause and Resume |

**7. Backup** (`settings_backup`), a group of 3 cells: "Back up to a file", "Restore from a file" and a
note. "Backup and restore" below has them.

**8. About** (`settings_about`), a group of 2 cells.

| Row | Glyph | Lines | Control | Desktop |
|---|---|---|---|---|
| About | The Headroom mark, 22 tall, `onSecondaryContainer`, in the 40 circle | `supporting_text` only: `settings_about_body`, its `%1$s` plural `song_count` with the count grouped | None on Android | Text becomes "Attic plays your own music files, from any folder. It has no account and no streaming. %1$s on this computer." (`desktop_settings_about_body`). The row is clickable and opens the About window, which is how Windows and Linux reach it |
| Licences | `Info`, row centred | "Open-source licences" (`settings_licences`) | Navigation: opens **Open-source licences** | Same |

**Rows Android does not have**, so desktop has none either:
- Sleep timer. It is in the track menu Now Playing opens, and on ⇧⌘T.
- Gapless playback. It is not a setting: `settings_crossfade_body` says album runs stay gapless under
  Crossfade and Smart, and Off is gapless everywhere.
- Resume on launch, audio focus, headset or Bluetooth behaviour. The code has no such rows.
- Notification or widget settings.

#### States

- **Empty library**: every row still shows. Counts read 0; the analysis row shows "All 0 songs
  analysed." as Android does for an empty library, with no button.
- **Busy backup**: both backup rows disabled; one shows its status line.
- **Dialogs**: Remove folder; the backup dialogs. One at a time.

#### Interaction

- **Click**: a row with a control acts on a single click anywhere in its cell.
- **Keyboard**: Tab order is the back button, then every interactive row from the top; Enter or Space
  activates the focused row (a switch row toggles). In the theme group ← and → move between segments
  and Space or Enter selects. In a menu ↑ and ↓ move, Enter chooses, Esc closes.
- **Scroll**: the list scrolls; the bar stays. The large title scrolls away and the bar takes it over.
- **Drag and drop**: a folder dropped anywhere on the window is added, as "Dropping files on the
  window" says; Settings has no drop target of its own.

### Moods and interests

Ports `ui/expressive/ExpressiveMoods.kt` · `ExpressiveInterests`, through `ui/MoodScreens.kt` ·
`InterestsScreen` (model `ui/model/MoodModels.kt` · `InterestsState`, `InterestsActions`,
`InterestChoice`). View model `InterestsModel`, screen `attic_app::screens::interests`.

Where the mood mixes' picks are made: the moods you like, genres and languages, as chips, with Save
pinned at the foot. It opens from Settings › Moods and from "Choose" (`home_moods_prompt_choose`) on
Home's Moods card.

Android draws it as a window of its own over the whole shell, so nothing sits over Save. Desktop draws
it as a detail page in the content area: the rail and the player bar stay, and Save sits in a footer
above the player bar.

Layout at 1280 × 800:
- **Bar**: `large_title_page("Moods and interests" (`interests_title`))`, 64 tall, spanning the content area.
- **Column**: 720 wide, centred in the content area (x 328 to 1048). This page's column is 720, not
  752: its content carries its own 16 margins.
- **Title block**: `interests_title` in `displaySmallEmphasized`, letter spacing −0.4, padding start 16,
  end 16, top 8. Under it, 12 down, the intro in `bodyLarge`, `onSurfaceVariant`, 16 at the sides: "The
  Moods shelf on Home follows what you pick here. It all stays on this computer."
  (`desktop_interests_intro`; Android's `interests_intro` says "this phone").
- **Choice groups** (`ChoiceGroup`), each a label and a wrapping row of chips:
  - Label: `labelLarge` at 16 pt, weight 600, `primary`. Padding start 32, end 16, top 28, bottom 12.
  - Chips: `filter_chip` (32 tall, 8 corners, outlined while off, `secondaryContainer` with a tick
    while on), 16 from the column's edges, 8 apart, wrapping. Each chip sits centred in a slot 48
    tall, so chip rows are 48 apart.
  - "Moods you like" (`interests_moods`): Chill, Happy, Energetic, Focus, Party, Melancholy, Romantic
    (`mood_chill` … `mood_romantic`), always all seven, in that order.
  - "Genres" (`interests_genres`): the library's genres, biggest first, at most 24 (`MAX_GENRES`),
    then any picked genre that has fallen out of the top 24. With no genres: in place of the chips,
    `interests_genres_empty` in `bodyMedium`, `onSurfaceVariant`, 32 at the sides.
  - "Languages" (`interests_languages`): of Tamil, Hindi, Telugu, Malayalam, Kannada, English and "No
    vocals" (`language_tamil` … `language_english`, `language_no_vocals`), those the library holds,
    plus any already picked. Every one is offered until the library's languages have been worked out,
    and when it holds none.
- **Song analysis** (desktop addition): a label in the choice groups' style, "Song analysis"
  (`analysis_channel`), then one `list_group` cell (688 wide) holding the `analysis_row`. Genres and
  mood mixes come from analysis, so its progress belongs beside the picks.
- 24 of space ends the list.
- **Footer**, pinned at the foot of the content area above the player bar, on `surface`: `button`
  "Save" (`interests_save`), `ButtonVariant::Filled`, `ButtonSize::Medium` (56 tall), as wide as the
  column less 16 each side (688). Padding top 8, bottom 16, so the footer is 80 tall.
- The list's viewport is 628 tall, 548 with the player bar.

At 960 × 640: the column is x 168 to 888; the viewport is 468 tall, 388 with the player bar. At
1600 × 1000: x 488 to 1208.

States:
- Picks are held on the page until Save; chips toggle at once.
- Save is always enabled, as in Android's Expressive style (`InterestsState.changed` is not read there).
- Opened before the genres or languages are known: the rules above cover it; there is no loading state.

Interaction:
- Click a chip to toggle it. Arrow keys move focus between chips in a group, Tab between groups;
  Space or Enter toggles.
- Save stores the picks with the time, dismisses Home's Moods card for good, rebuilds Home's mixes
  and goes back. ⌘↩ saves from anywhere on the page (a shortcut this page adds).
- Back, ⌘[ : leaves and drops unsaved picks without asking, as Android does.
- The list scrolls; the bar and the footer stay.

### Backup and restore

Ports the backup rows and `BackupDialogs` in `ExpressiveSettings.kt` (model
`ui/model/BackupController.kt` · `BackupController`, `BackupStatus`, `BackupSummary`,
`RestoreProblem`; sentences in `ui/model/BackupText.kt`; format in `docs/backup.md`). The format is
Android's, `schemaVersion` 3, so a file made on a phone restores on a computer and the other way.

#### The rows (Settings › Backup)

| Cell | Glyph | Lines | Desktop text |
|---|---|---|---|
| Back up (`BackupRow`) | `FileSave` | "Back up to a file" (`settings_backup_save`) over the body | "Saves favourites, playlists, listening history, saved lyrics and settings in one file. Keep it somewhere other than this computer." (`desktop_settings_backup_save_body`) |
| Restore (`BackupRow`) | `FileOpen` | "Restore from a file" (`settings_backup_restore`) over the body | "Adds a backup to what is on this computer. Nothing here is deleted." (`desktop_settings_backup_restore_body`) |
| Note (`SetNote`) | none | One paragraph | "Song analysis isn't in the file, so another computer or phone analyses the songs again." (`desktop_settings_backup_note`). Android's sentence about the phone's own backup is dropped: desktop has no system backup |

While work runs, the row doing it shows a status line 8 under its body, `bodySmall` in `primary`:
"Saving the backup…" (`settings_backup_saving`) or "Restoring the backup…"
(`settings_backup_restoring`), and both rows are disabled.

#### Back up

1. Click the row: the system **save** dialog, titled `settings_backup_save`, file name
   `attic-backup-YYYY-MM-DD.json` (today's date), type "Attic backup" (`desktop_backup_file_type`,
   `*.json`). Cancel changes nothing.
2. On a file: status `Saving`. The file is plain UTF-8 JSON. It is written to a temporary file beside
   the target and renamed over it, so replacing an older, larger backup leaves no tail (Android opens
   the file truncating for the same reason).
3. Snackbar "Backup saved" (`backup_saved`) or "Couldn't save the backup" (`backup_save_failed`).
   Status returns to idle. There is no dialog.

A second click while anything is running is ignored (`save` and `open` act only from `Idle`).

#### Restore

1. Click the row: the system **open** dialog, titled `settings_backup_restore`, types "Attic backup"
   (`*.json`, `*.gz`) and all files (Android offers JSON, gzip, plain bytes and plain text, since file
   managers label the file differently). Cancel changes nothing.
2. On a file: status `Reading`; the Restore row shows `settings_backup_restoring`. The reader takes
   plain or gzipped JSON, at most 64 MB.
3. Then one of the dialogs below. They belong to the Settings page; the status lives with the app, so
   leaving Settings and returning shows the dialog that is due.

**Question** (`BackupStatus.Confirming`): `dialog`, 560 wide.
- Title "Restore this backup?" (`restore_confirm_title`).
- Body: "Made %1$s, with %2$s, %3$s, %4$s and %5$s. They are added to what is on this computer, and
  nothing here is deleted. Theme, autoplay and the equaliser change to the backup's."
  (`desktop_restore_confirm_body`; Android's `restore_confirm_body` says "this phone" and "Theme,
  style, autoplay"). `%1$s` is the backup's date in the locale's long form ("23 November 2026");
  `%2$s` to `%5$s` are plurals `backup_favourites`, `backup_playlists`, `backup_plays` (listens with
  time listened above 0) and `backup_lyrics`, each count grouped.
- Buttons, `ButtonVariant::Text`: "Cancel" (`cancel`), "Restore" (`restore_confirm`). Enter restores;
  Esc and the scrim cancel.

On Restore: status `Restoring`, the dialog closes, the row shows `settings_backup_restoring`. The merge
is one database transaction. Settings taken from the file: theme, autoplay, the equaliser's switch and
its default curve. The file's `uiStyle` is read and ignored; desktop writes `"uiStyle": "Expressive"`.

**Result** (`BackupStatus.Restored`): `dialog`, 560 wide. Title "Backup restored"
(`restore_done_title`). One button, "Close" (`close`). The body is these sentences joined by a space
(`restoreResultBody`):
1. If nothing was added (favourites + new playlists + merged playlists + listens + lyrics = 0):
   "Everything in this backup was already on this computer." (`desktop_restore_done_nothing`).
   Otherwise "Added %1$s, %2$s, %3$s and %4$s." (`restore_done_added`) with the four plurals counting
   only what was new, then, if any playlist that already existed gained songs, plural
   `restore_done_merged`.
2. If the backup mentions any songs: plural `desktop_restore_done_matched` ("%1$s of %2$s songs in the
   backup are on this computer."; the quantity follows the total), then, if any are missing, "The rest
   keep their place in your favourites, playlists and history, and show up when their files are added
   to this computer." (`desktop_restore_done_missing`).

**Problem** (`BackupStatus.Failed`): `dialog`, 400 wide. Title "Couldn't restore"
(`restore_failed_title`). One button, "Close" (`close`).

| Problem | When | Body |
|---|---|---|
| `NotABackup` | Not JSON, or JSON without `"format": "attic-backup"` | `restore_problem_not_backup` |
| `TooNew` | `schemaVersion` above 3 | `restore_problem_too_new` |
| `Damaged` | Cut short, a field of the wrong type, a broken gzip stream | `restore_problem_damaged` |
| `TooLarge` | Over 64 MB | `restore_problem_too_large` |
| `CouldNotOpen` | The file cannot be read (gone, no permission) | `restore_problem_open` |
| `Failed` | The merge threw; the transaction rolled back | `restore_problem_failed` |

Close, Esc and the scrim return the status to idle. They are ignored while `Saving`, `Reading` or
`Restoring`.

Songs match by library key, then by file name when exactly one file on each side has that name
(`docs/backup.md`). Between a phone and a computer the paths differ, so the file-name rule does the
work, and the result dialog's count says how well it went.

Not on desktop: Android's own backup (the gzipped copy the system carries, and the restore of it on
first launch).

### Open-source licences

Ports `ui/expressive/ExpressiveLicences.kt` · `ExpressiveLicences`, `ExpressiveLicence` (model
`ui/model/LicencesModel.kt` · `OpenSourceNotice`, `LicenceState`, `licenceParagraphs`). Screens
`attic_app::screens::licences` and `::licence`.

#### The list

`large_title_page("Open-source licences" (`settings_licences`))`. The list has Settings' column (inset
216 at 1280 × 800, 56 at 960 × 640) and bottom padding of the shell's plus 16. `large_title` with 24
under it, then one `list_group`: a `set_row(title: the part's name, summary: its licence)` per entry,
clickable, opening that entry's text.

Names of software and licences are proper nouns and are not in the string table. Desktop's entries, in
order:

| Name | Licence | From |
|---|---|---|
| Attic | GNU General Public License v3.0 | Android's entry |
| Discogs-EffNet model and mood classifiers | Creative Commons BY-NC-SA 4.0 | Android's entry |
| ONNX Runtime | MIT License | Android's entry; listed if the build links it |
| Google Sans Flex | SIL Open Font License 1.1 | Android's entry |
| Material Symbols | Apache License 2.0 | Android's entry |
| egui, eframe and other Rust crates | MIT License, Apache License 2.0 and others | Replaces "Jetpack, Kotlin and other libraries"; its text is generated from the crates the build links |

Android's "Onest" entry is left out: it is the Comfort style's font and desktop does not ship it.

#### One licence

`large_title_page(the entry's name)`, the same column. `large_title`, then the entry's files as
paragraphs, each in `bodyMedium`, `onSurfaceVariant`, 16 at the sides, 6 above and below (text 720
wide).

- Paragraphs come from `licenceParagraphs`: the files split at blank lines. A block of plain prose is
  joined into one line and wraps to the column. A block with an indented or bulleted line, or a rule
  drawn with `=`, `-`, `_` or `*`, keeps its line breaks.
- **Loading** (the text is `None`): a box 200 tall with `loading_indicator` centred.
- Desktop: the text can be selected (I-beam cursor, ⌘A, ⌘C). The texts are compiled into the binary.

Interaction: back and ⌘[ return to the list, and from the list to Settings. The list scrolls; the bar
takes the title once it has scrolled 44.

### About window

New on desktop. Android has only the About section in Settings (above).

Opens from "About Attic" (`desktop_about_title`) in the macOS app menu, and on every platform from the
About row in Settings. It is a window of the app's own, not the system panel: 360 × 420, fixed size,
no minimise or zoom, titled `desktop_about_title`, one instance (opening it again brings it forward).
Esc and ⌘W close it. It follows the app's theme.

Layout, on `surface`, everything centred horizontally, 32 at the sides (text 296 wide):

| From the top | Element |
|---|---|
| 0 to 28 | Title strip, as the main window's (drag region; on macOS the close light) |
| 48 to 112 | The Headroom mark, 64 tall, `primary` |
| 128 to 164 | "Attic" (`app_name`), `headlineMediumEmphasized`, `onSurface` |
| 168 to 188 | "Version %1$s" (`desktop_about_version`; the build's version, "1.3.0"), `bodyMedium`, `onSurfaceVariant` |
| 204 to 264 | "Attic plays your own music files, from any folder. It has no account and no streaming." (`desktop_about_description`; `settings_about_body` without its count), `bodyMedium`, `onSurface`, centred, up to 3 lines |
| 276 to 308 | "Free software under the GNU General Public License v3.0." (`desktop_about_licence`), `bodySmall`, `onSurfaceVariant`, centred, up to 2 lines |
| 324 to 392 | Links: two rows of two, each link 32 tall, 16 between links, 4 between rows |

Links, in `labelLarge`, `primary`, underlined on hover and focus, pointing-hand cursor:
- Row 1: "Website" (`desktop_about_website`), "Source code" (`desktop_about_source`).
- Row 2: "Privacy policy" (`desktop_about_privacy`), "Open-source licences" (`settings_licences`).

Website, source and privacy open in the system browser: the project's site, its repository and the
site's `privacy.html`, the addresses `README.md` gives. "Open-source licences" closes this window and
shows the Open-source licences page in the main window. Tab moves through the four links; Enter opens.

`PRIVACY.md` describes the phone app; it needs a desktop paragraph before this link ships.

### Recap

Ports `ui/expressive/ExpressiveRecap.kt` · `ExpressiveRecap`, through `ui/WrappedScreen.kt` ·
`WrappedScreen` (model `ui/model/WrappedModel.kt` · `WrappedPageState`, `WrappedPageActions`,
`WrappedData`, `WrappedCard`). View model `WrappedModel`, screen `attic_app::screens::recap`.

What you played in a period: stats, top songs and artists, languages, the listening clock, and the
cards to share. A detail page in the content area, opened from Home's Recap card.

#### Layout at 1280 × 800

```
│ rail │ ←  (Recap, once scrolled)                    detail bar 64, over the list     │
│      │◄──── 216 ────►┌──────────── column 752 ─────────────┐◄──── 216 ────►         │
│      │               │ Recap                                │                        │
│      │               │ [This week│This month│✓ This year│All time]                    │
│      │               │ ┌── headline block, primaryContainer ┐                        │
│      │               │ │ Your 2026 so far                   │                        │
│      │               │ │ 18,460 minutes of music…   ┌┐┌┐┌┐  │                        │
│      │               │ │ ( ▶ Play recap )           └┘└┘└┘  │                        │
│      │               │ └────────────────────────────────────┘                        │
│      │               │ [ Minutes, wide        ][ Plays      ]                        │
│      │               │ [ Songs ][ Artists ][ Days with music ]                       │
│      │               │ [ 12 days               Longest streak ]                      │
│      │               │ Share a card                                                  │
│      │               │ ▯ ▯ ▯ ▯ ▯ ▯ →                                                 │
│      │               │ Top songs                         (▶)                         │
```

The list fills the content area and takes Settings' `readable_inset` (216) as content padding; its
components carry 16 margins, so blocks are 720 wide (x 328 to 1048). The bar is drawn over the list.
Top to bottom:

1. **Bar spacer**, 64. The `detail_app_bar` over it has an empty title and a transparent container
   until the period switch reaches the top of the viewport, then shows "Recap" (`recap_title`) on
   `surfaceContainer`.
2. **Title**: `recap_title`, `displaySmallEmphasized`, letter spacing −0.4; 16 at the sides, 10 below.
3. **Period switch**: `connected_button_group` with `label_width` 86 and `selected_weight` 1.3: "This
   week" (`recap_period_week`), "This month" (`recap_period_month`), "This year"
   (`recap_period_year`), "All time" (`recap_period_all_time`). Default **This year**. Week starts on
   Monday; month and year on their first day.
4. **Headline block** (`Headline`): 16 at the sides, 12 above; `primaryContainer`, 28 corners, 24
   padding. The whole block is clickable and opens the story at its first card.
   - The headline (`recapHeadline`, below) in `headlineLargeEmphasized` with line height 36 and letter
     spacing −0.3, `onPrimaryContainer`.
   - Under it a row, bottom-aligned, 12 between. Start, taking the room: "%1$s minutes of music, told
     in %2$d cards you can share." (`recap_banner_body`; minutes grouped, the number of cards), 8 down,
     `bodyMedium`, `onPrimaryContainer`; then 20 down, `button` "Play recap" (`recap_play`), filled,
     `ButtonSize::Medium`, leading `Symbol.PlayArrow`.
   - End: the **deck**, the first three cards as a stack. Each card is 61.2 wide (108.8 tall, corners
     28 × 61.2 / 360) inside a ring 3 wide in `primaryContainer` (corners 3 more). Front to back:
     card 2 (Minutes), card 3, card 1 (Intro); card *i* behind the front one sits 33.2 × *i* to the end
     and 8 × *i* higher. Drawn back to front, 16 of space above, 2 below. The stack is 133.6 wide.
5. **Stats** (`Stats`): 16 at the sides, 8 above, rows 8 apart. A stat is its figure over its label,
   centred; figures are grouped and in tabular figures and shrink to fit (`fit_text`).
   - Row 1, 114 tall. Minutes, two thirds of the row: `secondaryContainer`, 28 corners, 24 at the
     sides, content at the start: the minutes in `card_text(57, 60, 800, width 88, tracking −0.0175)`,
     `onSurface`, over "Minutes" (`recap_stat_minutes`) in `bodyMedium`, `onSecondaryContainer`. Plays,
     one third: `surfaceContainerHigh`, corners 57 (a pill).
   - Row 2, 114 tall, three equal cells. Songs: `surfaceContainer`, corners at half its height (a disc
     on a phone, a pill at this width). Artists: `primaryContainer` with ink `onPrimaryContainer`, the
     cookie shape stretched to its cell. Days with music: `surfaceContainer`, corners 57 at the top
     and 20 at the bottom.
   - In these cells the figure is `headlineMediumEmphasized` with line height 32 and letter spacing
     −0.3, 10 at the sides, `onSurface`; the label is `labelMedium`, `onSurfaceVariant`, one line:
     "Plays" (`recap_stat_plays`), "Songs" (`recap_stat_songs`), "Artists" (`recap_stat_artists`),
     "Days with music" (`recap_stat_days`).
   - Row 3, 72 tall, full width: `surfaceContainerHigh`, corners 36, 28 at the sides. Start: plural
     `recap_days` ("12 days") in the figure style. End: "Longest streak" (`recap_stat_longest_streak`),
     `bodyMedium`, `onSurfaceVariant`.
6. **Share a card**: `section_header("Share a card" (`recap_share_a_card`))`, then a row that scrolls
   sideways inside the column: one thumbnail per available card, 118 wide (209.8 tall, corners
   28 × 118 / 360), 8 apart, 16 at each end. A click opens the story at that card.
7. **Top songs** (when there are any): `section_header("Top songs" (`recap_top_songs`))` with a
   trailing `play_button`, `PlaySize::Large` (56), reaching 10 above and below and 8 past the header's
   padding. Then a `list_group` of up to 10 `song_row`s: lead `RowLead::RankedCover(rank, cover)`,
   title, artist, trailing `row_count` with plural `recap_plays` ("214 plays"). The row of the song
   playing takes the current-row look, its wave moving while playing.
8. **Top artists** (when there are any): `section_header("Top artists" (`recap_top_artists`))`, then
   up to 10 `song_row`s: lead `RowLead::RankedArtist(rank, cover)`, the artist's name, no subtitle,
   trailing `row_count` "%1$s min" (`recap_minutes_short`). An artist's cover is their most played
   song of the period whose album no higher-ranked artist already shows.
9. **Languages** (when any listen has a language): `section_header("Languages" (`recap_languages`))`,
   then a block 16 from the sides: `surfaceContainer`, 28 corners, 20 padding.
   - A bar 32 tall: one segment per language, widths in proportion to the shares (at least 0.01), 2
     apart; the bar's outer corners 16, inner corners 4. Segment *i* is `primary` mixed into
     `surfaceContainer` at 1, 0.7, 0.48, 0.32, 0.2, then 0.14.
   - 12 down, a legend row per language, 36 tall: a 14 square with 5 corners in the segment's colour,
     12, the language's name (`language_*`, "Unknown" (`language_unknown`) for a code without one) in
     `bodyLarge`, then at the end `recap_percent` ("42%", the share times 100, cut to a whole number)
     in `labelLarge`, tabular, `onSurfaceVariant`.
10. **When you listen**: `section_header("When you listen" (`recap_when_you_listen`))`, then a block
    16 from the sides: `surfaceContainer`, 28 corners, padding start 8, end 20, top and bottom 12. A
    row, centred vertically, 16 between: `listening_dial` 172 square (`label_size` 17, glyph 20, ground
    `surfaceContainer`); then the listener type (`listener_night_owl`, `listener_early_riser`,
    `listener_daytime`, `listener_evening`) in `headlineSmallEmphasized` with line height 28, and 6
    down the clock line (below) in `bodyMedium`, `onSurfaceVariant`.
11. **Footnote** (when the log has a first day): "Counted from Attic's listening log, which began on
    %1$s. A song counts as a play after 30 seconds." (`recap_footnote`; the date as "3 January 2026"),
    `bodySmall`, `onSurfaceVariant`, 32 at the sides, 20 above.

Bottom padding 24, or 104 with the player bar.

At 960 × 640: the inset is 56 and blocks are still 720 wide (x 168 to 888); nothing reflows. At
1600 × 1000: the inset is 376.

#### Wording

- **Headline** (`recapHeadline`): week "Your week in music" (`recap_headline_week`); month "Your %1$s
  in music" (`recap_headline_month`, the month's full name); year "Your %1$s so far"
  (`recap_headline_year_so_far`), and from 24 December "Your %1$s Recap" (`recap_headline_year`); all
  time "Everything you've played" (`recap_headline_all_time`).
- **Period label** (`recapPeriodLabel`, on the story's bar and every card's foot): "Week of %1$s"
  (`card_period_week`, the week's Monday as "16 Nov"); "%1$s %2$s" (`card_period_month`, "November
  2026"); "%1$s so far" (`card_period_year_so_far`), and from 24 December the year alone; "All time"
  (`card_period_all_time`).
- **Listener type**: the three hours in a row with the most listening start at hour *h*; with
  *m* = (*h* + 1) mod 24, 5 to 9 is Early riser, 10 to 16 Daytime listener, 17 to 21 Evening unwinder,
  otherwise Night owl.
- **Clock line** (`recapClockLine`): "%1$s Your busiest hour starts at %2$s." (`recap_busiest_hour`).
  `%1$s` is the type's line (`listener_night_owl_line`, `listener_early_riser_line`,
  `listener_daytime_line`, `listener_evening_line`). `%2$s` is the first hour with the most listening:
  "midnight" (`hour_midnight`), "noon" (`hour_noon`), "%1$d am" (`hour_am`) or "%1$d pm" (`hour_pm`).

#### States

- **Loading** (no recap yet, or the one held is for another period): under the period switch, a box
  300 tall with `loading_indicator` centred. Switching period shows this until the new recap arrives.
- **Empty** (no plays in the period): `empty_state` with `Symbol.CalendarMonth`, title "Nothing played
  this week yet" (`recap_empty_week`), `recap_empty_month`, `recap_empty_year` or
  `recap_empty_all_time`, body `recap_empty_body`. The story cannot open.
- **Loaded**: the list above. Sections with no data are left out, as marked.
- The recap rebuilds when a listen is logged or the library changes.

#### Interaction

- **Period switch**: click a segment; ← and → move, Space or Enter selects.
- **Headline block, "Play recap"**: open the story at card 1. **A thumbnail**: opens it at that card.
- **Top songs' play button**: if the queue's context is the top songs, play or pause; otherwise play
  them from the top. The context is named "Your top songs" (`desktop_recap_top_songs_context`; a
  literal in the Android model).
- **A top song row**: click plays the top songs from that row. Right click opens the track menu (the
  long press on Android); the row has no overflow button, since the play count takes its end.
- **A top artist row**: click opens the artist.
- **Scroll**: the list scrolls; the bar stays. The thumbnails scroll sideways with a horizontal wheel
  or trackpad gesture, Shift and the wheel, or ← and → while one has focus.
- **Drag and drop**: only the window's.

### Recap story

Ports `ui/expressive/ExpressiveRecapStory.kt` · `ExpressiveRecapStory` (model `WrappedModel.kt` ·
`WrappedStoryState`, `WrappedStoryActions`).

The cards one at a time, on a timer. A full-window overlay over the shell (it covers the rail and the
player bar; the traffic lights stay), drawn in the scheme of the card it shows: `from_art(the card's
seed)` in the app's light or dark. Its ground, the scrim, is `surfaceContainerLowest` in dark and
`surfaceContainer` in light, opaque. It fades in and out on `defaultEffects`.

#### Layout

The story keeps a phone's proportions, 411 : 914, as tall as the window allows under the title strip,
centred on the scrim: frame height = window height − 28, frame width = height × 411 / 914.

```
        ┌───────── frame ─────────┐
        │ ✕  Recap           5 of 10 │  top bar 64
        │    2026 so far             │
        │ ┌──────────────────┐ ┌─┐  │
        │ │                  │ │ │  │  card, 9:16, and the next card's
        │ │       card       │ │ │  │  first 40 as a sliver
        │ │                  │ │ │  │
        │ └──────────────────┘ └─┘  │
        │ ∿∿∿∿∿∿∿∿▮─────·────·────  │  progress 44
        │ ( Save image… )(Copy image)│  buttons
        │                            │  80 for a message
        └────────────────────────────┘
```

Top to bottom in the frame:
- **Top bar**, 64 tall, 8 at the sides, 4 between parts: `icon_button(Symbol.Close)` with tooltip
  "Close" (`story_close`) and Esc; then, taking the room, "Recap" (`recap_title`) in `labelMedium`,
  `onSurfaceVariant`, over the period label in `titleSmall`, weight 600, letter spacing 0, one line;
  then the position, "%1$d of %2$d" (`story_position`, "5 of 10"), `labelLarge`, weight 600, tabular,
  `onSurfaceVariant`, 8 before it and 16 after.
- **Card area**, taking the height left, 6 of padding at its top. Card width = min(frame width − 88,
  area height × 9 / 16); card height = width × 16 / 9; card corners 28 × width / 360. A row, 20 from
  the frame's sides, centred vertically, 8 between: the card, then the **sliver**: 40 wide, as tall
  as the card, 20 corners, showing the start edge of the next card drawn at the card's width. After
  the last card the sliver is empty.
- **Progress** (`story_progress`), 44 tall, 24 at the sides, 8 above.
- **Buttons**, 24 at the sides, 8 above, 8 between, equal widths: "Save image…" (`desktop_story_save`),
  `ButtonVariant::Tonal`, and "Copy image" (`desktop_story_copy`), filled. By the row's width (frame
  width − 48):

  | Row width | Buttons |
  |---|---|
  | 344 and wider | `ButtonSize::Medium` (56), leading `Symbol.Download` and the copy glyph (Material Symbols `content_copy`, new to the icon set), outlined |
  | 280 to 344 | `ButtonSize::Medium`, no leading glyph |
  | under 280 | `ButtonSize::Small` (40), no leading glyph; labels narrow before they truncate |

- **Message room**, 80. The snackbar shows here: centred in the window, 24 above its bottom edge, so
  it clears the buttons by 8. (Android leaves 72 and puts the message 14 up.)

| Window | Frame | Card area height | Card | Scale | Button row |
|---|---|---|---|---|---|
| 1280 × 800 | 347.1 × 772 | 506 | 259.1 × 460.7 | 0.720 | 299.1: Medium, no glyphs |
| 960 × 640 | 275.2 × 612 | 362 | 187.2 × 332.8 | 0.520 | 227.2: Small |
| 1600 × 1000 | 437.1 × 972 | 706 | 349.1 × 620.7 | 0.970 | 389.1: Medium with glyphs |

At all three sizes the card is bound by the frame's width, so it sits centred in the height it has.

#### Progress

`story_progress(progress, stops, running)`, ported from `ui/expressive/PlayControls.kt` ·
`StoryProgress`: the seek bar's drawing as a line that cannot be dragged, one line for the whole
sequence.
- Value: (card index + the card's timer, 0 to 1) / number of cards.
- Track 4 thick, centred in the 44. The handle is a bar 4 wide and 28 tall, fully rounded, `primary`,
  at x = 10 + (width − 20) × value. Before it, ending 6 short of it: a wave in `primary`, stroke 4,
  wavelength 32, amplitude 3.5, starting at x 2. After it, starting 6 past it: a straight line in
  `outlineVariant`, stroke 4, round caps, to 2 from the end.
- Stops: a dot of radius 2 in `onSurfaceVariant` at *i* / count of the width for each card after the
  first, drawn only while it is more than 2 past the start of the line ahead of the handle.
- While running the wave travels. Held, its amplitude settles to 0 on `defaultSpatial` and it stops.

#### Timing and interaction

- Each card shows for 7 seconds, linear. The timer waits while the card is held, while a save or copy
  is in progress (a system dialog is open), and while the window is not focused or is minimised. After
  the last card's time the story stays on it; it does not close itself.
- **Next**: click the right half of the card, click the sliver, or →. On the last card, next closes
  the story.
- **Previous**: click the left half of the card, or ←. On the first card nothing happens.
- **Hold**: Space, for as long as it is down; or the pointer button pressed on the card for 300 ms or
  longer, until release (a shorter press is a click). While held the card scales to 0.93, its corners
  go to 40, the sliver shortens to 0.93 of its height (all on `defaultSpatial`) and the wave lies flat.
  A release after a hold does not move the story. Space does not play or pause while the story is open.
- **Close**: Esc, or the close button.
- **Save and copy**: ⇧⌘S and ⌘C, or the buttons.
- **Changing card**: the new card slides in from the side it lies on and fades in (`defaultSpatial`,
  `defaultEffects`) while the old one slides out the other way and fades (`fastEffects`). The scrim's
  scheme changes with the card.
- The Minutes card counts its figure up from 0 over 1,600 ms (ease `cubic-bezier(0.4, 0, 0.2, 1)`)
  each time it becomes the story's card.
- Tab order: close, the card, Save image…, Copy image.

Desktop does not copy Android's back zone, the card's left third, or its release after a hold, which
still counts as a tap.

#### States

- Opens only when the recap is loaded and not empty. Cards are `WrappedCard.available(data)`; the
  starting card is clamped to that list.
- **Busy** (saving or copying): the timer waits; a second request is ignored.
- Messages show in the story itself, since it covers the shell's snackbar.

#### The share image

Ports `ui/ShareImage.kt` · `ShareImage`. Android shares a 1080 × 1920 PNG through the share sheet and
saves one to Pictures/Attic. Desktop has no share sheet.

- The image: the card shown, its 360 × 640 drawing rendered at 3×, 1080 × 1920, PNG, square corners,
  at rest (not scaled for a hold) and with the Minutes figure at its total.
- **Save image…**: the system save dialog, titled "Save image" (`desktop_story_save_title`), type "PNG
  image" (`desktop_png_file_type`, `*.png`), opening in the user's Pictures folder, file name
  `attic-recap-{card}-{seconds}.png`: the card's file name (table below) and the Unix time in seconds.
  Then the snackbar "Image saved" (`desktop_message_saved_image`) or "Couldn't save the image"
  (`message_save_failed`). Cancel shows nothing.
- **Copy image**: puts the image on the system clipboard. Snackbar "Image copied"
  (`desktop_message_copied_image`) or "Couldn't copy the image" (`desktop_message_copy_failed`).

### Recap cards

Ports `ui/expressive/ExpressiveRecapCards.kt` · `ExpressiveRecapCard`, `ListeningDial`, `FitText`,
`cardText`. Kit: `attic_kit::recap_card(card, data, width, animate)`, `listening_dial`, `fit_text`,
`card_text`.

One drawing serves the story, the thumbnails, the deck and the image: a fixed 360 × 640 canvas scaled
by width / 360. Every number below is in canvas units.

- **Colours**: `from_art(seed, dark = true)` of one of the period's covers, in both themes, never the
  app scheme, so the image someone receives is the one the sender saw. Seed: the tint of the cover in
  the table; with no cover, or a cover without art, the fixed seed `#6750A4`.
- **Type**: `card_text(size, line height, weight, width = 100, round = true, tracking = 0)` is Google
  Sans Flex at the optical size for `size`, the width axis at `width` (50 to 100), the roundness axis
  at 100 when `round`, weight 300 to 800, tracking in em. `headline(size, line, weight = 800, width =
  100)` is `card_text` with `round` and tracking −0.02. The label style is `card_text(18, 24, 600,
  round = false)`. Text not styled otherwise is `card_text(16, 23, 500, round = false)`. The system's
  text size does not scale a card.
- **`fit_text`**: one line; if wider than its room, the size and line height scale down by room /
  width. **Narrowing text** (`narrowing_text`) is the kit's: full width, then narrower, then ellipsis.
- **Frame** (`CardFrame`): the ground fills the card and sets the ink. At the foot, 24 from the sides
  and 20 from the bottom, a row 28 tall, 8 between: a 28 square with 9 corners in the ink holding the
  Headroom mark 16 tall in the ground's colour; "Attic" (`card_footer_name`) in `card_text(16, 20,
  700)`, taking the room; the period label in `card_text(13, 16, 600, round = false)`, one line, in a
  pill of the ink at 14%, 10 at the sides, 4 above and below.
- **Wave** (`drawWave`): y = centre + amplitude × sin(2π × ((x − start) / wavelength − phase)), stroked
  with round caps.
- `song(n)` below is the period's *n*th top song counting from 0, wrapping round the list.

| # | Card | File name | Shown when | Cover for the seed | Ground, ink |
|---|---|---|---|---|---|
| 1 | Intro | `intro` | always | `song(0)` | `surfaceContainer`, `onSurface` |
| 2 | Minutes | `minutes` | always | `song(3)` | `primary`, `onPrimary` |
| 3 | Top song | `top-song` | 1 top song or more | `song(0)` | `primaryContainer`, `onPrimaryContainer` |
| 4 | Top songs | `top-songs` | 3 or more | `song(1)` | `primary`, `onPrimary` |
| 5 | Top artist | `top-artist` | 1 top artist or more | the top artist's cover, else `song(0)` | `primaryContainer`, `onPrimaryContainer` |
| 6 | Top artists | `top-artists` | 3 or more | `song(4)` | `surfaceContainer`, `onSurface` |
| 7 | Languages | `languages` | any language | `song(2)` | `surfaceContainer`, `onSurface` |
| 8 | Listening clock | `listening-clock` | always | `song(3)` | `surfaceContainer`, `onSurface` |
| 9 | Highlights | `highlights` | the period has a biggest day | `song(5)` | `tertiaryContainer`, `onTertiaryContainer` |
| 10 | Summary | `summary` | always | `song(0)` | `surfaceContainer`, `onSurface` |

**1 Intro.** 24 from the sides, 40 from the top: the period's line in `headline(54, 52)`: "Your week
in music" (`card_intro_week`), "Your month in music" (`card_intro_month`), "Your year so far"
(`card_intro_year`) or "Everything you've played" (`card_intro_all_time`); 14 down, "%1$s minutes
across %2$s songs. Here's what you played." (`card_intro_body`) in `card_text(17, 24, 500, round =
false)`, `onSurfaceVariant`. At the bottom, 28 from the sides and 74 from the bottom: the period's word,
at most four characters, one per cell of a two-column grid of squares 8 apart (148 each): the year's
digits; the month's short name cut to three letters; "Week" (`card_intro_word_week`); "All"
(`card_intro_word_all`). Each character is `card_text(104, 104, 800)`, centred on its shape:

| Cell | Shape | Fill | Character |
|---|---|---|---|
| 1 | circle | `primary` | `onPrimary` |
| 2 | cookie | `primaryContainer` | `onPrimaryContainer` |
| 3 | corners 74 at the top, 24 at the bottom | `surfaceContainerHighest` | `primary` |
| 4 | puff | `tertiaryContainer` | `onTertiaryContainer` |

**2 Minutes.** The player's seek line at poster size, stopped where today falls in the period: *p* =
weekday / 7 (Monday is 1), day / days in the month, day of the year / days in the year, or 1 for all
time. In a band 112 tall starting 72 from the top, with *t* = 348 × *p*: a wave in the ink from x −48 to
*t* − 22, centre y 56, wavelength 96, amplitude 26, phase 0.5, stroke 18; the handle, a bar 12 × 112
with 6 corners in the ink at x *t*; and, if *t* + 26 is under 360, the rest of the track, 18 tall with
9 corners in `inversePrimary`, from x *t* + 26 to 372 at y 47. At the bottom, 24 from the sides and 80
up: "You listened for" (`card_minutes_lead`) in the label style; 4 down and 3 to the start, the minutes,
grouped, as `fit_text` in `card_text(156, 128, 800, width = 50, tracking = −0.01)`; "minutes"
(`card_minutes_unit`) in `card_text(49, 52, 800)`, 2 to the start; 14 down, in `card_text(18, 26, 500,
round = false)`: with an hour or more, "That's about %1$s across %2$s." (`card_minutes_hours_days`;
plural `card_hours` of minutes / 60, plural `recap_days` of days with music), otherwise "Just getting
started across %1$s." (`card_minutes_starting`).

**3 Top song.** 24 from the sides and top: the cover, 312 square, 28 corners. 18 down, a row centred
vertically, 8 between. Start: "Your top song" (`card_top_song`) in the label style; 4; the title as
narrowing text in `headline(34, 36)`, up to 2 lines; 6; the artist in `card_text(15, 20, 500, round =
false)`, `onSurfaceVariant`, up to 2 lines. End: a 112 sunny shape in `primary` holding, centred, the
play count as `fit_text` in `card_text(36, 34, 800)` with 14 at its sides, over the count's word
("plays": plural `recap_plays` with its figure taken out) in `card_text(13, 16, 700)`, both `onPrimary`.

**4 Top songs.** 24 from the sides, 32 from the top: "Songs you kept coming back to"
(`card_top_songs_headline` with its line breaks made spaces) in `headline(36, 38)`. 20 down, the top 5
as rows 3 apart. The first row is 104 tall, the others 72; corners 6, with 28 on the first row's top
and the last row's bottom. The first row is `onPrimary` with ink `primary`; the others `inverseSurface`
with ink `onPrimary`. In a row, 12 from its start and 16 from its end, 10 between: the rank in
`card_text(22, 22, 800)`, centred in 20; the cover, 72 with 16 corners on the first row, 48 with 12 on
the others; the title (first row: narrowing text, `card_text(20, 23, 800)`, 2 lines, 2 under it;
others: `card_text(16, 21, 700, round = false)`, one line) over the artist in `card_text(13, 17, 500,
round = false)` at 76% of the ink, one line; at the end, right-aligned, the play count in
`card_text(19, 20, 800, round = false)`, tabular, over its word in `card_text(10, 12, 600, round =
false)` at 76%.

**5 Top artist.** A 300 box, centred, 36 from the top: behind, a 316 cookie turned 20° in `primary`;
on it the artist's cover as a 300 cookie (`artist_cover`). 34 down, 24 from the sides: "Your top
artist" (`card_top_artist`) in the label style; the name as narrowing text in `headline(52, 60)`, one
line, at widths 82, then 66, then 50; 8 down, "%1$s minutes over %2$s. Number one of the %3$s artists
you played." (`card_top_artist_body`: their minutes, plural `recap_plays`, the period's artist count)
in `card_text(16, 23, 500, round = false)`.

**6 Top artists.** 24 from the sides, 32 from the top: "The artists" / "on repeat"
(`card_top_artists_headline`, two lines) in `headline(36, 38)`, `primary`. 20 down, the top 5.
- First: a block 132 tall in `primary`, corners 28 at the top and 6 at the bottom (28 when it is the
  only one), 14 padding, 16 between: a 104 `artist_cover`; then in `onPrimary` "1" in `card_text(22,
  22, 800)`, 2 down the name as narrowing text in `card_text(24, 28, 800)`, and "%1$s minutes"
  (`card_minutes`) in `card_text(14, 20, 500, round = false)`.
- The rest in rows of two, 3 under what is above, 3 between; a lone cell takes the row. Each cell is
  `surfaceContainerHighest`, 14 padding, corners 6, with 28 on the last row's outer bottom corners:
  a 60 `artist_cover`; 10 down the name as narrowing text in `card_text(16, 21, 700, round = false)`;
  the minutes in `card_text(13, 17, 500, round = false)`, `onSurfaceVariant`; and its rank (2 to 5)
  in `card_text(22, 22, 800)`, `primary`, at the cell's top end, 2 in.

**7 Languages.** 24 from the sides, 32 from the top: "What you listened in" (`card_languages_label`)
in the label style. 18 down, a treemap of the top 5 languages in a 312 × 444 box, tiles 3 apart.
- Layout, tiles in order of share (each at least 0.005), with *f* = the tile's share / the shares not
  yet placed: the first tile takes a full-height column at the start, (width − 3) × *f* wide. Each
  later one cuts the room left across its longer side: a column at the start when the room is wider
  than tall, else a row at the top, (height − 3) × *f* tall. The last takes what is left.
- A tile's corner is 28 where it is a corner of the box, else 6.
- Fill: `primary` mixed into `surfaceContainer` at 1, 0.68, 0.34, 0.21, 0.11. Ink: `onPrimary` on the
  first two, `onSurface` on the rest.
- Padding 14 at the sides and 16 above and below on the first three, 10 all round on the others. A
  tile under 40 in either direction stays blank.
- Content, both `fit_text`: the share as `recap_percent` over the language's name.

  | Tile | Percent | Name |
  |---|---|---|
  | 1 | `card_text(68, 66, 800, width = 50)` | `card_text(28, 34, 800)` |
  | 2 | `card_text(60, 56, 800, width = 72)` | `card_text(20, 26, 700)` |
  | 3 | `card_text(44, 42, 800, width = 72)` | `card_text(16, 22, 700)` |
  | 4 | `card_text(24, 26, 800, width = 72)` | `card_text(12, 16, 600)` |
  | 5 | `card_text(24, 26, 800, width = 72)` | `card_text(10.5, 16, 600, width = 50)` |

**8 Listening clock.** 24 from the sides, 32 from the top: "Your listening clock" (`card_clock_label`)
in the label style, `primary`; the `listening_dial`, 324 square (6 past each side of the column),
`label_size` 11, glyph 20, ground `surfaceContainer`; 2 down, the listener type as narrowing text in
`headline(56, 58)`, up to 2 lines; 8 down, the clock line in `card_text(16, 23, 500, round = false)`,
`onSurfaceVariant`.

`listening_dial(hours, type, ground, size, label_size, glyph)` is drawn on 288 units, scaled to its
size, centre (144, 144):
- 24 bars, hour *h* at angle *h* / 24 of a turn clockwise from straight up. Each has a track from
  radius 34 to 100, stroke 8.5, round caps, `surfaceContainerHighest`. An hour with listening has a bar
  over it from 34 to 34 + 66 × (its time / the busiest hour's): `primary` for the busiest hour,
  `primary` mixed 58% into `ground` for the rest.
- Labels in `card_text` at `label_size` units, `round = false`, weight 600 in `onSurfaceVariant`, or
  weight 800 in `primary` when it is the busiest hour: "12 am" centred on (144, 30); "6 am" starting
  at (254, 144); "12 pm" centred on (144, 260); "6 pm" ending at (34, 144); each centred vertically on
  its point (`hour_am`, `hour_pm`).
- If the busiest hour is none of those four and has listening, its label is drawn strong at radius 115
  on its angle: ending there when more than 8 to the start of the centre, starting there when more than
  8 to the end, else centred.
- Hub: a circle 23% of the dial's width in `secondaryContainer`, holding the type's glyph, filled, in
  `onSecondaryContainer`: `Bedtime` (Night owl), `WbTwilight` (Early riser), `WbSunny` (Daytime
  listener), `NightsStay` (Evening unwinder).

**9 Highlights.** 24 from the sides, 34 from the top: "The good bits" (`card_highlights_headline`) in
`headline(48, 48)`. 22 down, the first four of these that apply, in rows of two, 3 apart:

| Applies when | Figure | Line |
|---|---|---|
| always (the card needs it) | "%1$s min" (`card_highlight_biggest_day_value`) | "on %1$s, your biggest day" (`card_highlight_biggest_day`; "Saturday 14 November") |
| a song was played 3 or more times in a day, and it is among the top songs | "%1$s×" (`card_times`) | "%1$s in a single day" (`card_highlight_repeat`, its title) |
| the longest streak is 2 days or more | plural `recap_days` | "in a row with music" (`card_highlight_streak`) |
| any song was played for the first time | the count | plural `card_highlight_first_plays` |
| radio chose 5% or more of the listening | `recap_percent` | "of your listening picked by radio" (`card_highlight_radio`) |

A cell is 204 tall, corners 8, with 64 on the grid's four outer corners (a lone cell in a row takes
both of that row's). The first and fourth cells are `onTertiaryContainer` with ink `tertiaryContainer`;
the second and third `primaryContainer` with ink `onPrimaryContainer`. Padding: start 26 in the first
column and 20 in the second, end 14, top 30. The figure is `fit_text` in `card_text(40, 42, 800, width
= 80)`; 8 down, the line in `card_text(14, 19, 500, round = false)`, up to 5 lines.

**10 Summary.** 24 from the sides, 28 from the top: the headline (`recapHeadline`) in `headline(33,
38)`, `primary`. 16 down, blocks 3 apart:
- **Top songs** (with a top song): 124 tall, `surfaceContainerHighest`, 16 padding, 14 between, centred
  vertically: the top song's cover, 92 with 16 corners; then "Top songs" (`card_summary_top_songs`) in
  `card_text(13, 16, 600, round = false)`, `onSurfaceVariant`; 2 down its title as narrowing text in
  `card_text(19, 24, 800)`; 10 down the covers of songs 2 to 5, 38 with 10 corners, 6 apart.
- **Top artists** (with a top artist): the same with "Top artists" (`card_summary_top_artists`), a 92
  `artist_cover`, the name, and artists 2 to 5 as 38 cookies.
- A row 124 tall, 3 between. **Minutes**, taking the room: `primary`, 18 at the sides, content centred
  vertically: "Minutes" (`card_summary_minutes`) in `card_text(13, 16, 600, round = false)` over the
  minutes as `fit_text` in `card_text(56, 58, 800, width = 66)`, both `onPrimary`. **Mostly in**, 112
  wide: `primaryContainer`, 18 at the sides: "Mostly in" (`card_summary_mostly_in`) in the same small
  style over, 4 down, the top language's name (the listener type when there is none) as `fit_text` in
  `card_text(30, 34, 800)`, both `onPrimaryContainer`.
- Corners: 6 everywhere inside; 28 on the stack's four outer corners (the first block's top, or the
  row's top when there are no blocks; Minutes' bottom start; Mostly in's bottom end).
- A wave in `primaryContainer`, 24 from the start and 72 from the bottom, in a 312 × 24 strip: from x 6
  to 306, centre y 12, wavelength 48, amplitude 7.5, phase 0.5, stroke 8.

Drawing notes for egui:
- Write each card once as a function of a scale and a small canvas trait, with two targets: egui's
  painter for the story (it animates), and an offscreen raster for the 1080 × 1920 image.
- Thumbnails and the deck are textures rendered once per card and data at twice their size, not live
  drawings: text at 0.17 scale laid out every frame costs more than it shows.
- The treemap, dial and waves are plain paths; the cookie, sunny and puff shapes are the kit's radial
  shapes, scaled to their box in x and y separately.

### Analysis progress

Android ports: `analysis/AnalysisWorker.kt` · `AnalysisWorker` (the run, its notification, its
constraints), `analysis/AnalysisProgress.kt` · `AnalysisProgress`, and `AnalysisRow` in
`ExpressiveSettings.kt`.

What Android does:
- WorkManager analyses songs only while the phone charges; it is scheduled again on every library
  change. "Analyse now without a charger" (`settings_analyse_now`) in Settings starts a run at once.
- While it runs, a silent ongoing notification on the channel "Song analysis" (`analysis_channel`)
  shows "Analysing your songs" (`analysis_notification_title`), "%1$s of %2$s"
  (`analysis_notification_progress`), a determinate bar and one action, "Stop"
  (`analysis_notification_stop`). Stop cancels the run and the queued one, until the next library
  change or launch schedules it again. There is no pause.
- A song counts as done once its sound and styles (or a finding that it cannot be read), its loudness
  and its transitions are stored. Progress is saved per song, so stopping loses nothing. Songs played
  recently (the last 200) go first. Mood scores are worked out every 50 songs and at the end.

Desktop has no notification. It shows an indicator at the rail's foot with a pop-over, and the same
status as a row in Settings › Song radio and on the Moods and interests page.

#### When analysis runs

- One song at a time on a low-priority background thread, in Android's order, while Attic is open.
- It starts by itself at launch and after any scan that leaves songs without analysis, when the
  computer is on mains power or has no battery. On battery it waits, as the phone waits for a charger.
- Pause holds it for this session. Resume, the next launch, or a scan that adds songs starts it again
  (Android's Stop is undone the same way).
- "Analyse now on battery" starts it without waiting for power.

#### States

| State | When | Indicator | Tooltip |
|---|---|---|---|
| Idle | Nothing to analyse, or an empty library | Hidden | |
| Running | Working through songs | Ring at done / total; `Symbol.GraphicEq` | `analysis_notification_title`, then on a second line `analysis_notification_progress` ("412 of 1,280") |
| Paused | Paused by you | Ring holds; `Symbol.Pause` | "Song analysis paused" (`desktop_analysis_paused_title`), then the same count |
| Waiting | Songs left, on battery, not started by hand | As Paused | "Song analysis paused", then "Continues when this computer is plugged in." (`desktop_analysis_waiting`) |
| Done | The run has just finished | Full ring; `Symbol.Check` | "All %1$s songs analysed." (`settings_analysis_done`) |

Done lasts 6 seconds, or until the pop-over closes if it is open, then the indicator fades out on
`defaultEffects` and the state is Idle. The indicator fades in the same way.

#### The indicator

`circular_progress` (40, determinate, the kit's: `primary` on a `secondaryContainer` track, 4 gap),
centred in the rail (x 28 to 68), its bottom edge 16 above the window's bottom edge. A 20 glyph in
`onSurfaceVariant` sits in its centre. It is a button: hover, focus and pressed layers on the 40
circle, a 48 hit area, and the tooltip above it, its start edge kept 8 inside the window. Click, Enter or
Space opens the pop-over. It is the last
stop in the rail's Tab order.

#### The pop-over

320 wide, hugging its content (about 222 tall), on `surfaceContainer` with 16 corners and the menu's
shadow, 16 padding. Its start edge is 16 from the window's start edge and its bottom edge 8 above the
indicator (64 above the window's bottom edge), so it lies over the rail's foot and the content area.
A click outside, Esc or a second click on the indicator closes it. It opens with focus on its button.

| Top to bottom | Running | Paused | Waiting | Done |
|---|---|---|---|---|
| Title, `titleMediumEmphasized`, `onSurface` | "Analysing your songs" (`analysis_notification_title`) | "Song analysis paused" (`desktop_analysis_paused_title`) | "Song analysis paused" | "All %1$s songs analysed." (`settings_analysis_done`) |
| 4 down: count, `bodyMedium`, tabular, `onSurfaceVariant` | "%1$s of %2$s songs" (`desktop_analysis_count`), both grouped | the same | the same, then on a second line `desktop_analysis_waiting` | none |
| 14 down: `wavy_linear_progress`, 10 tall, 288 wide | wave moving | flat (`running = false`) | flat | full, flat |
| 14 down: what it is for, `bodySmall`, `onSurfaceVariant` | "Radio finds similar songs by listening to your files. This happens on this computer, and nothing is uploaded." (`desktop_settings_radio_privacy`) | the same | the same | the same |
| 16 down, at the end: `button`, `ButtonVariant::Tonal`, `ButtonSize::Small` | "Pause" (`pause`) | "Resume" (`desktop_analysis_resume`) | "Analyse now on battery" (`desktop_settings_analyse_now`) | no button |

#### The row (`analysis_row`)

In Settings › Song radio and on the Moods and interests page: `set_icon_row(Symbol.GraphicEq)`, not
clickable itself, with Android's layout.
- `supporting_text`: `desktop_settings_radio_privacy` (Android's `settings_radio_privacy` says "this
  phone").
- 14 down, a progress line, 6 above the status: `wavy_linear_progress` while running, `linear_progress`
  otherwise, both at done / total.
- `status`: Running "Analysing songs: %1$s of %2$s" (`settings_analysis_running`). Done, or nothing
  left, "All %1$s songs analysed." (`settings_analysis_done`). Paused "%1$s of %2$s songs analysed.
  Analysis is paused." (`desktop_settings_analysis_paused`). Waiting "%1$s of %2$s songs analysed. The
  rest continue when this computer is plugged in." (`desktop_settings_analysis_waiting`). Counts are
  grouped.
- 14 down, a tonal `ButtonSize::Small` button: "Pause" (`pause`) while running, "Resume"
  (`desktop_analysis_resume`) while paused, "Analyse now on battery" (`desktop_settings_analyse_now`)
  while waiting, none when done.

### Dropping files on the window

New on desktop. Dropped folders become music folders; dropped audio files play, which ports Android's
"open with" (`playback/OpenWith.kt` · `OpenWith`, `data/OpenWithResolver.kt`, `PlayerClient.playExternal`).

#### The overlay

Shown while a drag carrying files is over the main window, in any state of the app, above every page,
dialog and overlay. It fades in on `defaultEffects` while the zone grows from 0.98 to 1 on
`defaultSpatial`, and fades out on `fastEffects` when the drag leaves or drops.

- **Scrim**: black at 32% over the whole window.
- **Zone**: a rectangle 24 from the window's start, end and bottom edges and 24 under the title strip
  (so 1232 × 700 at 1280 × 800, 912 × 540 at 960 × 640), 28 corners, filled with `surfaceContainerHigh`
  at 92%, with a dashed outline 2 thick drawn 1 inside its edge, dash 12, gap 8.
- **Content**, centred in the zone: the kit's `empty_state` (a 112 square with 36 corners in
  `secondaryContainer` holding a 48 glyph in `onSecondaryContainer`; 24; the title in
  `headlineSmallEmphasized`; 8; the body in `bodyMedium`, `onSurfaceVariant`), text at most 400 wide.

What it says depends on what is dragged. Items that are neither folders nor audio files are ignored
when something else in the drag can be used.

| Drag holds | Outline | Glyph | Title | Body |
|---|---|---|---|---|
| Folders only | `primary` | `FolderOpen` | "Drop to add to your library" (`desktop_drop_folders_title`) | One: "Attic will scan %1$s and the folders inside it." (`desktop_drop_folder_body`, its name). More: plural `desktop_drop_folders_body` ("Attic will scan %1$s folders and the folders inside them.") |
| Audio files only | `primary` | `MusicNote` | "Drop to play" (`desktop_drop_audio_title`) | One: the file's name without its extension. More: plural `desktop_drop_audio_body` ("%1$s audio files") |
| Folders and audio files | `primary` | `LibraryMusic` | "Drop to add and play" (`desktop_drop_mixed_title`) | "Folders join your library. Audio files play now." (`desktop_drop_mixed_body`) |
| Nothing Attic can use | `outline` | `MusicOff` | "Attic can't play this" (`desktop_drop_unsupported_title`) | "Drop a folder of music, or audio files." (`desktop_drop_unsupported_body`) |

An audio file is one with an extension the library scan accepts (the scan's list; `playback/MimeType.kt`
names mp3, m4a, flac, ogg, opus and wav). If the system gives no paths until the drop, the overlay
shows the mixed row.

#### On drop

- **Folders**: each is added as a music folder and scanned, exactly as "Add music folder…" in Settings
  does, with its snackbars (`desktop_folder_added`, `desktop_folders_added`,
  `desktop_folder_already_added`). The app stays on the screen it was on. During first run a dropped
  folder counts as the folder chosen there.
- **One audio file**, as Android:
  - A song in the library plays where a click in the app would play it: in its album from that song,
    or among all songs when it has no album.
  - Any other file plays once: it goes in after the current song and starts now; the rest of the
    queue, its context and the saved queue stay as they were, and the queue carries on when it ends.
    It is kept out of the library, the saved queue, history, favourites and playlists. Its title comes
    from its tags, else its file name without the extension, else "Audio file" (`open_with_untitled`).
    Dropping the same file again restarts it.
- **Several audio files** (Android's "open with" takes one): all of them go in after the current song
  in the order dropped, each as its library song when it has one and as a file of its own otherwise,
  and the first starts now. The queue's context does not change.
- **Folders and audio files**: both of the above.
- **Nothing usable**: nothing changes; snackbar "Couldn't open this file" (`message_open_failed`).
- A file that cannot be read or decoded: the same snackbar; the others in the drop still play.

Android opens Now Playing after "open with". Desktop does not: the player bar already shows the song.

Drawing notes for egui: the dashed outline is a path, the rounded rectangle's points with its corner
arcs sampled, drawn as a dashed line. Classify the drag once when it enters, not every frame.

## Copy

- Every string Android has is used under its Android id, from `app/src/main/res/values/strings.xml`.
  `desktop/scripts/strings.py` turns that file and `desktop/scripts/strings-desktop.txt` into
  `desktop/crates/attic-core/src/strings.rs`; plurals keep their `one` and `other` forms and
  `%1$s` placeholders.
- The names are the Android app's: Home, Search, Library, Favourites, Recap, Instant mixes, Mixes,
  Songs, Albums, Artists, Playlists, Up next, Now playing.
- Where an Android string says "phone" or "device", desktop says "computer"; where it says "Tap",
  desktop says "Click". Each such string has a `desktop_` twin in the table and the Android one is
  not shown.
- Counts are formatted with the locale's grouping ("1,240 songs"). Durations use
  `duration_hours_minutes` and `duration_minutes`, joined to a count by `songs_and_duration`.
- macOS menu titles and items are in title case, as the system's are ("Add Music Folder…"). Buttons,
  rows, tooltips and the menus the app draws itself are in sentence case ("Add music folder").
- An ellipsis ends an item that opens a dialog before it acts ("New playlist…" in a menu; the button
  in a dialog has none).
- No string names another company's product. The file manager is "folder" ("Show in folder"), the
  macOS menu bar is "menu bar", the Windows tray is "system tray".

### New strings

Desktop strings Android does not have. Ids start with `desktop_`.

#### The menu bar and the shell

| Id | English | Where |
|---|---|---|
| `desktop_menu_about` | About Attic | App menu; the mark's menu on Windows and Linux |
| `desktop_menu_settings` | Settings… | App menu |
| `desktop_menu_quit` | Quit Attic | App menu |
| `desktop_menu_file` | File | Menu title |
| `desktop_menu_add_folder` | Add Music Folder… | File |
| `desktop_menu_rescan` | Rescan Library | File |
| `desktop_menu_new_playlist` | New Playlist… | File |
| `desktop_menu_back_up` | Back Up… | File |
| `desktop_menu_restore` | Restore… | File |
| `desktop_menu_close_window` | Close Window | File |
| `desktop_menu_edit` | Edit | Menu title; its items (Undo, Redo, Cut, Copy, Paste, Select All) are the system's |
| `desktop_menu_find` | Find | Edit |
| `desktop_menu_playback` | Playback | Menu title |
| `desktop_menu_seek_forward` | Seek Forward | Playback |
| `desktop_menu_seek_back` | Seek Back | Playback |
| `desktop_menu_shuffle` | Shuffle | Playback |
| `desktop_menu_repeat` | Repeat | Playback, a submenu |
| `desktop_menu_repeat_off` | Off | Playback › Repeat |
| `desktop_menu_repeat_all` | All | Playback › Repeat |
| `desktop_menu_repeat_one` | One | Playback › Repeat |
| `desktop_menu_volume_up` | Volume Up | Playback |
| `desktop_menu_volume_down` | Volume Down | Playback |
| `desktop_menu_mute` | Mute | Playback; reads "Unmute" (`desktop_menu_unmute`) while muted |
| `desktop_menu_unmute` | Unmute | Playback |
| `desktop_menu_equaliser` | Equaliser… | Playback |
| `desktop_menu_sleep_timer` | Sleep Timer… | Playback |
| `desktop_menu_view` | View | Menu title |
| `desktop_menu_now_playing` | Now Playing | View |
| `desktop_menu_up_next` | Up Next | View |
| `desktop_menu_actual_size` | Actual Size | View |
| `desktop_menu_zoom_in` | Zoom In | View |
| `desktop_menu_zoom_out` | Zoom Out | View |
| `desktop_menu_full_screen` | Enter Full Screen | View; "Exit Full Screen" (`desktop_menu_exit_full_screen`) while full screen |
| `desktop_menu_exit_full_screen` | Exit Full Screen | View |
| `desktop_menu_window` | Window | Menu title; Minimise, Zoom and Bring All to Front are the system's |
| `desktop_menu_help` | Help | Menu title |
| `desktop_menu_help_site` | Attic Help | Help |
| `desktop_menu_privacy` | Privacy Policy | Help |
| `desktop_menu_report` | Report an Issue | Help |

Items the table does not list reuse Android strings: Play (`play`), Pause (`pause`), Next (`next`),
Previous (`previous`), Add to favourites (`favourite_add`), Remove from favourites
(`favourite_remove`), Home (`tab_home`), Search (`tab_search`), Library (`tab_library`), Lyrics
(`lyrics`), Recap (`recap`), Open-source licences (`settings_licences`), set in title case for the
menu bar.

#### Components

| Id | English | Where |
|---|---|---|
| `desktop_scroll_back` | Scroll back | Tooltip of the previous button on a shelf, the instant mixes and the carousel |
| `desktop_scroll_forward` | Scroll forward | Tooltip of the next button on the same |
| `desktop_text_cut` | Cut | The text menu of the search field and dialog text fields |
| `desktop_text_copy` | Copy | The same |
| `desktop_text_paste` | Paste | The same |
| `desktop_text_select_all` | Select all | The same |

#### First run, Home and Search

Strings this section adds. Strings it borrows from other sections are listed after the table.

| Id | English | Where |
|---|---|---|
| `desktop_onboarding_welcome_body` | Attic plays the music files on this computer. There's no account, and everything works offline. | First run, step 1, for `onboarding_welcome_body` |
| `desktop_onboarding_folders_body` | Choose the folders that hold your music. Attic plays the files where they are and never moves, copies or uploads them. | First run, step 2 |
| `desktop_onboarding_folders_drop` | Or drop folders anywhere on this window. | First run, step 2 |
| `desktop_folders_choose` | Choose folders | First run, step 2, bottom button |
| `desktop_folders_add_another` | Add another folder | First run, step 2 |
| `desktop_onboarding_radio_note` | Radio analyses your songs while Attic is open and this computer is plugged in. It all happens on this computer. | First run, step 4, for `onboarding_radio_note` |
| `desktop_scan_folders_value` | %1$s of %2$s | Scan block, scan pop-over |
| `desktop_scan_stat_folders` | Folders | Scan block, scan pop-over |
| `desktop_scan_stat_files` | Files found | Scan block, scan pop-over |
| `desktop_scan_stat_songs` | Songs added | Scan block, scan pop-over |
| `desktop_scan_tooltip` | Scanning your music folders | Scan indicator |
| `desktop_scan_tooltip_count` | %1$s added | Scan indicator, second line; %1$s from `song_count` |
| `desktop_scan_done_added` | Added %1$s | Snackbar; %1$s from `song_count` |
| `desktop_scan_done_removed` | Removed %1$s | Snackbar; %1$s from `song_count` |
| `desktop_scan_done_both` | Added %1$s and removed %2$s | Snackbar; both from `song_count` |
| `desktop_scan_done_none` | No new songs found | Snackbar |
| `desktop_empty_no_folders_title` | No music folders yet | Empty state, for `home_empty_title` |
| `desktop_empty_no_folders_body` | Add the folders that hold your music, or drop them on this window. | Empty state, for `home_empty_body` |
| `desktop_empty_no_songs_title` | No songs in your music folders | Empty state |
| `desktop_empty_no_songs_body` | Copy music files into one of your music folders, then rescan the library. | Empty state |
| `desktop_empty_folder_missing_title` | Can't find %1$s | Empty state and Home's card |
| `desktop_empty_folders_missing_title` (plural) | %1$s music folder can't be found / %1$s music folders can't be found | The same, for two or more |
| `desktop_empty_folder_missing_body` | It may be on a drive that isn't connected. Its songs come back when the folder does. | The same |
| `desktop_empty_folder_denied_title` | Attic can't read %1$s | Empty state and Home's card |
| `desktop_empty_folder_denied_body_macos` | Allow Attic to use this folder in System Settings, under Privacy & Security, Files and Folders. Then try again. | The same, macOS |
| `desktop_empty_folder_denied_body` | Check that your account is allowed to read this folder, then try again. | The same, Windows and Linux |
| `desktop_open_privacy_settings` | Open Privacy settings | The same, macOS |
| `desktop_try_again` | Try again | Empty states and Home's card |
| `desktop_empty_library_settings` | Library settings | The same; opens Settings at Library |
| `desktop_mood_gone_body` | Not enough of your songs fit this mood today. Mixes are made again each day and as more songs are analysed. | Mood page, no mix |

Borrowed, defined in the Settings part: `desktop_settings_theme_system` ("Match system"),
`desktop_settings_folders_add` ("Add music folder…"), `desktop_settings_folders_rescan` ("Rescan
library"), `desktop_folder_picker_title`, `desktop_folder_remove_cd`, `desktop_folder_added`,
`desktop_folder_already_added`, `desktop_folder_missing`, `desktop_folder_missing_body`. Borrowed
from the collections part: `desktop_collection_gone_body`. Borrowed from the kit:
`desktop_scroll_back`, `desktop_scroll_forward`.

Android strings this section leaves unused on desktop: `home_empty_title`, `home_empty_body`, and the
first-run and `permission_*` strings listed under [First run](#android-strings-reused).

#### Library and collections

| Id | English | Where |
|---|---|---|
| `desktop_folder_subtitle` | Playlist from a folder on this computer | Folder playlist header, for `folder_subtitle` |
| `desktop_collection_gone_body` | It may have been removed from this computer. | A missing collection, for `collection_gone_body` |
| `desktop_favourites_empty_body` | Click the heart on a song to save it. | Favourites, empty, for `favourites_empty_body` |
| `desktop_playlist_empty_body` | Click the plus above to add songs from your library. | Playlist, empty, for `playlist_empty_body` |
| `desktop_menu_remove_from_queue` | Remove from queue | Song menu, on an Up next row |
| `desktop_share_reveal` | Show in folder | Share dialog |
| `desktop_share_copy_file` | Copy file | Share dialog |
| `desktop_share_save_copy` | Save a copy… | Share dialog |
| `desktop_share_copy_image` | Copy image | Share dialog for a picture |
| `desktop_share_save_image` | Save as… | Share dialog for a picture |
| `desktop_message_file_copied` | File copied | Snackbar |
| `desktop_message_image_copied` | Image copied | Snackbar |

#### Playback

| Id | English | Used |
|---|---|---|
| `desktop_volume_cd` | Volume, %1$d%% | Tooltip and accessible name of the volume button (player bar, Now Playing's tools row) |
| `desktop_volume_muted_cd` | Volume, muted | The same, while muted |
| `desktop_volume_percent` | %1$d%% | The tooltip beside the volume slider |
| `desktop_mute` | Mute | The pop-over's mute button |
| `desktop_unmute` | Unmute | The same, while muted |
| `desktop_repeat_off_cd` | Repeat off, click to repeat all | Repeat toggle; Android's `now_playing_repeat_off_cd` says "tap" |
| `desktop_repeat_all_cd` | Repeat all, click to repeat one | Repeat toggle |
| `desktop_repeat_one_cd` | Repeat one, click to turn off | Repeat toggle |
| `desktop_queue_remove` | Remove from queue | The hover button on a queue row and the first item of its context menu |
| `desktop_lyrics_not_downloaded` | Download once and they stay on this computer. | The No lyrics state; replaces `lyrics_not_downloaded` |
| `desktop_mini_status_cd` | Attic mini player | The status item's tooltip and accessible name |
| `desktop_mini_show` | Show mini player | The status item's menu |
| `desktop_mini_open` | Open Attic | The mini player's button and the status item's menu |
| `desktop_mini_empty` | Nothing playing | The mini player's artist line with nothing queued |

Android strings this section does not use on desktop: `widget_description`, `widget_empty`,
`widget_play_pause`, `lyrics_not_downloaded`, `now_playing_repeat_off_cd`, `now_playing_repeat_all_cd`,
`now_playing_repeat_one_cd`, `queue_remove`, `equaliser_phone`, `equaliser_phone_section`,
`settings_equaliser_body`, `settings_equaliser_failed`.

#### Settings, Recap and the rest

| Id | English | Used |
|---|---|---|
| `desktop_settings_theme_system` | Match system | Settings › Appearance, first theme segment |
| `desktop_settings_folders_empty` | No music folders yet. Add one to build your library. | Settings › Library, no folders |
| `desktop_settings_folders_add` | Add music folder… | Settings › Library row |
| `desktop_settings_folders_add_body` | Attic plays the audio files in the folders you add and in the folders inside them. | Under it |
| `desktop_folder_picker_title` | Add music folder | The folder picker's title |
| `desktop_settings_folders_rescan` | Rescan library | Settings › Library row |
| `desktop_settings_folders_last_scanned` | Last scanned %1$s | Under it; `%1$s` is the date and time |
| `desktop_settings_folders_never_scanned` | Not scanned yet | Under it, before any scan |
| `desktop_folder_missing` | Missing | A folder's badge |
| `desktop_folder_missing_body` | Attic can't reach this folder. Its songs are hidden until it is back. | A missing folder's status line |
| `desktop_folder_remove_cd` | Remove %1$s | Tooltip of a folder's remove button |
| `desktop_folder_remove_title` | Remove %1$s from your library? | Remove dialog title |
| `desktop_folder_remove_body` | This takes %1$s out of your library. The files stay on this computer, and their favourites, playlists and history come back if you add the folder again. | Remove dialog body; `%1$s` is `song_count` |
| `desktop_folder_remove_confirm` | Remove folder | Remove dialog button; folder menu item |
| `desktop_show_in_file_manager` | Show in file manager | Folder menu item |
| `desktop_folder_added` | Added %1$s | Snackbar, one folder |
| `desktop_folders_added` (plural) | Added %1$s folder / Added %1$s folders | Snackbar, several |
| `desktop_folder_already_added` | %1$s is already in your library | Snackbar |
| `desktop_settings_lyrics_saved` | %1$s of %2$s songs have lyrics saved on this computer. Saved lyrics work offline. | Settings › Lyrics |
| `desktop_interests_intro` | The Moods shelf on Home follows what you pick here. It all stays on this computer. | Moods and interests |
| `desktop_settings_radio_privacy` | Radio finds similar songs by listening to your files. This happens on this computer, and nothing is uploaded. | Analysis row and pop-over |
| `desktop_settings_analysis_paused` | %1$s of %2$s songs analysed. Analysis is paused. | Analysis row |
| `desktop_settings_analysis_waiting` | %1$s of %2$s songs analysed. The rest continue when this computer is plugged in. | Analysis row |
| `desktop_settings_analyse_now` | Analyse now on battery | Analysis row and pop-over button |
| `desktop_analysis_count` | %1$s of %2$s songs | Analysis pop-over |
| `desktop_analysis_paused_title` | Song analysis paused | Pop-over title, tooltip |
| `desktop_analysis_waiting` | Continues when this computer is plugged in. | Pop-over, tooltip |
| `desktop_analysis_resume` | Resume | Analysis row and pop-over button |
| `desktop_settings_backup_save_body` | Saves favourites, playlists, listening history, saved lyrics and settings in one file. Keep it somewhere other than this computer. | Settings › Backup |
| `desktop_settings_backup_restore_body` | Adds a backup to what is on this computer. Nothing here is deleted. | Settings › Backup |
| `desktop_settings_backup_note` | Song analysis isn't in the file, so another computer or phone analyses the songs again. | Settings › Backup |
| `desktop_backup_file_type` | Attic backup | File dialogs' type name |
| `desktop_restore_confirm_body` | Made %1$s, with %2$s, %3$s, %4$s and %5$s. They are added to what is on this computer, and nothing here is deleted. Theme, autoplay and the equaliser change to the backup's. | Restore question |
| `desktop_restore_done_nothing` | Everything in this backup was already on this computer. | Restore result |
| `desktop_restore_done_matched` (plural) | %1$s of %2$s song in the backup is on this computer. / %1$s of %2$s songs in the backup are on this computer. | Restore result |
| `desktop_restore_done_missing` | The rest keep their place in your favourites, playlists and history, and show up when their files are added to this computer. | Restore result |
| `desktop_settings_about_body` | Attic plays your own music files, from any folder. It has no account and no streaming. %1$s on this computer. | Settings › About |
| `desktop_about_title` | About Attic | App menu item, About window title |
| `desktop_about_version` | Version %1$s | About window |
| `desktop_about_description` | Attic plays your own music files, from any folder. It has no account and no streaming. | About window |
| `desktop_about_licence` | Free software under the GNU General Public License v3.0. | About window |
| `desktop_about_website` | Website | About window link |
| `desktop_about_source` | Source code | About window link |
| `desktop_about_privacy` | Privacy policy | About window link |
| `desktop_recap_top_songs_context` | Your top songs | The queue's context when Recap's top songs play |
| `desktop_story_save` | Save image… | Recap story button |
| `desktop_story_copy` | Copy image | Recap story button |
| `desktop_story_save_title` | Save image | Save dialog title |
| `desktop_png_file_type` | PNG image | Save dialog type name |
| `desktop_message_saved_image` | Image saved | Snackbar |
| `desktop_message_copied_image` | Image copied | Snackbar |
| `desktop_message_copy_failed` | Couldn't copy the image | Snackbar |
| `desktop_drop_folders_title` | Drop to add to your library | Drop overlay |
| `desktop_drop_folder_body` | Attic will scan %1$s and the folders inside it. | Drop overlay, one folder |
| `desktop_drop_folders_body` (plural) | Attic will scan %1$s folder and the folders inside it. / Attic will scan %1$s folders and the folders inside them. | Drop overlay, several |
| `desktop_drop_audio_title` | Drop to play | Drop overlay |
| `desktop_drop_audio_body` (plural) | %1$s audio file / %1$s audio files | Drop overlay, several files |
| `desktop_drop_mixed_title` | Drop to add and play | Drop overlay |
| `desktop_drop_mixed_body` | Folders join your library. Audio files play now. | Drop overlay |
| `desktop_drop_unsupported_title` | Attic can't play this | Drop overlay |
| `desktop_drop_unsupported_body` | Drop a folder of music, or audio files. | Drop overlay |

Android strings these sections leave unused on desktop: `settings_theme_system`, `settings_style`,
`settings_style_expressive`, `settings_style_comfort`, `settings_lyrics_saved`, `settings_radio_privacy`,
`settings_analysis_partial`, `settings_analyse_now`, `settings_backup_save_body`,
`settings_backup_restore_body`, `settings_backup_note`, `restore_confirm_body`, `restore_done_nothing`,
`restore_done_matched`, `restore_done_missing`, `settings_about_body`, `interests_intro`, `story_save`,
`story_share`, `message_saved_image`, `analysis_channel_description`, `analysis_notification_stop`.

## Accessibility

- Every kit component reports itself to the system's accessibility API through egui's AccessKit
  support: a role, a name and, for toggles and sliders, a value (`response.widget_info`). The name of
  an icon-only button is its Android content description (the `_cd` strings), the same text as its
  tooltip without the shortcut. `heart_button` and `play_button` name themselves ("Add to
  favourites", "Pause"), as on Android.
- Everything a mouse can do, the keyboard can do: every control is in the Tab order, lists and grids
  take the arrow keys, a row's menu opens with the menu key or ⇧F10, reorder has ⌥↑ and ⌥↓, the
  equaliser's bands and the seek bar take the arrow keys.
- Keyboard focus is always visible: the 2 pt `secondary` ring, which has at least 3:1 against every
  surface of the app scheme and of every cover scheme.
- Text pairs keep Android's contrast: the app scheme's pairs and every pair in
  `ArtScheme.textPairs` are 4.5:1 or more; port `ArtSchemeTest` with the scheme.
- The interface zooms from 80% to 200% (⌘+, ⌘−, ⌘0; egui's `zoom_factor`). Layout reads points, so a
  zoomed window behaves as a smaller one and takes the same breakpoints.
- Hit areas: a control drawn at 40 or more keeps its drawn size as its hit area; one drawn smaller
  (a chip at 32, a 36 play control) is hit within 4 of its edge where no neighbour is in the way.
- With "reduce motion" on in the OS, spatial springs jump to their end value, the waves stay flat,
  the loading indicator turns without morphing and Recap's figures do not count up.
- With "increase contrast" on in the OS, `outlineVariant` borders and dividers draw in `outline`.
- Nothing is told by colour alone: the current row has the wave and a heavier title, a toggle that
  is on changes shape, a missing folder has a symbol and a word.

## Differences from Android

What desktop does differently from Android 1.3.0 on a tablet, and why. The shell's differences come
first; each area's follow, as its part of this page lists them.

### The app and its shell

| What | Android | Desktop | Why |
|---|---|---|---|
| App scheme | From the wallpaper | Fixed, seed `#2A4174` | No wallpaper colour; the same scheme as the store screenshots and the iOS app |
| First theme | Dark | System | A desktop app follows the system until told otherwise |
| Style | Expressive or Comfort | Expressive | Comfort is not ported; the style picker is gone from first run and Settings |
| Cover seed | The Palette library's vibrant, muted or dominant swatch | A hue histogram of the cover at 32 × 32 | No Palette library; only the hue reaches the scheme |
| Fonts | One variable font | Static instances, one per axis combination | egui cannot set font axes |
| Window classes | Compact, medium, expanded | Expanded only | The window is never under 960 wide |
| Top inset | A 24 dp status bar | The 28 pt title strip (macOS); none on Windows and Linux | The window's own chrome |
| Bottom inset | A 20 dp gesture area | None | No gesture navigation |
| Player bar | Heart, queue, lyrics | Heart, queue, lyrics, volume | A desktop player has its own volume |
| Touch feedback | Ripple | State layers: hover, focus, pressed, dragged | Mouse and keyboard |
| Haptics | On drag, swipe and toggle | None | No haptic hardware |
| Swipes | Swipe to queue, to remove, to skip, to close | Menu items, hover buttons, keys | No touch |
| Bottom sheets | Sheets | Menus and dialogs | A sheet from the bottom edge is a touch pattern |
| Menu items | 48 tall | 40 tall, with shortcuts | Pointer precision; a 12-item menu fits the minimum window |
| Dialog shadow | Tonal, no shadow in the reference renders | Elevation level 3 | A dialog floats over a larger window; the scrim alone reads flat |
| Library source | The system's media index, with a permission | Music folders the user adds | No media index |
| Media notification, lock screen | Android's | The system's Now Playing and media keys | Platform |
| Home-screen widget | Three sizes | The menu-bar mini player | Platform |
| Analysis notification | A notification with Stop | The indicator at the rail's foot, with Pause | No notification needed inside one window |
| Menu bar, shortcuts, tooltips, drag and drop of files | None | As this page says | Platform |
| Zoom | The system's font scale | ⌘+ and ⌘− | Platform |

### Components

| What | Android | Desktop | Why |
|---|---|---|---|
| Press feedback | A ripple | State layers at 8, 10 and 10%; a focus ring | A ripple reads as touch |
| Long press | Opens a menu | Right click, the context-menu key, ⇧F10 | No long press with a mouse |
| 48 dp touch targets | Layout box and hit area | The layout box is kept so positions match; the visual and its layers are unchanged | Parity of layout |
| Tile, Favourites pill, carousel item, Recap card, Spotlight head, browse tile | No indication at all | Hover, focus and pressed layers | Every clickable thing needs them with a pointer |
| Bottom sheets | `ExpressiveSheet`, with a handle | A `menu` or a `dialog`; no handle | See What Android's sheets become |
| Group cells in a sheet | `surfaceContainerHigh` on `surfaceContainerLow` | `surfaceContainerHighest` on the dialog's `surfaceContainerHigh` | The same colour as the dialog would not show |
| Menu items | 48 tall, square ripple | 40 tall, a 4-corner layer, a trailing shortcut label | Desktop density; shortcuts exist |
| Dialog | No shadow, Material's scrim | `Elevation::Level3`, `scrim` at 32% | A dialog floats over a larger window |
| Snackbar width | The screen less 16 at each side | Hugs its text, 288 to 560 | A full-width bar is too wide in a window |
| Navigation bar | `ExpressiveNavigationBar` on phones | Not built; the rail always | The window is never compact |
| Swipe to queue, swipe to remove | Gestures on a row | "Add to queue" in the menu; a hover remove button, Delete, "Remove" in the menu | No swipes with a mouse |
| The playing song's row, the selected Library row | Title `onSurface`, wave `primary` | Title, subtitle and wave `onSecondaryContainer` | The title is 3.7:1 (light) and 3.1:1 (dark) on the fixed scheme's `secondaryContainer`, the wave 2.1:1 and 2.0:1; the iOS port made the same change |
| An instant mix pill that is playing | Title `onSurface` | Title `onSecondaryContainer` | The same contrast |
| The switch's tick | `onPrimaryContainer` | `primary` | On the fixed scheme the tick cannot be seen on the thumb |
| Disabled filled or tonal icon buttons and toggles | Container kept, glyph at 38% | Container `onSurface` 12%, glyph `onSurface` 38% | One disabled rule, Material's, for every container |
| Top bar scroll range | 120 physical pixels | 48 pt | 120 px is 48 dp on the tablet; pixels mean nothing across displays |
| Top bar container | Runs under the status bar | Runs under the title strip, over the content area's width | The strip stands in for the status bar |
| Home's mark in the root bar | On phones | Not drawn | The rail carries the mark, as on the tablet |
| Carousel and shelves | Touch scroll with fling | Wheel, shift + wheel, drag, hover buttons; edge fades on shelves; item tooltips | Pointer input; a hard cut beside the rail looks broken |
| Split button | The menu half sits in a 48 box, so the halves are 5 apart | 2 apart, as the kit sheet draws it | The box is a touch-target side effect |
| Material's own motion | Tweens inside Switch, RadioButton, the text field's label, the extended FAB, the menu | The kit's springs | One motion system |
| Corner morphs | Fractions of a dp | Whole points per frame | `CornerRadius` is `u8` |
| Cover fade | Coil cross-fades a loaded picture unless it was in memory | The kit fades a texture the first time it is painted | The same result without an image loader |
| Text fields | No context menu of the app's own | Cut, Copy, Paste, Select all on a right click | Expected on a desktop |
| Search field | No focus indication beyond the caret | The focus ring whenever focused; Esc clears, then leaves | Keyboard use |
| FAB elevation | Rises on hover | Level 3 at every state | Hover is the state layer |
| Dragging a row | A haptic on pick up and drop | None | No haptics |

### First run, Home and Search

| What | Android (tablet) | Desktop | Why |
|---|---|---|---|
| First run's steps | Welcome, Look (style and theme), Access (audio, notifications), Library | Welcome, Add your music, Theme, Library | No permission to ask for; one style; the library is the folders the person adds |
| First run's column | 560 wide, the button at the window's bottom edge | 560 wide and at most 720 tall, centred | In a 1000-tall window the button would sit 400 under the text |
| First run's button on the access step | "Allow access", then "Continue" | "Choose folders", then "Continue" | The same idea: the one button does the required thing |
| First run, scanning | The loading indicator and a title | The same, with folders, files found, songs added and a progress line | Reading tags from files can take minutes |
| First run, no songs found | A title, a body and a hint about copying from a computer, with no picture (the clover is asked for without a glyph, so `EmptyState` draws none) | The "folders with no music" state with its clover and buttons | The hint is about a phone; the missing picture is a slip |
| Loading | Replaces the whole app until the first scan ends | Only the saved library's load does that; a first scan shows the shell with the scan block | A long scan should not lock the person out of Settings |
| Rescans | Silent | An indicator at the rail's foot, and a snackbar when a scan the person started ends | A rescan is slow enough to wonder about |
| Empty library | One state, no button | A state for each cause (no folders, no music, a missing folder, an unreadable folder), each with a way out | Music folders replace the media index and the permission |
| Permission screen | A full screen before the app | The unreadable-folder state, and Home's card when there is other music | Nothing is asked before a folder is chosen |
| Empty library's text width | Fills the width | At most 480, and two new pictures (`Gone`, `Refused`) | One line of body across a desktop window is too long; the new causes need their own pictures |
| Search with an empty library | "Browse" over nothing | The empty state | A lone header reads as broken |
| Recap beside Instant mixes | Whenever the window is expanded, down to a 960 window, where the pills are 144 wide and cut titles to a word | Only when the content area is 1000 or wider; stacked under that | The tablet spec's own test: "Platform Ettu" must not be cut |
| Instant mix pill's title | Cut at the last whole word that fits, no ellipsis | An ellipsis, and a tooltip with the full title | The cut word reads as the title |
| Mood picks card | Fills the page's width | At most 720 | The readable-width rule |
| Song tiles on Home's shelves | No menu | Right click opens the song menu | A song's menu opens wherever a song is shown |
| Swipe to queue on Start listening and search rows | A swipe | "Add to queue" in the song menu | No swipe |
| Search's docked state | With focus or text the title bar goes, the field moves to the top and gains a back arrow; with focus and no text the page is blank | The title bar and the field stay put; Browse shows until there is text | There is no on-screen keyboard to make room for, and ⌘F must not blank the page |
| Leaving search results | The field's back arrow, or system back | Esc, or the clear button | No docked state |
| Enter in the search field | Hides the keyboard | Moves focus to the first result | No on-screen keyboard |
| One search result | A cell as wide as the page | The first column's width | The readable-width rule |
| Genre and mood pages before their data is built | Nothing drawn, not even back | The bar with back, then the loading indicator | A blank page with no way back |
| Mood radio's label in the two-pane header | "Start radio from Chill" (the wide header ignores `radioLabel`) | "Mood radio" | The phone's label is the intended one |
| A mood with no mix | "It may have been removed from this phone." | A sentence about the mood | The shared body is about files |
| Texts that say "this phone" | `onboarding_welcome_body`, `onboarding_radio_note`, `home_empty_title`, `home_empty_body`, `onboarding_empty_hint` | The `desktop_` strings in New strings | No phone, no touch |

### Library and collections

| What | Android (tablet) | Desktop | Why |
|---|---|---|---|
| Collection bar when scrolled | Phone and header-row layouts show the name and a play button in the bar | Never shown | Desktop only reaches the two-pane layout and the detail pane, which have no such bar |
| Scroll distance for the root bar and the button | 120 px | 48 pt | A pixel count means nothing across displays; 48 is its value on the tablet |
| Open tile in the Library's grid | Not marked in Expressive | A `secondaryContainer` bed | Keyboard and mouse users need to see which item the detail shows |
| Library selection per filter | The code resets to the first item on a filter change, though its comment says it remembers | Remembers the open item per filter for the run of the app | The comment's intent; switching filters to compare is common with a mouse |
| New playlist from the Library | Pushes the new playlist as its own screen, even in list and detail | Selects it in the list when list and detail show | The list is on screen; a pushed screen would hide it |
| Deleting a playlist beside the list | Calls back, which leaves the Library for Home | Stays in the Library; the first item opens | There is nothing to go back to in the detail pane |
| Rename field | Opens with the caret at the start | Opens with the name selected | Typing replaces the name, as desktop forms do |
| Enter in the name field | Does nothing | Confirms | Enter confirms a dialog |
| Delete dialog's first focus | None | Cancel | Enter must not delete |
| Play and Pause width test | Measures the label showing | Measures the wider of the two | The buttons would jump under the pointer when playback starts |
| Reorder mode's width | Insets from the window's content width, which leaves 352 for the rows in the detail pane | Insets from its own pane | The rows should use the pane they are in |
| Reorder by keyboard, remove with Delete | None | ⌥↑, ⌥↓, Delete | No touch |
| Song menu | A sheet with the song's header, three quick-action blocks, grouped rows with covers | A menu of one-line items with dividers; album and artist as glyphs with the name at the end | A menu at the pointer is beside its row |
| Order of the play actions | Start radio, Play next, Add to queue | Play next, Add to queue, Start radio | The first item lies under the pointer; it should not be the one that replaces the queue |
| Remove from queue | A swipe on the row | A menu item, and Delete | No swipe |
| Add to queue from a row | A swipe, or the menu | The menu | No swipe |
| A menu with nothing in it | An outside file's sheet shows only its header | Not opened | An empty menu is a dead click |
| Playlist picker, language, add songs, share | Bottom sheets, closed by a swipe | Dialogs with a Cancel or Close button | See What Android's sheets become |
| New playlist from the picker | A dialog over the sheet | Replaces the picker; Cancel returns to it | One dialog at a time |
| Add songs' search field | Not focused on opening | Focused | A keyboard is there |
| Share | The system share sheet with the audio file | Show in folder, Copy file, Save a copy… | No share sheet on desktop |
| Texts that say "this phone" or "Tap" | `folder_subtitle`, `collection_gone_body`, `favourites_empty_body`, `playlist_empty_body` | The `desktop_` strings in New strings | No phone, no touch |
| Messages for the phone's equaliser panel and for a car's voice request | Shown | Not present | Neither exists on desktop |

### Playback

- **Volume.** Android leaves volume to the phone. Desktop has a volume button with a pop-over slider
  in the player bar and in Now Playing's tools row, because the app's level is separate from the
  system's.
- **The player bar's artist line scrolls.** Android's bar truncates it; only the phone mini player
  scrolls. Desktop's bar takes the mini player's marquee.
- **Position lines seek.** `wavy_linear_progress` in the player bar and in the lyrics bar takes a
  click and a drag, because a mouse user expects a position line to. On Android it only shows.
- **No swipes.** The cover's next slice is a button; a queue row is removed with a hover button,
  Delete or the context menu; Now Playing is closed with Esc or its button, not by pulling down.
- **Seek bar.** A press starts a scrub with no drag threshold, a tooltip shows the time under the
  pointer, and the arrow keys seek 5 s.
- **Now Playing's menu is a menu.** 40-tall items with the state as trailing text, where Android has
  a sheet with a song header, a three-button group and two-line rows.
- **Queue button in Now Playing.** In two halves it switches the end half to Up next; Android opens
  the queue overlay over Now Playing.
- **Full-window lyrics button** is labelled "Open lyrics full screen"; Android's Expressive uses
  "Open lyrics" for it.
- **Lyrics follow with a pause.** Scrolling by hand stops the list following for 3 s; Android scrolls
  back at the next line change.
- **Plain lyrics can be selected.**
- **The lyrics pane's play control keeps its 128 width when paused**, because 152 does not fit the
  296 card; Android squeezes the next button.
- **Equaliser and sleep timer are dialogs**, 720 and 400 wide, with a close button or "Cancel"; the
  equaliser's cells are `surfaceContainerHighest` on `surfaceContainerHigh` where the sheet's are
  `surfaceContainerHigh` on `surfaceContainerLow`.
- **Band graph input.** Hover shows a band's value, the wheel changes it by 1 dB, a double click
  resets it, and the arrow keys work on a focused band; Android has drag and double tap.
- **No phone equaliser row** on the Equaliser page.
- **"This computer"** in the No lyrics sentence.
- **Repeat tooltips say "click".**
- **The mini player** has one size where the widget has three, and adds the heart, the progress line
  with times and "Open Attic"; it drops the mark, which is the status item itself.
- **System controls.** No notification. Shuffle, repeat and favourite are published only where the
  platform has a field for them.
- **No audio focus.** Attic does not pause for another app's sound; it does pause when its output
  device is removed.
- **Title strip.** 28 where the tablet has a 24 status bar; there is no gesture inset, so Now Playing
  has that much more height for its cover.

### Settings, Recap and the rest

| What | Android | Desktop | Why |
|---|---|---|---|
| Style picker | A Style cell under the themes | Removed | One style |
| Theme, first choice | "Match phone" | "Match system" | No phone |
| Library in Settings | None; the system grants audio access | A Library section: music folders, add, remove, rescan, last scanned | Desktop has no media index or storage permission |
| Phone equaliser row | On the Equaliser page | Dropped | A computer has no system equaliser panel to open |
| Moods and interests | A full-screen window over the shell | A detail page in the content area, Save in a footer above the player bar | The content area has room; nothing covers Save |
| Moods and interests, analysis | Not shown there | A "Song analysis" group with the analysis row | Genres and mood mixes wait on analysis |
| Analysis, when it runs | Only while charging, unless started from Settings | On mains power or with no battery; on battery only when started by hand | The same rule for a laptop |
| Analysis, progress | A notification with Stop | An indicator at the rail's foot with a pop-over; Pause and Resume there and in the row | No notification on desktop |
| Backup, file choice | The Storage Access Framework's picker | The system's save and open dialogs | Platform |
| Backup wording | "this phone"; "Theme, style, autoplay" | "this computer"; no "style" | No phone, one style |
| Backup note | Mentions the phone's own backup | One sentence about analysis | No system backup |
| System backup | A gzipped copy the phone's backup carries | None | Platform |
| Licences list | Includes Onest and "Jetpack, Kotlin and other libraries" | No Onest; "egui, eframe and other Rust crates" | What the binary holds |
| Licence text | Not selectable | Selectable | A mouse and a clipboard |
| About | A section in Settings | The same section, its first row opening an About window (also in the macOS app menu) with the version and links | Desktop habit; Windows and Linux have no app menu |
| Recap story, next and previous | Tap: left third back, the rest forward | Click: left half back, right half and the sliver forward; ← and → | Pointer and keyboard |
| Recap story, hold | Press and hold; the release then counts as a tap | Space, or a press of 300 ms or more; the release does not move | A click and a hold must differ with a mouse |
| Recap story, buttons | "Save" (to Pictures/Attic) and "Share" (share sheet) | "Save image…" (save dialog) and "Copy image" (clipboard), equal widths, sized to the frame | No share sheet; the frame is narrower than a phone |
| Recap story, message room | 72, message 14 up | 80, message 24 up | The snackbar's position over an overlay |
| Saved image | The frame on screen when Save was pressed | The card at rest with its final figures | A dialog sits between the press and the save |
| Opening a file | "Open with" from another app; then Now Playing opens | Drop on the window; several files allowed; Now Playing does not open | The player bar already shows the song |
| Haptics | A tick on a style change, on Recap's play button | None | No haptics |

## Open questions

Decisions the code and this page do not settle.

### Components

- **Right to left.** Android's start and end follow the layout direction. This page writes start as
  left throughout; nothing on desktop mirrors yet.

### First run, Home and Search

- **Rescanning by hand.** `desktop_empty_no_songs_body` tells the person to rescan. If the library
  source part has the scanner watch the music folders and pick new files up by itself, the body can
  end at "…and they will show up here." and that state's Rescan button can go.
- **Songs under a missing folder.** This section and Settings › Library both say they are hidden until
  the folder is back. If the library source part keeps them listed instead (greyed, unplayable), the
  "A folder missing" state can never be the whole of Home, and only the card remains.

### Playback

- **A muted glyph.** The symbol subset has `volume_up` and no `volume_off`. This section draws a slash
  over `volume_up` with the painter. Adding `volume_off` (U+E04F) to the font both apps share would be
  cleaner; say which.

### Settings, Recap and the rest

- **A folder that contains one already added.** Adding `~/Music` when `~/Music/Tamil` is in the list
  should end with one entry, but whether the child can be absorbed without changing its songs' library
  keys depends on how desktop forms a key from a path, which the library source section decides. Until
  then Settings refuses only a folder that is already listed or lies inside a listed one.
- **The story at the minimum window.** At 960 × 640 the card is 187 wide (scale 0.52), so a card's
  16 pt text is about 8 pt on screen. The tablet rule gives that size. If it is too small, the frame
  could take the window's full height with the card allowed past 411 : 914; that would be a rule of
  desktop's own.
