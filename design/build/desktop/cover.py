"""Pages Cover and Changelog of Attic Desktop.

Runs after every screen module, so it can count what the file holds.

Cover
-----
``Cover`` is a 1920 x 1080 frame drawn in the kit's own parts on the Paper Lanterns scheme (Color mode Cover): the
title strip, the Now Playing cover pager, title block, wavy seek bar and transport over a Cookie 9 shape, filter
chips for the status line and the launcher icon. Beside it, ``Read me`` says what each page holds, which fonts to
install, where colour comes from, that desktop/DESIGN.md is the written spec, and where the design docs live.

Changelog
---------
``Changelog entry`` is a main component on the Changelog page (text properties Version, Date, Author, Changes).
Each release is an instance of it, newest at the top of the ``Entries`` column.
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from expressive.foundations import cover_path, tstyle, DocPage
from expressive.cover import _inst, _prop

from . import VERSION, UPDATED, SPEC

AUTHOR = "Attic maintainers"
REPO_URL = "github.com/srivathsanvenkateswaran/attic"
FOLLOWS = "Attic 1.3.0 for Android"
DESCRIPTION = ("Attic's Expressive style on a desktop: the tablet's rail, player bar and panes in a window, with a "
               "mouse, a keyboard, menus, dialogs and a menu-bar mini player. Built with egui.")

W, H = 1920, 1080


def counts(d: Doc) -> dict:
    screens = d.screens.values()
    sets = [n for n in d.comp if not n.startswith(("Icon/", "Shape/"))]
    return {
        "screens": sum(1 for s in screens if s["page"] == "Screens"),
        "frames": sum(1 for s in screens for t in ("light", "dark") if s.get(t)),
        "components": len(sets),
        "desktop": len([n for n in sets if n.startswith("Desktop/")]),
        "icons": len([n for n in d.icon_names if not n.endswith("(filled)")]),
        "filled": len([n for n in d.icon_names if n.endswith("(filled)")]),
    }


def build_cover(d: Doc, ctx: dict):
    d.page("Cover")
    f = d.frame(None, name="Cover", x=0, y=0, w=W, h=H, fill="Color/surface-container-low", clip=True)
    d.set_mode(f, "Color", "Cover")
    for c in d.mode_collections:
        d.set_mode(f, c, "Light")
    d.set(f, cornerRadius=20)
    ctx["cover_frame"] = f
    ctx.setdefault("exports", {})["cover"] = f

    cookie = _inst(d, "Shape/Cookie 9", f, name="Cookie 9", x=1010, y=40)
    d.set(cookie, width=1000, height=1000, rotation=0)
    d.set(d.child(cookie, "Outline"), fill=V("Color/primary-container"))
    sunny = _inst(d, "Shape/Sunny 8", f, name="Sunny 8", x=1700, y=830)
    d.set(sunny, width=260, height=260)
    d.set(d.child(sunny, "Outline"), fill=V("Color/tertiary-container"))

    player = d.frame(f, name="Now playing", x=1240, y=150, w=540, layout="v", gap=28, pad=[0, 0, 0, 0],
                     cross="center", sizing=("fixed", "hug"))
    _inst(d, "Now playing/Cover pager", player, name="Cover pager", Playing="True", Art="Cover")
    tb = _inst(d, "Now playing/Title block", player, name="Title block", Lyric="False")
    _inst(d, "Seek bar", player, name="Seek bar", Playing="True")
    _inst(d, "Seek times", player, name="Seek times")
    _inst(d, "Transport", player, name="Transport", Playing="True")
    d.set(tb, sizingH="fixed", width=460)

    strip = d.instance("Desktop/Title strip", f, name="Title strip", x=24, y=20)
    d.set(strip, width=W - 48)

    left = d.frame(f, name="Title block", x=120, y=110, w=1000, layout="v", gap=36, sizing=("fixed", "hug"))
    brand = d.frame(left, name="Brand", layout="h", gap=24, cross="center", sizing=("hug", "hug"))
    _inst(d, "Launcher icon", brand, name="App icon", Layer="Colour")
    tstyle(d, "Doc/Cover app name", size=44, line=52, weight=700, round=True,
           description="The app name on the Cover: Title/Large Emphasized at 44/52.")
    tstyle(d, "Doc/Cover title", size=116, line=124, weight=700, round=True, tracking=-2,
           description="The file's title on the Cover: Display/Large Emphasized at 116/124.")
    tstyle(d, "Doc/Cover description", size=32, line=44, weight=400,
           description="The one-line description on the Cover: Title/Large at 32/44.")
    d.text(brand, "Attic", style="Doc/Cover app name", color="Color/on-surface", name="App name")
    title = d.text(left, "Attic Desktop", style="Doc/Cover title", color="Color/on-surface", name="File title")
    d.set(title, width=1000, textAutoResize="height")
    desc = d.text(left, DESCRIPTION, style="Doc/Cover description", color="Color/on-surface-variant",
                  name="Description")
    d.set(desc, width=860, textAutoResize="height")

    meta = d.frame(left, name="Status", layout="h", gap=12, wrap=True, crossGap=12, w=1000, sizing=("fixed", "hug"))
    label = _prop(d, "Filter chip", "Label")
    for text, sel in [(f"Version {VERSION}", False), ("Ready for development", True),
                      (f"Last updated {UPDATED}", False), (f"Follows {FOLLOWS}", False),
                      ("Expressive, Light and Dark", False), ("macOS, then Windows and Linux", False)]:
        chip = _inst(d, "Filter chip", meta, name=f"Chip · {text}", Selected=str(sel))
        d.cmd("instance.setProperties", ids=[chip], properties={label: text})

    shelf = d.frame(left, name="Demo covers", layout="h", gap=20, cross="center", sizing=("hug", "hug"))
    for idx, kind in [(3, "Album"), (8, "Album"), (6, "Artist"), (2, "Album"), (9, "Album"), (11, "Album")]:
        cv = _inst(d, "Cover", shelf, name=f"Cover {idx}", Kind=kind, Size="112")
        for pic in d.find(cv, name="Picture", limit=4):
            d.cmd("image.replace", ids=[pic], path=cover_path(idx))
    wave = _inst(d, "Progress/Wavy", f, name="Wavy progress", x=120, y=980, Running="True")
    d.set(wave, width=812, height=22)

    build_readme(d, ctx, x=W + 120, y=0)
    return f


def build_readme(d: Doc, ctx: dict, *, x: float, y: float):
    c = counts(d)
    card = d.frame(None, name="Read me", x=x, y=y, w=960, layout="v", gap=36, pad=64, fill="Canvas/card",
                   radius=32, sizing=("fixed", "hug"))
    d.text(card, "Read me", style="Doc/Section title", color="Canvas/label", name="Title")

    def block(heading: str, *lines: str, code: str | None = None):
        b = d.frame(card, name=f"Block · {heading}", layout="v", gap=10, sizing=("fill", "hug"))
        d.text(b, heading, style="Doc/Heading", color="Canvas/label", name="Heading")
        for n, line in enumerate(lines):
            d.text(b, line, style="Doc/Body", color="Canvas/label",
                   name=f"{heading} text" + (f" {n + 1}" if len(lines) > 1 else ""), width=832,
                   textAutoResize="height")
        if code:
            d.text(b, code, style="Doc/Code", color="Canvas/label-muted", name="Path", width=832,
                   textAutoResize="height")
        return b

    pages = [
        ("Cover, Changelog", "this page, and what changed in each version."),
        ("Colour", "the app's fixed scheme (the Wallpaper collection), the cover schemes and the state layers, in "
                   "Light and Dark."),
        ("Type", "the type scale and its emphasised partners in Google Sans Flex."),
        ("Spacing, radii and shapes", "spacing and radius tokens, the window's measures and the Expressive shapes."),
        ("Elevation and motion", "tonal elevation, the shadows, the springs and every transition."),
        ("Icons", f"the {c['icons']} Material Symbols glyphs the app ships, {c['filled']} of them also filled."),
        ("Components / …", f"{c['components']} components and sets, each with a Dark preview. The Expressive set is "
                           f"the Android file's; Components / Desktop holds the {c['desktop']} desktop adds. "
                           "Components / System keeps Android's widget and notification for reference only."),
        ("Screens", f"{c['screens']} window states in Light and Dark, at 1280 × 800, 960 × 640 and, for Home, "
                    "Library and Now Playing, 1600 × 1000."),
        ("Flow overview", "the user-flow diagram: the main screens and the action that leads to each."),
    ]
    b = d.frame(card, name="Block · Pages", layout="v", gap=10, sizing=("fill", "hug"))
    d.text(b, "Pages", style="Doc/Heading", color="Canvas/label", name="Heading")
    for page, what in pages:
        row = d.frame(b, name=f"Page · {page}", layout="h", gap=16, sizing=("fill", "hug"))
        d.text(row, page, style="Doc/Label", color="Canvas/label", name="Page", width=260, textAutoResize="height")
        d.text(row, what, style="Doc/Body", color="Canvas/label", name="What", width=556, textAutoResize="height")

    block("The written spec",
          "desktop/DESIGN.md says in words what these frames draw: every token, component, screen, state, shortcut "
          "and string, precisely enough to build from without the pictures. Each frame's Source annotations name the "
          "Android composable it ports and the heading of the spec it draws.",
          code=SPEC)
    block("Fonts",
          "Install Google Sans Flex, Onest and Material Symbols Rounded before editing. Google Sans Flex sets every "
          "text style; Material Symbols Rounded draws the icons; Onest is used only by the Android first run's "
          "picture of the other style, which desktop does not show. All three are in the repository.",
          code="app/src/main/res/font/")
    block("Colour",
          "Desktop has no wallpaper colour, so the app scheme is fixed: the Wallpaper collection, seed #2A4174. "
          "Player surfaces (the player bar, Now Playing, the queue, lyrics, collection headers) take the cover's "
          "scheme: the Cover collection holds Paper Lanterns', and Color has a mode per demo album.",
          "Bind to Color/<role>. Set Color mode Cover on a frame to draw it in the cover's scheme. Light and Dark "
          "are modes of Wallpaper and Cover.")
    block("Android is the source",
          "The app follows Attic for Android, Expressive style, on a tablet's expanded window. Where a frame and the "
          "Android code disagree on something desktop/DESIGN.md does not list as a difference, the Android code is "
          "right.")
    block("Design docs",
          "design/README.md in the repository explains how the design files are built and kept. This file is "
          "generated by design/build/desktop/.",
          code=REPO_URL)
    return card


def build_changelog(d: Doc, ctx: dict):
    c = counts(d)
    p = DocPage(d, "Changelog", "Changelog",
                "Every version of this file, newest first. The version and date on the Cover match the top entry.")
    entry = d.component(None, name="Changelog entry", x=0, y=p.y, w=1400, layout="v", gap=20, pad=48,
                        fill="Canvas/card", radius=28, sizing=("fixed", "hug"),
                        description="One release of this design file. Duplicate an instance for the next version "
                                    "and fill in Version, Date, Author and Changes.")
    head = d.frame(entry, name="Head", layout="h", gap=24, cross="baseline", sizing=("fill", "hug"))
    t_ver = d.text(head, "0.0.0", style="Doc/Section title", color="Canvas/label", name="Version")
    t_date = d.text(head, "YYYY-MM-DD", style="Doc/Heading", color="Canvas/label-muted", name="Date")
    t_auth = d.text(entry, "Author", style="Doc/Label", color="Canvas/label-muted", name="Author")
    rule = d.rect(entry, name="Rule", w=1304, h=1, fill="Canvas/divider")
    d.set(rule, sizingH="fill")
    t_chg = d.text(entry, "What changed.", style="Doc/Body", color="Canvas/label", name="Changes", width=1304,
                   textAutoResize="height")
    d.set(t_chg, sizingH="fill")
    names = {}
    for label, layer, default in [("Version", t_ver, "0.0.0"), ("Date", t_date, "YYYY-MM-DD"),
                                  ("Author", t_auth, "Author"), ("Changes", t_chg, "What changed.")]:
        pn = d.prop(entry, label, "text", layer=layer, default=default)
        d.bind_prop(layer, pn, "characters")
        names[label] = pn

    col = d.frame(None, name="Entries", x=0, y=p.y, layout="v", gap=40, sizing=("hug", "hug"))
    changes = (
        f"First version: the desktop app's design, following {FOLLOWS} in the Expressive style, with "
        "desktop/DESIGN.md as its written spec.\n"
        "• Foundations: the Expressive file's, with the app scheme fixed (seed #2A4174), the state layers "
        "(hover, focus, pressed, dragged), the dialog scrim and the window's measures as tokens.\n"
        f"• Components: {c['components']} components and sets. The Expressive set, with the equaliser's, mood "
        f"mixes', smart transitions' and the tablet's parts, and {c['desktop']} for desktop: the title strip, the "
        "player bar with volume, the state layer, the menu item and context menu, the tooltip, the scrollbar, the "
        "dialog, the volume pop-over, the menu-bar mini player, the analysis indicator, the drop target and the "
        "macOS menu bar.\n"
        f"• Screens: {c['screens']} window states in Light and Dark ({c['frames']} frames) at 1280 × 800 and "
        "960 × 640, and Home, Library and Now Playing at 1600 × 1000: first run with music folders, scanning and "
        "empty states, Home, Search, genre and mood pages, Library, album, artist, playlist, folder playlist, "
        "Favourites, the song menu and its dialogs, Now Playing with its queue and lyrics, the queue, lyrics, the "
        "equaliser, the sleep timer, Settings and its pages, backup and restore, licences, the About window, Recap "
        "with its story and cards, analysis progress, dropping files, the menu bar and the menu-bar mini player.\n"
        "• Flow overview: the main screens and how a person moves between them.")
    first = d.instance(entry, col, name=f"Entry · {VERSION}")
    d.cmd("instance.setProperties", ids=[first], properties={
        names["Version"]: VERSION, names["Date"]: UPDATED, names["Author"]: AUTHOR, names["Changes"]: changes})
    d.set(first, sizingH="fixed", width=1400)
    p.done(col)

    how = p.card("Adding a version",
                 "1. Copy the top instance of Changelog entry, paste it at the top of Entries, and fill in Version, "
                 "Date, Author and Changes. Write what changed for someone building the app: which screens, "
                 "components or tokens, and the section of desktop/DESIGN.md that changed with it.\n"
                 "2. Bump the version: a fix is a patch (1.0.1), new screens or components a minor version (1.1.0), "
                 "a change to how the file is organised or to token names a major version (2.0.0).\n"
                 "3. On the Cover, change the Version and Last updated chips.\n"
                 "4. Change VERSION in design/build/desktop/__init__.py if the file is rebuilt from the generator.",
                 None, width=1400)
    p.done(how)
    d.set(entry, x=1600, y=d.get(col)["y"])
    d.text(None, "Entry template (main component)", style="Doc/Label", color="Canvas/label-muted",
           name="Label: Entry template", x=1600, y=d.get(col)["y"] - 36)
    ctx["changelog_entry"] = entry


def build(d: Doc, ctx: dict):
    build_cover(d, ctx)
    build_changelog(d, ctx)
    d.page("Cover")
