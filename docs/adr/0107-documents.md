# ADR-0107: Give the kit documents, which lose nothing

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kit ([os/tui.md](../../os/tui.md)), Edit, Paint, `edit`

## Context

Edit and Paint each opened, saved and closed files in their own way. Edit keeps what was not saved as a draft ([ADR-0070](0070-one-editor-that-keeps-changes.md)), and Paint asked. A program that a student writes would need a third way.

Both also lost things when they saved:

- The new file took the place of the old one with a mode of its own, so a script could no longer run.
- A symbolic link was replaced by a file, and what it led to stayed as it was.
- Edit wrote a file with several names where it was, after cutting it to nothing. A full disk then left neither the old text nor the new one. Paint replaced one of the names, and the others kept the old picture.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A document is a window, `TODocument`.** A subclass says how its contents are read, written and shown, and puts its changes into `undo`. The kit does the rest: New, Open, Save, Save As, Revert, Undo and Redo with their keys and menus, the title, drafts, and the questions.

**The rules are those of Edit, for all.** Closing a window, Quit and Log Out ask nothing: changes that are not in the file are kept as a draft, which is there when the file opens again. If another program changed the file meanwhile, the user chooses which to keep. Saving over what another program wrote asks first. The drafts of Paint are in `~/.paint`, as pictures.

**A draft is written while the window is open,** five seconds after a change, or later if the last one took long to write: writing takes at most a twentieth of the time. So a program that is ended by force loses seconds. The draft names the process that has it open, by its number and the time when it began. Another process leaves such a draft alone, and takes it once that process is gone. The project owner chose this in the review.

**Saving never leaves less than there was.** The new contents go to a file beside the old one, which takes its name when it is complete, with the mode of the old one, and its owner if `root` saves. Links are followed first. A file that has more names, another owner, or a folder that is only to read cannot be replaced like that. It is written where it is, and a draft with all the contents is kept until that is done.

**Undo knows where the file is.** `TOUndo` has a mark at the last change that was saved, so undoing back to it says that nothing is to be saved. A mark that undoing can no longer reach is forgotten.

**A program of documents is a `TODocumentProgram`,** which makes a window for a path. It shows a file that is open already in the window that has it, and New and Open use a window of their own. Paint used to put the next picture in the same window.

## Alternatives considered

### A document apart from its window

NeXTSTEP and its descendants have a document with several windows. No program here shows one file in two windows, and one object less is easier to explain. A `TODocument` can still hold a model of its own class, as Edit does.

### Save by itself, all the time

Then the file always has the last change, and there is nothing to ask. But other programs would see half of an idea, as a compiler does in the middle of a word. Drafts keep the same promise without that.

## Consequences

- Positive: a program with files is its contents and few lines more. Edit and Paint got shorter.
- Positive: *Quit* in Paint no longer loses what was not saved.
- Negative: a program does not answer while it writes a draft. A short text takes 0.3 s of the machine's own time, and a picture of 512 by 352 pixels 22 s, which is some tenths of a second when TVM runs as fast as it can.
- Negative: *Force Quit* loses the changes of the last seconds, or, in a large picture, of the time between two drafts.
- Negative: a file that is written where it is can be seen half written by another program.
- Neutral: how a file was is told by its time, size and inode, so a program that writes the same size in the same second, in place, is not noticed.
