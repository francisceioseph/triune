# ADR-0106: Keep a program with its icon and its file types in a folder, and choices in files by subject

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** `/apps`, `/etc`, `workspace`, the kit ([os/tui.md](../../os/tui.md)), `tos`, `scripts/icons.py`

## Context

[ADR-0099](0099-window-server.md) made each program of the desktop a file of `/apps`. The rest of what the desktop knows of a program is written into `workspace`: its icon, by a number in the kit, and that pictures open in Paint and all else in Edit. A program that someone adds has neither. The choices of the user are in one file, `.workspace` ([ADR-0064](0064-day-night-and-depth.md)), and only the Workspace can change them.

With the programs that milestone [M28](../architecture/roadmap.md#m28-the-kit-grows-up) adds, a Dock that shows all of `/apps` would not fit on the screen.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A program of the desktop is a folder, `NAME.app`.** As in NeXTSTEP, it holds all that belongs to the program:

| File | Holds |
|------|-------|
| `NAME` | the program |
| `Info` | lines of a name and a value: `about` says what it does, and each `opens` is an ending of the names of files that it opens, or `*` for all others |
| `Icon` | its icon: three layers of 48 rows of 48 characters, which are the levels of [ADR-0063](0063-smooth-letters-and-icons.md) |

Only the program is needed. One without an icon shows that of any program. The connection to the window server has the name of the folder, so a copy with another name is another program.

**The icon goes to the server as a picture.** The server draws masks only from the kit, at addresses that every program shares ([ADR-0099](0099-window-server.md)). The Dock mixes the layers of an icon with the colors of the look, and again when the look changes.

**Files shows a bundle as one thing,** with a sign of its own, and opening it starts the program, in whatever folder it is. A file opens in the program that names its ending, or else in one that opens `*`. The first by name wins. In a terminal, `files` shows a bundle as the folder that it is.

**The Dock shows the programs that stay there, and the others while they run.** The other button of the mouse on a tile has *Keep in Dock*. The menu *Open* of the Workspace has all of `/apps`.

**Choices are files by subject,** in the same lines as `Info`. Those of the system are in `/etc/preferences`, and those of the user in `~/.preferences`. A name that the user's file has hides those of the system. A subject is a program, such as `Workspace` with `dock`, or `Desktop` with what all share: `look`, `background` and `clock`. A file is written beside the old one and renamed.

**Preferences changes those of `Desktop`,** and tells the other programs with the message that says that files changed. The background may have a quarter of the color of −1 or of +1. A clock may show at the bottom left; there is none until the user asks for it.

## Alternatives considered

### A table of programs in `/etc`

One file with a line for each program needs no folders. But installing a program would then change a file that others share, and moving or removing it would leave a line behind.

### A property list, or JSON

They hold trees, and need a parser. Nothing here has more than a name and a value, and `grep`, `sed` and `sh` read a line.

### Let the server draw masks from the memory of a program

The masks would have to go through the socket, with a cache in the server for each program. A picture already does that.

### Sections for each language in a bundle

NeXTSTEP kept the texts of a program for each language in its bundle. No program here has a second language yet, so nothing would test it.

## Consequences

- Positive: a program is installed by copying a folder, and removed by moving it to the Bin.
- Positive: a choice can be read and changed with an editor.
- Negative: a choice in the old `.workspace` is not read. Night and the shelf are to be chosen again.
- Negative: any folder whose name ends in `.app` looks like a program in Files, and only a shell or Terminal opens it as a folder.
- Neutral: `/bin/paint` stays, as a link to the program in the bundle.
- Neutral: a program that Files started from another folder shows in the Dock only while it runs, since only `/apps` is searched at the start.

## References

- [ADR-0062](0062-the-workspace.md): the Dock and the icons.
