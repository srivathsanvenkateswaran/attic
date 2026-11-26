"""Settings and what hangs off it, Recap, song analysis' progress, the drop overlay and the macOS menus.

Page: Screens. Areas (ctx["only"] keys): settings, backup, licences, recap, analysis, drop, menu_bar.
`components` is a key too: it makes this module's components and nothing else.

Components / Desktop (added below what components_desktop.py made)
  Desktop/Analysis indicator   the 40 pt ring at the rail's foot.  State=Running|Paused|Done
  Desktop/Analysis pop-over    what the indicator opens, 320 wide.  State=Running|Paused
  Desktop/Analysis row         the analysis row of Settings and of Moods and interests.
                               State=Running|Paused|Waiting|Done
  Desktop/Folder row           a music folder in Settings > Library.  State=Default|Missing.  Props: Name, Path, Status
  Desktop/Drop target          the zone drawn while files are dragged over the window.
                               Kind=Folders|Audio files|Mixed|Unsupported
  Desktop/About window         the 360 x 420 About window. Single

The lists are built here from the kit's rows (List row/Setting and its relatives in List group/Cell), in the code's
order with Library added: the phone file's Settings list has no Playback, Moods or Library group and carries the
Style cell desktop drops.
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from expressive import tablet as tb
from expressive import screens_settings as ss
from expressive import screens_browse as sb
from expressive import transitions as tr
from expressive.foundations import DocPage, bind_dim, COLOR_MODE
from expressive.components_core import comp, frame, inst, txt, set_cover, spacer, set_progress, arc_path
from expressive.components_states import (scaled_card, CARDS, TOP_SONGS, TOP_ARTISTS, LANGUAGES, wave_path, stroke,
                                          fit, mark, swap)

from . import deskkit as dk
from .deskkit import Frames, Window, DeskSpec, setp, swap_icon, effect

SRC = dk.SRC
SET = SRC + "ExpressiveSettings.kt · ExpressiveSettings"
COLUMN = 752                     # the readable column: 720 of rows and the 16 they carry at each side
BAR = dk.TITLE_STRIP + 64        # where a detail page's list starts

# Strings: Android's ids where the text is Android's, the spec's desktop_ ids where the phone's wording had to go.
T = {
    "theme": ("Match system", "Dark", "Light"),                     # desktop_settings_theme_system, settings_theme_*
    "lyrics_saved": "51 of 69 songs have lyrics saved on this computer. Saved lyrics work offline.",
    "lyrics_privacy": "Downloading sends each song's title, artist, album and length to lrclib.net. Your music files "
                      "are never sent.",
    "interests": "Chill, Focus, Romantic · 3 genres · Tamil, English",
    "autoplay": "When a queue reaches its last song, radio keeps going with similar songs.",
    "radio": "Radio finds similar songs by listening to your files. This happens on this computer, and nothing is "
             "uploaded.",                                           # desktop_settings_radio_privacy
    "backup_save": "Saves favourites, playlists, listening history, saved lyrics and settings in one file. Keep it "
                   "somewhere other than this computer.",
    "backup_restore": "Adds a backup to what is on this computer. Nothing here is deleted.",
    "backup_note": "Song analysis isn't in the file, so another computer or phone analyses the songs again.",
    "about": "Attic plays your own music files, from any folder. It has no account and no streaming. 69 songs on this "
             "computer.",
    "about_line": "Attic plays your own music files, from any folder. It has no account and no streaming.",
    "add_body": "Attic plays the audio files in the folders you add and in the folders inside them.",
    "missing_body": "Attic can't reach this folder. Its songs are hidden until it is back.",
    "interests_intro": "The Moods shelf on Home follows what you pick here. It all stays on this computer.",
}
FOLDERS = [("Music", "~/Music", "58 songs"), ("Late Night", "/Volumes/Archive/Late Night", "11 songs")]
ANALYSIS = {                      # state: (status line, button, wavy, fraction)
    "Running": ("Analysing songs: 41 of 69", "Pause", True, 41 / 69),
    "Paused": ("41 of 69 songs analysed. Analysis is paused.", "Resume", False, 41 / 69),
    "Waiting": ("41 of 69 songs analysed. The rest continue when this computer is plugged in.", "Analyse now on battery",
                False, 41 / 69),
    "Done": ("All 69 songs analysed.", None, False, 1.0),
}
DROPS = {                         # kind: (glyph, title, body, outline)
    "Folders": ("folder_open", "Drop to add to your library", "Attic will scan Tamil and the folders inside it.",
                "Color/primary"),
    "Audio files": ("music_note", "Drop to play", "Lights Over the Water", "Color/primary"),
    "Mixed": ("library_music", "Drop to add and play", "Folders join your library. Audio files play now.",
              "Color/primary"),
    "Unsupported": ("music_off", "Attic can't play this", "Drop a folder of music, or audio files.", "Color/outline"),
}


# ───────────────────────────────────────────────────────────────── components
def padbox(d: Doc, parent, name: str, top: float, layout="v", **kw) -> int:
    return d.frame(parent, name=name, layout=layout, pad=[top, 0, 0, 0], sizing=("fill", "hug"), **kw)


def circle(d: Doc, parent, lig: str, *, error=False) -> int:
    c = frame(d, parent, "Icon circle", layout="h", w=40, h=40, cross="center", main="center",
              fill="Color/error-container" if error else "Color/secondary-container")
    bind_dim(d, c, "cornerRadius", "radius/full")
    d.icon(c, lig, size=20, color="Color/on-error-container" if error else "Color/on-secondary-container", name="Icon")
    return c


def build_components(d: Doc, ctx: dict):
    if "Desktop/Analysis indicator" in d.comp:
        return
    dk.install()
    S = DeskSpec(d, ctx, DocPage.below(d, dk.COMPONENTS_PAGE))

    def indicator(vp):
        st = vp["State"]
        c = comp(d, "Desktop/Analysis indicator", w=40, h=40)
        frac = 1.0 if st == "Done" else 41 / 69
        if frac < 1:
            sweep = 360 * frac
            stroke(d, c, "Track", arc_path(20, 20, 18, -90 + sweep + 22, 360 - sweep - 44), "Color/secondary-container", 4)
            stroke(d, c, "Active", arc_path(20, 20, 18, -90, sweep), "Color/primary", 4)
        else:
            d.ellipse(c, name="Active", w=36, h=36, x=2, y=2, fill="none", stroke=V("Color/primary"), strokeWeight=4,
                      strokeAlign="center")
        g = d.icon(c, {"Running": "graphic_eq", "Paused": "pause", "Done": "check"}[st], size=20,
                   color="Color/on-surface-variant", name="Glyph", filled=st == "Paused")
        d.set(g, x=10, y=10)
        return c, {}

    S.make("Desktop/Analysis indicator", "Analysis indicator",
           "Song analysis' progress, where Android shows a notification: a 40 pt determinate ring (primary on a "
           "secondary-container track, 4 thick) centred in the rail, 16 above the window's bottom edge, with a 20 pt "
           "glyph in on-surface-variant. Running shows graphic_eq, Paused (by you, or waiting for mains power) the "
           "pause glyph, Done a full ring and a tick for 6 seconds. It is hidden when nothing is left to analyse. It is "
           "a button: a click opens Desktop/Analysis pop-over.",
           "attic_kit::analysis_indicator", [dict(State=s) for s in ("Running", "Paused", "Done")], indicator,
           preview_wrap=600, ports="analysis/AnalysisWorker.kt · progressNotification")

    def popover(vp):
        st = vp["State"]
        c = comp(d, "Desktop/Analysis pop-over", layout="v", w=320, pad=16, fill="Color/surface-container",
                 sizing=("fixed", "hug"))
        bind_dim(d, c, "cornerRadius", "radius/large")
        effect(d, c, "Elevation/Level 2")
        txt(d, c, "Analysing your songs" if st == "Running" else "Song analysis paused", "Title/Medium Emphasized",
            "Color/on-surface", "Title", fill=True)
        txt(d, padbox(d, c, "Count box", 4), "41 of 69 songs", "Body/Medium", "Color/on-surface-variant", "Count", fill=True)
        p = inst(d, "Progress/Wavy", padbox(d, c, "Progress box", 14), name="Progress", Running=str(st == "Running"))
        d.set(p, sizingH="fill")
        set_progress(d, p, 41 / 69)
        t = txt(d, padbox(d, c, "Note box", 14), T["radio"], "Body/Small", "Color/on-surface-variant", "Note", fill=True)
        d.set(t, textAutoResize="height")
        row = padbox(d, c, "Actions", 16, layout="h", main="max")
        b = inst(d, "Button", row, name="Pause or resume", Style="Tonal", Size="Small", Icon="None", State="Enabled",
                 Squared="False")
        setp(d, b, Label="Pause" if st == "Running" else "Resume")
        return c, {}

    S.make("Desktop/Analysis pop-over", "Analysis pop-over",
           "Opens from the analysis indicator: surface container, 16 corners, the menu's shadow, 16 padding, 320 wide. "
           "Its start edge is 16 from the window's and its bottom edge 8 above the indicator. Title, the count 4 under "
           "it, the wavy line 14 under that (moving while analysis runs, flat while paused), the line that says what "
           "analysis is for, and Pause or Resume as a small tonal button at the end.",
           "attic_kit::analysis_popover", [dict(State=s) for s in ("Running", "Paused")], popover, preview_wrap=800)

    def analysis_row(vp):
        st = vp["State"]
        status, button, wavy, frac = ANALYSIS[st]
        c = comp(d, "Desktop/Analysis row", layout="h", w=720, gap=16, pad=[12, 16, 12, 16], sizing=("fixed", "hug"))
        d.set(c, minHeight=64)
        circle(d, c, "graphic_eq")
        col = frame(d, c, "Text column", layout="v", sizing=("fill", "hug"))
        txt(d, col, T["radio"], "Body/Medium", "Color/on-surface-variant", "Summary", fill=True)
        pb = d.frame(col, name="Progress box", layout="v", pad=[14, 0, 6, 0], sizing=("fill", "hug"))
        p = inst(d, "Progress/Wavy", pb, name="Progress", Running="True") if wavy else inst(d, "Progress/Linear", pb,
                                                                                            name="Progress")
        d.set(p, sizingH="fill")
        set_progress(d, p, frac)
        if wavy:
            d.set(d.child(p, "Wave"), width=632)       # the component's wave is as long as its own 331
        txt(d, col, status, "Body/Small", "Color/on-surface-variant", "Status", fill=True)
        if button:
            bb = d.frame(col, name="Button box", layout="h", pad=[14, 0, 0, 0], sizing=("hug", "hug"))
            b = inst(d, "Button", bb, name=button, Style="Tonal", Size="Small", Icon="None", State="Enabled",
                     Squared="False")
            setp(d, b, Label=button)
        return c, {}

    S.make("Desktop/Analysis row", "Analysis row",
           "AnalysisRow with desktop's wording and Pause and Resume: what analysis is for, a line that is wavy while "
           "songs are analysed and flat otherwise, the count, and a small tonal button. Waiting is a laptop on battery: "
           "analysis holds until mains power, as a phone waits for its charger, unless started by hand. Used in "
           "Settings > Song radio and on Moods and interests. Put it in a group cell.",
           "attic_kit::analysis_row", [dict(State=s) for s in ("Running", "Paused", "Waiting", "Done")], analysis_row,
           preview_wrap=1560, ports="ui/expressive/ExpressiveSettings.kt · AnalysisRow")

    def folder_row(vp):
        missing = vp["State"] == "Missing"
        name, path, count = FOLDERS[1] if missing else FOLDERS[0]
        c = comp(d, "Desktop/Folder row", layout="h", w=720, gap=16, pad=[12, 16, 12, 16], sizing=("fixed", "hug"))
        d.set(c, minHeight=64)
        circle(d, c, "error" if missing else "folder", error=missing)
        col = frame(d, c, "Text column", layout="v", sizing=("fill", "hug"))
        head = frame(d, col, "Title row", layout="h", gap=8, cross="center", sizing=("fill", "hug"))
        lay = {"name": txt(d, head, name, "Kit/Setting title", "Color/on-surface", "Title")}
        if missing:
            badge = frame(d, head, "Badge", layout="h", h=20, pad=[0, 8, 0, 8], cross="center", main="center",
                          fill="Color/error-container", sizing=("hug", "fixed"))
            bind_dim(d, badge, "cornerRadius", "radius/full")
            txt(d, badge, "Missing", "Label/Medium", "Color/on-error-container", "Badge label")
        lay["path"] = txt(d, col, path, "Body/Medium", "Color/on-surface-variant", "Path", fill=True, lines=1)
        lay["status"] = txt(d, col, T["missing_body"] if missing else count, "Body/Small",
                            "Color/error" if missing else "Color/on-surface-variant", "Status", fill=True)
        b = inst(d, "Icon button", c, name="Remove", Style="Standard", Size="Default", Width="Default", State="Enabled")
        swap_icon(d, b, "close")
        return c, lay

    S.make("Desktop/Folder row", "Music folder row",
           "A music folder in Settings > Library: the folder glyph in a tonal circle, the folder's name, its path on one "
           "line (the home directory as ~) and its song count, then the button that removes it (it asks first). "
           "Missing is a folder that can't be reached: an error-container circle and badge, and the status line in the "
           "error colour. Right click opens Show in file manager and Remove folder.",
           "attic_kit::folder_row", [dict(State=s) for s in ("Default", "Missing")], folder_row,
           props=[("Name", "text", "name", None, None), ("Path", "text", "path", None, None),
                  ("Status", "text", "status", None, None)], preview_wrap=1560)

    def drop_target(vp):
        glyph, title, body, outline = DROPS[vp["Kind"]]
        c = comp(d, "Desktop/Drop target", layout="v", w=1232, h=700, main="center", cross="center",
                 stroke=outline, stroke_w=2, strokeAlign="inside", dashes=[12, 8], clip=True)
        bind_dim(d, c, "cornerRadius", "radius/extra-large")
        bg = d.rect(c, name="Ground", w=1232, h=700, fill="Color/surface-container-high")
        d.set(bg, absolute=True, x=0, y=0, opacity=0.92, constraints={"horizontal": "leftRight", "vertical": "topBottom"})
        e = inst(d, "Empty state", c, name="Empty state", Art="Rounded")
        d.set(e, width=464)
        setp(d, e, Title=title, Body=body, Icon=d.comp[f"Icon/{glyph}"])
        return c, {}

    S.make("Desktop/Drop target", "Drop target",
           "Drawn over the whole window, on a scrim of black at 32 %, while a drag carrying files is over it: a zone 24 "
           "from the window's start, end and bottom edges and 24 under the title strip, 28 corners, surface container "
           "high at 92 %, a dashed outline 2 thick (dash 12, gap 8), and the empty state's picture, title and body in "
           "its centre. Folders are added as music folders; audio files play; a drag with nothing Attic can use has "
           "the outline in the outline colour. Resize an instance to the window.",
           "attic_app::shell::drop_overlay", [dict(Kind=k) for k in DROPS], drop_target, preview=False,
           ports="playback/OpenWith.kt · OpenWith (audio files)")

    def about(vp):
        c = comp(d, "Desktop/About window", w=360, h=420, fill="Color/surface", clip=True)
        d.set(c, cornerRadius=dk.WINDOW_RADIUS)
        m = mark(d, c, 64, "Color/primary", x=round((360 - 64 * 36 / 51.5) / 2, 1), y=48)
        for text, style, colour, y, name in (
                ("Attic", "Headline/Medium Emphasized", "Color/on-surface", 128, "Name"),
                ("Version 1.3.0", "Body/Medium", "Color/on-surface-variant", 168, "Version"),
                (T["about_line"], "Body/Medium", "Color/on-surface", 204, "Description"),
                ("Free software under the GNU General Public License v3.0.", "Body/Small", "Color/on-surface-variant",
                 276, "Licence")):
            t = d.text(c, text, style=style, color=colour, name=name, x=32, y=y, width=296, textAutoResize="height")
            d.set(t, textAlign="center")
        for n, pair in enumerate((("Website", "Source code"), ("Privacy policy", "Open-source licences"))):
            row = frame(d, c, f"Links row {n + 1}", layout="h", w=296, h=32, gap=16, main="center", cross="center")
            d.set(row, x=32, y=324 + 36 * n)
            for label in pair:
                txt(d, row, label, "Label/Large", "Color/primary", f"Link · {label}")
        s = d.instance("Desktop/Title strip", c, name="Title strip", x=0, y=0)
        d.set(s, width=360)
        return c, {}

    S.make("Desktop/About window", "About window",
           "\"About Attic\" in the macOS app menu, and the About row in Settings on every platform, open this window of "
           "the app's own: 360 by 420, fixed. The Headroom mark 64 tall in primary, the name, the version, the "
           "one-line description, the licence, and four links (website, source code, privacy policy, open-source "
           "licences) in label large, primary, underlined on hover. Esc and ⌘W close it.",
           "attic_app::windows::about", [dict()], about, single=True, preview=True, preview_wrap=600)


# ───────────────────────────────────────────────────────────────── list parts
def positions(n: int) -> list[str]:
    return ["Single"] if n == 1 else ["Top"] + ["Middle"] * (n - 2) + ["Bottom"]


def cell(d: Doc, parent, position: str, component: int, name: str) -> tuple[int, int]:
    """A List group/Cell whose Row is swapped to `component` (a component or variant id). Returns (cell, row)."""
    c = inst(d, "List group/Cell", parent, name=f"{name} cell", Position=position, Surface="Default")
    row = d.find(c, name="Row", limit=1)[0]
    d.cmd("instance.swap", ids=[row], component=component)
    d.set(row, name=name, sizingH="fill", minHeight=d.get(component).get("minHeight") or 0)
    d.set(c, sizingH="fill")
    return c, row


def variant(ctx, name: str, **vp) -> int:
    return tr.variant(ctx, name, **vp)


def row(B, parent, position, name, *, title, icon, summary=None, status=None, status_kind="Plain", trailing="None"):
    """A List row/Setting in a group cell, every property set."""
    d, ctx = B.d, B.ctx
    P = ctx["components"]["List row/Setting"]["props"]
    v = variant(ctx, "List row/Setting", Leading="Icon", Lines="Two" if summary else "One", Trailing=trailing,
                Status_line=status_kind if status else "False")
    c, r = cell(d, parent, position, v, name)
    values = {P["Title"]: title, P["Icon"]: d.comp[f"Icon/{icon}"]}
    if summary:
        values[P["Summary"]] = summary
    if status:
        values[P["Status text"]] = status
    d.cmd("instance.setProperties", ids=[r], properties=values)
    return c, r


def section(B, lst, label: str) -> int:
    d = B.d
    s = inst(d, "Settings section", lst, name=f"Section {label}")
    setp(d, s, Label=label)
    d.set(s, sizingH="fill")
    return s


def group(d: Doc, lst, name: str) -> int:
    return d.frame(lst, name=name, layout="v", gap=2, pad=[0, 16, 0, 16], sizing=("fill", "hug"))


def large_title(d: Doc, lst, text: str, bottom=0) -> int:
    box = d.frame(lst, name="Large title", layout="v", pad=[8, 16, bottom, 16], sizing=("fill", "hug"))
    txt(d, box, text, "Kit/Root title", "Color/on-surface", "Title", fill=True)
    return box


def page(B, s, name: str) -> tuple[int, int]:
    """A detail page's viewport over the content area and its centred column, which starts under the bar."""
    d = B.d
    vp = d.frame(s.f, name="Content", x=s.x0, y=0, w=s.cw, h=s.H, clip=True)
    lst = d.frame(vp, name=name, layout="v", x=round((s.cw - COLUMN) / 2), y=BAR, w=COLUMN, sizing=("fixed", "hug"))
    return vp, lst


