# ADR-0096: Text is UTF-8, from the console to the kit

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [spec §11.1](../../spec/11-c-abi.md#111-data-types), [os/interface.md](../../os/interface.md) §3, `tricc`, the kernel's terminals, the C library, `System`, the `TUI` kit, the fonts, `sh`, the utilities, `tdisplay`

## Context

Triune OS took an octet for a character. A file name or a text with other octets came through the kernel and the file system as it was, but no part above them knew what it was. Backspace took half a letter away, the kit showed `?`, `wc -m` counted octets, and the fonts had 95 characters ([ADR-0058](0058-kit-over-pixels.md), [ADR-0063](0063-smooth-letters-and-icons.md)).

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

**One encoding.** Text is UTF-8, everywhere and always. The kernel and the file system go on without a care for it, but for the terminals (below).

**One locale.** The C library has the locale `C`, and its characters are UTF-8. `setlocale` takes the names `""`, `C`, `POSIX` and `C.UTF-8`, and gives `C` back. The variables `LANG` and `LC_ALL` change nothing. Text is ordered by the numbers of its characters, which is also the order of its octets. `wchar_t` is a character of Unicode.

**Octets that are not text stay.** A program that shows, edits or matches any file must not stop at an octet that is of no character. In `<utf8.h>`, which the system's programs use, such an octet is a character of its own, U+DC80 to U+DCFF, which no text has; written, it is that octet again. Only the functions of C (`mbrtowc` and the others of `<wchar.h>`) give `EILSEQ`, as C asks.

**Strings count octets.** The length of a `TOString` and the places in it are still octets. `System` adds to it `characters()`, `character(at:)`, `index(after:)`, `index(before:)` and `columns()`. So code that looks for `/` or a new line is as fast and as right as before, since no octet of a longer character is ASCII.

**Columns.** In a terminal a character takes one column, or two if it is of East Asia or a picture, or none if it is a mark over the letter before it. The tables come from Unicode 15.0, by `scripts/unicode.py`. A mark that takes no column is not drawn: a letter with an accent shows if Unicode has it as one character.

**Terminals.** The line discipline has the flag `IUTF8` (040000, as in Linux), set at boot. With it, erase takes away a whole character, and as many columns as it had.

**Keys.** A key of the kit is a character, by its number, and the keys that are none are numbers above all of Unicode.

**Fonts.** The faces of 13 pixels have Latin-1, Latin Extended-A, Ș, ș, Ț and ț, the signs of typography, the arrows, € and some of mathematics: 356 characters each. The large face, for numbers and titles, has ASCII only. What a font does not have shows as `?`.

**The window of `tos run --display`** sends every letter of its keyboard: the old sets of keysyms, AltGr, a second group, and dead keys.

**Tri-C** has `L'…'`, `L"…"`, `u8"…"`, `\uXXXX` and `\UXXXXXXXX`.

## Alternatives considered

### A locale `C` of single octets, and `C.UTF-8` beside it

This is what POSIX says of the locale `C`, and what musl does. Each program would then have two behaviors, and every script and test would have to say which one it means. A program that never calls `setlocale` would count octets, and that is most of them. The other way loses little: a program that wants octets has functions for octets.

### A `TOString` that is indexed by characters

Swift does this. Finding the character *n* would take a walk from the start, or a string would keep a table. Most code looks for ASCII, for which octets are enough, and what C gives and takes is octets.

### Strings of 21-bit characters

A tryte holds 19 683 values, so it cannot hold a character, and a word is three trytes. Text in words would take three times the memory and be converted at every call.

### To refuse, or replace, what is not UTF-8

Rust and Python 3 made this choice for strings, and both needed a way out for file names. Python's way out is the one taken here.

### Letters drawn with their marks

To draw a mark over any letter, a font must say where on each letter it goes. The composed characters cover the languages written with Latin letters that the fonts have.

## Consequences

- `ação`, `façade` and `Übung` can be typed, edited, matched and shown, in a terminal and on the screen.
- `wc -m`, `cut -c`, `tr`, `sort -k`, `uniq -s`, `sed` with `y` and `l`, `${#x}`, `?` and `[é-ü]` in patterns, and regular expressions work by character. The width in `printf '%5s'` still counts octets, as POSIX says.
- `tr -d '\200-\377'` takes away octets that are of no character, and not every character outside ASCII, as it does where characters are octets.
- Starting a program takes about 4% more instructions, since the library is larger, and a key in `edit` in a terminal 14%, since a cell is a word instead of an octet.
- The input and the drawing go from left to right only. There are no letters of other scripts in the fonts, no equality of a composed letter and its parts, and no order by the rules of a language.
- `wscanf`, `wcsftime`, `iconv` and message catalogs are missing.
