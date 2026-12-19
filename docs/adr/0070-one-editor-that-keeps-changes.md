# ADR-0070: Use one editor in the terminal and on the screen, and keep changes that were not saved

- **Status:** Accepted
- **Date:** 2026-12-19
- **Affects:** [os/tui.md](../../os/tui.md), the new library modules `Text`, `Editor` and `Drafts`, and `TUI`, `Canvas` and `Undo`; `edit`, `workspace`, and the keys that the window of `tdisplay` sends. The module `Viewer` goes

## Context

`edit` is a program of the terminal, from [ADR-0048](0048-tui-library.md): its lines go on past the side of the screen, it has no selection and no undo, and quitting with changes asks what to do with them. The Workspace can only show a text, with `Viewer`. [ADR-0068](0068-undo-and-the-bin.md) has a history of changes, made for files.

## Decision

### 1. One editor

`TOEditor` is a window described by what it shows, as [ADR-0066](0066-views-from-descriptions.md) says. `edit` fills the terminal with it. The Workspace shows it in a window, for a file that Files opens and from a tile of its own in the Dock. A file that is open already comes to the front. A file that may not be written opens the same way, only to read, and one that is not text says so.

### 2. The text

- Lines wrap after a blank, at the width of the view, in cells or in the pixels of the letters. Where the rows of a line start is kept until the line or the width changes, so that a key measures one line.
- A selection goes from an anchor to the cursor. The mouse selects when it is dragged, a double click selects a word, and Shift with a key that moves selects as that key moves.
- A terminal sends Shift with such a key as `CSI 1;2C`, or `CSI 5;2~`. The window of `tdisplay` sends the same. `TOKeyboard` gives `keyShift` plus the key, and the application tries the key without Shift if no view takes it.
- Every change replaces a part of the text with another text, and goes to the history of `Undo`. What is typed in a row is one change, up to the end of a word or 40 octets.

### 3. Closing keeps the changes

- Closing the window, quitting and Log Out ask nothing. If there are changes that are not in the file, the text goes to the folder `.edit` of the user's, with the path of the file and how the file was: its size and its date.
- When the file opens again, the changes are there, and a dot in the title says that they are not in the file. Saving, or going back to the file, forgets what was kept. Going back is one more change, and can be undone until the window closes.
- If the file changed meanwhile, a bar under the title asks which to use. Nothing is lost before the answer.
- If the changes cannot be kept, as on a full disk, the editor asks before it loses them. An application asks each window before it ends, with `mayEnd()`.
- A text without a file is kept too, and the next new window has it.

### 4. Saving

The text goes to a new file, which then takes the name of the old one, so that a full disk leaves the old one whole. A file with more than one name, and a device, are written in place, as the other names would keep the old text. Saving asks first if another program changed the file while it was open.

## Alternatives considered

### Save each change into the file

As many programs do today. It needs versions of files to be safe, which Triune OS does not have, and a program or a script would see a text half written.

### Ask when closing

It is what `edit` did. It stops the user at the moment of leaving, and a wrong answer loses the work.

### Hard line breaks at 80 columns

Simpler, and it would put in the file breaks that nobody typed.

## Consequences

**Easier:**

- The same keys, the same file and the same kept changes in the terminal and on the screen.
- A program that needs a text of many lines has `TOTextView`.

**Harder:**

- A name is not enough to know whether a file changed. Two changes in the same second that leave the same size are taken for none.
- `edit` in a terminal no longer asks about changes. They stay in `~/.edit` until the file opens again.
- The programs grow. The sizes of text and data, in trytes, before milestone M19 and after it:

  | Program | Before | After |
  |---------|-------:|------:|
  | `edit` | 82 510 | 154 355 |
  | `files` | 142 178 | 215 896 |
  | `workspace` | 286 978 | 386 582 |

- The measures, in instructions:

  | What | Measured | Limit |
  |------|---------:|------:|
  | A key in `edit` in the terminal | 287 684 | 294 843 |
  | A key on the screen, in a window full of text | 410 000 | 1 000 000 |
  | Selecting all of it | 820 000 | 1 000 000 |
  | A step of a window dragged | 900 000 | 1 000 000 |
