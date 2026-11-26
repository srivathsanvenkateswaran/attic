#!/usr/bin/env python3
"""Cut the Expressive type scale's static Google Sans Flex instances.

egui renders one static font face per FontFamily::Name, so every (weight, width,
ROND, opsz) combination used by Type.kt needs its own file. Each cut keeps the
characters the Android font actually has from the scripts the app shows.

Run from anywhere: python3 desktop/scripts/fonts.py
Needs fonttools (python3 -m pip install --user fonttools).
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[2]
FONT_DIR = ROOT / "desktop/crates/attic-kit/assets/fonts"
SOURCE = FONT_DIR / "google_sans_flex.ttf"
MANIFEST = FONT_DIR / "instances.tsv"
STRINGS = [
    ROOT / "app/src/main/res/values/strings.xml",
    ROOT / "desktop/scripts/strings-desktop.txt",
]

# Name, size in sp, weight, tracking in sp, fully rounded. Mirrors Type.kt.
ROLES = [
    ("displayLarge", 57, 400, -0.25, False),
    ("displayMedium", 45, 400, -0.5, False),
    ("displaySmall", 36, 400, -0.3, False),
    ("headlineLarge", 32, 400, 0.0, False),
    ("headlineMedium", 28, 400, 0.0, False),
    ("headlineSmall", 24, 400, 0.0, False),
    ("titleLarge", 22, 400, 0.0, False),
    ("titleMedium", 16, 500, 0.1, False),
    ("titleSmall", 14, 500, 0.1, False),
    ("bodyLarge", 16, 400, 0.0, False),
    ("bodyMedium", 14, 400, 0.0, False),
    ("bodySmall", 12, 400, 0.0, False),
    ("labelLarge", 14, 500, 0.0, False),
    ("labelMedium", 12, 500, 0.0, False),
    ("labelSmall", 11, 500, 0.0, False),
    ("displayLargeEmphasized", 57, 700, -0.25, True),
    ("displayMediumEmphasized", 45, 700, -0.5, True),
    ("displaySmallEmphasized", 36, 700, -0.3, True),
    ("headlineLargeEmphasized", 32, 700, 0.0, True),
    ("headlineMediumEmphasized", 28, 700, 0.0, True),
    ("headlineSmallEmphasized", 24, 700, 0.0, True),
    ("titleLargeEmphasized", 22, 700, 0.0, True),
    ("titleMediumEmphasized", 16, 600, 0.1, True),
    ("titleSmallEmphasized", 14, 600, 0.1, True),
    ("bodyLargeEmphasized", 16, 600, 0.0, True),
    ("bodyMediumEmphasized", 14, 600, 0.0, True),
    ("bodySmallEmphasized", 12, 700, 0.0, True),
    ("labelLargeEmphasized", 14, 600, 0.0, True),
    ("labelMediumEmphasized", 12, 600, 0.0, True),
    ("labelSmallEmphasized", 11, 700, 0.0, True),
]

# NarrowingText asks for 75 and 50 as well as the normal width.
WIDTHS = (100, 75, 50)

# The source font covers Latin and some punctuation but no Greek, Cyrillic or
# arrows. Everything outside its cmap falls back to a system font at runtime.
RANGES = (
    (0x0020, 0x007E),   # basic Latin
    (0x00A0, 0x024F),   # Latin-1 and Latin Extended-A/B
    (0x1E00, 0x1EFF),   # Latin Extended Additional
    (0x0370, 0x03FF),   # Greek
    (0x0400, 0x04FF),   # Cyrillic
    (0x2000, 0x206F),   # general punctuation
    (0x20A0, 0x20BF),   # currency
    (0x2190, 0x21FF),   # arrows
    (0x2200, 0x22FF),   # maths, including the minus sign used by the EQ
    (0x2122, 0x2122),   # trademark
)


@dataclass(frozen=True, order=True)
class Instance:
    weight: int
    width: int
    round: int
    optical_size: int

    @property
    def name(self) -> str:
        return f"gsf-w{self.weight}-wd{self.width}-r{self.round}-o{self.optical_size}"


def optical_size_for(font_size: int) -> int:
    """GoogleSansFlex.opticalSizeFor from Type.kt."""
    if font_size <= 12:
        return 12
    if font_size <= 14:
        return 14
    if font_size <= 18:
        return 16
    if font_size <= 24:
        return 22
    if font_size <= 30:
        return 28
    if font_size <= 40:
        return 36
    return 45


def combinations() -> list[Instance]:
    """Every axis setting the scale and its narrowed titles use."""
    return sorted({
        Instance(weight, width, 100 if round else 0, optical_size_for(size))
        for _, size, weight, _, round in ROLES
        for width in WIDTHS
    })


def wanted_codepoints(cmap: set[int]) -> set[int]:
    """Requested scripts plus characters from the app's strings, limited to the font."""
    wanted = {cp for start, end in RANGES for cp in range(start, end + 1)}
    for path in STRINGS:
        wanted.update(ord(char) for char in path.read_text(encoding="utf-8"))
    return wanted & cmap


def cut(instance: Instance, codepoints: set[int]) -> int:
    """Write one static instance and return its size in bytes."""
    font = TTFont(SOURCE)
    font = instantiateVariableFont(
        font,
        {
            "wght": instance.weight,
            "wdth": instance.width,
            "ROND": instance.round,
            "opsz": instance.optical_size,
        },
        inplace=False,
        optimize=True,
    )
    # Name ID 6 lets the Rust tests read the cut values from the font itself.
    font["name"].setName(instance.name, 6, 3, 1, 0x409)
    font["name"].setName(instance.name, 6, 1, 0, 0)

    options = Options()
    options.notdef_outline = True
    options.recalc_bounds = True
    options.layout_features = []  # GSUB closure would retain unused ligature glyphs.
    subsetter = Subsetter(options=options)
    subsetter.populate(unicodes=codepoints)
    subsetter.subset(font)

    path = FONT_DIR / f"{instance.name}.ttf"
    font.save(path)
    return path.stat().st_size


def main() -> None:
    source = TTFont(SOURCE)
    cmap = set(source.getBestCmap() or {})
    axes = {axis.axisTag: (axis.minValue, axis.maxValue) for axis in source["fvar"].axes}
    print(f"source axes: {axes}")
    for start, end in RANGES:
        if not any(cp in cmap for cp in range(start, end + 1)):
            print(f"U+{start:04X}-U+{end:04X}: not in the source font, left to system fallback")

    codepoints = wanted_codepoints(cmap)
    missing = sorted(
        {
            char
            for path in STRINGS
            for char in path.read_text(encoding="utf-8")
            if ord(char) not in cmap and char.isprintable() and not char.isspace()
        }
    )
    print(f"keeping {len(codepoints)} codepoints; app characters without a glyph: {''.join(missing)!r}")

    rows = []
    total = 0
    for instance in combinations():
        size = cut(instance, codepoints)
        total += size
        rows.append((instance, size))
        print(f"{instance.name}.ttf {size} bytes")

    with MANIFEST.open("w", encoding="utf-8") as out:
        out.write("name\twght\twdth\tROND\topsz\tbytes\n")
        for instance, size in rows:
            out.write(
                f"{instance.name}\t{instance.weight}\t{instance.width}\t"
                f"{instance.round}\t{instance.optical_size}\t{size}\n"
            )
    print(f"{len(rows)} instances, {total} bytes total ({total / 1_000_000:.2f} MB)")


if __name__ == "__main__":
    main()
