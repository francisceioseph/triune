# ADR-0048: Write full-screen programs over a TObjC library that diffs the screen, decodes keys, and runs views in an application's loop

- **Status:** Accepted; its views and focus are extended into a kit by [ADR-0054](0054-tui-kit.md); the keys and the cells hold characters instead of octets since [ADR-0096](0096-text-is-utf-8.md)
- **Date:** 2026-12-12
- **Affects:** [os/tui.md](../../os/tui.md), the library module `TUI`, the new program `more`, `sh`, the boot tests

## Context

With the terminal's size ([ADR-0046](0046-console-size-and-real-time.md)) and raw mode ([ADR-0047](0047-termios.md)), Triune OS can run full-screen programs. M11 plans four: a pager, an editor, a calculator and a game. Each needs the same three things:
- draw on the window without flicker and without sending the whole screen on each key;
- read the cursor keys, which come as escape sequences;
- react to a resize.

The roadmap also names a user-interface kit in the style of NeXTSTEP. It would come first over the terminal, then over a framebuffer.

Two costs bound the design. A TObjC message costs tens of instructions, and an empty line in `sh` already costs about 61 000 instructions. Programs also weigh 50 000 to 80 000 octets, and the system disk is small.

## Decision

1. **A library module, `TUI`, in TObjC** (`os/user/lib/to/TUI.to`). Only the programs that import it link it. It is described in [os/tui.md](../../os/tui.md).
2. **`TOScreen` keeps two grids:**
   - what the program wants and what the terminal shows, a C array of octets and one of styles each;
   - `refresh()` sends only the cells that differ, with `CUP` and `SGR`, in one `write`;
   - the loops over cells use `tword`.
   A program redraws everything for each key, and the terminal gets only the change. The screen uses the terminal's alternate screen and hides the cursor, and `end()` gives both back.
3. **Styles are an `int`:** bold, underline and reverse, and 8 colors for the foreground and 8 for the background, as 1 + the ANSI color, 0 being the terminal's default. Only ASCII is drawn: Triune OS has no encoding beyond octets.
4. **`TOKeyboard` decodes keys:**
   - an octet is its own key;
   - `ESC [` and `ESC O` sequences give named keys;
   - Escape alone is told apart by a timeout of one tenth of a second, set with `VTIME`.
   Keys are `int`s, not objects, so that a key costs no allocation.
5. **Views and the application:**
   - `TOView` has a frame, `draw(on:)` and `handle(key:)`;
   - `TOLabel` shows a line;
   - `TOApplication` owns the screen, the keyboard and the views, and its `run()` loops: resize on `SIGWINCH`, draw, wait for a key or a tick, give the key to the focused view, then to itself.
   A program subclasses `TOApplication`. Raw mode leaves `ISIG` off, so Ctrl-C is a key, and `q` and Ctrl-C quit unless a program says otherwise.
6. **Programs over it:** `edit`, a text editor in the style of nano; `calc`, a calculator whose results show in decimal, balanced ternary and heptavintimal; and `snake`, a game whose ticks come from `interval`, with a seed for tests. And **`more`**, the first of them:
   - it pages through files or standard input, with search;
   - it reads keys from `/dev/console` when its input is a pipe;
   - it copies its input when its output is not a terminal.
7. **The shell edits its lines** with `TOKeyboard` (not `TOScreen`, so that `sh` stays smaller) when standard input is a terminal that echoes: cursor keys, a history of 100 lines, completion with Tab, and Ctrl-C, Ctrl-D, Ctrl-U and Ctrl-L ([os/sh.md](../../os/sh.md#editing-the-line)). It draws with backspaces and blanks only, which every terminal understands. With echo off, as after `stty -echo`, it reads lines as before.
8. **Testing:**
   - The boot tests play a program's output into a small VT100 written for the tests ([os/tests/screen/mod.rs](../../os/tests/screen/mod.rs)). They compare screens, not escape sequences.
   - The VT100 records the alternate screen each time a program leaves it.
   - The kernel's console echoes input typed ahead only once echo is back on, so the keys a test types for a full-screen program do not show in the shell's transcript.

## Alternatives considered

### A curses-like library in C

It would be faster, and familiar. But the programs of Triune OS are in TObjC since M6 ([ADR-0033](0033-tobjc-userland.md)), and the kit of the roadmap is meant to show the language. A C library would need a TObjC layer over it anyway.

### Sending the whole screen on each key

It is simpler, with no second grid, but 80 by 24 cells and their sequences make about 2 000 octets per key, each a `TX` write and a host call. Diffing sends tens.

### Keys as objects

A `TOKey` with a code and modifiers reads better, but each key would allocate. An `int` with named constants is enough for the keys a terminal sends.

### Responder chains, target and action, and windows now

NeXTSTEP's kit has them, but target and action needs closures or selectors as values, and windows need overlapping drawing. Both wait. The view, the focus and the loop are the part that full-screen programs need today.

## Consequences

- `more`, and the editor, calculator and game of M11, share drawing, keys and the loop. Each program is mostly its own logic.
- A redraw costs the program's drawing plus a pass over the cells. In `edit`, a key costs about 360 000 instructions, a few milliseconds on TVM built for release.
- The library speaks ANSI escape sequences and assumes the host's terminal understands them, as every terminal emulator in use does.
- `TOApplication` catches `SIGTERM`, `SIGHUP` and `SIGQUIT`: it leaves the alternate screen and ends, and the shell restores the modes ([ADR-0047](0047-termios.md)). `SIGKILL` cannot be caught, and leaves the alternate screen on until a program leaves it.
