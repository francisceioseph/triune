# ADR-0063: Draw letters and icons with five levels of edge, and take the letters from Noto Sans

- **Status:** Accepted; the font has more letters since [ADR-0096](0096-text-is-utf-8.md)
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), the library modules `Canvas`, `Font` and `Icons`, `scripts/font.py`, `scripts/icons.py`, `LICENSE`

## Context

[ADR-0058](0058-kit-over-pixels.md) drew a font for the project, with one level between the text and what is behind it, and [ADR-0062](0062-the-workspace.md) drew the icons of the Dock with none. On a screen of today both look like old bitmaps. The design of milestone M18 asks for smooth edges, and for one size larger than the rest, for the value that a window is about.

`GLYPH` ([spec §9.8](../../spec/09-platform.md#98-devices)) draws a ternary mask: a 1 in one color, a −1 in another, and a 0 leaves the pixel. It has no weight.

## Decision

### 1. A drawing is two masks

- The first mask has the pixels of the whole color as 1 and of half of it as −1. The second has three quarters as 1 and one quarter as −1. Two `GLYPH` commands draw them, one after the other. With the background, that makes **five levels**: 0, ¼, ½, ¾ and 1.
- The canvas computes the three colors between the text and what is behind it, as ADR-0058 did for one. So what is behind a letter must be one color, and the kit knows it. The architecture does not change.
- An icon has three layers of two masks: what is inside its lines, the lines over that, and the lines over the tile. The edge of a line blends with a different color on each side.

### 2. The letters are Noto Sans

- Noto Sans, under the SIL Open Font License 1.1, takes the place of the font of ADR-0058: regular and bold at 13 pixels, and regular at 28, which `styleLarge` asks for. Its `I`, `l` and `1` differ, which matters where numbers show in three bases.
- `scripts/import_font.py` drew the 94 visible characters of ASCII **once** as text, `os/fonts/noto-sans.txt`, with a character for each level. It is the only script that needs more than Python: Pillow, and the font. Nothing that builds, tests or checks TRIUNE runs it.
- From there on the text is the source, as before: `scripts/font.py` packs it into `Font`, and `scripts/check.py` fails if the two do not match.
- There are no pairs moved closer: at this size they would move by less than a pixel.
- `os/fonts/OFL.txt` is its license, and `LICENSE` says which files it covers. The rest of the repository keeps its own.

### 3. The icons are strokes

- `os/fonts/icons.txt` says where the lines of an icon go, as paths of SVG, and how wide they are. `scripts/icons.py` draws them with 64 samples a pixel, in integers, so that every machine makes the same masks. Icons are 48 pixels a side.
- The same file holds the **signs** of the controls, 16 pixels a side, such as the x that closes a window. The canvas drew them with small rectangles before.

## Alternatives considered

### A weight for GLYPH

A mask of weights, or a weight for the command, would give 27 levels. It would change the architecture, for a difference that cannot be seen at this size.

### A third mask

Seven levels, for half as much drawing again. The fifth level was enough to take the steps away.

### The project's own font, made smooth

Nothing from outside would come in. A good typeface is the work of years, and the user chose a free one.

### Liberation Sans

It has the shapes of Helvetica, which NeXTSTEP used. Its `I` and `l` are the same line.

## Consequences

**Easier:**

- The screen looks finished, and the same drawing serves light letters over dark.
- An icon is a few lines of text, and can be drawn at another size.

**Harder:**

- A line of text is twice as many commands. A frame of a dragged window takes at most 840 000 instructions, where it took 820 000; the limit of ADR-0062 is 1 000 000. A key in a window of controls takes as many as before, within 5%.
- The masks of the fonts take 2 728 words, where they took 491, in each program that draws in pixels. Programs of the terminal do not have them.
- A license more, for two files.
