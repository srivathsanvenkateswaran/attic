"""The components desktop adds to the Expressive set.

Page: Components / Desktop.

Desktop/Title strip        the 28 pt strip across the top of the macOS window, with the traffic lights. Single.
Desktop/Pointer            the mouse pointer, for frames that show a hover or a right click. Single. System chrome.
Desktop/Player bar         ExpressivePlayerBar with the volume button and no gesture inset.  State=Playing|Paused.
                           Cover mode.  Props: Title, Artist, Elapsed, Total
Desktop/State layer        the layer a pointer or the keyboard adds over a component.
                           State=Hovered|Focused|Pressed|Dragged.  Resize the instance to the component it covers
Desktop/Menu item          a menu row, 40 tall.  State=Default|Hovered|Disabled, Kind=Default|Danger|Checked.
                           Props: Label, Shortcut, Show shortcut, Show icon, Icon (swap)
Desktop/Menu divider       the 1 pt rule between groups of menu items, 8 above and below. Single
Desktop/Context menu       a song's menu as a right click opens it. Single (a specimen; screens build theirs with
                           deskkit.Window.menu)
Desktop/Tooltip            the tooltip of an icon-only button.  Props: Label
Desktop/Scrollbar          the overlay scrollbar.  State=Resting|Hovered
Desktop/Dialog             a dialog: title, text, buttons. Single (a specimen; screens build theirs with
                           deskkit.Window.dialog)
Desktop/Volume pop-over    the player bar's volume slider.  State=Default|Muted
Desktop/macOS menu bar     the system menu bar with Attic's menus and its status item.  Open=None|Playback|Status item.
                           System chrome

The page also carries a card of the hover, focus, pressed and disabled states on the kit's own components.
`fixed_scheme_inks` changes two of the Expressive components for desktop's fixed scheme: the playing song's row
(List row/Song, State=Current ...), a playing Instant mix pill and a chosen Sheet/Menu row draw their text and wave in
on-secondary-container.
The screen modules add the menu-bar mini player, the analysis indicator and the drop target to this page.
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from expressive.foundations import DocPage, hrow, vcol, bind_dim
from expressive.components_core import comp, frame, inst, txt, spacer, set_progress, set_cover, PROGRESS
from expressive import tablet as tb

from . import deskkit as dk
from .deskkit import DeskSpec, setp, swap_icon, effect

IB = dict(Style="Standard", Size="Default", Width="Default", State="Enabled")
TRAFFIC = (("Close", "#FF5F57"), ("Minimise", "#FEBC2E"), ("Zoom", "#28C840"))
SONG_MENU = [
    dict(label="Play next", icon="playlist_play"),
    dict(label="Add to queue", icon="queue_music", state="Hovered"),
    dict(label="Add to playlist", icon="playlist_add"),
    dict(label="Start radio", icon="sensors"),
    "-",
    dict(label="Go to album", icon="album"),
    dict(label="Go to artist", icon="person"),
    "-",
    dict(label="Add to favourites", icon="favorite", shortcut="⌘L"),
    dict(label="Language", icon="language"),
    dict(label="Equaliser", icon="equalizer"),
    dict(label="Share", icon="ios_share"),
]


def build(d: Doc, ctx: dict):
    dk.install()
    page = DocPage(d, dk.COMPONENTS_PAGE, "Desktop",
                   "What a window, a mouse and a keyboard add to the Expressive kit: the title strip, the player bar with "
                   "its volume button, hover, focus and pressed states, the context menu, the tooltip, the scrollbar, the "
                   "dialog that takes the place of a bottom sheet, and the menu-bar mini player that stands in for the "
                   "home-screen widget. desktop/DESIGN.md gives every number; the kit is desktop/crates/attic-kit.")
    S = DeskSpec(d, ctx, page)

    # Title strip -------------------------------------------------------------------------------------------
    def title_strip(vp):
        c = comp(d, "Desktop/Title strip", w=1280, h=dk.TITLE_STRIP)
        lights = frame(d, c, "Traffic lights", layout="h", gap=8, x=8, y=8, sizing=("hug", "hug"))
        for name, colour in TRAFFIC:
            d.ellipse(lights, name=name, w=12, h=12, fill=colour, allow_hex=True)
        return c, {}

    S.make("Desktop/Title strip", "Title strip",
           "The top 28 points of the macOS window: the transparent title bar over full-size content. Nothing but the "
           "traffic lights is drawn in it (about x 8 to 60, centred on y 14); it takes the colour of what is under it and "
           "drags the window. It takes the place of the tablet's status bar, so every bar starts at y 28. Windows and "
           "Linux use the system title bar and do not draw it.",
           "the shell (attic-app/src/shell/title_strip.rs)", [dict()], title_strip, single=True, preview=False)

    def pointer(vp):
        c = comp(d, "Desktop/Pointer", w=14, h=20)
        d.vector(c, name="Arrow", path="M1 1 L1 16.5 L5 12.8 L7.9 19 L10.4 17.9 L7.6 11.8 L13 11.8 Z", fill="#000000",
                 stroke="#FFFFFF", stroke_w=1, allow_hex=True)
        return c, {}

    S.make("Desktop/Pointer", "Pointer",
           "The system's arrow pointer, drawn in frames that show a hover, a tooltip or a right click, its tip at the "
           "frame position given. The cursor stays the arrow over buttons, rows and tiles; a pointing hand only over a "
           "text link, an I-beam in a text field, grab and grabbing on a drag handle.",
           "none (system chrome)", [dict()], pointer, single=True, preview=False)

    # Player bar --------------------------------------------------------------------------------------------
    def player_bar(vp):
        playing = vp["State"] == "Playing"
        c = comp(d, "Desktop/Player bar", layout="v", w=1184, sizing=("fixed", "hug"), fill="Color/surface-container",
                 clip=True)
        d.set(c, cornerRadius=[28, 28, 0, 0])
        row = frame(d, c, "Bar", layout="h", h=dk.BAR_H, pad=[0, 16, 0, 16], gap=16, cross="center", sizing=("fill", "fixed"))
        song = frame(d, row, "Song", layout="h", gap=12, cross="center", sizing=("fill", "hug"))
        inst(d, "Cover", song, name="Cover", Kind="Album", Size="56")
        col = frame(d, song, "Text column", layout="v", sizing=("fill", "hug"))
        d.set(col, maxWidth=320)
        t = txt(d, col, "Lights Over the Water", "Kit/Sheet header title", "Color/on-surface", "Title", fill=True, lines=1)
        a = txt(d, col, "Mira Okafor", "Body/Medium", "Color/on-surface-variant", "Artist", fill=True, lines=1)
        mid = frame(d, row, "Controls", layout="v", w=tb.controls_width(1184), gap=0, cross="center", sizing=("fixed", "hug"))
        tr = frame(d, mid, "Transport", layout="h", gap=8, cross="center", sizing=("hug", "hug"))
        prev = inst(d, "Icon button", tr, name="Previous", **IB)
        swap_icon(d, prev, "skip_previous", filled=True)
        play = inst(d, "Play button", tr, name="Play", Size="Large", Playing=str(playing), Ring="False", Tonal="False")
        d.set(play, width=48, height=48)
        d.set(d.child(play, "Glyph"), width=28, height=28)
        if playing:
            bind_dim(d, play, "cornerRadius", "radius/large")
        nxt = inst(d, "Icon button", tr, name="Next", **IB)
        swap_icon(d, nxt, "skip_next", filled=True)
        seek = frame(d, mid, "Seek", layout="h", gap=12, cross="center", sizing=("fill", "hug"))
        el = txt(d, seek, "1:18", "Kit/Figures", "Color/on-surface-variant", "Elapsed")
        pr = inst(d, "Progress/Wavy", seek, name="Progress", Running=str(playing))
        d.set(pr, sizingH="fill")
        to = txt(d, seek, "3:52", "Kit/Figures", "Color/on-surface-variant", "Total")
        tools = frame(d, row, "Tools", layout="h", gap=0, cross="center", main="max", sizing=("fill", "hug"))
        inst(d, "Heart button", tools, name="Heart", Favourite="True")
        for name, lig in (("Queue", "queue_music"), ("Lyrics", "lyrics"), ("Volume", "volume_up")):
            b = inst(d, "Icon button", tools, name=name, **IB)
            swap_icon(d, b, lig)
        return c, {"t": t, "a": a, "el": el, "to": to}

    S.make("Desktop/Player bar", "Player bar",
           "The playing song, along the bottom of the content area while a song is queued: an 80 pt row on the cover "
           "scheme's surface container, from the rail to the window's end edge, its top corners 28. Start: the cover at "
           "56, title over artist (at most 320); a click on them opens Now Playing. Centre: previous, play or pause (48, "
           "round while paused, 16 corners while playing) and next, over the elapsed time, the wavy progress and the "
           "length. The centre group is 36 % of the bar, at least 320 and at most 480. End: favourite, queue, lyrics and, "
           "new on desktop, volume, which opens the volume pop-over.",
           "attic_kit::player_bar", [dict(State=s) for s in ("Playing", "Paused")], player_bar, cover=True,
           props=[("Title", "text", "t", None, None), ("Artist", "text", "a", None, None),
                  ("Elapsed", "text", "el", None, None), ("Total", "text", "to", None, None)], preview_wrap=1600,
           ports="ui/expressive/ExpressivePlayerBar.kt · ExpressivePlayerBar")
    for v in ctx["components"]["Desktop/Player bar"]["variants"].values():
        set_progress(d, d.child(v, "Progress"), PROGRESS)

    # State layer -------------------------------------------------------------------------------------------
    def state_layer(vp):
        st = vp["State"]
        if st == "Focused":
            c = comp(d, "Desktop/State layer", w=128, h=56)
            ring = d.rect(c, name="Ring", w=128, h=56, x=0, y=0, stroke="Color/secondary", stroke_w=2, radius=14,
                          constraints={"horizontal": "scale", "vertical": "scale"})
            d.set(ring, strokeAlign="inside")
            d.rect(c, name="Layer", w=120, h=48, x=4, y=4, fill="Color/state/focus", radius=12,
                   constraints={"horizontal": "scale", "vertical": "scale"})
            return c, {}
        c = comp(d, "Desktop/State layer", w=120, h=48, fill={"Hovered": "Color/state/hover", "Pressed": "Color/state/pressed",
                                                               "Dragged": "Color/state/dragged"}[st], radius=12)
        if st == "Dragged":
            effect(d, c, "Elevation/Level 3")
        return c, {}

    S.make("Desktop/State layer", "State layer",
           "What a pointer or the keyboard adds over a component, in the component's content colour and clipped to its "
           "shape: hovered 8 %, focused 10 % with a 2 pt secondary ring 2 pt outside the shape, pressed 10 %, dragged "
           "16 % with Elevation level 3. It fades on fastEffects; there is no ripple. The ring shows only when a key "
           "moved the focus. Resize an instance to the component it covers and give it that component's corners.",
           "attic_kit::state_layer", [dict(State=s) for s in ("Hovered", "Focused", "Pressed", "Dragged")], state_layer)

    # Menu --------------------------------------------------------------------------------------------------
    def menu_item(vp):
        st, kind = vp["State"], vp["Kind"]
        ink = {"Danger": "Color/error"}.get(kind, "Color/on-surface")
        glyph = {"Danger": "Color/error", "Checked": "Color/primary"}.get(kind, "Color/on-surface-variant")
        if st == "Disabled":
            ink = glyph = "Color/state/disabled-content"
        c = comp(d, "Desktop/Menu item", layout="h", w=280, h=40, gap=12, pad=[0, 12, 0, 12], cross="center",
                 fill="Color/state/hover" if st == "Hovered" else None)
        lay = {"i": d.icon(c, "delete" if kind == "Danger" else ("shuffle" if kind == "Checked" else "playlist_play"),
                           color=glyph, name="Icon")}
        lay["l"] = txt(d, c, {"Danger": "Delete playlist", "Checked": "Smart shuffle"}.get(kind, "Play next"),
                       "Label/Large", ink, "Label", fill=True, lines=1)
        lay["s"] = txt(d, c, "⌘L", "Label/Medium", "Color/on-surface-variant" if st != "Disabled" else ink, "Shortcut")
        if kind == "Checked":
            d.icon(c, "check", size=20, color="Color/primary", name="Tick")
        return c, lay

    S.make("Desktop/Menu item", "Menu item",
           "A menu row on desktop: 40 tall, 12 in, a 24 pt glyph in on-surface-variant, the label in label large, and "
           "the item's shortcut at the end in label medium, on-surface-variant, where it has one. Hovered or moved to "
           "with the arrow keys it takes the hover layer. Danger turns glyph and label to the error colour. Checked is "
           "an on/off item that is on: the glyph in primary and a tick at the end. Disabled is content at 38 %.",
           "attic_kit::menu_item",
           [dict(State=s, Kind=k) for k in ("Default", "Danger", "Checked") for s in ("Default", "Hovered", "Disabled")],
           menu_item, props=[("Label", "text", "l", None, None), ("Shortcut", "text", "s", None, None),
                             ("Show shortcut", "boolean", "s", None, None), ("Show icon", "boolean", "i", None, None),
                             ("Icon", "instanceSwap", "i", None, None)], preview_wrap=1000,
           ports="ui/expressive/Surfaces.kt · ExpressiveMenuItem")

    def divider(vp):
        c = comp(d, "Desktop/Menu divider", layout="v", w=280, pad=[8, 0, 8, 0], sizing=("fixed", "hug"))
        r = d.rect(c, name="Rule", w=280, h=1, fill="Color/outline-variant")
        d.set(r, sizingH="fill")
        return c, {}

    S.make("Desktop/Menu divider", "Menu divider",
           "The rule between groups of items in a menu: 1 pt in outline-variant, 8 above and below, edge to edge.",
           "attic_kit::menu_divider", [dict()], divider, single=True, preview=False)

    def context_menu(vp):
        c = comp(d, "Desktop/Context menu", layout="v", w=280, pad=[8, 0, 8, 0], fill="Color/surface-container",
                 sizing=("fixed", "hug"), clip=True)
        bind_dim(d, c, "cornerRadius", "radius/large")
        effect(d, c, "Elevation/Level 2")
        for it in SONG_MENU:
            if it == "-":
                i = d.instance("Desktop/Menu divider", c, name="Divider")
            else:
                i = inst(d, "Desktop/Menu item", c, name=it["label"], State=it.get("state", "Default"), Kind="Default")
                setp(d, i, Label=it["label"], Show_shortcut=bool(it.get("shortcut")))
                if it.get("shortcut"):
                    setp(d, i, Shortcut=it["shortcut"])
                swap_icon(d, i, it["icon"])
            d.set(i, sizingH="fill")
        return c, {}

    S.make("Desktop/Context menu", "Context menu",
           "The menu a right click opens on a song row, a tile or a collection row, and the same menu under its overflow "
           "button: surface container, 16 corners, Elevation level 2, 8 above and below the items, 280 wide (196 to "
           "320 by its longest row). Its top start corner is at the pointer, moved to stay 8 inside the window. It "
           "takes the place of Android's track menu sheet; the sheet's quick actions are ordinary items here. Over Now "
           "Playing, the queue or lyrics it is drawn on the cover's scheme.",
           "attic_kit::menu", [dict()], context_menu, single=True, preview_wrap=700,
           ports="ui/expressive/ExpressiveSheets.kt · ExpressiveTrackMenu and Surfaces.kt · ExpressiveMenu")

    # Tooltip, scrollbar ------------------------------------------------------------------------------------
    def tooltip(vp):
        c = comp(d, "Desktop/Tooltip", layout="h", pad=[4, 8, 4, 8], fill="Color/inverse-surface", sizing=("hug", "hug"))
        bind_dim(d, c, "cornerRadius", "radius/extra-small")
        effect(d, c, "Elevation/Level 2")
        return c, {"l": txt(d, c, "Next ⌘→", "Body/Small", "Color/inverse-on-surface", "Label")}

    S.make("Desktop/Tooltip", "Tooltip",
           "The name of an icon-only button, and its shortcut where it has one, shown 600 ms after the pointer rests on "
           "it, 8 under the button and centred on it (above it where there is no room). Inverse surface, 4 corners, 8 "
           "by 4 padding, body small in inverse-on-surface. A one-line title that is cut short shows its full text the "
           "same way.",
           "attic_kit::tooltip", [dict()], tooltip, single=True, props=[("Label", "text", "l", None, None)],
           preview_wrap=600)

    def scrollbar(vp):
        hovered = vp["State"] == "Hovered"
        c = comp(d, "Desktop/Scrollbar", w=12, h=200)
        th = d.rect(c, name="Thumb", w=8, h=72, x=2, y=24, fill="Color/on-surface", radius=4)
        d.set(th, opacity=0.5 if hovered else 0.3)
        return c, {}

    S.make("Desktop/Scrollbar", "Scrollbar",
           "The overlay scrollbar of every scrolling page, pane and dialog: no track, an 8 pt thumb with round ends in "
           "on-surface at 30 %, 2 from the edge, at least 32 long. It shows while the content scrolls or the pointer is "
           "within 16 of the edge and fades out 1200 ms later. Hovered or dragged it is on-surface at 50 %.",
           "attic_kit::scrollbar", [dict(State=s) for s in ("Resting", "Hovered")], scrollbar, preview_wrap=600)

    # Dialog ------------------------------------------------------------------------------------------------
    def dialog(vp):
        c = comp(d, "Desktop/Dialog", layout="v", w=400, gap=16, pad=24, fill="Color/surface-container-high",
                 sizing=("fixed", "hug"))
        bind_dim(d, c, "cornerRadius", "radius/extra-large")
        effect(d, c, "Elevation/Level 3")
        txt(d, c, "Delete playlist?", "Headline/Small Emphasized", "Color/on-surface", "Title", fill=True)
        b = txt(d, c, "“Late drive” will be removed. The songs stay in your library.", "Body/Medium",
                "Color/on-surface-variant", "Body", fill=True)
        d.set(b, textAutoResize="height")
        row = frame(d, c, "Actions", layout="h", gap=8, main="max", cross="center", pad=[8, 0, 0, 0], sizing=("fill", "hug"))
        for label, style in (("Cancel", "Text"), ("Delete", "Text danger")):
            i = inst(d, "Button", row, name=label, Style=style, Size="Small", Icon="None", State="Enabled", Squared="False")
            setp(d, i, Label=label)
        return c, {}

    S.make("Desktop/Dialog", "Dialog",
           "Every Android bottom sheet that holds content or controls, and every alert, is a dialog on desktop: centred "
           "in the window over the scrim (black at 32 %), surface container high, 28 corners, 24 padding, Elevation "
           "level 3, at most 560 wide (400 for a short form such as New playlist, 720 for the equaliser). Title in "
           "headline small emphasised; text buttons at the end, the confirming one last. Esc and a click on the scrim cancel; "
           "Enter confirms. Group cells inside a dialog are surface container highest.",
           "attic_kit::dialog", [dict()], dialog, single=True, preview_wrap=700,
           ports="ui/expressive/Surfaces.kt · ExpressiveDialog and ExpressiveSheet")

    # Volume pop-over ---------------------------------------------------------------------------------------
    def volume(vp):
        muted = vp["State"] == "Muted"
        c = comp(d, "Desktop/Volume pop-over", w=48, h=160, fill="Color/surface-container-high", radius=24)
        effect(d, c, "Elevation/Level 2")
        level = 0.0 if muted else 0.64
        hy = 22 + 76 * (1 - level)                       # the handle's centre
        if hy - 8 > 14:
            d.rect(c, name="Track", w=4, h=round(hy - 8 - 14, 1), x=22, y=14, fill="Color/outline-variant", radius=2)
        if 106 - (hy + 8) > 0:
            d.rect(c, name="Active track", w=4, h=round(106 - (hy + 8), 1), x=22, y=round(hy + 8, 1), fill="Color/primary",
                   radius=2)
        d.rect(c, name="Handle", w=28, h=4, x=10, y=round(hy - 2, 1), fill="Color/primary", radius=2)
        holder = frame(d, c, "Mute button", w=48, h=48, x=0, y=112)
        b = inst(d, "Icon button", holder, name="Mute", x=0, y=0, **IB)
        swap_icon(d, b, "volume_up")
        if muted:
            # The font has no muted glyph: volume_up at 38 % with a slash drawn over it.
            d.set(d.child(b, "Icon"), opacity=0.38)
            d.vector(holder, name="Slash", path="M4 4 L20 20", x=12, y=12, stroke="Color/on-surface-variant", stroke_w=2,
                     strokeCap="round")
        return c, {}

    S.make("Desktop/Volume pop-over", "Volume pop-over",
           "Opens 8 above the player bar, centred on its volume button: surface container high on the cover's scheme, "
           "48 by 160 with round ends, Elevation level 2. A vertical slider (the seek bar's parts on end: a 28 by 4 "
           "handle in primary, the part below it in primary, the part above in outline-variant) over the button that "
           "mutes. The wheel over the button or the pop-over changes the volume by 5 %; so do ⌘↑ and ⌘↓. The font has "
           "no muted glyph, so a muted volume is volume_up at 38 % with a slash drawn over it.",
           "attic_kit::volume_popover", [dict(State=s) for s in ("Default", "Muted")], volume, cover=True,
           preview_wrap=600)

    # macOS menu bar ----------------------------------------------------------------------------------------
    def menu_bar(vp):
        c = comp(d, "Desktop/macOS menu bar", layout="h", w=1280, h=24, gap=0, pad=[0, 12, 0, 12], cross="center",
                 fill="Color/surface-container")
        left = frame(d, c, "Menus", layout="h", gap=0, cross="center", sizing=("fill", "fill"))
        for i, m in enumerate(("Attic", "File", "Edit", "Playback", "View", "Window", "Help")):
            on = vp["Open"] == m
            box = frame(d, left, f"Menu · {m}", layout="h", pad=[0, 10, 0, 10], cross="center", sizing=("hug", "fill"),
                        fill="Color/state/pressed" if on else None, radius=4)
            txt(d, box, m, "Label/Large Emphasized" if i == 0 else "Body/Medium", "Color/on-surface", "Title")
        right = frame(d, c, "Status items", layout="h", gap=4, cross="center", main="max", sizing=("hug", "fill"))
        box = frame(d, right, "Status item · Attic", layout="h", pad=[0, 8, 0, 8], cross="center", sizing=("hug", "fill"),
                    fill="Color/state/pressed" if vp["Open"] == "Status item" else None, radius=4)
        tb.mark(d, box, 16, "Color/on-surface")
        txt(d, right, "Thu 26 Nov  10:24", "Body/Medium", "Color/on-surface", "Clock")
        return c, {}

    S.make("Desktop/macOS menu bar", "macOS menu bar",
           "The system's menu bar with Attic in front: the app menu, File, Edit, Playback, View, Window and Help, and "
           "Attic's status item (the Headroom mark as a template image) among the system's at the end. It is the "
           "system's chrome, drawn here only to show where the menus and the menu-bar mini player open. "
           "desktop/DESIGN.md › The menu bar lists every item and shortcut.",
           "the platform crate (muda, tray-icon)", [dict(Open=o) for o in ("None", "Playback", "Status item")], menu_bar,
           preview_wrap=1400)

    states_card(d, ctx, page)
    fixed_scheme_inks(d, ctx)
    # The components the screen modules own, made here so every module can place them whatever the build order:
    # the analysis indicator, pop-over and row, the folder row, the drop target and the About window.
    from . import screens_settings
    screens_settings.build_components(d, ctx)


def fixed_scheme_inks(d: Doc, ctx: dict):
    """The playing song's row and a playing instant mix pill take on-secondary-container for their title, second line
    and wave. Android draws the title in on-surface and the wave in primary, which the wallpaper's scheme carries; on
    desktop's fixed scheme they fall to 3.7:1 and 2:1 on the secondary container (desktop/DESIGN.md, Differences
    from Android). The Android file keeps Android's inks."""
    ink = V("Color/on-secondary-container")
    C = ctx["components"]
    for name, v in C["List row/Song"]["variants"].items():
        if "State=Current" not in name:
            continue
        for layer in ("Title", "Subtitle"):
            for i in d.find(v, name=layer, type="TEXT", limit=4):
                d.set(i, fill=ink)
        for i in d.find(v, name="Wave line", limit=4):
            d.set(i, stroke=ink)
    for name, v in C["Instant mix pill"]["variants"].items():
        if name == "Now=True":
            for i in d.find(v, name="Title", type="TEXT", limit=2):
                d.set(i, fill=ink)
    for name, v in C["Sheet/Menu row"]["variants"].items():          # a chosen row in a dialog (the song's language)
        if "Selected=True" in name:
            for i in d.find(v, type="TEXT", limit=6):
                d.set(i, fill=ink)