def detail_bar(B, s, title: str | None = None) -> int:
    """DetailAppBar across the content area: plain and empty, or with its title on surface container once the
    large title has scrolled away. Its buttons sit 12 in (the bar's 4 and the page's 8)."""
    d = B.d
    d.rect(s.f, name="App bar ground", w=s.cw, h=BAR, x=s.x0, y=0,
           fill="Color/surface-container" if title else "Color/surface")
    bar = inst(d, "Top app bar/Detail", s.f, name="App bar", Surface="Scrolled" if title else "Plain", x=s.x0 + dk.EXTRA,
               y=0)
    setp(d, bar, Show_action=False)
    if title:
        setp(d, bar, Title=title)
    else:
        d.set(d.child(bar, "Title"), visible=False)
    tb.stretch(d, bar, s.cw - dk.EXTRA, "Status bar inset", "Bar")
    d.set(d.child(bar, "Status bar inset"), height=dk.TITLE_STRIP)
    return bar


def scroll_to(d: Doc, lst: int, layer: int, screen_y: float):
    ss.offset_to(d, lst, layer, screen_y)


def settings_list(B, lst, *, lyrics="idle", missing=False, analysis="Running", backup=None) -> dict:
    """Settings' sections in the code's order, with Library after Appearance. Returns the layers frames point at."""
    d, ctx = B.d, B.ctx
    C = ctx["components"]
    out = {}
    large_title(d, lst, "Settings")

    section(B, lst, "Appearance")
    g = group(d, lst, "Appearance group")
    c = inst(d, "List group/Cell", g, name="Theme cell", Position="Single", Surface="Default")
    theme = d.find(c, name="Row", limit=1)[0]
    swap(d, theme, "Connected button group")
    d.cmd("instance.setProperties", ids=[theme], properties={"Options": "3", "Selected": "1", "On cell": "True"})
    d.set(theme, name="Theme", sizingH="fill", minHeight=None)
    d.set(c, sizingH="fill", paddingTop=12, paddingBottom=12)
    for n, label in enumerate(T["theme"]):
        setp(d, d.child(theme, f"Segment {n + 1}"), Label=label)
    out["theme"] = theme

    out["library"] = section(B, lst, "Library")
    g = group(d, lst, "Library group")
    pos = positions(len(FOLDERS) + 2)
    for n, (name, path, count) in enumerate(FOLDERS):
        gone = missing and n == 1
        c, r = cell(d, g, pos[n], variant(ctx, "Desktop/Folder row", State="Missing" if gone else "Default"),
                    f"Folder {name}")
        setp(d, r, Name=name, Path=path, Status=T["missing_body"] if gone else count)
        out[f"folder_{n}"] = c
    out["add"], _ = row(B, g, pos[-2], "Add music folder", title="Add music folder…", icon="add", summary=T["add_body"])
    out["rescan"], _ = row(B, g, pos[-1], "Rescan library", title="Rescan library", icon="refresh",
                           summary="Last scanned 26 Nov 2026, 09:41")

    out["playback"] = section(B, lst, tr.S["playback"])
    g = group(d, lst, "Playback group")
    row(B, g, "Top", "Volume levelling", title=tr.S["volume"], icon="volume_up", summary=tr.S["volume_body"],
        trailing="Switch on")
    out["transitions"], _ = row(B, g, "Middle", "Transitions", title=tr.S["transitions"], icon="transition_fade",
                                summary=tr.S["smart"], status=tr.status(tr.S["smart"]))
    row(B, g, "Middle", "Crossfade length", title=tr.S["length"], icon="schedule", summary=tr.seconds(tr.LENGTH),
        status=tr.S["length_smart_body"])
    row(B, g, "Bottom", "Equaliser", title=tr.S["equaliser"], icon="equalizer", summary=tr.S["equaliser_value"],
        status=tr.S["equaliser_own"])

    out["lyrics"] = section(B, lst, "Lyrics")
    g = group(d, lst, "Lyrics group")
    _, r = cell(d, g, "Top", variant(ctx, "List row/Setting text", Lead="Icon"), "Saved lyrics")
    setp(d, r, Text=T["lyrics_saved"])
    if lyrics == "running":
        _, r = cell(d, g, "Bottom", variant(ctx, "List row/Setting progress", Kind="Lyrics running"), "Download lyrics")
        setp(d, r, Status="Checked 23 of 69, found 17")
    else:
        row(B, g, "Bottom", "Download lyrics", title="Download lyrics for all songs", icon="download",
            summary=T["lyrics_privacy"])

    section(B, lst, "Moods")
    g = group(d, lst, "Moods group")
    c, r = row(B, g, "Single", "Moods and interests", title="Moods and interests", icon="partly_cloudy_day",
               summary=T["interests"], trailing="Icon")
    # The row's trailing glyph is open_in_new and a swap two instances deep does not hold: it is hidden and the
    # chevron drawn over its place (20 pt, 10 from the row's top, 16 from the cell's end).
    d.set(d.child(r, "Trailing icon"), opacity=0)
    ch = d.icon(g, "chevron_right", size=20, color="Color/on-surface-variant", name="Chevron")
    d.set(ch, absolute=True, x=COLUMN - 16 - 16 - 20, y=12 + 10)
    out["interests"] = c

    out["radio"] = section(B, lst, "Song radio")
    g = group(d, lst, "Song radio group")
    row(B, g, "Top", "Autoplay", title="Autoplay", icon="autoplay", summary=T["autoplay"], trailing="Switch on")
    cell(d, g, "Bottom", variant(ctx, "Desktop/Analysis row", State=analysis), "Song analysis")

    out["backup"] = section(B, lst, "Backup")
    g = group(d, lst, "Backup group")
    out["backup_row"], _ = row(B, g, "Top", "Back up", title="Back up to a file", icon="file_save",
                               summary=T["backup_save"], status="Saving the backup…" if backup == "saving" else None,
                               status_kind="True")
    out["restore_row"], _ = row(B, g, "Middle", "Restore", title="Restore from a file", icon="file_open",
                                summary=T["backup_restore"],
                                status="Restoring the backup…" if backup == "restoring" else None, status_kind="True")
    _, r = cell(d, g, "Bottom", d.comp["List row/Setting note"], "Backup note")
    setp(d, r, Text=T["backup_note"])

    out["about"] = section(B, lst, "About")
    g = group(d, lst, "About group")
    out["about_row"], r = cell(d, g, "Top", variant(ctx, "List row/Setting text", Lead="Mark"), "About Attic")
    setp(d, r, Text=T["about"])
    out["licences"], _ = row(B, g, "Bottom", "Licences", title="Open-source licences", icon="info")
    spacer(d, lst, "End space", h=24, fill_h=True)
    return out


