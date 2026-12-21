# ADR-0062: Give Triune OS a Workspace, with a menu, a Dock and windows that float

- **Status:** Accepted; where Log Out goes is superseded by [ADR-0067](0067-log-out-ends-the-session.md), and `paint` on the whole screen by [ADR-0075](0075-pictures-in-windows.md)
- **Date:** 2026-12-18
- **Affects:** OS, TObjC libraries, `tos`

## Context

Since [ADR-0058](0058-kit-over-pixels.md), `desk` shows a few windows on the screen, opened by four buttons. The roadmap's milestone M17 asks for a session that starts in a Workspace in the style of NeXTSTEP, opens programs from a Dock, and moves files between folders. The look stays that of [ADR-0059](0059-look-of-the-kit.md).

Everything still runs in one process. A window server with processes of their own is left for later.

## Decision

### 1. Windows that float

- A `TOWindow` whose `floating` is true stays over the other windows, and under those that pop up or are modal. It never gets the keys, and a click on it does not change which window does.
- A window that pops up may have an `opener`. A click on the opener goes on to it, where any other click outside only takes the popup away. So one click goes from one menu to the next.

### 2. A menu for the window in front

- `TOMenu` is a vertical list of titles that floats at the top left, and its title drags it. A `TOMenuItem` has a title, and an action or items of its own, which open at its side.
- `menuItems()` of a window says what its menu holds. The Workspace shows those of the window that gets the keys, then its own: Open, Windows and Log Out.
- An item shows the key that does the same in the window. There are no keys that work everywhere: a letter belongs to the field or the list that has the focus.

### 3. A Dock

- `TODock` floats at the right edge. A tile has an icon and a name. A bar at its left says that the program has a window open.
- A click brings the last window of the program to the front, or starts the program.
- `paint` draws on the screen by itself, so it runs as a process on the whole screen, and the Workspace draws again when it ends.

### 4. Icons are ternary masks

- An icon is a mask of 48 × 48 trits: 1 is a line, −1 what is inside the lines, and 0 clear. `GLYPH` of the blitter draws it in two colors in one command.
- They are drawn in `os/fonts/icons.txt`, which `scripts/icons.py` packs into the module `Icons`. `scripts/check.py` checks that the two match.

### 5. The file viewer in columns

- `TOColumns` is a row of lists. What is selected in one says what the next holds. Left and Right go between them, and as many show as fit.
- The window of `files` shows a folder in columns or as the table of ADR-0059, and `v` changes it. The Workspace starts with columns and the terminal with the table.
- A column reads only the names and which are folders, as `getdents64` gives them. The panel reads the status of the one selected.
- Letters do not search in a column, since they are the keys of `files`. `/` filters.

### 6. Moving and copying files

- The mouse drags a name after 4 pixels, and a label follows it. The folder it would go into is outlined: one in a list, or the one a column shows. Letting go moves the file, also into another window. Escape gives up.
- In the kit, a view says what can be dragged from it with `dragged(fromRow:column:)`, and what it takes with `accepts(_:row:column:)` and `drop(_:row:column:)`. `TOList` has closures for the three.
- `x`, `c` and `p` cut, copy and paste, in a terminal too. `n` makes a folder. One name at a time is chosen.
- A file that would replace another asks first. A folder never replaces anything, and cannot go into itself.
- A move is a `rename`. A copy is written as `.part` beside its place and renamed when complete, so a full disk leaves nothing half done.
- After a change, the other windows of folders read theirs again.

### 7. The session

- `tos run --display` types `workspace` before anything else, so the session starts there. Log Out goes back to the shell. With `--shell` it starts in the shell.
- `init`, the kernel and the disk do not know whether someone looks at the screen: the machine always has one.
- `workspace` takes the place of `desk`.

## Alternatives considered

### The Workspace as the program `init` starts

It would need a way to tell `init` whether a window shows the screen, and the machine would lose its terminal. Typing the command needs neither.

### Keys for the whole menu, as NeXTSTEP's Command key

The console carries octets, and Alt with a letter arrives as Escape and the letter, which the kit reads as Escape. The menu shows the letters that the windows already take.

### A menu bar at the top

NeXTSTEP's menu is a window like any other, which the kit has. A bar would take a row of the whole screen.

## Consequences

- Programs say what they can do in one place, `menuItems()`, and keep their keys.
- The menu and the Dock are in modules of their own: programs in the terminal do not carry them.
- Everything is measured in instructions, of which TVM runs about 130 million a second:

| | Before | Now |
|--|-------:|----:|
| a frame of a dragged window, at most (the limit set was 1 000 000) | 620 000 | 820 000 |
| a key in `edit`, in the terminal | 280 180 | 280 831 |
| `files` opens `/bin` as a table | 2 045 108 | 2 044 179 |
| `files` goes from the table of `/bin` to columns | | 1 001 763 |
| copying the largest program, 432 000 octets | | 23 554 575 |

- The frame costs more because the menu and the Dock are also drawn and compared, and a window of folders holds more names.
- A copy holds the Workspace until it ends: about 0.2 s for the largest program.
- Programs in the terminal grow by some 3 000 trytes of code, for the drags in `TUI`, which they do not use.
- A program that hangs stops the whole Workspace, until it has processes for its windows.
