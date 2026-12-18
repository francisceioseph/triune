# ADR-0064: Give the kit in pixels a look of its own: depth as a trit, one accent, day and night

- **Status:** Proposed
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), the library modules `TUI`, `Canvas`, `Controls`, `Columns`, `Menu` and `Dock`, `workspace`, `scripts/check.py`

## Context

[ADR-0059](0059-look-of-the-kit.md) took the look of the kit from the design tokens of Ant Design, which are made for pages of the web. Milestone M18 gives the desktop a design of its own: the ethos of NeXTSTEP, with what is known today about clear and accessible interfaces, as in Apple's Human Interface Guidelines. The user reviewed the design before this milestone.

## Decision

### 1. Depth is a trit

- What is **raised** (+1) can be pressed: buttons, a choice from a list, the tiles of the Dock. What is **flat** (0) says something, or holds the rest. What is **sunken** (−1) holds content: fields, lists, tables, text.
- Light comes from above. A raised thing has a line of light along its top, a pixel high, and a sunken one a line of shade. What cannot be used is flat.
- The context keeps what is being drawn on in `surface`, a trit, which `push` saves and `pop` brings back. The smooth edges of letters ([ADR-0063](0063-smooth-letters-and-icons.md)) need it.

### 2. One black title bar, and one accent

- The title bar of the window that gets the keys is black, the strongest contrast on the screen, and white by night. All others are gray.
- Gray does the work. One blue, `accent`, says that a thing acts or is chosen. Red is for the title of an action that cannot be undone.
- The primary button shows the sign of Return, which presses it: `defaultView` of a window gets Return when no other view uses it.

### 3. Day and night

- There are two sets of 25 colors. Each is one of the screen's 27 levels a channel, and is in the table of [os/tui.md](../../os/tui.md#colors). `scripts/look.py` compares it with the module `Canvas`, and checks the contrast of what is read together, by day and by night.
- `setNight(_:)` of `TOCanvas` changes the set, and the next drawing finds every record changed.
- The menu of the system's tile in the Dock chooses. The Workspace keeps the choice as a line, `look night` or `look day`, in `.workspace` in the user's folder: `HOME`, or `/home` when `HOME` is the root, as `init` sets it. It makes the folder if there is none. Without the file it is day.
- The terminal keeps its colors.

### 4. Controls

- Lists and tables have lines of 22 pixels in a well with round corners. Tabs are a sunken track with the one that shows raised out of it. A box is a group: a title, and a line under it.
- A button acts when the mouse lets it go, and not when it goes down: moving away before that gives it up.
- The tiles of the Dock touch, and have no names. The first is the system's.
- There is no dashed button any more.

## Alternatives considered

### Keep the tokens of Ant Design, with a set for the night

Less to change. It would still look like a page of the web in a window.

### Follow the clock

The colors could change at sunset. The machine does not know where it is, and a screen that changes by itself surprises.

### More than two looks

A color for each user, as today's systems have. Two sets can be checked, pair by pair.

## Consequences

**Easier:**

- What can be pressed is seen before it is read.
- Contrast is checked by a script, and not by eye.

**Harder:**

- A view that draws must know what it is on, and says so with `drawWell`.
- A frame of a dragged window takes at most 860 000 instructions, where it took 840 000; the limit of [ADR-0062](0062-the-workspace.md) is 1 000 000.