def settings_page(B, s, *, at=None, y=None, **content) -> tuple[int, dict]:
    """Settings in window `s`. `at` names a section of settings_list's result to scroll under the bar, `y` where it
    lands on the screen (default: 16 under the bar)."""
    d = B.d
    vp, lst = page(B, s, "Settings list")
    out = settings_list(B, lst, **content)
    if at:
        scroll_to(d, lst, out[at], y if y is not None else BAR - 8)
    detail_bar(B, s, "Settings" if at else None)
    return lst, out


def abs_box(d: Doc, frame_id: int, layer: int) -> dict:
    fb, lb = d.get(frame_id)["absoluteBounds"], d.get(layer)["absoluteBounds"]
    return dict(x=lb["x"] - fb["x"], y=lb["y"] - fb["y"], w=lb["width"], h=lb["height"])


def snackbar(B, s, message: str) -> int:
    """The snackbar: centred in the content area, 16 above the player bar."""
    d = B.d
    sn = inst(d, "Snackbar", s.f, name="Snackbar", x=0, y=0)
    setp(d, sn, Message=message)
    d.set(sn, width=288)
    g = d.get(sn)
    d.set(sn, x=round(s.x0 + (s.cw - g["width"]) / 2), y=round(s.H - s.bottom - 16 - g["height"]))
    return sn


