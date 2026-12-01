"""Browse screens of Attic Desktop: the first run, scanning and the empty states, Home, Search, and the genre and
mood pages.

Page: Screens. Areas (ctx["only"] keys): first_run, states, home, search, genre_mood.

The layouts are desktop/DESIGN.md's First run, Scanning progress, Empty states, Home, Search, Genre page and Mood
page. Home's content is expressive/tablet.py's `home_content`, copied here because desktop differs in three places:
the carousel's slots come from Material's arrangement for any width (the tablet builder knows its three frames
only), the Recap card sits beside Instant mixes only when the content area is 1000 or wider, and the page can carry
the Moods shelf, the mood picks card and the folder problem card. The collection frame is `collection`, copied for
the header card whose cover shrinks to fit a short window and whose Play button takes a row of its own.

Drawn from frames, not components, because each is used on these screens only: the scan block and its figures, the
scan indicator and its pop-over, the first run's folder cell and drop card, the folder problem card, the shelf's
scroll button.
"""
from __future__ import annotations

import math

from figbuild.kit import Doc, V
from figbuild.tabletkit import adaptive_columns, cell_width
from expressive import tablet as tb
from expressive import screens_browse as sb
from expressive import screens_settings as ss
from expressive import moods as mm
from expressive.components_core import inst, txt, spacer, set_cover, set_progress
from expressive.foundations import bind_dim

from . import deskkit as dk
from .deskkit import Frames, Window, setp, swap_icon, effect

SRC = dk.SRC
TOP = dk.TITLE_STRIP
EXTRA = dk.EXTRA
IB = dict(Style="Standard", Size="Default", Width="Default", State="Enabled")
HOME = SRC + "ExpressiveHome.kt · ExpressiveHome"
SEARCH = SRC + "ExpressiveSearch.kt · ExpressiveSearch"
ONBOARDING = SRC + "ExpressiveOnboarding.kt · ExpressiveOnboarding"
STATES = SRC + "ExpressiveStates.kt · "
MOODS_KT = SRC + "ExpressiveMoods.kt · "
FOLDERS = [("English", "~/Music/English", "24 songs"), ("Hindi", "~/Music/Hindi", "Finding your songs…")]
SONGS = len(sb.ALL_TRACKS)


# ───────────────────────────────────────────────────────────────── small pieces
def button(d: Doc, parent, label: str, style="Filled", size="Small", *, leading=None, trailing=None, fill=False,
           state="Enabled") -> int:
    icon = "Leading" if leading else ("Trailing" if trailing else "None")
    b = inst(d, "Button", parent, name=label, Style=style, Size=size, Icon=icon, State=state, Squared="False")
    setp(d, b, Label=label)
    if leading:
        swap_icon(d, b, leading, layer="Leading icon")
    if trailing:
        swap_icon(d, b, trailing, layer="Trailing icon")
    if fill:
        d.set(b, sizingH="fill")
    return b


def para(d: Doc, parent, name: str, text: str, style: str, color: str, pad, align=None) -> int:
    box = d.frame(parent, name=name, layout="v", pad=pad, sizing=("fill", "hug"))
    t = txt(d, box, text, style, color, f"{name} text", fill=True, align=align)
    d.set(t, textAutoResize="height")
    return box


def headline(d: Doc, parent, text: str, top=8) -> int:
    return para(d, parent, "Headline", text, "Kit/Player title", "Color/on-surface", [top, 24, 0, 24])


def body(d: Doc, parent, text: str, top=14) -> int:
    return para(d, parent, "Body", text, "Body/Large", "Color/on-surface-variant", [top, 24, 0, 24])


def circle_icon(d: Doc, parent, lig: str, size=40, glyph=20, fill="Color/secondary-container",
                ink="Color/on-secondary-container", name="Icon circle") -> int:
    c = d.frame(parent, name=name, layout="h", w=size, h=size, cross="center", main="center", fill=fill)
    bind_dim(d, c, "cornerRadius", "radius/full")
    d.icon(c, lig, size=glyph, color=ink, name="Icon")
    return c


def card_frame(d: Doc, parent, name: str, *, w=None, fill="Color/surface-container-high", pad=None, gap=0, **kw) -> int:
    c = d.frame(parent, name=name, layout="v", w=w, pad=pad or [20, 20, 16, 20], gap=gap, fill=fill,
                sizing=("fixed" if w else "fill", "hug"), **kw)
    bind_dim(d, c, "cornerRadius", "radius/extra-large")
    return c


# ───────────────────────────────────────────────────────────────── scanning
def scan_block(d: Doc, parent, *, top=0, fraction=0.45) -> int:
    """The scan block: the contained loading indicator, "Finding your songs…", three figures and the wavy line."""
    blk = d.frame(parent, name="Scan block", layout="v", pad=[top, 16, 0, 16], cross="center", sizing=("fill", "hug"))
    inst(d, "Loading indicator", blk, name="Loading indicator", Contained="True")
    tbx = d.frame(blk, name="Title box", layout="v", pad=[24, 0, 24, 0], sizing=("hug", "hug"))
    txt(d, tbx, "Finding your songs…", "Title/Large", "Color/on-surface", "Title")
    row = d.frame(blk, name="Scan figures", layout="h", gap=8, sizing=("fill", "hug"))
    for value, label in (("2 of 3", "Folders"), ("1,284", "Files found"), ("1,197", "Songs added")):
        t = d.frame(row, name=f"Figure · {label}", layout="v", pad=16, fill="Color/surface-container",
                    sizing=("fill", "hug"))
        bind_dim(d, t, "cornerRadius", "radius/large-increased")
        txt(d, t, value, "Kit/Stat value", "Color/on-surface", "Value", lines=1)
        txt(d, t, label, "Body/Small", "Color/on-surface-variant", "Label")
    spacer(d, blk, "Progress spacing", w=1, h=16)
    p = inst(d, "Progress/Wavy", blk, name="Scan progress", Running="True")
    d.set(p, sizingH="fill")
    set_progress(d, p, fraction)
    return blk


def ring(d: Doc, parent, size: float, fraction: float, name="Circular progress") -> int:
    """circular_progress: a 4 pt ring, the done part in primary and the rest in secondary container."""
    box = d.frame(parent, name=name, w=size, h=size)
    inner = (size - 8) / size
    tr = d.ellipse(box, name="Track", w=size, h=size, x=0, y=0, fill="Color/secondary-container")
    pr = d.ellipse(box, name="Progress", w=size, h=size, x=0, y=0, fill="Color/primary")
    sweep = fraction * 360
    d.set(pr, arcStart=-90, arcSweep=sweep, arcInner=inner)
    d.set(tr, arcStart=-90 + sweep + 12, arcSweep=360 - sweep - 24, arcInner=inner)
    return box


