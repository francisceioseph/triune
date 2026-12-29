# ADR-0108: Let commands and programs serve the text that is selected in any other

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kit ([os/tui.md](../../os/tui.md)), Edit, Terminal, Trit Inspector, `/etc/preferences`

## Context

In NeXTSTEP, a program could offer what it does as a *service*, and the menu of every other program had it: select a word, and look it up. In Unix, a program that reads its input and writes its output works with every other. The two are the same idea, and milestone [M28](../architecture/roadmap.md#m28-the-kit-grows-up) asks for the first.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**Each program has a menu *Services*** when the window in front has a text that can be selected. The kit makes it, so a window only says what is selected, and puts another text there if it can. There are two kinds:

| Line | Where | What it does |
|------|-------|--------------|
| `filter TITLE: COMMAND` | the subject `Services` of the preferences, or the `Info` of a bundle ([ADR-0106](0106-programs-as-bundles-and-preferences.md)) | runs a command of the shell with the text as its input, and puts its output in place of the text |
| `takes TITLE` | the `Info` of a bundle | gives the text to the program, which starts if it does not run |

**A filter changes the text only if it ends well.** One that fails, takes more than 10 seconds or writes more than 1 000 000 octets leaves the text as it was, and the window says why. What it did is one change to undo. The input and the output are files, so that a command that writes before it has read all cannot block. It runs in the folder of its bundle, or else in that of the user.

**A text goes to a program as a file** beside the socket of the window server, whose folder only the user can read. The program gets the path as if it were to open it, and the kit knows it by its name, reads it and removes it. So the messages of [ADR-0099](0099-window-server.md) do not change.

The system has six filters: sort and join lines, upper and lower case, calculate, and run in the shell. Edit takes a text as a new one, and the Trit Inspector shows the trits of a number.

## Alternatives considered

### Messages for services in the window server

Then a program could answer another one directly. The server would hold texts for programs that do not run yet, and nothing here needs the answer: a filter gives one already.

### Pipes to the filter

The program would have to write and read in turns, as both pipes hold little. A file does it in three lines.

## Consequences

- Positive: a line of text adds a service, and it may be a script of the user.
- Negative: the window does not answer while a filter runs. It is 10 seconds at most.
- Negative: a filter that writes into the folder of its bundle, or uses `/tmp` with names of its own, is not cleaned up.
- Neutral: only texts have services. Files have *Open*, by the ending of their names.
- Neutral: Terminal gives its selection, but a filter cannot change what a program has written.