def dialog_text(d: Doc, dlg: int, text: str, name="Text") -> int:
    t = txt(d, dlg, text, "Body/Medium", "Color/on-surface-variant", name, fill=True)
    d.set(t, textAutoResize="height")
    return t


# ───────────────────────────────────────────────────────────────── Settings
def build_settings(B):
    d = B.d
    fr = Frames(d, B.ctx, "Settings", "settings", spec="Settings",
                note="Settings is a detail page in the content area: the bar with back spans it and the list is a centred "
                     "column whose rows are 720 wide, at every window size. Android's order with Library added after "
                     "Appearance, and no Style cell. The rail shows the analysis indicator while songs are analysed. "
                     "Moods and interests is a page too, with Save in a footer above the player bar.")
    for size in ("default", "minimum"):
        s = Window(B, fr, f"settings_{size}", "Settings", size, SET)
        settings_page(B, s)
        s.shell(analysis="Running")
        s.done()

    s = Window(B, fr, "settings_full", "Settings, the whole page", "default", SET, h=2400, suffix=" (full length)")
    lst, out = settings_page(B, s)
    H = round(BAR + d.get(lst)["height"] + dk.BAR_H)
    d.set(s.f, height=H)
    d.set(d.child(s.f, "Content"), height=H)
    s.H = H
    fr.area.row_h = H
    s.shell(analysis="Running")
    s.notes.append("The whole list, top to bottom: Appearance, Library, Playback, Lyrics, Moods, Song radio, Backup, "
                   "About. The list ends 24 above the player bar.")
    s.done()

    s = Window(B, fr, "settings_remove_folder_default", "Settings, Library, removing a missing folder", "default",
               SET + " (Library is new on desktop: attic_app::screens::settings)")
    lst, out = settings_page(B, s, missing=True)
    s.shell(analysis="Paused")
    dlg = s.dialog("Remove Late Night from your library?", w=400)
    dialog_text(d, dlg, "This takes 11 songs out of your library. The files stay on this computer, and their favourites, "
                        "playlists and history come back if you add the folder again.")
    s.dialog_actions(dlg, ("Cancel", "Text"), ("Remove folder", "Text danger"))
    s.centre(dlg)
    s.notes.append("Late Night is on a drive that is not connected: the error circle, the Missing badge and the status "
                   "line in the error colour. Its remove button opened the dialog, which every removal asks first.")
    s.done()

    s = Window(B, fr, "settings_transitions_menu_default", "Settings, Playback, Transitions menu", "default",
               SET + " (TransitionsRow)")
    lst, out = settings_page(B, s, at="playback")
    s.shell(analysis="Running")
    b = abs_box(d, s.f, out["transitions"])
    s.state("Hovered", x=b["x"], y=b["y"], w=b["w"], h=b["h"], radius=4)
    m = s.menu([dict(label=l, icon="check", state="Hovered" if l == tr.S["smart"] else "Default") for l in tr.MODES],
               x=b["x"] + 72, y=b["y"] + b["h"], w=196, name="Transitions menu")
    for l in tr.MODES:
        if l != tr.S["smart"]:
            d.set(d.child(d.child(m, l), "Icon"), opacity=0)
    s.pointer(b["x"] + 72 + 96, b["y"] + b["h"] + 8 + 100)
    s.notes.append("The menu opens under its row with its start edge on the row's text column, 196 wide, items 40 "
                   "tall. The current choice has the tick and the focus; the others keep the tick's room.")
    s.done()

    s = Window(B, fr, "settings_lyrics_download_default", "Settings, Lyrics, downloading", "default",
               SET + " (DownloadLyricsRow)")
    settings_page(B, s, at="lyrics", lyrics="running")
    s.shell(analysis="Running")
    s.notes.append("Download lyrics for all songs while it runs: the line 14 under the text and \"Checked 23 of 69, "
                   "found 17\" 6 under the line. The row is disabled until the run ends.")
    s.done()

    for size in ("default", "minimum"):
        interests(B, fr, size)
    fr.close()


def interests(B, fr, size: str):
    d = B.d
    s = Window(B, fr, f"interests_{size}", "Moods and interests", size, tb.MOODS_KT + " · ExpressiveInterests")
    vp = d.frame(s.f, name="Content", x=s.x0, y=0, w=s.cw, h=s.H, clip=True)
    cw = 720
    x = round((s.cw - cw) / 2)
    col = d.frame(vp, name="Picker list", layout="v", x=x, y=BAR, w=cw, sizing=("fixed", "hug"))
    large_title(d, col, "Moods and interests")
    box = d.frame(col, name="Intro", layout="v", pad=[12, 16, 0, 16], sizing=("fill", "hug"))
    txt(d, box, T["interests_intro"], "Body/Large", "Color/on-surface-variant", "Intro text", fill=True)

    def label(text):
        sec = inst(d, "Settings section", col, name=f"Section {text}")
        setp(d, sec, Label=text)
        d.set(sec, sizingH="fill", paddingTop=28, paddingBottom=12)
        d.set(d.child(sec, "Label"), fontSize=16)

    for name, names, picked in tb.INTERESTS:
        label(name)
        chips = d.frame(col, name=f"{name} chips", layout="v", gap=16, pad=[8, 16, 8, 16], sizing=("fill", "hug"))
        at = 0
        for r, count in enumerate(tb.INTEREST_ROWS[1152][name]):
            line = d.frame(chips, name=f"Chip row {r + 1}", layout="h", gap=8, sizing=("hug", "hug"))
            for nm in names[at:at + count]:
                c = inst(d, "Filter chip", line, name=f"Chip · {nm}", Selected=str(nm in picked))
                setp(d, c, Label=nm)
            at += count
    label("Song analysis")
    g = group(d, col, "Song analysis group")
    cell(d, g, "Single", variant(B.ctx, "Desktop/Analysis row", State="Running"), "Song analysis")
    detail_bar(B, s)
    sv = d.frame(s.f, name="Save bar", layout="h", x=s.x0 + x, y=s.H - dk.BAR_H - 80, w=cw, pad=[8, 16, 16, 16],
                 fill="Color/surface", sizing=("fixed", "hug"))
    b = inst(d, "Button", sv, name="Save", Style="Filled", Size="Medium", Icon="None", State="Enabled", Squared="False")
    setp(d, b, Label="Save")
    d.set(b, sizingH="fill")
    s.shell(analysis="Running")
    s.notes += ["A page in the content area, where Android covers the whole shell: the rail and the player bar stay and "
                "Save sits in a footer 80 tall above the player bar. The column is 720 wide.",
                "Chips are 32 tall in rows 48 apart. The Song analysis group is desktop's: genres and mood mixes wait "
                "on analysis, so its progress sits beside the picks."]
    s.done()


