# Full-screen programs: the `TUI` library

**Status:** Draft. Informative: the library module `TUI` of Triune Objective-C, over which the full-screen programs of milestone M11 are written: `more`, `edit`, `calc` and `snake`. Decided in [ADR-0048](../docs/adr/0048-tui-library.md). The module is [user/lib/to/TUI.to](user/lib/to/TUI.to).

A full-screen program puts the terminal in raw mode ([ADR-0047](../docs/adr/0047-termios.md)), draws on the whole window, whose size the console knows ([ADR-0046](../docs/adr/0046-console-size-and-real-time.md)), and reads keys one at a time. `TUI` does these three things, and adds a user-interface kit in the style of NeXTSTEP.

## The classes

| Class | What it is |
|-------|------------|
| `TOScreen` | the terminal's window as a grid of cells, each an octet and a style |
| `TOKeyboard` | the keys typed, the cursor keys decoded |
| `TOResponder` | something that handles keys, or passes them on |
| `TOView` | a rectangle of the screen that draws itself and holds other views |
| `TOLabel` | a view that shows a line of text |
| `TOWindow` | a view on the screen, with or without a frame, that knows which view gets the keys first |
| `TOApplication` | the program: a screen, a keyboard, windows, and the loop of events |

### `TOScreen`

- `TOScreen()` takes the terminal on standard input:
  - it sets raw mode, where Ctrl-C is a key and sends no signal;
  - it switches to the terminal's alternate screen (`ESC [ ? 1049 h`);
  - it hides the cursor.
- `end()` gives all of it back.
- The screen keeps two grids:
  - what the program wants;
  - what the terminal shows.
  Drawing changes only the first. `refresh()` sends the cells that differ, with ANSI sequences: `CUP` to move, `SGR` to set the style. It then copies them to the second grid. A program redraws everything on each key and pays only for what changed.
- **Drawing:**
  - `clear()` blanks the cells;
  - `put(_:row:column:style:)` writes text, cut at the right edge;
  - `put(octets:count:row:column:style:)` writes octets from C, showing a control octet such as a tab as a blank;
  - `fill(row:column:height:width:octet:style:)` fills a rectangle;
  - `box(row:column:height:width:style:)` draws a frame with `+`, `-` and `|`.
- **The cursor:** `showCursor(row:column:)` places it after the next refresh, and `hideCursor()` hides it.
- **The size:** `rows` and `columns` give it, and `resize()` takes the terminal's size again and redraws everything at the next refresh.
- **Styles** are an `int`:
  - `styleBold`, `styleUnderline` and `styleReverse`, added together;
  - plus `colors(fg, bg)`, whose colors are `colorBlack` … `colorWhite`, or 0 for the terminal's own.

### `TOKeyboard`

`next(timeout:)` gives the next key, waiting at most that many tenths of a second, or for ever with 0. It gives `keyNone` if no key came.

- An octet is its own key: `'a'`, 13 for Enter, 127 for Backspace, 3 for Ctrl-C.
- The cursor keys and the keys of the editing pad come as escape sequences, and give `keyUp`, `keyDown`, `keyLeft`, `keyRight`, `keyHome`, `keyEnd`, `keyPageUp`, `keyPageDown`, `keyInsert`, `keyDelete` and `keyBackTab` (Shift-Tab). A sequence the library does not know gives `keyUnknown`.
- Escape alone is 27. The library tells it from the start of a sequence by waiting a tenth of a second for what follows, through `VTIME`.

### Views, windows and responders

These follow NeXTSTEP's Application Kit ([ADR-0054](../docs/adr/0054-tui-kit.md)).

- **`TOResponder`** handles keys:
  - `handle(key:)` returns whether it used the key;
  - `acceptsFirstResponder()` says whether it may get the keys first;
  - `nextResponder()` names the responder that gets the keys it does not use.
- **`TOView`** is a responder with a frame and subviews:
  - `row`, `column`, `height` and `width`, from its superview's top left corner;
  - `addSubview(_:)`, `removeFromSuperview()`, `subviews`, `superview()` and `hidden`;
  - `draw(on:)`, which a subclass overrides, draws the view from its own corner. The screen cuts what falls outside the view.
  - `display(on:)` draws the view, then its subviews over it. The screen keeps the origin and the rectangle with `push(row:column:height:width:)` and `pop()`.
  - Its next responder is its superview.
- **Springs and struts:**
  - `autoresizingMask` is a sum of `resizeMinColumn`, `resizeWidth`, `resizeMaxColumn`, `resizeMinRow`, `resizeHeight` and `resizeMaxRow`. They name the parts of each axis that follow the superview's size: the margin before, the length and the margin after.
  - A change of size is split in equal shares among those parts.
  - `setFrame(row:column:height:width:)` moves and sizes a view, resizes its subviews by their masks, and calls its `layout()`.
  - For example, a status bar at the bottom has `resizeWidth + resizeMinRow`, and a list above it has `resizeWidth + resizeHeight`.
- **`TOWindow`** is a view on the screen:
  - it has a `contentView`, and a frame with a `title` when made with `TOWindow(title:row:column:height:width:)`;
  - its `firstResponder` gets the keys first, and `makeFirstResponder(_:)` sets it;
  - Tab and Shift-Tab move it through the views that accept it, in the order of the tree;
  - its next responder is the application.
- **`TOApplication`** owns the screen, the keyboard and a stack of windows:
  - `mainWindow` has no frame and covers the screen, and `add(_:)` puts a view in it;
  - `show(_:)` puts a window on top, as the `keyWindow()`, and `close(_:)` takes it away;
  - `send(key:)` gives a key to the key window's first responder, or to the window if it has none. The key goes up the chain until a responder uses it, and the application's own `handle(key:)` comes last: there `q` and Ctrl-C quit by default.

`run()` loops until `stop()`:
1. If the window changed size (`SIGWINCH`), the screen resizes, each window follows by its mask, and `layout()` places the views again.
2. `draw()` clears the screen, draws each window from the bottom, and refreshes.
3. It waits for a key, or for `interval` tenths of a second when that is not 0. Without a key, it calls `tick()`.
4. The key goes to `send(key:)`.

`SIGTERM`, `SIGHUP` and `SIGQUIT` end the program after leaving the alternate screen. A program subclasses `TOApplication` and overrides `layout()`, `handle(key:)`, `tick()` or `draw()`.

## An example

```
module Greeting;

import System;
import TUI;

class Hello : TOApplication {
    func draw() {
        self.screen.clear();
        self.screen.box(row: 0, column: 0, height: self.screen.rows,
                        width: self.screen.columns, style: 0);
        self.screen.put("Hello, ternary world. Press q.", row: 2, column: 2,
                        style: styleBold);
        self.screen.refresh();
    }
}

func main() -> int {
    Hello().run();
    return 0;
}
```

## Testing

The boot tests play a program's output into a small VT100, [tests/screen/mod.rs](tests/screen/mod.rs). They compare the screens it shows, not the escape sequences, so a change in how the library draws does not break them. The tests type the keys after the command, and leave TVM's real-time mode off, so each run repeats exactly.
