# Programs written for other systems

**Status:** Draft. Programs that were not written for Triune OS, built from their own sources ([ADR-0072](../../docs/adr/0072-programs-from-elsewhere.md)). Each directory holds the files as they came, their license, and `PORT.md`, which says where they come from and what was changed. `tos` builds each into `/bin`.

| Program | Is | License |
|---------|----|---------|
| [`zforth`](zforth/PORT.md) | a small Forth | MIT |
| [`kilo`](kilo/PORT.md) | a small editor for the terminal, with colors for C | BSD, 2 clauses |
| [`lua`](lua/PORT.md) | the language Lua 5.4 | MIT |

The tests are in [os/tests/ports.rs](../tests/ports.rs). They compare what a program writes with what the same sources write on Linux: for kilo, every screen it draws. The script `/etc/demo.sh` uses zForth.

## Adding a program

1. Choose one that needs no code loaded at run time, and nothing that [os/posix.md](../posix.md) says is missing.
2. Copy the C files and the license into `os/ports/NAME/`, and write down the commit and the SHA-256 of each in `PORT.md`.
3. Build it, with a test that calls `tos::program("NAME")`, and add what is missing to the C library or to `tricc` rather than change the program.
4. Write each change that is left in `PORT.md`, with its reason, and add the program to the table above, to `LICENSE` and to the tests.
