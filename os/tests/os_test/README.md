# os-test on Triune OS

**Status:** Draft. How the copy of [os-test](https://sortix.org/os-test/) in `os/tests/os-test` is used ([ADR-0126](../../../docs/adr/0126-posix-by-the-edition-of-2024.md)).

os-test is a suite of tests for POSIX.1-2024 by Jonas 'Sortie' Termansen and others, under the ISC license, which is in `os/tests/os-test/LICENSE`. The copy is of commit `c6b4b15813ec7104670cc290d24bb1c1a637a102`.

| File | Is |
|------|----|
| `../os-test/` | the suites, as they came |
| `../os_test.rs` | the harness: compiles the tests, runs them and judges them |
| `run_each.c` | the program that runs them, one after the other, on Triune OS |
| `known.txt` | the tests that are not good |

What differs from the original:

- `include` and `namespace` are left out, and so are the programs and the makefiles that run the suite elsewhere. Of `misc`, only `errors.h` is here.
- `regex/suite.h`, line 76: `regmatch_t matches[num_expectations]` is `matches[20]`. C11 lets a compiler have no arrays of variable length, and `tricc` has none.

To run it, and to see what each test said:

```bash
REPORT=/tmp/os-test.txt cargo test --release -p tos --test os_test -- --nocapture
```

`SUITES="io pty"` runs only these suites, and `ONLY="fcntl dup"` only the tests with one of these words in their names. `UPDATE=1` writes `known.txt` anew. The table in [os/posix.md](../../posix.md#tests) then needs a change too.
