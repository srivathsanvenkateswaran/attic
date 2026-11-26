"""Playback screens of Attic Desktop: the player bar's states, Now Playing, the queue, lyrics, the equaliser, the
sleep timer and the menu-bar mini player.

Page: Screens. Areas (ctx["only"] keys): player_bar, now_playing, queue, lyrics, equaliser, sleep_timer, mini_player.

Components added to Components / Desktop:

Desktop/Now playing tools   Now Playing's tools row with the volume button desktop adds.
                            Shuffle=Off|On, Repeat=Off|All|One.  Cover mode
Desktop/Mini player         the menu-bar mini player, 320 wide.  State=Playing|Paused|Nothing queued,
                            Shortcuts=True|False.  Props: Title, Artist, Elapsed, Total

The layouts follow desktop/DESIGN.md (the playback part) and start from expressive/tablet.py: the player column,
the cover pager, the queue list, the lyric lines and the equaliser's editor are copied here where a state or a
desktop measure differs (paused covers, the 320 pt column at the minimum window, the hover button and the dragged
row of the queue, the equaliser as a dialog on surface container highest cells).
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from figbuild import tabletkit as tk
from expressive import tablet as tb
from expressive import screens_playback as sp
from expressive import equaliser as eq
from expressive.components_core import comp, frame, inst, txt, set_cover, spacer, set_progress, PROGRESS
from expressive.foundations import DocPage, bind_dim

from . import deskkit as dk
from .deskkit import Frames, Window, DeskSpec, setp, swap_icon, effect

SRC = dk.SRC
STRIP = dk.TITLE_STRIP
IB = dict(Style="Standard", Size="Default", Width="Default", State="Enabled")
NPW = SRC + "ExpressiveNowPlayingWide.kt · ExpressiveNowPlayingWide"
NP = SRC + "ExpressiveNowPlaying.kt · ExpressiveNowPlaying"
QS = SRC + "ExpressiveQueue.kt · ExpressiveQueue"
LS = SRC + "ExpressiveLyrics.kt · ExpressiveLyrics"
EQS = SRC + "ExpressiveEqualiser.kt · ExpressiveEqualiserSheet"
EQP = SRC + "ExpressiveEqualiser.kt · ExpressiveEqualiserPage"
SLEEP = SRC + "ExpressiveSheets.kt · ExpressiveSleepTimerPicker"
BAR = SRC + "ExpressivePlayerBar.kt · ExpressivePlayerBar"
MINI = "new on desktop · attic_app::mini_player (takes widget/PlayerWidget.kt's large layout)"
SONG, ARTIST, ALBUM = "Lights Over the Water", "Mira Okafor", "Paper Lanterns"
HIGHEST = "Color/surface-container-highest"
SHORTCUTS = (0, 8, 3, 10, 4)                      # Paper Lanterns, Iravu Rail, Glasshouse Summer, Afterglow Protocol, Room Tone
TALL = "tall"
TALL_SIZE = (960, 1100, "960 × 1100")             # a window taller than wide: Now Playing's column fallback


# ───────────────────────────────────────────────────────────────── components
def build_components(d: Doc, ctx: dict):
    if "Desktop/Mini player" in d.comp and "Desktop/Now playing tools" in d.comp:
        return
    S = DeskSpec(d, ctx, DocPage.below(d, dk.COMPONENTS_PAGE))

    def tools(vp):
        sh, rp = vp["Shuffle"] == "On", vp["Repeat"]
        c = comp(d, "Desktop/Now playing tools", layout="h", w=472, h=56, pad=[0, 12, 0, 12], cross="center",
                 main="spaceBetween", fill="Color/surface-container")
        bind_dim(d, c, "cornerRadius", "radius/full")
        s = inst(d, "Toggle button", c, name="Shuffle", Checked=str(sh), Size="Default", Off_style="Standard")
        swap_icon(d, s, "shuffle", filled=sh)
        r = inst(d, "Toggle button", c, name="Repeat", Checked=str(rp != "Off"), Size="Default", Off_style="Standard")
        swap_icon(d, r, "repeat_one" if rp == "One" else "repeat", filled=rp != "Off")
        inst(d, "Heart button", c, name="Heart", Favourite="True")
        for name, lig in (("Queue", "queue_music"), ("Volume", "volume_up")):
            b = inst(d, "Icon button", c, name=name, **IB)
            swap_icon(d, b, lig)
        return c, {}

    if "Desktop/Now playing tools" not in d.comp:
        S.make("Desktop/Now playing tools", "Now Playing tools",
               "Now Playing's tools row on desktop: shuffle, repeat, favourite, the queue and, new on desktop, volume, "
               "spread from edge to edge of a 56 pt pill on the cover scheme's surface container. On toggles square "
               "off to 12 and fill with primary; repeat steps off, all, one. In the two halves the queue button "
               "switches the end half to Up next. The volume button is the player bar's, here because Now Playing "
               "covers the bar; its pop-over opens 8 above the row.",
               "attic_app::screens::now_playing (tools_row)",
               [dict(Shuffle=s, Repeat=r) for s in ("Off", "On") for r in ("Off", "All", "One")], tools, cover=True,
               preview_wrap=1100, ports="ui/expressive/ExpressiveNowPlaying.kt · Tools")

    def mini(vp):
        state, shortcuts = vp["State"], vp["Shortcuts"] == "True"
        empty, playing = state == "Nothing queued", state == "Playing"
        c = comp(d, "Desktop/Mini player", layout="v", w=320, pad=16, gap=0, sizing=("fixed", "hug"),
                 fill="Color/surface-container-high", clip=True)
        bind_dim(d, c, "cornerRadius", "radius/extra-large")
        effect(d, c, "Elevation/Level 2")
        if not empty:
            d.set_mode(c, "Color", "Cover")
        top = frame(d, c, "Song", layout="h", h=96, gap=16, sizing=("fill", "fixed"))
        if empty:
            art = frame(d, top, "Cover", layout="h", w=96, h=96, main="center", cross="center",
                        fill="Color/secondary-container")
            bind_dim(d, art, "cornerRadius", "radius/large-increased")
            tb.mark(d, art, 44, "Color/on-secondary-container")
        else:
            art = inst(d, "Cover", top, name="Cover", Kind="Album", Size="112")
            d.set(art, width=96, height=96)
            bind_dim(d, art, "cornerRadius", "radius/large-increased")
        col = frame(d, top, "Text and controls", layout="v", sizing=("fill", "fill"))
        t = txt(d, col, "Attic" if empty else SONG, "Kit/Sheet header title", "Color/on-surface", "Title", fill=True, lines=1)
        abox = frame(d, col, "Artist box", layout="v", pad=[2, 0, 0, 0], sizing=("fill", "hug"))
        a = txt(d, abox, "Nothing playing" if empty else ARTIST, "Body/Medium", "Color/on-surface-variant", "Artist",
                fill=True, lines=1)
        d.set(spacer(d, col, "Space"), sizingV="fill")
        # The play control is the kit's small one, 36 in its 52 box, so the skip buttons sit 8 from it.
        ctl = frame(d, col, "Controls", layout="h", h=40, gap=0, cross="center", sizing=("fill", "fixed"))
        ib = dict(Style="Tonal", Size="Default", Width="Default", State="Disabled" if empty else "Enabled")
        prev = inst(d, "Icon button", ctl, name="Previous", **ib)
        swap_icon(d, prev, "skip_previous", filled=True)
        play = inst(d, "Play button", ctl, name="Play", Size="Small", Playing=str(playing), Ring="False", Tonal="False")
        nxt = inst(d, "Icon button", ctl, name="Next", **ib)
        swap_icon(d, nxt, "skip_next", filled=True)
        d.set([prev, nxt], width=40, height=40)
        if empty:
            d.set(play, opacity=0.38)
        spacer(d, ctl, "Space before heart", fill_h=True)
        if not empty:
            h = inst(d, "Heart button", ctl, name="Heart", Favourite="True")
            d.set(h, width=40, height=40)
        spacer(d, c, "Gap above progress", h=12)
        seek = frame(d, c, "Progress row", layout="h", h=16, gap=8, cross="center", sizing=("fill", "fixed"))
        el = txt(d, seek, "0:00" if empty else "1:18", "Kit/Figures", "Color/on-surface-variant", "Elapsed")
        pr = d.instance("Progress/Linear", seek, name="Progress")
        d.set(pr, sizingH="fill")
        to = txt(d, seek, "0:00" if empty else "3:52", "Kit/Figures", "Color/on-surface-variant", "Total")
        lay = {"t": t, "a": a, "el": el, "to": to, "pr": pr, "empty": empty}
        if shortcuts:
            spacer(d, c, "Gap above shortcuts", h=14)
            row = frame(d, c, "Album shortcuts", layout="h", gap=8, sizing=("fill", "hug"))
            for i, cov in enumerate(SHORTCUTS):
                cv = inst(d, "Cover", row, name=f"Shortcut {i + 1}", Kind="Album", Size="48")
                d.set(cv, width=51.2, height=51.2)
                bind_dim(d, cv, "cornerRadius", "radius/medium")
                set_cover(d, cv, cov)
        spacer(d, c, "Gap above button", h=12)
        b = inst(d, "Button", c, name="Open Attic", Style="Tonal", Size="Small", Icon="None", State="Enabled", Squared="False")
        setp(d, b, Label="Open Attic")
        d.set(b, sizingH="fill")
        return c, lay

    if "Desktop/Mini player" not in d.comp:
        made = []

        def mini_keep(vp):
            c, lay = mini(vp)
            made.append((c, lay))
            return c, lay

        S.make("Desktop/Mini player", "Menu-bar mini player",
               "The pop-over under Attic's status item in the macOS menu bar, and from the tray icon on Windows and "
               "Linux. It stands in for Android's home-screen widget and takes the large widget's content: the cover "
               "at 96, title over artist, previous, play or pause and next (the widget's 40 pt tonal skip buttons and "
               "36 pt play control), the favourite heart, a progress line with the elapsed time and the length, the "
               "five album shortcuts (the albums played last, topped up with the biggest) and Open Attic. 320 wide, "
               "16 padding, 28 corners, surface container high on the cover's scheme, as the widget takes its "
               "colours. Nothing queued: the mark in the cover slot, Attic and Nothing playing, the controls "
               "disabled, on the app scheme. Shortcuts=False is a library with no albums. A click on the cover or "
               "the titles opens Now Playing in the main window; a shortcut opens its album there.",
               "attic_app::mini_player",
               [dict(State=s, Shortcuts=k) for k in ("True", "False") for s in ("Playing", "Paused", "Nothing queued")],
               mini_keep, props=[("Title", "text", "t", None, None), ("Artist", "text", "a", None, None),
                                 ("Elapsed", "text", "el", None, None), ("Total", "text", "to", None, None)],
               preview_wrap=1100)
        for c, lay in made:
            set_progress(d, lay["pr"], 0 if lay["empty"] else PROGRESS)
    ctx.setdefault("exports", {})
    ctx["exports"].update({"desktop-mini-player": d.comp["Desktop/Mini player"],
                           "desktop-now-playing-tools": d.comp["Desktop/Now playing tools"]})


# ───────────────────────────────────────────────────────────────── shared parts
def cell_frame(d: Doc, parent, pos: str, name: str, fill=HIGHEST) -> int:
    """A group cell drawn in the frame, for a group inside a dialog: surface container highest, the group's outer
    corners 20 and inner ones 4 (List group/Cell has no such surface)."""
    top, bottom = (20 if pos in ("Top", "Single") else 4), (20 if pos in ("Bottom", "Single") else 4)
    return d.frame(parent, name=name, layout="v", fill=fill, clip=True, sizing=("fill", "hug"),
                   cornerRadius=[top, top, bottom, bottom])


def cover_pager(d: Doc, parent, side: float, *, playing=True, peek: float = 72, page_w: float | None = None,
                next_cover: int = 0) -> int:
    """The cover and the middle slice of the next queue entry's cover after it (CoverPager). Paused, both step back
    to 86 % about their own slots and the cover's corners go from 28 to 41."""
    scale = 1.0 if playing else 0.86
    size = round(side * scale, 1)
    off = round((side - size) / 2, 1)
    pw = page_w or side
    row = d.frame(parent, name="Cover pager", w=pw + 8 + peek, h=side)
    if pw == side:
        cv = inst(d, "Cover", row, name="Cover", Kind="Album", Size="208", x=off, y=off)
        d.set(cv, width=size, height=size)
        if playing:
            bind_dim(d, cv, "cornerRadius", "radius/extra-large")
        else:
            d.set(cv, cornerRadius=41)
        set_cover(d, cv, 0)
    else:
        page = d.frame(row, name="Cover", w=pw, h=side, x=0, y=0, clip=True, fill=HIGHEST)
        bind_dim(d, page, "cornerRadius", "radius/extra-large")
        big = max(pw, side)
        cv = inst(d, "Cover", page, name="Cover art", Kind="Album", Size="208", x=round((pw - big) / 2, 1),
                  y=round((side - big) / 2, 1))
        d.set(cv, width=big, height=big, cornerRadius=0)
        set_cover(d, cv, 0)
    nx = d.frame(row, name="Next cover", w=peek, h=size, x=pw + 8, y=off, clip=True, fill=HIGHEST)
    bind_dim(d, nx, "cornerRadius", "radius/large-increased")
    art = inst(d, "Cover", nx, name="Next cover art", Kind="Album", Size="208", x=round((peek - size) / 2, 1), y=0)
    d.set(art, width=size, height=size, cornerRadius=0)
    set_cover(d, art, next_cover)
    return row


