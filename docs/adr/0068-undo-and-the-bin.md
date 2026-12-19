# ADR-0068: Let changes of files be undone, and keep what is deleted in a Bin

- **Status:** Accepted
- **Date:** 2026-12-19
- **Affects:** [os/tui.md](../../os/tui.md), new library modules `Undo` and `Bin`, `Transfer`, `Browser`, `files`, `workspace`

## Context

`files` asks in an alert before it deletes, and before a file takes the place of another. People learn to answer without reading, and then nothing brings the file back. A move to the wrong folder, which the mouse makes easy, asks nothing at all. The design of the desktop says: forgive, and ask only where a thing cannot come back.

## Decision

### 1. Changes

- A `TOChange` has a title, which says what happened, and knows how to do it, `again()`, and how to take it back, `back()`. A `TOUndo` performs changes and keeps them. Alt Z undoes the last one, and Alt Shift Z does it again.
- A change that cannot be undone any more throws, says why, leaves everything as it is, and is forgotten. The one before it is next.
- The changes of files are one history for all the windows of a program, since they change one tree.

### 2. The Bin

- It is the folder `.bin` of the user's. In it, `files` has what was deleted, and `from` a file of the same name for each, with the path it came from. A name that is taken gets another, as a copy does.
- Deleting in `files`, in the terminal and on the screen, moves to the Bin and does not ask. A folder that is not empty can go there. `rm` deletes for good, as before.
- Put Back, Alt P, gives a thing its place again. Deleting in the Bin, and Empty Bin, are for good, and ask.
- The folder of the user, what holds it, and the Bin stay where they are.

### 3. Everything is a rename

- What `files` does is a list of renames, with the Bin as the place for what must step aside: the file that another replaces, and a copy that is undone. Undoing never copies, so it cannot fail for lack of room, and nothing is lost if the machine stops in the middle.
- Nothing is ever written over: a rename first looks that its target is free.
- A new folder is undone only while it is empty.

### 4. A full disk

The Bin needs a block to remember a path. If there is none, `files` says so and asks whether to delete for good. Where a copy finds no room, the message says how much the Bin takes.

## Alternatives considered

### Delete for good, and ask

As before. It is the alert that this takes away.

### Empty the Bin by itself when the disk fills

Then what can be undone depends on what else was written. The user decides.

### Keep only where a thing came from, in one file for the whole Bin

It would need no block for each. Two programs that delete at once could lose each other's lines.

## Consequences

**Easier:**

- Any change of files can be tried, as it can be undone.
- Edit can use the same `TOUndo` for text.

**Harder:**

- Deleting frees no room until the Bin is emptied, on a disk of 2187 blocks.
- The history ends with the program. The Bin does not.
- Another program that changes the same files can make a change impossible to undo. It then says so.