def scan_indicator(s: Window, *, popover=True) -> int:
    """The scan indicator at the rail's foot (it takes the analysis indicator's place when that one is absent) and
    its pop-over, placed as the analysis one is."""
    d = s.d
    x, y = (dk.RAIL_W - 40) / 2, s.H - 16 - 40
    box = ring(d, s.f, 40, 0.45, name="Scan indicator")
    d.set(box, x=x, y=y)
    ic = d.icon(box, "folder_open", size=20, color="Color/on-surface-variant", name="Glyph")
    d.set(ic, x=10, y=10)
    if not popover:
        return box
    s.state("Pressed", x=x, y=y, w=40, h=40, radius=20)
    pop = d.frame(s.f, name="Scan pop-over", layout="v", w=320, x=16, y=200, pad=16, fill="Color/surface-container",
                  sizing=("fixed", "hug"))
    bind_dim(d, pop, "cornerRadius", "radius/large")
    effect(d, pop, "Elevation/Level 2")
    txt(d, pop, "Finding your songs…", "Title/Medium Emphasized", "Color/on-surface", "Title", fill=True)
    spacer(d, pop, "Title spacing", w=1, h=12)
    for label, value in (("Folders", "2 of 3"), ("Files found", "1,284"), ("Songs added", "1,197")):
        r = d.frame(pop, name=f"Row · {label}", layout="h", h=32, cross="center", sizing=("fill", "fixed"))
        txt(d, r, label, "Body/Medium", "Color/on-surface-variant", "Label", fill=True)
        txt(d, r, value, "Label/Large", "Color/on-surface", "Value")
    spacer(d, pop, "Progress spacing", w=1, h=12)
    p = inst(d, "Progress/Wavy", pop, name="Scan progress", Running="True")
    d.set(p, sizingH="fill")
    set_progress(d, p, 0.45)
    d.set(pop, y=round(y - 8 - d.get(pop)["height"]))
    return box


# ───────────────────────────────────────────────────────────────── empty states
EMPTY = {
    "no_folders": dict(picture="Clover", glyph="folder_open", title="No music folders yet",
                       body="Add the folders that hold your music, or drop them on this window.",
                       actions=[("Add music folder…", "Filled", "add", None)]),
    "no_songs": dict(picture="Clover", glyph="music_off", title="No songs in your music folders",
                     body="Copy music files into one of your music folders, then rescan the library.",
                     actions=[("Rescan library", "Tonal", "refresh", None), ("Add music folder…", "Text", None, None)]),
    "missing": dict(picture="Gone", glyph="folder_open", title="Can't find Hindi",
                    body="It may be on a drive that isn't connected. Its songs come back when the folder does.",
                    actions=[("Try again", "Tonal", "refresh", None), ("Library settings", "Text", None, None)]),
    "denied": dict(picture="Refused", glyph="lock", title="Attic can't read Downloads",
                   body="Allow Attic to use this folder in System Settings, under Privacy & Security, Files and "
                        "Folders. Then try again.",
                   actions=[("Open Privacy settings", "Filled", None, "open_in_new"), ("Try again", "Text", None, None)]),
}


def empty_block(d: Doc, parent, kind: str, width=544) -> int:
    """The kit's empty state in a box at most 544 wide (its text 480), with the state's picture and its buttons.
    Gone and Refused are the two pictures desktop adds: the placeholder of a missing collection, and GateArt's
    refused clover."""
    e_ = EMPTY[kind]
    pic = e_["picture"]
    blk = d.frame(parent, name="Empty state block", layout="v", w=width, cross="center", sizing=("fixed", "hug"))
    e = inst(d, "Empty state", blk, name="Empty state", Art="Clover" if pic in ("Clover", "Refused") else "Rounded")
    d.set(e, sizingH="fill", paddingBottom=0)
    setp(d, e, Title=e_["title"], Body=e_["body"], Icon=d.comp[f"Icon/{e_['glyph']}"])
    icon = d.child(e, "Icon")
    if d.get(icon).get("width") != 48:
        d.set(icon, width=48, height=48)
    ink = {"Gone": "Color/on-surface-variant", "Refused": "Color/error"}.get(pic, "Color/on-secondary-container")
    d.set(d.child(icon, "Glyph"), fill=V(ink))
    if pic == "Gone":
        d.set(d.child(e, "Rounded square"), fill=V("Color/surface-container-highest"), cornerRadius=16)
    if pic == "Refused":
        d.override(d.child(e, "Clover"), "Outline", fill="Color/surface-container-highest")
    row = d.frame(blk, name="Actions", layout="h", gap=8, pad=[24, 0, 48, 0], main="center", cross="center",
                  sizing=("fill", "hug"))
    for label, style, leading, trailing in e_["actions"]:
        button(d, row, label, style, leading=leading, trailing=trailing)
    return blk


def problem_card(d: Doc, parent, kind: str, width: float) -> int:
    """Home's card for a folder problem while there is still music: the state's title, body and buttons."""
    e_ = EMPTY[kind]
    box = d.frame(parent, name="Folder problem", layout="v", pad=[12, 16, 0, 16], sizing=("fill", "hug"))
    card = card_frame(d, box, "Folder problem card", w=min(720, width - 32), pad=[12, 12, 16, 20])
    head = d.frame(card, name="Title row", layout="h", gap=8, cross="center", sizing=("fill", "hug"))
    txt(d, head, e_["title"], "Title/Large", "Color/on-surface", "Title", fill=True)
    x = inst(d, "Icon button", head, name="Close", **IB)
    swap_icon(d, x, "close")
    bx = d.frame(card, name="Body box", layout="v", pad=[0, 8, 0, 0], sizing=("fill", "hug"))
    t = txt(d, bx, e_["body"], "Body/Large", "Color/on-surface-variant", "Body", fill=True)
    d.set(t, textAutoResize="height")
    row = d.frame(card, name="Actions", layout="h", gap=8, pad=[16, 0, 0, 0], cross="center", sizing=("fill", "hug"))
    (l1, _, lead, _), (l2, _, _, _) = e_["actions"]
    button(d, row, l1, "Filled", leading=lead)
    button(d, row, l2, "Text")
    return box


# ───────────────────────────────────────────────────────────────── first run
def first_run(B, fr, key: str, screen: str, size: str, step: int, label: str, **btn):
    """One step: a column 560 wide and at most 720 tall, centred under the title strip, the bar with back and the
    pips at its top and the one filled button at its foot. No rail and no player bar."""
    d = B.d
    s = Window(B, fr, key, screen, size, ONBOARDING)
    s.playing = False
    cw = 560
    avail = s.H - TOP
    ch = min(720, avail)
    x, y0 = round((s.W - cw) / 2), TOP + round((avail - ch) / 2)
    col = d.frame(s.f, name="Step", layout="v", x=x, y=y0, w=cw, sizing=("fixed", "hug"))
    fb = inst(d, "Top app bar/First run", col, name="First run bar", Step=str(step))
    d.set(fb, sizingH="fill")
    bb = d.frame(s.f, name="Bottom button", layout="h", pad=[8, 16, 24, 16], w=cw, x=x, y=y0 + ch - 88,
                 sizing=("fixed", "hug"))
    button(d, bb, label, size="Medium", fill=True, **btn)
    return s, col


