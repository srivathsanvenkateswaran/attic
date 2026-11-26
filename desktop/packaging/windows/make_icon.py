#!/usr/bin/env python3
"""Make the Windows icons from the macOS icon's 1024 px PNG.

The source has a 100 px margin around an 824 px tile. Windows icons fill their square, so the
margin is cropped before the image is reduced. The same crop produces the coloured 32 px tray icon.

Usage: python3 packaging/windows/make_icon.py
"""

from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent / "macos" / "Attic1024.png"
ICO = HERE / "attic.ico"
TRAY = HERE.parents[1] / "crates" / "attic-platform" / "assets" / "tray-32.png"
SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]


def main():
    image = Image.open(SOURCE).convert("RGBA").crop((100, 100, 924, 924))
    image.save(ICO, format="ICO", sizes=SIZES)
    image.resize((32, 32), Image.Resampling.LANCZOS).save(TRAY)
    print(f"Wrote {ICO} and {TRAY}")


if __name__ == "__main__":
    main()
