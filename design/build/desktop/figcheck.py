"""Compare a `.fig` export, opened again in FigCraft, with the `.figcraft` file it came from.

    cd design/build
    python3 -m figbuild.figexport "../Attic Desktop.figcraft" /tmp/attic-design/desktop.fig [--flat]
    python3 -m desktop.figcheck "../Attic Desktop.figcraft" /tmp/attic-design/desktop.fig /tmp/attic-design/figcheck

Exports every frame of the Screens page from both files at 1×, and for each pair counts the pixels whose colour
differs by more than 8 of 255 in any channel. Prints how many frames come back identical, how many differ by
under 0.5 % of their pixels, and the worst; writes report.json and, for the worst twelve, a side-by-side picture
(original, round trip, difference).
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from figbuild.kit import Doc
from .export import frames, slug


def shots(path: Path, out: Path, page: str, scale: float) -> dict[str, Path]:
    out.mkdir(parents=True, exist_ok=True)      # FigCraft refuses a write root that does not exist
    d = Doc("fig check", read_roots=[path.resolve().parent], write_roots=[out.resolve()])
    try:
        d.tool("open_file", path=str(path.resolve()))
        d.cmd("text.refit")
        out.mkdir(parents=True, exist_ok=True)
        got = {}
        for f in frames(d, page):
            stem = f"{slug(f['name'])}-{f['theme']}"
            p = out / f"{stem}.png"
            d.export_png(f["id"], p, scale=scale)
            got[stem] = p
        return got
    finally:
        d.close()


def difference(a: Path, b: Path):
    from PIL import Image, ImageChops
    ia, ib = Image.open(a).convert("RGB"), Image.open(b).convert("RGB")
    if ia.size != ib.size:
        return 1.0, None, (ia, ib)
    diff = ImageChops.difference(ia, ib)
    mask = diff.convert("L").point(lambda v: 255 if v > 8 else 0)
    changed = sum(mask.histogram()[255:])
    return changed / (ia.width * ia.height), mask, (ia, ib)


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("original", type=Path)
    ap.add_argument("fig", type=Path)
    ap.add_argument("out", type=Path)
    ap.add_argument("--page", default="Screens")
    ap.add_argument("--scale", type=float, default=1.0)
    a = ap.parse_args(argv)
    one = shots(a.original, a.out / "original", a.page, a.scale)
    two = shots(a.fig, a.out / "fig", a.page, a.scale)
    rows, missing = [], sorted(set(one) - set(two))
    for stem in sorted(set(one) & set(two)):
        frac, mask, (ia, ib) = difference(one[stem], two[stem])
        rows.append({"frame": stem, "differs": round(frac, 5)})
    rows.sort(key=lambda r: -r["differs"])
    same = sum(1 for r in rows if r["differs"] == 0)
    close = sum(1 for r in rows if 0 < r["differs"] < 0.005)
    report = {"frames": len(one), "came back": len(two), "missing": missing, "identical": same,
              "under 0.5 %": close, "more": len(rows) - same - close, "rows": rows}
    (a.out / "report.json").write_text(json.dumps(report, indent=1))
    from PIL import Image
    for r in rows[:12]:
        if r["differs"] == 0:
            break
        frac, mask, (ia, ib) = difference(one[r["frame"]], two[r["frame"]])
        if mask is None:
            continue
        sheet = Image.new("RGB", (ia.width * 3 + 32, ia.height), "#E4E4E7")
        sheet.paste(ia, (0, 0)); sheet.paste(ib, (ia.width + 16, 0)); sheet.paste(mask.convert("RGB"), (ia.width * 2 + 32, 0))
        (a.out / "worst").mkdir(exist_ok=True)
        sheet.save(a.out / "worst" / f"{r['frame']}.jpg", quality=80)
    print(f"{len(one)} frames; {len(two)} came back ({len(missing)} missing); {same} identical, {close} differ by "
          f"under 0.5 %, {len(rows) - same - close} by more")
    for r in rows[:10]:
        print(f"  {r['differs'] * 100:6.2f} %  {r['frame']}")


if __name__ == "__main__":
    sys.exit(main())
