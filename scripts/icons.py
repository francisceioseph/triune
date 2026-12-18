#!/usr/bin/env python3
"""Packs os/fonts/icons.txt into the module os/user/lib/to/Icons.to (ADR-0062).

    python3 scripts/icons.py           writes the module
    python3 scripts/icons.py --check   says whether it is up to date

scripts/check.py runs the check, so the module always matches the icons.
"""

import sys
from pathlib import Path

from font import pack, table

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "os/fonts/icons.txt"
MODULE = ROOT / "os/user/lib/to/Icons.to"
SIDE = 48


def parse(text):
    """The icons, as (name, rows), in the order of the file."""
    icons = []
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("icon "):
            icons.append((line[5:], []))
        elif icons and line and set(line) <= set("#+."):
            icons[-1][1].append(line)
        elif line and not line.startswith("# ") and line != "#":
            raise ValueError(f"line {number}: {line!r}")
    for name, rows in icons:
        if len(rows) != SIDE or any(len(r) != SIDE for r in rows):
            raise ValueError(f"{name} is not {SIDE} pixels a side")
    return icons


def module(icons):
    masks = [pack(rows) for _, rows in icons]
    return (
        "// Icons: what programs look like in the Dock (ADR-0062). Packed by\n"
        "// scripts/icons.py from os/fonts/icons.txt: change that, not this.\n"
        "//\n"
        "// An icon is a ternary mask, as GLYPH of /dev/screen takes it: 1 is its\n"
        "// lines, -1 what is inside them, and 0 clear.\n"
        "module Icons;\n\n"
        f"public int iconSide = {SIDE};\n"
        f"public int iconWords = {len(masks[0])};\n\n"
        "// The icons, by where they start in iconMasks, in icons of iconWords words.\n"
        + "".join(f"public int icon{n} = {i};\n" for i, (n, _) in enumerate(icons))
        + "\n"
        + table("iconMasks", [w for m in masks for w in m], "tword")
    )


def stale():
    """Why the module does not match the icons, or None."""
    if MODULE.read_text(encoding="utf-8") != module(parse(SOURCE.read_text(encoding="utf-8"))):
        return f"{MODULE.relative_to(ROOT)}: run python3 scripts/icons.py"
    return None


def main():
    if sys.argv[1:] == ["--check"]:
        problem = stale()
        if problem:
            sys.exit(problem)
    else:
        MODULE.write_text(module(parse(SOURCE.read_text(encoding="utf-8"))), encoding="utf-8")


if __name__ == "__main__":
    main()
