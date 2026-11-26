"""Prototype links, flow starting points and the Flow overview page of Attic Desktop.

Runs after every screen module.

Prototype
---------
The screen modules record links in the shared Builder (deskkit.builder): the rail's destinations, the player bar
opening Now Playing, a row opening its detail, back and close. `wire` adds them to the Light frames and mirrors
them on the Dark copies: a destination dissolves, a detail screen slides in from the end, an overlay rises from
the bottom, as desktop/DESIGN.md › Motion says. Flow starting points are named after the flows.

Flow overview page
------------------
Cards (screen name, key, area colour stripe) on a grid grouped by area, joined by orthogonal arrows labelled with
what the person does. The drawing is expressive/flows.py's `build_overview`, given desktop's cards and arrows; a
card whose frame is not in the build is left out with its arrows.
"""
from __future__ import annotations

from figbuild.kit import Doc
from expressive import flows as xf

from . import deskkit as dk

AREAS = {   # area -> (Canvas variable, hex, description)
    "first-run": ("flow/first-run", "#7C3AED", "First run and scanning"),
    "tabs": ("flow/tabs", "#0284C7", "Destinations on the rail"),
    "settings": ("flow/settings", "#475569", "Settings"),
    "recap": ("flow/recap", "#DB2777", "Recap"),
    "collections": ("flow/collections", "#059669", "Collections"),
    "player": ("flow/player", "#EA580C", "Now Playing, queue and lyrics"),
    "sheets": ("flow/sheets", "#CA8A04", "Menus and dialogs"),
    "outside": ("flow/outside", "#A1A1AA", "Outside the window"),
}

# key, column, row, area (card colour), caption. Keys are frames of the Screens page (d.screens).
NODES: list[tuple] = []
# Boxes that group the cards on the canvas: title, area colour, (col0, row0, col1, row1)
BANDS: list[tuple] = []
# src, dst, action label, back (dashed). An arrow joins cards in neighbouring columns, or a card and the one under it.
EDGES: list[tuple] = []
# flow starting points: (frame key, flow name)
FLOWS: list[tuple] = []

INTRO = ("How a person moves through Attic on a desktop, from the first run to the deepest dialog. Each card is a frame "
         "on the Screens page (its name and key); the stripe is its area. Arrows are labelled with what the person "
         "does: solid ones go forward, dashed ones go back. The rail switches between the three destinations from any "
         "screen, and the player bar opens Now Playing from any screen; those arrows are left out. Every arrow also "
         "has a shortcut or a menu item, which desktop/DESIGN.md lists.")


def wire(d: Doc, ctx: dict) -> int:
    B = dk.builder(d, ctx)
    n = 0
    for src, layer, dst, kind in B.links:
        if src not in d.screens or (dst and dst not in d.screens):
            continue
        try:
            if kind == "tab":
                d.link(src, layer, dst, transition="dissolve", duration=200)
            elif kind == "open":
                d.link(src, layer, dst, transition="moveIn", direction="top", duration=400)
            elif kind == "push":
                d.link(src, layer, dst, transition="slideIn", direction="left", duration=400)
            else:
                d.link(src, layer, None, action="back")
            n += 1
        except Exception as e:                  # a layer a later edit of its frame removed
            print(f"    link {src} -> {dst}: {str(e)[:120]}", flush=True)
    starts = 0
    for key, name in FLOWS:
        if key in d.screens:
            d.flow_start(key, name)
            starts += 1
    print(f"    prototype: {n} links, {starts} flow starts", flush=True)
    return n


def build_overview(d: Doc, ctx: dict):
    saved = (xf.AREAS, xf.NODES, xf.BANDS, xf.EDGES)
    xf.AREAS, xf.NODES, xf.EDGES = AREAS, NODES, EDGES
    present = {n[0] for n in NODES if n[0] in d.screens}
    xf.BANDS = [b for b in BANDS if any(b[2][0] <= c <= b[2][2] and b[2][1] <= r <= b[2][3]
                                        for k, c, r, _, _ in NODES if k in present)]
    try:
        if present:
            xf.build_overview(d, ctx)
            page = d.pages["Flow overview"]
            for n in d.get(page, depth=1).get("children", []):
                if n.get("name") == "Intro":
                    d.set(n["id"], characters=INTRO)
    finally:
        xf.AREAS, xf.NODES, xf.BANDS, xf.EDGES = saved


def hygiene(d: Doc, ctx: dict):
    """Default-named layers on the pages this package draws; every count should be 0."""
    from figbuild import tabletkit as tk
    roots = {n: d.pages[n] for n in ("Screens", dk.COMPONENTS_PAGE) if n in d.pages}
    report = tk.hygiene(d, roots)
    ctx["hygiene"] = report
    for label, bad in report.items():
        print(f"    hygiene {label}: {len(bad)} default-named layers {bad[:8]}", flush=True)


def build(d: Doc, ctx: dict):
    wire(d, ctx)
    build_overview(d, ctx)
    hygiene(d, ctx)
