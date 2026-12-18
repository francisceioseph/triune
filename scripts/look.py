"""Checks the colors of the kit over pixels (ADR-0064).

The table of os/tui.md says what each color is for; the module Canvas holds
them as pixels of the screen, 27 levels a channel. The two must agree, and the
pairs that are read together must have enough contrast, by day and by night.
scripts/check.py runs this.
"""

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "os/tui.md"
MODULE = ROOT / "os/user/lib/to/Canvas.to"
GROUNDS = ["surface", "surface-raised", "surface-sunken", "surface-bar", "selection"]
# Text and what it is on, with the least contrast that WCAG asks of text.
TEXT = [(ink, on) for ink in ("ink", "ink-secondary") for on in GROUNDS]
TEXT += [("ink", "selection-idle"), ("on-title-key", "title-key"), ("on-title-idle", "title-idle")]
TEXT += [("on-accent", "accent"), ("on-trit-minus", "trit-minus")]
TEXT += [("danger", "surface"), ("danger", "surface-raised"), ("trit-zero", "surface-sunken")]
# And what is not text, such as the outline of a control.
MARKS = [(mark, on) for mark in ("edge", "accent") for on in GROUNDS[:3]]
MARKS += [("trit-minus", "surface-sunken"), ("trit-minus", "surface")]


def pixel(color):
    """The pixel of a color #rrggbb, or None if it is not one of the screen's."""
    levels = [round(int(color[i : i + 2], 16) * 26 / 255) for i in (1, 3, 5)]
    if color != "#" + "".join(f"{round(v * 255 / 26):02x}" for v in levels):
        return None
    r, g, b = (v - 13 for v in levels)
    return r * 729 + g * 27 + b


def contrast(a, b):
    def light(color):
        parts = [int(color[i : i + 2], 16) / 255 for i in (1, 3, 5)]
        parts = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in parts]
        return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]

    high, low = sorted((light(a), light(b)), reverse=True)
    return (high + 0.05) / (low + 0.05)


def problems():
    table = re.findall(
        r"^\| `([a-z-]+)` \| `(#[0-9a-f]{6})` \| `(#[0-9a-f]{6})` \|",
        TABLE.read_text(encoding="utf-8"),
        re.MULTILINE,
    )
    code = re.findall(
        r"^    (-?\d+), (-?\d+), +// ([a-z-]+):", MODULE.read_text(encoding="utf-8"), re.MULTILINE
    )
    out = []
    want = [(name, pixel(day), pixel(night)) for name, day, night in table]
    have = [(name, int(day), int(night)) for day, night, name in code]
    if not want or want != have:
        out.append("os/tui.md: the colors of the look are not those of Canvas.to")
        return out
    for i, when in ((1, "day"), (2, "night")):
        color = {row[0]: row[i] for row in table}
        for pairs, least in ((TEXT, 4.5), (MARKS, 3)):
            for a, b in pairs:
                found = contrast(color[a], color[b])
                if found < least:
                    out.append(f"os/tui.md: {a} on {b} by {when}: {found:.2f}, under {least}")
    return out
