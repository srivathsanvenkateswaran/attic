"""Export every frame of the Screens page of a built file as PNG.

    cd design/build
    python3 -m desktop.export "../Attic Desktop.figcraft" ../exports/desktop [--scale 2] [--page Screens] [--list FILE]

Each frame is written as <frame name in kebab case>-<light|dark>.png, for example
`home-1280x800-light.png` for `Home / 1280 × 800 · Light`. `--list` writes the names, sizes and files as JSON.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

from figbuild.kit import Doc


def slug(name: str) -> str:
    s = name.replace(" × ", "x").replace("×", "x").lower()
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return s


def frames(d: Doc, page: str) -> list[dict]:
    pid = next(p["id"] for p in d.cmd("page.list") if p["name"] == page)
    out = []
    for sec in d.get(pid, depth=2).get("children", []):
        for n in sec.get("children", []) or []:
            nm = n.get("name", "")
            if n.get("type") == "FRAME" and nm.endswith((" · Light", " · Dark")):
                base, theme = nm.rsplit(" · ", 1)
                out.append({"id": n["id"], "name": base, "theme": theme.lower(), "section": sec.get("name"),
                            "width": n.get("width"), "height": n.get("height")})
    return out


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("file", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--scale", type=float, default=2.0)
    ap.add_argument("--page", default="Screens")
    ap.add_argument("--list", type=Path)
    a = ap.parse_args(argv)
    d = Doc("export", read_roots=[a.file.resolve().parent], write_roots=[a.out.resolve().parent])
    try:
        d.tool("open_file", path=str(a.file.resolve()))
        d.cmd("text.refit")
        a.out.mkdir(parents=True, exist_ok=True)
        fs = frames(d, a.page)
        seen = set()
        for f in fs:
            stem = f"{slug(f['name'])}-{f['theme']}"
            if stem in seen:
                raise SystemExit(f"two frames are named {f['name']!r} · {f['theme']}")
            seen.add(stem)
            f["file"] = f"{stem}.png"
            d.export_png(f["id"], a.out / f["file"], scale=a.scale)
        if a.list:
            a.list.write_text(json.dumps(fs, indent=1))
        print(f"exported {len(fs)} frames of {a.page} to {a.out} at {a.scale:g}x")
    finally:
        d.close()


if __name__ == "__main__":
    sys.exit(main())
