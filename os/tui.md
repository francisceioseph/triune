# Full-screen programs: the `TUI` library

**Status:** Draft. Informative: the library module `TUI` of Triune Objective-C, over which the full-screen programs are written: `more`, `edit`, `calc` and `snake` of milestone M11, and `files` of M13. Since M15 it also draws on a screen of pixels. Decided in [ADR-0048](../docs/adr/0048-tui-library.md) and, for the kit of views, windows and controls, [ADR-0054](../docs/adr/0054-tui-kit.md). The module is [user/lib/to/TUI.to](user/lib/to/TUI.to).

A full-screen program puts the terminal in raw mode ([ADR-0047](../docs/adr/0047-termios.md)), draws on the whole window, whose size the console knows ([ADR-0046](../docs/adr/0046-console-size-and-real-time.md)), and reads keys one at a time. `TUI` does these three things, and adds a user-interface kit in the style of NeXTSTEP.

## The classes

| Class | What it is |
|-------|------------|
| `TOContext` | what views draw on: it measures text and draws the parts of the controls ([ADR-0058](../docs/adr/0058-kit-over-pixels.md)) |
| `TOScreen` | the context of the terminal: its window as a grid of cells, each a character and a style ([ADR-0096](../docs/adr/0096-text-is-utf-8.md)) |
| `TOKeyboard` | the keys typed, the cursor keys decoded |
| `TOResponder` | something that handles keys, or passes them on |
| `TOView` | a rectangle of the screen that draws itself and holds other views |
| `TOLabel` | a view that shows a line of text |
| `TOWindow` | a view on the screen, with or without a frame, that knows which view gets the keys first |
| `TOControl` and its subclasses | buttons, boxes to check, fields of text, lists, views that scroll, and alerts |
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
  - `put(octets:count:row:column:style:)` writes octets from C, showing a control octet such as a tab as a blank; a character of East Asia takes two cells, and a mark over another letter is left out;
  - `fill(row:column:height:width:octet:style:)` fills a rectangle;
  - `box(row:column:height:width:style:)` draws a frame with `+`, `-` and `|`.
- **The cursor:** `showCursor(row:column:)` places it after the next refresh, and `hideCursor()` hides it.
- **The size:** `rows` and `columns` give it, and `resize()` takes the terminal's size again and redraws everything at the next refresh.
- **Styles** are an `int`:
  - `styleBold`, `styleUnderline`, `styleReverse` and `styleLarge`, for the one value that a window is about, added together; a terminal shows large letters as bold;
  - plus `colors(fg, bg)`, whose colors are `colorBlack` … `colorWhite`, or 0 for the terminal's own.

### `TOKeyboard`

`next(timeout:)` gives the next key, waiting at most that many tenths of a second, or for ever with 0. It gives `keyNone` if no key came.

- A character is its own key, by its number in Unicode: `'a'`, 13 for Enter, 127 for Backspace, 3 for Ctrl-C, 231 for ç. `isTyped(_:)` says whether a key is text, and `characterString(_:)` gives its string. The other keys are numbers above those of Unicode.
- The cursor keys and the keys of the editing pad come as escape sequences, and give `keyUp`, `keyDown`, `keyLeft`, `keyRight`, `keyHome`, `keyEnd`, `keyPageUp`, `keyPageDown`, `keyInsert`, `keyDelete` and `keyBackTab` (Shift-Tab). A sequence the library does not know gives `keyUnknown`.
- Escape alone is 27. The library tells it from the start of a sequence by waiting a tenth of a second for what follows, through `VTIME`.
- Alt with a key is `keyAlt` plus the key, such as `keyAlt + 'c'` ([ADR-0065](../docs/adr/0065-alt-commands.md)). It is for commands: letters alone are typed, or find a line of a list.
- Shift with a key that moves is `keyShift` plus the key, such as `keyShift + keyLeft`, and selects ([ADR-0070](../docs/adr/0070-one-editor-that-keeps-changes.md)). If no view takes it, the application sends the key without Shift.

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
  - `send(key:)` gives a key to the key window's first responder, or to the window if it has none. The key goes up the chain until a responder uses it, and the application's own `handle(key:)` comes last: there Alt Q and Ctrl-C quit by default.

### Controls

A control calls its `action`, a closure that takes the control, when the user acts on it ([ADR-0054](../docs/adr/0054-tui-kit.md)). A closure that names the control's owner captures it weakly, so that neither keeps the other alive:

```
TOButton save = TOButton(title: "Save", row: 10, column: 0);
save.action = { [weak self] (sender: TOControl) in
    self?.save();
};
```