def player_column(B, parent, *, x0: float, y: float, inner: float, side: float, lyric: bool, compact: bool,
                  playing=True, mark: float | None = None, shuffle="Off", repeat="Off", inset: float = 24,
                  peek: float = 72, page_w: float | None = None) -> dict:
    """ExpressiveNowPlayingWide's Player: cover pager, title block, seek bar, times, transport and the desktop tools
    row. `inner` is the width of everything but the 24 pt insets; `x0` the column's start edge. `mark` is where a
    Smart transition starts, as a fraction of the song."""
    d = B.d
    col = d.frame(parent, name="Player", layout="v", x=x0, y=y, w=inner + 48, sizing=("fixed", "hug"))
    pbox = d.frame(col, name="Cover pager box", layout="v", pad=[0 if compact else 4, inset, 0, inset], sizing=("fill", "hug"))
    cover_pager(d, pbox, side, playing=playing, peek=peek, page_w=page_w)
    title = inst(d, "Now playing/Title block", col, name="Title block", Lyric=str(lyric))
    d.set(title, sizingH="fill")
    if lyric:
        setp(d, title, Lyric_line="carry what we couldn't say")
    setp(d, title, Title=SONG, Artist=ARTIST)
    if compact:
        d.set(title, paddingTop=16)
    if inner < 400 and "Kit/Player title w75" in d.text_styles:
        # NarrowingText: the title does not fit the 320 pt column at full width, so it is set at width 75.
        d.cmd("style.apply", ids=[d.child(title, "Title")], style=d.text_styles["Kit/Player title w75"])
    out = {"col": col}
    for name, comp_name, pad, vp in (
            ("Seek bar", "Seek bar", [8 if compact else 10, 24, 0, 24], dict(Playing=str(playing))),
            ("Seek times", "Seek times", [0, 24, 0, 24], None),
            ("Transport", "Transport", [12 if compact else 22, 24, 0, 24], dict(Playing=str(playing))),
            ("Tools", "Desktop/Now playing tools", [12 if compact else 20, 24, 8 if compact else 24, 24],
             dict(Shuffle=shuffle, Repeat=repeat))):
        box = d.frame(col, name=f"{name} box", layout="v", pad=pad, sizing=("fill", "hug"))
        i = inst(d, comp_name, box, name=name, **(vp or {}))
        d.set(i, sizingH="fill")
        out[name] = i
        if name == "Seek bar":
            set_progress(d, i, PROGRESS)
            if mark is not None:
                # SeekBar's mark at the handle's own mapping. The component's dot sits where its 363 pt variant has
                # it, and a layer inside an instance can't be moved, so the dot is drawn here.
                m = d.ellipse(box, name="Smart transition mark", w=4, h=4, fill="Color/on-surface-variant")
                d.set(m, absolute=True, x=24 + 10 + (inner - 20) * mark - 2, y=pad[0] + 20)
    return out


