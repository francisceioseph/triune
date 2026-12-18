# ADR-0055: Add a screen with a blitter and a pointer to the full platform, and show them in a window drawn over X11

- **Status:** Accepted; the size of its screen is superseded by [ADR-0061](0061-a-larger-screen.md)
- **Date:** 2026-12-18
- **Affects:** [spec §9.6–9.8](../../spec/09-platform.md#98-devices), TVM, a new crate `tdisplay`, `tos run`, [os/interface.md](../../os/interface.md)

## Context

The roadmap leads to a desktop in the spirit of NeXTSTEP ([roadmap](../architecture/roadmap.md#toward-a-graphical-workspace)). The kit of [ADR-0054](0054-tui-kit.md) draws in the cells of a terminal. The full platform has no pixels and no mouse: the mouse of M13 comes through the terminal, as escape sequences.

Three facts shape the design:

- TVM runs about 8 million instructions a second on a laptop of 2021. A loop that writes each of 640 × 480 = 307 200 pixels, at about five instructions a pixel, would take about 0.2 s. Programs cannot draw a screen pixel by pixel.
- The Rust crates use only the standard library ([AGENTS.md](../../AGENTS.md#build-and-test)).
- Tests need every run to repeat exactly ([ADR-0046](0046-console-size-and-real-time.md)).

## Decision

### 1. A screen in RAM, a tryte a pixel

- The full platform gains a **screen** in page −7, at `0hZ600` (= −15309).
- Its picture is a **framebuffer** in RAM, at the physical address in `BASE`. It has `WIDTH` × `HEIGHT` pixels, row by row. On TVM that is 640 × 480.
- A **pixel is a tryte**, three trits a channel: red in t6–t8, green in t3–t5, blue in t0–t2. Each channel is in −13 … 13.
- 0 is the middle gray, and negating a pixel inverts its color.

### 2. A blitter that runs lists of commands

- The screen runs a **list of commands** from RAM, by DMA, with `LIST`, `COMMAND` and `STATUS` as the disk does.
- `TARGET` and `SOURCE` choose surfaces in RAM. `FILL`, `COPY` and `GLYPH` draw.
- `FILL` and `COPY` take a **weight** in 0 … 27, which blends the new color with the old: the result is (*k* × *new* + (27 − *k*) × *old*) / 27, rounded to the nearest integer.
- `GLYPH` draws a **ternary mask**: 1 is the foreground, −1 the background, and 0 leaves the pixel. That is text with a background, or with none, in one command.
- The end of a list is interrupt source 4.

### 3. A cursor drawn by the device

- A 16 × 16 ternary mask at `CURSOR`, shown at `CURSOR_X`, `CURSOR_Y` over the picture, without being written to it.

### 4. A pointer

- The full platform gains a **pointer** in page −8, at `0hZ300` (= −17496).
- It shows a queue of events: move, press, release and wheel, with position, button and the buttons held.
- A write to `NEXT` consumes an event, as a write to `RX` consumes an octet of the console.
- It is interrupt source 3.
- There is no keyboard device. A window that shows the screen sends its keys to the console's input, as a terminal does.

### 5. A window over X11, written by hand

- The new crate `tdisplay` speaks the X11 protocol over the Unix socket of `$DISPLAY`, with only the standard library.
- It authenticates with `MIT-MAGIC-COOKIE-1` from the `.Xauthority` file.
- It opens a window, sends the picture with `PutImage`, and turns X events into pointer events and console octets.
- `tos run --display` opens it.
- `System` gives the host the picture and the cursor as RGB, and takes pointer events from another thread.

### 6. Triune OS

- The kernel keeps the framebuffer in the last pages of RAM, which it does not give out.
- `/dev/screen` takes lists in words, and its commands draw on the screen only: no command names an address. The kernel copies glyphs and images into a page of its own, and runs one short list of the device's for each command ([os/interface.md](../../os/interface.md#the-screen-and-the-pointer)).
- `/dev/pointer` gives events of five words. The kernel moves the cursor to the pointer at the pointer's interrupt, so the cursor follows the mouse while programs are busy.
- `ppoll` waits for several files at once, so a program waits for a key and for the mouse together.
- `Pixels`, a TObjC module, gathers commands into one `write`. `paint` is the demo.

## Alternatives considered

### Pixels in a word

Nine trits a channel would give 19 683 levels. It takes three times the memory and makes every copy three times dearer. 27 levels is close to the 32 of a 16-bit "high color" screen.

### A framebuffer outside RAM

Video memory that only the blitter reaches would make the screen's state the device's own. A framebuffer in RAM lets the kernel keep surfaces off the screen with the same commands, and lets the hart write pixels when it must.

### One command a register write

A blitter driven through registers, one operation at a time, costs a system call or several stores per rectangle. A list costs one `write` a frame.

### A web page, WebAssembly, or a windowing crate

- A local web page with a `<canvas>` needs no crate. It keeps the screen in a browser, apart from the terminal.
- TVM compiled to WebAssembly runs slower than native code, needs a target that is not installed, and has no threads or `Instant` without help from JavaScript.
- `minifb`, SDL or `winit` would open a window on every system, but they are new dependencies.

The user chose a native window with no dependency. The price is that it works only where an X server runs: Linux with X11, or XWayland.

## Consequences

- Programs draw at the host's speed: a full screen is one `FILL`.
- The kit of M13 can gain a second way to draw, into pixels (M15), and keep its views and responders.
- The spec grows by two devices and two interrupt sources. The kernel needs drivers, and a way to wait on more than one file.
- `tdisplay` works only with an X server whose visual is TrueColor with 24 or 32 bits a pixel.
- Runs stay repeatable: the screen does not change `TIME`, and tests read the picture through `System` instead of a window.

Measured on TVM, in instructions, with the clock counting instructions:

| What | Instructions |
|------|-------------:|
| One `write` that fills the whole screen | 1 843 |
| A loop that stores each pixel of the screen, in C | about 3 455 520 |
| Each fill of 10 × 10, in a list of 100 | 1 031 |
| Each fill of 10 × 10, a `write` each | 1 609 |

- The blitter fills the screen about 1 900 times faster than a loop could. At 8 million instructions a second, the loop would take about 0.4 s.
- A command costs about 1 000 instructions in the kernel, most of it copying its words one `copyin` at a time. Copying a whole list at once would make lists cheaper; M15, which draws views by many commands, may need it.
- `paint` is 22 721 trytes of text, less than half of `snake`, which carries the kit of M13.
