# ADR-0101: Write programs in TObjC unless they are critical

- **Status:** Accepted
- **Date:** 2026-12-22
- **Affects:** `os/user/`, [AGENTS.md](../../AGENTS.md); makes [ADR-0033](0033-tobjc-userland.md#what-is-written-in-tobjc-and-what-stays-in-c) stricter

## Context

[ADR-0033](0033-tobjc-userland.md#what-is-written-in-tobjc-and-what-stays-in-c) made TObjC the language of new programs, and left C to those of the boot path and to those that must work without the runtime. It did not say what to do with a program for which C is only more convenient. `awk` was then written in C because a number costs less there, and the review of [ADR-0097](0097-awk.md) sent it back to TObjC.

The project owner asked for a rule: only what is really critical is written in C.

## Decision

**A program of Triune OS is written in TObjC, unless it is critical.** So is code that programs share.

A program is critical if at least one of these is true:

| Reason | What it covers |
|--------|----------------|
| It runs below TObjC | the kernel, `crt0.s`, the C library, `libtobjc` |
| The system does not start, or cannot be repaired, without it | `init` |
| It runs with the rights of `root` for somebody who does not have them, so what it is made of must be small enough to check | `su`, `passwd`, `login` |
| It exists to test or measure something that TObjC would hide | `fault`, `spin`, `true`, `false` |

**These are not reasons:** speed, size, memory, that C is easier for this program, or that a version in C exists already. If TObjC is too slow or lacks something, that is a fault of the compiler, the runtime or the system layer, and is mended there, for every program.

**The list is closed.** The programs in C are those named above. Another needs an ADR that says which reason holds, accepted by the project owner before the program is written. A test compares the list with `os/user/bin/`.

**Programs that others wrote** keep their language ([ADR-0072](0072-programs-from-elsewhere.md)). They live in `os/ports/`. Test programs in `os/tests/` may use C, since many test the C library.

`awk` is on the list until its version in TObjC replaces it.

> **Note.** It did on 2026-12-22, and `awk` is off the list ([ADR-0097](0097-awk.md)).

## Alternatives considered

### Allow C where a measurement shows that TObjC is too slow

Each program would have its own measurement and its own limit, and the reason that made the program slow would stay for the next one.

### Move `su`, `passwd` and `login` too

They would bring the runtime and the Foundation into programs that run as `root` for others. Every mistake there would be one of security.

### Leave it as advice

It was advice, and `awk` was written in C.

## Consequences

- Most of the code that a reader of the system meets is in one language.
- A program that computes much may be slower until the compiler is better. The cost of `awk` in both languages will show how much.
- What TObjC lacks is found sooner, because nobody can go around it.