# ───────────────────────────────────────────────────────────────── Backup and restore
RESTORE = [
    ("restore_confirm_default", "Restore, the question", 560, "Restore this backup?",
     "Made 2 November 2026, with 42 favourites, 3 playlists, 4,870 plays and lyrics for 51 songs. They are added to what "
     "is on this computer, and nothing here is deleted. Theme, autoplay and the equaliser change to the backup's.",
     (("Cancel", "Text"), ("Restore", "Text")),
     "After the system's open dialog returns a readable backup. Enter restores; Esc and the scrim cancel."),
    ("restore_result_default", "Restore, done", 560, "Backup restored",
     "Added 38 favourites, 2 playlists, 4,312 plays and lyrics for 47 songs. Songs were also added to 1 playlist that "
     "already had the same name. 64 of 69 songs in the backup are on this computer. The rest keep their place in your "
     "favourites, playlists and history, and show up when their files are added to this computer.",
     (("Close", "Text"),),
     "The body is restoreResultBody's sentences with desktop's wording (this computer)."),
    ("restore_problem_default", "Restore, a backup from a newer Attic", 400, "Couldn't restore",
     "This backup was made by a newer version of Attic. Update Attic, then try again.", (("Close", "Text"),),
     "RestoreProblem.TooNew. The other five problems use the same dialog with their own sentence."),
]


def build_backup(B):
    d = B.d
    fr = Frames(d, B.ctx, "Backup and restore", "backup", spec="Backup and restore",
                note="Settings > Backup. Back up to a file and Restore from a file open the system's save and open "
                     "dialogs, which the system draws. A finished backup shows a snackbar; a restore asks first, then "
                     "says what it added or why the file could not be used. The dialogs are 560 wide, 400 for a problem.")
    src = SET + " (BackupRow, BackupDialogs)"
    s = Window(B, fr, "backup_saved_default", "Settings, Backup, backup saved", "default", src)
    settings_page(B, s, at="backup")
    s.shell(analysis="Running")
    snackbar(B, s, "Backup saved")
    s.notes.append("After the save dialog: BackupController shows backup_saved (or backup_save_failed, \"Couldn't save "
                   "the backup\") as a snackbar, centred in the content area 16 above the player bar. While the file is "
                   "written the row shows \"Saving the backup…\" in primary and both rows are disabled.")
    s.done()
    for key, name, w, title, body, buttons, note in RESTORE:
        s = Window(B, fr, key, name, "default", src)
        settings_page(B, s, at="backup")
        s.shell(analysis="Running")
        dlg = s.dialog(title, w=w)
        dialog_text(d, dlg, body)
        s.dialog_actions(dlg, *buttons)
        s.centre(dlg)
        s.notes.append(note)
        s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Licences and About
NOTICES = [("Attic", "GNU General Public License v3.0"),
           ("Discogs-EffNet model and mood classifiers", "Creative Commons BY-NC-SA 4.0"),
           ("ONNX Runtime", "MIT License"), ("Google Sans Flex", "SIL Open Font License 1.1"),
           ("Material Symbols", "Apache License 2.0"),
           ("egui, eframe and other Rust crates", "MIT License, Apache License 2.0 and others")]


def build_licences(B):
    d, ctx = B.d, B.ctx
    fr = Frames(d, ctx, "Licences and About", "licences", spec="Open-source licences",
                note="Open-source licences and one licence's text are pages like Settings: the bar across the content "
                     "area and a centred column 720 wide. The About window is a window of its own, 360 by 420, opened "
                     "from the macOS app menu and from the About row in Settings.")
    lsrc = SRC + "ExpressiveLicences.kt · "
    s = Window(B, fr, "licences_default", "Open-source licences", "default", lsrc + "ExpressiveLicences")
    vp, lst = page(B, s, "Licences list")
    large_title(d, lst, "Open-source licences", bottom=24)
    g = group(d, lst, "Notices")
    P = ctx["components"]["List row/Setting"]["props"]
    v = variant(ctx, "List row/Setting", Leading="None", Lines="Two", Trailing="None", Status_line="False")
    for pos, (title, lic) in zip(positions(len(NOTICES)), NOTICES):
        c, r = cell(d, g, pos, v, f"Notice {title}")
        d.cmd("instance.setProperties", ids=[r], properties={P["Title"]: title, P["Summary"]: lic})
    detail_bar(B, s)
    s.shell()
    s.notes.append("Desktop's entries: Android's without Onest (the other style's font), and the Rust crates in place "
                   "of the Jetpack libraries.")
    s.done()

    s = Window(B, fr, "licence_text_default", "One licence's text", "default", lsrc + "ExpressiveLicence")
    vp, lst = page(B, s, "Licence text")
    large_title(d, lst, "Attic", bottom=24)
    for n, para in enumerate(ss.licence_paragraphs()[:9]):
        box = d.frame(lst, name=f"Paragraph {n + 1}", layout="v", pad=[6, 16, 6, 16], sizing=("fill", "hug"))
        t = txt(d, box, para, "Body/Medium", "Color/on-surface-variant", "Paragraph", fill=True)
        d.set(t, textAutoResize="height")
    detail_bar(B, s)
    s.shell()
    s.notes.append("Attic's own licence. Prose paragraphs wrap to the 720 column; a block with indented or bulleted "
                   "lines keeps its line breaks (licenceParagraphs). The text can be selected.")
    s.done()

    about_src = "new on desktop · attic_app::windows::about"
    fid = fr.area.screen("about_window", name="About window / 360 × 420", source=about_src, w=360, h=420, status="ready")
    d.screens["about_window"]["area"], d.screens["about_window"]["size"] = fr.key, "default"
    d.set(fid, cornerRadius=dk.WINDOW_RADIUS)
    d.instance("Desktop/About window", fid, name="About window", x=0, y=0)
    fr.annotate("about_window", "The window alone: fixed size, no minimise or zoom. Website, Source code and Privacy "
                                "policy open in the system browser; Open-source licences shows that page in the main "
                                "window.")

    s = Window(B, fr, "about_over_default", "About window over Settings", "default", about_src)
    settings_page(B, s, at="about", y=420)
    s.shell()
    a = d.instance("Desktop/About window", s.f, name="About window", x=round((s.W - 360) / 2), y=round((s.H - 420) / 2))
    effect(d, a, "Elevation/Level 3")
    s.notes.append("Opened from the About row. It is a second window, so the main window keeps no scrim under it.")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Recap
RECAP = SRC + "ExpressiveRecap.kt · ExpressiveRecap"
STORY = SRC + "ExpressiveRecapStory.kt · ExpressiveRecapStory"