def queue_list(B, parent, w: float, *, rows=None, total: int | None = None, hover: int | None = None,
               drag: tuple[int, int] | None = None, smart=(), empty=False, tooltip=True, playing=True):
    """ExpressiveQueue's QueueList in a column `w` wide: Now playing, then Up next with Clear and the rows with their
    drag handles. `hover` is the row under the pointer (its state layer and the remove button desktop shows on
    hover); `drag` is (row, slot): that row lifted and held over the slot it would drop into; `smart` are the rows
    smart shuffle added, which carry the mark before the handle."""
    d = B.d
    rows = list(sp.QUEUE if rows is None else rows)
    lab = d.instance("List label", parent, name="Now playing label")
    d.set(lab, sizingH="fill")
    setp(d, lab, Label="Now playing")
    box = d.frame(parent, name="Now playing group", layout="v", pad=[0, 16, 0, 16], sizing=("fill", "hug"))

    def cell(holder, pos, title, artist, cov, state="Default", handle=True):
        c = inst(d, "List group/Cell", holder, name=f"{title} cell", Position=pos, Surface="Default")
        d.set(c, sizingH="fill")
        r = d.child(c, "Row")
        d.set(r, name=title)
        setp(d, r, Lead="Cover", State=state)
        setp(d, r, Title=title, Subtitle=artist)
        if handle:
            setp(d, r, Trailing=d.comp["List row/Drag handle"])
        set_cover(d, r, cov)
        return c

    cell(box, "Single", SONG, ARTIST, 0, state="Current playing" if playing else "Current paused", handle=False)
    if empty:
        spacer(d, parent, "Empty item top", h=48)
        es = inst(d, "Empty state", parent, name="Nothing up next", Art="Clover")
        d.set(es, sizingH="fill")
        setp(d, es, Title="Nothing up next", Show_body=False, Icon=d.comp["Icon/queue_music"])
        return None
    head = d.frame(parent, name="Up next heading", layout="h", pad=[0, 20, 0, 0], cross="max", sizing=("fill", "hug"))
    ul = d.instance("List label", head, name="Up next label")
    d.set(ul, sizingH="fill")
    setp(d, ul, Label=f"Up next, {total or len(rows)} songs")
    cl = inst(d, "Button", head, name="Clear", Style="Text", Size="Small", Icon="None", State="Enabled", Squared="False")
    setp(d, cl, Label="Clear")
    grp = d.frame(parent, name="Up next", layout="v", gap=2, pad=[0, 16, 0, 16], sizing=("fill", "hug"))
    order = list(range(len(rows)))
    held = None
    if drag:
        held = order.pop(drag[0])
        order.insert(drag[1], None)                       # the slot the others have opened for it
    rw, end = w - 32, w - 16                              # a row's width and its end edge in the group
    for n, i in enumerate(order):
        pos = "Top" if n == 0 else ("Bottom" if n == len(order) - 1 else "Middle")
        if i is None:
            d.frame(grp, name="Slot for the dragged row", h=64, sizing=("fill", "fixed"))
            continue
        cell(grp, pos, *rows[i])
        if i in smart:
            ic = d.icon(grp, "sensors", size=20, color="Color/primary", name="Smart pick mark")
            d.set(ic, absolute=True, x=end - 4 - 48 - 40 - 20, y=n * 66 + 22)
    if hover is not None:
        n = order.index(hover)
        top, bottom = (20 if n == 0 else 4), (20 if n == len(order) - 1 else 4)
        st = inst(d, "Desktop/State layer", grp, name="State · Hovered", State="Hovered")
        d.set(st, absolute=True, x=16, y=n * 66, width=rw, height=64, cornerRadius=[top, top, bottom, bottom])
        rm = inst(d, "Icon button", grp, name="Remove from queue", **IB)
        swap_icon(d, rm, "close")
        d.set(rm, absolute=True, x=end - 4 - 48 - 44, y=n * 66 + 8)
        bs = inst(d, "Desktop/State layer", grp, name="State · Hovered, remove", State="Hovered")
        d.set(bs, absolute=True, x=end - 4 - 48 - 40, y=n * 66 + 12, width=40, height=40, cornerRadius=20)
        if tooltip:
            tip = d.instance("Desktop/Tooltip", grp, name="Tooltip · Remove from queue")
            setp(d, tip, Label="Remove from queue ⌫")
            d.set(tip, absolute=True, x=end - 4 - 48 - 20 - round(d.get(tip)["width"] / 2), y=n * 66 + 12 + 40 + 8)
        p = d.instance("Desktop/Pointer", grp, name="Pointer")
        d.set(p, absolute=True, x=end - 4 - 48 - 12, y=n * 66 + 40)
    if drag:
        n = drag[1]
        c = cell(grp, "Single", *rows[held])
        setp(d, d.child(c, rows[held][0]), Lead="Cover", State="Lifted")
        setp(d, d.child(c, rows[held][0]), Title=rows[held][0], Subtitle=rows[held][1],
             Trailing=d.comp["List row/Drag handle"])
        d.set(c, absolute=True, x=16, y=n * 66 - 14, width=rw)
        effect(d, c, "Elevation/Level 3")
        p = d.instance("Desktop/Pointer", grp, name="Pointer")
        d.set(p, absolute=True, x=end - 4 - 26, y=n * 66 - 14 + 30)
    return grp


