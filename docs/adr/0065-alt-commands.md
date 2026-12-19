# ADR-0065: Give commands the key Alt, and letters alone to typing and finding

- **Status:** Accepted
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), the library modules `TUI`, `Menu`, `Browser`, `Calculator`, `Gallery` and `Viewer`, `files`, `calc`, `gallery`, `workspace`

## Context

Since [ADR-0054](0054-tui-kit.md) the commands of a window are letters: `q` closes it, and in `files` `r` renames and `x` cuts. [ADR-0062](0062-the-workspace.md) kept them, and the menu shows them. So a letter cannot look for a name in a list, which people expect of one, and the same letter is text in one view and a command in the next.

A terminal sends Alt with a key as Escape and then the key, and `tdisplay` does the same. `TOKeyboard` read the Escape and dropped the key.

## Decision

### 1. Alt and a key is a command

- `TOKeyboard` gives `keyAlt` plus the key, such as `keyAlt + 'c'`, in the terminal and on the screen. Escape alone is still Escape, after a tenth of a second.
- A `TOMenuItem` has a `shortcut`, a key and not a text, and makes its name from it. A window that gets a key with Alt, or Delete, that no view used looks for it in its `menuItems()`. So the menu and the keyboard cannot disagree.
- Some commands are the same everywhere:

| Key | Does |
|-----|------|
| Alt X, Alt C, Alt V | cut, copy, paste |
| Alt N | makes something new |
| Alt F | finds, or filters |
| Alt W | closes the window |
| Alt Q | ends the program: in the Workspace, closes its windows |

- `files` has also Alt E and Alt R, to edit and rename; Delete, or Alt D; Alt 1 and Alt 2 for columns and the table; and Alt 3 to Alt 5 to sort by a column.

### 2. Letters find

- In a list, a table or a column, letters select the first line that starts with them. Those typed within a second of each other go together. Capitals count as small letters.

### 3. What stays

- Ctrl-C ends a program in the terminal.
- `more` and `snake` keep their letters: nothing is typed or looked for there. An alert keeps the first letter of each button.
- `edit` keeps its keys with Ctrl until it moves to the screen.

## Alternatives considered

### Ctrl for commands

As in many systems. In a terminal Ctrl-C stops a program, and Ctrl-M is Return.

### Alt only on the screen

The same window would have two sets of keys.

### Letters too, as before

Nothing to learn again. A list could not find the names that start with one of them.

## Consequences

**Easier:**

- A name is found by typing it, and a command does the same in every window.

**Harder:**

- The letters of `files`, `calc` and `gallery` no longer work alone: whoever learned them must learn Alt.
- Alt with `[` is the start of a sequence, and cannot be a command. The host may keep some keys with Alt for itself, such as Alt Tab.
