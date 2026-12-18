# ADR-0054: Grow `TUI` into a kit in the style of NeXTSTEP: nested views, windows, a chain of responders, controls with closures, and the mouse

- **Status:** Accepted
- **Date:** 2026-12-17
- **Affects:** [os/tui.md](../../os/tui.md), the library module `TUI`, the Foundation's `TOArray`, `more`, `edit`, `calc`, `snake`, the new program `files`, the boot tests

## Context

[ADR-0048](0048-tui-library.md) gave Triune OS a small library for full-screen programs: a screen that sends only what changed, a keyboard, flat views, and an application that runs the loop. It left out three parts of NeXTSTEP's Application Kit:
- a chain of responders;
- target and action;
- windows that overlap.

Its reason was that target and action needs closures or selectors as values, and windows need drawing that overlaps. TObjC has closures since M12 ([ADR-0052](0052-tobjc-closures.md)).

The four programs of M11 show what is missing:
- `edit`, `calc` and `snake` draw everything by hand in `draw()`;
- `edit`'s question "save changes?" is a mode of its keys;
- `calc`'s line of input is its own small editor.

A kit would let each of them be built from views, and show the language at work.

## Decision

1. **Views form a tree.**
   - `TOView` gains `subviews`, `superview()`, `addSubview(_:)`, `removeFromSuperview()` and `hidden`.
   - A view's `row` and `column` count from its superview's top left corner.
   - `draw(on:)` draws from the view's own corner. `display(on:)` draws the view, then its subviews over it.
   - `TOScreen` keeps an origin and a rectangle of clipping, with `push(row:column:height:width:)` and `pop()`. `put`, `fill`, `box` and `showCursor` add the origin, and draw nothing outside the rectangle.
   - Views nest at most 32 deep.
2. **A chain of responders.**
   - `TOResponder` is the base of `TOView` and `TOApplication`. It has `handle(key:) -> bool`, `acceptsFirstResponder()` and `nextResponder()`.
   - A view's next responder is its superview. A window's is its application. The application has none.
   - A key goes to the key window's first responder, then up the chain until a responder handles it. A responder that does not handle a key returns `false`, and need not pass it on itself.
3. **Windows.**
   - `TOWindow` is a view with a `contentView`, with or without a frame and a title.
   - It knows its `firstResponder`, set with `makeFirstResponder(_:)`.
   - Tab and Shift-Tab, which the keyboard gives as `keyBackTab`, move the first responder through the views that accept it, in the order of the tree.
   - `TOApplication` shows windows in a stack: `show(_:)` puts one on top, as the key window, and `close(_:)` takes it away. Its `mainWindow` has no frame and covers the screen. `add(_:)` puts a view in it, as before.
4. **Springs and struts.**
   - `autoresizingMask` is a sum of `resizeMinColumn`, `resizeWidth`, `resizeMaxColumn`, `resizeMinRow`, `resizeHeight` and `resizeMaxRow`, whose values are NeXTSTEP's: 1, 2, 4, 8, 16, 32.
   - When a view's size changes through `setFrame(row:column:height:width:)`, each subview follows its mask: the change of each axis is split in equal shares among the parts that may change, and the last of them takes what the division leaves. Then the view's `layout()` runs.
   - On `SIGWINCH`, the application resizes each window by its mask, then calls its own `layout()`, as before.
5. **Controls act through closures.**
   - `TOControl` is a view with `enabled` and `action: ((TOControl) -> void)?`, which `sendAction()` calls.
   - `TOButton`, `TOCheckbox`, `TOTextField`, `TOList` and `TOScrollView` are the controls.
   - `TOAlert` is a window in the middle of the screen, with a message, buttons, and a field if the program adds one. The application's `runModal(_:)` runs the loop until a button is chosen, and returns its index. The first letter of a button, in lower case, chooses it, and Escape chooses the last.
   - `TOBox` draws a frame with a title around a `contentView`.
   - A closure that captures its owner is written with `[weak self]`, so that neither keeps the other alive.
6. **The mouse.**
   - `TOScreen` asks the terminal for clicks in the SGR form, `ESC [ ? 1000 h` and `ESC [ ? 1006 h`, and stops them in `end()`.
   - `TOKeyboard` decodes `ESC [ < b ; x ; y M` and `m` into `keyMouse`, with the row, column, button and whether it was pressed.
   - The application finds the deepest view under the click with `hitTest(row:column:)`. That view becomes the first responder, if it accepts it, and gets `mouseDown(row:column:)` in its own coordinates. A click outside a modal alert does nothing.
7. **Drawing and other programs.**
   - The application draws the screen again only after a key, a click, a tick, a resize, or a window shown or closed. Each drawing hides the cursor first, and the first responder shows it where it needs it.
   - `runProgram(_:)` gives the terminal to another program and waits for it, then takes the terminal again with the screen's `resume()`.
8. **The programs.**
   - `more`, `edit`, `calc` and `snake` are built from views, windows and controls. `edit` asks in an alert whether to save its changes before it quits.
   - A new program, `files`, lists a directory and opens its files in `more` or `edit`.
9. **`TOArray`** gains `insert(_:at:)`, `remove(at:)` and `index(of:)`, which compares objects by identity.

## Alternatives considered

### Target and selector, as in NeXTSTEP

`button.target = self; button.action = #selector(save)` is NeXTSTEP's own form. But TObjC would need a way to send a selector held in a variable with an argument, and the compiler could not check the method's type. A closure is checked, and it captures what it needs.

### Keys only, without the mouse

It would make the phase smaller. But a kit of buttons and lists that cannot be clicked is half a kit, and terminals send clicks as escape sequences that the keyboard already knows how to read.

### Layout by hand only

`layout()` already lets a program place its views. Masks do the common cases, such as a bar that stays at the bottom or a list that takes the rest, without code. `layout()` stays for the others.

### A chain where each responder passes the key on itself

NeXTSTEP's `keyDown:` calls `[super keyDown:]`, which passes the key on. Here the application walks the chain, and a responder only says whether it handled the key. A subclass cannot forget to pass a key on.

## Consequences

- Programs describe their screens as views, and the kit draws them.
- A program that draws by hand in `draw()` keeps working.
- `TOView`'s coordinates are now relative to the superview. A view of M11 drawn at its own `row` and `column` must draw from 0.
- `TOApplication` no longer has `views` and `focus`. No program used `focus`.
- `edit`'s `^Q ^Q`, which quit without saving, becomes an alert with Save, Don't save and Cancel.
- Each redraw walks the tree of views, which costs more than M11's flat list. A key in `edit` took 207 300 instructions before the kit and takes 273 332 after it, 32% more.
- The full-screen programs grow by about 20 000 trytes of text each: the windows, the chain of responders, the mouse and the alert. A program links only the classes it names, so `snake` has no list and no field. Measured with `os/tests/measure.rs`:

| Program | Text before M13 (trytes) | Text after (trytes) |
|---------|------------------------:|--------------------:|
| `calc` | 28 798 | 49 973 |
| `edit` | 37 783 | 62 266 |
| `more` | 34 632 | 52 147 |
| `snake` | 28 789 | 48 933 |
| `sh` | 77 370 | 78 787 |

- `sh` uses only `TOKeyboard`, and grows by 2%.
- Windows overlap only on the terminal's grid of cells. A framebuffer remains for later, as the roadmap says.
