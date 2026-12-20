# ADR-0075: Draw pictures of pixels in windows, and paint again only what changed in them

- **Status:** Proposed
- **Date:** 2026-12-20
- **Affects:** the modules `Image`, `Canvas` and `TUI` of Triune OS ([os/tui.md](../../os/tui.md)), `paint`, `workspace`

## Context

`paint` (milestone M14, [ADR-0055](0055-screen-pointer-blitter.md)) draws on the whole screen by itself, with no menu, and leaves only with `q`. M20 makes it a window of the Workspace, as Edit and Files are ([ADR-0062](0062-the-workspace.md)).

The canvas of [ADR-0058](0058-kit-over-pixels.md) draws windows from records: rectangles, round rectangles, text and masks. It compares the records of a drawing with those of the last one, and paints only where they differ. None of these records holds a picture that a program changes pixel by pixel. If a picture were drawn as a record whose words change with each stroke, every stroke would make the whole picture differ, and the canvas would send all of it to `/dev/screen` again: 180 224 pixels for a picture of 512 × 352.

`/dev/screen` already copies pixels from a list with `SCREEN_IMAGE` ([os/interface.md §5](../../os/interface.md)). So nothing below the library needs to change.

## Decision

### 1. `TOImage`

A new module, `Image`, has the class `TOImage`: a width, a height and a tryte for each pixel, row by row, as on `/dev/screen`. Each picture has a number that no other picture of the process has.

A picture remembers the rectangle that changed since it was last shown. Each drawing method adds what it changed to that rectangle. The canvas reads it and calls `clean()`.

The drawing methods use integers only:

| Method | Draws |
|---|---|
| `fill`, `frame` | a rectangle, or its edges a pen wide |
| `dot`, `line` | a square of the pen's side; a line of such squares at the steps of Bresenham's algorithm |
| `ellipse` | the ellipse inside a box, all of it or a ring a pen wide. A pixel is inside when (2*x* − *cx*)² *h*² + (2*y* − *cy*)² *w*² ≤ *w*² *h*², with the center doubled so that boxes of even sides have one. Each row is found with an integer square root. A word holds these products for pictures up to 1024 pixels wide and high |
| `flood` | the pixels of one color that touch a pixel, across or down, and those that touch them. Spans of rows grow from a stack in the heap, so a large area does not use the stack of the process |
| `stamp` | a mask packed as `GLYPH` takes it. Where a trit is 1 or −1, the pixel moves a number of quarters toward a color. The two masks of a letter ([ADR-0063](0063-smooth-letters-and-icons.md)) take 4 and 2 quarters, then 3 and 1, as the canvas does on the screen |
| `copy`, `paste` | a rectangle out of the picture and back, for Undo |

### 2. The image record

The canvas has a fifth kind of record. Its words are the rectangle, the address of the picture's pixels, the picture's number, the row and column of its top left pixel, its width and its height. A view draws it with `drawImage(_:row:column:)` of its context. A context of characters draws nothing for it.

After the canvas compares the two lists, it adds, for each image record of the new drawing, the rectangle that changed in its picture, cut to the record's. Then it cleans those pictures. So:

- a record equal to the last one paints only what the picture says changed;
- a picture that moved, or that another window stopped covering, is painted where the record differs, as any record is;
- a picture that was freed and replaced by another at the same address still differs, by its number.

The canvas keeps the pictures of the drawing alive until it has sent them. The list that the screen shows keeps only their addresses, which it compares and never reads.

To paint part of an image record, the canvas copies the rows of that part into one `SCREEN_IMAGE` command. An image record covers what is behind it, as an opaque rectangle does.

## Consequences

- A program can keep a picture and draw on it, and the canvas paints only the pixels that the program changed. Measured with `tests/objc/image.to` (`the_canvas_paints_what_changed_in_a_picture`), in instructions from the key to the end of the drawing, to the nearest 20 000:

  | What changed | Instructions |
  |---|---|
  | A dot of 2 × 2 | 40 000 to 60 000 |
  | A rectangle's edges, 120 × 80 | 120 000 |
  | A ring of an ellipse, 101 × 60 | 160 000 |
  | Text, six letters | 140 000 |
  | A line across the picture, pen 3 | 700 000 |
  | A fill of the inside of that rectangle, about 8 000 pixels | 740 000 |
  | Everything on the screen painted again | 540 000 |

- The test also compares each of these pictures with the one that painting everything leaves, and the shapes with models written in Rust: Bresenham's line, the equation of the ellipse, and a fill by search.
- A record that changes nothing costs as before: the canvas looks at the image records once more after the comparison.
- The pixels of a picture are in the heap of the program that draws it: 256 000 trytes for 640 × 400.

## Alternatives considered

- **Put the picture's pixels in the record.** The comparison would find each change, but it would read the whole picture at each drawing, and the lists would grow by the picture's size.
- **Give the record a counter that each change moves.** Simple, but each stroke would paint the whole picture again.
- **Let the program draw on `/dev/screen` by itself, inside its window.** The canvas would not know what covers the window, and would paint over it.
