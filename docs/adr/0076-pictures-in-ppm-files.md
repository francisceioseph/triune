# ADR-0076: Keep pictures in PPM files, a channel to an octet

- **Status:** Proposed
- **Date:** 2026-12-20
- **Affects:** the module `Paint` of Triune OS ([os/tui.md](../../os/tui.md)), `workspace`, `paint`

## Context

Paint ([ADR-0075](0075-pictures-in-windows.md)) draws pictures whose pixels are trytes: three channels of −13 to 13. To keep a picture, it needs a format for files.

A file of Triune OS holds octets ([os/interface.md](../../os/interface.md)). A tryte has 19 683 values, and an octet 256, so a pixel cannot be one octet. A channel can: it has 27 values.

The format should be one that other systems open too, so that a picture drawn here can be looked at on the host, and one drawn there can be opened here.

## Decision

Paint keeps pictures in **PPM**, the format of Netpbm for colors:

| Part | What it is |
|---|---|
| The header | `P6`, the width, the height and the largest value, in decimal, each after a blank. Paint writes `P6`, a new line, `WIDTH HEIGHT`, a new line, and `26`, a new line |
| The pixels | row by row, from the top left; three octets for each, red, green and blue |
| A channel | *c* + 13: −13 is 0, 0 is 13, and 13 is 26 |

A picture of 512 × 352 takes 540 686 octets: 14 of header, then 3 for each of its 180 224 pixels.

Paint reads:

- `P6`, and `P3`, which writes each value in decimal, with blanks between;
- comments, from `#` to the end of the line, in the header of either;
- any largest value from 1 to 255. A value *v* of 0 … *m* becomes the channel nearest to 26*v* / *m*, less 13, the half rounded up. With *m* = 26 this is exact, so what Paint writes it reads back as it was.

It refuses, and says why, a file that is not `P6` or `P3`, a largest value outside 1 … 255, a value above the largest, a picture larger than the screen of 1024 × 768, and a file that ends before its picture does.

Paint writes a new file beside the one it replaces, and gives it that name when it is whole, as Edit does ([ADR-0070](0070-one-editor-that-keeps-changes.md)): a failure leaves what was there.

In the window of Paint:

| Command | Keys | Does |
|---|---|---|
| New | Alt N | a white picture of 512 × 352 |
| Open… | Alt O | asks for a file, from `/home` |
| Save | Alt S, Ctrl-S | writes the picture to its file; a new picture asks for a name first, `Untitled.ppm` in `/home` |
| Save As… | Alt Shift S | asks for a name, and whether to replace a file of that name |
| Revert to the File | Alt R | takes the picture of the file again, as a change that Undo takes back |

What would lose changes that were not saved asks first: closing the window, New and Open.

Files, in the Workspace, opens a file whose name ends in `.ppm` in Paint, and any other in Edit. A picture already open is brought to the front, as a text is.

## Consequences

- A picture drawn here opens on the host with any program that reads PPM, and one made there in PPM opens here, with its colors to the nearest of the 19 683.
- The test `pictures_are_kept_in_ppm` writes a picture, checks each octet of the file, reads it back, reads a file in `P3` with comments and a largest value of 255, and checks what Paint refuses. `paint_draws_in_a_window` saves a picture, replaces it with a new one, and opens the file again.
- Measured on a picture of 512 × 352, in instructions from the key to the end of the drawing, the reading and writing of the file by the kernel included: saving, 37 520 000; opening, 29 520 000.
- Reading takes the file in one buffer of its size, the picture, and the copy that Paint keeps: about 900 000 trytes for 512 × 352.

## Alternatives considered

- **A format of our own, a tryte to a pixel.** Smaller, but the host could not open it without a converter, and Triune OS has no other program that would.
- **PNG.** Its compression wants a library or a lot of code.
- **PPM with 255 as the largest value.** Every program reads it, but a channel would be scaled and rounded both ways, and the 27 values of a channel would not come back exactly.
