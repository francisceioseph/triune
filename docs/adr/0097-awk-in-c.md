# ADR-0097: Write awk in C, as a walk over the tree of the program

- **Status:** Proposed
- **Date:** 2026-12-22
- **Affects:** [os/posix.md](../../os/posix.md), the C library (`popen`), `/bin/awk`

## Context

Scripts written for Unix expect `awk`, and the [roadmap](../architecture/roadmap.md#m26-c-and-text-for-the-world) names it beside Lua. It is also the first program here that needs what M26 brought to C: unions, designated initializers, `double`, and text by character ([ADR-0094](0094-the-rest-of-c.md), [ADR-0095](0095-floating-point-in-software.md), [ADR-0096](0096-text-is-utf-8.md)).

The project owner delegated this phase and left this ADR *Proposed* for review.

## Decision

**Our own, in C.** `os/user/bin/awk.c` is one file, written for this system, over the C library only. It runs on other systems too, with `os/user/lib/utf8.c`, which is how it is compared with other awks.

**A tree that is walked.** A recursive-descent parser makes the tree, and each statement is run from it. A string has a count of its holders. An array is a table of chains.

**What POSIX says, where awks differ:**

- A string from outside that looks like a number is one only if it is decimal: `0x10`, `inf` and `nan` are strings.
- `substr`, `length`, `index` and `match` count characters.
- With `RS` empty, a new line separates fields whatever `FS` is.
- `getline` from a command counts in `NR`.
- A parameter that nobody has used yet can become an array, and then it is the caller's too.

**What POSIX leaves open:**

- An `RS` of more than one character is a regular expression, and an empty separator in `split` or `FS` gives each character. `gawk` and `mawk` do the same.
- The widths of `printf` count characters, as in `gawk`, and not octets as in the utility `printf`.
- `next` may be in a function.
- `nextfile`, `delete` of a whole array, `length` of an array, `fflush`, `**` and `func` are known.
- `/dev/stdout` and `/dev/stderr` name the streams of the program, for output, and `-` the standard input.
- Division by zero ends the program, as in `gawk`. So does a call within 1000 others, before the stack is full.
- An error in the program or in a file ends it with status 2.

**`popen` and `pclose`** are in the C library, over `posix_spawn` ([ADR-0082](0082-mapped-memory-and-spawn.md)). The program's end of the pipe closes in the programs that it starts later.

## Alternatives considered

### An awk of others

The one of Kernighan is C that Tri-C may build by now, and porting shows more about the compiler than writing does. It must be downloaded, which this phase could not decide. It can come later as a port, as Lua, and take the place of this one.

### TObjC, as the other utilities

The values of awk would be objects, one allocation for each number. In C a number is a cell on the stack.

### Code for a small machine of its own

`mawk` does this and is faster. A tree is shorter, and easier to read in a system that is meant to teach.

## Consequences

- 101 programs give in Triune what `mawk` gives on Linux, and more check where they differ (`os/tests/utilities/awk.*`).
- A loop that adds a counter to a sum takes about 3000 instructions each time around, since every number is a `double` in software. An addition of integers in the tree would be a way to make it faster.
- Memory that a function holds when `next` or `exit` leaves it is not given back until the program ends.
- Writing it found a mistake in Tri-C: a name was not known in its own initializer, so `T *p = malloc(sizeof *p)` was refused, or took a name from outside.
