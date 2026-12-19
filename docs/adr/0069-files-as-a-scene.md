# ADR-0069: Describe the window of Files, with a toolbar, a shelf and an Inspector

- **Status:** Proposed
- **Date:** 2026-12-19
- **Affects:** [os/tui.md](../../os/tui.md), the library modules `Browser`, `Views`, `Columns`, `Controls`, `TUI`, `Canvas`, `Icons`, and the new `Shelf` and `Preferences`; `files`, `workspace`

## Context

`files` has columns, a table and drags since [ADR-0062](0062-the-workspace.md), in a window placed by hand: a line with the path, a panel with three buttons, and alerts for a new name, a new folder and a filter. The design of the desktop draws another window, and [ADR-0066](0066-views-from-descriptions.md) gives a way to write it once for the terminal and the screen.

## Decision

### 1. What a description can hold

- `TOEmbed` shows a view that the program made and keeps, such as the columns. `TOStrip` is a strip from edge to edge of a window: a toolbar under its title, or a line at its bottom. `TOInset` puts space around a node. A scene whose body has strips overrides `edge()` to return 0.
- A button may show a sign in place of its title, and may be down. In a terminal it shows the title.
- A list may show a sign before each item, and says something when it is empty.

### 2. The window

- The title is the folder. Under it, the **toolbar** has Back, Forward, Columns or Table, a field to search, which narrows the folder as one types, and the button of the Inspector.
- The **shelf** has Home, the Bin, and between them what the user drops there, or puts there with Alt K. Something dropped on a folder of the shelf goes into the folder.
- The **Inspector** shows the name, in a field where it can be changed, the kind, the size, the date, the links and the first lines of a text. A new folder is made at once, and its name is then typed there.
- The **last line** says what happened, with a button that undoes it, and how many items there are. It stays until something else happens.
- The Bin shows as a place of its own, without the folders that it is in.
- Names that start with a dot are of programs, and hidden, unless Alt Shift H shows them.

### 3. In a terminal

The same body leaves out the toolbar and the shelf, as the keys are enough, and shows the folder in a line at the top, as there is no title. Alt F shows the field to search.

### 4. Preferences

`.workspace` in the user's folder has lines of a name and a value. `TOPreferences` reads the values of a name and writes them back, leaving the others as they are; the new file takes the place of the old when it is complete. The shelf is in lines `shelf PATH`, beside `look`.

## Alternatives considered

### Two windows, one for the terminal

Each could use all that its context has. They would grow apart, and the kit would not learn what one body needs to serve both.

### Nodes for the columns and the table

`TOEmbed` hides that they are kept views. A node would need to describe rows read as they are needed, and drags. It can come when a second program wants it.

### A shelf with files dragged out of it

As in NeXTSTEP. A drag from the shelf could mean the file, or only its place. Alt K takes a thing off it.

## Consequences

**Easier:**

- Everything that the window can do is in sight, and in the menu with its key.
- Other windows can have a toolbar, an Inspector and a last line in a few lines of code.

**Harder:**

- The window has about 60 nodes. The measures in the Workspace, in instructions, against the limit of 1 000 000:

  | What | Before | Now |
  |------|-------:|----:|
  | Down, in a folder of 45 names | 245 000 | 700 000 |
  | Right, to another column | 330 000 | 960 000 |
  | Left | 590 000 | 780 000 |

  To stay under it, the folder read last is kept until its date changes, and the buttons of the toolbar are made again only when one changes.
- A change that another program makes in the same second as the last one read may not show until the next.
