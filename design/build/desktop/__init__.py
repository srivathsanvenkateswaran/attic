"""Attic Desktop: the design file for the desktop app (desktop/, Rust and egui), Expressive only.

    cd design/build
    python3 -m figbuild.run desktop --out /tmp/attic-design/desktop.figcraft [--only screens_browse] [--export DIR]

The file is built from scratch. Its foundations and components are the Expressive file's, made by the
modules in ../expressive/ (this package imports them and changes none); the equaliser's, mood mixes',
smart transitions' and the tablet's components come from the modules that added them to the saved
Expressive file. The desktop components and every screen are drawn here. desktop/DESIGN.md is the
written spec the frames follow.
"""
from figbuild.kit import Doc

TITLE = "Attic Desktop"
VERSION = "1.0.0"
UPDATED = "2026-11-26"
SPEC = "desktop/DESIGN.md"

# Build order. Each module owns the pages its docstring names.
MODULES = ["foundations", "components_core", "components_overlays", "components_states", "components_features",
           "components_desktop", "screens_browse", "screens_library", "screens_playback", "screens_settings",
           "flows", "cover"]
# Built before any module passed to --only, since screens are made of these.
FOUNDATION_MODULES = ["foundations", "components_core", "components_overlays", "components_states",
                      "components_features", "components_desktop"]

PAGES = [
    "Cover", "Changelog",
    "-Foundations", "Colour", "Type", "Spacing, radii and shapes", "Elevation and motion", "Icons",
    "-Components", "Components / Actions", "Components / Lists and cards", "Components / Navigation",
    "Components / Playback", "Components / Overlays", "Components / States", "Components / Recap",
    "Components / System", "Components / Desktop",
    "-Screens", "Screens", "Flow overview",
]
MODE_COLLECTIONS = ("Wallpaper", "Cover", "System", "Art", "Comfort preview", "Phone")


def setup(d: Doc, ctx: dict):
    """Canvas chrome and every page, in order, so modules fill pages rather than create them."""
    d.canvas_basics()
    for name in PAGES:
        if name.startswith("-"):
            d.divider(name)
        else:
            d.page(name)
    d.page("Cover")
    d.mode_collections = MODE_COLLECTIONS
