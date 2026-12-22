#!/usr/bin/env python3
"""Writes os/user/lib/unicode.h: what <wctype.h> and wcwidth() know of Unicode
(ADR-0096).

    python3 scripts/unicode.py            writes the header
    python3 scripts/unicode.py --check    says whether it is up to date

It is made from the tables of Python's unicodedata, whose version of Unicode
the header names. A Python with another version cannot check it, and says so.
"""

import sys
import unicodedata
from pathlib import Path

HEADER = Path(__file__).resolve().parent.parent / "os/user/lib/unicode.h"
LAST = 0x10FFFF


def category(c):
    return unicodedata.category(chr(c))


def is_letter(c):
    """Letters, digits that are not ASCII's, as other C libraries have them, and
    marks, so that a letter and its accent are of one word."""
    return category(c)[0] in "LM" or category(c) == "Nl" or (category(c) == "Nd" and c > 127)


def width(c):
    """How many columns of a terminal c takes: 0, 1 or 2."""
    if category(c) in ("Mn", "Me", "Cf") and c != 0xAD or 0x1160 <= c <= 0x11FF:
        return 0
    return 2 if unicodedata.east_asian_width(chr(c)) in "WF" else 1


def ranges(test):
    """The ranges of characters for which test holds, from 128 on."""
    out = []
    for c in range(128, LAST + 1):
        if not test(c):
            continue
        if out and out[-1][1] == c - 1:
            out[-1][1] = c
        else:
            out.append([c, c])
    return out


def cases(change):
    """Runs (first, last, step, distance): each step-th character from first to
    last becomes the one at that distance."""
    out = []
    for c in range(128, LAST + 1):
        other = change(chr(c))
        if len(other) != 1 or ord(other) == c:
            continue
        d = ord(other) - c
        if out and out[-1][3] == d:
            first, last, step, _ = out[-1]
            if c - last in (1, 2) and (first == last or step == c - last):
                out[-1] = [first, c, c - last, d]
                continue
        out.append([c, c, 1, d])
    return out


def table(kind, name, rows):
    lines, line = [], "   "
    for row in rows:
        item = " {" + ", ".join(str(v) for v in row) + "},"
        if len(line) + len(item) > 96:
            lines.append(line)
            line = "   "
        line += item
    lines.append(line)
    return f"static const struct {kind} {name}[{len(rows)}] = {{\n" + "\n".join(lines) + "\n};\n"


def header():
    parts = [
        "/* unicode.h: the letters of Unicode beyond ASCII, their case, and the\n"
        "   characters that do not take one column (ADR-0096). Written by\n"
        f"   scripts/unicode.py from Unicode {unicodedata.unidata_version}: change that, not this. */\n"
        "struct range {\n    int first, last;\n};\n\n"
        "/* Each step-th character from first to last becomes the one at that\n"
        "   distance. */\n"
        "struct shift {\n    int first, last;\n    int step;\n    int distance;\n};\n\n",
        table("range", "letters", ranges(is_letter)),
        "\n/* The characters of no column, and those of two. */\n",
        table("range", "narrow", ranges(lambda c: width(c) == 0)),
        table("range", "broad", ranges(lambda c: width(c) == 2)),
        "\n",
        table("shift", "to_upper", cases(str.upper)),
        table("shift", "to_lower", cases(str.lower)),
    ]
    return "".join(parts)


def stale():
    """What is wrong with unicode.h, or None. Another version of Unicode has other
    letters, so a Python with one cannot tell."""
    text = HEADER.read_text(encoding="utf-8")
    if f"Unicode {unicodedata.unidata_version}:" in text and text != header():
        return "os/user/lib/unicode.h: not what scripts/unicode.py writes"
    return None


def main():
    if sys.argv[1:] != ["--check"]:
        HEADER.write_text(header(), encoding="utf-8")
        return 0
    problem = stale()
    if problem:
        print(problem)
    return 1 if problem else 0


if __name__ == "__main__":
    sys.exit(main())
