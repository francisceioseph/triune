#!/usr/bin/env python3
"""Consistency checks for the TRIUNE documentation.

Run from anywhere:   python3 scripts/check.py
Exit status is 0 when every check passes, 1 otherwise.

Checks
------
1. Numeric literals.  Every balanced-ternary (`0t…`) or heptavintimal (`0h…`)
   literal that is stated to equal a decimal value must actually equal it.
   Recognized forms (Unicode minus and × are accepted):
       25 = `0t10T1`
       `0t1T0` (= 6)          `0t1T0` = 6
       `0t110T` (27 + 9 + 0 − 1 ✓)
       `0t1T0T` = 27 − 9 − 1 = 17
   Counting-table rows of the form  | 5 | `1TT` | 9 − 3 − 1 |  are also checked.
2. Links.  Every relative Markdown link must point to an existing file, and
   every `#anchor` must match a heading in the target (GitHub slug rules).
3. The font and the icons.  os/user/lib/to/Font.to must be what scripts/font.py
   packs, and Icons.to what scripts/icons.py packs. The colors of Canvas.to must be
   those of the table of os/tui.md, with enough contrast (scripts/look.py).
   os/user/lib/unicode.h must be what scripts/unicode.py writes, if this Python has
   the same version of Unicode.

Only the Python standard library is used.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

import font
import icons
import look
import unicode

ROOT = Path(__file__).resolve().parent.parent

TRIT = {"T": -1, "0": 0, "1": 1}
# Balanced heptavintimal digits: see spec/01-data-types.md §1.4.
HEPT = {str(d): d for d in range(10)}
HEPT.update({"A": 10, "B": 11, "C": 12, "D": 13})
HEPT.update(dict(zip("ZYXWVUSRQPNML", range(-1, -14, -1))))

LIT_RE = re.compile(r"0t([T01_]+)(?![.\w])|0h([0-9A-Za-z_]+)(?![.\w])")
ROW_RE = re.compile(r"^\|\s*([−\-+]?\d[\d ]*)\s*\|\s*`([T01]+)`\s*\|(.*)$")
EXPR_RE = re.compile(r"^[\d\s+\-*()]+$")
LINK_RE = re.compile(r"(?<!!)\[[^\]]*\]\(([^)\s]+)\)")
HEADING_RE = re.compile(r"^#{1,6}\s+(.*?)\s*#*\s*$", re.M)
FENCE_RE = re.compile(r"^```.*?^```", re.M | re.S)


def trits_value(s: str) -> int:
    v = 0
    for c in s.replace("_", ""):
        v = v * 3 + TRIT[c]
    return v


def hept_value(s: str) -> int | None:
    v = 0
    for c in s.replace("_", "").upper():
        if c not in HEPT:
            return None
        v = v * 27 + HEPT[c]
    return v


def evaluate(expr: str) -> int | None:
    """Evaluate a plain integer expression, or return None if it is not one."""
    e = (expr.replace("**", "")  # Markdown bold, not exponentiation
         .replace("−", "-").replace("×", "*").replace("✓", "").replace(" ", " "))
    e = re.sub(r"(?<=\d) (?=\d{3}\b)", "", e).strip()  # "9 841" -> "9841"
    if not e or not EXPR_RE.match(e) or not re.search(r"\d", e):
        return None
    try:
        return int(eval(e, {"__builtins__": {}}, {}))  # input restricted by EXPR_RE
    except (SyntaxError, ZeroDivisionError, TypeError):
        return None


def claimed_values(after: str) -> list[int]:
    """Decimal values asserted right after a literal: `(…)` or `= …`."""
    after = after.lstrip("`* ")
    if after.startswith("("):
        seg = after[1:].split(")", 1)[0]
    elif after.startswith("="):
        seg = re.split(r"[;,)|`]|\s→|\s\(", after[1:], maxsplit=1)[0]
    else:
        return []
    values = []
    for part in seg.split("="):
        v = evaluate(part)
        if v is not None:
            values.append(v)
    return values


def check_literals(path: Path, text: str) -> list[str]:
    errors = []
    for lineno, line in enumerate(text.splitlines(), 1):
        for m in LIT_RE.finditer(line):
            if m.group(1):
                actual, shown = trits_value(m.group(1)), "0t" + m.group(1)
            else:
                actual, shown = hept_value(m.group(2)), "0h" + m.group(2)
                if actual is None:
                    errors.append(f"{path}:{lineno}: invalid heptavintimal literal {shown}")
                    continue
            claims = claimed_values(line[m.end():])
            before = re.search(r"([−\-]?\d[\d ]*)\s*=\s*[*`]*$", line[: m.start()])
            if before:
                v = evaluate(before.group(1))
                if v is not None:
                    claims.append(v)
            for v in sorted(set(claims)):
                if v != actual:
                    errors.append(f"{path}:{lineno}: {shown} is {actual}, text says {v}")
        # Value tables: | decimal | `trits` | check expression |. Requiring an
        # evaluable third cell skips other tables (e.g. the carry table).
        row = ROW_RE.match(line)
        if row:
            check = evaluate(row.group(3).split("|", 1)[0])
            if check is None:
                continue
            actual = trits_value(row.group(2))
            for v in {evaluate(row.group(1)), check}:
                if v is not None and v != actual:
                    errors.append(f"{path}:{lineno}: `{row.group(2)}` is {actual}, table says {v}")
    return errors


def slugify(heading: str) -> str:
    h = re.sub(r"`|\*\*|__", "", heading).strip().lower()
    h = re.sub(r"[^\w\- ]", "", h)
    return h.replace(" ", "-")


def anchors(path: Path, cache: dict[Path, set[str]]) -> set[str]:
    if path not in cache:
        text = FENCE_RE.sub("", path.read_text(encoding="utf-8"))
        cache[path] = {slugify(h) for h in HEADING_RE.findall(text)}
    return cache[path]


def check_links(path: Path, text: str, cache: dict[Path, set[str]]) -> list[str]:
    errors = []
    body = FENCE_RE.sub("", text)
    for m in LINK_RE.finditer(body):
        link = m.group(1)
        if re.match(r"^[a-z]+:", link):  # http:, https:, mailto:
            continue
        target, _, anchor = link.partition("#")
        dest = (path.parent / target).resolve() if target else path
        rel = path.relative_to(ROOT)
        if not dest.exists():
            errors.append(f"{rel}: broken link {link}")
        elif anchor and dest.is_file() and dest.suffix == ".md" and anchor not in anchors(dest, cache):
            errors.append(f"{rel}: missing anchor #{anchor} in {dest.relative_to(ROOT)}")
    return errors


def main() -> int:
    files = sorted(p for p in ROOT.rglob("*.md") if ".git" not in p.parts)
    errors: list[str] = []
    cache: dict[Path, set[str]] = {}
    for f in files:
        text = f.read_text(encoding="utf-8")
        errors += check_literals(f.relative_to(ROOT), text)
        errors += check_links(f, text, cache)
    errors += [problem for problem in (font.stale(), icons.stale(), unicode.stale()) if problem]
    errors += look.problems()
    for e in errors:
        print(e)
    print(f"checked {len(files)} files: {'FAIL' if errors else 'ok'} ({len(errors)} problems)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
