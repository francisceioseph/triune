#!/usr/bin/env python3
"""Packs os/fonts/triune.txt into the module os/user/lib/to/Font.to (ADR-0058).

    python3 scripts/font.py           writes the module
    python3 scripts/font.py --check   says whether it is up to date
    python3 scripts/font.py --show TEXT   draws TEXT with the font

scripts/check.py runs the check, so the module always matches the font.
"""

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "os/fonts/triune.txt"
MODULE = ROOT / "os/user/lib/to/Font.to"
SPACE = 4  # the width of a blank
TRITS = {"#": 1, "+": -1, ".": 0}


def parse(text):
    """The glyphs, {character: (top row, rows)}, and the kerning pairs."""
    glyphs, kerns, rows = {}, {}, None
    for number, line in enumerate(text.splitlines(), 1):
        words = line.split(" ")
        if line.startswith("char ") and len(words) == 3:
            rows = []
            glyphs[words[1]] = (int(words[2]), rows)
        elif line.startswith("kern ") and len(words) == 3:
            kerns[words[1]] = int(words[2])
        elif not line:
            rows = None
        elif rows is not None and set(line) <= set(TRITS):
            rows.append(line)
        elif not line.startswith("# ") and line != "#":
            raise ValueError(f"line {number}: {line!r}")
    for c in map(chr, range(33, 127)):
        top, rows = glyphs[c]
        if len({len(r) for r in rows}) != 1 or not 0 <= top <= 16 - len(rows):
            raise ValueError(f"the rows of {c} do not fit")
    return glyphs, kerns


def bold(rows):
    """The rows drawn twice, a pixel apart; the darker of two wins."""
    order = ".+#"
    return [
        "".join(max(a, b, key=order.index) for a, b in zip(r + ".", "." + r))
        for r in rows
    ]


def pack(rows):
    """The trits of rows, row by row, 27 to a word, the first lowest."""
    trits = [TRITS[c] for r in rows for c in r]
    return [
        sum(t * 3**i for i, t in enumerate(trits[at : at + 27]))
        for at in range(0, len(trits), 27)
    ]


def table(name, values, kind):
    lines, line = [], "   "
    for v in values:
        item = f" {v},"
        if len(line) + len(item) > 96:
            lines.append(line)
            line = "   "
        line += item
    lines.append(line)
    return f"public {kind} {name}[{len(values)}] = {{\n" + "\n".join(lines) + "\n};\n"


def module(glyphs, kerns):
    masks, starts, widths, tops, heights = [], [], [], [], []
    for style in (lambda r: r, bold):
        for code in range(32, 127):
            top, rows = glyphs.get(chr(code), (0, []))
            rows = style(rows)
            starts.append(len(masks))
            widths.append(len(rows[0]) if rows else SPACE - 1)
            tops.append(top)
            heights.append(len(rows))
            masks += pack(rows)
    pairs = sorted((ord(p[0]) * 128 + ord(p[1]), k) for p, k in kerns.items())
    first = [0] * 95
    for i, (pair, _) in reversed(list(enumerate(pairs, 1))):
        first[pair // 128 - 32] = i
    return (
        "// Font: the proportional font of the kit over pixels (ADR-0058). Packed by\n"
        "// scripts/font.py from os/fonts/triune.txt: change that, not this.\n"
        "//\n"
        "// Character c, 32 to 126, is entry c - 32, and its bold form is 95 entries\n"
        "// after. Its mask starts at fontMasks[fontStarts[i]], as GLYPH of\n"
        "// /dev/screen takes it: 1 is the text, -1 halfway to the background.\n"
        "module Font;\n\n"
        "public int fontHeight = 16;\n"
        f"public int fontPairCount = {len(pairs)};\n\n"
        + table("fontWidths", widths, "tryte")
        + table("fontTops", tops, "tryte")
        + table("fontHeights", heights, "tryte")
        + table("fontStarts", starts, "tryte")
        + "// Pairs to move closer, as the first character times 128 plus the second,\n"
        "// and by how much. fontKerns[i] is 1 plus the entry of the first pair that\n"
        "// starts with a character, or 0.\n"
        + table("fontKerns", first, "tryte")
        + table("fontPairs", [p for p, _ in pairs], "tword")
        + table("fontMoves", [k for _, k in pairs], "tryte")
        + table("fontMasks", masks, "tword")
    )


def show(glyphs, kerns, text):
    for style in (lambda r: r, bold):
        lines = [""] * 16
        for i, c in enumerate(text):
            top, rows = glyphs.get(c, (0, ["." * (SPACE - 1)]))
            rows = style(rows)
            blank = "." * len(rows[0])
            move = kerns.get(text[i : i + 2], 0)
            for y in range(16):
                r = rows[y - top] if top <= y < top + len(rows) else blank
                lines[y] += r + "." * (1 + move)
        print("\n".join(line.replace(".", " ") for line in lines))


def stale():
    """Why the module does not match the font, or None."""
    if MODULE.read_text(encoding="utf-8") != module(*parse(SOURCE.read_text(encoding="utf-8"))):
        return f"{MODULE.relative_to(ROOT)}: run python3 scripts/font.py"
    return None


def main():
    font = parse(SOURCE.read_text(encoding="utf-8"))
    if sys.argv[1:] == ["--check"]:
        problem = stale()
        if problem:
            sys.exit(problem)
    elif sys.argv[1:2] == ["--show"]:
        show(*font, " ".join(sys.argv[2:]))
    else:
        MODULE.write_text(module(*font), encoding="utf-8")


if __name__ == "__main__":
    main()
