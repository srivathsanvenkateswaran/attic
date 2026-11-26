"""The components the equaliser, mood mixes, smart transitions and the tablet layouts added to the saved
Expressive file, added here to a build from scratch.

Those modules (expressive/equaliser.py, moods.py, transitions.py, tablet.py) work on a saved file, so this
one saves what has been built so far to a temporary file and opens it again in the same session. From here
on the document behaves as a saved file does: component properties go by their plain names, and
ctx["components"] is the registry figbuild.edit builds.

Adds: the phone screen modules' own components (Hero carousel item, Collection header, Gone state, Now
playing/Cover pager and Title block, Lyrics/Top bar, Bottom bar and Empty); Equaliser/* and Sheet/Equaliser, the equaliser pill on Now playing header, the Equaliser rows of the
track menu and the settings row; Mood tile, Mood picks card, Collection header Kind=Mood, Cover Kind=Mosaic
Size=208; the Smart transition mark on Seek bar; Navigation rail, Player bar, Now playing/Side panel.
"""
from __future__ import annotations

from pathlib import Path

from figbuild.kit import Doc
from figbuild import edit as _edit
from expressive import equaliser as eq, moods as mm, transitions as tr, tablet as tb
from expressive import screens_browse as sb, screens_playback as sp

from . import MODE_COLLECTIONS

TMP = Path("/tmp/attic-design/desktop-stage")


def reopen(d: Doc, ctx: dict, tag: str = "base"):
    """Save and open again, so the session holds a saved file."""
    TMP.mkdir(parents=True, exist_ok=True)
    path = TMP / f"{tag}-{id(d)}.figcraft"
    d.save(path)
    d.open_existing(path)
    d.mode_collections = MODE_COLLECTIONS
    d.screen_fill, d.icon_color = "Color/surface", "Color/on-surface"
    path.unlink(missing_ok=True)
    registry(d, ctx)


def registry(d: Doc, ctx: dict):
    ctx["components"] = _edit.component_registry(d)
    for c in ctx["components"].values():
        c["props"] = tb._Identity(c.get("props") or {})
    ctx.setdefault("exports", {})
    ctx.setdefault("only", None)


def build(d: Doc, ctx: dict):
    # The components the phone screen modules make before they draw: Hero carousel item, Collection header,
    # Gone state, System keyboard; Now playing/Cover pager and Title block, Lyrics/Top bar, Bottom bar and Empty.
    sb.build_components(d, ctx)
    sp.build_parts(d, ctx)
    reopen(d, ctx)
    eq.attach(d, ctx)
    eq.build_icons(d, ctx)
    eq.build_components(d, ctx)
    eq.update_header(d, ctx)
    eq.TRACK_MENU_FRAMES = ()          # the phone frames that show the sheet; this file has none
    eq.update_track_menu(d, ctx)
    eq.update_setting_row(d, ctx)
    for page in ("Components / Actions", "Components / Lists and cards", "Components / Playback",
                 "Components / Overlays"):
        eq.restack(d, page)
    mm.attach(d, ctx)
    mm.build_components(d, ctx)
    tr.attach(d, ctx)
    tr.update_seek_bar(d, ctx)
    tr.restack(d, "Components / Playback")
    registry(d, ctx)
    ctx["only"] = {"components"}
    tb.build_components(d, ctx)
    ctx["only"] = None
    registry(d, ctx)
