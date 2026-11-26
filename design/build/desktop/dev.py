"""Draw one desktop screen module on a saved base file, to iterate without rebuilding the components.

    cd design/build
    python3 -m desktop.dev --make-base /tmp/attic-design/desktop-base.figcraft          # once, about a minute
    python3 -m desktop.dev screens_browse --base /tmp/attic-design/desktop-base.figcraft \
        --out /tmp/attic-design/desktop-browse.figcraft --export /tmp/attic-design/desktop-browse \
        [--only home,search] [--scale 1] [--sheet /tmp/attic-design/desktop-browse.jpg] [--no-dark]

`--make-base` builds the foundations and components (FOUNDATION_MODULES) and saves them. A screen module then
opens that file and runs its `build(d, ctx)` exactly as `python3 -m figbuild.run desktop` would after the
components. `--only` is passed as ctx["only"] (a set of area keys). `--export` writes every frame as
DIR/<key>-light.png and -dark.png at `--scale`; `--no-dark` skips the Dark files. The checked result comes from
the full build, never from here.
"""
from __future__ import annotations

import argparse
import importlib
import sys
import time
from pathlib import Path

from figbuild.kit import Doc
from figbuild import run as _run, edit as _edit

import desktop
from desktop import components_features as cf


def make_base(out: Path):
    mods, desktop.MODULES = desktop.MODULES, list(desktop.FOUNDATION_MODULES)
    try:
        _run.build("desktop", out)
    finally:
        desktop.MODULES = mods


def open_base(path: Path) -> tuple[Doc, dict]:
    d = Doc(desktop.TITLE).open_existing(path)
    d.mode_collections = desktop.MODE_COLLECTIONS
    d.screen_fill, d.icon_color = "Color/surface", "Color/on-surface"
    ctx: dict = {"style": "desktop"}
    cf.registry(d, ctx)
    listing = d.cmd("variable.list")
    cols = {c["id"]: c["name"] for c in listing["collections"]}
    from expressive import foundations as xf
    xf.DIM.update({v["name"]: v["id"] for v in listing["variables"] if cols[v["collection"]] == "Dimension"})
    ctx["covers"] = {i: xf.cover_path(i) for i in xf.COVER_FILES}
    return d, ctx


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("module", nargs="?")
    ap.add_argument("--make-base", type=Path)
    ap.add_argument("--base", type=Path)
    ap.add_argument("--out", type=Path)
    ap.add_argument("--only")
    ap.add_argument("--export")
    ap.add_argument("--sheet")
    ap.add_argument("--scale", type=float, default=1.0)
    ap.add_argument("--no-dark", action="store_true")
    a = ap.parse_args(argv)
    if a.make_base:
        make_base(a.make_base)
        return
    t0 = time.time()
    d, ctx = open_base(a.base)
    try:
        ctx["only"] = set(a.only.split(",")) if a.only else None
        importlib.import_module(f"desktop.{a.module}").build(d, ctx)
        if a.out:
            a.out.parent.mkdir(parents=True, exist_ok=True)
            d.save(a.out)
        print(f"built {a.module} in {time.time() - t0:.0f}s: {len(d.screens)} frames", flush=True)
        if a.export:
            out = Path(a.export)
            out.mkdir(parents=True, exist_ok=True)
            pngs = []
            for key, s in d.screens.items():
                for theme in ("light",) if a.no_dark else ("light", "dark"):
                    if s.get(theme):
                        p = out / f"{key}-{theme}.png"
                        d.export_png(s[theme], p, scale=a.scale)
                        pngs.append(p)
            for stem, nid in (ctx.get("exports") or {}).items():
                d.export_png(nid, out / "components" / f"{stem}.png", scale=a.scale)
            print(f"exported {len(pngs)} frames to {out}", flush=True)
            if a.sheet and pngs:
                print("sheet", _edit.contact_sheet(pngs, Path(a.sheet), cell_h=400, per_row=4), flush=True)
    finally:
        d.close()


if __name__ == "__main__":
    sys.exit(main())
