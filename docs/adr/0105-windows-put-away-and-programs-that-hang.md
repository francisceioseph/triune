# ADR-0105: Let the Dock keep windows and end programs, through the window server

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** `windows`, `workspace`, the kit ([os/tui.md](../../os/tui.md)), the programs of `/apps`

## Context

A window has had one size since it opened, and leaves the screen only by closing. [ADR-0099](0099-window-server.md) left one fault open: what a program that hangs has on the screen stays there, and a menu that it had open gets every press of the mouse, so nothing else can be used. The project owner chose that the Dock ends such a program. Milestone [M28](../architecture/roadmap.md#m28-the-kit-grows-up) asks for all three.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A corner changes the size.** A window that is `resizable` has a corner at the bottom right, 14 pixels a side, which belongs to the window whatever is under it. The mouse drags it, and the contents follow at each step. The window gets no smaller than its least size and no larger than the screen. A scene whose user chose a size keeps that one, and no longer grows with its contents. Files, Edit, Paint and Terminal have the corner. Terminal gives the new number of cells to its program, which hears `SIGWINCH`.

**A window put away stays with its program.** A box at the left of the one that closes it, or Alt M, hides the window. The program stops drawing it, and tells the server its number and title. The server tells the program of the desk, whose Dock shows a tile for each: the icon of its program and its title. A click on the tile brings the window back, by its number. A click on the tile of the program brings back the last one if no other window is left. The menu *Windows* lists them all, as the Dock may lack room. Without a desk nothing would show them, so the server sends them back at once.

**The server ends a program that hangs.** The other button of the mouse on the tile of a program that runs opens *Show*, *Quit* and *Force Quit*. The menu of the Workspace has *Force Quit* too, for the keys. After a question, the server sends `SIGKILL` to the process at the other end of the connection, whose number the kernel gave it, and forgets its windows at once.

**A program that does not answer loses the mouse.** With a press of a button the server asks the program whether it listens, and the kit answers before it does anything else. After three seconds without an answer, a menu that the program has open no longer gets the presses of others. An answer ends that.

## Alternatives considered

### The server ends a program by itself after a time

A long calculation in a program with one thread looks the same as a fault. The user knows which it is.

### Kill from the Workspace

The Workspace starts most programs, but not one that a shell in Terminal started. The server knows the process of every connection.

### Draw the outline of the new size, and lay out once at the end

It costs less at each step. Moves that have come already count as one, so a slow program skips steps and does not fall behind.

### Icons of the windows on the desk, as in NeXTSTEP

Windows cover the desk. The Dock is always seen.

## Consequences

- *Force Quit* loses what the program has not kept. A document loses at most its last seconds, as its draft is written while the window is open ([ADR-0107](0107-documents.md)).
- The Dock has room for three tiles of windows beside the seven programs of today.
- A program of another user, started with `su`, loses its windows but may go on running, as the server may not end it.
- Any program of the desktop can end another, as it can already with `kill`.
- A menu that the Dock opens now shows while another program is in front, and gets the keys. Until now it was there but not drawn.
- The version of the protocol is 2.
