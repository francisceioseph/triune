# ADR-0043: Give the shell variables, expansion, `&&` and `||`, and `if`, `while` and `for`, as POSIX defines them

- **Status:** Proposed
- **Date:** 2026-12-10
- **Affects:** `os/user/bin/sh`, [os/sh.md](../../os/sh.md), the TObjC runtime, the C library and the kernel's `fork`

## Context

The shell of [ADR-0039](0039-tobjc-processes-and-the-shell.md) runs one line at a time: pipelines, redirections, `;` and `&`. It has no variables, no expansion, no way to run a command depending on another's status, and no loops. Milestone M10 gives Triune OS an environment ([ADR-0041](0041-environment.md)) and `test` ([ADR-0042](0042-file-calls-and-utilities.md)). With them, a shell that follows POSIX's language can run small scripts typed at the prompt.

## Decision

### 1. The language

The shell takes a part of the language of the POSIX shell, with POSIX's meaning. [os/sh.md](../../os/sh.md) describes it:

- assignments, `export` and `unset`, and the variables of the environment;
- `$NAME`, `${NAME}`, `$?`, `$$` and `$!`;
- splitting at blanks, and pathname expansion with `*`, `?` and `[…]`;
- `'…'`, `"…"` and the backslash;
- `!`, `&&` and `||`;
- `if`/`elif`/`else`, `while` and `for`;
- commands that go on over several lines, after the prompt `> `.

Left out:

- functions, `case`, `until`, `break` and `continue`;
- `$(…)` and arithmetic;
- here-documents and redirections of other descriptors;
- positional parameters and scripts read from files.

These can come one at a time without changing what is decided here.

### 2. Its structure

`sh` reads whole commands before it runs them:

1. A lexer turns the text into tokens.
2. A word keeps its pieces and how each was quoted, which expansion needs.
3. A recursive descent parser builds a tree of commands. The tree's nodes are TObjC classes, and each one runs itself.
4. When the tokens end before the command does, the shell reads another line and parses the whole text again.

The output of every command of [ADR-0039](0039-tobjc-processes-and-the-shell.md) stays as it was, so the earlier boot tests keep their text.

### 3. Costs paid elsewhere

The new shell is 240 510 octets, against 97 852. It also sends many more messages, since every word passes through objects. Three changes keep the boot tests as fast as before. None changes a documented interface:

- **Method lookups.** The runtime's method cache hashes selectors with word arithmetic, `__tword`, instead of `long`. TRIUNE computes a word's remainder in one instruction, but emulates 64-bit arithmetic in 32-bit halves ([spec §11.1](../../spec/11-c-abi.md#111-data-types)), and every message goes through the cache. An empty line costs the shell 61 000 instructions, against 313 000 before.
- **Allocation.** `malloc` keeps freed blocks of up to 1536 octets in lists by size and computes sizes in words, so that many small objects reuse their blocks quickly.
- **Text pages.** `fork` shares the pages of the parent's text with the child, counting their holders, instead of copying them. Those pages are read-only in mode U.

## Alternatives considered

### Keep the shell in one pass

The old shell parsed and ran in one loop. `if`, `while` and `for` need their bodies before they run, and run them again. A tree is the usual answer, and TObjC's classes make one natural.

### `test` built in

POSIX shells usually build `test` in. Here it stays a program ([ADR-0042](0042-file-calls-and-utilities.md)), which costs a `fork` and an `exec` in each loop. That is acceptable for the scripts Triune OS runs, and it can change later.

### Copy-on-write for data

Sharing data pages until either process writes them would make `fork` cheaper still. It needs the kernel to take store page faults in mode U and copy then. That is more work than sharing text, whose pages are never written.

## Consequences

- Loops can be written at the prompt, and the demo of M10 can use variables, `for` over a glob and `&&`.
- Without arithmetic or `break`, a loop's condition must change through files or variables set by programs, as in `while [ ! -f stop ]`.
- A syntax error writes `sh: syntax error: …` and sets the status to 2. Only the kinds of message that the old shell had are kept word for word.
- Every TObjC program gains from the cheaper lookups, and every program forks more cheaply.