def folder_cell(d: Doc, parent, pos: str, name: str, path: str, status: str) -> int:
    """Settings › Library's folder cell (set_icon_row with the folder glyph), in its place in a group."""
    radius = {"Top": [20, 20, 4, 4], "Middle": [4, 4, 4, 4], "Bottom": [4, 4, 20, 20], "Single": [20, 20, 20, 20]}[pos]
    c = d.frame(parent, name=f"Folder cell · {name}", layout="h", gap=16, pad=[12, 4, 12, 16],
                fill="Color/surface-container", sizing=("fill", "hug"), cornerRadius=radius)
    circle_icon(d, c, "folder")
    t = d.frame(c, name="Text column", layout="v", sizing=("fill", "hug"))
    txt(d, t, name, "Kit/Setting title", "Color/on-surface", "Title", fill=True, lines=1)
    txt(d, t, path, "Body/Medium", "Color/on-surface-variant", "Path", fill=True, lines=1)
    txt(d, t, status, "Body/Small", "Color/on-surface-variant", "Status", fill=True, lines=1)
    x = inst(d, "Icon button", c, name=f"Remove {name}", **IB)
    swap_icon(d, x, "close")
    return c


def build_first_run(B):
    d = B.d
    fr = Frames(d, B.ctx, "First run", "first_run", spec="First run",
                note="Shown once in place of the shell: no rail and no player bar. Each step is a column 560 wide and "
                     "at most 720 tall, centred under the title strip, with back and the step pips at its top and the "
                     "one filled button at its foot. The steps are Welcome, Add your music, Theme and Library. A "
                     "folder is scanned from the moment it is added, so the last step often opens on its result.")
    # Welcome
    s, col = first_run(B, fr, "first_run_welcome_default", "First run, Welcome", "default", 1, "Get started")
    pic = d.frame(col, name="Picture box", layout="v", pad=[0, 16, 0, 16], sizing=("fill", "hug"))
    # The Shapes card is 379 wide with its shapes placed for that width; the column's card is 528, so the instance
    # sits centred on a card of the same colour.
    wide = d.frame(pic, name="Welcome picture", layout="h", h=300, main="center", cross="center",
                   fill="Color/surface-container", clip=True, sizing=("fill", "fixed"))
    bind_dim(d, wide, "cornerRadius", "radius/extra-large")
    inst(d, "Shapes card", wide, name="Shapes", Kind="Welcome")
    headline(d, col, "Welcome to Attic", top=32)
    body(d, col, "Attic plays the music files on this computer. There's no account, and everything works offline.")
    s.bars()
    s.done()

    # Add your music, nothing chosen yet
    s, col = first_run(B, fr, "first_run_folders_empty_default", "First run, Add your music, empty", "default", 2,
                       "Choose folders")
    headline(d, col, "Let Attic find your music")
    body(d, col, "Choose the folders that hold your music. Attic plays the files where they are and never moves, "
                 "copies or uploads them.")
    box = d.frame(col, name="Drop card box", layout="v", pad=[24, 16, 0, 16], sizing=("fill", "hug"))
    drop = d.frame(box, name="Drop card", layout="v", gap=12, pad=24, cross="center", fill="Color/surface-container",
                   sizing=("fill", "hug"))
    bind_dim(d, drop, "cornerRadius", "radius/extra-large")
    circle_icon(d, drop, "folder_open", size=56, glyph=28)
    txt(d, drop, "Or drop folders anywhere on this window.", "Body/Medium", "Color/on-surface-variant", "Drop line")
    s.notes.append("With no folder the one button opens the system's folder picker (several folders at a time), as ⌘O "
                   "does. The card is not a button: folders dropped anywhere on the window are taken.")
    s.bars()
    s.done()

    # Add your music, two folders chosen
    for size in ("default", "minimum"):
        s, col = first_run(B, fr, f"first_run_folders_{size}", "First run, Add your music", size, 2, "Continue")
        headline(d, col, "Let Attic find your music")
        body(d, col, "Choose the folders that hold your music. Attic plays the files where they are and never moves, "
                     "copies or uploads them.")
        g = d.frame(col, name="Folders", layout="v", gap=2, pad=[24, 16, 0, 16], sizing=("fill", "hug"))
        for i, (name, path, status) in enumerate(FOLDERS):
            folder_cell(d, g, "Top" if i == 0 else "Bottom", name, path, status)
        bx = d.frame(col, name="Add another box", layout="h", pad=[12, 16, 0, 16], sizing=("fill", "hug"))
        button(d, bx, "Add another folder", "Tonal", leading="add")
        para(d, col, "Drop line", "Or drop folders anywhere on this window.", "Body/Medium", "Color/on-surface-variant",
             [12, 24, 0, 24])
        s.notes.append("English has been scanned and shows its song count; Hindi is being scanned. The cells are "
                       "Settings › Library's folder cells. Remove acts at once here, without Settings' dialog.")
        s.bars()
        s.done()

    # Theme
    s, col = first_run(B, fr, "first_run_theme_default", "First run, Theme", "default", 3, "Continue")
    headline(d, col, "Pick your look")
    body(d, col, "You can change it any time in Settings.")
    sec = inst(d, "Settings section", col, name="Section Theme")
    setp(d, sec, Label="Theme")
    d.set(sec, sizingH="fill")
    th = inst(d, "Connected button group", col, name="Theme", Options="3", Selected="1", On_cell="False")
    d.set(th, sizingH="fill")
    setp(d, d.child(th, "Segment 1"), Label="Match system")
    s.notes.append("Android's Look step without the two style cards: desktop has one style. Match system is "
                   "selected at first and follows the system's light or dark setting.")
    s.bars()
    s.done()

    # Library, scanning
    s, col = first_run(B, fr, "first_run_scanning_default", "First run, Library, scanning", "default", 4,
                       "Start listening")
    scan_block(d, col, top=48)
    s.notes.append("Start listening is never disabled: it ends the first run and the scan carries on in the shell.")
    s.bars()
    s.done()

    # Library, found
    s, col = first_run(B, fr, "first_run_found_default", "First run, Library, found", "default", 4, "Start listening")
    headline(d, col, f"Found {SONGS} songs")
    sec = inst(d, "Settings section", col, name="Section Optional")
    setp(d, sec, Label="Optional")
    d.set(sec, sizingH="fill", paddingTop=32)
    g = d.frame(col, name="Optional", layout="v", gap=2, pad=[0, 16, 0, 16], sizing=("fill", "hug"))
    ss.cell(d, g, "Top", "First run/Lyrics row", name="Lyrics", Checked="False")
    _, note = ss.cell(d, g, "Bottom", "First run/Radio note", name="Radio note")
    d.set(d.child(note, "Note text"), characters="Radio analyses your songs while Attic is open and this computer is "
                                                 "plugged in. It all happens on this computer.")
    s.bars()
    s.done()

    # Library, no songs found
    s, col = first_run(B, fr, "first_run_no_songs_default", "First run, Library, no songs found", "default", 4,
                       "Start listening")
    holder = d.frame(col, name="Empty", layout="v", cross="center", sizing=("fill", "hug"))
    empty_block(d, holder, "no_songs")
    s.notes.append("The folders with no music state. Add music folder… goes back to step 2.")
    s.bars()
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Home
def hero_slots(w: float, pref: float, count: int) -> list[tuple[str, float]]:
    """Material's multi-browse arrangement (multiBrowseKeylineList, Arrangement.findLowestCostArrangement) for a
    carousel `w` wide with 8 between items and a small item of 40 to 56: desktop/DESIGN.md › Hero carousel."""
    tl = min(pref, w)
    ts = min(56.0, max(40.0, tl / 3))
    tm = (tl + ts) / 2

    def search(smalls, mediums):
        lo = max(1, math.floor((w - tm * max(mediums) - 56 * max(smalls)) / tl))
        hi = math.ceil(w / tl)
        best, pr = None, 1
        for nl in range(hi, lo - 1, -1):
            for nm in mediums:
                for ns in smalls:
                    space = w - (nl + nm + ns - 1) * 8
                    s_ = ts
                    delta = space - (tl * nl + tm * nm + s_ * ns)
                    if ns and delta > 0:
                        s_ += min(delta / ns, 56 - s_)
                    if ns and delta < 0:
                        s_ += max(delta / ns, 40 - s_)
                    if not ns:
                        s_ = 0
                    lg = (space - (ns + nm / 2) * s_) / (nl + nm / 2)
                    md = (lg + s_) / 2
                    if nm and lg != tl:
                        adj = (tl - lg) * nl
                        give = min(abs(adj), md * 0.1 * nm)
                        if adj > 0:
                            md, lg = md - give / nm, lg + give / nl
                        else:
                            md, lg = md + give / nm, lg - give / nl
                    ok = (lg > md > s_) if (nm and ns) else (lg > s_ if ns else True)
                    cost = abs(tl - lg) * pr if ok else float("inf")
                    if best is None or cost < best[0]:
                        best = (cost, nl, lg, nm, md, ns, s_)
                    pr += 1
        return best

    b = search([1], [1, 0])
    if b[1] + b[3] + b[5] > count:
        b = search([0], [b[3]])
    _, nl, lg, nm, md, ns, sm = b
    return [("Large", round(lg, 2))] * nl + [("Medium", round(md, 2))] * nm + [("Small", round(sm, 2))] * ns


