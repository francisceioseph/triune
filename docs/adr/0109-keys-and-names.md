# ADR-0109: Reach every control by keyboard, and say in text what the screen shows

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kit and the window server ([os/tui.md](../../os/tui.md)), the programs of the desktop, `/bin/describe`

## Context

Much of the desktop needed the mouse: the menu, the Dock, bringing another window to the front, moving one, the shelf of Files, and drawing in Paint. And what the screen shows was only pixels, so that nothing could read it to a person who does not see it, or tell a script about it.

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**Four things that the mouse did have keys**, which work whatever view has the keys:

| Key | What it does |
|-----|--------------|
| Alt U | opens the menu of the program in front, with the keys in it |
| Alt L | opens all that is in the Dock as a menu, whatever program is in front |
| Alt J | brings the window that is furthest behind to the front, so that all have their turn |
| *Move by Keys*, in the menu *Windows* | the arrows move the window, and with Shift its corner; any other key ends that |

In a menu, Right opens the menu of an item, and Left goes back. An item may have both an action and a menu: a program of the Dock starts with Enter, and Right shows what the other button of the mouse does.

**Every view that the mouse can use can have the keys.** The shelf, the colors and the picture of Paint are new to it. In the picture the arrows move a cross by one pixel, or with Shift by ten, and the space bar holds the pen down or lifts it. In a table, the arrows with Shift choose the column that sorts the rows, and the direction.

**Every view says what it is.** It has a `part()`, such as "button", a name, and a value, and `spoken()` puts them in one line. The name is the title of the control, or else the text beside it, as in a form, or else what the program gave with `label` or `called(_:)`. A test goes through the programs and fails if a control has none.

**`describe` prints that.** It gives the windows of the program in front, or of one that it names, as lines. With `-f` it goes on, and prints what gets the keys, or changes in it, as that happens. It is a program like any other: it connects to the window server and asks to listen, and the server passes on what the program in front says. Programs say nothing while nobody listens.

**The user decides who reads.** The window server shows a question before a program may listen: its name and number, as the kernel knows them, and *Don't Allow* and *Allow*. The first is what Enter gives, as whoever is typing did not expect a question. The answer holds until the program ends. The project owner chose this in the review. A person who cannot see the question, or a machine for tests, needs none: `readers any` in `/etc/preferences/Desktop` lets every program of the user listen. That file belongs to `root`, and a line in the preferences of the user does not count, since the program that asks could write it.

## Alternatives considered

### Moving the pointer with the keys

One mode would reach everything. It would also need a person to see where the pointer is, and many keys for each thing.

### A reader that speaks

The machine has no sound. A program that turns text into speech, or into Braille, can read the output of `describe -f`.

## Consequences

- Positive: a test can check a window by its text instead of by its pixels.
- Positive: a script can read what a program shows.
- Negative: Alt U, Alt L and Alt J do not reach the program in a Terminal.
- Negative: the question is a courtesy among programs and no wall. All programs of a user have the same rights, so one that means harm can still read the files of the others, or open `/dev/screen`. A field for a password never says its value.
- Negative: a script that runs `describe` several times asks each time.
- Neutral: the version of the messages of [ADR-0099](0099-window-server.md) goes to 3.
- Neutral: files are moved by keys with Cut and Paste, and not by a drag.
