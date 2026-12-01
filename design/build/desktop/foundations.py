"""Foundations of Attic Desktop: the Expressive file's, built by expressive/foundations.py, plus what desktop adds.

Pages: Colour, Type, Spacing, radii and shapes, Elevation and motion, Icons.

Desktop has no wallpaper colour, so its app scheme is fixed: the `Wallpaper` collection's example scheme
(seed #2A4174, the scheme of the store screenshots and the iOS app). The one value changed here is the
tertiary container in Dark, which takes the fixed tertiary roles the app uses so Favourites stays light
on mauve (ExpressiveTheme.kt); desktop/DESIGN.md lists the same hex values.

Added variables
---------------
Collection ``Color`` (every mode), colour calculations on roles, as the state layers of desktop/DESIGN.md:
  state/hover     on-surface at 8 %
  state/focus     on-surface at 10 %
  state/pressed   on-surface at 10 %
  state/dragged   on-surface at 16 %
  state/dialog-scrim   scrim at 32 %
Collection ``Dimension``:
  layout/title-strip 28, layout/rail 96, layout/player-bar 80, layout/page-margin 24, layout/readable 720,
  layout/list-pane 400, layout/row-column-min 360, layout/tile-min 160, layout/browse-tile-min 180,
  size/menu-item 40, size/window-min-width 960, size/window-min-height 640,
  size/window-width 1280, size/window-height 800
"""
from figbuild.kit import Doc
from expressive import foundations as xf
from expressive.foundations import DocPage

APP_SCHEME_FIXES = {"tertiaryContainer": ("#8A6A89", "#8A6A89"), "onTertiaryContainer": ("#FFFFFF", "#FFFFFF")}
STATES = [("state/hover", "onSurface", 0.08, "Hovered: the content colour at 8 %"),
          ("state/focus", "onSurface", 0.10, "Keyboard focus: the content colour at 10 %, with the 2 pt secondary ring"),
          ("state/pressed", "onSurface", 0.10, "Pressed: the content colour at 10 %"),
          ("state/dragged", "onSurface", 0.16, "Dragged: the content colour at 16 %, with Elevation level 3"),
          ("state/dialog-scrim", "scrim", 0.32, "Behind a dialog: scrim at 32 %")]
DIMS = [("layout/title-strip", 28, "space::TITLE_STRIP: the macOS title strip", "WIDTH_HEIGHT"),
        ("layout/rail", 96, "space::RAIL", "WIDTH_HEIGHT"),
        ("layout/player-bar", 80, "space::PLAYER_BAR", "WIDTH_HEIGHT"),
        ("layout/page-margin", 24, "space::PAGE_MARGIN", "GAP"),
        ("layout/readable", 720, "space::READABLE: the widest column of text, rows or settings", "WIDTH_HEIGHT"),
        ("layout/list-pane", 400, "space::LIST_PANE: the Library's list pane", "WIDTH_HEIGHT"),
        ("layout/row-column-min", 360, "space::ROW_MIN", "WIDTH_HEIGHT"),
        ("layout/tile-min", 160, "space::TILE_MIN", "WIDTH_HEIGHT"),
        ("layout/browse-tile-min", 180, "space::BROWSE_MIN", "WIDTH_HEIGHT"),
        ("size/menu-item", 40, "a menu item on desktop", "WIDTH_HEIGHT"),
        ("size/window-min-width", 960, "the smallest window", "WIDTH_HEIGHT"),
        ("size/window-min-height", 640, "the smallest window", "WIDTH_HEIGHT"),
        ("size/window-width", 1280, "the window as it opens", "WIDTH_HEIGHT"),
        ("size/window-height", 800, "the window as it opens", "WIDTH_HEIGHT")]


def build(d: Doc, ctx: dict):
    xf.WALLPAPER = {**xf.WALLPAPER, **APP_SCHEME_FIXES}
    xf.build(d, ctx)
    color = ctx["vars"]["color"]
    listing = d.cmd("variable.list")
    modes = next(c for c in listing["collections"] if c["name"] == "Color")["modes"]
    mode_names = [m["name"] if isinstance(m, dict) else m for m in modes]
    for name, role, alpha, use in STATES:
        expr = {"alpha": {"variable": color[role], "opacity": alpha}}
        color[name] = d.variable("Color", name, "color", values={m: expr for m in mode_names},
                                 description=f"{use}. Desktop only (desktop/DESIGN.md, State layers).")
    for name, value, code, scope in DIMS:
        xf.DIM[name] = d.variable("Dimension", name, "number", value=value, scopes=[scope],
                                  description=f"{code}. Desktop only (desktop/DESIGN.md).")
    p = DocPage.below(d, "Colour")
    card = p.card("Desktop: a fixed app scheme and state layers",
                  "Desktop has no wallpaper colour. The Wallpaper collection above is the app's scheme on desktop as it "
                  "stands: seed #2A4174, the scheme of the store screenshots and the iOS app, with the tertiary container "
                  "the same in both themes. Cover colour works as on Android (the Cover and Art collections). A mouse and "
                  "a keyboard add states Android draws with a ripple: Color/state/hover (the content colour at 8 %), "
                  "state/focus (10 %, with a 2 pt secondary ring 2 pt outside the shape), state/pressed (10 %) and "
                  "state/dragged (16 %, with Elevation level 3). A dialog's scrim is Color/state/dialog-scrim, black at "
                  "32 %. Components / Desktop shows them on the kit's components.",
                  "Spec: desktop/DESIGN.md › Colour")
    p.done(card)
    p = DocPage.below(d, "Type")
    card = p.card("Desktop: static font instances",
                  "egui cannot set font axes, so the desktop kit loads one static instance of Google Sans Flex per "
                  "combination of weight, roundness, optical size and width the styles above use: 30 for the interface "
                  "and 16 more for Recap. desktop/DESIGN.md › Type lists them. The styles on this page are unchanged.",
                  "Spec: desktop/DESIGN.md › Type")
    p.done(card)
