#!/usr/bin/env python3
"""Draws Noto Sans and Noto Sans Mono as text, os/fonts/noto-sans.txt (ADR-0063,
ADR-0089, ADR-0096).

    python3 scripts/import_font.py DIRECTORY

DIRECTORY holds NotoSans-Regular.ttf, NotoSans-Bold.ttf and the same two of
NotoSansMono, as the packages fonts-noto-core and fonts-noto-mono of Debian
install them in /usr/share/fonts/truetype/noto.
This needs Pillow, and is the only script here that needs more than Python.
It was run once for each of the three: nothing that builds or checks TRIUNE runs it. To change a
letter, change the text.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

from font import OTHERS

OUT = Path(__file__).resolve().parent.parent / "os/fonts/noto-sans.txt"
LEVELS = ".123#"
MONO = {"NotoSans-Regular.ttf": "NotoSansMono-Regular.ttf", "NotoSans-Bold.ttf": "NotoSansMono-Bold.ttf"}
# Each face: its name, its file, its size, the height of its line, and the row
# the letters stand on.
FACES = [
    ("regular", "NotoSans-Regular.ttf", 13, 16, 12),
    ("bold", "NotoSans-Bold.ttf", 13, 16, 12),
    ("display", "NotoSans-Regular.ttf", 28, 32, 25),
    ("fixed", "NotoSansMono-Regular.ttf", 13, 16, 12),
    ("fixed-bold", "NotoSansMono-Bold.ttf", 13, 16, 12),
]
HEADER = """\
# The fonts of the kit over pixels (ADR-0063): the letters of ASCII, of
# Latin-1 and of Latin Extended-A, and some signs, in Noto Sans and Noto Sans Mono, Copyright 2015 Google LLC, under the
# SIL Open Font License 1.1: see OFL.txt. Drawn by scripts/import_font.py; scripts/font.py
# packs them into os/user/lib/to/Font.to.
#
# A face is a line with its name, the height of its line of text, and how far
# a blank goes. A character is a line with the character, the row of its first
# line of pixels, the column it starts at, and how far the next character is
# from it; then its pixels. # is the color of the text, 3, 2 and 1 are as many
# quarters of it over the background, and . is the background.
"""


def squeeze(rows, most):
    """rows without those that show least between their neighbors, down to most:
    a capital with an accent may be taller than a line, and loses some of its stem."""
    rows = list(rows)
    while len(rows) > most:
        changes = [
            (sum(abs(LEVELS.index(a) - LEVELS.index(b)) for a, b in zip(rows[i], rows[i + 1])), -i)
            for i in range(3, len(rows) - 1)
        ]
        del rows[-min(changes)[1]]
    return rows


def draw(font, c, base):
    """The top row, the left column, the advance and the rows of c."""
    image = Image.new("L", (96, 96))
    ImageDraw.Draw(image).text((32, 48), c, font=font, fill=255, anchor="ls")
    image = image.point([(v * 4 + 127) // 255 for v in range(256)])
    left, top, right, bottom = image.getbbox()
    rows = [
        "".join(LEVELS[image.getpixel((x, y))] for x in range(left, right))
        for y in range(top, bottom)
    ]
    # A character that starts before its own place moves to it, and takes as much
    # more room.
    before = max(32 - left, 0)
    return top - 48 + base, left - 32 + before, round(font.getlength(c)) + before, rows


def fit(glyph, height, wide):
    """The glyph inside a line of this height, and, if wide is not 0, in as many
    columns."""
    top, left, advance, rows = glyph
    if top < 0:
        if len(rows) > 5:
            rows = squeeze(rows, len(rows) + top)
        top = 0
    if top + len(rows) > height:
        top = height - len(rows)
    if wide:
        if len(rows[0]) > wide:
            rows = ["".join(r) for r in zip(*squeeze(["".join(c) for c in zip(*rows)], wide))]
        left = min(left, wide - len(rows[0]))
        advance = wide
    return top, left, advance, rows


def main():
    folder = Path(sys.argv[1])
    out = [HEADER]
    for name, file, size, height, base in FACES:
        font = ImageFont.truetype(folder / file, size, layout_engine=ImageFont.Layout.BASIC)
        out.append(f"face {name} {height} {round(font.getlength(' '))}\n")
        # What a font has not, it draws as U+FFFF, which none has.
        none = bytes(font.getmask("\uffff"))
        wide = round(font.getlength("0")) if name.startswith("fixed") else 0
        for code in [*range(33, 127), *(OTHERS if name != "display" else [])]:
            c, using = chr(code), font
            if code > 126 and bytes(font.getmask(c)) == none:
                using = ImageFont.truetype(
                    folder / MONO[file], size, layout_engine=ImageFont.Layout.BASIC
                )
            glyph = draw(using, c, base)
            if code > 126:
                glyph = fit(glyph, height, wide)
            top, left, advance, rows = glyph
            assert 0 <= top and top + len(rows) <= height, (name, c, top, len(rows))
            out.append("\n".join([f"char {c} {top} {left} {advance}", *rows, ""]))
    OUT.write_text("\n".join(out), encoding="utf-8")


if __name__ == "__main__":
    main()