def moods_shelf(B, col, W: float, *, picks: bool):
    d = B.d
    B.header(col, "Moods", "Your songs, sorted by how they feel", width=W)
    if picks:
        box = d.frame(col, name="Picks", layout="v", pad=[0, 16, 12, 16], sizing=("fill", "hug"))
        card = d.instance("Mood picks card", box, name="Mood picks card")
        d.set(card, width=min(720, W - 32))
    shelf = B.shelf(col, "Moods shelf")
    for m in tb.MOODS:
        tb.mood_tile(d, shelf, m)
    return shelf


def mixes_shelf(B, col, W: float):
    d = B.d
    B.header(col, "Mixes", "Songs you play, grouped by sound", width=W)
    sh = B.shelf(col, "Mixes shelf")
    for name, count, covers in tb.MOOD_MIXES:
        t = B.P.tile(sh, "Folder", name, sb.songs(count), covers, name=f"Tile · {name}")
        d.set(d.child(t, "Title"), maxLines=2, textAutoResize="height")
    return sh


def home_content(B, s: Window, col, *, full=False, selected=1, problem=None):
    """Home under its bar: the filter, then under All the carousel, the Recap card and Instant mixes, Mixes and
    Recently played; `full` goes on through every shelf to Top artists. `problem`: the folder problem card first."""
    d, P = B.d, B.P
    W = s.inner
    hero_h, preferred = tb.hero_height(s.wh)
    filt = inst(d, "Connected button group", col, name="Home filter", Options="4", Selected=str(selected), On_cell="False")
    d.set(filt, width=min(W, 480 + 32))
    if selected != 1:
        return
    if problem:
        problem_card(d, col, problem, W)

    places = d.frame(col, name="Places", layout="h", gap=8, pad=[12, 0, 0, 16], clip=True, sizing=("fill", "hug"))
    pill = inst(d, "Favourites pill", places, name="Favourites pill", Height="248")
    d.set(pill, height=hero_h + 48)
    car = d.frame(places, name="Carousel", layout="v", sizing=("hug", "hug"))
    row = d.frame(car, name="Carousel items", layout="h", gap=8, sizing=("hug", "hug"))
    sizes = hero_slots(s.cw - 96, preferred, len(sb.SHORTCUTS))
    for (size, w), album in zip(sizes, sb.SHORTCUTS):
        it = d.frame(row, name=f"Carousel item · {album}", w=w, h=hero_h, clip=True, fill="Color/surface-container-highest")
        bind_dim(d, it, "cornerRadius", "radius/extra-large")
        side = max(sizes[0][1], hero_h)
        cv = inst(d, "Cover", it, name="Cover", Kind="Album", Size="208", x=round((w - side) / 2, 1),
                  y=round((hero_h - side) / 2, 1))
        d.set(cv, width=side, height=side, cornerRadius=0)
        set_cover(d, cv, sb.ALBUM_INFO[album][4])
    cap = d.instance("Hero caption", car, name="Hero caption")
    setp(d, cap, Title="Paper Lanterns", Subtitle="Mira Okafor, 2025")
    d.set(cap, width=preferred)

    def mixes(parent):
        h = B.header(parent, "Instant mixes")
        grid = d.frame(parent, name="Instant mixes", layout="v", gap=8, pad=[0, 16, 0, 16], sizing=("fill", "hug"))
        for r in range(0, 6, 3):
            rw = d.frame(grid, name=f"Mix row {r // 3 + 1}", layout="h", gap=8, sizing=("fill", "hug"))
            for t in sb.SPEED_DIAL[r:r + 3]:
                m = inst(d, "Instant mix pill", rw, name=f"Instant mix · {t.title}", Now="False")
                setp(d, m, Title=t.title)
                set_cover(d, m, t.cover)
                d.set(m, sizingH="fill")
        return h

    if s.cw >= 1000:
        card_w = min(480, round((W - 32) * 0.4 / 8) * 8)
        pair = d.frame(col, name="Recap and instant mixes", layout="h", w=W, gap=8, sizing=("fixed", "hug"))
        rc = d.instance("Recap entry", pair, name="Recap entry")
        mx = d.frame(pair, name="Instant mixes column", layout="v", sizing=("fill", "hug"))
        mixes(mx)
        d.set(rc, width=card_w + 32, height=d.get(mx)["height"])
        d.set(d.child(rc, "Card"), sizingV="fill")
    else:
        rc = d.instance("Recap entry", col, name="Recap entry")
        d.set(rc, width=W)
        mixes(col)
        for n in ("Section header · Instant mixes", "Instant mixes"):
            d.set(d.child(col, n), sizingH="fixed", width=W)

    mixes_shelf(B, col, W)
    if full:
        moods_shelf(B, col, W, picks=False)
    B.song_shelf(col, "Recently played", sb.RECENT, W)
    if not full:
        return
    B.song_shelf(col, "On repeat", tb.ON_REPEAT, W)
    B.song_shelf(col, "Haven't heard in a while", tb.NOT_LATELY, W)
    B.song_shelf(col, "Newly added", tb.NEWLY_ADDED, W)
    B.header(col, "Start listening", "Picked at random from your songs", width=W)
    B.groups(col, [dict(title=t.title) for t in sb.START], 2, W, name="Start listening group")
    B.header(col, "Your folders", width=W)
    sh = B.shelf(col, "Folders shelf")
    for f in sb.FOLDERS:
        P.tile(sh, "Folder", f, sb.songs(len(sb.FOLDER_TRACKS[f])), sb.mosaic(sb.FOLDER_TRACKS[f]))
    B.header(col, "Albums", width=W)
    sh = B.shelf(col, "Albums shelf")
    for a in sb.BIGGEST_ALBUMS:
        P.tile(sh, "Album", a, sb.ALBUM_INFO[a][0], [sb.ALBUM_INFO[a][4]])
    sp = d.instance("Spotlight", col, name="Spotlight")
    d.set(sp, width=min(W, 720 + 32))
    B.header(col, "Top artists", width=W)
    sh = B.shelf(col, "Top artists shelf")
    for a in sb.BIGGEST_ARTISTS:
        P.tile(sh, "Artist", a, None, [sb.ARTIST_COVER[a]])