| Control | What it is | Keys and clicks |
|---------|------------|-----------------|
| `TOControl` | the base: `enabled`, `action`, `sendAction()` | accepts the first responder when enabled |
| `TOButton` | `[ title ]`, in reverse when focused. Its `kind` is `buttonDefault`, `buttonPrimary` or `buttonDanger`; the last two are bold. `sizeToFit()` after a change of kind or title | Enter, a blank or a click call the action; a click does when the mouse lets go, and moving away before gives it up |
| `TOCheckbox` | `[x] title`, with `checked` | Enter, a blank or a click change it, then call the action |
| `TOTextField` | a line of `text` to edit, which scrolls when it is wider than the field | the arrows, Home and End (or Ctrl-A and Ctrl-E), Backspace, Delete and Ctrl-U edit; Enter calls the action; a click places the cursor |
| `TOList` | lines to choose from: `setItems(_:)`, `selected`, `selectedItem()`, `top` | the arrows, Page Up and Down, Home and End move the selection, and letters go to the first line that starts with them; each calls `selectionChanged`. Enter or a double click call the action; the wheel scrolls |
| `TOScrollView` | shows part of a taller `documentView`, with a bar on the right | the arrows, Page Up and Down, Home, End and the wheel scroll; a click on the bar pages |
| `TOAlert` | a window with a title, a message whose lines are centered, buttons, and `addField(_:)` for a line of text | Tab or the arrows move between the buttons; the first letter of a button, in lower case, chooses it; Escape chooses the last |
| `TOBox` | not a control: a frame with a title around a `contentView` | |

The module [Controls](user/lib/to/Controls.to) has three more. They are apart so that a program without them does not carry them:

| View | What it is | Keys and clicks |
|------|------------|-----------------|
| `TOTable` | a `TOList` of lines of cells, with a `TOColumn` for each title, width and side of the text. `setRows(_:)` sets the cells; `sortedColumn` and `order`, a `trit` (1 up, −1 down, 0 not sorted), say what the titles show, and `turn(by:)` changes them as a click on a title does | as a list; a click on a title calls `headerClicked` with its column, for the program to sort the rows |
| `TOTabs` | views that take turns in one place: `addTab(_:)` returns the one to fill | Left, Right and a click change the tab, and Tab goes on into its view |
| `TOSelect` | one of `items`, the `selected` one | Enter, a blank, Down or a click show the list, under the control or over it if there is more room; the arrows and Enter, or a click, choose and call the action; Escape, Tab or a click outside leave it as it was |

It also has `TOGraph`, a view that shows readings of 0 to 1000 as bars, the last at the right: `add(_:)` adds one. `changeRows(_:selected:)` of a `TOTable` shows other rows and keeps the place, for a table that is read again and again.

`TOColumns`, of the module [Columns](user/lib/to/Columns.to), is a row of lists, as the folders of a file viewer: `add(_:selecting:)` adds one after the last, and `cut(from:)` takes away those from one on. `selectionChanged` is called when the selection changes in column `level`, or another gets the keys, for the program to add what comes after it.

The list of a `TOSelect` is in a `TOPopup`, a window whose `popup` is true: the window under it still looks as the key window, and a click outside takes the popup away and does nothing else. It keeps every key but the control ones, such as Ctrl-C.

`gallery` shows every control in a window, the library's `TOGallery`.

`runModal(_:)` of the application shows a window, such as an alert, in the middle of the screen:
- the window gets every key and every click until a button sets its `result`;
- `runModal(_:)` then takes it away and returns the result, the index of the button;
- the program's own loop goes on meanwhile, so the screen still follows a resize.

### The mouse

`TOScreen` asks the terminal to report clicks, in the form of xterm's mode 1006, and `end()` stops them.
- `TOKeyboard` gives a click as `keyMouse`. It keeps `mouseRow`, `mouseColumn`, `mouseButton`, `mousePressed`, and `clicks`, which is 2 for a second click at the same place within half a second. The wheel gives `keyWheelUp` and `keyWheelDown`.
- `send(key:)` gives a click to the deepest view under it, found with `hitTest(row:column:)`, in the top window there:
  - the window comes to the top, except the main window: it covers the screen, so it stays behind the others;
  - the view becomes its first responder, if it accepts that;
  - the view's `mouseDown(row:column:clicks:)` gets the click in its own coordinates. If it returns `false`, the superview gets it.
- The wheel goes the same way to `scrollWheel(_:)`, with 3 lines up or down.
- A click outside a modal window does nothing. A button's release is not given to the views.

`run()` loops until `stop()`:
1. If the window changed size (`SIGWINCH`), the screen resizes, each window follows by its mask, and `layout()` places the views again.
2. `draw()` clears the screen, draws each window from the bottom, and refreshes.
3. It waits for a key, or for `interval` tenths of a second when that is not 0. Without a key, it calls `tick()`. What was given to `later(_:_:)`, with a number of milliseconds, is done once when that time has passed and no button of the mouse is down.
4. The key goes to `send(key:)`.

The screen is drawn again only after a key, a click, a tick, a resize, or a window shown or closed; not after the release of a mouse button. Each drawing hides the cursor first, so it shows only where the first responder puts it, as a field or the text of `edit` does.

