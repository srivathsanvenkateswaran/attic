"""Library, collections, the song menu with its dialogs, and the snackbar of Attic Desktop.

Page: Screens. Areas (ctx["only"] keys): library, collections, menus, snackbar.

The layouts are desktop/DESIGN.md's Library, Collections, Song menu, the dialogs that follow it and Snackbar. The
collection frame is expressive/tablet.py's `collection`, copied here because desktop needs what the tablet page never
drew: a two-pane collection beside the Library's list, a header card whose cover shrinks to fit a short window and
whose Play button takes a row of its own when it lacks room, Favourites and a folder as specs, and reorder mode.
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from figbuild.tabletkit import adaptive_columns, cell_width
from expressive import tablet as tb
from expressive import screens_browse as sb
from expressive.components_core import inst, txt, spacer, set_cover
from expressive.foundations import bind_dim

from . import deskkit as dk
from .deskkit import Frames, Window, setp, swap_icon, effect

SRC = dk.SRC
TOP = dk.TITLE_STRIP                 # every bar starts here
LIST_PANE = 400
PLAY_NEEDS = 124                     # a medium Play button reading "Pause", the wider of its two labels
LIB = SRC + "ExpressiveLibrary.kt · ExpressiveLibrary"
PANES = "ui/LibraryPanes.kt · LibraryListDetail"
COLL = SRC + "ExpressiveCollectionPanes.kt · CollectionPanes"
SHEETS = SRC + "ExpressiveSheets.kt · "
IB = dict(Style="Standard", Size="Default", Width="Default", State="Enabled")


# ───────────────────────────────────────────────────────────────── specs
def folder_spec() -> dict:
    tamil = sb.FOLDER_TRACKS["Tamil"]
    return dict(kind="Folder", title="Tamil", metas=["Playlist from a folder on this computer", sb.songs_and_duration(tamil)],
                cover=sb.mosaic(tamil), seed=sb.FOLDER_SEED["Tamil"], playing=False, options=False,
                sections=[dict(rows=[dict(title=t.title) for t in tamil], name="Songs group")])


def favourites_spec() -> dict:
    return dict(kind="Favourites", title="Favourites", metas=[sb.songs_and_duration(sb.LIKED)], cover=[], seed=None,
                playing=False, options=True,
                sections=[dict(rows=[dict(title=t.title) for t in sb.LIKED], name="Songs group")])


# ───────────────────────────────────────────────────────────────── the collection frame
def header_cover(d: Doc, parent, spec: dict, side: float) -> int:
    if spec["kind"] == "Favourites":
        cv = inst(d, "Cover", parent, name="Cover", Kind="Favourites", Size="148")
        sb.resize_cover(d, cv, side, "Album")
        return cv
    return tb.header_cover(d, parent, spec, side)


def header_actions(d: Doc, parent, spec: dict, inner: float, menu: bool) -> int:
    """Play, shuffle, add and (beside the Library's list) the menu button. Play takes the width the others leave, or
    a row of its own above them when that is less than it needs for the wider of Play and Pause (PlayFirstRow)."""
    others = 56 + 8 + 56 + ((8 + 48) if menu else 0)
    if inner - others - 8 >= PLAY_NEEDS:
        return tb.header_actions(d, parent, spec, fill=True, menu=menu)
    col = d.frame(parent, name="Actions", layout="v", gap=8, sizing=("fill", "hug"))
    playing = spec["playing"]
    p = inst(d, "Button", col, name="Play", Style="Filled", Size="Medium", Icon="Leading", State="Enabled",
             Squared=str(playing))
    setp(d, p, Label="Pause" if playing else "Play")
    swap_icon(d, p, "pause" if playing else "play_arrow", filled=True, layer="Leading icon")
    d.set(p, sizingH="fill")
    row = d.frame(col, name="Other actions", layout="h", gap=8, cross="center", sizing=("fill", "hug"))
    inst(d, "Toggle button", row, name="Shuffle", Checked="False", Size="Medium", Off_style="Tonal")
    add = inst(d, "Icon button", row, name="Add to playlist", Style="Tonal", Size="Medium", Width="Default", State="Enabled")
    swap_icon(d, add, "playlist_add")
    if menu:
        m = inst(d, "Icon button", row, name="Options", **IB)
        swap_icon(d, m, "more_vert")
    return col


def header_card(B, parent, spec: dict, *, x, y, w, h, menu=False) -> int:
    """The two-pane header card. The cover is as wide as the card's inside, or smaller and centred when the window is
    too short for that and the buttons (CoverToFit: at least 120)."""
    d = B.d
    card = d.frame(parent, name="Collection header", layout="v", x=x, y=y, w=w, pad=16, fill="Color/surface-container",
                   cross="center", clip=True, sizing=("fixed", "hug"))
    bind_dim(d, card, "cornerRadius", "radius/extra-large-increased")
    inner = w - 32
    cv = header_cover(d, card, spec, inner)
    spacer(d, card, "Cover spacing", w=1, h=16)
    tb.header_texts(d, card, spec)
    spacer(d, card, "Actions spacing", w=1, h=16)
    header_actions(d, card, spec, inner, menu)
    if spec["seed"] is not None:
        sb.album_mode(d, card, spec["seed"])
    over = d.get(card)["height"] - h
    if over > 0:
        side = max(120, inner - over)
        sb.resize_cover(d, cv, side, "Artist" if spec["kind"] == "Artist" else "Album")
    return card


def collection(B, s: Window, spec: dict, *, pane_x: float, pane_w: float, lead: float, own: bool, rows=None):
    """A collection in a pane from `pane_x`, `pane_w` wide: two panes at 760 or wider, the header as a row under it.
    `own`: its own screen, with back (and a playlist's menu) above the songs. Beside the Library's list (`own` False)
    there is no bar, the menu button ends the header's buttons and the list starts level with the card."""
    d, P = B.d, B.P
    two = pane_w >= 760
    menu = spec["options"] and not own
    top = TOP + 8
    end = pane_x + pane_w - dk.EXTRA
    if two:
        start = 360 if pane_w >= 1000 else 320
        header_card(B, s.f, spec, x=pane_x + lead, y=top, w=start - lead - 16, h=s.H - top - s.bottom - 8, menu=menu)
        col_x = pane_x + start - 8
    else:
        col_x = pane_x + lead - 16
    col_w = end - col_x
    col = d.frame(s.f, name="Songs pane" if two else "Collection", layout="v", x=col_x, y=0, w=col_w, h=s.H, clip=True,
                  sizing=("fixed", "fixed"))
    if own:
        bar = inst(d, "Top app bar/Collection", col, name="Collection bar", Collapsed="False")
        tb.stretch(d, bar, None, "Status bar inset", "Bar")
        d.set(d.child(bar, "Status bar inset"), height=TOP)
        d.set_mode([bar] + d.find(bar, type="INSTANCE", limit=50), "Color", "Wallpaper")
        if not spec["options"]:
            d.set(d.child(bar, "Options"), visible=False)
    else:
        spacer(d, col, "Title strip inset", w=1, h=top)
    if not two:
        tb.header_row(B, col, spec, menu=menu)
        spacer(d, col, "Header spacing", w=1, h=4)
    if spec.get("tools"):
        empty = not spec["sections"]
        tools = d.frame(col, name="Tools", layout="h", gap=8, pad=[0 if two else 12, 16, 12, 16], sizing=("fill", "hug"))
        b1 = inst(d, "Button", tools, name="Add songs", Style="Filled" if empty else "Tonal", Size="Small", Icon="Leading",
                  State="Enabled", Squared="False")
        setp(d, b1, Label="Add songs")
        swap_icon(d, b1, "add", layer="Leading icon")
        b2 = inst(d, "Button", tools, name="Reorder songs", Style="Outlined", Size="Small", Icon="Leading",
                  State="Disabled" if empty else "Enabled", Squared="False")
        setp(d, b2, Label="Reorder songs")
        swap_icon(d, b2, "swap_vert", layer="Leading icon")
    rows_w = col_w - 32
    cols = adaptive_columns(rows_w, 360, 12)
    made = []
    for sec in spec["sections"]:
        if sec.get("header"):
            h = B.header(col, sec["header"])
            if not made and two:
                d.set(h, paddingTop=12)
        elif not spec.get("tools") and (own or not two):
            spacer(d, col, "List spacing", w=1, h=8 if two else 12)
        if "tiles" in sec:
            n = adaptive_columns(rows_w, 160, 12)
            tw = cell_width(rows_w, n, 12)
            grid = d.frame(col, name=f"{sec['header']} grid", layout="h", gap=12, pad=[0, 16, 0, 16], sizing=("fill", "hug"))
            for title, sub, cover in sec["tiles"][:n]:
                P.tile(grid, "Album", title, sub, [cover], width=tw)
            made.append(None)
            continue
        part = sec["rows"][:rows] if rows else sec["rows"]
        _, cells = B.groups(col, part, cols if len(part) > 1 else 1, col_w, name=sec["name"])
        made += cells
        if sec.get("footer"):
            ft = d.frame(col, name="Footer", layout="h", pad=[14, 32, 0, 32], sizing=("fill", "hug"))
            txt(d, ft, sec["footer"], "Label/Large", "Color/on-surface-variant", "Summary", fill=True)
    return col, [c for c in made if c]


def collection_window(B, fr, key, screen, size, spec, tab="Library", source=COLL, rows=None):
    s = Window(B, fr, key, screen, size, source, tab=tab)
    col, cells = collection(B, s, spec, pane_x=s.x0, pane_w=s.cw, lead=dk.MARGIN, own=True, rows=rows)
    return s, col, cells


# ───────────────────────────────────────────────────────────────── Library
def grid_toggle(d: Doc, bar: int, state: str):
    tg = d.child(bar, "Grid toggle")
    if state == "on":
        setp(d, tg, Checked="True", Size="Default", Off_style="Standard")
        sb.swap_icon(d, tg, "grid_view", filled=True, color="Color/on-primary")
    elif state == "disabled":
        d.set(d.child(tg, "Icon"), opacity=0.38)


def new_playlist(d: Doc, s: Window, end_x: float):
    fab = inst(d, "Extended FAB", s.f, name="New playlist", Expanded="True")
    setp(d, fab, Label="New playlist")
    d.set(fab, x=end_x - d.get(fab)["width"], y=s.H - s.bottom - 12 - 56)
    return fab


def tile_kind(r: dict) -> str:
    return {"Favourites": "Folder", "Playlist": "Folder", "Folder": "Folder", "Artist": "Artist", "Album": "Album"}[r["type"]]


def tile_grid(B, col, rows, width: float, *, end_pad: float, selected: str | None = None):
    """Library's grid: cells at least 160 wide, 12 between columns, 16 between rows, 24 at the sides (the column
    already carries 8 of the start margin). The open tile sits on a secondary container bed 6 past it all round."""
    d, P = B.d, B.P
    avail = width - dk.EXTRA - 16 - end_pad
    n = adaptive_columns(avail, 160, 12)
    tw = cell_width(avail, n, 12)
    grid = d.frame(col, name="Grid", layout="v", gap=16, pad=[0, end_pad, 0, 16], sizing=("fill", "hug"), clip=False)
    for r0 in range(0, len(rows), n):
        row = d.frame(grid, name="Grid row", layout="h", gap=12, sizing=("fill", "hug"), clip=False)
        for r in rows[r0:r0 + n]:
            typ = tile_kind(r)
            t = P.tile(row, typ, r["title"], r["sub"] if typ != "Artist" else None, list(r["covers"]), width=tw)
            if r["title"] == selected:
                g = d.get(t)
                bed = d.rect(row, name="Open tile bed", w=tw + 12, h=g["height"] + 12, fill="Color/secondary-container",
                             radius=24)
                d.set(bed, absolute=True, x=g["x"] - 6, y=-6)
                d.cmd("node.reparent", ids=[bed], parent=row, index=0)
                for layer in ("Title", "Subtitle"):
                    d.set(d.child(t, layer), fill=V("Color/on-secondary-container"))
    return grid, n, tw


def list_pane(B, s: Window, filt: str | None, selected: str, *, grid=False):
    """The Library's list in its 400 pane: bar, chips, the rows of `filt` with `selected` open, or the grid."""
    d, P = B.d, B.P
    col = d.frame(s.f, name="Library list", layout="v", x=s.x0, y=0, w=LIST_PANE, h=s.H, pad=[0, 0, 0, dk.EXTRA],
                  clip=True, sizing=("fixed", "fixed"))
    bar = tb.library_chrome(B, col, filt)
    rows = sb.lib_rows(filt)[0][1]
    if grid:
        grid_toggle(d, bar, "on")
        tile_grid(B, col, rows, LIST_PANE, end_pad=24, selected=selected)
    else:
        _, cells = P.group(col, rows, name=f"{filt or 'Playlists'} group")
        c, row = cells[[r["title"] for r in rows].index(selected)]
        d.set(c, fill=V("Color/secondary-container"))
        for layer in ("Title", "Subtitle"):
            d.set(d.child(row, layer), fill=V("Color/on-secondary-container"))
    if filt in (None, "Playlists"):
        new_playlist(d, s, s.x0 + LIST_PANE - 16)
    return col


def list_detail(B, s: Window, filt, selected, spec, *, grid=False, rows=None):
    list_pane(B, s, filt, selected, grid=grid)
    return collection(B, s, spec, pane_x=s.x0 + LIST_PANE, pane_w=s.cw - LIST_PANE, lead=8, own=False, rows=rows)


def songs_page(B, s: Window):
    """The Songs filter: the whole content area, in columns at least 360 wide. Returns the sort button's box."""
    d = B.d
    col = s.content()
    bar = tb.library_chrome(B, col, "Songs")
    grid_toggle(d, bar, "disabled")
    W = s.inner
    sr = d.frame(col, name="Shuffle all row", layout="h", w=W, pad=[4, 16, 0, 16], sizing=("fixed", "hug"))
    btn = inst(d, "Button", sr, name="Shuffle all songs", Style="Filled", Size="Medium", Icon="Leading", State="Enabled",
               Squared="False")
    setp(d, btn, Label="Shuffle all songs")
    swap_icon(d, btn, "shuffle", filled=True, layer="Leading icon")
    d.set(btn, sizingH="fill")
    so = d.frame(col, name="Sort row", layout="h", w=W, pad=[12, 16, 8, 32], cross="center", sizing=("fixed", "hug"))
    txt(d, so, sb.songs(len(sb.ALL_TRACKS)), "Kit/Button", "Color/on-surface-variant", "Count", fill=True)
    sp = d.instance("Split button", so, name="Sort")
    setp(d, sp, Label="Title")
    cols = adaptive_columns(W - 32, 360, 12)
    per = int((s.H - 280) // 66) + 1
    B.groups(col, [dict(title=t.title) for t in sb.ALL_TRACKS[:cols * per]], cols, W, name="Songs group")
    return sp


def build_library(B):
    d, P = B.d, B.P
    fr = Frames(d, B.ctx, "Library", "library", spec="Library",
                note="With a content area of 1000 or more the Library is list and detail: the list keeps its bar and "
                     "chips in a 400 pane, the open row on secondary container, and the item it opened lays itself out "
                     "in the rest. The detail has no bar and no back. At 960 the list has the content area, in columns "
                     "at least 360 wide, and a row opens its own screen. The Songs filter has nothing to open, so it "
                     "takes the whole width at every size.")
    for size in ("default", "wide"):
        s = Window(B, fr, f"library_{size}", "Library, Albums with Paper Lanterns open", size, PANES, tab="Library")
        list_detail(B, s, "Albums", "Paper Lanterns", tb.album_spec())
        s.shell()
        s.notes.append("Albums chip on. Paper Lanterns, the first album in recents order, is open beside the list on its "
                       "own cover's scheme. The detail pane is two panes at this width: its header card, then the songs "
                       "level with the card.")
        s.done()

    s = Window(B, fr, "library_minimum", "Library, list alone", "minimum", LIB, tab="Library")
    col = s.content()
    tb.library_chrome(B, col, None)
    W = s.inner
    cols = adaptive_columns(W - 32, 360, 12)
    for i, (label, rows) in enumerate(sb.lib_rows(None)):
        if label:
            d.set(P.list_label(col, label), width=W)
        B.groups(col, rows, cols, W, name=f"{label or 'Playlists'} group")
    new_playlist(d, s, s.W - dk.MARGIN)
    s.shell()
    s.notes.append("No chip on. The content area is 864, under 1000, so there is no detail pane: each section's rows "
                   "fill two columns of 402, top to bottom, and a click pushes the item's own screen.")
    s.done()

    s = Window(B, fr, "library_playlists_default", "Library, Playlists", "default", PANES, tab="Library")
    list_detail(B, s, "Playlists", "Favourites", favourites_spec(), rows=9)
    s.shell()
    s.notes.append("Playlists chip on: Favourites, the playlists newest first, then the folder playlists. There is no "
                   "Folders chip. Favourites is first, so it is open on arrival; with no bar over the detail its menu "
                   "button ends the header's buttons, which leaves Play too little room and puts it on a row of its own. "
                   "New playlist sits at the bottom end of the list pane, 12 above the player bar.")
    s.done()

    s = Window(B, fr, "library_songs_sort_default", "Library, Songs with the sort menu open", "default", LIB, tab="Library")
    songs_page(B, s)
    s.shell()
    mw = 196
    m = s.menu([dict(label="Title", icon="check"), dict(label="Artist", icon="check"),
                dict(label="Recently added", icon="check", state="Hovered")],
               x=s.W - dk.MARGIN - mw, y=TOP + 72 + 60 + 4 + 56 + 12 + 40 + 4, w=mw, name="Sort menu")
    for label in ("Artist", "Recently added"):
        d.set(d.child(d.child(m, label), "Icon"), opacity=0)
    s.pointer(s.W - dk.MARGIN - 120, TOP + 72 + 60 + 4 + 56 + 12 + 40 + 4 + 8 + 80 + 22)
    s.notes.append("Songs has nothing to open, so the list takes the whole content area in three columns. The grid "
                   "toggle is disabled. The sort is a split button: its label steps Title, Artist, Recently added, and "
                   "its arrow opens this menu under it, the current sort ticked and the others keeping the tick's space.")
    s.done()

    s = Window(B, fr, "library_artists_default", "Library, Artists", "default", PANES, tab="Library")
    list_detail(B, s, "Artists", "Kavya Raman", tb.artist_spec())
    s.shell()
    s.notes.append("Artists chip on, Kavya Raman open. The artist's header card is on Iravu Rail's scheme; Top songs, "
                   "the Albums grid (two columns in this pane) and All songs follow in the songs pane.")
    s.done()

    s = Window(B, fr, "library_grid_default", "Library, Albums as a grid", "default", PANES, tab="Library")
    list_detail(B, s, "Albums", "Paper Lanterns", tb.album_spec(), grid=True)
    s.shell()
    s.notes.append("The grid toggle is on: the list pane holds two columns of 170. The open tile sits on a secondary "
                   "container bed that reaches 6 past it, which Android's Expressive grid does not draw.")
    s.done()

    s = Window(B, fr, "library_grid_minimum", "Library, Albums as a grid", "minimum", LIB, tab="Library")
    col = s.content()
    bar = tb.library_chrome(B, col, "Albums")
    grid_toggle(d, bar, "on")
    tile_grid(B, col, sb.lib_rows("Albums")[0][1], s.cw, end_pad=24)
    s.shell()
    s.notes.append("The list alone: four columns of 195, 12 apart, 16 between rows. Nothing is open, so no tile has "
                   "a bed.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Collections
def reorder_mode(B, s: Window, lifted: str):
    """A playlist's reorder mode over its whole pane: the bar on the cover scheme's surface container, running up
    behind the title strip, then one centred column of rows ending in drag handles, `lifted` being dragged."""
    d, P = B.d, B.P
    w = min(s.cw - 16, 720 + 32)
    x = s.x0 + round((s.cw - w) / 2)
    col = d.frame(s.f, name="Reorder list", layout="v", x=x, y=TOP + 64, w=w, sizing=("fixed", "hug"))
    d.set(P.list_label(col, f"Long drive, {sb.songs(len(sb.LONG_DRIVE))}"), sizingH="fill")
    g, cells = P.group(col, [dict(title=t.title, trailing="drag") for t in sb.LONG_DRIVE[:9]], name="Songs group")
    c, row = cells[[t.title for t in sb.LONG_DRIVE].index(lifted)]
    tr = sb.TRACKS[lifted]
    setp(d, row, Lead="Cover", State="Lifted")
    setp(d, row, Title=tr.title, Subtitle=tr.artist, Trailing=d.comp["List row/Drag handle"])
    set_cover(d, row, tr.cover)
    bar = d.frame(s.f, name="Reorder bar", layout="v", w=s.cw, x=s.x0, y=0, fill="Color/surface-container",
                  sizing=("fixed", "hug"))
    spacer(d, bar, "Title strip inset", w=1, h=TOP)
    r = d.frame(bar, name="Bar", layout="h", h=64, gap=4, pad=[0, 12, 0, 4], cross="center", sizing=("fill", "fixed"))
    cl = inst(d, "Icon button", r, name="Close", **IB)
    swap_icon(d, cl, "close")
    tbx = d.frame(r, name="Title box", layout="h", pad=[0, 4, 0, 4], sizing=("fill", "hug"))
    txt(d, tbx, "Reorder songs", "Kit/Bar title", "Color/on-surface", "Title", fill=True, lines=1)
    ok = inst(d, "Icon button", r, name="Done reordering", Style="Filled", Size="Default", Width="Wide", State="Enabled")
    swap_icon(d, ok, "check")
    sb.album_mode(d, bar, sb.PLAYLIST_SEED["Long drive"])
    return col, c


def gone(B, s: Window, kind="Album"):
    d = B.d
    bar = inst(d, "Top app bar/Detail", s.f, name="App bar", Surface="Plain", x=s.x0, y=0)
    setp(d, bar, Show_action=False)
    d.set(d.child(bar, "Title"), visible=False)
    tb.stretch(d, bar, s.cw, "Status bar inset", "Bar")
    d.set(d.child(bar, "Status bar inset"), height=TOP)
    g = inst(d, "Gone state", s.f, name="Gone state", Kind=kind, x=s.x0, y=TOP + 64)
    d.set(g, width=s.cw)
    setp(d, g, Title=f"This {kind.lower()} is gone")
    d.set(d.child(g, "Body"), characters="It may have been removed from this computer.")
    return g


def build_collections(B):
    d = B.d
    fr = Frames(d, B.ctx, "Collections", "collections", spec="Collections: the shared layout",
                note="An album, artist, playlist, folder playlist and Favourites share one frame. As its own screen a "
                     "collection is always two panes: a header card on the cover's scheme in a start pane (360, or 320 "
                     "when the content area is under 1000), and the songs under a bar with back, in columns at least 360 "
                     "wide. The card's cover shrinks when the window is too short, and Play takes a row of its own when "
                     "the card leaves it too little room. The bar never collapses to a title: the header stays in view.")
    for size in ("default", "minimum"):
        s, _, _ = collection_window(B, fr, f"album_{size}", "Album", size, tb.album_spec(), tab="Home")
        s.shell()
        s.notes.append("The header card is on Paper Lanterns' scheme; the bar and the list stay on the app scheme. Play "
                       "reads Pause and is squared off because this album is playing. "
                       + ("Two columns of 390; the track numbers run down the first, then the second."
                          if size == "default" else
                          "The card is 280 wide: Play has too little room beside shuffle and add, so it takes a row of "
                          "its own, and the cover gives up height to keep the card above the player bar."))
        s.done()
    for size in ("default", "minimum"):
        s, _, _ = collection_window(B, fr, f"artist_{size}", "Artist", size, tb.artist_spec(), tab="Home")
        s.shell()
        s.notes.append("The card is on Iravu Rail's scheme, the artist's first cover, with the cookie and the name in "
                       "the larger title. Top songs are ranked; Albums are a grid in cells at least 160 wide; All songs "
                       "follows.")
        s.done()
    for size in ("default", "minimum"):
        s, _, _ = collection_window(B, fr, f"playlist_{size}", "Playlist", size, tb.playlist_spec())
        s.shell()
        s.notes.append("The card is on Afterglow Protocol's scheme, the playlist's first cover. The bar has back and the "
                       "menu (Smart shuffle, Rename, Delete playlist); Add songs and Reorder songs sit under it, above "
                       "the songs.")
        s.done()

    s = Window(B, fr, "playlist_reorder_default", "Playlist, reorder mode", "default",
               SRC + "ExpressiveCollections.kt · ReorderPlaylist")
    s.tab = "Library"
    col, cell = reorder_mode(B, s, "Neon Peaches")
    s.shell()
    fb, cb = d.get(s.f)["absoluteBounds"], d.get(cell)["absoluteBounds"]
    hx = cb["x"] - fb["x"] + cb["width"] - 4 - 24
    hy = cb["y"] - fb["y"] + cb["height"] - 32
    s.state("Dragged", x=hx - 20, y=hy - 20, w=40, h=40, radius=20)
    s.pointer(hx, hy)
    s.notes.append("Reorder songs replaces the pane with this bar, on the cover scheme's surface container, and one "
                   "column of rows at most 720 wide. Neon Peaches is held by its handle: the highest container, all four "
                   "corners 20, Elevation level 3. Dropping it saves the order. Option with the up or down arrow moves "
                   "the focused row; Delete removes it from the playlist.")
    s.done()

    s, _, _ = collection_window(B, fr, "folder_default", "Folder playlist", "default", folder_spec())
    s.shell()
    s.notes.append("A folder of the library shown as a playlist that cannot be edited: no menu, no Add songs, no "
                   "reorder mode. Its second line reads \"Playlist from a folder on this computer\".")
    s.done()

    for key, screen, menu in (("favourites_default", "Favourites", False),
                              ("favourites_menu_default", "Favourites with its menu open", True)):
        s, _, _ = collection_window(B, fr, key, screen, "default", favourites_spec())
        s.shell()
        if menu:
            bx, by = s.W - 12 - 48, TOP + 8
            s.state("Pressed", x=bx + 4, y=by + 4, w=40, h=40, radius=20)
            s.menu([dict(label="Smart shuffle", icon="shuffle_on", state="Hovered")], x=s.W - 12 - 220, y=by + 48,
                   w=220, name="Favourites menu")
            s.pointer(s.W - 12 - 150, by + 48 + 8 + 22)
            s.notes.append("The menu button opens a menu with the one item, Smart shuffle: the collection shuffled with "
                           "about one song in three chosen by radio from the rest of the library. While it is on the "
                           "glyph is filled in primary and a tick ends the row.")
        else:
            s.notes.append("Favourites has no cover, so the card stays on the app scheme with the heart on tertiary "
                           "container. Newest liked first.")
        s.done()

    s = Window(B, fr, "collection_missing_default", "A missing collection", "default",
               SRC + "ExpressiveCollections.kt · GoneState", tab="Home")
    gone(B, s, "Album")
    s.shell()
    s.notes.append("Shown in place of the frame when the album, artist, playlist or folder is no longer in the library. "
                   "An artist has the cookie and the person glyph, a playlist the queue glyph.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Song menu and dialogs
def song_menu_items() -> list:
    return [dict(label="Play next", icon="playlist_play"),
            dict(label="Add to queue", icon="queue_music", state="Hovered"),
            dict(label="Start radio", icon="sensors"),
            "-",
            dict(label="Add to favourites", icon="favorite"),
            dict(label="Add to playlist", icon="playlist_add"),
            dict(label="Language: English", icon="language"),
            "-",
            dict(label="Go to album", icon="album", shortcut="Paper Lanterns"),
            dict(label="Go to artist", icon="person", shortcut="Mira Okafor"),
            dict(label="Share", icon="share")]


def dialog_titles(d: Doc, dlg: int, title: str, subtitle: str | None = None) -> int:
    col = d.frame(dlg, name="Titles", layout="v", gap=2, pad=[0, 0, 16, 0], sizing=("fill", "hug"))
    txt(d, col, title, "Headline/Small Emphasized", "Color/on-surface", "Title", fill=True)
    if subtitle:
        txt(d, col, subtitle, "Body/Medium", "Color/on-surface-variant", "Subtitle", fill=True, lines=1)
    return col


def dialog_group(d: Doc, parent, name: str, fill_v=False) -> int:
    """A group inside a dialog: cells 2 apart. Fill it with `dialog_cell`s."""
    return d.frame(parent, name=name, layout="v", gap=2, sizing=("fill", "fill" if fill_v else "hug"), clip=True)


def dialog_cell(d: Doc, group: int, name: str, index: int, count: int) -> int:
    """One cell of a group inside a dialog: surface container highest on the dialog's surface container high, the
    group's outer corners 20 and its inner ones 4. The row goes inside and is clipped to the cell."""
    top = 20 if index == 0 else 4
    bottom = 20 if index == count - 1 else 4
    return d.frame(group, name=f"{name} cell", layout="v", fill="Color/surface-container-highest",
                   sizing=("fill", "hug"), clip=True, cornerRadius=[top, top, bottom, bottom])


def name_dialog(B, s: Window, title: str, confirm: str, value: str | None):
    """The playlist name dialog, 400 wide, its field focused: the outline 2 pt in primary, the label on the outline
    in primary. `value` None is the empty field, with the confirm button disabled."""
    d = B.d
    s.scrim()
    dl = inst(d, "Dialog", s.f, name="Dialog", Content="Text field", Buttons="Two",
              Confirm="Default" if value else "Disabled")
    d.set(dl, width=400)
    setp(d, dl, Title=title)
    tf = d.child(dl, "Text field")
    setp(d, tf, State="Filled")
    setp(d, tf, Label="Playlist name", Value=value or " ")
    d.set(tf, sizingH="fill")
    box = d.child(tf, "Container")
    d.set(box, width=352, stroke=V("Color/primary"), strokeWeight=2)
    d.set(d.child(tf, "Label"), fill=V("Color/primary"))
    d.cmd("instance.setProperties", ids=[d.child(dl, "Confirm")], properties={"Label": confirm})
    d.cmd("instance.setProperties", ids=[d.child(dl, "Dismiss")], properties={"Label": "Cancel"})
    effect(d, dl, "Elevation/Level 3")
    d.set(dl, x=round((s.W - 400) / 2), y=round((s.H - d.get(dl)["height"]) / 2))
    return dl


def build_menus(B):
    d, P = B.d, B.P
    fr = Frames(d, B.ctx, "Song menu and dialogs", "menus", spec="Song menu",
                note="Android's track sheet is a menu here: at the pointer on a right click, or under a row's more "
                     "button. The sheets with content (the playlist picker, Add songs, the language choice, Share) and "
                     "the playlist dialogs are dialogs centred in the window over a 32 % scrim, 400 wide, or 560 for "
                     "Add songs. Each is drawn over the screen it opens from.")
    album = SRC + "ExpressiveCollectionPanes.kt · CollectionPanes"

    for size in ("default", "minimum"):
        s, col, cells = collection_window(B, fr, f"song_menu_{size}", "Song menu on a right click", size, tb.album_spec(),
                                          tab="Home", source=SHEETS + "ExpressiveTrackMenu")
        s.shell(links=False)
        cx = s.x0 + (360 if s.cw >= 1000 else 320) - 8 + 16
        cw_ = cell_width(s.W - dk.MARGIN - cx, adaptive_columns(s.W - dk.MARGIN - cx, 360, 12), 12)
        ry = TOP + 64 + 8 + 66
        s.state("Hovered", x=cx, y=ry, w=cw_, h=64, radius=4)
        px, py = cx + 190, ry + 34
        s.menu(song_menu_items(), x=px, y=py, w=280, name="Song menu")
        s.pointer(px, py)
        s.notes.append("A right click on Porch Light's row. The row keeps its hover layer while the menu is open. The "
                       "three ways to play come first, Play next under the pointer; then filing; then going elsewhere, "
                       "the album's and artist's names at the row's end."
                       + (" The menu would run past the window's bottom edge, so it moves up to stay 8 inside."
                          if size == "minimum" else ""))
        s.done()

    # Add to playlist
    s, _, _ = collection_window(B, fr, "dialog_add_to_playlist_default", "Add to playlist dialog", "default",
                                tb.album_spec(), tab="Home", source=SHEETS + "ExpressivePlaylistPicker")
    s.shell(links=False)
    dlg = s.dialog(None, 400, gap=0)
    dialog_titles(d, dlg, "Add to playlist", "Porch Light")
    g = dialog_group(d, dlg, "New playlist group")
    r = inst(d, "Sheet/Picker row", dialog_cell(d, g, "New playlist", 0, 1), name="New playlist", Lead="New",
             Checked="False")
    setp(d, r, Title="New playlist")
    d.set(r, sizingH="fill")
    spacer(d, dlg, "Group spacing", w=1, h=12)
    g = dialog_group(d, dlg, "Playlists")
    for i, (name, count, tracks) in enumerate(sb.PLAYLISTS):
        covers = sb.mosaic(tracks)
        r = inst(d, "Sheet/Picker row", dialog_cell(d, g, name, i, len(sb.PLAYLISTS)), name=name,
                 Lead="Mosaic" if len(covers) >= 4 else "Cover", Checked=str(name == "Sunday cleaning"))
        setp(d, r, Title=name, Subtitle=sb.songs(count))
        set_cover(d, r, *(covers[:4] if len(covers) >= 4 else covers[:1]))
        d.set(r, sizingH="fill")
    spacer(d, dlg, "Actions spacing", w=1, h=24)
    s.dialog_actions(dlg, ("Cancel", "Text"))
    s.centre(dlg)
    s.notes.append("Opened by Add to playlist in Porch Light's menu. New playlist is a row of its own; each playlist "
                   "shows its mosaic, name and count, and a tick when it already holds the song. A click adds and closes; "
                   "the snackbar says \"Added to Long drive\".")
    s.done()

    # New playlist, rename, delete
    for size in ("default", "minimum"):
        s = Window(B, fr, f"dialog_new_playlist_{size}", "New playlist dialog", size,
                   SHEETS + "ExpressivePlaylistNameDialog", tab="Library")
        if size == "default":
            list_detail(B, s, "Playlists", "Favourites", favourites_spec(), rows=9)
        else:
            col = s.content()
            tb.library_chrome(B, col, "Playlists")
            B.groups(col, sb.lib_rows("Playlists")[0][1], 2, s.inner, name="Playlists group")
            new_playlist(d, s, s.W - dk.MARGIN)
        s.shell(links=False)
        name_dialog(B, s, "Name this playlist", "Create", "Road trip" if size == "default" else None)
        s.notes.append("Opened by the New playlist button or File › New Playlist… (⌘N). 400 wide, the field focused. "
                       + ("A name is typed, so Create is enabled; Enter confirms." if size == "default" else
                          "Nothing is typed yet, so Create is disabled."))
        s.done()

    s, _, _ = collection_window(B, fr, "dialog_rename_playlist_default", "Rename playlist dialog", "default",
                                tb.playlist_spec(), source=SHEETS + "ExpressivePlaylistNameDialog")
    s.shell(links=False)
    dl = name_dialog(B, s, "Rename playlist", "Rename", "Long drive")
    fb, vb = d.get(s.f)["absoluteBounds"], d.get(d.child(dl, "Value"))["absoluteBounds"]
    sel = d.rect(s.f, name="Selection", w=80, h=24, x=round(vb["x"] - fb["x"]) - 2,
                 y=round(vb["y"] - fb["y"] + (vb["height"] - 24) / 2), fill="Color/primary", radius=2)
    d.set(sel, opacity=0.24)
    s.notes.append("Opened by Rename in the playlist's menu. The field opens with the current name selected, so typing "
                   "replaces it.")
    s.done()

    s, _, _ = collection_window(B, fr, "dialog_delete_playlist_default", "Delete playlist dialog", "default",
                                tb.playlist_spec(), source=SHEETS + "ExpressiveDeletePlaylistDialog")
    s.shell(links=False)
    s.scrim()
    dl = inst(d, "Dialog", s.f, name="Dialog", Content="Message", Buttons="Two", Confirm="Destructive")
    d.set(dl, width=400)
    setp(d, dl, Title="Delete Long drive?", Body="The playlist goes away. The songs stay in your library.")
    d.cmd("instance.setProperties", ids=[d.child(dl, "Confirm")], properties={"Label": "Delete playlist"})
    d.cmd("instance.setProperties", ids=[d.child(dl, "Dismiss")], properties={"Label": "Cancel"})
    effect(d, dl, "Elevation/Level 3")
    d.set(dl, x=round((s.W - 400) / 2), y=round((s.H - d.get(dl)["height"]) / 2))
    fb, cb = d.get(s.f)["absoluteBounds"], d.get(d.child(dl, "Dismiss"))["absoluteBounds"]
    s.state("Focused", x=cb["x"] - fb["x"], y=cb["y"] - fb["y"], w=cb["width"], h=cb["height"], radius=20)
    s.notes.append("Opened by Delete playlist in the playlist's menu. Focus starts on Cancel, so Enter does not delete.")
    s.done()

    # Add songs
    s, _, _ = collection_window(B, fr, "dialog_add_songs_default", "Add songs dialog", "default", tb.playlist_spec(),
                                source=SHEETS + "ExpressiveAddSongs")
    s.shell(links=False)
    dh = min(s.H - 96, 720)
    dlg = s.dialog(None, 560, gap=0, y=round((s.H - dh) / 2))
    d.set(dlg, sizingV="fixed", height=dh)
    dialog_titles(d, dlg, "Add songs", f"Long drive, {sb.songs(len(sb.LONG_DRIVE))}")
    sf = inst(d, "Search field", dlg, name="Search field", State="Empty")
    setp(d, sf, Text="Find a song")
    d.set(sf, sizingH="fill", fill=V("Color/surface-container-highest"))
    spacer(d, dlg, "Field spacing", w=1, h=12)
    lst = dialog_group(d, dlg, "Songs", fill_v=True)
    in_list = {t.title for t in sb.LONG_DRIVE}
    variants = B.ctx["components"]["Toggle button"]["variants"]

    def toggle(on: bool) -> int:
        for k, v in variants.items():
            if f"Checked={on}" in k and "Size=Default" in k and "Off style=Standard" in k:
                return v
        raise KeyError(sorted(variants))

    for i, t in enumerate(sb.ALL_TRACKS[:9]):
        r = inst(d, "List row/Song", dialog_cell(d, lst, t.title, i, len(sb.ALL_TRACKS)), name=t.title, Lead="Cover",
                 State="Default")
        setp(d, r, Title=t.title, Subtitle=t.artist)
        set_cover(d, r, t.cover)
        d.set(r, sizingH="fill")
        on = t.title in in_list
        trl = d.child(r, "Trailing")
        d.cmd("instance.swap", ids=[trl], component=toggle(on))
        sb.swap_icon(d, trl, "check" if on else "add", filled=on,
                     color="Color/on-primary" if on else "Color/on-surface-variant")
    spacer(d, dlg, "Actions spacing", w=1, h=16)
    s.dialog_actions(dlg, ("Close", "Text"))
    s.notes.append("Opened by Add songs on a playlist. 560 wide, as tall as the window less 96 and at most 720. The "
                   "search field has focus on opening and filters on every keystroke. A click on a row or its toggle "
                   "adds the song or takes it out again; the dialog stays open and the count under the title follows.")
    s.done()

    # Song language
    s, _, _ = collection_window(B, fr, "dialog_language_default", "Song language dialog", "default", tb.album_spec(),
                                tab="Home", source=SHEETS + "ExpressiveLanguagePicker")
    s.shell(links=False)
    dlg = s.dialog(None, 400, gap=0)
    dialog_titles(d, dlg, "Song language", "Porch Light")
    g = dialog_group(d, dlg, "Languages")
    langs = ("Tamil", "Hindi", "Telugu", "Malayalam", "Kannada", "English", "No vocals")
    for i, lang in enumerate(langs):
        r = inst(d, "Sheet/Menu row", dialog_cell(d, g, lang, i, len(langs)), name=f"Choice {lang}", Lead="None",
                 Lines="One", Selected=str(lang == "English"), Trailing="Radio")
        setp(d, r, Label=lang)
        d.set(r, sizingH="fill")
    spacer(d, dlg, "Actions spacing", w=1, h=24)
    s.dialog_actions(dlg, ("Cancel", "Text"))
    s.centre(dlg)
    s.notes.append("Opened by Language in Porch Light's menu. English, the song's language, has the tonal fill and its "
                   "radio on. A click on a row saves that language and closes the dialog; there is no confirm button.")
    s.done()

    # Share
    s, _, _ = collection_window(B, fr, "dialog_share_default", "Share dialog", "default", tb.album_spec(), tab="Home",
                                source="ui/SongShare.kt · SongShare.share; new on desktop: attic_app::screens::share")
    s.shell(links=False)
    dlg = s.dialog(None, 400, gap=0)
    dialog_titles(d, dlg, "Share")
    head = d.frame(dlg, name="Song", layout="h", gap=16, pad=[0, 0, 16, 0], cross="center", sizing=("fill", "hug"))
    cv = inst(d, "Cover", head, name="Cover", Kind="Album", Size="56")
    set_cover(d, cv, 0)
    tc = d.frame(head, name="Song titles", layout="v", sizing=("fill", "hug"))
    txt(d, tc, "Porch Light", "Kit/Sheet header title", "Color/on-surface", "Title", fill=True, lines=1)
    txt(d, tc, "Mira Okafor", "Body/Medium", "Color/on-surface-variant", "Artist", fill=True, lines=1)
    g = dialog_group(d, dlg, "Share actions")
    for i, (label, glyph) in enumerate((("Show in folder", "folder_open"), ("Copy file", "ios_share"),
                                        ("Save a copy…", "file_save"))):
        r = inst(d, "Sheet/Menu row", dialog_cell(d, g, label, i, 3), name=label, Lead="Icon", Lines="One",
                 Selected="False", Trailing="None")
        setp(d, r, Label=label)
        sb.swap_icon(d, r, glyph, color="Color/on-surface-variant")
        d.set(r, sizingH="fill")
    spacer(d, dlg, "Actions spacing", w=1, h=24)
    s.dialog_actions(dlg, ("Cancel", "Text"))
    s.centre(dlg)
    s.notes.append("Android hands the song's audio file to the system share sheet. Desktop has none, so Share offers "
                   "what a person does with a file on a computer: show it in the file manager, put it on the clipboard "
                   "as a file, or save a copy somewhere.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Snackbar
def build_snackbar(B):
    d = B.d
    fr = Frames(d, B.ctx, "Snackbar", "snackbar", spec="Snackbar",
                note="One message at a time on inverse surface, centred in the content area 16 above the player bar, as "
                     "wide as its text between 288 and 560. It stays 4 seconds. No message has an action button on "
                     "Android and none is added on desktop, so there is no frame of a snackbar with an action.")
    s = Window(B, fr, "snackbar_default", "Snackbar over the Library", "default",
               SRC + "Surfaces.kt · ExpressiveSnackbar", tab="Library")
    songs_page(B, s)
    s.shell(links=False)
    sn = inst(d, "Snackbar", s.f, name="Snackbar", x=s.x0 + round((s.cw - 288) / 2), y=s.H - s.bottom - 16 - 48)
    setp(d, sn, Message="Added to queue")
    d.set(sn, width=288)
    s.notes.append("\"Added to queue\", after Add to queue in a song's menu. 288 wide (its minimum), 48 tall, centred in "
                   "the content area at x 688, its foot 16 above the player bar.")
    s.done()
    fr.close()


AREAS = {"library": build_library, "collections": build_collections, "menus": build_menus, "snackbar": build_snackbar}


def build(d: Doc, ctx: dict):
    dk.run_areas(d, ctx, AREAS)
