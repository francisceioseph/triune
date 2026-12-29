# ADR-0111: Keep a window of Interface Builder as a text that is a program, with actions for the shell

- **Status:** Accepted
- **Date:** 2026-12-27
- **Affects:** the kit ([os/tui.md](../../os/tui.md)), `/bin/window`, `/apps/Interface Builder.app`, `workspace`

## Context

Milestone [M28](../architecture/roadmap.md#m28-the-kit-grows-up) ends with a student who draws a window in Interface Builder, writes its actions, and starts the bundle from the Dock. In NeXTSTEP, Interface Builder kept the objects of a window in a file, and the student wrote and compiled classes in Objective-C for its actions.

Triune OS has no compiler of its own yet: `tobjc`, `tricc`, `tas` and `tld` run on the host, and [M31](../architecture/roadmap.md#m31-seeing-inside) brings only some of them. So what a student writes on the machine must run without one. What the machine does have is a shell, `sh`, and scripts that any program can start ([ADR-0071](0071-shell-scripts.md)).

The project owner delegated this phase, and reviewed the decision on 2026-12-28.

## Decision

**A window is a text.** Each line is a part: what it is, its title, and what else it says of itself. Two blanks more at the start put a part into the one above.

```
window "Fahrenheit"
  row
    field "Celsius" name=celsius value=20
    button "Convert" style=primary
      : result="$((celsius * 9 / 5 + 32)) °F"
  text name=result style=large
```

- The parts are `window`, `row`, `column` and `box`, which hold others, and `text`, `button`, `field`, `check`, `choice`, `menu`, `list`, `trits` and `space`. They are the nodes of [ADR-0066](0066-views-from-descriptions.md), and are placed as those are: no part has a position.
- A line that starts with `#` is a comment. A part or a word that is not known is an error with the number of its line.

**An action is commands of the shell,** in the lines that start with a colon. They run when the user acts on the part, or, for the window, when it opens.

- Each part with a `name` is a variable. It has what the control has now, and the window shows what the commands leave in it. A `check` is `yes` or `no`. The items of a `choice`, a `menu` or a `list` are in `NAME_items`, one in each line.
- Commands that fail change nothing, and what they wrote to standard error is shown. One action runs at a time, and what the user does meanwhile stays: a variable that the commands did not change is not touched. The window stays alive meanwhile, and closing it ends the action.
- Names are small letters, digits and `_`, so that none is a variable that the shell uses itself, such as `PATH`.

**The file is the program.** It starts with a line for the shell, `exec window "$0" "$@"`, so that starting it runs `/bin/window` with its path. A bundle ([ADR-0106](0106-programs-as-bundles-and-preferences.md)) with that file is a program like any other, and the kernel needs no change.

**`Apps` in the folder of the user is for the programs of that user.** `workspace` and the services look there after `/apps`, and Interface Builder saves there.

**Interface Builder draws with the parts themselves.** The window in its middle is made by the code that runs it. The mouse drags parts, and all of it has keys. *Try It* runs the window at once. *Write TObjC* writes the scene of ADR-0066 for the same window, as a module that `tobjc` compiles on the host, with the commands as comments: this is the way from a script to a program.

**This does not change the rule for programs.** [ADR-0101](0101-tobjc-unless-critical.md) is about the programs of the system, which are in TObjC. A window with actions for the shell is a script of its user, as those of [ADR-0071](0071-shell-scripts.md) are. The project owner confirmed this in the review.

## Alternatives considered

### Write only TObjC

The roadmap says that Interface Builder writes descriptions of ADR-0066, and it does. As the only way, the student would have to leave the machine to run a button.

### Actions in a language of their own

An interpreter for expressions would be smaller to start than a shell. It would be one more language to teach, and could not use the programs of `/bin`. The shell is there, and its arithmetic, its files and its pipes are what the student learns elsewhere in the system.

### `#!/bin/window` in the first line

It needs the kernel to read that line, which [ADR-0071](0071-shell-scripts.md) decided against. The line for `sh` costs one more `execve`.

### Free positions, as in NeXTSTEP

The mouse could then put a part anywhere. The kit works in cells and in pixels, and a window grows with its contents and its letters. Rows and columns do that without rules for each part.

## Consequences

- Positive: a program with a window takes a few lines, which an editor, `grep` and `diff` read as well.
- Positive: a window can be made without the mouse, or without Interface Builder.
- Negative: an action starts a shell. That takes some tenths of a second at the speed of the machine in real time, so such a window is not for a game.
- Negative: the text and the scene in TObjC are two ways to say the same window. A window changed in TObjC does not come back.
- Negative: a program of the user with the name of one in `/apps` is hidden by that one in the menu *Open*. Files starts it by its place.