def home_window(B, fr, key, screen, size, **kw) -> Window:
    s = Window(B, fr, key, screen, size, HOME)
    col = s.content()
    B.root_bar(col, "Attic")
    home_content(B, s, col, **kw)
    return s


def home_scrolled(B, s: Window, *, picks: bool) -> dict:
    """Home scrolled until the Mixes' covers pass under the bar: Mixes, Moods, Recently played, On repeat."""
    d = B.d
    W = s.inner
    col = d.frame(s.f, name="Content", layout="v", x=s.x0, y=0, w=s.cw, pad=[0, 0, 0, EXTRA], sizing=("fixed", "hug"))
    mixes = mixes_shelf(B, col, W)
    moods = moods_shelf(B, col, W, picks=picks)
    recent = B.song_shelf(col, "Recently played", sb.RECENT, W)
    B.song_shelf(col, "On repeat", tb.ON_REPEAT, W)
    dy = round(TOP + 64 - 17 - d.get(mixes)["y"], 1)
    d.set(col, y=dy)
    tb.scrolled_bar(B, s, "Attic")
    return dict(col=col, moods=moods, recent=recent, dy=dy)


def scroll_button(s: Window, cx: float, cy: float, forward=True) -> int:
    """The kit's scroll button: a 40 circle on surface container high with Elevation level 2."""
    d = s.d
    b = circle_icon(d, s.f, "arrow_forward" if forward else "arrow_back", size=40, glyph=24,
                    fill="Color/surface-container-high", ink="Color/on-surface",
                    name="Scroll forward" if forward else "Scroll back")
    d.set(b, x=cx - 20, y=cy - 20)
    effect(d, b, "Elevation/Level 2")
    return b