`SIGTERM`, `SIGHUP` and `SIGQUIT` end the program after leaving the alternate screen. A program subclasses `TOApplication` and overrides `layout()`, `handle(key:)`, `tick()` or `draw()`.

### Running another program

`runProgram(_:)` of the application gives the terminal to another program and waits for it, as `files` does to show a file with `more`:
1. The screen ends, so the program finds the terminal as the shell leaves it.
2. The program runs in a child process; its path is `arguments.at(0)`.
3. The screen takes the terminal again with `resume()`, the windows follow a change of size, and everything is drawn again.

It returns the exit status, 128 plus the signal that ended the program, or 127 if the program could not run.

### Waiting for something else

`watch(_:action:)` of `TOApplication` runs an action whenever a descriptor can be read, or its other side has gone, until `ignore(_:)` ([ADR-0089](../docs/adr/0089-pseudo-terminals-and-terminal.md)). The action reads what there is, once, and the application draws after it. Keys and the mouse come first. At most 14 descriptors can be watched.

`perform(_:then:)` of `TOApplication` runs an `async` closure in a task of its own while the application goes on, and then calls the second closure with the result, in the loop, where views may be changed ([ADR-0115](../docs/adr/0115-tasks-and-actors.md)). It returns a `TOTaskGroup`: `cancel()` asks the work to stop, and the second closure is called all the same. All that an application performs shares one of the 14 descriptors.

## In pixels

Since milestone M15 the same kit draws on the screen of the full platform ([ADR-0058](../docs/adr/0058-kit-over-pixels.md)). Views do not know which: they draw on a `TOContext`.

- **The unit** of every row, column, height and width is the context's: a cell on a `TOScreen`, a pixel on a `TOCanvas`. A view that should look right on both asks `drawingContext()` for its measures:
  - `lineHeight()` and `line(_:)`, the height of one line of text and of many: 1 and 18; and `lineHeight(style:)`, which is 34 for `styleLarge`;
  - `cell(_:)`, the width of so many digits: 1 and 8 each;
  - `width(of:from:to:style:)` and `index(in:from:at:style:)`, since the font of the screen is proportional;
  - `buttonHeight()`, `fieldHeight()`, `frameTop()` and the like.
- **The controls** tell the context what they hold, with `drawButton`, `drawField` and the others, and it draws them its own way.
- **`TOCanvas`**, of the module [Canvas](user/lib/to/Canvas.to), is the context of `/dev/screen`:
  - a program draws all its windows after each event, as on a terminal;
  - the canvas writes down each rectangle and line of text, and compares them with the last drawing;
  - it paints only the rectangles where they differ, from the back to the front;
  - `forget()` makes the next drawing paint everything.
