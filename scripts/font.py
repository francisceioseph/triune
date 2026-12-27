#!/usr/bin/env python3
"""Packs os/fonts/noto-sans.txt into the module os/user/lib/to/Font.to (ADR-0063,
ADR-0096).

    python3 scripts/font.py           writes the module
    python3 scripts/font.py --check   says whether it is up to date
    python3 scripts/font.py --show TEXT   draws TEXT with each face

scripts/check.py runs the check, so the module always matches the font.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "os/fonts/noto-sans.txt"
MODULE = ROOT / "os/user/lib/to/Font.to"
# In the order of the tables. The large letters are those of ASCII only.
FACES = ["regular", "bold", "fixed", "fixed-bold", "display"]
# The characters that are not ASCII: Latin-1 and Latin Extended-A but for the
# blank and the hyphen that is not seen, then others, in order.
FIRST, LAST = 0xA0, 0x17F
SIGNS = [
    *range(0x218, 0x21C),  # the Ș and Ț of Romanian
    0x3A3,  # Σ and φ
    0x3C6,
    0x1D49,  # ᵉ, ᵏ, ᵢ and ᶠ, and other signs of powers and places
    0x1D4F,
    0x1D62,
    0x1DA0,
    0x1E9E,
    *range(0x2010, 0x2016),
    *range(0x2018, 0x201F),
    *range(0x2020, 0x2023),
    0x2026,
    0x2030,
    0x2039,
    0x203A,
    0x2070,
    0x2071,
    *range(0x2074, 0x207A),
    0x207B,
    0x207F,
    *range(0x2080, 0x208A),
    0x208B,
    0x2099,
    0x20AC,
    0x2122,
    *range(0x2190, 0x2195),
    0x2212,
    0x221A,
    0x221E,
    0x2248,
    0x2260,
    0x2261,
    0x2264,
    0x2265,
    0x2295,
    0x230A,
    0x230B,
    *(0x2500, 0x2502, 0x250C, 0x2510, 0x2514, 0x2518),  # the lines of a drawing
    *(0x251C, 0x2524, 0x252C, 0x2534, 0x253C),
]
assert SIGNS == sorted(SIGNS)  # the module looks for them by halves
OTHERS = [*(c for c in range(FIRST, LAST + 1) if c not in (0xA0, 0xAD)), *SIGNS]
ENTRIES = 95 + LAST - FIRST + 1 + len(SIGNS)
LEVELS = ".123#"
# A mask holds two levels, as its 1s and its −1s: a drawing is two masks.
PAIR = ({"#": 1, "2": -1}, {"3": 1, "1": -1})


def parse(text):
    """The faces, {name: (height, blank, {character: (top, left, advance, rows)})}."""
    faces, glyphs, rows = {}, None, None
    for number, line in enumerate(text.splitlines(), 1):
        words = line.split(" ")
        if line.startswith("face ") and len(words) == 4:
            glyphs = {}
            faces[words[1]] = (int(words[2]), int(words[3]), glyphs)
        elif line.startswith("char ") and len(words) == 5 and glyphs is not None:
            rows = []
            glyphs[words[1]] = (*map(int, words[2:]), rows)
        elif not line:
            rows = None
        elif rows is not None and set(line) <= set(LEVELS):
            rows.append(line)
        elif not line.startswith("# ") and line != "#":
            raise ValueError(f"line {number}: {line!r}")
    for name in FACES:
        height, _, glyphs = faces[name]
        for c in map(chr, [*range(33, 127), *(OTHERS if name != "display" else [])]):
            top, left, _, rows = glyphs[c]
            if len({len(r) for r in rows}) != 1 or not 0 <= top <= height - len(rows) or left < 0:
                raise ValueError(f"the rows of {c} of {name} do not fit")
    return faces


def pack(rows):
    """The two masks of rows, one after the other: row by row, 27 trits to a
    word, the first lowest."""
    words = []
    for level in PAIR:
        trits = [level.get(c, 0) for r in rows for c in r]
        words += [
            sum(t * 3**i for i, t in enumerate(trits[at : at + 27]))
            for at in range(0, len(trits), 27)
        ]
    return words


def most(faces, *names):
    return max(len(pack(rows)) // 2 for n in names for _, _, _, rows in faces[n][2].values())


def table(name, values, kind):
    lines, line = [], "   "
    for v in values:
        item = f" {v},"
        if len(line) + len(item) > 96:
            lines.append(line)
            line = "   "
        line += item
    lines.append(line)
    return f"public const {kind} {name}[{len(values)}] = {{\n" + "\n".join(lines) + "\n};\n"


def module(faces):
    masks, starts, widths, tops, lefts, heights, advances = [], [], [], [], [], [], []
    for name in FACES:
        _, blank, glyphs = faces[name]
        glyphs["\xad"] = glyphs["-"]
        others = [*range(FIRST, LAST + 1), *SIGNS] if name != "display" else []
        for code in [*range(32, 127), *others]:
            top, left, advance, rows = glyphs.get(chr(code), (0, 0, blank, []))
            starts.append(len(masks))
            widths.append(len(rows[0]) if rows else 0)
            tops.append(top)
            lefts.append(left)
            heights.append(len(rows))
            advances.append(advance)
            masks += pack(rows)
    return (
        "// Font: the fonts of the kit over pixels, Noto Sans (ADR-0063). Packed by\n"
        "// scripts/font.py from os/fonts/noto-sans.txt: change that, not this. The\n"
        "// letters are under the SIL Open Font License: see os/fonts/OFL.txt.\n"
        "//\n"
        "// A character is an entry of the tables, which fontEntry tells for its number in\n"
        "// Unicode and a face: 0, or fontBold, or fontDisplay for the value that a window\n"
        "// is about, which has ASCII only, or for terminals, whose letters are all as wide,\n"
        "// fontFixed, or fontFixed + fontBold. What has no drawing is a question mark. The\n"
        "// two masks of entry i start at fontMasks[fontStarts[i]], one after the other, each\n"
        "// as GLYPH of /dev/screen takes it. In the first 1 is the color of the text, and -1\n"
        "// half of it; in the second 1 is three quarters, and -1 one.\n"
        "module Font;\n\n"
        f"public int fontBold = {ENTRIES};\n"
        f"public int fontFixed = {2 * ENTRIES};\n"
        f"public int fontDisplay = {4 * ENTRIES};\n\n"
        + table("signs", SIGNS, "short").replace("public", "private")
        + "\npublic func fontEntry(_ c: int, _ face: int) -> int {\n"
        "    if (c < 127) {\n"
        "        return (c < 32 ? 0 : c - 32) + face;\n"
        "    }\n"
        "    if (face != fontDisplay) {\n"
        f"        if (c >= {FIRST} && c <= {LAST}) {{\n"
        f"            return c - {FIRST - 95} + face;\n"
        "        }\n"
        "        int low = 0;\n"
        f"        int high = {len(SIGNS)};\n"
        "        while (low < high) {\n"
        "            int i = (low + high) / 2;\n"
        "            if ((int)signs[i] == c) {\n"
        f"                return i + {95 + LAST - FIRST + 1} + face;\n"
        "            }\n"
        "            low = (int)signs[i] < c ? i + 1 : low;\n"
        "            high = (int)signs[i] < c ? high : i;\n"
        "        }\n"
        "    }\n"
        "    return '?' - 32 + face;\n"
        "}\n\n"
        f"public int fontHeight = {faces['regular'][0]};\n"
        f"public int displayHeight = {faces['display'][0]};\n"
        "// The most words that one mask takes, of a letter and of a large one.\n"
        f"public int fontWords = {most(faces, 'regular', 'bold', 'fixed', 'fixed-bold')};\n"
        f"public int displayWords = {most(faces, 'display')};\n\n"
        + table("fontAdvances", advances, "tryte")
        + table("fontLefts", lefts, "tryte")
        + table("fontWidths", widths, "tryte")
        + table("fontTops", tops, "tryte")
        + table("fontHeights", heights, "tryte")
        + table("fontStarts", starts, "short")
        + table("fontMasks", masks, "tword")
    )


def show(faces, text):
    for name in FACES:
        height, blank, glyphs = faces[name]
        lines = [[" "] * 400 for _ in range(height)]
        x = 0
        for c in text:
            top, left, advance, rows = glyphs.get(c, (0, 0, blank, []))
            for y, r in enumerate(rows):
                for i, level in enumerate(r):
                    if level != ".":
                        lines[top + y][x + left + i] = level
            x += advance
        print("\n".join("".join(line).rstrip() for line in lines))


def stale():
    """Why the module does not match the font, or None."""
    if MODULE.read_text(encoding="utf-8") != module(parse(SOURCE.read_text(encoding="utf-8"))):
        return f"{MODULE.relative_to(ROOT)}: run python3 scripts/font.py"
    return None


def main():
    faces = parse(SOURCE.read_text(encoding="utf-8"))
    if sys.argv[1:] == ["--check"]:
        problem = stale()
        if problem:
            sys.exit(problem)
    elif sys.argv[1:2] == ["--show"]:
        show(faces, " ".join(sys.argv[2:]))
    else:
        MODULE.write_text(module(faces), encoding="utf-8")


if __name__ == "__main__":
    main()
