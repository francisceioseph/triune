# ADR-0059: Give the kit in pixels the design tokens of Ant Design, and add a table, tabs and a choice from a list

- **Status:** Superseded by [ADR-0064](0064-day-night-and-depth.md)
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), the library modules `TUI`, `Canvas`, `Calculator`, `Browser` and `Viewer`, the new modules `Controls` and `Gallery`, `desk`, `files`, and the new program `gallery` (does not affect the specification, the kernel or TVM)

## Context

Since [ADR-0058](0058-kit-over-pixels.md) the kit draws in pixels, and one context draws the parts of every control. Its look was a placeholder: square corners, lines a pixel wide, and colors chosen one by one. The roadmap's M16 gives it the design tokens of Ant Design and the controls that were missing.

Ant Design is a design system for the web. Its tokens are plain values, such as the primary blue `#1677ff`. Its code, a React library, is of no use here.

The screen is 640 × 480 with 27 levels a channel. The blitter fills rectangles, blended by a weight of 0 to 27, and draws masks. It knows no curves.

## Decision

### 1. The tokens are one table

- `Canvas` holds the colors, the radii and the heights in one place. Nothing else in the kit or in the programs names them.
- Each color is the nearest of the 27 levels a channel. `#1677ff` shows as `#1476ff`.
- Windows have corners of 6 pixels and controls of 4. Buttons and fields are 24 pixels high, the *small* size of Ant Design, since the screen has only 480 lines.

### 2. Round corners, shadows and the focus

- The canvas has a new record, a **round rectangle**. It is drawn as fills: one for each row of the corners and one for the rest. The pixels that the circle cuts are filled with the weight of the part inside, so a corner is smooth over anything.
- A **shadow** is three round edges around a window, each wider than the last and 2/27 black. Every window with a frame has one, and so have windows that pop up. A click counts only on the frame.
- A **ring** of light blue is around the control that gets the keys, apart from the kind of the control.
- Behind a modal window, the rest of the screen is 10/27 darker.
- A view draws what is around it in `drawBehind(on:)`, before the context is cut to its frame. In a terminal nothing is drawn there.
- A record counts as covering what is behind it only if it is opaque and, when it is round, only away from its corners. So painting what changed still leaves what painting everything leaves.

### 3. Kinds of buttons

A `TOButton` has a `kind`: default, primary, dashed or danger. The first button of an alert is primary unless the program says otherwise. A terminal shows primary and danger in bold.

### 4. `Controls`: a table, tabs and a choice

- `TOTable` is a `TOList` whose lines have cells under titles. It does not sort: a click on a title calls the program, which knows what its cells mean.
- `TOTabs` shows one of several views, under a strip of tabs.
- `TOSelect` shows one of a list of texts, and opens the list in a **window that pops up**.
- A window whose `popup` is true belongs to the one under it, which still looks as the key window. A click outside takes it away and does nothing else.
- All of them draw in both contexts. They are in a module of their own, so programs without them do not carry them.

### 5. Programs

- The list of `files` is a table with the name, the size and the date, sorted by a click on a title or by `s`. Folders come first whichever way it is sorted. The date shows only if names keep 12 digits' width.
- `gallery` shows every control in a terminal, and `desk` shows the same window on the screen.

## Alternatives considered

### The look of NeXTSTEP

Grays, beveled edges and square corners would need no blending, and the kit's structure already comes from there. The roadmap chose Ant Design's tokens for the look, and takes from NeXTSTEP the Dock and the menus of M17.

### Controls of 32 pixels

It is Ant Design's usual height. The windows of `calc` and `files` would fill most of the screen.

### Masks for the corners

One glyph command would draw a corner. A mask's −1 trit has a single color, so it can smooth an edge only over a background that is known. Under a window's corner there may be anything.

### A round rectangle in the blitter

One command would draw what takes 30 to 50 fills today. It would change the specification, and a drag already costs less than its limit.

### A table that sorts itself

It would have to compare texts, or be told how to compare each column. The program that fills the table already has the values.

## Consequences

- A program that overrides `drawButton` or `isCloseBox` of a context takes one more argument.
- `Canvas` is the only module to change for another look.
- Text in reverse without colors is dark on a light gray in pixels, not white on black.
- A shadow widens what each frame of a drag repaints.

Measured on TVM, in instructions, on the screen to the nearest 20 000:

| What | Before | After |
|------|-------:|------:|
| A key in a field, on the screen | 140 000 | 160 000 |
| A frame of a window of 200 × 140 dragged over another, at most | 180 000 | 420 000 |
| A frame of a window of 420 × 360 dragged | 420 000 | 620 000 |
| The choice of `TOSelect` opens | | 320 000 |
| A key in `edit`, in the terminal | 279 839 | 280 180 |
| `files` opens `/bin`, in the terminal, beyond an empty folder | 951 606 | 2 045 108 |
| `files` sorts `/bin` by another column, in the terminal | | 630 118 |

`files` opens a folder of 43 programs in about 8 ms more, at 130 million instructions a second. A profile shows that they go to drawing the sizes and the dates, not to sorting.

| Program | Text before (trytes) | Text after (trytes) |
|---------|---------------------:|--------------------:|
| `calc` | 56 983 | 58 421 |
| `desk` | 108 870 | 138 922 |
| `edit` | 68 044 | 69 835 |
| `files` | 78 289 | 89 226 |
| `gallery` | | 75 048 |
| `more` | 57 413 | 58 727 |
| `snake` | 54 623 | 56 206 |