def stats_block(d: Doc, parent, W: float) -> int:
    """Recap's six stats at `W` wide. Recap/Stats is 379 wide and its cells can't follow an instance's width, so the
    block is drawn here from the same layers (as tablet.py draws the band graph)."""
    c = d.frame(parent, name="Stats", layout="v", w=W, gap=8, sizing=("fixed", "hug"))
    r1 = frame(d, c, "Row 1", layout="h", gap=8, sizing=("fill", "hug"))
    m = frame(d, r1, "Minutes", layout="v", h=114, pad=[0, 24, 0, 24], main="center", fill="Color/secondary-container",
              sizing=("fill", "fixed"))
    bind_dim(d, m, "cornerRadius", "radius/extra-large")
    txt(d, m, "18,420", "Recap/Page minutes", "Color/on-surface", "Figure")
    txt(d, m, "Minutes", "Body/Medium", "Color/on-secondary-container", "Label")

    def stat(row, value, label, shape, fill_, ink="Color/on-surface", label_ink="Color/on-surface-variant", w=100):
        b = frame(d, row, label, h=114, w=w, fill=None if shape == "Cookie" else fill_, sizing=("fixed", "fixed"))
        if shape == "Cookie":
            sh = inst(d, "Shape/Cookie 9", b, name="Cookie", x=0, y=0)
            d.set(sh, width=w, height=114)
            d.override(sh, "Outline", fill=fill_)
        else:
            d.set(b, cornerRadius=[57, 57, 20, 20] if shape == "Arch" else 57)
        col = frame(d, b, "Text block", layout="v", cross="center", main="center", x=0, y=0, w=w, h=114)
        txt(d, col, value, "Recap/Page stat", ink, "Figure")
        txt(d, col, label, "Label/Medium", label_ink, "Label", lines=1)

    stat(r1, "4,870", "Plays", "Pill", "Color/surface-container-high", w=round((W - 8) / 3, 2))
    r2 = frame(d, c, "Row 2", layout="h", gap=8, sizing=("fill", "hug"))
    third = round((W - 16) / 3, 2)
    stat(r2, "69", "Songs", "Circle", "Color/surface-container", w=third)
    stat(r2, "9", "Artists", "Cookie", "Color/primary-container", "Color/on-primary-container",
         "Color/on-primary-container", w=third)
    stat(r2, "301", "Days with music", "Arch", "Color/surface-container", w=third)
    st = frame(d, c, "Longest streak", layout="h", h=72, pad=[0, 28, 0, 28], cross="center",
               fill="Color/surface-container-high", sizing=("fill", "fixed"), radius=36)
    txt(d, st, "46 days", "Recap/Page stat", "Color/on-surface", "Figure", fill=True)
    txt(d, st, "Longest streak", "Body/Medium", "Color/on-surface-variant", "Label")
    return c


def languages_block(d: Doc, parent, W: float) -> int:
    """Recap's languages at `W` wide, drawn here for the reason stats_block gives."""
    c = d.frame(parent, name="Languages", layout="v", w=W, pad=20, fill="Color/surface-container", sizing=("fixed", "hug"))
    bind_dim(d, c, "cornerRadius", "radius/extra-large")
    bar = frame(d, c, "Bar", layout="h", gap=2, h=32, sizing=("fill", "fixed"))
    total = W - 40 - 2 * 3
    tones = ["Color/primary", "Color/recap/language-2", "Color/recap/language-3", "Color/recap/language-4"]
    for n, (lang, share) in enumerate(LANGUAGES):
        first, last = n == 0, n == len(LANGUAGES) - 1
        d.rect(bar, name=f"Share {lang}", w=round(total * share / 100, 2), h=32, fill=tones[n],
               cornerRadius=[16 if first else 4, 16 if last else 4, 16 if last else 4, 16 if first else 4])
    spacer(d, c, "Gap", w=1, h=12)
    for n, (lang, share) in enumerate(LANGUAGES):
        r = frame(d, c, f"Legend {lang}", layout="h", h=36, cross="center", sizing=("fill", "fixed"))
        d.rect(r, name="Swatch", w=14, h=14, fill=tones[n], radius=5)
        spacer(d, r, "Gap", w=12, h=1)
        txt(d, r, lang, "Body/Large", "Color/on-surface", "Language", fill=True)
        txt(d, r, f"{share}%", "Kit/Row rank", "Color/on-surface-variant", "Share")
    return c


def recap_page(B, s, *, full: bool) -> int:
    d, ctx = B.d, B.ctx
    C = ctx["components"]
    W = COLUMN - 32
    vp, lst = page(B, s, "Recap page")
    box = large_title(d, lst, "Recap", bottom=10)
    d.set(box, paddingTop=0)
    g = inst(d, "Connected button group", lst, name="Period", Options="4", Selected="3", On_cell="False")
    d.set(g, sizingH="fill")
    unit = (W - 6) / (3 + 1.3)
    for n, lab in enumerate(("This week", "This month", "This year", "All time")):
        seg = d.child(g, f"Segment {n + 1}")
        setp(d, seg, Label=lab)
        if n == 2:
            d.set(seg, sizingH="fixed", width=round(unit * 1.3, 2))

    def boxed(name, top):
        return d.frame(lst, name=name, layout="v", pad=[top, 16, 0, 16], sizing=("fill", "hug"))

    hero = inst(d, "Recap/Hero", boxed("Headline box", 12), name="Headline")
    d.set(hero, sizingH="fill")
    stats_block(d, boxed("Stats box", 8), W)

    def header(title, trailing=False):
        h = inst(d, "Section header", lst, name=f"Header {title}", Overline="False", Trailing=str(trailing))
        setp(d, h, Title=title)
        d.set(h, sizingH="fill")
        return h

    header("Share a card")
    strip = d.frame(lst, name="Cards strip", layout="h", gap=8, pad=[0, 16, 0, 16], clip=True, sizing=("fill", "hug"))
    for card, _, k in CARDS[:7]:
        scaled_card(d, strip, card, 118, radius=round(28 * 118 / 360, 2), name=f"Card {card}")
    header("Top songs", trailing=True)
    gs = group(d, lst, "Top songs")
    songs = TOP_SONGS if full else TOP_SONGS[:3]
    SP = C["List row/Song"]["props"]
    for pos, (n, (title, artist, ci, plays)) in zip(positions(len(songs)), enumerate(songs)):
        c = inst(d, "List group/Cell", gs, name=f"Song {n + 1}", Position=pos, Surface="Default")
        d.set(c, sizingH="fill")
        r = d.find(c, name="Row", limit=1)[0]
        swap(d, r, "List row/Song")
        d.cmd("instance.setProperties", ids=[r], properties={
            "Lead": "Ranked cover", "State": "Current playing" if n == 0 else "Default", SP["Title"]: title,
            SP["Subtitle"]: artist})
        d.set(r, sizingH="fill")
        rk = d.child(r, "Rank")
        d.set(rk, characters=str(n + 1))
        if n + 1 >= 10:
            d.set(rk, width=22)
        set_cover(d, r, ci)
        t = d.child(r, "Trailing")
        swap(d, t, "List row/Count")
        setp(d, t, Count=f"{plays} plays")
    if not full:
        return lst
    header("Top artists")
    ga = group(d, lst, "Top artists")
    for pos, (n, (name, ci, plays)) in zip(positions(len(TOP_ARTISTS)), enumerate(TOP_ARTISTS)):
        c = inst(d, "List group/Cell", ga, name=f"Artist {n + 1}", Position=pos, Surface="Default")
        d.set(c, sizingH="fill")
        r = d.find(c, name="Row", limit=1)[0]
        swap(d, r, "List row/Song")
        d.cmd("instance.setProperties", ids=[r], properties={"Lead": "Ranked artist", "State": "Default",
                                                             SP["Title"]: name, SP["Show subtitle"]: False})
        d.set(r, sizingH="fill")
        d.set(d.child(r, "Rank"), characters=str(n + 1))
        set_cover(d, r, ci)
        t = d.child(r, "Trailing")
        swap(d, t, "List row/Count")
        setp(d, t, Count=f"{plays * 225 // 60:,} min")
    header("Languages")
    languages_block(d, boxed("Languages box", 0), W)
    header("When you listen")
    w = inst(d, "Recap/When you listen", boxed("Clock box", 0), name="When you listen")
    d.set(w, sizingH="fill")
    fb = d.frame(lst, name="Footnote", layout="v", pad=[20, 32, 24, 32], sizing=("fill", "hug"))
    t = txt(d, fb, "Counted from Attic's listening log, which began on 1 January 2025. A song counts as a play after 30 "
                   "seconds.", "Body/Small", "Color/on-surface-variant", "Footnote text", fill=True)
    d.set(t, textAutoResize="height")
    return lst


