# ADR-0058: Draw the kit of `TUI` in pixels too, through a drawing context, and repaint only what changed

- **Status:** Accepted; its font (decision 4) is superseded by [ADR-0063](0063-smooth-letters-and-icons.md)
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), [os/interface.md](../../os/interface.md#the-screen-and-the-pointer), the kernel's screen driver, the library modules `TUI`, `Pixels`, `Canvas` and `Font`, `scripts/check.py`, `calc`, `edit`, `files`, `more`, `snake`, the new program `desk` (does not affect the specification)

## Context

The kit of [ADR-0054](0054-tui-kit.md) has views, windows, a chain of responders and controls, and draws them in the cells of a terminal. [ADR-0055](0055-screen-pointer-blitter.md) gave the platform a screen of pixels, a pointer and a blitter. The roadmap's next step, M15, is the same kit over pixels.

Two things stood in the way:

- Every view measures in cells. A button is 1 high and as wide as its title and 4 more, and `draw(on:)` takes the terminal's `TOScreen`.
- `/dev/screen` could not cut a drawing at an edge other than the screen's. To repaint part of a window, a glyph on the edge of that part must be cut. Each command also cost the kernel about 1 000 instructions, and a window with text has hundreds of glyphs.

## Decision

### 1. A drawing context

- `TOContext` is what views draw on. It keeps the origin and the rectangle of clipping, with `push` and `pop`, and draws with `put`, `fill` and `box`, as `TOScreen` did.
- Rows and columns count in **the context's own unit**: a cell in a terminal, a pixel on a screen. `lineHeight()`, `line(_:)`, `cell(_:)` and `width(of:from:to:style:)` say how large text is in it.
- The context draws the **parts of the controls**: `drawWindow`, `drawBox`, `drawButton`, `drawCheckbox`, `drawField`, `drawItem` and `drawBar`. It also gives their sizes. So the look of the kit is in one place for each context, and the controls only know what they hold and what they do.
- `TOScreen` is the context of the terminal. `drawingContext()` gives the context of the running application, which a control asks for its size when it is made.

### 2. `SCREEN_CLIP`, and lists in batches

- `/dev/screen` gains the command `SCREEN_CLIP x y w h`, which cuts the commands after it in the list. The kernel gives the device the rectangle as its target surface, which the blitter already cuts at ([spec §9.8](../../spec/09-platform.md#screen)), so the specification does not change.
- The kernel gathers many commands into one list of the device's, and reads the program's list in place, a page at a time. The device reads a glyph's mask from the program's own page, unless the mask crosses into another.
- The kernel checks every color and weight itself, so the device never refuses a list. A command that is cut short by the end of the list is now `EINVAL`, and so is a list that does not start at a multiple of 3.

### 3. A canvas that paints only what changed

- `TOCanvas` is the context of `/dev/screen`, in a module of its own, so that programs of the terminal do not carry it.
- A program draws all its windows each time, as on a terminal. The canvas writes down each rectangle and each line of text as a **record**, and compares the list of records with the last one.
- The records that both lists hold, in the same order, leave the same pixels wherever no other record draws. So the rectangles of the other records are all there is to paint. The canvas joins those that are close, up to 8.
- It paints each rectangle from the back to the front, cut by `SCREEN_CLIP`, starting at the last record that covers all of it.
- No view says what changed, so none can forget to.

### 4. A font drawn for the project

- The 94 visible characters of ASCII, in lines of 16 pixels, with a few pairs moved closer. The bold form is the regular one drawn twice, a pixel apart.
- A glyph's −1 trit, which `GLYPH` paints in its second color, is the color **halfway** between the text and what is behind it. So a ternary mask holds a smoothed glyph at no cost.
- The drawing is text, `os/fonts/triune.txt`. `scripts/font.py` packs it into the module `Font`, and `scripts/check.py` fails if the two do not match.

### 5. The mouse in pixels

- `TOCanvasKeyboard` waits for a key and for the pointer together. It gives a move only while a button is held, as `keyMouseDragged`, and takes the moves that have arrived as one, so a slow program skips frames and does not lag.
- The view that uses `mouseDown` gets `mouseDragged` and `mouseUp` until the button goes up, wherever the mouse is.
- A window's title drags it, and some of the title always stays on the screen. A window that is `closable` has a box in its corner, as in NeXTSTEP, which closes it when the button goes up there.
- A terminal reports no moves, so its windows stay where they are.

### 6. Programs whose windows go anywhere

- The window of `calc` is the library's `TOCalculator`, and that of `files` is `TOBrowser`. Each can be made without a frame, to fill a terminal, or with one. The two programs are what is left around them.
- What was a key of the application is now a key of the window. `q` closes a window that can be closed, and ends the program in a terminal.
- What opening a file does is a closure that the program gives to `TOBrowser`: `files` runs `more` or `edit`.
- `desk` shows both on the screen, in one process, and opens files in a `TOViewer`, to read. There is no server of windows yet, so a window is always of the program that draws it.

## Alternatives considered

### Views that say when they change

NeXTSTEP's views call `setNeedsDisplay:`. It saves drawing what did not change, but every program must call it after each change, and one that forgets leaves a stale picture. Drawing a window with every control takes about 140 000 instructions, 1 ms.

### A font from outside

A free font turned into masks would look more finished. It would bring a file and a license of others into the repository.

### Cells on the screen too

Each cell would be 8 × 16 pixels. Programs would not change, but windows would jump from cell to cell, text could not be proportional, and the look of M16 would have nowhere to go.

### A second kit for pixels

The kit of the terminal would be safe from any change. But the responders, the windows, the springs and struts and the controls would exist twice.

### A buffer for each window

The kernel could keep each window's picture outside the screen, and moving a window would copy it. It needs memory the kernel does not manage today, a way for programs to name surfaces, and 307 200 trytes for a window as large as the screen. Cutting what is drawn needs one command.

## Consequences

- A program that draws by hand takes a `TOContext` where it took a `TOScreen`.
- Text lines up by columns of views, not by blanks: the font is proportional.
- There is no buffer behind the screen, so a host may show a frame that is half painted. Each rectangle is painted from the last record that covers it, which keeps that short: at most 9 000 instructions from the first change to the last in the drags measured, under 0.1 ms.
- The programs of the terminal carry the context and the new events: about 6 000 trytes of text each.

Measured on TVM, in instructions, with the clock counting instructions:

| What | Before | After |
|------|-------:|------:|
| Each fill of 10 × 10, in a list of 100 | 1 010 | 172 |
| Each glyph of 7 × 16, in a list of 100 | 1 453 | 341 |
| A `write` of one fill | 1 614 | 1 236 |
| A key in `edit`, in the terminal | 279 560 | 279 839 |

On the screen, with a window that holds every control and another over it, to the nearest 20 000:

| What | Instructions |
|------|-------------:|
| A key in a field | 140 000 |
| Painting everything | 240 000 |
| A frame of a window of 200 × 140 dragged over the other | 180 000 |
| A frame of the window of 420 × 360 dragged | 420 000 |

| Program | Text before (trytes) | Text after (trytes) |
|---------|---------------------:|--------------------:|
| `calc` | 49 973 | 56 983 |
| `edit` | 62 266 | 68 044 |
| `files` | 70 411 | 78 289 |
| `more` | 52 147 | 57 413 |
| `snake` | 48 933 | 54 623 |
| `desk` | | 108 870 |
