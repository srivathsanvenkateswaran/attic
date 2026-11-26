"""Export every frame of the Screens page of a built file as PNG.

    cd design/build
    python3 -m desktop.export "../Attic Desktop.figcraft" ../exports/desktop [--scale 2] [--page Screens] \
        [--palette] [--index] [--list FILE]

Each frame is written as <frame name in kebab case>-<light|dark>.png, for example
`home-1280x800-light.png` for `Home / 1280 × 800 · Light`. `--palette` reduces each PNG to 256 colours with
dithering, which makes the files about a quarter the size (the demo covers are noisy gradients). `--index` writes
README.md beside them, listing every frame by section. `--list` writes the names, sizes and files as JSON.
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


def palette(path: Path):
    from PIL import Image
    im = Image.open(path).convert("RGB")
    im.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG).save(path, optimize=True)


def index(fs: list[dict], out: Path, source: str, scale: float, reduced: bool):
    lines = [f"# {source.rsplit('.', 1)[0]}: frames", "",
             f"Every frame of the Screens page of `design/{source}`, exported at {scale:g}×"
             + (", reduced to 256 colours" if reduced else "") + ". Each has a Light and a Dark file: "
             "`<name>-light.png` and `<name>-dark.png`. `python3 -m desktop.export` in `design/build` writes them "
             "and this page.", ""]
    sections: dict = {}
    for f in fs:
        if f["theme"] == "light":
            sections.setdefault(f["section"], []).append(f)
    lines.append(f"{sum(len(v) for v in sections.values())} window states, {len(fs)} files.")
    for sec, items in sections.items():
        lines += ["", f"## {sec}", "", "| Frame | Size | File |", "|---|---|---|"]
        for f in items:
            stem = f["file"].rsplit("-light.png", 1)[0]
            lines.append(f"| {f['name']} | {round(f['width'])} × {round(f['height'])} | [`{stem}-light.png`]({stem}-light.png), "
                         f"[`{stem}-dark.png`]({stem}-dark.png) |")
    (out / "README.md").write_text("\n".join(lines) + "\n")


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("file", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--scale", type=float, default=2.0)
    ap.add_argument("--page", default="Screens")
    ap.add_argument("--list", type=Path)
    ap.add_argument("--palette", action="store_true")
    ap.add_argument("--index", action="store_true")
    a = ap.parse_args(argv)
    a.out.mkdir(parents=True, exist_ok=True)    # FigCraft refuses a write root that does not exist
    d = Doc("export", read_roots=[a.file.resolve().parent], write_roots=[a.out.resolve()])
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
            if a.palette:
                palette(a.out / f["file"])
        if a.index:
            index(fs, a.out, a.file.name, a.scale, a.palette)
        if a.list:
            a.list.write_text(json.dumps(fs, indent=1))
        print(f"exported {len(fs)} frames of {a.page} to {a.out} at {a.scale:g}x")
    finally:
        d.close()


if __name__ == "__main__":
    sys.exit(main())