def story(B, fr, key: str, screen: str, size: str, n: int = 2):
    """The story on card `n` (0-based): a phone's 411 : 914, as tall as the window under the title strip, centred on
    the card's scheme. Returns the window and the frame's box."""
    d = B.d
    card, ci, k = CARDS[n]
    s = Window(B, fr, key, screen, size, STORY, fill="Color/recap/story-ground")
    d.set_mode(s.f, "Color", COLOR_MODE[ci])
    fh = s.H - dk.TITLE_STRIP
    fw = round(fh * 411 / 914, 1)
    fx, fy = round((s.W - fw) / 2, 1), dk.TITLE_STRIP
    row_w = fw - 48
    bh = 56 if row_w >= 280 else 40
    bar = inst(d, "Recap/Story bar", s.f, name="Story bar", x=fx, y=fy)
    d.set(bar, width=fw)
    setp(d, bar, Position=f"{n + 1} of {len(CARDS)}")
    btn_y = fy + fh - 80 - bh
    prog_y = btn_y - 8 - 44
    top = fy + 64 + 6
    area = prog_y - 8 - top
    cw = round(min(fw - 88, area * 9 / 16), 1)
    ch = round(cw * 16 / 9, 1)
    cy = round(top + (area - ch) / 2, 1)
    scaled_card(d, s.f, card, cw, x=fx + 20, y=cy, radius=round(28 * cw / 360, 2), name="Card")
    sl = d.frame(s.f, name="Next card", w=40, h=ch, x=fx + 20 + cw + 8, y=cy, clip=True, radius=20)
    scaled_card(d, sl, CARDS[n + 1][0], cw, x=0, y=0, name="Next card picture")
    # StoryProgress at the frame's width: Recap/Story progress is 363 wide and its line can't follow an instance.
    p = d.frame(s.f, name="Story progress", w=row_w, h=44, x=fx + 24, y=prog_y)
    shown = (n + 0.68) / len(CARDS)
    tx = 10 + (row_w - 20) * shown
    stroke(d, p, "Played", wave_path(2, tx - 8, 22, 32, 3.5), "Color/primary", 4)
    stroke(d, p, "Rest", f"M{tx + 8:.2f} 22 L{row_w - 2} 22", "Color/outline-variant", 4)
    for i in range(1, len(CARDS)):
        x = row_w * i / len(CARDS)
        if x > tx + 8 + 2:
            d.ellipse(p, name=f"Stop {i}", w=4, h=4, x=x - 2, y=20, fill="Color/on-surface-variant")
    d.rect(p, name="Thumb", w=4, h=28, x=tx - 2, y=8, fill="Color/primary", radius=2)
    acts = d.frame(s.f, name="Story actions", layout="h", gap=8, w=row_w, x=fx + 24, y=btn_y, sizing=("fixed", "hug"))
    glyphs = row_w >= 344
    for label, style, lig in (("Save image…", "Tonal", "download"), ("Copy image", "Filled", "image")):
        b = inst(d, "Button", acts, name=label, Style=style, Size="Medium" if bh == 56 else "Small",
                 Icon="Leading" if glyphs else "None", State="Enabled", Squared="False")
        setp(d, b, Label=label)
        if glyphs:
            setp(d, b, Leading_icon=d.comp[f"Icon/{lig}"])
        d.set(b, sizingH="fill")
    s.bars()
    s.frame_box = dict(x=fx, y=fy, w=fw, h=fh, card_w=cw, row_w=row_w)
    return s


def build_recap(B):
    d = B.d
    fr = Frames(d, B.ctx, "Recap", "recap", spec="Recap",
                note="Recap's page is a centred column with blocks 720 wide, on the app's scheme; its cards keep their "
                     "cover's dark scheme in both themes. The story covers the window in the scheme of the card on show "
                     "and keeps a phone's 411 : 914, as tall as the window under the title strip. Its buttons are Save "
                     "image… and Copy image, sized to the frame. The ten cards are one 360 by 640 drawing each.")
    for size in ("default", "minimum"):
        s = Window(B, fr, f"recap_{size}", "Recap", size, RECAP)
        recap_page(B, s, full=False)
        detail_bar(B, s)
        s.shell()
        s.done()
    s = Window(B, fr, "recap_full", "Recap, the whole page", "default", RECAP, h=2600, suffix=" (full length)")
    lst = recap_page(B, s, full=True)
    H = round(BAR + d.get(lst)["height"] + dk.BAR_H)
    d.set(s.f, height=H)
    d.set(d.child(s.f, "Content"), height=H)
    s.H = H
    fr.area.row_h = H
    detail_bar(B, s)
    s.shell()
    s.notes.append("The stats and the languages block are drawn in this frame at 720: Recap/Stats and Recap/Languages are "
                   "379 wide and their cells can't follow an instance's width. On a wide block the Songs disc is a pill "
                   "and the Artists cookie is stretched, as the code's shapes scale to their box.")
    s.done()

    for size in ("default", "minimum"):
        s = story(B, fr, f"recap_story_{size}", "Recap story", size)
        b = s.frame_box
        s.notes += [f"Card 3 of 10, Your top song. The frame is {b['w']:g} wide, the card {b['card_w']:g}; the next "
                    f"card shows as a 40 pt sliver. The button row is {b['row_w']:g} wide: "
                    + ("medium buttons without glyphs." if 280 <= b["row_w"] < 344 else
                       "small buttons." if b["row_w"] < 280 else "medium buttons with glyphs."),
                    "Click the right half of the card or the sliver for the next card, the left half for the one "
                    "before; ← and → do the same, Space holds, Esc closes. 80 under the buttons is room for a message."]
        s.done()

    w = len(CARDS) * 360 + (len(CARDS) - 1) * 32 + 96
    fid = fr.area.screen("recap_cards", name="Recap cards", source=SRC + "ExpressiveRecapCards.kt · ExpressiveRecapCard",
                         w=w, h=640 + 96, status="ready")
    d.screens["recap_cards"]["area"], d.screens["recap_cards"]["size"] = fr.key, "default"
    for n, (card, ci, k) in enumerate(CARDS):
        inst(d, "Recap/Card", fid, name=f"Recap card · {card}", Kind=card, x=48 + n * 392, y=48)
    fr.annotate("recap_cards", "The ten cards in story order, each at its 360 by 640 canvas: Intro, Minutes, Top song, "
                               "Top songs, Top artist, Top artists, Languages, Listening clock, Highlights, Summary. The "
                               "story, the thumbnails and the 1080 by 1920 image are this drawing scaled.")

    s = story(B, fr, "recap_story_save_default", "Recap story, saving the image", "default")
    dlg = s.dialog("Save image", w=400, name="System save dialog")
    for label, value in (("Save as", "attic-recap-top-song-1795514400.png"), ("Where", "Pictures"), ("Format", "PNG image")):
        r = d.frame(dlg, name=f"Field · {label}", layout="h", gap=12, cross="center", sizing=("fill", "hug"))
        l = txt(d, r, label, "Body/Medium", "Color/on-surface-variant", "Label")
        d.set(l, sizingH="fixed", width=64)
        f = d.frame(r, name="Value box", layout="h", pad=[8, 12, 8, 12], stroke="Color/outline", stroke_w=1, radius=4,
                    sizing=("fill", "hug"))
        txt(d, f, value, "Body/Medium", "Color/on-surface", "Value", fill=True, lines=1)
    s.dialog_actions(dlg, ("Cancel", "Text"), ("Save", "Filled"))
    s.centre(dlg)
    s.notes += ["Save image… opens the system's save dialog, which the system draws; this is a stand-in for it. The file "
                "is the card at 1080 by 1920, named attic-recap-<card>-<seconds>.png, offered in Pictures. The story's "
                "timer waits while the dialog is open. Then a snackbar: \"Image saved\" or \"Couldn't save the image\".",
                "Copy image puts the same image on the clipboard and shows \"Image copied\". Desktop has no share sheet."]
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Analysis progress
def home(B, s):
    col = s.content()
    B.root_bar(col, "Attic")
    tb.home_content(B, s, col, full=False)


