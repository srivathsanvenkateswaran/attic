"""What the desktop screen modules share: the window sizes of desktop/DESIGN.md, a window frame with the
title strip, the rail and the player bar, and the overlays desktop adds (scrim, dialog, menu, tooltip, hover and
focus marks, the pointer).

Lengths are logical points. A frame is one window: 1280 x 800 (the default), 960 x 640 (the minimum) or
1600 x 1000 (a large window).

Desktop is the tablet's expanded layout, so the layouts come from expressive/tablet.py: `install()` registers the
desktop sizes with figbuild.tabletkit, points its frames at the Screens page and gives tablet.py's builders the
title strip (28) where a tablet has its status bar (24) and no gesture inset. Nothing in ../expressive/ is edited;
the values are set for this build's process only. After `install()`:

    fr = Frames(d, ctx, "Home", "home", spec="Home", note="...")
    s = Window(B, fr, "home_default", "Home", "default", "ui/expressive/ExpressiveHome.kt · ExpressiveHome")
    col = s.content()
    B.root_bar(col, "Attic")
    tb.home_content(B, s, col, full=False)        # any builder of expressive/tablet.py takes a Window
    s.shell()                                      # player bar, rail, title strip
    s.done()
    fr.close()                                     # Dark copies, the section, ready for development
"""
from __future__ import annotations

from figbuild.kit import Doc, V
from figbuild import tabletkit as tk
from expressive import tablet as tb
from expressive.components_core import (comp, frame, inst, txt, set_cover, spacer, set_progress, PROGRESS, vname,
                                        MAX_SET_W)
from expressive.foundations import DocPage, hrow, bind_dim, bind_dimension_tokens

TITLE_STRIP = 28                 # the macOS title strip; takes the place of the tablet's status bar
RAIL_W = 96
BAR_H = 80
MARGIN = 24
EXTRA = MARGIN - 16              # what a page adds to the 16 its components carry
SIZES = {
    "default": (1280, 800, "1280 × 800"),      # the window as it opens
    "minimum": (960, 640, "960 × 640"),        # the smallest window
    "wide": (1600, 1000, "1600 × 1000"),       # a large window
}
PAGE = "Screens"
COMPONENTS_PAGE = "Components / Desktop"
EXPORT_SCALE = 2.0
SPEC = "desktop/DESIGN.md"
WINDOW_RADIUS = 10               # the corner macOS gives a window
SRC = "ui/expressive/"


def install():
    """Register the desktop sizes and insets with the tablet builders. Safe to call more than once."""
    tk.SIZES.update(SIZES)
    tk.PAGE = PAGE
    tb.STATUS_H = TITLE_STRIP
    tb.GESTURE_H = 0


def setp(d: Doc, iid: int, **values):
    tb.setp(d, iid, **values)


def swap_icon(d: Doc, iid: int, lig: str, filled=False, layer="Icon"):
    tb.swap_icon(d, iid, lig, filled=filled, layer=layer)


def effect(d: Doc, ids, name: str):
    d.cmd("style.apply", ids=ids if isinstance(ids, list) else [ids], style=d.effect_styles[name])


class Frames(tk.Frames):
    """One section of the Screens page: frames left to right, Light row above the Dark copies. `spec` is the
    heading of desktop/DESIGN.md the section draws."""

    def __init__(self, d: Doc, ctx: dict, name: str, key: str, note: str | None = None, spec: str | None = None):
        install()
        super().__init__(d, ctx, name, key, note)
        self.spec = spec or name

    def annotate(self, key: str, *notes: str, shell: str | None = None):
        d = self.d
        s = d.screens[key]
        d.annotate(s["light"], f"Ports: {s['source']}", "Source")
        d.annotate(s["light"], f"Spec: {SPEC} › {self.spec}", "Source")
        if shell:
            d.annotate(s["light"], "Shell: desktop/DESIGN.md › App structure (ports ui/expressive/ExpressiveWideShell.kt "
                                   "· ExpressiveWideShell)", "Source")
        for n in notes:
            d.annotate(s["light"], n, "Content")


