# ADR-0099: Give the screen to a window server, which joins the lists of its programs

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** `windows`, `workspace`, the programs of `/apps`, the kit ([os/tui.md](../../os/tui.md)), the tile of a program in the Dock ([ADR-0062](0062-the-workspace.md))

## Context

`workspace` was one process with every program of the desktop inside. A fault in one ended all, a long search in Files stopped the shell in Terminal, and a program that was not built into it could not have a window. Milestone [M27](../architecture/roadmap.md#m27-a-desktop-of-many-programs) asks for programs that are processes.

The kit draws a window by writing records down (fill, text, round rectangle, mask, picture), and paints only where the list of now and the list of before differ ([ADR-0058](0058-kit-over-pixels.md)). A list of Files has some hundreds of records.

The project owner delegated this phase and reviewed it afterwards.

## Decision

**A process has the screen: `windows`.** It has `/dev/screen`, `/dev/pointer` and the keys of the terminal. It makes a local socket ([ADR-0098](0098-local-sockets.md)) in a folder that only its user can open, names the folder in the variable `TRIUNE_SCREEN`, starts one program, and ends with it. A program that finds no such variable runs itself again under a server of its own.

**A program sends lists, not pixels.** Each of its windows is a list of the records that the kit made already, counted from the window's corner. A frame says where each window is, and brings only the lists that changed. The server puts the lists of all windows together, from the back to the front, and paints what changed, as one program did before. A window that moves sends eight words.

**The server believes nothing.** It checks every number of a record, cuts it to the window, and closes the connection of a program that sends something else. It never waits for a program: what one does not read gathers, and after 30 000 words it is gone. One that never stops talking has its turn, and then come the others. A program can still disturb those of the same user, as it can with `kill`.

**Pictures are copied.** A program sends the rectangle of a picture that changed, as runs of one color where that is shorter, and the server keeps its own.

**The one who draws a window draws its frame**, its title, its shadow and its menu. The kit is in both, at the same address, so a mask goes as that address.

**The windows in front say who has the keys.** The program of the first window that is no menu is the active one. The menus of the others are hidden. A window comes to the front when its program says so, after a click.

**A window that popped up gets every press**, wherever it is, as in one program.

**Each program of the desktop is a file of `/apps`,** a process with one menu and any number of windows. `workspace` is one more: it shows folders, the desk and the Dock, starts what `/apps` has, and passes paths to the program that opens them.

## Alternatives considered

### A buffer of pixels for each window

The server would copy pixels and know nothing of text. A window of Files is 780 × 516 pixels, 402 480 trytes, a twelfth of the memory of the machine, and the Dock has seven programs. Buffers also need the program to paint again at each size, and to send all of what it painted.

### Shared memory for pictures and lists

It would spare a copy. A program could then change a list after the server checked it, and shorten the file while the server reads it, which ends the server with `SIGBUS`. The server would have to copy first, and little would be left of the gain.

### Frames and menus drawn by the server

A program that hangs could still be moved and closed. The server would need the kit's windows, and a menu would go through the socket item by item. What a hung program leaves on the screen is a fault of this decision; `kill` ends it from Terminal, and [M28](../architecture/roadmap.md#m28-the-kit-grows-up) lets the Dock do so.

### Display PostScript, or commands as in X11

Both let a program send any drawing. Here every program has the same kit, and its records are all that it draws.

## Consequences

- A program that fails takes only its own windows with it.
- A program costs memory: the kit's data, its lists and its heap, besides the pages that all share. With little memory, a program does not start, and the Workspace says so.
- A press goes to the server, to the program, and back as a frame: three changes of process before the screen changes.
- A step of a window that the mouse drags takes about 1 500 000 instructions, in the kernel, the server and the program together. The limit in the test was 1 000 000 for one process, and is now 3 000 000.
- `paint` is now `/apps/Paint`, and `/bin/paint` a symbolic link to it.
