#!/usr/bin/env python3
"""Draw the macOS Attic icon and turn it into Attic.icns.

The shapes come from docs/logo.svg, whose 108-unit canvas holds the Headroom mark on a
rounded terracotta ground. The SVG keeps the mark inside Android's adaptive-icon safe zone, which
looks small in the Dock, so the mark is drawn MARK_SCALE times larger about its own centre. The
ground and mark colours are the Android adaptive icon's
`@color/headroom_ground`, `headroom_cabinet` and `headroom_cone`. On the 1024 canvas the
icon tile is 824 px square with a 100 px margin; its 183 px corner radius is 22.2% of the
tile, the same ratio as the SVG's 24/108.

Usage: python3 make_icon.py [output directory]   (default: next to this script)
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

GROUND = "#C6533A"
CABINET = "#F5EDDD"
CONE = "#2A211C"

CANVAS = 1024
MARGIN = 100
TILE = CANVAS - 2 * MARGIN
SCALE = TILE / 108.0
SUPERSAMPLE = 4
# The mark spans x 35.2-71.2 and y 27.0-78.5 in the SVG; this is the middle of that box.
MARK_CENTRE = (53.2, 52.75)
MARK_SCALE = 1.4

# The 108-unit coordinates of the mark in docs/logo.svg.
CABINET_PATH = [(35.2, 78.5), (35.2, 47.78), (71.2, 27.0), (71.2, 78.5)]
WOOFER = (53.2, 60.5, 12.0, 4.8)  # centre x, centre y, outer radius, dust-cap radius
TWEETER = (61.0, 42.0, 3.8)

ICONSET = {
    "icon_16x16.png": 16,
    "icon_16x16@2x.png": 32,
    "icon_32x32.png": 32,
    "icon_32x32@2x.png": 64,
    "icon_128x128.png": 128,
    "icon_128x128@2x.png": 256,
    "icon_512x512.png": 512,
    "icon_512x512@2x.png": 1024,
}


def at(x, y):
    """Map a point of the mark on the SVG canvas to a pixel on the supersampled icon."""
    x = MARK_CENTRE[0] + (x - MARK_CENTRE[0]) * MARK_SCALE
    y = MARK_CENTRE[1] + (y - MARK_CENTRE[1]) * MARK_SCALE
    return ((MARGIN + x * SCALE) * SUPERSAMPLE, (MARGIN + y * SCALE) * SUPERSAMPLE)


def circle(draw, cx, cy, radius, fill):
    left, top = at(cx - radius, cy - radius)
    right, bottom = at(cx + radius, cy + radius)
    draw.ellipse((left, top, right, bottom), fill=fill)


def render(size):
    edge = CANVAS * SUPERSAMPLE
    image = Image.new("RGBA", (edge, edge), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    tile = TILE * SUPERSAMPLE
    draw.rounded_rectangle(
        (MARGIN * SUPERSAMPLE, MARGIN * SUPERSAMPLE,
         (MARGIN + TILE) * SUPERSAMPLE - 1, (MARGIN + TILE) * SUPERSAMPLE - 1),
        radius=24 * SCALE * SUPERSAMPLE,
        fill=GROUND,
    )
    draw.polygon([at(x, y) for x, y in CABINET_PATH], fill=CABINET)
    cx, cy, outer, inner = WOOFER
    circle(draw, cx, cy, outer, CONE)
    circle(draw, cx, cy, inner, GROUND)
    circle(draw, *TWEETER, CONE)
    return image.resize((size, size), Image.Resampling.LANCZOS)


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / "Attic.iconset"
        iconset.mkdir()
        for name, size in ICONSET.items():
            render(size).save(iconset / name)
        subprocess.run(
            ["iconutil", "-c", "icns", str(iconset), "-o", str(out / "Attic.icns")],
            check=True,
        )
    render(1024).save(out / "Attic1024.png")
    print(f"Wrote {out / 'Attic.icns'} and {out / 'Attic1024.png'}")


if __name__ == "__main__":
    main()