class Window(tb.Screen):
    """One desktop window. The content first, then `shell()` on top: player bar, rail, title strip. An overlay
    (Now Playing, the queue, lyrics) calls `bars()` alone, which draws the title strip."""

    def __init__(self, B, fr: Frames, key: str, screen: str, size: str, source: str, *, tab="Home", fill=None, h=None,
                 suffix=""):
        install()
        super().__init__(B, fr, key, screen, size, source, tab=tab, fill=fill, h=h, suffix=suffix)
        self.d.set(self.f, cornerRadius=WINDOW_RADIUS)
        self.playing = True

    @property
    def bottom(self) -> float:
        """What a page leaves clear at its end: the player bar while a song is queued."""
        return BAR_H if self.playing else 0

    def shell(self, *, player=True, rail=True, links=True, analysis=None, state="Playing"):
        """`analysis`: None, "Running" or "Paused" draws the indicator at the rail's foot."""
        d, f, W, H = self.d, self.f, self.W, self.H
        L = self.B.links if links else []
        self.shell_src = "shell"
        if player:
            b = inst(d, "Desktop/Player bar", f, name="Player bar", State=state, x=self.x0, y=H - BAR_H)
            d.set(b, width=self.cw)
            d.set(d.child(b, "Controls"), width=tb.controls_width(self.cw))
            set_progress(d, d.child(b, "Progress"), PROGRESS)
            L.append((self.key, d.child(b, "Song"), f"now_playing_up_next_{self.size}", "open"))
        if rail:
            r = inst(d, "Navigation rail", f, name="Navigation rail", Selected=self.tab, x=0, y=TITLE_STRIP)
            d.set(r, height=H - TITLE_STRIP)
            for dest, stem in (("Home", "home"), ("Search", "search"), ("Library", "library")):
                if f"{stem}_{self.size}" != self.key:
                    L.append((self.key, d.child(r, f"Item {dest}"), f"{stem}_{self.size}", "tab"))
            if analysis and "Desktop/Analysis indicator" in d.comp:
                inst(d, "Desktop/Analysis indicator", f, name="Analysis indicator", State=analysis,
                     x=(RAIL_W - 40) / 2, y=H - 16 - 40)
        self.bars()

    def bars(self):
        d = self.d
        s = d.instance("Desktop/Title strip", self.f, name="Title strip", x=0, y=0)
        d.set(s, width=self.W)

    # ------------------------------------------------------------------ overlays
    def scrim(self, name="Scrim") -> int:
        """The flat scrim behind a dialog: black at 32 % over the whole window."""
        r = self.d.rect(self.f, name=name, w=self.W, h=self.H, x=0, y=0, fill="Color/scrim")
        self.d.set(r, opacity=0.32)
        return r

    def dialog(self, title: str | None, w: float = 400, *, y: float | None = None, cover=False, gap=16, pad=24,
               name="Dialog") -> int:
        """A dialog centred in the window over the scrim: surface container high, 28 corners, 24 padding, Elevation
        level 3. Returns its column; call `centre(dialog)` once it is filled if `y` was not given."""
        d = self.d
        self.scrim()
        dlg = d.frame(self.f, name=name, layout="v", w=w, x=round((self.W - w) / 2), y=y if y is not None else 120,
                      gap=gap, pad=pad, fill="Color/surface-container-high", sizing=("fixed", "hug"), clip=True)
        bind_dim(d, dlg, "cornerRadius", "radius/extra-large")
        effect(d, dlg, "Elevation/Level 3")
        if cover:
            d.set_mode(dlg, "Color", "Cover")
        if title:
            txt(d, dlg, title, "Headline/Small Emphasized", "Color/on-surface", "Title", fill=True)
        return dlg

    def centre(self, node: int):
        g = self.d.get(node)
        self.d.set(node, y=round(TITLE_STRIP / 2 + (self.H - g["height"]) / 2))

    def dialog_actions(self, dlg: int, *buttons: tuple[str, str], enabled=True) -> int:
        """The dialog's buttons, at the end: (label, style) with style Text, Tonal, Filled or Text danger."""
        d = self.d
        row = d.frame(dlg, name="Actions", layout="h", gap=8, main="max", cross="center", sizing=("fill", "hug"))
        for i, (label, style) in enumerate(buttons):
            last = i == len(buttons) - 1
            b = inst(d, "Button", row, name=label, Style=style, Size="Small", Icon="None",
                     State="Enabled" if (enabled or not last) else "Disabled", Squared="False")
            setp(d, b, Label=label)
        return row

    def menu(self, items: list, *, x: float, y: float, w: float = 280, cover=False, name="Menu") -> int:
        """A menu at x, y, kept inside the window. `items` are "-" for a divider or dicts: label, icon (ligature or
        None), shortcut, state (Default, Hovered, Disabled), kind (Default, Danger, Checked), filled."""
        d = self.d
        m = d.frame(self.f, name=name, layout="v", w=w, x=x, y=y, pad=[8, 0, 8, 0], fill="Color/surface-container",
                    sizing=("fixed", "hug"), clip=True)
        bind_dim(d, m, "cornerRadius", "radius/large")
        effect(d, m, "Elevation/Level 2")
        if cover:
            d.set_mode(m, "Color", "Cover")
        for it in items:
            if it == "-":
                i = d.instance("Desktop/Menu divider", m, name="Divider")
                d.set(i, sizingH="fill")
                continue
            i = inst(d, "Desktop/Menu item", m, name=it["label"], State=it.get("state", "Default"),
                     Kind=it.get("kind", "Default"))
            d.set(i, sizingH="fill")
            setp(d, i, Label=it["label"], Show_shortcut=bool(it.get("shortcut")), Show_icon=it.get("icon") is not None)
            if it.get("shortcut"):
                setp(d, i, Shortcut=it["shortcut"])
            if it.get("icon"):
                swap_icon(d, i, it["icon"], filled=bool(it.get("filled")))
        g = d.get(m)
        nx = min(max(8, x), self.W - w - 8)
        ny = min(max(TITLE_STRIP + 4, y), self.H - g["height"] - 8)
        if (nx, ny) != (x, y):
            d.set(m, x=nx, y=ny)
        return m

    def tooltip(self, label: str, *, x: float, y: float) -> int:
        """A tooltip whose top centre is at x, y (8 under its anchor)."""
        d = self.d
        t = d.instance("Desktop/Tooltip", self.f, name=f"Tooltip · {label}", x=x, y=y)
        setp(d, t, Label=label)
        d.set(t, x=round(x - d.get(t)["width"] / 2))
        return t

    def state(self, kind: str, *, x: float, y: float, w: float, h: float, radius: float = 0, parent=None) -> int:
        """A state layer drawn over a component in the frame: kind is Hovered, Focused, Pressed or Dragged. Focused
        adds the 2 pt ring 2 pt outside the shape."""
        d = self.d
        o = 4 if kind == "Focused" else 0
        i = inst(d, "Desktop/State layer", parent or self.f, name=f"State · {kind}", State=kind, x=x - o, y=y - o)
        d.set(i, width=w + 2 * o, height=h + 2 * o)
        if kind == "Focused":
            d.set(d.child(i, "Layer"), cornerRadius=radius)
            d.set(d.child(i, "Ring"), cornerRadius=radius + 2)
        else:
            d.set(i, cornerRadius=radius)
        return i

    def pointer(self, x: float, y: float) -> int:
        """The mouse pointer, its tip at x, y."""
        return self.d.instance("Desktop/Pointer", self.f, name="Pointer", x=x, y=y)

    def scrollbar(self, *, x: float, y: float, h: float, thumb: float, at: float = 0, hovered=False) -> int:
        """The overlay scrollbar: a track `h` tall with its 8 pt thumb `thumb` long, `at` points from the top."""
        d = self.d
        t = d.frame(self.f, name="Scrollbar", w=12, h=h, x=x, y=y)
        th = d.rect(t, name="Thumb", w=8, h=thumb, x=2, y=at, fill="Color/on-surface", radius=4)
        d.set(th, opacity=0.5 if hovered else 0.3)
        return t


