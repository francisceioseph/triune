# ADR-0066: Describe a window by what it shows, and let the library change the views

- **Status:** Proposed
- **Date:** 2026-12-18
- **Affects:** [os/tui.md](../../os/tui.md), the new library module `Views`, `TUI`, `Controls`, `Canvas`

## Context

A window of the kit is built by hand: the program makes each view, computes its row and column in the context's unit, and changes the right ones whenever something happens. `TOCalculator` has 50 lines that place labels, and each result is shown and hidden in two places. The same window must also fit a terminal and a screen of pixels.

SwiftUI and others turn this around: the program says what the window shows for the present state, and the library finds what to change. The user asked for that, in TObjC as it is today.

## Decision

### 1. A scene and its body

- A `TOScene` is a window. `body()` returns what it shows, as a tree of **nodes**, and changes nothing. The state is in ordinary properties of the scene. After changing it, the program calls `changed()`.
- The body is asked for once before the next drawing, however often `changed()` was called.
- The names and the syntax are those of the language today: arrays for what a stack holds, and closures with `[weak self]`.

```
func body() -> TONode {
    return TOVStack([
        TOText("\(count)").display(),
        TOHStack([
            TOPush("Less", action: { [weak self] () in self?.step(-1); }),
            TOSpacer(),
            TOPush("More", action: { [weak self] () in self?.step(1); }).primary()
        ]).spacing(3)
    ]).spacing(4);
}
```

### 2. Nodes are made anew, views are kept

- A node is a description, and is thrown away with the next body. Its view stays: the focus, what was typed, the selection and the scrolling are in the view.
- Each child of a new node takes the view of the **first child that is left** of the old one, of the same class and the same name. So what comes or goes leaves the others alone, if they are of other classes. `key(_:)` names a node, for those that are alike and change places.
- A scene may return **the same node** as before. What is in it did not change, so it is not looked at, and a scene can keep what is costly to make and never changes.
- A view whose node is gone leaves the window. If it had the keys, the next one gets them.

### 3. Layout

- Each node says the size it wants. A stack gives it, and shares the room that is left among those that grow: a `TOSpacer`, a list, a field.
- Space is in **steps**, as in the design: 4 pixels each, or half a column of a terminal. So one body serves both.
- A scene with a title is as large as what it holds, and grows with it. One without, as in a terminal, fills the size it is given.

### 4. The nodes

`TOText`, `TOPush`, `TOField`, `TOToggle`, `TOChoice`, `TORows` and `TOTrits` show something. `TOVStack`, `TOHStack`, `TOGrid`, `TOForm` with its `TOLabeled`, `TOSpacer` and `TOWell` place others. `TOTrits` needs a new control, `TOTritField`, which shows a number as trits that a click changes.

The kit stays as it is under them. A program may use either, and a program may add a node of its own with `make()`, `update()` and `measure()`.

## Alternatives considered

### A language with result builders and state

`TOVStack { … }` and a property that tells its scene that it changed would read better. Each is a change of the language. Two programs written without them come first, to see what is missed.

### Views that compare themselves

Each view could be asked whether it changed, without nodes. Then the program must keep the tree of views, which is what it wants to be rid of.

### Match children by their place only

It is simpler. One line that appears at the top then makes every view under it anew, and the focus is lost.

## Consequences

**Easier:**

- A window is written once, for the terminal and the screen, without a row or a column.
- What shows cannot disagree with the state.

**Harder:**

- A change makes the nodes again. The measures, in instructions and with the drawing, against a limit of 1 000 000 set for this milestone:

  | What | Instructions |
  |------|-------------:|
  | a key in a window built by hand | about 180 000 |
  | a key in a window of 25 nodes | 340 000 to 640 000 |
  | a digit in the Calculator, which keeps its keypad | 500 000 to 580 000 |
  | Return in the Calculator | 700 000 |
  | a click on a trit in the Trit Inspector | 840 000 to 940 000 |

- Programs are larger, as `Views` goes into each. In trytes of text and data, since milestone M17 and with everything of M18: `calc` went from 69 066 to 108 449, and `workspace` from 216 221 to 286 978. `trits` has 98 686.
- A list of nodes of one class is not a list of nodes to the compiler, as type arguments are invariant. The stacks take an array without a type argument, so a wrong element shows only when the program runs.
- A closure of a node must hold the scene weakly, and nothing says so if it does not.