def lyric_lines(B, parent, *, w: float, anchor: float, height: float, x: float = 0):
    return tb.lyric_lines(B, parent, w=w, anchor=anchor, height=height, x=x)


def plain_lyrics(B, parent, *, w: float, x: float, y: float = 22):
    """PlainLyrics: the paragraphs in the lyric line style, 28 under each."""
    d = B.d
    col = d.frame(parent, name="Lyrics text", layout="v", w=w, x=x, y=y, sizing=("fixed", "hug"))
    paras, cur = [], []
    for line in sp.LYRICS[1:]:
        if line == "♪":
            paras.append(cur)
            cur = []
        else:
            cur.append(line)
    paras.append(cur)
    for i, p in enumerate(paras):
        box = d.frame(col, name=f"Paragraph {i + 1}", layout="v", pad=[0, 0, 28, 0], sizing=("fill", "hug"))
        t = txt(d, box, "\n".join(p), "Kit/Lyric line", "Color/on-surface", "Paragraph text", fill=True)
        d.set(t, textAutoResize="height")
    return col


def no_lyrics(B, parent, *, w: float, x: float, state: str, y: float = 120):
    """NoLyrics, 120 down: the clover, the sentence for the state, and the download action or the loading indicator.
    The sentence says "this computer" on desktop (desktop_lyrics_not_downloaded)."""
    d = B.d
    e = inst(d, "Lyrics/Empty", parent, name="No lyrics", State=state, x=x, y=y)
    d.set(e, width=w)
    if state in ("Not downloaded", "Downloading"):
        d.override(e, "Note", characters="Download once and they stay on this computer.")
    return e