- **The look** ([ADR-0064](../docs/adr/0064-day-night-and-depth.md)) is that of NeXTSTEP, with one line of light where it had thick edges:
  - **Depth says what a thing is for.** What is raised can be pressed, what is flat says something, and what is sunken holds content. What cannot be used is not raised. A view that holds content calls `drawWell`, and what it draws after that is on the sunken color: `surface` of the context is −1 there, and 0 elsewhere.
  - **One title bar is black**, that of the window with the keys; by night it is white.
  - **One color points**, `accent`. Gray does the rest.
  - The colors are in [a table](#colors), and `setNight(_:)` of `TOCanvas` goes from those of the day to those of the night.
  - A context draws what is around a view in `drawShadow`, `drawFocus` and `drawShade`; a view asks for it in `drawBehind(on:)`, in its superview's coordinates. A terminal has none of them.
- **`TOCanvasKeyboard`** gives the keys of the terminal and the mouse of `/dev/pointer`:
  - the view that used `mouseDown` gets `mouseDragged(row:column:)` while the button is held, and `mouseUp(row:column:)`;
  - moves that arrive together count as one, the last.
- **Pictures** ([ADR-0075](../docs/adr/0075-pictures-in-windows.md)) are `TOImage`s of the module [Image](user/lib/to/Image.to): a tryte for each pixel, and the shapes of `fill`, `frame`, `dot`, `line`, `ellipse`, `flood` and `stamp`, in integers. A view shows one with `drawImage(_:row:column:)` of its context. Each picture remembers what changed in it, and the canvas paints only that again, so a stroke costs its own pixels and not the picture's. A terminal draws nothing for a picture.
- **Paint** is `TOPaint`, of the module [Paint](user/lib/to/Paint.to), a scene like Edit's. Its tools are at its left: pencil, eraser, line, rectangle, ellipse, fill and text, also as Alt 1 to Alt 7. The 27 colors under the picture are those whose channels are −13, 0 or 13; the trits of the chosen color's red, green and blue are under them, and a click on a trit changes it. A stroke draws on the picture, and Undo keeps the rectangle that it changed, before and after, up to 512 000 trytes for all. Pictures are kept in PPM files ([ADR-0076](../docs/adr/0076-pictures-in-ppm-files.md)), with New, Open, Save, Save As and Revert in its menu; Files opens a `.ppm` file in Paint.
- **Windows** are dragged by their title. One that is `closable` has an x at the right of its title that sends it `close()`. One that `canPutAway` has another sign beside it, for `putAway()`, and one that is `resizable` a corner that changes its size, to no less than `leastHeight` and `leastWidth` ([ADR-0105](../docs/adr/0105-windows-put-away-and-programs-that-hang.md)).
- **Letters and icons** have edges of five levels ([ADR-0063](../docs/adr/0063-smooth-letters-and-icons.md)). Each is two masks that `GLYPH` draws one after the other: 1 and ½ of the color, then ¾ and ¼. The canvas computes these colors from what is behind, which is why every drawing of text says what that is.
- **`Font`** is Noto Sans, drawn in [fonts/noto-sans.txt](fonts/noto-sans.txt) at 13 pixels, regular and bold, and at 28, and Noto Sans Mono at 13, regular and bold, for `drawCells`. The faces of 13 pixels have 356 characters, those of Latin letters and common signs; `fontEntry(_:_:)` finds one. It is under the [SIL Open Font License](fonts/OFL.txt). After a change there, `python3 scripts/font.py` packs it, and `python3 scripts/font.py --show TEXT` draws a text with it.

### Colors

Each is one of the screen's 27 levels a channel. `scripts/check.py` compares this table with [Canvas](user/lib/to/Canvas.to), and checks the contrast of what is read together: at least 4.5 to 1 for text, and 3 to 1 for outlines.

| Color | Day | Night | Use |
|-------|-----|-------|-----|
| `desktop` | `#4e4e4e` | `#141414` | Behind every window. Nothing is written on it. |
| `window-edge` | `#272727` | `#000000` | The line around windows, menus, popups and the Dock. |
| `surface` | `#e2e2e2` | `#3b3b3b` | Depth 0: the body of windows, panels and menus. |
| `surface-raised` | `#f5f5f5` | `#4e4e4e` | Depth +1: what can be pressed, such as buttons, the thumb of a slider and Dock tiles. |
| `surface-sunken` | `#ffffff` | `#1d1d1d` | Depth −1: what holds content, such as fields, lists, tables and documents. |
| `surface-bar` | `#cecece` | `#313131` | Toolbars, table headers and status lines, against `surface`. |
| `title-key` | `#141414` | `#ebebeb` | The title bar of the one window that gets the keys: the strongest contrast on the screen, black by day and white by night. |
| `on-title-key` | `#ffffff` | `#141414` | The title and the close box on `title-key`. |
| `title-idle` | `#c4c4c4` | `#4e4e4e` | The title bar of every other window. |
| `on-title-idle` | `#454545` | `#cecece` | The title on `title-idle`. |
| `ink` | `#1d1d1d` | `#f5f5f5` | Text on `surface`, `surface-raised`, `surface-sunken`, `surface-bar` and `selection`. |
| `ink-secondary` | `#4e4e4e` | `#cecece` | Labels, captions and key hints on `surface`, `surface-raised`, `surface-sunken`, `surface-bar` and `selection`. It is also how a caption is made smaller: the size stays. |
| `ink-disabled` | `#898989` | `#898989` | What cannot be used now. Below 4.5:1 on purpose; never for text that must be read. |
| `edge` | `#767676` | `#a7a7a7` | The outline of controls and wells. At least 3:1 on `surface`, `surface-raised` and `surface-sunken`. |
| `edge-lit` | `#ffffff` | `#767676` | One pixel along the top of what is raised. Light comes from above. |
| `edge-shade` | `#bababa` | `#000000` | One pixel along the top of what is sunken. |
| `divider` | `#b1b1b1` | `#626262` | Lines between parts of one surface. Decorative: never the only sign of a control. |
| `accent` | `#0a58d8` | `#9dc4ff` | The one color that means “this acts” or “this is chosen”: the primary button, the focus ring, the running mark in the Dock. Reads as text on `surface`, `surface-raised` and `surface-sunken`. |
| `on-accent` | `#ffffff` | `#141414` | Text and marks on `accent`. |
| `selection` | `#c4e2ff` | `#1d4e89` | Behind what is selected in the view that has the focus. Text on it stays `ink`. |
| `selection-idle` | `#cecece` | `#585858` | Behind what is selected in a view without the focus. Text on it stays `ink`. |
| `trit-minus` | `#b13b00` | `#ff9d4e` | A trit of −1, always with its sign. Reads on `surface` and `surface-sunken`. |
| `on-trit-minus` | `#ffffff` | `#141414` | The sign on `trit-minus`. |
| `trit-zero` | `#626262` | `#b1b1b1` | The outline and the sign of a trit of 0, which is hollow. Reads on `surface-sunken` and `surface`. |
| `danger` | `#b1141d` | `#ffb1b1` | The title of an action that cannot be undone, on `surface` and `surface-raised`. Never a fill, and never without a word. |

A program on the screen gives both to its application:

```
class Show : TOApplication {
    init(canvas c: TOCanvas) {
        super.init(context: c, keyboard: TOCanvasKeyboard());
        self.show(TOCalculator(row: 60, column: 130));
    }
}
```

The modules `Calculator`, `Trits`, `Browser`, `Gallery` and `Editor` are windows for either context. `calc`, `trits`, `files`, `gallery` and `edit` fill the terminal with one each, and `workspace` shows them all on the screen.

## Windows from descriptions

With the module [Views](user/lib/to/Views.to) a program says what a window shows, and the library makes and changes the views ([ADR-0066](../docs/adr/0066-views-from-descriptions.md)):

```
class Counter : TOScene {
    private int count;

    func step(_ by: int) {
        count = count + by;
        self.changed();
    }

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
}
```

- `body()` only describes: it changes nothing. The state is in the scene, and `changed()` says that it is another.
- `TOScene(title:)` makes a window as large as what it holds, and `TOScene(height:width:)` one without a frame, to fill a terminal.
- The nodes are made anew for each body, and the views are kept: each node takes the view of the first that is left of its class and its name, which `key(_:)` gives.
- A scene may keep a node, and return the **same one** in the next body. It then costs almost nothing: the Calculator does so with its 20 keys, and the Trit Inspector with the trytes that did not change. Nothing in such a node may change.
- What changes in a window must not move what is clicked next. Give a text that comes and goes a place of its own, with `width(_:)` and `least(_:)`.

| Node | Shows | Called |
|------|-------|--------|
| `TOText(_:)` | a line of text: `strong()`, `quiet()`, `display()` for the one large value, `align(_:)` with a trit | |
| `TOPush(_:action:)` | a button: `primary()`, `danger()`, `enabled(_:)`, `sign(_:)` for a sign of `Icons` in place of the title on the screen, `down(_:)` | `action` |
| `TOField(_:changed:)` | text to type: `hint(_:)` | `changed` after each key, `submit(_:)` by Return; `secret()` for a password: it shows stars, and a reader of the screen hears only that it is hidden |
| `TOToggle(_:_:changed:)` | a box to check | `changed` |
| `TOChoice(_:selected:changed:)` | one of a few, all in sight | `changed` |
| `TOPicker(_:selected:changed:)` | one of more than fit side by side: only the chosen one shows until a click | `changed` |
| `TORows(_:selected:)` | a list: `lines(_:)` it wants; a selection of −1 leaves it to the list, and −2 is none | `changed(_:)`, `open(_:)` |
| `TOTrits(_:count:changed:)` | a number as trits: the arrows, `-`, `0`, `+` and clicks change it | `changed`, `moved(_:)` |

| Node | Places |
|------|--------|
| `TOVStack(_:)`, `TOHStack(_:)` | its nodes one under, or beside, the other, with `spacing(_:)` in steps |
| `TOSpacer()` | nothing: it takes the room that is left |
| `TOGrid(columns:_:)` | cells of one size |
| `TOForm(_:)` | rows of `TOLabeled(_:_:)`, with the labels in one column |
| `TOWell(_:)` | a node in what holds content |
| `TOInset(_:_:)` | a node with space around it, in steps |
| `TOStrip(_:line:)` | its nodes side by side in a strip from edge to edge: a toolbar, with a line under it, 1, or the last line of a window, −1. The scene overrides `edge()` to return 0 |
| `TOEmbed(_:)` | a view that the program keeps, such as `TOColumns`: `room(_:_:)` says how many lines and digits it wants |

Any node has `key(_:)`, `width(_:)` in digits, `least(_:)`, which is the height it has at least, in steps, `fill()`, `fillAcross()` and `fillDown()`. A **step** of space is 4 pixels, and half a column in a terminal; 4 steps or more are a line there.

`drawsPixels()` of the context tells the screen from a terminal, for a body that shows less there, as that of [Browser](user/lib/to/Browser.to) does.

## A terminal in a window

The module [Terminal](user/lib/to/Terminal.to) has three classes ([ADR-0089](../docs/adr/0089-pseudo-terminals-and-terminal.md)):

- `TOCells` is a terminal without a screen: `take(_:count:)` gets what a program writes, and `letters(of:)`, a word for each cell, `styles(of:)`, `row` and `column` say what it shows. `answer` gets what the terminal says to the program.
- `TOCellsView` shows a `TOCells`, and gives `typed` the octets for each key.
- `TOTerminalWindow` runs a program in a window. After it is shown, `listen(in:)` tells the application to watch it.

| Kind | Sequences that `TOCells` follows |
|------|----------------------------------|
| Moves | `ESC [` with `A` to `H`, `a`, `d`, `e`, `f` and `` ` ``; `ESC 7`, `ESC 8`, `ESC [ s` and `ESC [ u` keep the place and go back |
| Erasing, in and out | `ESC [` with `J`, `K`, `X`, `P`, `@`, `L` and `M` |
| Scrolling | `ESC [ r` for a part of the rows; `ESC [ S`, `ESC [ T`, `ESC D`, `ESC E` and `ESC M` |
| Styles | `ESC [ m` with 0, 1, 2, 4, 7, 22, 24, 27, 30 to 49 and 90 to 107; one of 256 colors changes nothing |
| Modes | `ESC [ ?` with 1, 25, 47, 1000, 1002, 1003, 1047 and 1049 |
| Questions | `ESC [ 5 n`, `ESC [ 6 n` and `ESC [ c` |
| Other | `ESC ] 0 ;` and `ESC ] 2 ;` give the title; `ESC c` starts again |

## Text and what is kept of it

[Editor](user/lib/to/Editor.to) is the editor of the terminal and of the Workspace ([ADR-0070](../docs/adr/0070-one-editor-that-keeps-changes.md)), in three parts that other programs can use:

- `TOLines`, in [Text](user/lib/to/Text.to), is a text as lines that wrap between words. `setWidth(_:)` says how wide its rows are, and `rowCount(_:)` and `start(_:row:)` where they start. `TOTextChange` is a change of it, for `TOUndo`.
- `TOTextView` shows and edits a `TOLines`, with a cursor, a selection and a history.
- `TODrafts`, in [Drafts](user/lib/to/Drafts.to), keeps a text that was not saved in `.edit`, in the user's folder, with the path of its file and how the file was.

A window that has changes in no file sets `edited`, and its title has a dot. `mayEnd()` of a window is asked before the program ends: there it keeps what it has to, and returning `false` stops the program from ending.

## Pages

A **`TOPage`**, of the module [Page](user/lib/to/Page.to), is a text to read, such as a document of Librarian. `show(_:)` takes its blocks, which `markdownBlocks` of the module [Markdown](user/lib/to/Markdown.to) and `TOHTMLPage` of [HTML](user/lib/to/HTML.to) make.

- A `TOPageBlock` is of kind `pageText`, `pageCode`, `pageRule` or `pageTable`. `add(_:style:link:)` adds words to it, and `rows` has the cells of a table, which are blocks too. `level` makes it a heading, and `indent`, `quotes` and `marker` put it in lists and quotations.
- The page fills lines with the words, gives the columns of a table the room that they need, and lays itself out again when its width changes. `styleFixed` is for letters of one width.
- Up and Down scroll. Left and Right select the next link and the one before, and Enter or a click calls `followed` with where it leads. `scroll(toAnchor:)` goes to the block with that `anchor`, and `find(_:again:)` to words.
- `markdownBlocks(_:)`, of [Markdown](user/lib/to/Markdown.to), makes the blocks of a text in Markdown, with the anchors that GitHub gives headings. `plainBlocks(_:_:)` makes those of a page of the manual.

## Undo and the Bin

A change that can be undone ([ADR-0068](../docs/adr/0068-undo-and-the-bin.md)) is an object of a subclass of `TOChange`, of the module [Undo](user/lib/to/Undo.to):

| Part | Is |
|------|----|
| `title` | what happened, in the past: `Moved motd to /etc` |
| `again()` | does it, the first time too |
| `back()` | takes it back |

`perform(_:)` of a `TOUndo` does a change and keeps it; `undo()` and `redo()` return the one they were about, or nil. All throw if it cannot be done, and then nothing changed.

The module [Bin](user/lib/to/Bin.to) has the changes of files, `TOMove`, `TOCopy`, `TOMakeFolder`, `TOToss` and `TOPutBack`, and their one history, `filesUndo()`. `TOBin` is the Bin: `folder()`, `names()`, `origin(of:)`, `size()`, and `erase(_:)` and `empty()`, which cannot be undone.

### Dragging

The mouse drags things from one view to another on the screen of pixels ([ADR-0062](../docs/adr/0062-the-workspace.md)):

- After 4 pixels with the button held, the view under the place where it went down is asked `dragged(fromRow:column:)`. A `TODrag` has a title, which follows the mouse, and a text that says what it is.
- The deepest view under the mouse whose `accepts(_:row:column:)` is true shows where it would go, until `dropEnded()`. It gets `drop(_:row:column:)` when the button goes up.
- Escape gives up. Other keys wait, but control keys, such as Ctrl-C, go to the application.
- `TOList`, `TOTable` and `TOColumns` have closures for these: `dragFrom`, `dropAt`, which says the line to outline, −1 for the whole list or −2 for nowhere, and `dropped`.

Something dragged over a window of another program of the desktop comes to its views in the same way ([ADR-0100](../docs/adr/0100-pasteboard-and-dragging.md)). A program can also take what no view wanted, with `take(_:)`, and a tile of the Dock with `dropped`. The text comes from another program: check it.

A terminal reports no moves, so nothing is dragged there.

### Cut, Copy and Paste

[Pasteboard](user/lib/to/Pasteboard.to) has what was cut or copied last: `keepText(_:)`, `takenText()`, and `hasTakenText()` for a menu. All programs of the desktop share it, as the file `text` in the folder that `TRIUNE_SCREEN` names. Elsewhere it is the program's own.

### Programs of the desktop

A program with windows among those of others is a **`TOProgram`**, of the module [Programs](user/lib/to/Programs.to) ([ADR-0099](../docs/adr/0099-window-server.md)). It is a `TOApplication` whose context, `TOWindowCanvas`, sends the lists of its windows to the window server, `windows`, over a local socket.

```
class CounterProgram : TOProgram {
    func open(path p: TOString?) {
        self.open(Counter(row: 0, column: 0));
    }
}

func main(argc: int, argv: char **) -> int {
    guard let link = connectProgram("Counter", TOProcess.arguments(argc: argc, argv: argv)) else {
        return 1;
    }
    CounterProgram program = CounterProgram(name: "Counter", link: link);
    program.open(path: nil);
    program.run();
    return 0;
}
```

- `connectProgram(_:_:)` finds the server that `TRIUNE_SCREEN` names. Without one it runs the program again under a server of its own, so the same file works from the shell of the machine.
- `open(_:)` places a window and shows it, and `open(path:)` is what another program, or the Dock, asks for.
- The program has a menu, with the items of its window in front, Windows and Quit, and ends when its last window closes. `startItems()`, `moreItems()` and `staysOpen()` change that.
- `tellFilesChanged()` says that files changed, and `filesChanged()` hears it. `ask(_:toOpen:)` has another program open a path.
- `inFront` says whether the program has the keys. Views need not look at it: a window's `key` counts it.
- The messages are in [Link](user/lib/to/Link.to). The server closes the connection of a program that sends one that makes no sense.

- Alt M, or the sign in the title, puts a window away. It stays in `ownWindows()`, with `hidden`, and `show(_:)` brings it back. The program of the desk hears of all that are away with `shelfChanged(_:_:_:)`.
- The server asks a program whether it listens when the mouse presses on it, and the kit answers. A program with long work to do should do it in parts, from `tick()` or in a process of its own.

### Documents

- **`TODocument`**, of [Document](user/lib/to/Document.to), is a window on a file ([ADR-0107](../docs/adr/0107-documents.md)). A subclass has `read(from:)`, `write(to:)` and `takeAgain(from:)`, puts its changes into `undo`, and calls `follow()` after each. Its `init` ends with `begin(path:)`.
- **`TOTextDocument`** is a document whose file is a text. A subclass has only `text()` and `take(text:)`, and after each change of its own calls `changed(_:key:from:)` with the text of before. Changes with the same key are undone together.
- It has the menu File and the first items of Edit, as `fileMenu()` and `undoItems()`. What is not saved is kept as a draft, a few seconds after a change and when the window closes. `choice()` is a strip to show over the contents, if there is one.
- **`TODocumentProgram`** makes such windows with `document(path:)`.

### Services

- A window whose text can be selected says so with `selectedText()`, and takes another in its place with `canReplace()` and `replaceSelection(with:)`. The kit does the rest ([ADR-0108](../docs/adr/0108-services.md)).
- A program whose `Info` has `takes TITLE` gets the text in `given(text:)`. A line `filter TITLE: COMMAND`, there or in `~/.preferences/Services`, needs no program.

### Keys and names

- What the mouse can do, the keys can ([ADR-0109](../docs/adr/0109-keys-and-names.md)). A view that uses the mouse returns true from `acceptsFirstResponder()`, does the same from `handle(key:)`, and draws where the keys are.
- A view says what it is to a reader of the screen with `part()`, `spokenName()`, `spokenValue()` and, if it shows lines, `spokenLines()`. The name of a control is its title or the text beside it. If it has neither, set `label`, or in a description `.called("Size")`.
- `describe NAME` prints what the program shows in this way, after the user allowed it. `readers any` in `/etc/preferences/Desktop` allows it always.

### Bundles and choices

- **A bundle** ([ADR-0106](../docs/adr/0106-programs-as-bundles-and-preferences.md)) is a folder `NAME.app` with the program `NAME`, its `Info` and its `Icon`. The programs of a user are in `Apps` of their folder. A folder in `os/user/apps/` with `NAME.to` in place of the program becomes one in `/apps`. `TOBundle`, of [Bundle](user/lib/to/Bundle.to), reads them, and finds the one that opens a file.
- **`TOPreferences(subject)`**, of [Preferences](user/lib/to/Preferences.to), has the choices of a program: `value(of:)` and `values(of:)` read those of the user or else of the system, and `keep` writes the user's.

### Windows as texts

[ADR-0111](../docs/adr/0111-windows-as-texts.md) has a window as a text, which Interface Builder writes, `/bin/window` runs, and an editor can change. Each line is a part, inside the one above that starts two blanks before it:

| Part | It is | It may say |
|------|-------|------------|
| `window` | the window, the first line. Its commands run when it opens | |
| `row`, `column`, `box` | what places others: side by side, or one under the other, in a box as a `TOWell` | |
| `text` | a `TOText` | `name`, `style`: `plain`, `strong`, `quiet`, `large` |
| `button` | a `TOPush`: its commands run | `style`: `plain`, `primary`, `danger` |
| `field` | a `TOField`: Return runs the commands | `name`, `value`, `hint` |
| `check` | a `TOToggle`: `yes` or `no` | `name`, `value` |
| `choice`, `menu` | a `TOChoice` or a `TOPicker` | `name`, `value`, `items`, with a bar between them |
| `list` | a `TORows`: Return runs the commands | `name`, `items`, `lines` |
| `trits` | a `TOTrits` of `count` trits | `name`, `value`, `count` |
| `space` | a `TOSpacer` | |

- A title in quotes comes after the kind, and then each `KEY=VALUE`, in quotes if it has blanks.
- The lines that start with a colon are the commands of the part above. A part with a `name` is a variable there, and shows what they leave in it. `NAME_items` has the items of a list, one in each line.
- The commands run in the folder of the file. If they fail, nothing changes, and the window shows what they wrote to standard error.
- `parsedInterface(_:)`, of [Interface](user/lib/to/Interface.to), reads such a text as a tree of `TOPart`, `TOInterfaceWindow` shows and runs it, and `TOInterfaceWriter` writes it as TObjC.

### Menus and the Dock

The Workspace ([ADR-0062](../docs/adr/0062-the-workspace.md)) has two windows that **float**: they stay over the others, and never get the keys. The menu hides while another program is in front; the Dock has `stays`, and does not.

- **`TOMenu`**, of the module [Menu](user/lib/to/Menu.to), is a list of `TOMenuItem`s. An item has a title, its `shortcut`, which is the key that does the same, or 0, and an action; or a title and `items`, which a click opens at its side. `enabled` and `checked` are up to the program, and `willOpen` is called before a click, to set them.
- A window overrides `menuItems()` to say what the menu shows while it is in front. It looks there too for a key with Alt that no view used, and does what that item does.
- **`TODock`**, of [Dock](user/lib/to/Dock.to), shows a tile for the system, whose click opens a menu of `systemItems`, and one for each `TODockItem`: a title, an icon, and what a click on it does. A dot shows while its `running` is true.
- **The logo** is in the tile of the system: a T in three pieces, one for each trit, whose colors are those of `trit-minus` and `accent` by night, on both tiles, and of `on-title-key` for the zero. It is in the same file as the icons, as a `mark`.
- **Icons** are lines and outlines in [fonts/icons.txt](fonts/icons.txt), and so are the signs of the controls, such as the x that closes a window. After a change there, `python3 scripts/icons.py` draws them into `Icons` and the bundles of the programs, and `python3 scripts/icons.py --show NAME` shows one.

`TOMenu` draws in a terminal too; `TODock` needs pixels.

A property that holds a closure is read, not called, by `item.start()`. Put it in a variable first: `() -> void begin = item.start; begin();`.

A method of a subclass replaces one of the same name in the kit, even a `private` one, and the compiler does not say so. A `step()` in an application, for example, takes the place of the kit's loop.

## An example

A window with a field and a button; the button greets the name typed, and Alt Q quits:

```
module Greeting;

import System;
import TUI;

class Hello : TOApplication {
    private TOTextField name;
    private TOLabel answer;

    init() {
        super.init();
        TOWindow w = TOWindow(title: "Hello", row: 2, column: 4, height: 8, width: 40);
        name = TOTextField(text: "", row: 1, column: 1, width: 20);
        answer = TOLabel(text: "", row: 3, column: 1, width: 36);
        TOButton greet = TOButton(title: "Greet", row: 5, column: 1);
        greet.action = { [weak self] (sender: TOControl) in
            self?.greet();
        };
        w.contentView.addSubview(name);
        w.contentView.addSubview(answer);
        w.contentView.addSubview(greet);
        w.makeFirstResponder(name);
        self.show(w);
    }

    func greet() {
        answer.text = "Hello, \(name.text), from a ternary machine.";
    }
}

func main() -> int {
    Hello().run();
    return 0;
}
```

Tab goes from the field to the button, Enter or a click on it greets, and the field takes letters. Alt Q quits from either.

## Testing

The boot tests play a program's output into a small VT100, [tests/screen/mod.rs](tests/screen/mod.rs). They compare the screens it shows, not the escape sequences, so a change in how the library draws does not break them. The tests type the keys after the command, and leave TVM's real-time mode off, so each run repeats exactly. A test types the next keys once a marker shows in the output. The screen sends only the cells that change, so a marker is text that the program draws in one piece, such as a new title, and not words between unchanged blanks. Clicks are typed as their escape sequences, such as `ESC [ < 0 ; 3 ; 8 M`.