def builder(d: Doc, ctx: dict) -> "tb.Builder":
    """The one Builder every desktop screen module shares, so prototype links can cross modules (flows.py wires
    them once every frame exists)."""
    install()
    if ctx.get("desk_builder") is None or ctx["desk_builder"].d is not d:
        ctx["desk_builder"] = tb.Builder(d, ctx)
    return ctx["desk_builder"]


def run_areas(d: Doc, ctx: dict, areas: dict):
    """Run a screen module's areas ({key: function(B)}), or those named in ctx["only"]."""
    import time
    B = builder(d, ctx)
    only = ctx.get("only")
    for key, fn in areas.items():
        if only and key not in only:
            continue
        t = time.time()
        fn(B)
        print(f"    {key:22s} {time.time() - t:6.1f}s", flush=True)


class DeskSpec:
    """Builds a desktop component's variants, combines them, adds properties and lays out its spec card on the
    Components / Desktop page (as expressive.components_core.Spec does, with the kit function as the source)."""

    def __init__(self, d: Doc, ctx: dict, page: DocPage):
        self.d, self.ctx, self.page = d, ctx, page
        ctx.setdefault("components", {})

    def make(self, name: str, title: str, description: str, kit: str, variants: list, builder, *, props=(),
             cover=False, preview=True, preview_wrap=None, single=False, ports: str | None = None):
        d = self.d
        made, layers = [], []
        for vp in variants:
            cid, lay = builder(vp)
            if cover:
                d.set_mode(cid, "Color", "Cover")
            if not single:
                d.set(cid, name=vname(vp))
            made.append(cid)
            layers.append(lay)
        source = f"Kit: {kit}. Spec: {SPEC}." + (f" Ports {ports}." if ports else " New on desktop.")
        desc = f"{description} {source}"
        if single:
            sid = made[0]
            d.set(sid, name=name, description=desc)
            d.register(name, sid)
        else:
            sid = d.combine(name, made, description=desc)
            d.set(made, description=desc)
            d.set(sid, fill=V("Color/surface"), maxWidth=None)
            if cover:
                d.set_mode(sid, "Color", "Cover")
            if d.get(sid)["width"] > MAX_SET_W:
                d.set(sid, sizingH="fixed", width=MAX_SET_W)
        names = {}
        for pname, ptype, key, default, preferred in [(*p, None, None)[:5] if len(p) < 5 else p for p in props]:
            holders = [lay[key] for lay in layers if key in lay]
            if not holders:
                continue
            args = {"layer": holders[0]}
            if default is not None:
                args["default"] = default
            if preferred:
                args["preferred"] = preferred
            pn = d.prop(sid, pname, ptype, **args)
            names[pname] = pn
            field = {"text": "characters", "boolean": "visible", "instanceSwap": "mainComponent"}[ptype]
            for lid in holders[1:]:
                d.bind_prop(lid, pn, field)
        d.props[name] = list(names)
        bind_dimension_tokens(d, self.ctx, roots=[sid])
        self.ctx["components"][name] = {"id": sid, "variants": dict(zip([vname(v) for v in variants], made)),
                                        "props": tb._Identity({n: n.split("#")[0] for n in names}), "source": source}
        card = self.page.card(title, description, source)
        d.cmd("node.reparent", ids=[sid], parent=card)
        if preview:
            width = preview_wrap or min(MAX_SET_W, max(600, d.get(sid)["width"]))
            pv = hrow(d, card, "Dark preview", gap=24, wrap=width, pad=24, fill="Color/surface", radius=12)
            for m in d.mode_collections:
                d.set_mode(pv, m, "Dark")
            if cover:
                d.set_mode(pv, "Color", "Cover")
            label = d.text(pv, "Dark", style="Doc/Label", color="Color/on-surface-variant", name="Mode label")
            d.set(label, sizingH="fixed", width=width - 48)
            text_keys = [(names[p[0]], p[2]) for p in props if p[1] == "text" and p[0] in names]
            for cid, lay in zip(made, layers):
                i = d.instance(cid, pv)
                over = {pn: d.get(lay[key])["characters"] for pn, key in text_keys if key in lay}
                if over:
                    d.cmd("instance.setProperties", ids=[i], properties=over)
        self.page.done(card)
        return sid