def build_analysis(B):
    d = B.d
    fr = Frames(d, B.ctx, "Analysis progress", "analysis", spec="Analysis progress",
                note="Android shows a notification while it analyses songs. Desktop shows a 40 pt ring at the rail's foot, "
                     "16 above the window's bottom edge, only while songs are left to analyse. A click opens a pop-over "
                     "320 wide with the count, the wavy line, what analysis is for, and Pause or Resume.")
    src = "new on desktop · attic_kit::analysis_indicator (Android: analysis/AnalysisWorker.kt · progressNotification)"
    s = Window(B, fr, "analysis_tooltip_default", "Home, analysis indicator and its tooltip", "default", src)
    home(B, s)
    s.shell(analysis="Running")
    iy = s.H - 16 - 40
    s.state("Hovered", x=28, y=iy, w=40, h=40, radius=20)
    t = s.tooltip("Analysing your songs\n41 of 69", x=48, y=iy - 8 - 40)
    g = d.get(t)
    d.set(t, x=8, y=iy - 8 - g["height"])
    s.pointer(52, iy + 22)
    s.notes.append("The pointer rests on the indicator: the hover layer on its 40 pt circle and the tooltip above it, "
                   "kept inside the window. Its two lines are analysis_notification_title and "
                   "analysis_notification_progress.")
    s.done()
    for state in ("Running", "Paused"):
        s = Window(B, fr, f"analysis_popover_{state.lower()}_default", f"Home, analysis pop-over, {state.lower()}",
                   "default", src.replace("analysis_indicator", "analysis_popover"))
        home(B, s)
        s.shell(analysis=state)
        p = inst(d, "Desktop/Analysis pop-over", s.f, name="Analysis pop-over", State=state, x=16, y=0)
        d.set(p, y=round(s.H - 16 - 40 - 8 - d.get(p)["height"]))
        s.state("Pressed", x=28, y=s.H - 56, w=40, h=40, radius=20)
        s.notes.append("The pop-over's start edge is 16 from the window's and its bottom edge 8 above the indicator, so "
                       "it lies over the rail's foot and the content area. " +
                       ("The wave moves while songs are analysed." if state == "Running" else
                        "Paused: the ring holds, the glyph is pause, the wave lies flat and the button reads Resume."))
        s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Dropping files
def drop_overlay(B, s, kind="Folders"):
    d = B.d
    s.scrim()
    t = inst(d, "Desktop/Drop target", s.f, name="Drop target", Kind=kind, x=24, y=dk.TITLE_STRIP + 24)
    d.set(t, width=s.W - 48, height=s.H - dk.TITLE_STRIP - 48)
    s.bars()
    return t


def build_drop(B):
    d = B.d
    fr = Frames(d, B.ctx, "Dropping files", "drop", spec="Dropping files on the window",
                note="While a drag carrying files is over the window, a scrim and a dashed zone cover it, in any state "
                     "of the app. Dropped folders become music folders and are scanned; dropped audio files play.")
    src = "new on desktop · attic_app::shell::drop_overlay (audio files: playback/OpenWith.kt · OpenWith)"
    s = Window(B, fr, "drop_folders_default", "Home, a folder dragged over the window", "default", src)
    home(B, s)
    s.shell()
    drop_overlay(B, s)
    s.pointer(700, 520)
    s.notes.append("One folder, Tamil, is over the window. On drop it is added as a music folder and scanned, with the "
                   "snackbar \"Added Tamil\"; the app stays on Home.")
    s.done()

    s = Window(B, fr, "drop_empty_default", "Empty library, a folder dragged over the window", "default", src)
    s.playing = False
    col = s.content()
    B.root_bar(col, "Attic")
    box = d.frame(col, name="Empty library", layout="v", gap=0, cross="center", pad=[72, 0, 0, 0], sizing=("fill", "hug"))
    e = inst(d, "Empty state", box, name="Empty state", Art="Clover")
    d.set(e, width=464)
    setp(d, e, Title="No music folders yet", Body="Add the folders that hold your music, or drop them on this window.",
         Icon=d.comp["Icon/folder_open"])
    b = inst(d, "Button", box, name="Add music folder", Style="Filled", Size="Small", Icon="Leading", State="Enabled",
             Squared="False")
    setp(d, b, Label="Add music folder…", Leading_icon=d.comp["Icon/add"])
    s.shell(player=False)
    drop_overlay(B, s)
    s.pointer(700, 520)
    s.notes.append("The library has no folders yet, so nothing is queued and there is no player bar. A folder dropped "
                   "here is the first music folder, the same as choosing one with Add music folder….")
    s.done()
    fr.close()


# ───────────────────────────────────────────────────────────────── Menu bar
MENUS = {
    "Playback": [("Pause", "Space"), ("Next", "⌘→"), ("Previous", "⌘←"), "-", ("Seek Forward", "⇧⌘→"),
                 ("Seek Back", "⇧⌘←"), "-", ("Shuffle", "⌘S"), ("Repeat", "›"), "-", ("Remove from Favourites", "⌘L"), "-",
                 ("Volume Up", "⌘↑"), ("Volume Down", "⌘↓"), ("Mute", "⌥⌘↓"), "-", ("Equaliser…", "⇧⌘E"),
                 ("Sleep Timer…", "⇧⌘T")],
    "File": [("Add Music Folder…", "⌘O"), ("Rescan Library", "⌥⌘R"), "-", ("New Playlist…", "⌘N"), "-", ("Back Up…", None),
             ("Restore…", None), "-", ("Close Window", "⌘W")],
}
MENU_BAR_H = 24


def build_menu_bar(B):
    d = B.d
    fr = Frames(d, B.ctx, "Menu bar", "menu_bar", spec="The menu bar",
                note="The macOS menu bar above the main window, with a menu open. The system draws the bar and its "
                     "menus; they are drawn here to show every item and shortcut. Items that do not apply are disabled, "
                     "not hidden. Windows and Linux have no menu bar: the same commands open from the mark at the top "
                     "of the rail.")
    src = "new on desktop · the platform crate (muda)"
    for which in ("Playback", "File"):
        s = Window(B, fr, f"menu_bar_{which.lower()}_default", f"Menu bar, {which} menu", "default", src,
                   h=800 + MENU_BAR_H, suffix=" under the 24 pt menu bar")
        outer = s.f
        d.set(outer, cornerRadius=0)
        win = d.frame(outer, name="Main window", x=0, y=MENU_BAR_H, w=s.W, h=800, fill="Color/surface", clip=True,
                      radius=dk.WINDOW_RADIUS)
        s.f, s.H = win, 800
        home(B, s)
        s.shell(links=False)
        s.f, s.H = outer, 800 + MENU_BAR_H
        bar = inst(d, "Desktop/macOS menu bar", outer, name="Menu bar", Open=which if which == "Playback" else "None",
                   x=0, y=0)
        d.set(bar, width=s.W)
        b = abs_box(d, outer, d.child(bar, f"Menu · {which}"))
        if which != "Playback":
            hl = d.rect(outer, name=f"Open menu · {which}", w=b["w"], h=b["h"], x=b["x"], y=b["y"],
                        fill="Color/state/pressed", radius=4)
        items = []
        for it in MENUS[which]:
            if it == "-":
                items.append("-")
                continue
            label, key = it
            item = dict(label=label, icon=None, shortcut=key)
            if label == "Shuffle":
                item.update(kind="Checked", icon="shuffle")
            if label == "Next":
                item["state"] = "Hovered"
            items.append(item)
        m = d.frame(outer, name=f"{which} menu", layout="v", w=280, x=b["x"], y=MENU_BAR_H, pad=[8, 0, 8, 0],
                    fill="Color/surface-container", sizing=("fixed", "hug"), clip=True)
        d.set(m, cornerRadius=8)
        effect(d, m, "Elevation/Level 2")
        for it in items:
            if it == "-":
                i = d.instance("Desktop/Menu divider", m, name="Divider")
                d.set(i, sizingH="fill")
                continue
            i = inst(d, "Desktop/Menu item", m, name=it["label"], State=it.get("state", "Default"),
                     Kind=it.get("kind", "Default"))
            d.set(i, sizingH="fill", height=32)
            setp(d, i, Label=it["label"], Show_shortcut=bool(it.get("shortcut")), Show_icon=False)
            if it.get("shortcut"):
                setp(d, i, Shortcut=it["shortcut"])
        if which == "Playback":
            s.pointer(b["x"] + 120, MENU_BAR_H + 8 + 32 + 20)
        s.notes.append({"Playback": "Play / Pause reads Pause while a song plays. Shuffle is ticked while it is on; "
                                    "Repeat opens Off, All and One. The favourite item reads Remove from Favourites "
                                    "because the song is one. Everything but Equaliser… and Sleep Timer… is disabled "
                                    "while nothing is queued.",
                        "File": "Add Music Folder… and Rescan Library do what the rows in Settings > Library do; Back "
                                "Up… and Restore… what the rows in Settings > Backup do. Closing the window leaves the "
                                "app and the music running."}[which])
        s.done()
    fr.close()


AREAS = {"settings": build_settings, "backup": build_backup, "licences": build_licences, "recap": build_recap,
         "analysis": build_analysis, "drop": build_drop, "menu_bar": build_menu_bar}


def build(d: Doc, ctx: dict):
    build_components(d, ctx)
    if ctx.get("only") == {"components"}:
        return
    dk.run_areas(d, ctx, AREAS)
