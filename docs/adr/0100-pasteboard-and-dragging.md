# ADR-0100: Keep the pasteboard in a file, and pass what is dragged through the server

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** `windows`, the kit ([os/tui.md](../../os/tui.md)), the programs of `/apps`, `TRIUNE_SCREEN` ([ADR-0099](0099-window-server.md))

## Context

The programs of the desktop are processes since [ADR-0099](0099-window-server.md). What Cut and Copy took was a variable of the program, so Edit and Terminal no longer shared it. A drag stayed in the program that began it. The demo of [M27](../architecture/roadmap.md#m27-a-desktop-of-many-programs) copies a text in Edit and pastes it in Terminal.

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

### The pasteboard is a file

- `windows` makes a folder in `/tmp` that only its user can open, with the socket, `socket`, and the pasteboard, `text`. `TRIUNE_SCREEN` names the folder. The server removes it when it ends.
- `keepText()` writes a new file and gives it the name `text` with `rename`, so a program that pastes finds a whole text, the old one or the new one. `takenText()` reads it when it is asked for, and not before.
- If the disk has no room, the program that copied keeps the text for itself, and the others have nothing, not something old.
- Any program can take part: `edit` in Terminal does, and so does `cat $TRIUNE_SCREEN/text`.
- It holds text only. Another kind of thing would be another file.

### A drag goes through the server

- The mouse is of the program where its button went down until it goes up, as before. When that program drags something, it tells the server its title and its text.
- The server knows the windows of all. It tells the program under the mouse that something came, where it is, that it left, or that it was dropped, and tells the first whether the mouse is over a window of its own.
- A view takes what comes from another program with the same `accepts` and `drop` as from its own. A program can also take what no view wants, with `take(_:)`.
- The text says what is dragged. So far only Files begins a drag that others take, and its text is a path. The one who takes it checks that: a path is not trusted because it was dragged.
- **Edit** and **Paint** open a file that is dropped on them, or on their tile in the Dock. **Terminal** types it as one quoted word, and refuses one with control characters.

## Alternatives considered

### The pasteboard in the server

A copy would send the text to the server, and a paste would ask for it. A paste would then have to wait for an answer among other messages, and the server would hold a text of any size in its memory. A file needs neither, and the file system already says who may read it.

### Send the text to every program at each copy

Each of twelve programs would keep a copy of a text that most never paste.

### The program under the mouse asks for what is dragged when it is dropped

It would spare the text when a drag only passes over a window. Paths are short, and a view needs the text to say whether it takes it. The server refuses a message of more than 3000 words that goes on to another program.

## Consequences

- A copy costs a write to the disk.
- A server that is killed leaves its folder in `/tmp`.
- The pasteboard ends with the session.
- A text that is selected cannot be dragged yet.
