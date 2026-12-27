#!/usr/bin/env python3
"""Draws os/fonts/icons.txt into the module os/user/lib/to/Icons.to (ADR-0063).

    python3 scripts/icons.py           writes the module and the icons of the programs
    python3 scripts/icons.py --check   says whether it is up to date
    python3 scripts/icons.py --show NAME   draws one with characters

scripts/check.py runs the check, so the module always matches the icons. Every
number here is an integer, so that the drawing is the same on any machine.
"""

import re
import sys
from pathlib import Path

from font import LEVELS, pack, table

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "os/fonts/icons.txt"
MODULE = ROOT / "os/user/lib/to/Icons.to"
APPS = ROOT / "os/user/apps"
SIDES = {"icon": 48, "app": 48, "sign": 16, "mark": 48, "place": 32}
UNIT = 240  # a pixel, which every fraction and sample below divides
SAMPLES = 8  # a side: 64 a pixel
STEPS = 8  # the straight pieces of a curve


def units(text):
    """A decimal number of pixels, such as -2.5, in units."""
    sign = -1 if text.startswith("-") else 1
    whole, _, rest = text.lstrip("-").partition(".")
    return sign * (int(whole or 0) * UNIT + int(rest or 0) * UNIT // 10 ** len(rest))


def lines_of(path):
    """The polylines of a path: M, L, H, V, Q and Z, as SVG writes them, also
    in lower case, where they count from the present point."""
    lines, x, y = [], 0, 0
    for letter, rest in re.findall(r"([MLHVQZ])([^MLHVQZ]*)", path, re.IGNORECASE):
        n = [units(t) for t in re.findall(r"-?\d*\.?\d+", rest)]
        kind, relative = letter.upper(), letter.islower()
        if kind == "Z":
            x, y = lines[-1][0]
            lines[-1].append((x, y))
            continue
        size = {"M": 2, "L": 2, "H": 1, "V": 1, "Q": 4}[kind]
        if not n or len(n) % size:
            raise ValueError(f"{letter}{rest}")
        for at in range(0, len(n), size):
            p = n[at : at + size]
            fx, fy = (x, y) if relative else (0, 0)
            if kind == "H":
                x = fx + p[0]
            elif kind == "V":
                y = fy + p[0]
            elif kind == "Q":
                cx, cy, ex, ey = fx + p[0], fy + p[1], fx + p[2], fy + p[3]
                for i in range(1, STEPS):
                    a, b, c = (STEPS - i) ** 2, 2 * i * (STEPS - i), i * i
                    lines[-1].append(
                        ((a * x + b * cx + c * ex) // STEPS**2, (a * y + b * cy + c * ey) // STEPS**2)
                    )
                x, y = ex, ey
            else:
                x, y = fx + p[0], fy + p[1]
                if kind == "M" and at == 0:
                    lines.append([])
            lines[-1].append((x, y))
    return lines


def stroke(lines, width, side, hit):
    """Marks in hit the samples at most half of width from a line."""
    step = UNIT // SAMPLES
    count = side * SAMPLES
    for line in lines:
        for (ax, ay), (bx, by) in zip(line, line[1:] or line):
            dx, dy = bx - ax, by - ay
            length = dx * dx + dy * dy
            low = [max(0, (min(a, b) - width // 2) // step - 1) for a, b in ((ax, bx), (ay, by))]
            high = [min(count, (max(a, b) + width // 2) // step + 2) for a, b in ((ax, bx), (ay, by))]
            for j in range(low[1], high[1]):
                py = j * step + step // 2 - ay
                for i in range(low[0], high[0]):
                    px = i * step + step // 2 - ax
                    along = px * dx + py * dy
                    if along <= 0:
                        near = 4 * (px * px + py * py) <= width * width
                    elif along >= length:
                        near = 4 * ((px - dx) ** 2 + (py - dy) ** 2) <= width * width
                    else:
                        near = 4 * (px * dy - py * dx) ** 2 <= width * width * length
                    if near:
                        hit[j * count + i] = 1


def fill(lines, side, hit):
    """Marks in hit the samples inside the lines, which must be closed."""
    step = UNIT // SAMPLES
    count = side * SAMPLES
    for j in range(count):
        y = j * step + step // 2
        cuts = sorted(
            ax + (y - ay) * (bx - ax) // (by - ay)
            for line in lines
            for (ax, ay), (bx, by) in zip(line, line[1:])
            if (ay <= y) != (by <= y)
        )
        for left, right in zip(cuts[::2], cuts[1::2]):
            for i in range(count):
                if left <= i * step + step // 2 < right:
                    hit[j * count + i] = 1


def levels(hit, side):
    """How much of each pixel is marked, in quarters."""
    count = side * SAMPLES
    all_ = SAMPLES * SAMPLES
    return [
        [
            (4 * sum(sum(hit[(y * SAMPLES + j) * count + x * SAMPLES :][:SAMPLES]) for j in range(SAMPLES)) + all_ // 2)
            // all_
            for x in range(side)
        ]
        for y in range(side)
    ]


def rows_of(grid):
    return ["".join(LEVELS[v] for v in row) for row in grid]


def parse(text):
    """The drawings, as (kind, name, layers): an icon's layers are its inside,
    its lines over the inside, and its lines over what is behind; a sign's, or a
    place's, is its lines; and a mark's are its pieces."""
    drawings = []
    for number, line in enumerate(text.splitlines(), 1):
        words = line.split(" ", 1)
        if words[0] == "mark":
            drawings.append((words[0], words[1], 0, [], []))
        elif words[0] in SIDES:
            name, width = words[1].rsplit(" ", 1)
            drawings.append((words[0], name, units(width), [], []))
        elif words[0] == "line" and drawings:
            drawings[-1][3].extend(lines_of(words[1]))
        elif words[0] == "fill" and drawings:
            drawings[-1][4].extend(lines_of(words[1]))
        elif words[0] == "piece" and drawings:
            drawings[-1][4].append(lines_of(words[1]))
        elif line and not line.startswith("# ") and line != "#":
            raise ValueError(f"line {number}: {line!r}")
    out = []
    for kind, name, width, strokes, inside in drawings:
        side = SIDES[kind]
        size = (side * SAMPLES) ** 2
        if kind == "mark":
            layers = []
            for piece in inside:
                hit = bytearray(size)
                fill(piece, side, hit)
                layers.append(rows_of(levels(hit, side)))
            out.append((kind, name, layers))
            continue
        ink, body = bytearray(size), bytearray(size)
        stroke(strokes + inside, width, side, ink)
        ink = levels(ink, side)
        if kind in ("sign", "place"):
            out.append((kind, name, [rows_of(ink)]))
            continue
        fill(inside, side, body)
        body = levels(body, side)
        split = [
            [[v if (b >= 2) == over else 0 for v, b in zip(*rows)] for rows in zip(ink, body)]
            for over in (True, False)
        ]
        out.append((kind, name, [rows_of(body), *map(rows_of, split)]))
    return out


def bundles(drawings):
    """The file Icon of each program, by its path: its three layers, a line of
    LEVELS for each row."""
    return {
        APPS / f"{name}.app/Icon": "".join(row + "\n" for rows in layers for row in rows)
        for kind, name, layers in drawings
        if kind == "app"
    }


def module(drawings):
    drawings = [d for d in drawings if d[0] != "app"]
    words = {k: [] for k in SIDES if k != "app"}
    names = {k: [] for k in words}
    for kind, name, layers in drawings:
        names[kind].append(name)
        for rows in layers:
            words[kind] += pack(rows)
    size = {k: len(words[k]) // len(names[k]) for k in words}
    return (
        "// Icons: what programs look like in the Dock, and the signs of the controls\n"
        "// (ADR-0062, ADR-0063). Drawn by scripts/icons.py from os/fonts/icons.txt:\n"
        "// change that, not this.\n"
        "//\n"
        "// Each layer of a drawing is two masks, one after the other, as those of Font:\n"
        "// together they hold how much of each pixel is in it, in quarters.\n"
        "module Icons;\n\n"
        "// An icon has three layers: what is inside its lines, the lines over that, and\n"
        "// the lines over what is behind it. They start at iconMasks, iconWords words\n"
        "// for each icon.\n"
        f"public int iconSide = {SIDES['icon']};\n"
        f"public int iconWords = {size['icon']};\n"
        f"public int iconCount = {len(names['icon'])};\n\n"
        + "".join(f"public int icon{n} = {i};\n" for i, n in enumerate(names["icon"]))
        + "\n// A sign has one layer, in the color of the text beside it.\n"
        f"public int signSide = {SIDES['sign']};\n"
        f"public int signWords = {size['sign']};\n"
        f"public int signCount = {len(names['sign'])};\n\n"
        + "".join(f"public int sign{n} = {i};\n" for i, n in enumerate(names["sign"]))
        + "\n"
        + "// A place is as a sign, larger: what the shelf of Files shows.\n"
        f"public int placeSide = {SIDES['place']};\n"
        f"public int placeWords = {size['place']};\n"
        f"public int placeCount = {len(names['place'])};\n\n"
        + "".join(f"public int place{n} = {i};\n" for i, n in enumerate(names["place"]))
        + "\n// The logo has three layers, the pieces for −1, 0 and +1.\n"
        f"public int markWords = {size['mark']};\n\n"
        + table("iconMasks", words["icon"], "tword")
        + table("signMasks", words["sign"], "tword")
        + table("placeMasks", words["place"], "tword")
        + table("markMasks", words["mark"], "tword")
    )


def stale():
    """Why the module does not match the icons, or None."""
    drawings = parse(SOURCE.read_text(encoding="utf-8"))
    for path, text in bundles(drawings).items():
        if not path.exists() or path.read_text(encoding="utf-8") != text:
            return f"{path.relative_to(ROOT)}: run python3 scripts/icons.py"
    if MODULE.read_text(encoding="utf-8") != module(drawings):
        return f"{MODULE.relative_to(ROOT)}: run python3 scripts/icons.py"
    return None


def main():
    drawings = parse(SOURCE.read_text(encoding="utf-8"))
    if sys.argv[1:] == ["--check"]:
        problem = stale()
        if problem:
            sys.exit(problem)
    elif sys.argv[1:2] == ["--show"]:
        for _, name, layers in drawings:
            if name in sys.argv[2:]:
                print("\n\n".join("\n".join(rows) for rows in layers))
    else:
        MODULE.write_text(module(drawings), encoding="utf-8")
        for path, text in bundles(drawings).items():
            path.parent.mkdir(exist_ok=True)
            path.write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
