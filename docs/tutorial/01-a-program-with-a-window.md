# Tutorial 1: A program with a window

**Status:** Draft

This chapter makes a program with a window on Triune OS, without leaving it and without a compiler. It takes about twenty minutes. You need a terminal and this repository.

```bash
cargo run --release -p tos -- run --display
```

The [README](../../README.md) says what the host needs for `--display`. The session starts in the Workspace, the desktop: its menu is at the top left, and the Dock at the right.

## 1. Draw it

Choose *Open*, then *Interface Builder*, in the menu. Its window has three columns: the parts that there are, the window that you draw, and what the chosen part says of itself.

1. Drag *Row* into the window.
2. Drag *Field* into the row. At the right, give it the title `Celsius`, the name `celsius` and the value `20`.
3. Drag *Button* into the row, after the field. Its title is `Convert`.
4. Drag *Text* under the row. Empty its text, and give it the name `result` and the style `large`.

The keys do the same: Return on a part adds it after the chosen one, Tab goes from one place to the next, and Alt with a comma or a point moves the chosen part.

Nobody asked where in the window a part is, in pixels. A row puts its parts side by side, and the window puts its own one under the other. So the window can grow, and its text can change, without a part over another.

## 2. Say what it does

Choose the button, and type this under *Commands*:

```sh
result="$((celsius * 9 / 5 + 32)) F"
```

These are commands of the shell, the same `sh` as in the Terminal. Each part with a name is a variable in them. `celsius` is what is typed in the field, and what the commands leave in `result` shows in the text.

Press Alt T, *Try It*. A second window opens and works: 20 °C is 68 °F. Then try the field with the word `cold`: the commands fail, and the window says why. An error that shows is easier to mend than one that does not.

## 3. Keep it

Press Alt S, and type `Fahrenheit` as the name. Interface Builder makes the folder `Fahrenheit.app` in `Apps`, in your folder. Such a folder is a **bundle**: a program with all that belongs to it.

Now the menu *Open* of the Workspace has *Fahrenheit*. Start it. While it runs, its tile is in the Dock, and the other button of the mouse on the tile keeps it there.

## 4. Look inside

Open the Terminal, and look at the program:

```sh
cat ~/Apps/Fahrenheit.app/Fahrenheit
```

```
# Made by Interface Builder (ADR-0111).
exec window "$0" "$@"

window "Untitled"
  row
    field "Celsius" name=celsius value=20
    button "Convert"
      : result="$((celsius * 9 / 5 + 32)) F"
  text name=result style=large
```

The program is a text. Its second line gives the file to `/bin/window`, which reads the rest: a part in each line, further in for what is inside another, and a colon before each command. The window still has the title that it began with, `Untitled`. Change it, here with an editor or in Interface Builder.

This is an idea from NeXTSTEP, where Interface Builder kept the window in a file apart from the program. There the file was made of objects, for the machine. Here it is made of lines, for you too: `grep` finds in it, and `diff` compares two.

## 5. Something ternary

The shell counts in decimal, and the machine in balanced ternary ([chapter 1](../foundations/01-balanced-ternary.md)). This window shows both. Type it with `edit ~/Apps/Sign.app/Sign`, after `mkdir ~/Apps/Sign.app`:

```
exec window "$0" "$@"

window "Sign"
  trits "Number" name=n value=6 count=5
    : other=$((-n))
  trits "Turned" name=other value=-6 count=5
  text "The other number has each trit turned." style=quiet
```

Then make it a program, with `chmod 755 ~/Apps/Sign.app/Sign`, and start it. Click on the trits of the first number: 6 = `0t1T0`, and −6 = `0tT10`. To change the sign of a number is to turn each of its trits, which is why TISA has no instruction for it ([spec §5.5](../../spec/05-base-instructions.md)).

## 6. Beyond the shell

Each action starts a shell, so a window like this is slow for a game. *Write TObjC*, Alt E in Interface Builder, writes the same window as a module of [Triune Objective-C](../../tobjc/language.md), beside the program. The module has a class for the window, a property for each name, and an empty method for each action, with your commands as a comment. The commands are now yours to write in TObjC. The compiler runs on the host: put the folder into `os/user/apps/`, and `tos` builds it with the rest.

## What to try

- Add a *Choice* with the items `Celsius|Fahrenheit`, and let the button convert in both ways.
- Make a window with a *List* whose commands, when it opens, are `files_items=$(ls ~)`, for a list named `files`.
- Read [os/tui.md](../../os/tui.md#windows-as-texts) for all that a part can say, and [ADR-0111](../adr/0111-windows-as-texts.md) for why it is so.