def build_home(B):
    d = B.d
    fr = Frames(d, B.ctx, "Home", "home", spec="Home",
                note="Home in the default window, the smallest and a large one. The rail carries the mark, so the bar is "
                     "the title and settings. The filter is at most 480 wide. A window under 840 tall has the 200 pt "
                     "carousel around 260 pt items; a taller one 280 around 360. Shelves run on to the window's end edge. "
                     "The Recap card sits beside Instant mixes when the content area is 1000 or wider and above them in "
                     "a narrower one.")
    demo = ("Mixes, Moods, On repeat, Haven't heard in a while and Newly added are filled from the demo library so the "
            "layout shows them.")
    for size in ("default", "minimum", "wide"):
        s = home_window(B, fr, f"home_{size}", "Home", size)
        s.shell()
        if size == "minimum":
            s.notes.append("The content area is 864 wide, under 1000, so the Recap card is stacked above Instant mixes: "
                           "beside a card the pills would be 144 wide and cut their titles.")
        s.notes.append(demo)
        s.done()

    # The whole page at 1600 wide.
    row_h = fr.area.row_h
    s = Window(B, fr, "home_wide_full", "Home, the whole page", "wide", HOME, h=3200, suffix=" (full length)")
    col = s.content()
    B.root_bar(col, "Attic")
    home_content(B, s, col, full=True)
    d.set(col, sizingV="hug")
    h = d.get(col)["height"] + s.bottom + 24
    d.set(col, sizingV="fixed", height=h)
    d.set(s.f, height=h)
    d.screens[s.key]["h"] = h
    fr.area.row_h = max(row_h, h)
    s.H = h
    s.shell()
    s.notes += [demo, "The whole page from the filter to Top artists, then the player bar, in a 1600 wide window."]
    s.done()

    # Scrolled to the Moods shelf, with the card that asks for picks.
    s = Window(B, fr, "home_moods_picks_default", "Home, Moods shelf with the picks card", "default", HOME)
    home_scrolled(B, s, picks=True)
    s.shell()
    s.notes.append("The mood picks card (" + MOODS_KT + "MoodPicksCard) is at most 720 wide, 12 above the shelf. Choose "
                   "pushes Moods and interests; Not now hides the card for good.")
    s.done()

    # Albums filter.
    s = home_window(B, fr, "home_albums_default", "Home, Albums filter", "default", selected=2)
    col = d.child(s.f, "Content")
    W = s.inner
    n = adaptive_columns(W - 32, 160, 12)
    cell = cell_width(W - 32, n, 12)
    grid = d.frame(col, name="Albums grid", layout="v", gap=16, pad=[16, 16, 0, 16], sizing=("fill", "hug"))
    albums = sb.BIGGEST_ALBUMS[:14]
    for r in range(0, len(albums), n):
        rw = d.frame(grid, name=f"Albums row {r // n + 1}", layout="h", gap=12, sizing=("fill", "hug"))
        for a in albums[r:r + n]:
            B.P.tile(rw, "Album", a, sb.ALBUM_INFO[a][0], [sb.ALBUM_INFO[a][4]], width=cell)
    s.shell()
    s.notes.append(f"The albums with most songs, {n} across in cells at least 160 wide, 12 between columns and 16 "
                   "between rows.")
    s.done()

    # A shelf under the pointer.
    s = Window(B, fr, "home_shelf_hover_default", "Home, a shelf hovered", "default", HOME)
    got = home_scrolled(B, s, picks=False)
    s.shell()
    g = d.get(got["moods"])
    sy = got["dy"] + g["y"]
    tx = s.x0 + EXTRA + 16 + 212
    s.state("Hovered", x=tx, y=sy, w=200, h=108, radius=20)
    scroll_button(s, s.W - 28, sy + 54, forward=True)
    s.pointer(tx + 120, sy + 70)
    s.notes.append("The pointer is over the Moods shelf, which has more tiles than fit: the tile under it takes the "
                   "hover layer over the whole tile, and the shelf shows its scroll button, its centre 28 inside the end "
                   "edge on the middle of the row. The button to scroll back appears once the shelf has moved. "
                   "Recently played fits the window, so it never shows the buttons.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── scanning and empty states
def build_states(B):
    d = B.d
    fr = Frames(d, B.ctx, "Scanning and empty states", "states", spec="Scanning progress",
                note="What the shell shows while music folders are scanned, and when the library has nothing to show. "
                     "With no library yet, Home has the scan block under its bar. With a library, a rescan shows the "
                     "scan indicator at the rail's foot. An empty library has a state for each cause, each with a way "
                     "out: no folders, folders with no music, a folder that is missing, a folder that cannot be read.")
    # The first scan, no library yet.
    s = Window(B, fr, "scan_shell_default", "Home, the first scan", "default", STATES + "ExpressiveLoading")
    s.playing = False
    col = s.content()
    B.root_bar(col, "Attic")
    hold = d.frame(col, name="Scanning", layout="v", w=s.inner, h=s.H - TOP - 72, main="center", cross="center",
                   sizing=("fixed", "fixed"))
    inner = d.frame(hold, name="Scan column", layout="v", w=560, sizing=("fixed", "hug"))
    scan_block(d, inner)
    s.shell(player=False)
    s.notes.append("No library yet and a scan running: the shell with the scan block centred under Home's bar, in a "
                   "column 560 wide. Nothing is queued, so there is no player bar.")
    s.done()

    # A rescan with a library: the indicator and its pop-over.
    s = home_window(B, fr, "scan_indicator_default", "Home, rescan with the scan pop-over", "default")
    s.shell()
    scan_indicator(s)
    s.pointer(dk.RAIL_W / 2 + 4, s.H - 30)
    s.notes.append("New on desktop: the scan indicator at the rail's foot, a 40 circular progress with the folder "
                   "glyph, here in the analysis indicator's place because no analysis runs. A click opens the pop-over, "
                   "16 from the window's start edge and 8 above the indicator. The pages keep showing the library as "
                   "it stood.")
    s.done()

    # The four empty states on Home.
    for key, screen, kind, sizes in (("empty_no_folders", "Home, no music folders", "no_folders", ("default", "minimum")),
                                     ("empty_no_songs", "Home, folders with no music", "no_songs", ("default",)),
                                     ("empty_folder_missing", "Home, a folder missing", "missing", ("default",)),
                                     ("empty_folder_denied", "Home, a folder that cannot be read", "denied", ("default",))):
        for size in sizes:
            s = Window(B, fr, f"{key}_{size}", screen, size, HOME)
            s.playing = False
            col = s.content()
            B.root_bar(col, "Attic")
            hold = d.frame(col, name="Empty", layout="v", w=s.inner, pad=[64, 0, 0, 0], cross="center",
                           sizing=("fixed", "hug"))
            empty_block(d, hold, kind)
            s.shell(player=False)
            if kind == "denied":
                s.notes.append("The desktop replacement for the permission screen (" + STATES + "ExpressivePermission): "
                               "GateArt's refused clover, one sentence, and a button that opens the system's privacy "
                               "settings. This is the macOS wording.")
            if kind == "missing":
                s.notes.append("The picture is the placeholder of a missing collection. Songs under a missing folder "
                               "leave the library until it is back; their favourites and plays are kept.")
            s.done()

    # A folder problem while there is still music.
    s = home_window(B, fr, "home_folder_problem_default", "Home, the folder problem card", "default", problem="missing")
    s.shell()
    s.notes.append("New on desktop: when a folder is missing or cannot be read and the library still has songs, Home's "
                   "All filter starts with this card, at most 720 wide. Close hides it until the set of problem "
                   "folders changes.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Search
def search_top(B, s: Window, state="Empty", text=None):
    """The root bar and the field under it: at most 720 wide, never docked on desktop."""
    d = B.d
    col = s.content()
    B.root_bar(col, "Search")
    fw = d.frame(col, name="Field row", layout="h", w=min(s.inner, 720 + 32), pad=[0, 16, 0, 16], sizing=("fixed", "hug"))
    fld = inst(d, "Search field", fw, name="Search field", State=state)
    d.set(fld, sizingH="fill")
    if text:
        setp(d, fld, Text=text)
    return col, fld


def browse(B, s: Window, col):
    d, P = B.d, B.P
    W = s.inner
    B.header(col, "Browse", width=W)
    n = adaptive_columns(s.cw - 2 * dk.MARGIN, 180, 8)
    cell = cell_width(W - 32, n, 8)
    tiles = []

    def rows(prefix, items):
        for r in range(0, len(items), n):
            row = d.frame(col, name=f"{prefix} row {r // n + 1}", layout="h", w=W, gap=8, pad=[0, 16, 8, 16],
                          sizing=("fixed", "hug"))
            for title, count, covers, seed in items[r:r + n]:
                t = inst(d, "Browse tile", row, name=f"Browse tile · {title}", Size="Folder")
                setp(d, t, Title=title, Subtitle=sb.songs(count))
                d.set(t, width=cell)
                sb.album_mode(d, t, seed)
                pic = d.child(t, "Picture frame")
                if len(covers) < 4:
                    sb.cover_variant(d, B.ctx, pic, "Album", "64")
                    bind_dim(d, pic, "cornerRadius", "radius/large")
                    set_cover(d, pic, covers[0])
                else:
                    set_cover(d, pic, *covers[:4])
                tiles.append(t)

    def small_label(text):
        lab = d.frame(col, name=f"{text} label", layout="h", w=W, pad=[20, 20, 8, 20], sizing=("fixed", "hug"))
        txt(d, lab, text, "Kit/Button", "Color/on-surface-variant", "Label", fill=True)

    rows("Folders", [(f, len(sb.FOLDER_TRACKS[f]), sb.mosaic(sb.FOLDER_TRACKS[f]), sb.FOLDER_SEED[f]) for f in sb.FOLDERS])
    small_label("Moods")
    rows("Moods", [(m[0], m[2], m[3], m[3][0]) for m in tb.MOODS])
    small_label("Genres")
    rows("Genres", [(g[0], g[1], g[2], g[2][0]) for g in mm.GENRE_TILES])
    for t in tiles:
        mm.narrow(d, d.child(t, "Title"), "Kit/Browse title large", d.get(d.child(t, "Text column"))["width"])
    small_label("Albums")
    sh = B.shelf(col, "Albums shelf")
    for a in sb.BIGGEST_ALBUMS[:8]:
        P.tile(sh, "Album", a, sb.ALBUM_INFO[a][0], [sb.ALBUM_INFO[a][4]], width=120)
    return n


def build_search(B):
    d, P = B.d, B.P
    fr = Frames(d, B.ctx, "Search", "search", spec="Search",
                note="The field stays under the title bar, at most 720 wide; desktop has no docked state. With no text "
                     "the page is Browse: folders, moods and genres as tonal tiles in cells at least 180 wide, then the "
                     "biggest albums. With text it is the matches: what you open in one group and the songs in the "
                     "next, in columns at least 360 wide, each column its own group filled top to bottom.")
    for size in ("default", "minimum"):
        s = Window(B, fr, f"search_{size}", "Search, Browse", size, SEARCH, tab="Search")
        col, _ = search_top(B, s)
        n = browse(B, s, col)
        s.shell()
        s.notes.append(f"{n} tiles across. Each tile is on the secondary container of its first cover's scheme. Every "
                       "mood with a mix today is listed, picked or not; a genre is listed once it has 5 songs. The "
                       "genres are invented for the demo library.")
        s.done()

    res = sb.search("ka")
    opens = [dict(kind="coll", type="Artist", title=a, sub="Artist", covers=[sb.ARTIST_COVER[a]]) for a in res["artists"]]
    opens += [dict(kind="coll", type="Album", title=a, sub=f"Album, {sb.ALBUM_INFO[a][0]}", covers=[sb.ALBUM_INFO[a][4]])
              for a in res["albums"]]
    opens += [dict(kind="coll", type="Folder", title=f, sub="Playlist", covers=sb.mosaic(sb.FOLDER_TRACKS[f]))
              for f in res["folders"]]
    for size in ("default", "minimum"):
        s = Window(B, fr, f"search_results_{size}", "Search, results", size, SEARCH, tab="Search")
        col, _ = search_top(B, s, "Query", "ka")
        W = s.inner
        spacer(d, col, "Results spacing", w=1, h=12)
        cols = adaptive_columns(W - 32, 360, 12)
        B.groups(col, opens, cols if len(opens) > 1 else 1, W, name="Open group")
        lab = P.list_label(col, "Songs")
        d.set(lab, width=W)
        B.groups(col, [dict(title=t.title) for t in res["tracks"][:cols * 4]], cols, W, name="Songs group")
        s.shell()
        s.notes.append("Results for \"ka\". Esc clears the text and Browse returns; a second Esc leaves the field. "
                       "Enter or the down arrow moves focus to the first result.")
        s.done()

    s = Window(B, fr, "search_no_results_default", "Search, no results", "default", SEARCH, tab="Search")
    col, _ = search_top(B, s, "Query", "lantrens")
    hold = d.frame(col, name="No results", layout="v", w=s.inner, cross="center", sizing=("fixed", "hug"))
    blk = d.frame(hold, name="Empty state block", layout="v", w=544, sizing=("fixed", "hug"))
    e = inst(d, "Empty state", blk, name="Empty state", Art="Rounded")
    d.set(e, sizingH="fill")
    setp(d, e, Title="No results for “lantrens”", Body="Check the spelling, or try fewer words.",
         Icon=d.comp["Icon/search_off"])
    icon = d.child(e, "Icon")
    if d.get(icon).get("width") != 48:
        d.set(icon, width=48, height=48)
    d.set(d.child(icon, "Glyph"), fill=V("Color/on-secondary-container"))
    s.shell()
    s.done()

    s = Window(B, fr, "search_focused_default", "Search, the field focused", "default", SEARCH, tab="Search")
    col, fld = search_top(B, s)
    browse(B, s, col)
    s.shell()
    fx, fy = s.x0 + EXTRA + 16, TOP + 72
    fwid = min(s.inner, 752) - 32
    d.rect(s.f, name="Caret", w=2, h=22, x=fx + 16 + 24 + 12 - 2, y=fy + 17, fill="Color/primary")
    ring_ = s.state("Focused", x=fx, y=fy, w=fwid, h=56, radius=28)
    d.set(d.child(ring_, "Layer"), visible=False)       # a text field takes the ring and no 10 % layer
    s.notes.append("⌘F from anywhere selects Search and focuses the field: the caret, and the focus ring 2 pt outside "
                   "the pill. The title bar and the field stay where they are and Browse stays until there is text.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── genre and mood pages
POP = (sb.ALBUM_TRACKS["Paper Lanterns"] + sb.ALBUM_TRACKS["Glasshouse Summer"] + sb.ALBUM_TRACKS["Weather Report"]
       + sb.ALBUM_TRACKS["Chhat Pe Dhoop"][:3])
POP_ALBUMS = ["Paper Lanterns", "Weather Report", "Glasshouse Summer"]
PLAY_NEEDS = 124


def genre_spec(rows: int) -> dict:
    return dict(kind="Genre", title="Pop", metas=["Genre, from tags and analysis", sb.songs_and_duration(POP)],
                cover=[0, 3, 11, 9], seed=0, playing=False, options=False, radio=True,
                sections=[dict(header="Albums", tiles=[(a, sb.ALBUM_INFO[a][0], sb.ALBUM_INFO[a][4]) for a in POP_ALBUMS]),
                          dict(header="Songs", name="Songs group", rows=[dict(title=t.title) for t in POP[:rows]])])


def header_actions(d: Doc, parent, spec: dict, inner: float) -> int:
    """Play, shuffle and radio in one row; Play on a row of its own when the row leaves it too little room."""
    if inner - (56 + 8 + 56) - 8 >= PLAY_NEEDS:
        return tb.header_actions(d, parent, spec, fill=True)
    col = d.frame(parent, name="Actions", layout="v", gap=8, sizing=("fill", "hug"))
    p = button(d, col, "Play", size="Medium", leading="play_arrow", fill=True)
    row = d.frame(col, name="Other actions", layout="h", gap=8, cross="center", sizing=("fill", "hug"))
    inst(d, "Toggle button", row, name="Shuffle", Checked="False", Size="Medium", Off_style="Tonal")
    r = inst(d, "Icon button", row, name="Radio", Style="Tonal", Size="Medium", Width="Default", State="Enabled")
    swap_icon(d, r, "sensors")
    return col


def header_card(B, parent, spec: dict, *, x, y, w, h) -> int:
    d = B.d
    card = d.frame(parent, name="Collection header", layout="v", x=x, y=y, w=w, pad=16, fill="Color/surface-container",
                   cross="center", clip=True, sizing=("fixed", "hug"))
    bind_dim(d, card, "cornerRadius", "radius/extra-large-increased")
    inner = w - 32
    cv = tb.header_cover(d, card, spec, inner)
    spacer(d, card, "Cover spacing", w=1, h=16)
    tb.header_texts(d, card, spec)
    spacer(d, card, "Actions spacing", w=1, h=16)
    header_actions(d, card, spec, inner)
    sb.album_mode(d, card, spec["seed"])
    over = d.get(card)["height"] - h
    if over > 0:
        sb.resize_cover(d, cv, max(120, inner - over), "Album")
    return card


def collection(B, s: Window, spec: dict, *, bar_action: str | None = None):
    """A genre or a mood as its own screen: always two panes on desktop. The header card on the cover's scheme in
    the start pane; back (and a genre's add to playlist) above the songs in the end pane."""
    d, P = B.d, B.P
    start = 360 if s.cw >= 1000 else 320
    top = TOP + 8
    header_card(B, s.f, spec, x=s.x0 + dk.MARGIN, y=top, w=start - dk.MARGIN - 16, h=s.H - top - s.bottom - 8)
    col_x = s.x0 + start - 8
    col_w = s.x0 + s.cw - EXTRA - col_x
    col = d.frame(s.f, name="Songs pane", layout="v", x=col_x, y=0, w=col_w, h=s.H, clip=True, sizing=("fixed", "fixed"))
    bar = inst(d, "Top app bar/Collection", col, name="Collection bar", Collapsed="False")
    tb.stretch(d, bar, None, "Status bar inset", "Bar")
    d.set(d.child(bar, "Status bar inset"), height=TOP)
    d.set_mode([bar] + d.find(bar, type="INSTANCE", limit=50), "Color", "Wallpaper")
    if bar_action:
        swap_icon(d, d.child(bar, "Options"), bar_action)
    else:
        d.set(d.child(bar, "Options"), visible=False)
    B.links.append((s.key, d.child(bar, "Back"), None, "back"))
    rows_w = col_w - 32
    cols = adaptive_columns(rows_w, 360, 12)
    first = True
    for sec in spec["sections"]:
        if sec.get("header"):
            h = B.header(col, sec["header"])
            if first:
                d.set(h, paddingTop=12)
        else:
            spacer(d, col, "List spacing", w=1, h=8)
        first = False
        if "tiles" in sec:
            n = adaptive_columns(rows_w, 160, 12)
            tw = cell_width(rows_w, n, 12)
            grid = d.frame(col, name=f"{sec['header']} grid", layout="h", gap=12, pad=[0, 16, 0, 16], sizing=("fill", "hug"))
            for title, sub, cover in sec["tiles"][:n]:
                P.tile(grid, "Album", title, sub, [cover], width=tw)
            continue
        B.groups(col, sec["rows"], cols, col_w, name=sec["name"])
    return col


def build_genre_mood(B):
    d = B.d
    fr = Frames(d, B.ctx, "Genre and mood", "genre_mood", spec="Genre page",
                note="A genre and a mood use the collections' frame, always as their own screen in two panes: the "
                     "header card on the first cover's scheme, with radio where an album has add to playlist. A genre "
                     "lists its albums as a grid, then every song, and keeps add to playlist in the bar above the "
                     "songs. A mood is today's mix of 8 to 25 songs and has nothing to add it to.")
    for size, rows in (("default", 16), ("minimum", 8)):
        s = Window(B, fr, f"genre_{size}", "Genre", size, SRC + "ExpressiveCollections.kt · ExpressiveGenre", tab="Search")
        collection(B, s, genre_spec(rows), bar_action="playlist_add")
        s.shell()
        s.notes.append("Radio (the sensors glyph, \"Start radio from Pop\") finds the middle of the genre's sound, plays "
                       "the song nearest to it and keeps choosing near it, under \"Radio · Pop\". Add to playlist is in "
                       "the bar above the songs. An album is listed when at least two of its songs are in the genre and "
                       "they are at least half of it. The genre is invented for the demo library.")
        if size == "minimum":
            s.notes.append("The start pane is 320 here. Play takes a row of its own because the card leaves it less "
                           "than its label needs, and the cover shrinks so the card ends above the player bar.")
        s.done()
    for size, rows in (("default", 12), ("minimum", 8)):
        s = Window(B, fr, f"mood_{size}", "Mood", size, MOODS_KT + "ExpressiveMood")
        collection(B, s, tb.mood_spec(rows))
        s.shell()
        s.notes.append("The header runs on Tea at 2 AM's scheme, the mix's first cover. Mood radio stands where an "
                       "album has add to playlist: the mix is new each day. Playing the mix tells radio the mood, so "
                       "Autoplay carries on in it.")
        s.done()

    # No mix today: songs are still being analysed.
    s = Window(B, fr, "mood_analysing_default", "Mood, no mix while songs are analysed", "default",
               MOODS_KT + "ExpressiveMood")
    bar = inst(d, "Top app bar/Detail", s.f, name="App bar", Surface="Plain", x=s.x0, y=0)
    setp(d, bar, Show_action=False)
    d.set(d.child(bar, "Title"), visible=False)
    tb.stretch(d, bar, s.cw, "Status bar inset", "Bar")
    d.set(d.child(bar, "Status bar inset"), height=TOP)
    g = inst(d, "Gone state", s.f, name="Gone state", Kind="Playlist", x=s.x0, y=TOP + 64)
    d.set(g, width=s.cw)
    setp(d, g, Title="This mood has no mix today")
    body_ = d.child(g, "Body")
    d.set(body_, characters="Not enough of your songs fit this mood today. Mixes are made again each day and as more "
                            "songs are analysed.", sizingH="fixed", width=480, textAutoResize="height")
    s.shell(analysis="Running")
    s.notes.append("A mood needs at least 8 analysed songs that fit it. Until then its page is the missing collection "
                   "state with a sentence about the mood. While songs are analysed the rail's foot carries the "
                   "analysis indicator, drawn under Analysis progress.")
    s.done()
    fr.close()


AREAS = {"first_run": build_first_run, "states": build_states, "home": build_home, "search": build_search,
         "genre_mood": build_genre_mood}


def build(d: Doc, ctx: dict):
    dk.run_areas(d, ctx, AREAS)