# ───────────────────────────────────────────────────────────────── Now Playing
def np_size(s: Window) -> tuple[bool, float, float, float]:
    """(compact, cover side, the column's inner width, the column's start edge) by the rule of DESIGN.md › Now
    Playing › The player's size rule."""
    half = s.W / 2
    compact = s.H < 840
    fixed = 313 if compact else 393
    room = s.H - STRIP - 64 - fixed
    side = float(min(int(room // 8) * 8, 440, half - 128))
    inner = max(side + 80, 320)
    return compact, side, inner, round((half - inner - 48) / 2)


def np_header(B, s: Window, width: float, x: float = 0, *, context=ALBUM, icon="album", pill: str | None = None) -> int:
    d = B.d
    hd = inst(d, "Now playing header", s.f, name="Header", x=x, y=STRIP)
    d.set(hd, width=width)
    setp(d, hd, Context=context)
    if icon != "album":
        setp(d, hd, Context_icon=d.comp[f"Icon/{icon}"])
        ic = d.child(hd, "Context icon")
        d.set(ic, width=18, height=18)
        d.set(d.child(ic, "Glyph"), fill=V("Color/primary"))
    if pill:
        setp(d, hd, Show_equaliser=True)
        if pill != "Song":
            setp(d, d.child(hd, "Equaliser indicator"), Scope=pill)
    B.links.append((s.key, d.child(hd, "Close"), None, "back"))
    return hd


def now_playing(B, s: Window, panel: str = "Up next", *, playing=True, pill=None, mark=None, context=ALBUM, icon="album",
                shuffle="Off", repeat="Off", rows=None, total=None, bars=True) -> dict:
    """Now Playing in two halves: the player at the start, the switch and the queue or the lyrics at the end."""
    d = B.d
    d.set_mode(s.f, "Color", "Cover")
    half = s.W / 2
    compact, side, inner, x0 = np_size(s)
    hd = np_header(B, s, half, context=context, icon=icon, pill=pill)
    out = player_column(B, s.f, x0=x0, y=STRIP + 64, inner=inner, side=side, lyric=not compact and panel == "Up next",
                        compact=compact, playing=playing, mark=mark, shuffle=shuffle, repeat=repeat)
    pane = d.frame(s.f, name="Side panel", layout="v", x=half, y=STRIP, w=half - dk.EXTRA, h=s.H - STRIP, clip=True,
                   sizing=("fixed", "fixed"))
    top = d.frame(pane, name="Switch row", layout="h", pad=[8, 16, 8, 16], cross="center", sizing=("fill", "hug"))
    inst(d, "Now playing/Side panel", top, name="Side panel switch", Selected=panel)
    spacer(d, top, "Space", w=1, h=1, fill_h=True)
    if panel == "Up next":
        queue_list(B, pane, half - dk.EXTRA, rows=rows, total=total, playing=playing)
    else:
        op = inst(d, "Icon button", top, name="Open lyrics full screen", **IB)
        swap_icon(d, op, "open_in_full")
        view = d.frame(pane, name="Lyrics", clip=True, sizing=("fill", "fill"))
        ph = s.H - STRIP - 64
        lyric_lines(B, view, w=half - dk.EXTRA - 48, x=24, anchor=round(ph / 3), height=ph)
    if bars:
        s.bars()
    out.update(header=hd, pane=pane, half=half, side=side, inner=inner, x0=x0, compact=compact)
    return out


def build_now_playing(B):
    d = B.d
    fr = Frames(d, B.ctx, "Now Playing", "now_playing", spec="Now Playing",
                note="Now Playing covers the window on the cover's scheme (Color mode Cover); the title strip stays above "
                     "it. The player is in the start half, its cover sized from the window's height (392, 232 and 440 at "
                     "the three sizes) with a slice of the next cover after it, which is a button here since desktop has "
                     "no swipe. The end half switches between Up next and Lyrics. A window under 840 tall leaves out the "
                     "line being sung and tightens the gaps. A window taller than wide gets the phone's column.")
    for size in ("default", "minimum", "wide"):
        s = Window(B, fr, f"now_playing_up_next_{size}", "Now Playing, Up next", size, NPW)
        now_playing(B, s, "Up next")
        if size == "minimum":
            s.notes.append("The column is as wide as the transport (320), wider than the cover and the next cover's "
                           "slice (312), so the cover starts at the column's start, in line with the title.")
        if size == "wide":
            s.notes.append("At 1000 tall the line being sung sits over the title, because the end half shows Up next.")
        s.done()
    for size in ("default", "minimum"):
        s = Window(B, fr, f"now_playing_lyrics_{size}", "Now Playing, Lyrics", size, NPW)
        now_playing(B, s, "Lyrics")
        s.notes.append("The end half shows the synced lyrics, the line being sung a third of the way down. The button at "
                       "the end of the switch row opens them full window. The words are the demo library's.")
        s.done()

    s = Window(B, fr, "now_playing_paused_default", "Now Playing, paused", "default", NPW)
    now_playing(B, s, "Up next", playing=False)
    s.notes.append("Paused: the cover and the next cover's slice step back to 86 % (337 of 392) and the cover's corners "
                   "go from 28 to 41, the play control widens to 152 and goes round, and the seek wave lies flat.")
    s.done()

    s = Window(B, fr, "now_playing_equaliser_mark_default", "Now Playing, equaliser pill and Smart transition mark",
               "default", NPW)
    now_playing(B, s, "Up next", pill="Song", mark=219 / 232)
    s.notes += ["The pill in the header shows while the equaliser is on and the song plays with its own setting; it "
                "opens the equaliser dialog.",
                "The dot near the end of the seek bar is where the Smart transition into the next song starts "
                "(3:39 of 3:52), drawn on the rest of the track at the handle's own mapping."]
    s.done()

    s = Window(B, fr, "now_playing_menu_default", "Now Playing, menu open", "default",
               SRC + "ExpressiveSheets.kt · ExpressiveTrackMenu (opened from Now Playing)")
    np = now_playing(B, s, "Up next")
    half = np["half"]
    s.state("Pressed", x=half - 52, y=STRIP + 12, w=40, h=40, radius=20)
    items = [dict(label="Sleep timer", icon="bedtime", shortcut="23 min left", filled=True, tint=True),
             dict(label="Equaliser", icon="equalizer", shortcut="Bass boost", tint=True, state="Hovered"), "-",
             dict(label="Start radio", icon="sensors"), dict(label="Play next", icon="playlist_play"),
             dict(label="Add to queue", icon="queue_music"), "-",
             dict(label="Remove from favourites", icon="favorite", filled=True, tint=True),
             dict(label="Add to playlist", icon="playlist_add"), dict(label="Language: English", icon="language"), "-",
             dict(label="Go to album", icon="album", shortcut=ALBUM), dict(label="Go to artist", icon="person", shortcut=ARTIST),
             dict(label="Share", icon="share")]
    m = menu(B, s, items, x=half - 12 - 300, y=STRIP + 52, w=300)
    s.pointer(half - 12 - 300 + 150, STRIP + 52 + 8 + 40 + 22)
    s.notes += ["Android's track menu sheet is a menu on desktop, under the More button, on the cover's scheme. Opened "
                "from Now Playing it starts with Sleep timer and Equaliser; a row's second line on Android is the "
                "text at the item's end here: the time left and the preset that is playing.",
                "A running timer fills the moon and draws it in primary, as the equaliser glyph is while it is on."]
    s.done()

    s = Window(B, fr, "now_playing_radio_default", "Now Playing, radio", "default", NPW)
    now_playing(B, s, "Up next", context="Radio · Lights Over the Water", icon="sensors", rows=sp.RADIO, total=len(sp.RADIO))
    s.notes.append("Radio: the context reads Radio and the song it started from, with the radio glyph. The queue keeps ten "
                   "songs up next and adds to its end as songs play; Clear stops the radio.")
    s.done()

    # A window taller than wide: the phone's page in a centred 576 pt column.
    tk.SIZES[TALL] = TALL_SIZE
    s = Window(B, fr, "now_playing_column_tall", "Now Playing, column", TALL, NP)
    d.set_mode(s.f, "Color", "Cover")
    inner = 576 - 48
    x0 = round((s.W - 576) / 2)
    np_header(B, s, 576, x0)
    pl = player_column(B, s.f, x0=x0, y=STRIP + 64, inner=inner, side=480, lyric=True, compact=False, inset=20, peek=40,
                       page_w=488)
    below = d.frame(s.f, name="Below the player", layout="v", x=x0, y=STRIP + 64 + d.get(pl["col"])["height"], w=576,
                    gap=12, pad=[0, 16, 0, 16], sizing=("fixed", "hug"))
    lc = inst(d, "Lyrics/Card", below, name="Lyrics card", State="Synced")
    d.set(lc, sizingH="fill")
    s.bars()
    s.notes.append("A window taller than it is wide gets the phone's page in a centred column 576 wide: the cover's page "
                   "is 488 by 480, 20 in, with the next cover's 40 pt slice after it. The lyrics card, About the artist "
                   "and Credits follow as the page scrolls; the two halves have none of them.")
    s.done()
    fr.close()


def menu(B, s: Window, items: list, *, x: float, y: float, w: float = 280) -> int:
    """Window.menu on the cover's scheme, then the glyphs that are on drawn in primary (`tint`)."""
    d = B.d
    m = s.menu(items, x=x, y=y, w=w, cover=True)
    for it in items:
        if it != "-" and it.get("tint"):
            row = d.child(m, it["label"])
            d.set(d.child(d.child(row, "Icon"), "Glyph"), fill=V("Color/primary"))
    return m


# ───────────────────────────────────────────────────────────────── player bar
def build_player_bar(B):
    d = B.d
    fr = Frames(d, B.ctx, "Player bar", "player_bar", spec="Player bar",
                note="The player bar over Home: 80 tall on the cover scheme's surface container, from the rail to the "
                     "window's end edge. Its buttons take the hover layer on their 40 pt circles and show a tooltip "
                     "with the shortcut. The volume button opens the pop-over above the bar. Paused, the play control "
                     "is round and the progress wave lies flat.")

    def home(key, screen, state="Playing"):
        s = Window(B, fr, key, screen, "default", BAR)
        col = s.content()
        B.root_bar(col, "Attic")
        tb.home_content(B, s, col, full=False)
        s.shell(state=state)
        return s

    s = home("player_bar_tooltip_default", "Player bar, pointer on Next")
    bar_y = s.H - dk.BAR_H
    controls = tb.controls_width(s.cw)
    cx = s.x0 + s.cw / 2 + 56                       # the Next button's centre: 48 play, 8, 48 slot
    s.state("Hovered", x=cx - 20, y=bar_y + 12, w=40, h=40, radius=20)
    tip = s.tooltip("Next ⌘→", x=cx, y=bar_y - 28)
    d.set(tip, y=bar_y + 12 - 8 - d.get(tip)["height"])
    s.pointer(cx + 8, bar_y + 38)
    s.notes.append("The tooltip sits 8 above the button, because there is no room under it at the window's foot. The "
                   f"centre group is {int(controls)} wide here (36 % of the 1184 pt bar).")
    s.done()

    s = home("player_bar_volume_default", "Player bar, volume open")
    vx = s.W - 16 - 48                              # the volume button's slot
    s.state("Pressed", x=vx + 4, y=bar_y + 20, w=40, h=40, radius=20)
    pop = inst(d, "Desktop/Volume pop-over", s.f, name="Volume pop-over", State="Default", x=vx, y=0)
    d.set(pop, y=bar_y - 8 - d.get(pop)["height"])
    s.pointer(vx + 22, bar_y - 8 - 60)
    s.notes.append("The pop-over is centred on the volume button, its bottom edge 8 above the bar, on the cover's scheme. "
                   "The button keeps the pressed layer while it is open. The wheel over the button or the pop-over "
                   "changes the volume by 5 %.")
    s.done()

    s = home("player_bar_paused_default", "Player bar, paused", state="Paused")
    s.notes.append("Paused: the play control is round and the progress wave is flat. The queue is put back at launch "
                   "without playing, so this is how the bar looks when the app opens.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── queue
def queue_overlay(B, s: Window, **kw):
    """The queue as its own full-window overlay: the bar and the list in a centred column at most 720 wide."""
    d = B.d
    d.set_mode(s.f, "Color", "Cover")
    w = min(720, s.W)
    x = round((s.W - w) / 2)
    bar = d.instance("Queue bar", s.f, name="Queue bar", x=x, y=STRIP)
    d.set(bar, width=w)
    setp(d, bar, Context=ALBUM)
    B.links.append((s.key, d.child(bar, "Close"), None, "back"))
    lst = d.frame(s.f, name="List", layout="v", x=x, y=STRIP + 64, w=w, h=s.H - STRIP - 64, clip=True,
                  sizing=("fixed", "fixed"))
    g = queue_list(B, lst, w, **kw)
    s.bars()
    return lst, g


def build_queue(B):
    d = B.d
    fr = Frames(d, B.ctx, "Queue", "queue", spec="Queue",
                note="The queue as its own overlay, from the player bar's queue button or ⇧⌘U: the bar and the list in a "
                     "centred column 720 wide, on the cover's scheme. A click on a row jumps to it. Android swipes a row "
                     "away; here a remove button shows on the row under the pointer, Delete removes the focused row, and "
                     "the context menu has Remove from queue. A row drags by its handle or by itself.")
    for size in ("default", "minimum"):
        s = Window(B, fr, f"queue_{size}", "Queue", size, QS)
        queue_overlay(B, s, smart=(7, 8) if size == "default" else ())
        if size == "default":
            s.notes.append("Glasshouse and Neon Peaches carry the smart-pick mark (the radio glyph in primary, before the "
                           "remove button's slot and the handle): smart shuffle added them from outside the album.")
        s.done()

    s = Window(B, fr, "queue_hover_default", "Queue, a row hovered", "default", QS)
    queue_overlay(B, s, hover=2)
    s.notes.append("The row under the pointer takes the hover layer and shows the remove button in the slot before its "
                   "handle; the slot is always laid out, so the title does not shift. Tooltip: Remove from queue and "
                   "the key that does the same.")
    s.done()

    s = Window(B, fr, "queue_drag_default", "Queue, a row being dragged", "default", QS)
    queue_overlay(B, s, drag=(3, 1))
    s.notes.append("Salt in the Radio is held over the second place: all four corners 20, surface container highest, "
                   "Elevation level 3. The other rows have made room for it; releasing drops it there, Esc puts it back.")
    s.done()

    s = Window(B, fr, "queue_empty_default", "Queue, nothing up next", "default", QS)
    queue_overlay(B, s, empty=True)
    s.notes.append("Nothing up next: the clover with the queue glyph and the title alone, 48 under the playing row.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── lyrics
def lyrics_overlay(B, s: Window, kind: str):
    """Full-window lyrics: the 360 pt start pane holding one card, and the words in the rest (LyricsBeside)."""
    d = B.d
    d.set_mode(s.f, "Color", "Cover")
    top = STRIP + 8
    card_w = 360 - dk.MARGIN - 8
    card = d.frame(s.f, name="Player pane", layout="v", x=dk.MARGIN, y=top, w=card_w, h=s.H - top - 8, pad=16,
                   fill="Color/surface-container", clip=True, sizing=("fixed", "fixed"))
    bind_dim(d, card, "cornerRadius", "radius/extra-large")
    side = float(max(96, min(card_w - 32, s.H - 359)))
    close = inst(d, "Icon button", card, name="Close", **IB)
    swap_icon(d, close, "keyboard_arrow_down")
    B.links.append((s.key, close, None, "back"))
    spacer(d, card, "Close spacing", w=1, h=4)
    cbox = d.frame(card, name="Cover box", layout="h", main="center", sizing=("fill", "hug"))
    cv = inst(d, "Cover", cbox, name="Cover", Kind="Album", Size="208")
    d.set(cv, width=side, height=side)
    bind_dim(d, cv, "cornerRadius", "radius/extra-large")
    set_cover(d, cv, 0)
    titles = d.frame(card, name="Titles", layout="v", pad=[16, 0, 0, 0], sizing=("fill", "hug"))
    txt(d, titles, SONG, "Title/Large Emphasized", "Color/on-surface", "Title", fill=True, lines=1)
    txt(d, titles, ARTIST, "Body/Large", "Color/on-surface-variant", "Artist", fill=True, lines=1)
    spacer(d, card, "Seek spacing", w=1, h=8)
    sk = inst(d, "Seek bar", card, name="Seek bar", Playing="True")
    d.set(sk, sizingH="fill")
    set_progress(d, sk, PROGRESS)
    st = d.instance("Seek times", card, name="Seek times")
    d.set(st, sizingH="fill")
    spacer(d, card, "Transport spacing", w=1, h=16)
    tr = inst(d, "Transport", card, name="Transport", Playing="True")
    d.set(tr, sizingH="fill")
    x0 = 360
    vh = s.H - top
    view = d.frame(s.f, name="Lyrics", x=x0, y=top, w=s.W - x0, h=vh, clip=True)
    cw = min(688, s.W - x0)
    cx = round((s.W - x0 - cw) / 2)
    if kind == "synced":
        lyric_lines(B, view, w=cw - 48, x=cx + 24, anchor=round(vh / 3), height=vh)
    elif kind == "plain":
        plain_lyrics(B, view, w=cw - 48, x=cx + 24)
    else:
        no_lyrics(B, view, w=cw, x=cx, state=kind)
    s.bars()


def build_lyrics(B):
    fr = Frames(B.d, B.ctx, "Lyrics", "lyrics", spec="Lyrics",
                note="Full-window lyrics, from the player bar's lyrics button, ⇧⌘L or the button in Now Playing's end "
                     "half: a 360 pt start pane with one card (close, the cover, title, artist, seek bar, previous, play "
                     "or pause and next) and the words in the rest, in a column at most 640 wide. A click on a synced "
                     "line seeks to it. With nothing saved, the download action for this one song.")
    for size in ("default", "minimum"):
        s = Window(B, fr, f"lyrics_synced_{size}", "Lyrics, synced", size, LS)
        lyrics_overlay(B, s, "synced")
        s.notes.append("The line being sung sits a third of the way down. The words are the demo library's, written for "
                       "the store shots." + (" At 640 tall the cover is 281, so the transport ends 16 above the card's "
                                             "foot." if size == "minimum" else ""))
        s.done()
    for key, kind, screen, note in (
            ("lyrics_plain_default", "plain", "Lyrics, plain text",
             "Lyrics saved without timing: paragraphs in the lyric line style, 28 apart, nothing highlighted and no "
             "auto-scroll. The text can be selected."),
            ("lyrics_none_default", "Not downloaded", "Lyrics, none",
             "Nothing saved for this song: the clover, the sentence (this computer, where Android says this phone) and "
             "Download lyrics, filled the first time. Download all is in Settings › Lyrics."),
            ("lyrics_downloading_default", "Downloading", "Lyrics, downloading",
             "While the lookup runs the loading indicator takes the button's place.")):
        s = Window(B, fr, key, screen, "default", LS)
        lyrics_overlay(B, s, kind)
        s.notes.append(note)
        s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── equaliser
def chips_for(curve: str) -> list[tuple[str, str, bool]]:
    row = []
    if curve == "Custom":
        row += [("Custom", "Preset", True), ("Save as preset", "Save action", False)]
    row += [(n, "Saved preset" if n == curve else "Preset", n == curve) for n in eq.SAVED]
    row += [(n, "Preset", n == curve) for n in eq.BUILT_IN]
    return row


def editor_cell(B, group: int, curve: str = "Bass boost", *, on=True, fill=HIGHEST) -> int:
    """EqualiserEditor as the group's second cell at the group's width: the preset chips in a row that scrolls
    sideways, then the band graph drawn at that width (tablet.band_graph)."""
    d = B.d
    cell = d.frame(group, name="Editor cell", layout="v", pad=[12, 0, 12, 0], clip=True, sizing=("fill", "hug"),
                   fill=fill, cornerRadius=[4, 4, 20, 20])
    strip = d.frame(cell, name="Preset chips", h=32, clip=True)
    d.set(strip, sizingH="fill")
    row = d.frame(strip, name="Chip row", layout="h", gap=8, pad=[0, 12, 0, 12], sizing=("hug", "hug"), x=0, y=0)
    made, chosen = [], 0
    for label, kind, sel in chips_for(curve):
        ch = inst(d, "Equaliser/Preset chip", row, name=f"Chip {label}", Kind=kind, Selected=str(sel),
                  Equaliser="Off" if sel and not on else "On")
        setp(d, ch, Label=label)
        made.append(ch)
        chosen = len(made) - 1 if sel else chosen
    if chosen >= 2:
        d.set(row, x=-round(min(d.get(made[chosen - 1])["x"] - 8, d.get(row)["width"] - d.get(strip)["width"])))
    if not on:
        d.set(row, opacity=0.5)
    g = tb.band_graph(d, cell, d.get(cell)["width"], curve)
    if not on:
        # Off: the bars lose the accent, the response is hidden and the labels are at 60 %.
        for name in ("Response fill", "Response curve"):
            d.set(d.find(g, name=name, limit=2), visible=False)
        bars = d.find(g, name="Bands", limit=1)[0]
        d.set([k["id"] for k in d.get(bars, depth=1)["children"]], fill=V("Color/outline"))
        d.set(d.find(g, name="Axis labels", limit=1) + d.find(g, name="Frequency labels", limit=1), opacity=0.6)
    return cell


def equaliser_dialog(B, s: Window, *, scope="Default", curve="Bass boost", on=True, tail="Default") -> int:
    """ExpressiveEqualiserSheet as a dialog 720 wide: the title row with the switch and close, the scope cell and
    the editor as one group on surface container highest, then the actions."""
    d, ctx = B.d, B.ctx
    dlg = s.dialog(None, w=720, cover=True, gap=0, name="Equaliser dialog")
    row = d.frame(dlg, name="Title row", layout="h", h=40, gap=8, cross="center", sizing=("fill", "fixed"))
    txt(d, row, "Equaliser", "Headline/Small Emphasized", "Color/on-surface", "Title", fill=True, lines=1)
    inst(d, "Switch", row, name="Switch", Checked=str(on))
    close = inst(d, "Icon button", row, name="Close", **IB)
    swap_icon(d, close, "close")
    if on:
        spacer(d, dlg, "Gap under the title", h=12)
    else:
        nb = d.frame(dlg, name="Off line box", layout="v", pad=[2, 0, 16, 0], sizing=("fill", "hug"))
        n = txt(d, nb, eq.S["off_note"], "Body/Medium", "Color/on-surface-variant", "Off line", fill=True)
        d.set(n, textAutoResize="height")
    g = d.frame(dlg, name="Setting group", layout="v", gap=2, sizing=("fill", "hug"))
    sc = cell_frame(d, g, "Top", "Scope cell")
    row = inst(d, "Equaliser/Scope cell", sc, name="Scope", Scope=scope)
    d.set(row, sizingH="fill")
    setp(d, row, Subtitle={"Default": eq.S["scope_default_body"], "Album": ALBUM, "Song": SONG}[scope])
    editor_cell(B, g, curve, on=on)
    a = inst(d, "Equaliser/Actions", dlg, name="Actions", Playing_with=tail)
    d.set(a, sizingH="fill")
    d.set(a, padding=[16, 0, 0, 0])
    # The dialog is placed for its taller, off height and keeps that top edge, so the switch does not move when the
    # Off line appears: on, it ends 26 higher.
    h = d.get(dlg)["height"] + (26 if on else 0)
    d.set(dlg, y=round(STRIP / 2 + (s.H - h) / 2))
    return dlg


def equaliser_page(B, s: Window):
    """Settings › Playback › Equaliser (ExpressiveEqualiserPage), without the phone equaliser row."""
    d, ctx = B.d, B.ctx
    col = s.content()
    bar = inst(d, "Top app bar/Detail", col, name="App bar", Surface="Plain")
    setp(d, bar, Show_action=False)
    d.set(d.child(bar, "Title"), visible=False)
    tb.stretch(d, bar, None, "Status bar inset", "Bar")
    d.set(d.child(bar, "Status bar inset"), height=STRIP)
    B.links.append((s.key, d.child(bar, "Back"), f"settings_{s.size}", "back"))
    holder = d.frame(col, name="Equaliser column", layout="h", main="center", sizing=("fill", "hug"))
    lst = d.frame(holder, name="Equaliser list", layout="v", w=min(s.inner, 720 + 32), sizing=("fixed", "hug"))
    box = d.frame(lst, name="Large title", layout="v", pad=[8, 16, 20, 16], sizing=("fill", "hug"))
    txt(d, box, "Equaliser", "Kit/Root title", "Color/on-surface", "Title", fill=True)

    def group(name):
        return d.frame(lst, name=name, layout="v", gap=2, pad=[0, 16, 0, 16], sizing=("fill", "hug"))

    def section(label):
        sec = inst(d, "Settings section", lst, name=f"Section {label}")
        setp(d, sec, Label=label)
        tb.fill_w(d, sec)

    eq.setting_row(d, ctx, group("Use equaliser group"), "Single", "Use equaliser", title=eq.S["use"], icon="equalizer",
                   trailing="Switch on")
    section(eq.S["default"])
    g = group("Setting group")
    eq.scope_row(d, ctx, g, "Default", "Default")
    editor_cell(B, g, "Bass boost", fill="Color/surface-container")
    for label, kind, rows in ((eq.S["own_albums"], "Album", eq.OWN_ALBUMS), (eq.S["own_songs"], "Song", eq.OWN_SONGS)):
        section(label)
        g = group(f"{kind}s group")
        for i, (title, artist, cover, preset) in enumerate(rows):
            pos = "Top" if i == 0 else "Bottom" if i == len(rows) - 1 else "Middle"
            _, row = eq.cell(d, ctx, g, pos, "Default", eq.variant(ctx, "Equaliser/Own setting row", Kind=kind), title)
            setp(d, row, Title=title, Subtitle=artist)
            setp(d, d.child(row, "Preset"), Count=preset)
            set_cover(d, row, cover)
    s.shell()


def build_equaliser(B):
    d = B.d
    fr = Frames(d, B.ctx, "Equaliser", "equaliser", spec="Equaliser",
                note="The equaliser for the song that is playing is a dialog 720 wide on desktop, where Android has a "
                     "sheet: over Now Playing it is on the cover's scheme. Its two cells are surface container highest. "
                     "The plot is 632 wide, the bands 63.2 apart. A band drags vertically, the wheel moves it 1 dB, a "
                     "double click sets it to 0. Settings › Playback › Equaliser holds the default and the songs and "
                     "albums with their own setting.")

    def over(key, screen, size="default", source=EQS):
        s = Window(B, fr, key, screen, size, source)
        now_playing(B, s, "Up next", bars=False)
        B.links = [l for l in B.links if l[0] != s.key]          # the player's buttons are under the scrim
        return s

    for size in ("default", "minimum"):
        s = over(f"equaliser_dialog_{size}", "Equaliser dialog", size)
        equaliser_dialog(B, s)
        s.bars()
        s.notes.append("The song plays with the default, Bass boost: the scope cell reads For all songs and the actions "
                       "are Save for this song and Save for this album. Esc, the close button or a click on the scrim "
                       "closes it; every change is heard at once.")
        s.done()

    s = over("equaliser_song_default", "Equaliser dialog, this song's own setting")
    equaliser_dialog(B, s, scope="Song", curve="Custom", tail="Song")
    s.bars()
    s.notes.append("The song has its own setting: the scope cell is primary container with its lead squared off and "
                   "filled, the bands match no preset so Custom and Save as preset lead the chips, and the one action "
                   "is Use default, which removes the song's setting.")
    s.done()

    s = over("equaliser_save_preset_default", "Equaliser, save preset dialog")
    equaliser_dialog(B, s, scope="Song", curve="Custom", tail="Song")
    dlg = s.dialog("Save as preset", w=400, cover=True, name="Save preset dialog")
    tf = inst(d, "Text field", dlg, name="Preset name", State="Empty")
    setp(d, tf, Label="Preset name")
    d.set(tf, sizingH="fill")
    s.dialog_actions(dlg, ("Cancel", "Text"), ("Save", "Text"), enabled=False)
    s.centre(dlg)
    s.bars()
    s.notes.append("Save as preset opens a 400 pt dialog over the equaliser, its field focused and empty. Save waits for "
                   "a name no other preset has; a taken name says so under the field.")
    s.done()

    s = over("equaliser_off_default", "Equaliser dialog, off")
    equaliser_dialog(B, s, on=False)
    s.bars()
    s.notes.append("Off: the line under the title says how it comes back on, the chosen chip is tonal and the row at "
                   "50 %, the bars lose the accent and the response is hidden. The dialog keeps its top edge and grows "
                   "26 at its foot. Every control still works and turns the equaliser on.")
    s.done()

    for size in ("default", "minimum"):
        s = Window(B, fr, f"equaliser_page_{size}", "Equaliser page", size, EQP)
        equaliser_page(B, s)
        s.notes.append("Settings › Playback › Equaliser: Use equaliser, the default's scope cell and editor, then the "
                       "albums and songs with their own setting, each ending in the preset it is and the button that "
                       "removes it. The column's rows are 720 wide and the plot 680. Android's Phone equaliser row is "
                       "left out: a computer has no such panel.")
        s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── sleep timer
CHOICES = ("15 minutes", "30 minutes", "45 minutes", "1 hour", "End of this song", "Off")


def sleep_dialog(B, s: Window, chosen: str, summary: str | None) -> int:
    d = B.d
    dlg = s.dialog("Sleep timer", w=400, cover=True, gap=0, name="Sleep timer dialog")
    sb_ = d.frame(dlg, name="Summary box", layout="v", h=40, pad=[4, 0, 16, 0], sizing=("fill", "fixed"))
    if summary:
        txt(d, sb_, summary, "Body/Medium", "Color/on-surface-variant", "Summary", fill=True, lines=1)
    g = d.frame(dlg, name="Choices", layout="v", gap=2, sizing=("fill", "hug"))
    for i, label in enumerate(CHOICES):
        pos = "Top" if i == 0 else "Bottom" if i == len(CHOICES) - 1 else "Middle"
        sel = label == chosen
        c = cell_frame(d, g, pos, f"Choice {label} cell")
        r = inst(d, "Sheet/Menu row", c, name=f"Choice {label}", Lead="None", Lines="One", Selected=str(sel), Trailing="Radio")
        setp(d, r, Label=label)
        d.set(r, sizingH="fill")
    spacer(d, dlg, "Gap above the buttons", h=24)
    s.dialog_actions(dlg, ("Cancel", "Text"))
    s.centre(dlg)
    return dlg


def build_sleep_timer(B):
    fr = Frames(B.d, B.ctx, "Sleep timer", "sleep_timer", spec="Sleep timer",
                note="The sleep timer's choices are a 400 pt dialog on desktop, from Sleep timer in Now Playing's menu or "
                     "⇧⌘T, on the cover's scheme over Now Playing. Choosing a row sets the timer, closes the dialog and "
                     "shows a message. The line under the title says what a running timer is doing.")
    for key, screen, chosen, summary, note in (
            ("sleep_timer_default", "Sleep timer dialog", "Off", None,
             "No timer is set, so Off is the chosen row and the summary line is empty; it keeps its place, so the "
             "dialog is the same height with a timer running."),
            ("sleep_timer_running_default", "Sleep timer dialog, a timer running", "30 minutes", "23 min left",
             "A 30 minute timer with 23 minutes left: whole minutes, rounded up, recounted every second. Choosing a "
             "time again starts the count again.")):
        s = Window(B, fr, key, screen, "default", SLEEP)
        now_playing(B, s, "Up next", bars=False)
        B.links = [l for l in B.links if l[0] != s.key]
        sleep_dialog(B, s, chosen, summary)
        s.bars()
        s.notes.append(note)
        s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── menu-bar mini player
def build_mini_player(B):
    d = B.d
    fr = Frames(d, B.ctx, "Menu-bar mini player", "mini_player", spec="Menu-bar mini player",
                note="The mini player on a stand-in desktop: the macOS menu bar with Attic's status item pressed, and the "
                     "pop-over centred under it, 4 below the bar. It takes its colours from the cover, as the widget "
                     "does. With nothing queued it is on the app scheme with its controls disabled.")
    for key, screen, state, note in (
            ("mini_player_playing_default", "Mini player, playing", "Playing",
             "Playing: the cover, title and artist, the transport and the heart, the position, the five album shortcuts "
             "and Open Attic. A click on the cover or the titles opens Now Playing in the main window."),
            ("mini_player_empty_default", "Mini player, nothing queued", "Nothing queued",
             "Nothing queued: the mark in the cover slot, Attic and Nothing playing, the controls disabled and no heart. "
             "The shortcuts and Open Attic still work.")):
        s = Window(B, fr, key, screen, "default", MINI, fill="Color/surface-dim")
        d.set(s.f, cornerRadius=0)
        mb = inst(d, "Desktop/macOS menu bar", s.f, name="macOS menu bar", Open="Status item", x=0, y=0)
        d.set(mb, width=s.W)
        items = d.child(mb, "Status items")
        item = d.child(mb, "Status item · Attic")
        cx = d.get(items)["x"] + d.get(item)["x"] + d.get(item)["width"] / 2
        mp = inst(d, "Desktop/Mini player", s.f, name="Mini player", State=state, Shortcuts="True",
                  x=round(min(max(8, cx - 160), s.W - 320 - 8)), y=24 + 4)
        # An instance keeps the text of the variant it was made from: set every property the state shows.
        if state == "Playing":
            setp(d, mp, Title=SONG, Artist=ARTIST, Elapsed="1:18", Total="3:52")
            set_progress(d, d.child(mp, "Progress"), PROGRESS)
        else:
            setp(d, mp, Title="Attic", Artist="Nothing playing", Elapsed="0:00", Total="0:00")
        s.notes.append(note)
        s.done()
    fr.close()


AREAS = {"player_bar": build_player_bar, "now_playing": build_now_playing, "queue": build_queue, "lyrics": build_lyrics,
         "equaliser": build_equaliser, "sleep_timer": build_sleep_timer, "mini_player": build_mini_player}


def build(d: Doc, ctx: dict):
    dk.install()
    build_components(d, ctx)
    dk.run_areas(d, ctx, AREAS)