def states_card(d: Doc, ctx: dict, page: DocPage):
    """Hover, focus, pressed and disabled on the kit's own components, each drawn as the component with the state
    layer over it."""
    card = page.card("Hover, focus, pressed and disabled",
                     "Every clickable thing on desktop has these states. The layer is the component's content colour at "
                     "8 % (hovered), 10 % (focused, pressed) or 16 % (dragged), clipped to the component's shape. Focus "
                     "adds the ring. Disabled draws the content at 38 % and a filled or tonal container as on-surface at "
                     "12 %. Rows and tiles take the layer over their whole cell; an icon button over its 40 pt circle.",
                     "Spec: desktop/DESIGN.md › State layers")
    for theme in ("Light", "Dark"):
        box = d.frame(card, name="Dark preview" if theme == "Dark" else "States", layout="v", gap=24, pad=24,
                      fill="Color/surface", radius=12, sizing=("hug", "hug"))
        if theme == "Dark":
            for m in d.mode_collections:
                d.set_mode(box, m, "Dark")
            d.text(box, "Dark", style="Doc/Label", color="Color/on-surface-variant", name="Mode label")
        for target in ("Button", "Icon button", "Chip", "Song row", "Tile"):
            row = hrow(d, box, f"{target} states", gap=32, cross="center")
            lab = d.text(row, target, style="Doc/Label", color="Color/on-surface-variant", name="Target")
            d.set(lab, sizingH="fixed", width=120)
            for st in ("Enabled", "Hovered", "Focused", "Pressed", "Disabled"):
                if target in ("Chip", "Song row", "Tile") and st == "Disabled":
                    continue
                cell = d.frame(row, name=f"{target} · {st}", sizing=("hug", "hug"), layout="v", gap=8, cross="center")
                holder = d.frame(cell, name="Holder", layout="h", pad=6, sizing=("hug", "hug"))
                if target == "Button":
                    i = inst(d, "Button", holder, name="Button", Style="Filled", Size="Small", Icon="None",
                             State="Disabled" if st == "Disabled" else "Enabled", Squared="False")
                    setp(d, i, Label="Play")
                    radius = 20
                elif target == "Icon button":
                    i = inst(d, "Icon button", holder, name="Icon button", Style="Standard", Size="Default",
                             Width="Default", State="Disabled" if st == "Disabled" else "Enabled")
                    swap_icon(d, i, "queue_music")
                    radius = 20
                elif target == "Chip":
                    i = inst(d, "Filter chip", holder, name="Chip", Selected="False")
                    setp(d, i, Label="Albums")
                    radius = 8
                elif target == "Song row":
                    i = inst(d, "List group/Cell", holder, name="Cell", Position="Single", Surface="Default")
                    d.set(i, width=320)
                    r = d.child(i, "Row")
                    setp(d, r, Lead="Cover", State="Default")
                    setp(d, r, Title="Porch Light", Subtitle="Mira Okafor")
                    set_cover(d, r, 0)
                    radius = 20
                else:
                    i = inst(d, "Tile", holder, name="Tile", Kind="Album", Now_playing="False")
                    setp(d, i, Title="Paper Lanterns", Subtitle="Mira Okafor")
                    set_cover(d, i, 0)
                    radius = 16
                if st in ("Hovered", "Focused", "Pressed"):
                    g = d.get(i)
                    w, h = g["width"], g["height"]
                    ix, iy, iw, ih = 6, 6, w, h
                    if target == "Icon button":                     # the 40 pt circle inside the 48 target
                        ix, iy, iw, ih = 6 + (w - 40) / 2, 6 + (h - 40) / 2, 40, 40
                    if target == "Chip":                            # the 32 pt chip inside its 48 target
                        iy, ih = 6 + (h - 32) / 2, 32
                    o = 4 if st == "Focused" else 0
                    sl = inst(d, "Desktop/State layer", holder, name=f"State · {st}", State=st)
                    d.set(sl, absolute=True, x=ix - o, y=iy - o, width=iw + 2 * o, height=ih + 2 * o)
                    if st == "Focused":
                        d.set(d.child(sl, "Layer"), cornerRadius=radius)
                        d.set(d.child(sl, "Ring"), cornerRadius=radius + 2)
                    else:
                        d.set(sl, cornerRadius=radius)
                d.text(cell, st, style="Doc/Caption", color="Color/on-surface-variant", name="State")
    page.done(card)
